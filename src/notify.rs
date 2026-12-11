//! Server-originated notifications, broadcast to live MCP sessions.
//!
//! `tower-mcp`'s proxy already emits `notifications/tools/list_changed` when a
//! backend is added or removed, but mcp-proxy routes that channel into the
//! discovery catalog only. HTTP sessions never see it, so kuguri keeps a
//! second, client-facing channel and attaches it to the transport with
//! `HttpTransport::external_notifications`.
//!
//! Two rules keep that channel quiet (spec v0.4 §11):
//!
//! - only `tools/list_changed` is forwarded; other kinds are dropped;
//! - a notification is emitted only when the *listed* set actually changes.
//!   An Armed→Running transition does not change the listing, so it must not
//!   cause a re-list. In the default `search` surface the listing is a fixed
//!   set of meta tools, so it changes only when `code.enabled` flips.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, Notify};
use tower_mcp::context::{
    notification_channel, NotificationReceiver, NotificationSender, ServerNotification,
};

/// Debounce window for `notifications/tools/list_changed`.
const DEBOUNCE: Duration = Duration::from_millis(100);

/// Which listing a client is looking at. The set of listed names differs per
/// surface, so the change detector must be keyed the same way.
#[allow(dead_code)] // used by the surface layer (phase 4) to pick a change detector
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceSet {
    /// Every visible backend tool is listed.
    Direct,
    /// A fixed set of meta tools is listed.
    Search,
    /// `search` + `execute`.
    Code,
}

/// Handle used by kuguri to tell live sessions that the tool surface changed.
#[derive(Clone)]
pub struct Notifier {
    #[allow(dead_code)]
    tx: NotificationSender,
    poke: Arc<Notify>,
    direct_hash: Arc<Mutex<Option<u64>>>,
    meta_hash: Arc<Mutex<Option<bool>>>,
    dropped: Arc<AtomicU64>,
}

impl Notifier {
    /// Create the client-facing channel and start the debounce task.
    ///
    /// The returned receiver must be handed to the transport
    /// (`external_notifications`) or no notification will reach a client.
    pub fn start(buffer: usize) -> (Self, NotificationReceiver) {
        let (tx, rx) = notification_channel(buffer);
        let poke = Arc::new(Notify::new());
        let dropped = Arc::new(AtomicU64::new(0));

        let task_tx = tx.clone();
        let task_poke = Arc::clone(&poke);
        let task_dropped = Arc::clone(&dropped);
        tokio::spawn(async move {
            loop {
                task_poke.notified().await;
                tokio::time::sleep(DEBOUNCE).await;
                if task_tx.try_send(ServerNotification::ToolsListChanged).is_err() {
                    task_dropped.fetch_add(1, Ordering::Relaxed);
                    #[cfg(feature = "metrics")]
                    metrics::counter!("kuguri_notifications_dropped_total").increment(1);
                }
            }
        });

        (
            Self {
                tx,
                poke,
                direct_hash: Arc::new(Mutex::new(None)),
                meta_hash: Arc::new(Mutex::new(None)),
                dropped,
            },
            rx,
        )
    }

    /// Queue a `notifications/tools/list_changed` for every live session,
    /// unless the same listing was already announced.
    ///
    /// `listed` is the set of tool names the surface would return.
    pub fn on_backend_set_changed(&self, listed: &[String]) {
        let hash = hash_set(listed);
        let changed = {
            let mut current = self.direct_hash.lock().expect("direct hash lock");
            let changed = *current != Some(hash);
            *current = Some(hash);
            changed
        };
        if changed {
            self.tools_changed();
        }
    }

    /// The meta listing changes only when `code.enabled` flips.
    pub fn on_meta_set_changed(&self, code_enabled: bool) {
        let changed = {
            let mut current = self.meta_hash.lock().expect("meta hash lock");
            let changed = *current != Some(code_enabled);
            *current = Some(code_enabled);
            changed
        };
        if changed {
            self.tools_changed();
        }
    }

    /// Forward a notification from the proxy's own channel, if it is one that
    /// clients should see. Anything else (resources, prompts) is dropped.
    pub fn forward(&self, notification: &ServerNotification) {
        if matches!(notification, ServerNotification::ToolsListChanged) {
            self.tools_changed();
        }
    }

    /// Queue a listing-changed notification unconditionally.
    pub fn tools_changed(&self) {
        self.poke.notify_one();
    }

    /// Notifications dropped because the channel was full.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

fn hash_set(names: &[String]) -> u64 {
    // Order-independent: the same set hashed in a different order must match.
    let unique: HashSet<&str> = names.iter().map(String::as_str).collect();
    let mut sorted: Vec<&str> = unique.into_iter().collect();
    sorted.sort_unstable();

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    sorted.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn recv(rx: &mut NotificationReceiver, ms: u64) -> Option<ServerNotification> {
        tokio::time::timeout(Duration::from_millis(ms), rx.recv())
            .await
            .ok()
            .flatten()
    }

    #[tokio::test]
    async fn debounces_bursts_into_one_notification() {
        let (notifier, mut rx) = Notifier::start(8);
        notifier.tools_changed();
        notifier.tools_changed();
        notifier.tools_changed();

        assert!(matches!(
            recv(&mut rx, 2000).await,
            Some(ServerNotification::ToolsListChanged)
        ));
        assert!(recv(&mut rx, 300).await.is_none(), "burst must coalesce");
    }

    #[tokio::test]
    async fn unchanged_set_is_not_announced_again() {
        let (notifier, mut rx) = Notifier::start(8);
        let listed = vec!["a/one".to_string(), "a/two".to_string()];

        notifier.on_backend_set_changed(&listed);
        assert!(matches!(
            recv(&mut rx, 2000).await,
            Some(ServerNotification::ToolsListChanged)
        ));

        // Same set, different order: still the same listing.
        notifier.on_backend_set_changed(&["a/two".to_string(), "a/one".to_string()]);
        assert!(recv(&mut rx, 300).await.is_none(), "same set must be silent");
    }

    #[tokio::test]
    async fn changed_set_is_announced() {
        let (notifier, mut rx) = Notifier::start(8);

        notifier.on_backend_set_changed(&["a/one".to_string()]);
        assert!(recv(&mut rx, 2000).await.is_some());

        notifier.on_backend_set_changed(&["a/one".to_string(), "b/two".to_string()]);
        assert!(recv(&mut rx, 2000).await.is_some(), "new set must be announced");
    }

    #[tokio::test]
    async fn other_notification_kinds_are_not_forwarded() {
        let (notifier, mut rx) = Notifier::start(8);
        notifier.forward(&ServerNotification::ResourcesListChanged);
        notifier.forward(&ServerNotification::PromptsListChanged);
        assert!(
            recv(&mut rx, 300).await.is_none(),
            "only tools/list_changed may reach clients"
        );
    }

    #[tokio::test]
    async fn meta_listing_changes_only_when_code_flips() {
        let (notifier, mut rx) = Notifier::start(8);
        notifier.on_meta_set_changed(false);
        assert!(recv(&mut rx, 2000).await.is_some());
        notifier.on_meta_set_changed(false);
        assert!(recv(&mut rx, 300).await.is_none());
        notifier.on_meta_set_changed(true);
        assert!(recv(&mut rx, 2000).await.is_some());
    }
}
