#[cfg(feature = "use-codeg-lib")]
mod web_probe;
#[cfg(feature = "use-codeg-lib")]
mod acp_probe;

#[cfg(feature = "use-codeg-lib")]
mod events;

use std::path::{Path, PathBuf};

use nsh_core::prelude::*;

const APP_ID: &str = "app.yoyocode";
const LEGACY_ID: &str = "app.codeg";
const VARIANT_FILE: &str = "install-variant.json";
const NSH_UPDATE_URL: &str = "https://getmcode.lingyun.net/yoyocode-nsh/latest.json";

fn platform_data_dir() -> Option<PathBuf> {
    dirs::data_dir()
}

#[cfg(not(feature = "use-codeg-lib"))]
fn fallback_data_dir() -> PathBuf {
    platform_data_dir()
        .map(|p| p.join(APP_ID))
        .unwrap_or_else(|| PathBuf::from(APP_ID))
}

#[cfg(feature = "use-codeg-lib")]
fn fallback_data_dir() -> PathBuf {
    codeg_lib::paths::desktop_data_dir(None, platform_data_dir().as_deref(), APP_ID)
        .unwrap_or_else(|| PathBuf::from(APP_ID))
}

fn absolutize(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    }
}

fn legacy_data_dir() -> Option<PathBuf> {
    platform_data_dir().map(|p| p.join(LEGACY_ID))
}

/// 一次性迁移：旧 id (app.codeg) 的目录整体搬到新 id (app.yoyocode)。
/// 只在未显式设置 CODEG_DATA_DIR、且新目录不存在、旧目录存在时执行。
fn migrate_legacy(new_dir: &Path) {
    if new_dir.exists() {
        return;
    }
    if std::env::var_os("CODEG_DATA_DIR")
        .filter(|s| !s.is_empty())
        .is_some()
    {
        return;
    }
    let Some(old_dir) = legacy_data_dir() else {
        return;
    };
    if !old_dir.exists() {
        return;
    }
    if let Some(parent) = new_dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // 两者在同一父目录（Windows Roaming AppData 或 macOS Application Support）下，
    // rename 是原子操作，避免半搬迁状态。
    let _ = std::fs::rename(&old_dir, new_dir);
}

// Capture before shared_data_dir publishes its fallback to the environment:
// publishing a default must never count as explicit write authorization.
fn configured_data_dir() -> Option<&'static PathBuf> {
    static CONFIGURED: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    CONFIGURED
        .get_or_init(|| {
            std::env::var_os("CODEG_DATA_DIR")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        })
        .as_ref()
}

/// 与 Tauri 版完全相同的解析顺序：CODEG_DATA_DIR 优先，否则平台数据目录加 identifier。
fn shared_data_dir() -> PathBuf {
    if let Some(custom) = configured_data_dir() {
        let dir = absolutize(custom);
        std::env::set_var("CODEG_DATA_DIR", &dir);
        return dir;
    }
    let dir = absolutize(&fallback_data_dir());
    migrate_legacy(&dir);
    // 让后续所有 _core 逻辑通过环境变量读到同一份权威路径。
    std::env::set_var("CODEG_DATA_DIR", &dir);
    dir
}

fn variant_file(dir: &Path) -> PathBuf {
    dir.join(VARIANT_FILE)
}

fn read_variant(dir: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(variant_file(dir)) else {
        return "unknown".to_string();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return "unknown".to_string();
    };
    value
        .get("variant")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string()
}

#[cfg(feature = "use-codeg-lib")]
static DB: tokio::sync::OnceCell<codeg_lib::db::AppDatabase> = tokio::sync::OnceCell::const_new();

/// 复用现有 AppDatabase 初始化（迁移 + 连接池），并缓存单例。
#[cfg(feature = "use-codeg-lib")]
async fn shared_database() -> Result<&'static codeg_lib::db::AppDatabase, String> {
    DB.get_or_try_init(|| codeg_lib::db::init_database(shared_data_dir(), "0.49.0"))
        .await
        .map_err(|e| e.to_string())
}
// The bridge future can be cancelled on NSH's engine thread. SQLx futures must
// be polled AND dropped on Tokio, including when a surface closes mid-query.
#[cfg(feature = "use-codeg-lib")]
async fn database_task<F>(future: F) -> Result<String, String>
where
    F: std::future::Future<Output = Result<String, String>> + Send + 'static,
{
    tokio::spawn(future)
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(feature = "use-codeg-lib")]
static WRITES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[cfg(feature = "use-codeg-lib")]
async fn rename_persisted(conversation_id: i32, title: String) -> Result<String, String> {
    let db = shared_database().await?;
    codeg_lib::db::service::conversation_service::get_by_id(&db.conn, conversation_id)
        .await
        .map_err(|error| error.to_string())?;
    codeg_lib::commands::conversations::update_conversation_title_core(
        &db.conn,
        conversation_id,
        title,
    )
    .await
    .map_err(|error| error.to_string())?;
    let summary =
        codeg_lib::db::service::conversation_service::get_by_id(&db.conn, conversation_id)
            .await
            .map_err(|error| error.to_string())?;
    codeg_lib::web::event_bridge::emit_event(
        &events::shared_events().emitter,
        codeg_lib::web::event_bridge::CONVERSATION_CHANGED_EVENT,
        codeg_lib::web::event_bridge::ConversationChange::Upsert {
            summary: Box::new(summary),
        },
    );
    Ok(String::new())
}

/// PoC 0 的原生模块：暴露数据目录解析、变体标记与更新通道隔离。
#[module]
pub struct YoyocodeCore;

#[module]
impl YoyocodeCore {
    /// 一次性返回所有探针数据，供 TSX 渲染。
    pub async fn probe() -> Result<String, String> {
        blocking(move || {
            let dir = shared_data_dir();
            let variant = read_variant(&dir);
            let legacy_dir = legacy_data_dir();
            let legacy_still_exists = legacy_dir.as_ref().map(|p| p.exists()).unwrap_or(false);
            let payload = serde_json::json!({
                "dataDir": dir.to_string_lossy().to_string(),
                "variant": variant,
                "canCheckUpdates": variant == "nsh",
                "updateChannel": NSH_UPDATE_URL,
                "legacyDir": legacy_dir.map(|p| p.to_string_lossy().to_string()),
                "legacyStillExists": legacy_still_exists
            });
            Ok::<_, String>(payload.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// 由安装流程（或 PoC 中的按钮）写入标记。
    pub async fn mark_variant(variant: String) -> Result<(), String> {
        blocking(move || {
            let dir = shared_data_dir();
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let body = serde_json::json!({ "variant": variant }).to_string();
            std::fs::write(variant_file(&dir), body).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// 只有标记为本变体时才允许检查更新。
    pub async fn can_check_updates() -> Result<bool, String> {
        blocking(move || Ok::<_, String>(read_variant(&shared_data_dir()) == "nsh"))
            .await
            .map_err(|e| e.to_string())?
    }

    /// 本变体专属更新清单地址；Tauri 版仍是 GitHub 上的 latest.json。
    pub async fn update_channel() -> Result<String, String> {
        Ok(NSH_UPDATE_URL.to_string())
    }

    /// 解析后的权威数据目录。
    pub async fn shared_data_dir() -> Result<String, String> {
        blocking(move || Ok::<_, String>(shared_data_dir().to_string_lossy().to_string()))
            .await
            .map_err(|e| e.to_string())?
    }

    /// Subscribe before loading the initial list. The returned function stops
    /// delivery and is also tied to the JS owner's lifetime by NSH Stop.
    #[cfg(feature = "use-codeg-lib")]
    pub fn on_conversation_change(listener: Callback<String>, cx: CallCx<'_>) -> Stop {
        let mut receiver = events::shared_events().broadcaster.subscribe();
        let (cancel, mut cancelled) = tokio::sync::oneshot::channel::<()>();
        let active = std::rc::Rc::new(std::cell::Cell::new(true));
        let listening = active.clone();
        cx.start(async move {
            loop {
                let change = tokio::select! {
                    biased;
                    _ = &mut cancelled => break,
                    change = events::next_change(&mut receiver) => change,
                };
                let Some(change) = change else { break };
                if !listening.get() {
                    break;
                }
                // Await the callback to bound in-flight work; overflow is resynced.
                let result = tokio::select! {
                    biased;
                    _ = &mut cancelled => break,
                    result = listener.call_async(change) => result,
                };
                if result.is_err() {
                    break;
                }
            }
        });
        Stop::new(move || {
            active.set(false);
            let _ = cancel.send(());
        })
    }

    /// PoC-only write sample. Accepted writes finish on Tokio even if the UI
    /// closes; callers must not interpret cancellation as rollback.
    #[cfg(feature = "use-codeg-lib")]
    pub async fn rename_conversation(conversation_id: i32, title: String) -> Result<(), String> {
        events::validate_write(
            std::env::var("CODEG_NSH_POC_WRITES").as_deref() == Ok("1"),
            configured_data_dir().map(PathBuf::as_path),
            conversation_id,
            &title,
        )?;
        database_task(async move {
            let _write = WRITES.lock().await;
            rename_persisted(conversation_id, title).await
        })
        .await
        .map(|_| ())
    }

    /// Stream a synthetic ACP snapshot/replay sequence through the native callback.
    #[cfg(feature = "use-codeg-lib")]
    pub fn acp_snapshot_replay_probe(listener: Callback<String>, cx: CallCx<'_>) -> Stop {
        acp_probe::start(listener, cx)
    }

    /// Run a short-lived loopback-only HTTP/WS probe on an isolated fixture.
    #[cfg(feature = "use-codeg-lib")]
    pub async fn web_probe(conversation_id: i32) -> Result<String, String> {
        if std::env::var("CODEG_NSH_POC_WEB").as_deref() != Ok("1") {
            return Err("web probe is disabled; use the isolated validation script".into());
        }
        events::validate_write(
            std::env::var("CODEG_NSH_POC_WRITES").as_deref() == Ok("1"),
            configured_data_dir().map(PathBuf::as_path),
            conversation_id,
            "web probe",
        )?;
        database_task(web_probe::run(conversation_id)).await
    }

    /// Read one conversation's persisted summary, not its message transcript.
    #[cfg(feature = "use-codeg-lib")]
    pub async fn get_conversation(conversation_id: i32) -> Result<String, String> {
        database_task(async move {
            let db = shared_database().await?;
            let row =
                codeg_lib::db::service::conversation_service::get_by_id(&db.conn, conversation_id)
                    .await
                    .map_err(|e| e.to_string())?;
            serde_json::to_string(&row).map_err(|e| e.to_string())
        })
        .await
    }

    /// 复用 codeg_lib 的 conversation_service 读取真实 SQLite 会话。
    #[cfg(feature = "use-codeg-lib")]
    pub async fn list_conversations() -> Result<String, String> {
        database_task(async move {
            let db = shared_database().await?;
            let rows = codeg_lib::db::service::conversation_service::list_all(
                &db.conn, None, None, None, None, None, false,
            )
            .await
            .map_err(|e| e.to_string())?;
            serde_json::to_string(&rows).map_err(|e| e.to_string())
        })
        .await
    }
}

#[native_module("yoyocode-core")]
fn native(registry: &mut Registry) {
    registry.module::<YoyocodeCore>();
}

#[cfg(all(test, feature = "use-codeg-lib"))]
mod tests {
    use super::database_task;
    use std::{
        future::Future,
        sync::mpsc,
        task::{Context, Poll, Waker},
        time::Duration,
    };

    #[test]
    fn cancelled_bridge_keeps_database_cleanup_on_tokio() {
        struct TokioDrop(mpsc::Sender<bool>);
        impl Drop for TokioDrop {
            fn drop(&mut self) {
                let _ = self.0.send(tokio::runtime::Handle::try_current().is_ok());
            }
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (drop_tx, drop_rx) = mpsc::channel();
        let mut bridge = Box::pin(database_task(async move {
            let _guard = TokioDrop(drop_tx);
            started_tx.send(()).unwrap();
            std::future::pending::<Result<String, String>>().await
        }));
        {
            let _entered = runtime.enter();
            let mut context = Context::from_waker(Waker::noop());
            assert!(matches!(bridge.as_mut().poll(&mut context), Poll::Pending));
        }
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        // Simulate a surface's engine cancelling the bridge outside Tokio.
        drop(bridge);
        drop(runtime);
        assert!(
            drop_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            "database future was dropped outside Tokio"
        );
    }
}
