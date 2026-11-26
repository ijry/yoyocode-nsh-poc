use std::sync::Arc;
use std::time::Duration;
use codeg_lib::acp::{AcpEvent, EventBusMetrics, EventEnvelope, SessionState};
use codeg_lib::web::ws_attach::attach_session;
use codeg_lib::models::agent::AgentType;
use codeg_lib::web::event_bridge::{emit_with_state, EventEmitter};
use nsh_core::prelude::*;
use tokio::sync::{oneshot, RwLock};

const CALLBACK_TIMEOUT: Duration = Duration::from_secs(3);
const CONNECTION_ID: &str = "nsh-acp-synthetic";

async fn send_frame(listener: &Callback<String>, cancelled: &mut oneshot::Receiver<()>, frame: codeg_lib::web::ws_attach::ServerMsg) -> bool {
    let Ok(payload) = serde_json::to_string(&frame) else { return false };
    let answer = listener.call_async(payload);
    tokio::select! {
        biased;
        _ = cancelled => false,
        result = tokio::time::timeout(CALLBACK_TIMEOUT, answer) => matches!(result, Ok(Ok(()))),
    }
}

async fn emit_synthetic(state: &Arc<RwLock<SessionState>>, seq: u64) {
    emit_with_state(state, &EventEmitter::Noop, AcpEvent::ContentDelta {
        text: format!("synthetic-{seq}"), parent_tool_use_id: None,
    }).await;
}

async fn send_live(listener: &Callback<String>, cancelled: &mut oneshot::Receiver<()>, subscription_id: &str, receiver: &mut tokio::sync::broadcast::Receiver<Arc<EventEnvelope>>) -> bool {
    let Ok(envelope) = receiver.recv().await else { return false };
    send_frame(listener, cancelled, codeg_lib::web::ws_attach::ServerMsg::Event {
        subscription_id: subscription_id.to_string(), envelope,
    }).await
}

async fn run(listener: Callback<String>, mut cancelled: oneshot::Receiver<()>) {
    let state = Arc::new(RwLock::new(SessionState::new(
        CONNECTION_ID.to_string(), AgentType::ClaudeCode, None, "nsh-acp-probe".to_string(), None,
    )));
    let metrics = Arc::new(EventBusMetrics::default());
    let Ok(cold) = attach_session(state.clone(), &metrics, "cold".to_string(), None).await else { return };
    if !send_frame(&listener, &mut cancelled, cold.initial_msg).await { return }
    emit_synthetic(&state, 1).await;
    let mut cold_receiver = cold.receiver;
    if !send_live(&listener, &mut cancelled, "cold", &mut cold_receiver).await { return }
    emit_synthetic(&state, 2).await;
    emit_synthetic(&state, 3).await;
    let Ok(replay) = attach_session(state.clone(), &metrics, "replay".to_string(), Some(1)).await else { return };
    if !send_frame(&listener, &mut cancelled, replay.initial_msg).await { return }
    emit_synthetic(&state, 4).await;
    let mut replay_receiver = replay.receiver;
    if !send_live(&listener, &mut cancelled, "replay", &mut replay_receiver).await { return }
    for seq in 5..=37 { emit_synthetic(&state, seq).await; }
    let Ok(gap) = attach_session(state.clone(), &metrics, "gap".to_string(), Some(4)).await else { return };
    if !send_frame(&listener, &mut cancelled, gap.initial_msg).await { return }
    for seq in 38..=167 { emit_synthetic(&state, seq).await; }
    let Ok(expired) = attach_session(state.clone(), &metrics, "expired".to_string(), Some(0)).await else { return };
    if !send_frame(&listener, &mut cancelled, expired.initial_msg).await { return }
    let Ok(future) = attach_session(state.clone(), &metrics, "future".to_string(), Some(200)).await else { return };
    if !send_frame(&listener, &mut cancelled, future.initial_msg).await { return }
    emit_synthetic(&state, 168).await;
    let mut future_receiver = future.receiver;
    let _ = send_live(&listener, &mut cancelled, "future", &mut future_receiver).await;
}

pub fn start(listener: Callback<String>, cx: CallCx<'_>) -> Stop {
    let (cancel, cancelled) = oneshot::channel();
    cx.start(run(listener, cancelled));
    Stop::new(move || { let _ = cancel.send(()); })
}
