// This PoC reduces main-thread text only, not the full ACP/tool/permission UI.
export type AcpEnvelope = {
  seq: number
  connection_id: string
  type: string
  text?: string
}
type AcpSnapshot = {
  connection_id: string
  live_message: { content: { kind: string; text?: string }[] } | null
}
export type AcpFrame =
  | { type: "snapshot"; subscription_id: string; connection_id: string; snapshot: AcpSnapshot; event_seq: number }
  | { type: "replay"; subscription_id: string; connection_id: string; events: AcpEnvelope[]; high_water_seq: number }
  | { type: "event"; subscription_id: string; envelope: AcpEnvelope }
export type AcpReducerState = {
  connectionId: string
  subscriptionId: string
  lastAppliedSeq: number
  frameCount: number
  snapshotCount: number
  replayEventCount: number
  liveEventCount: number
  appliedTexts: string[]
  error?: string
}
export function createAcpReducerState(connectionId: string, subscriptionId = "cold"): AcpReducerState {
  return { connectionId, subscriptionId, lastAppliedSeq: -1, frameCount: 0, snapshotCount: 0, replayEventCount: 0, liveEventCount: 0, appliedTexts: [] }
}
// Only the caller's attach intent authorizes a new subscription, never an incoming frame.
export function expectAcpSubscription(state: AcpReducerState, subscriptionId: string): AcpReducerState {
  return { ...state, subscriptionId }
}
function invalid(state: AcpReducerState, error: string): AcpReducerState {
  return { ...state, error }
}
function checkConnection(state: AcpReducerState, id: string): string | undefined {
  return id === state.connectionId ? undefined : `mismatched connection: ${id}`
}
function applyEnvelope(state: AcpReducerState, envelope: AcpEnvelope): AcpReducerState {
  return envelope.type !== "content_delta" || envelope.text === undefined
    ? state
    : { ...state, appliedTexts: [...state.appliedTexts, envelope.text] }
}
export function reduceAcpFrame(state: AcpReducerState, frame: AcpFrame): AcpReducerState {
  if (state.subscriptionId !== frame.subscription_id) {
    return invalid(state, `mismatched subscription: ${frame.subscription_id}`)
  }
  if (frame.type === "snapshot") {
    const error = checkConnection(state, frame.connection_id) || checkConnection(state, frame.snapshot?.connection_id)
    if (error) return invalid(state, error)
    if (frame.event_seq < state.lastAppliedSeq) return invalid(state, `snapshot moved backwards: ${frame.event_seq}`)
    const appliedTexts = frame.snapshot.live_message?.content
      .filter((block) => block.kind === "text" && typeof block.text === "string")
      .map((block) => block.text as string) ?? []
    return { ...state, lastAppliedSeq: frame.event_seq, frameCount: state.frameCount + 1, snapshotCount: state.snapshotCount + 1, appliedTexts, error: undefined }
  }
  if (frame.type === "replay") {
    const error = checkConnection(state, frame.connection_id)
    if (error) return invalid(state, error)
    let next = state
    let cursor = state.lastAppliedSeq
    let applied = 0
    for (const envelope of frame.events) {
      const envelopeError = checkConnection(state, envelope.connection_id)
      if (envelopeError) return invalid(state, envelopeError)
      if (envelope.seq <= cursor) continue
      if (envelope.seq !== cursor + 1) return invalid(state, `replay gap at ${envelope.seq}, expected ${cursor + 1}`)
      next = applyEnvelope(next, envelope)
      cursor = envelope.seq
      applied++
    }
    if (frame.high_water_seq !== cursor) return invalid(state, `replay high-water mismatch: ${frame.high_water_seq}`)
    return { ...next, lastAppliedSeq: cursor, frameCount: state.frameCount + 1, replayEventCount: state.replayEventCount + applied, error: undefined }
  }
  const error = checkConnection(state, frame.envelope.connection_id)
  if (error) return invalid(state, error)
  if (frame.envelope.seq <= state.lastAppliedSeq) return state
  if (frame.envelope.seq !== state.lastAppliedSeq + 1) return invalid(state, `event gap at ${frame.envelope.seq}, expected ${state.lastAppliedSeq + 1}`)
  const next = applyEnvelope(state, frame.envelope)
  return { ...next, lastAppliedSeq: frame.envelope.seq, frameCount: state.frameCount + 1, liveEventCount: state.liveEventCount + 1, error: undefined }
}

const probeSteps = [
  { type: "snapshot", subscriptionId: "cold", seq: 0 },
  { type: "event", subscriptionId: "cold", seq: 1 },
  { type: "replay", subscriptionId: "replay", seq: 3 },
  { type: "event", subscriptionId: "replay", seq: 4 },
  { type: "snapshot", subscriptionId: "gap", seq: 37 },
  { type: "snapshot", subscriptionId: "expired", seq: 167 },
  { type: "snapshot", subscriptionId: "future", seq: 167 },
  { type: "event", subscriptionId: "future", seq: 168 },
] as const

// The UI and Node regressions use this same owner/generation/content guard.
// Native Stop/timeout can abandon an answer, but cannot revoke a queued JS call.
export function createAcpProbe(
  startNative: (listener: (raw: string) => void) => () => void,
  onState: (state: AcpReducerState) => void,
  connectionId = "nsh-acp-synthetic"
) {
  let generation = 0
  let disposed = false
  let stop: (() => void) | undefined
  return {
    start() {
      if (disposed) return
      const current = ++generation
      const previous = stop
      stop = undefined
      previous?.()
      let state = createAcpReducerState(connectionId, "cold")
      let failed = false
      onState(state)
      const fail = (error: unknown) => {
        if (disposed || current !== generation || failed) return
        failed = true
        state = invalid(state, String(error))
        onState(state)
        const end = stop
        stop = undefined
        end?.()
      }
      try {
        const end = startNative((raw) => {
          if (disposed || current !== generation || failed) return
          try {
            const frame = JSON.parse(raw) as AcpFrame
            const step = probeSteps[state.frameCount]
            if (!step || frame.type !== step.type || frame.subscription_id !== step.subscriptionId) {
              throw new Error("unexpected ACP probe frame or subscription")
            }
            const expected = frame.type === "event" ? state : expectAcpSubscription(state, step.subscriptionId)
            const next = reduceAcpFrame(expected, frame)
            if (next.error) throw new Error(next.error)
            if (next.lastAppliedSeq !== step.seq) throw new Error(`unexpected ACP probe cursor: ${next.lastAppliedSeq}`)
            const content = Array.from({ length: step.seq }, (_, i) => `synthetic-${i + 1}`).join("")
            if (next.appliedTexts.join("") !== content) throw new Error(`ACP content mismatch at seq ${step.seq}`)
            state = next
            onState(state)
          } catch (error) {
            fail(error)
          }
        })
        if (disposed || current !== generation || failed) end()
        else stop = end
      } catch (error) {
        fail(error)
      }
    },
    dispose() {
      if (disposed) return
      disposed = true
      generation++
      const end = stop
      stop = undefined
      end?.()
    },
  }
}
