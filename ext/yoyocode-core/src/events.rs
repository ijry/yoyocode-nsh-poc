use std::{
    path::Path,
    sync::{Arc, OnceLock},
};

use codeg_lib::{
    acp::{EventBusMetrics, InternalEventBus},
    web::event_bridge::{EventEmitter, WebEvent, WebEventBroadcaster, CONVERSATION_CHANGED_EVENT},
};
use tokio::sync::broadcast::{self, error::RecvError};

pub struct Events {
    pub broadcaster: Arc<WebEventBroadcaster>,
    pub emitter: EventEmitter,
}

pub fn shared_events() -> &'static Events {
    static EVENTS: OnceLock<Events> = OnceLock::new();
    EVENTS.get_or_init(|| {
        let broadcaster = Arc::new(WebEventBroadcaster::new());
        let bus = Arc::new(InternalEventBus::new(Arc::new(EventBusMetrics::default())));
        let emitter = EventEmitter::web_only(broadcaster.clone(), bus);
        Events {
            broadcaster,
            emitter,
        }
    })
}

// Bounded broadcaster overflow is a resync request, never silent event loss.
// Other channels must not leak into this conversation-only subscription.
pub async fn next_change(receiver: &mut broadcast::Receiver<WebEvent>) -> Option<String> {
    loop {
        match receiver.recv().await {
            Ok(event) if event.channel == CONVERSATION_CHANGED_EVENT => {
                return Some(event.payload.to_string());
            }
            Ok(_) => continue,
            Err(RecvError::Lagged(_)) => return Some(r#"{"kind":"resync"}"#.into()),
            Err(RecvError::Closed) => return None,
        }
    }
}

pub fn validate_write(
    enabled: bool,
    data_dir: Option<&Path>,
    id: i32,
    title: &str,
) -> Result<(), String> {
    if !enabled || !data_dir.is_some_and(Path::is_absolute) {
        return Err("PoC writes are disabled; set CODEG_NSH_POC_WRITES=1 and an absolute CODEG_DATA_DIR for disposable data".into());
    }
    if id <= 0 {
        return Err("conversation id must be positive".into());
    }
    if title.trim().is_empty() || title.chars().count() > 200 {
        return Err("title must contain 1 to 200 characters".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use codeg_lib::web::event_bridge::{emit_event, ConversationChange};

    #[test]
    fn existing_emitter_delivers_only_conversation_channel() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let events = shared_events();
            let mut receiver = events.broadcaster.subscribe();
            emit_event(
                &events.emitter,
                "other://event",
                serde_json::json!({"ignored": true}),
            );
            emit_event(
                &events.emitter,
                CONVERSATION_CHANGED_EVENT,
                ConversationChange::Deleted { id: 42 },
            );
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(
                    &next_change(&mut receiver).await.unwrap()
                )
                .unwrap(),
                serde_json::json!({"kind":"deleted", "id":42})
            );
        });
    }

    #[test]
    fn lag_requests_resync_and_closed_receiver_finishes() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let (sender, mut receiver) = broadcast::channel(1);
            for id in 1..=2 {
                sender
                    .send(WebEvent {
                        channel: CONVERSATION_CHANGED_EVENT.into(),
                        payload: Arc::new(serde_json::json!({"id":id})),
                    })
                    .unwrap();
            }
            assert_eq!(
                next_change(&mut receiver).await.as_deref(),
                Some(r#"{"kind":"resync"}"#)
            );
            assert_eq!(
                next_change(&mut receiver).await.as_deref(),
                Some(r#"{"id":2}"#)
            );
            drop(sender);
            assert!(next_change(&mut receiver).await.is_none());
        });
    }

    #[test]
    fn write_gate_rejects_implicit_paths_and_invalid_titles() {
        let absolute = std::env::temp_dir();
        assert!(validate_write(false, Some(&absolute), 1, "title").is_err());
        assert!(validate_write(true, None, 1, "title").is_err());
        assert!(validate_write(true, Some(Path::new("relative")), 1, "title").is_err());
        assert!(validate_write(true, Some(&absolute), 0, "title").is_err());
        assert!(validate_write(true, Some(&absolute), 1, "  ").is_err());
        assert!(validate_write(true, Some(&absolute), 1, &"界".repeat(201)).is_err());
        assert!(validate_write(true, Some(&absolute), 1, &"界".repeat(200)).is_ok());
    }
}
