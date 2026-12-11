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

use crate::names::{is_meta, reduce_tool, PublicNames};

/// Tower layer that publishes reduced tool names.
#[derive(Clone)]
pub struct NamesLayer {
    separator: String,
}

impl NamesLayer {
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
    pub fn new(inner: S, separator: impl Into<String>) -> Self {
        Self {
            inner,
            separator: separator.into(),
            table: Arc::new(RwLock::new(PublicNames::new())),
        }
    }

    /// Share a table, so callers can inspect or pre-seed it.
    pub fn with_table(inner: S, separator: impl Into<String>, table: Arc<RwLock<PublicNames>>) -> Self {
        Self {
            inner,
            separator: separator.into(),
            table,
        }
    }

    fn publish(&self, internal: &str) -> Option<String> {
        let (backend, tool) = internal.split_once(&self.separator)?;
        let mut table = self.table.write().expect("name table");
        table
            .publish(backend, tool, None, &self.separator)
            .ok()
            .or_else(|| {
                // Already published (list is served more than once); find the
                // public name that maps back to this pair.
                table
                    .names()
                    .into_iter()
                    .find(|public| {
                        table
                            .resolve(public)
                            .is_some_and(|p| p.backend == backend && p.tool == tool)
                    })
                    .map(str::to_string)
            })
    }

    fn internal(&self, public: &str) -> Option<String> {
        let table = self.table.read().expect("name table");
        table
            .resolve(public)
            .map(|p| format!("{}{}{}", p.backend, self.separator, p.tool))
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
        match &mut req.inner {
            McpRequest::CallTool(params) => {
                if is_meta(&params.name) {
                    // Meta tools are not backend tools; leave the name so the
                    // router reports an unknown tool instead of forwarding it.
                    params.name = format!("{}__{}", "kuguri", params.name);
                } else if let Some(internal) = self.internal(&params.name) {
                    params.name = internal;
                }
            }
            _ => {}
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
                    let Some((backend, local)) = tool.name.split_once(&separator) else {
                        continue;
                    };
                    let mut guard = table.write().expect("name table");
                    if let Ok(public) = guard.publish(backend, local, None, &separator) {
                        tool.name = public;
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
    use crate::test_util::{call_service, MockService};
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
        let _ = call_service(&mut service, McpRequest::ListTools(Default::default())).await;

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
