//! Dotlink-owned tool projections around the shared canonical filesystem core.
//! Filesystem semantics live in `aw-tools`; this module retains only product
//! transport helpers plus shell/job control surfaces.

#[cfg(test)]
pub(crate) mod differential;
pub(crate) mod graph;
pub(crate) mod jobs;
pub(crate) mod shared_native;
pub(crate) mod shell;
#[cfg(test)]
pub(crate) mod test_support;

use rmcp::model::{CallToolResult, ContentBlock};

use super::LocalMachine;

#[cfg(test)]
use std::time::Duration;
use std::{future::Future, sync::Arc};

use aw_mcp_protocol::{
    ProgressHeartbeat, ProgressHeartbeatConfig, ProgressHeartbeatObserver,
    ProgressHeartbeatSummary, await_with_progress_heartbeat,
};
use rmcp::service::{Peer, RequestContext, RoleServer};
use tokio::time::Instant;

/// Dotlink-owned product observer. Shared progress owns scheduling/counting;
/// the product keeps only its existing log surface.
struct ProgressLogObserver {
    log: crate::logging::LogConfig,
    tool: String,
}

impl ProgressHeartbeatObserver for ProgressLogObserver {
    fn completed(&self, summary: ProgressHeartbeatSummary) {
        if summary.attempted == 0 {
            return;
        }
        self.log
            .progress_done(&self.tool, summary.attempted, summary.delivered);
    }
}

/// Request-scoped rmcp delivery context around the shared heartbeat primitive.
/// It owns no timer/counter/scheduler state.
pub(crate) struct RequestProgress {
    heartbeat: ProgressHeartbeat,
    peer: Peer<RoleServer>,
    log: crate::logging::LogConfig,
}

fn progress_heartbeat_config() -> ProgressHeartbeatConfig {
    #[cfg(not(test))]
    {
        ProgressHeartbeatConfig::default()
    }
    #[cfg(test)]
    {
        ProgressHeartbeatConfig::new(
            Duration::from_millis(100),
            aw_mcp_protocol::DEFAULT_PROGRESS_SEND_BUDGET,
        )
        .expect("test heartbeat timing is valid")
    }
}

impl RequestProgress {
    pub(crate) fn for_request(
        context: &RequestContext<RoleServer>,
        log: crate::logging::LogConfig,
        tool: impl Into<String>,
    ) -> Option<Self> {
        let token = context.meta.get_progress_token()?;
        let observer: Arc<dyn ProgressHeartbeatObserver> = Arc::new(ProgressLogObserver {
            log: log.clone(),
            tool: tool.into(),
        });
        let heartbeat = ProgressHeartbeat::from_token(
            Some(token),
            progress_heartbeat_config(),
            Some(observer),
        )?;
        Some(Self {
            heartbeat,
            peer: context.peer.clone(),
            log,
        })
    }
}

/// Thin rmcp transport adapter around the shared heartbeat scheduler. The send
/// closure preserves dotlink's per-tick mark while the shared observer owns the
/// final attempted/delivered summary, including cancellation/drop paths.
pub(crate) async fn await_with_request_progress<F: Future>(
    progress: Option<RequestProgress>,
    deadline: Option<Instant>,
    wait: F,
) -> F::Output {
    let Some(RequestProgress {
        heartbeat,
        peer,
        log,
    }) = progress
    else {
        return wait.await;
    };
    await_with_progress_heartbeat(Some(heartbeat), deadline, wait, move |param| {
        let peer = peer.clone();
        let log = log.clone();
        async move {
            let delivered = peer.notify_progress(param).await.is_ok();
            log.progress_mark(delivered);
            delivered
        }
    })
    .await
}

fn dot() -> String {
    ".".to_owned()
}

fn ok_text(text: impl Into<String>) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(text.into())])
}

fn tool_error(error: impl std::fmt::Display) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(error.to_string())])
}

/// Client-controlled value under a host-selected policy ceiling.
pub(crate) fn resolve_capped<T>(requested: Option<T>, ceiling: T) -> T
where
    T: Ord + From<u8> + Copy,
{
    let ceiling = ceiling.max(T::from(1));
    requested.unwrap_or(ceiling).clamp(T::from(1), ceiling)
}

pub(crate) fn human_duration(secs: u64) -> String {
    if secs >= 3600 && secs.is_multiple_of(3600) {
        format!("{} h", secs / 3600)
    } else if secs >= 60 && secs.is_multiple_of(60) {
        format!("{} min", secs / 60)
    } else {
        format!("{secs} s")
    }
}

#[cfg(test)]
mod tests {
    use super::{RequestProgress, await_with_request_progress, ok_text, resolve_capped};

    #[tokio::test]
    async fn rmcp_peer_sends_tokened_progress_before_fixture_response() {
        use std::{sync::Mutex, time::Duration};

        use rmcp::{
            ErrorData, ServerHandler, ServiceExt,
            model::{CallToolRequestParams, CallToolResponse, ServerCapabilities, ServerConfig},
            service::{RequestContext, RoleServer},
        };
        use serde_json::{Value, json};
        use tokio::{
            io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader, Lines},
            sync::oneshot,
            time::timeout,
        };

        // A test-only handler keeps its result pending until the wire client has
        // received progress. No LocalMachine, tool process, or listener is started.
        struct Fixture(Mutex<Option<oneshot::Receiver<()>>>);

        impl ServerHandler for Fixture {
            fn get_info(&self) -> ServerConfig {
                ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            }

            async fn call_tool(
                &self,
                request: CallToolRequestParams,
                context: RequestContext<RoleServer>,
            ) -> Result<CallToolResponse, ErrorData> {
                assert_eq!(request.name, "fixture_wait");
                let released = self.0.lock().unwrap().take().expect("one tool call");
                let progress = RequestProgress::for_request(
                    &context,
                    crate::logging::LogConfig::default(),
                    "fixture_wait",
                );
                let result = await_with_request_progress(progress, None, async move {
                    released.await.expect("client released fixture");
                    ok_text("fixture-complete")
                })
                .await;
                Ok(CallToolResponse::Complete(result))
            }
        }

        async fn send(writer: &mut (impl AsyncWrite + Unpin), value: Value) {
            let mut wire = serde_json::to_vec(&value).unwrap();
            wire.push(b'\n');
            writer.write_all(&wire).await.unwrap();
        }

        async fn receive(reader: &mut Lines<impl AsyncBufRead + Unpin>) -> Value {
            let line = reader.next_line().await.unwrap().expect("server wire line");
            serde_json::from_str(&line).unwrap()
        }

        timeout(Duration::from_secs(5), async {
            let (release, released) = oneshot::channel();
            let (server_io, client_io) = tokio::io::duplex(4096);
            let server = tokio::spawn(async move {
                let service = Fixture(Mutex::new(Some(released)))
                    .serve(server_io)
                    .await
                    .expect("fixture initialized");
                service.waiting().await.expect("fixture shut down");
            });
            let (reader, mut writer) = tokio::io::split(client_io);
            let mut lines = BufReader::new(reader).lines();

            send(
                &mut writer,
                json!({
                    "jsonrpc":"2.0", "id":1, "method":"initialize",
                    "params":{
                        "protocolVersion":"2025-06-18", "capabilities":{},
                        "clientInfo":{"name":"progress-fixture","version":"1"}
                    }
                }),
            )
            .await;
            let initialized = receive(&mut lines).await;
            assert_eq!(initialized["id"], 1, "{initialized}");
            assert!(initialized["result"].is_object(), "{initialized}");
            send(
                &mut writer,
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            )
            .await;

            send(
                &mut writer,
                json!({
                    "jsonrpc":"2.0","id":2,"method":"tools/call",
                    "params":{"name":"fixture_wait","_meta":{"progressToken":"fixture-token"}}
                }),
            )
            .await;
            let first = receive(&mut lines).await;
            let assert_progress = |message: &Value| {
                assert_eq!(message["method"], "notifications/progress", "{message}");
                assert_eq!(message["params"]["progressToken"], "fixture-token");
                assert!(message["params"]["progress"].is_number(), "{message}");
                assert!(message.get("id").is_none(), "{message}");
                assert!(message.get("result").is_none(), "{message}");
            };
            assert_progress(&first);
            release.send(()).expect("fixture is pending");

            let reply = loop {
                let message = receive(&mut lines).await;
                if message.get("method").is_some() {
                    assert_progress(&message);
                } else {
                    break message;
                }
            };
            assert_eq!(reply["id"], 2, "{reply}");
            assert_eq!(reply["result"]["content"][0]["text"], "fixture-complete");
            assert!(reply.get("error").is_none(), "{reply}");

            drop(lines);
            drop(writer);
            server.await.unwrap();
        })
        .await
        .expect("in-memory progress and response complete in bounded time");
    }

    #[tokio::test]
    async fn pending_progress_delivery_never_delays_or_outlives_ready_operation() {
        struct DropSignal(Option<tokio::sync::oneshot::Sender<()>>);

        impl Drop for DropSignal {
            fn drop(&mut self) {
                if let Some(sender) = self.0.take() {
                    let _ = sender.send(());
                }
            }
        }

        let token =
            rmcp::model::ProgressToken(rmcp::model::NumberOrString::String("progress-test".into()));
        let heartbeat = aw_mcp_protocol::ProgressHeartbeat::new(
            token,
            aw_mcp_protocol::ProgressHeartbeatConfig::new(
                std::time::Duration::from_millis(1),
                std::time::Duration::from_secs(1),
            )
            .unwrap(),
            None,
        );
        let (delivery_started, wait_for_delivery) = tokio::sync::oneshot::channel();
        let (delivery_dropped, dropped) = tokio::sync::oneshot::channel();
        let wait = async {
            wait_for_delivery.await.expect("delivery started");
            42_u8
        };
        let mut delivery_started = Some(delivery_started);
        let mut delivery_dropped = Some(delivery_dropped);
        let result = aw_mcp_protocol::await_with_progress_heartbeat(
            Some(heartbeat),
            None,
            wait,
            move |_param| {
                let started = delivery_started.take();
                let dropped = delivery_dropped.take();
                async move {
                    let _drop_signal = DropSignal(dropped);
                    if let Some(started) = started {
                        let _ = started.send(());
                    }
                    std::future::pending::<bool>().await
                }
            },
        )
        .await;
        assert_eq!(result, 42);
        dropped
            .await
            .expect("pending progress delivery must be dropped with the call");
    }

    #[test]
    fn capped_values_keep_host_floor_and_ceiling() {
        assert_eq!(resolve_capped::<usize>(None, 8), 8);
        assert_eq!(resolve_capped(Some(3_usize), 8), 3);
        assert_eq!(resolve_capped(Some(99_usize), 8), 8);
        assert_eq!(resolve_capped(Some(0_usize), 8), 1);
    }
}
