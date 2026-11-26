//! Short-lived loopback probe of the existing HTTP/WS router. Not a production
//! runtime bootstrap: queue draining, agents, automation and sidecars stay off.
use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use axum::{
    extract::Request,
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use codeg_lib::{
    app_state::{self, AppState},
    db::AppDatabase,
    web::shutdown::ShutdownSignal,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Message},
    MaybeTlsStream, WebSocketStream,
};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
const TIMEOUT: Duration = Duration::from_secs(4);
const HEALTH: &str = "/api/health";
const CHILDREN: &str = "/api/list_child_conversations";
const RENAME: &str = "/api/update_conversation_title";
const WS: &str = "/ws/events";

async fn state() -> Result<Arc<AppState>, String> {
    static STATE: tokio::sync::OnceCell<Arc<AppState>> = tokio::sync::OnceCell::const_new();
    STATE
        .get_or_try_init(|| async {
            let database = super::shared_database().await?;
            let db = AppDatabase {
                conn: database.conn.clone(),
            };
            let data_dir = super::shared_data_dir();
            let events = super::events::shared_events();
            let acp_event_bus = events.emitter.acp_event_bus().ok_or("missing event bus")?;
            let connection_manager = app_state::default_connection_manager();
            let cli_runs = codeg_lib::cli_run::CliRunService::new(
                &db,
                &connection_manager,
                events.emitter.clone(),
                acp_event_bus.clone(),
                data_dir.clone(),
                codeg_lib::cli_run::wire::RuntimeKind::Server,
            );
            let cli_access = codeg_lib::cli_run::CliAccess::new(cli_runs.clone(), data_dir.clone());
            let (
                delegation_broker,
                delegation_tokens,
                delegation_socket_path,
                feedback_config,
                question_config,
                session_info_config,
                chat_authoring_config,
                browser_tools_config,
                computer_tools_config,
            ) = app_state::build_delegation_stack(
                &connection_manager,
                db.conn.clone(),
                data_dir.clone(),
            );
            Ok::<_, String>(Arc::new(AppState {
                db,
                connection_manager,
                message_queue_drain: codeg_lib::acp::message_queue_drain::DrainHandle::detached(),
                terminal_manager: app_state::default_terminal_manager(),
                event_broadcaster: events.broadcaster.clone(),
                acp_event_bus,
                emitter: events.emitter.clone(),
                data_dir,
                web_server_state: codeg_lib::web::WebServerState::new(),
                chat_channel_manager: app_state::default_chat_channel_manager(),
                workspace_transfer: Arc::new(
                    codeg_lib::workspace_transfer::WorkspaceTransferManager::new_from_env(),
                ),
                pet_state: codeg_lib::pet_state_mapper::new_pet_state_handle(),
                delegation_broker,
                delegation_tokens,
                delegation_socket_path,
                feedback_config,
                turn_limit_continuation_config:
                    codeg_lib::acp::turn_limit_continuation::TurnLimitContinuationRuntimeConfig::new(),
                question_config,
                session_info_config,
                chat_authoring_config,
                browser_tools_config,
                computer_tools_config,
                computer_service: std::sync::OnceLock::new(),
                system_op_lock: app_state::default_system_op_lock(),
                update_state: app_state::default_update_state(),
                cli_runs,
                cli_access,
            }))
        })
        .await
        .cloned()
}

fn allowed(method: &str, path: &str) -> bool {
    (method == "POST" && matches!(path, HEALTH | CHILDREN | RENAME))
        || (method == "GET" && path == WS)
}

async fn probe_routes_only(request: Request, next: Next) -> Response {
    if !allowed(request.method().as_str(), request.uri().path()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    next.run(request).await
}

struct Server {
    address: SocketAddr,
    shutdown: Arc<ShutdownSignal>,
    task: Option<JoinHandle<Result<(), std::io::Error>>>,
}

impl Server {
    async fn start(state: Arc<AppState>, port: u16, token: String) -> Result<Self, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(|e| e.to_string())?;
        codeg_lib::web::socket_inherit::mark_listener_non_inheritable(&listener)
            .map_err(|e| e.to_string())?;
        let shutdown = Arc::new(ShutdownSignal::new());
        let router = codeg_lib::web::router::build_router(
            state.clone(),
            token,
            PathBuf::from(&state.data_dir).join("web-probe-static-unused"),
            shutdown.clone(),
        )
        .layer(middleware::from_fn(probe_routes_only));
        Self::serve(listener, shutdown, router)
    }

    fn serve(
        listener: TcpListener,
        shutdown: Arc<ShutdownSignal>,
        router: axum::Router,
    ) -> Result<Self, String> {
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let signal = shutdown.clone();
        let task = tokio::spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(async move { signal.wait().await })
                .await
        });
        Ok(Self {
            address,
            shutdown,
            task: Some(task),
        })
    }

    async fn drain(&mut self) -> Result<(), String> {
        self.shutdown.trigger();
        if let Some(task) = self.task.take() {
            task.await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

// A caller may time out, but cleanup must retain its write lock until accepted
// HTTP handlers finish. Aborting only axum's outer serve task does not do that.
async fn drain_then_restore<G, F>(
    mut server: Server,
    guard: G,
    restore: F,
    budget: Duration,
) -> Result<(), String>
where
    G: Send + 'static,
    F: std::future::Future<Output = Result<(), String>> + Send + 'static,
{
    let mut cleanup = tokio::spawn(async move {
        let _guard = guard;
        let result = async {
            server.drain().await?;
            restore.await
        }
        .await;
        if let Err(error) = &result {
            eprintln!("web probe cleanup failed: {error}");
        }
        result
    });
    match tokio::time::timeout(budget, &mut cleanup).await {
        Ok(result) => result.map_err(|error| error.to_string())?,
        // Dropping a Tokio JoinHandle detaches; cleanup still owns the guard.
        Err(_) => Err(
            "web probe cleanup is pending; writes remain locked until drain and restoration finish"
                .into(),
        ),
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Detach rather than abort: accepted connections must finish gracefully.
        // The normal owner is drain_then_restore, which also retains write ownership.
        self.shutdown.trigger();
    }
}

fn ensure(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_string())
    }
}

async fn ws_connect(
    address: SocketAddr,
    token: Option<&str>,
) -> Result<
    (
        Socket,
        tokio_tungstenite::tungstenite::handshake::client::Response,
    ),
    tokio_tungstenite::tungstenite::Error,
> {
    let mut request = format!("ws://{address}{WS}").into_client_request()?;
    let protocols = match token {
        Some(token) => format!(
            "codeg-events, codeg-token.{}",
            URL_SAFE_NO_PAD.encode(token)
        ),
        None => "codeg-events".into(),
    };
    request
        .headers_mut()
        .insert("sec-websocket-protocol", protocols.parse().unwrap());
    connect_async(request).await
}

async fn next_json(socket: &mut Socket) -> Result<Value, String> {
    tokio::time::timeout(TIMEOUT, async {
        loop {
            match socket.next().await {
                Some(Ok(Message::Text(text))) => {
                    return serde_json::from_str(&text).map_err(|e| e.to_string())
                }
                Some(Ok(Message::Ping(data))) => socket
                    .send(Message::Pong(data))
                    .await
                    .map_err(|e| e.to_string())?,
                Some(Ok(Message::Close(_))) | None => {
                    return Err("unexpected WebSocket close".into())
                }
                Some(Err(error)) => return Err(error.to_string()),
                _ => {}
            }
        }
    })
    .await
    .map_err(|_| "WebSocket frame timeout".to_string())?
}

async fn expect_title(socket: &mut Socket, id: i32, title: &str) -> Result<(), String> {
    let frame = next_json(socket).await?;
    ensure(
        frame["channel"] == "conversation://changed"
            && frame["payload"]["kind"] == "upsert"
            && frame["payload"]["summary"]["id"] == id
            && frame["payload"]["summary"]["title"] == title,
        "WebSocket conversation upsert mismatch",
    )
}

async fn exercise(
    server: &Server,
    token: &str,
    id: i32,
    wrote: &mut bool,
) -> Result<Socket, String> {
    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("http://{}", server.address);
    for bearer in [None, Some("wrong-token")] {
        let mut request = http.post(format!("{url}{HEALTH}"));
        if let Some(token) = bearer {
            request = request.bearer_auth(token);
        }
        let response = request.send().await.map_err(|e| e.to_string())?;
        ensure(
            response.status() == StatusCode::UNAUTHORIZED,
            "HTTP invalid token was accepted",
        )?;
        ensure(
            response
                .headers()
                .get("www-authenticate")
                .and_then(|value| value.to_str().ok())
                == Some("Bearer realm=\"codeg\""),
            "auth challenge mismatch",
        )?;
    }
    let response = http
        .post(format!("{url}{HEALTH}"))
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    ensure(
        response.status().is_success(),
        "HTTP health rejected correct token",
    )?;
    let health: Value = response.json().await.map_err(|e| e.to_string())?;
    ensure(
        health["status"] == "ok" && health["version"].is_string(),
        "health response contract mismatch",
    )?;
    let response = http
        .post(format!("{url}{CHILDREN}"))
        .bearer_auth(token)
        .json(&json!({"parentConversationId":id}))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    ensure(response.status().is_success(), "DB list request failed")?;
    let children: Value = response.json().await.map_err(|e| e.to_string())?;
    let actual = children.as_array().ok_or("DB list is not an array")?;
    let db = super::shared_database().await?;
    let expected = codeg_lib::db::service::conversation_service::list_children(&db.conn, id)
        .await
        .map_err(|e| e.to_string())?;
    ensure(
        !actual.is_empty()
            && children == serde_json::to_value(expected).map_err(|e| e.to_string())?,
        "DB HTTP data differs from native data or fixture has no child",
    )?;
    let response = http
        .post(format!("{url}/api/acp_connect"))
        .bearer_auth(token)
        .json(&json!({}))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    ensure(
        response.status() == StatusCode::NOT_FOUND,
        "probe unexpectedly exposes agent startup",
    )?;
    for bearer in [None, Some("wrong-token")] {
        match tokio::time::timeout(TIMEOUT, ws_connect(server.address, bearer))
            .await
            .map_err(|_| "WS auth timeout")?
        {
            Err(tokio_tungstenite::tungstenite::Error::Http(response))
                if response.status() == StatusCode::UNAUTHORIZED => {}
            _ => return Err("WebSocket invalid token was accepted or failed unexpectedly".into()),
        }
    }
    let (mut socket, response) =
        tokio::time::timeout(TIMEOUT, ws_connect(server.address, Some(token)))
            .await
            .map_err(|_| "WS connect timeout")?
            .map_err(|e| e.to_string())?;
    ensure(
        response
            .headers()
            .get("sec-websocket-protocol")
            .and_then(|value| value.to_str().ok())
            == Some("codeg-events"),
        "WS subprotocol mismatch",
    )?;
    ensure(
        next_json(&mut socket).await?["channel"] == "__ready__",
        "WS ready handshake missing",
    )?;
    socket
        .send(Message::Text(json!({"action":"ping"}).to_string().into()))
        .await
        .map_err(|e| e.to_string())?;
    ensure(
        next_json(&mut socket).await?["type"] == "pong",
        "WS ping contract mismatch",
    )?;
    socket.send(Message::Text(json!({"action":"attach", "subscription_id":"nsh-probe", "connection_id":"nsh-probe-missing"}).to_string().into())).await.map_err(|e| e.to_string())?;
    let detached = next_json(&mut socket).await?;
    ensure(
        detached["type"] == "detached"
            && detached["subscription_id"] == "nsh-probe"
            && detached["reason"] == "connection_gone",
        "unknown connection attach mismatch",
    )?;

    let title = format!("NSH web probe {id}");
    *wrote = true; // A timed-out HTTP response may still have committed.
    let response = http
        .post(format!("{url}{RENAME}"))
        .bearer_auth(token)
        .json(&json!({"conversationId":id, "title":title}))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    ensure(response.status().is_success(), "HTTP rename failed")?;
    expect_title(&mut socket, id, &title).await?;
    super::rename_persisted(id, format!("NSH native probe {id}")).await?;
    expect_title(&mut socket, id, &format!("NSH native probe {id}")).await?;
    Ok(socket)
}

pub async fn run(id: i32) -> Result<String, String> {
    let _write = super::WRITES.lock().await;
    let state = state().await?;
    let original = codeg_lib::db::service::conversation_service::get_by_id(&state.db.conn, id)
        .await
        .map_err(|e| e.to_string())?;
    let original_title = original
        .title
        .ok_or("probe requires a named fixture conversation")?;
    let token = uuid::Uuid::new_v4().to_string();
    let server = Server::start(state.clone(), 0, token.clone()).await?;
    let port = server.address.port();
    let mut wrote = false;
    let result = exercise(&server, &token, id, &mut wrote).await;
    match result {
        Ok(mut ws) => {
            // All writes are acknowledged on this path; verify restoration on WS.
            let restored = super::rename_persisted(id, original_title.clone()).await;
            let checked = if restored.is_ok() {
                expect_title(&mut ws, id, &original_title).await
            } else {
                Ok(())
            };
            let stopped = drain_then_restore(server, _write, async { Ok(()) }, TIMEOUT).await;
            let closed = tokio::time::timeout(TIMEOUT, ws.next()).await;
            restored?;
            checked?;
            stopped?;
            ensure(
                matches!(closed, Ok(Some(Ok(Message::Close(_)))) | Ok(None)),
                "active WebSocket was not closed on shutdown",
            )?;
        }
        Err(error) => {
            // A timed-out HTTP caller may leave a committing handler behind.
            // Drain it before restoring; never claim rollback after forced abort.
            drain_then_restore(
                server,
                _write,
                async move {
                    if wrote {
                        super::rename_persisted(id, original_title).await?;
                    }
                    Ok(())
                },
                TIMEOUT,
            )
            .await
            .map_err(|cleanup_error| format!("{error}; {cleanup_error}"))?;
            return Err(error);
        }
    }
    let second_token = uuid::Uuid::new_v4().to_string();
    let restarted = Server::start(state, port, second_token.clone()).await?;
    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("http://{}{HEALTH}", restarted.address);
    let check = async {
        let old = http
            .post(&url)
            .bearer_auth(&token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        ensure(
            old.status() == StatusCode::UNAUTHORIZED,
            "old token survived restart",
        )?;
        let current = http
            .post(&url)
            .bearer_auth(&second_token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        ensure(
            current.status().is_success(),
            "new token failed after restart",
        )
    }
    .await;
    let stopped = drain_then_restore(restarted, (), async { Ok(()) }, TIMEOUT).await;
    check?;
    stopped?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .await
        .map_err(|e| format!("port was not released: {e}"))?;
    drop(listener);
    Ok(json!({"passed":true, "loopback":true, "portReleased":true, "httpAuth":true, "wsAuth":true, "dbApi":true, "events":true, "restarted":true}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_client_request_drains_handler_before_restore_and_releases_port() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            use std::sync::atomic::{AtomicU8, Ordering};
            let value = Arc::new(AtomicU8::new(0));
            let began = Arc::new(tokio::sync::Notify::new());
            let release = Arc::new(tokio::sync::Notify::new());
            let route = axum::Router::new().route(
                "/write",
                axum::routing::post({
                    let value = value.clone();
                    let began = began.clone();
                    let release = release.clone();
                    move || {
                        let value = value.clone();
                        let began = began.clone();
                        let release = release.clone();
                        async move {
                            began.notify_one();
                            release.notified().await;
                            value.store(1, Ordering::SeqCst);
                            StatusCode::OK
                        }
                    }
                }),
            );
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let server = Server::serve(listener, Arc::new(ShutdownSignal::new()), route).unwrap();
            let address = server.address;
            let client = tokio::spawn(async move {
                reqwest::Client::builder()
                    .no_proxy()
                    .timeout(Duration::from_millis(200))
                    .build()
                    .unwrap()
                    .post(format!("http://{address}/write"))
                    .send()
                    .await
            });
            tokio::time::timeout(TIMEOUT, began.notified())
                .await
                .unwrap();
            assert!(
                client.await.unwrap().is_err(),
                "client must time out before handler commits"
            );
            let stopping = server.shutdown.clone();
            let cleanup = tokio::spawn(async move {
                drain_then_restore(
                    server,
                    (),
                    async move {
                        assert_eq!(
                            value.load(Ordering::SeqCst),
                            1,
                            "restore ran before handler committed"
                        );
                        value.store(2, Ordering::SeqCst);
                        Ok(())
                    },
                    TIMEOUT,
                )
                .await
                .unwrap();
            });
            tokio::time::timeout(TIMEOUT, stopping.wait())
                .await
                .unwrap();
            release.notify_one();
            tokio::time::timeout(TIMEOUT, cleanup)
                .await
                .unwrap()
                .unwrap();
            drop(
                TcpListener::bind(address)
                    .await
                    .expect("port must be reusable"),
            );
        });
    }

    #[test]
    fn shutdown_timeout_retains_write_lock_until_handler_and_restore_finish() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            use std::sync::atomic::{AtomicU8, Ordering};
            let value = Arc::new(AtomicU8::new(0));
            let began = Arc::new(tokio::sync::Notify::new());
            let release = Arc::new(tokio::sync::Notify::new());
            let route = axum::Router::new().route(
                "/write",
                axum::routing::post({
                    let value = value.clone();
                    let began = began.clone();
                    let release = release.clone();
                    move || {
                        let value = value.clone();
                        let began = began.clone();
                        let release = release.clone();
                        async move {
                            began.notify_one();
                            release.notified().await;
                            value.store(1, Ordering::SeqCst);
                            StatusCode::OK
                        }
                    }
                }),
            );
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let server = Server::serve(listener, Arc::new(ShutdownSignal::new()), route).unwrap();
            let address = server.address;
            let client = tokio::spawn(async move {
                reqwest::Client::builder()
                    .no_proxy()
                    .timeout(TIMEOUT)
                    .build()
                    .unwrap()
                    .post(format!("http://{address}/write"))
                    .send()
                    .await
            });
            tokio::time::timeout(TIMEOUT, began.notified())
                .await
                .unwrap();
            let lock = Arc::new(tokio::sync::Mutex::new(()));
            let guard = lock.clone().lock_owned().await;
            let restored = value.clone();
            let result = drain_then_restore(
                server,
                guard,
                async move {
                    assert_eq!(restored.load(Ordering::SeqCst), 1);
                    restored.store(2, Ordering::SeqCst);
                    Ok(())
                },
                Duration::from_millis(20),
            )
            .await;
            assert!(result.unwrap_err().contains("cleanup is pending"));
            assert!(
                lock.try_lock().is_err(),
                "write ownership released before handler completion"
            );
            assert_eq!(value.load(Ordering::SeqCst), 0);
            release.notify_one();
            let _guard = tokio::time::timeout(TIMEOUT, lock.lock()).await.unwrap();
            assert_eq!(value.load(Ordering::SeqCst), 2);
            assert!(client.await.unwrap().is_ok());
            drop(
                TcpListener::bind(address)
                    .await
                    .expect("port released after background drain"),
            );
        });
    }

    #[test]
    fn probe_allowlist_excludes_non_probe_routes_and_methods() {
        for path in [HEALTH, CHILDREN, RENAME] {
            assert!(allowed("POST", path));
            assert!(!allowed("GET", path));
        }
        assert!(allowed("GET", WS));
        assert!(!allowed("POST", WS));
        for path in [
            "/",
            "/api/acp_connect",
            "/api/cli_start",
            "/api/health/",
            "/api/stop_web_server",
        ] {
            assert!(!allowed("POST", path));
        }
    }
}

