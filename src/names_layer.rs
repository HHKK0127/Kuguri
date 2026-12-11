//! Public-name layer.
//!
//! Sits next to [`crate::alias`] (after filtering, before routing) and rewrites
//! **tools only**:
//!
//! - `tools/list`: internal name -> public name (alias already applied upstream,
//!   then the `__` reduction, then the separator join). Only `name` changes;
//!   `inputSchema` is passed through untouched (R4).
//! - `tools/call`: public name -> internal name through the reverse table.
//!   Unknown names pass through, so internal names keep working during the
//!   migration.
//!
//! Prompts and resources pass through: v1 does not publish them.
//!
//! Upstream error text can still contain internal names (`tool 'a__b' not
//! found`). kuguri's own errors use public names; rewriting upstream text is
//! deliberately out of scope because substring replacement misfires.

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, RwLock};
use std::task::{Context, Poll};

use tower::{Layer, Service};
use tower_mcp::router::{RouterRequest, RouterResponse};
use tower_mcp_types::protocol::{McpRequest, McpResponse};

use crate::names::{PublicNames, is_meta};

/// Tower layer that publishes reduced tool names.
#[derive(Clone)]
pub struct NamesLayer {
    separator: String,
}

impl NamesLayer {
    /// Create a layer using `separator` to split internal names.
    pub fn new(separator: impl Into<String>) -> Self {
        Self {
            separator: separator.into(),
        }
    }
}

impl<S> Layer<S> for NamesLayer {
    type Service = NamesService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        NamesService::new(inner, self.separator.clone())
    }
}

/// Rewrites tool names in both directions through one table.
#[derive(Clone)]
pub struct NamesService<S> {
    inner: S,
    separator: String,
    table: Arc<RwLock<PublicNames>>,
}

impl<S> NamesService<S> {
    /// Wrap `inner` with an empty name table.
    pub fn new(inner: S, separator: impl Into<String>) -> Self {
        Self {
            inner,
            separator: separator.into(),
            table: Arc::new(RwLock::new(PublicNames::new())),
        }
    }

    /// Share a table, so callers can inspect or pre-seed it.
    pub fn with_table(
        inner: S,
        separator: impl Into<String>,
        table: Arc<RwLock<PublicNames>>,
    ) -> Self {
        Self {
            inner,
            separator: separator.into(),
            table,
        }
    }

    fn internal(&self, public: &str) -> Option<String> {
        let table = self.table.read().expect("name table");
        table.internal_for(public, &self.separator)
    }

    /// Replace the table with a new revision's tools.
    ///
    /// Tools are `(backend, original tool, alias)`; originals are stored, so a
    /// request never needs to reverse an alias.
    pub fn rebuild(
        &self,
        entries: &[(String, String, Option<String>)],
    ) -> Result<(), crate::names::NameConflict> {
        self.table
            .write()
            .expect("name table")
            .rebuild(entries, &self.separator)
    }
}

impl<S> Service<RouterRequest> for NamesService<S>
where
    S: Service<RouterRequest, Response = RouterResponse, Error = Infallible>
        + Clone
        + Send
        + 'static,
    S::Future: Send,
{
    type Response = RouterResponse;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<RouterResponse, Infallible>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, mut req: RouterRequest) -> Self::Future {
        // Public -> internal, before authorization sees the name.
        if let McpRequest::CallTool(params) = &mut req.inner {
            if is_meta(&params.name) {
                // Meta tools are not backend tools; leave the name so the
                // router reports an unknown tool instead of forwarding it.
                params.name = format!("{}__{}", "kuguri", params.name);
            } else if let Some(internal) = self.internal(&params.name) {
                params.name = internal;
            }
        }

        let fut = self.inner.call(req);
        let separator = self.separator.clone();
        let table = Arc::clone(&self.table);

        Box::pin(async move {
            let mut result = fut.await;
            if let Ok(resp) = &mut result
                && let Ok(mcp_resp) = &mut resp.inner
                && let McpResponse::ListTools(list) = mcp_resp
            {
                for tool in &mut list.tools {
                    if let Some(public) = table
                        .read()
                        .expect("name table")
                        .names()
                        .into_iter()
                        .find(|public| {
                            table
                                .read()
                                .expect("name table")
                                .internal_for(public, &separator)
                                .as_deref()
                                == Some(tool.name.as_str())
                        })
                    {
                        tool.name = public.to_string();
                        continue;
                    }
                    // Migration fallback: the table is not seeded yet, so
                    // reduce the listed name without recording an original.
                    if let Some((backend, local)) = tool.name.split_once(&separator) {
                        tool.name =
                            format!("{backend}{separator}{}", crate::names::reduce_tool(local));
                    }
                }
            }
            result
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{MockService, call_service};
    use serde_json::json;
    use tower_mcp::protocol::{CallToolParams, McpRequest, McpResponse};

    fn call(name: &str) -> McpRequest {
        McpRequest::CallTool(CallToolParams {
            name: name.into(),
            arguments: serde_json::Value::Null,
            input_responses: None,
            request_state: None,
            meta: None,
            task: None,
        })
    }

    #[tokio::test]
    async fn list_rewrites_names_and_keeps_schema_bytes() {
        let inner = MockService::with_tools(&["files__read__file"]);
        let mut service = NamesLayer::new("__").layer(inner);
        let response = call_service(&mut service, McpRequest::ListTools(Default::default())).await;
        let McpResponse::ListTools(list) = response.inner.unwrap() else {
            panic!("expected list")
        };
        assert_eq!(list.tools[0].name, "files__read_file");
        assert_eq!(list.tools[0].input_schema, json!({"type": "object"}));
    }

    #[tokio::test]
    async fn call_resolves_public_name_back_to_internal() {
        let inner = MockService::with_tools(&["files__read__file"]);
        let table = Arc::new(RwLock::new(PublicNames::new()));
        let mut service = NamesService::with_table(inner, "__", Arc::clone(&table));
        service
            .rebuild(&[("files".into(), "read__file".into(), None)])
            .unwrap();

        let response = call_service(&mut service, call("files__read_file")).await;
        let McpResponse::CallTool(result) = response.inner.unwrap() else {
            panic!("expected call")
        };
        assert!(format!("{result:?}").contains("files__read__file"));
    }

    #[tokio::test]
    async fn unknown_public_name_passes_through() {
        let inner = MockService::with_tools(&["files__read__file"]);
        let mut service = NamesLayer::new("__").layer(inner);
        let response = call_service(&mut service, call("custom__internal")).await;
        let McpResponse::CallTool(result) = response.inner.unwrap() else {
            panic!("expected call")
        };
        assert!(format!("{result:?}").contains("custom__internal"));
    }
}
