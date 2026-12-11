//! Server-originated notifications, broadcast to live MCP sessions.
//!
//! `tower-mcp`'s proxy already emits `notifications/tools/list_changed` when a
//! backend is added or removed, but mcp-proxy routes that channel into the
//! discovery catalog only. HTTP sessions never see it, so kuguri keeps a
//! second, client-facing channel and attaches it to the transport with
//! `HttpTransport::external_notifications`.
//!
//! Two rules keep that channel quiet (spec v0.6 §3, P0-5/P0-6):
//!
//! - only `tools/list_changed` is ever sent;
//! - a notification is emitted only when the *listed* set actually changes.
//!   An Armed→Running transition does not change the listing, so it must not
//!   cause a re-list. In the default `search` surface the listing is a fixed
//!   set of meta tools, so it changes only when `code.enabled` flips.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::Notify;
use tower_mcp::context::{NotificationReceiver, ServerNotification, notification_channel};

use crate::listing::ListingSet;

/// Debounce window for `notifications/tools/list_changed`.
const DEBOUNCE: Duration = Duration::from_millis(100);

/// Upper bound on window extension. Without it, pokes arriving faster than
/// the debounce window would postpone the notification forever (spec v0.6
/// P0-5). Debounce coalesces bursts; the P1 rate limit, added later, bounds
/// steady-state traffic. They are separate jobs.
const MAX_WAIT: Duration = Duration::from_secs(2);

/// Handle used by kuguri to tell live sessions that the tool surface changed.
#[derive(Clone)]
pub struct Notifier {
    poke: Arc<Notify>,
    listed: Arc<Mutex<ListingSet>>,
    meta: Arc<Mutex<Option<bool>>>,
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

        let task_poke = Arc::clone(&poke);
        let task_dropped = Arc::clone(&dropped);
        tokio::spawn(async move {
            loop {
                task_poke.notified().await;

                // Trailing edge with window extension: a poke during the wait
                // restarts the window, so a burst that straddles the boundary
                // still produces exactly one notification. The deadline caps
                // the extension so continuous pokes cannot starve the send.
                let deadline = tokio::time::Instant::now() + MAX_WAIT;
                loop {
                    tokio::select! {
                        _ = tokio::time::sleep(DEBOUNCE) => break,
                        _ = tokio::time::sleep_until(deadline) => break,
                        _ = task_poke.notified() => continue,
                    }
                }

                if tx.try_send(ServerNotification::ToolsListChanged).is_err() {
                    task_dropped.fetch_add(1, Ordering::Relaxed);
                    #[cfg(feature = "metrics")]
                    metrics::counter!("kuguri_notifications_dropped_total").increment(1);
                }
            }
        });

        (
            Self {
                poke,
                listed: Arc::new(Mutex::new(ListingSet::new())),
                meta: Arc::new(Mutex::new(None)),
                dropped,
            },
            rx,
        )
    }

    /// Seed the listed set at startup without announcing it.
    pub fn prime(&self, listed: &[String]) {
        self.listed.lock().expect("listing lock").prime(listed);
    }

    /// Seed the meta listing at startup without announcing it.
    pub fn prime_meta(&self, code_enabled: bool) {
        let mut current = self.meta.lock().expect("meta lock");
        debug_assert!(current.is_none(), "prime_meta is startup-only");
        *current = Some(code_enabled);
    }

    /// Announce a new listing if it differs from the last one.
    pub fn on_backend_set_changed(&self, listed: &[String]) {
        let changed = self
            .listed
            .lock()
            .expect("listing lock")
            .replace_with(listed);
        if changed {
            self.tools_changed();
        }
    }

    /// The meta listing changes only when `code.enabled` flips.
    pub fn on_meta_set_changed(&self, code_enabled: bool) {
        let changed = {
            let mut current = self.meta.lock().expect("meta lock");
            let changed = *current != Some(code_enabled);
            *current = Some(code_enabled);
            changed
        };
        if changed {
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

#[cfg(test)]
mod tests {
    use super::*;

    async fn recv(rx: &mut NotificationReceiver, ms: u64) -> Option<ServerNotification> {
        tokio::time::timeout(Duration::from_millis(ms), rx.recv())
            .await
            .ok()
            .flatten()
    }

    fn names(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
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
    async fn poke_inside_the_window_extends_it() {
        let (notifier, mut rx) = Notifier::start(8);
        notifier.tools_changed();
        tokio::time::sleep(Duration::from_millis(50)).await;
        notifier.tools_changed();

        assert!(matches!(
            recv(&mut rx, 2000).await,
            Some(ServerNotification::ToolsListChanged)
        ));
        assert!(
            recv(&mut rx, 400).await.is_none(),
            "a poke inside the window restarts it; only one notification"
        );
    }

    #[tokio::test]
    async fn continuous_pokes_are_capped_at_max_wait() {
        let (notifier, mut rx) = Notifier::start(16);
        let poker = {
            let notifier = notifier.clone();
            tokio::spawn(async move {
                for _ in 0..50 {
                    notifier.tools_changed();
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            })
        };

        let started = std::time::Instant::now();
        assert!(matches!(
            recv(&mut rx, 4000).await,
            Some(ServerNotification::ToolsListChanged)
        ));
        let elapsed = started.elapsed();
        assert!(
            elapsed >= Duration::from_millis(1800),
            "the cap must hold the send: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_millis(2400),
            "and must not exceed MAX_WAIT: {elapsed:?}"
        );
        poker.abort();
    }

    #[tokio::test]
    async fn unchanged_set_is_not_announced_again() {
        let (notifier, mut rx) = Notifier::start(8);
        let listed = names(&["a/one", "a/two"]);

        notifier.on_backend_set_changed(&listed);
        assert!(matches!(
            recv(&mut rx, 2000).await,
            Some(ServerNotification::ToolsListChanged)
        ));

        notifier.on_backend_set_changed(&names(&["a/two", "a/one"]));
        assert!(
            recv(&mut rx, 300).await.is_none(),
            "same set must be silent"
        );
    }

    #[tokio::test]
    async fn pruned_set_is_not_announced_at_startup() {
        let (notifier, mut rx) = Notifier::start(8);
        notifier.prime(&names(&["a/one"]));
        notifier.on_backend_set_changed(&names(&["a/one"]));
        assert!(recv(&mut rx, 300).await.is_none(), "prime must not fire");
    }

    #[tokio::test]
    async fn changed_set_is_announced() {
        let (notifier, mut rx) = Notifier::start(8);

        notifier.on_backend_set_changed(&names(&["a/one"]));
        assert!(recv(&mut rx, 2000).await.is_some());

        notifier.on_backend_set_changed(&names(&["a/one", "b/two"]));
        assert!(
            recv(&mut rx, 2000).await.is_some(),
            "new set must be announced"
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

    #[test]
    #[should_panic(expected = "prime is startup-only")]
    fn prime_is_startup_only() {
        let mut set = ListingSet::new();
        set.prime(&["a".to_string()]);
        set.prime(&["b".to_string()]);
    }

    #[tokio::test]
    async fn primed_meta_is_silent() {
        let (notifier, mut rx) = Notifier::start(8);
        notifier.prime_meta(false);
        notifier.on_meta_set_changed(false);
        assert!(recv(&mut rx, 300).await.is_none());
    }
}
