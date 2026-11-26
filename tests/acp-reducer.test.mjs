import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
const require = createRequire(import.meta.url)
const ts = require('../../YoYoCode/node_modules/typescript')
const source = readFileSync(new URL('../src/acp-reducer.ts', import.meta.url), 'utf8')
const code = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } }).outputText
const { createAcpReducerState, reduceAcpFrame, expectAcpSubscription, createAcpProbe } = await import('data:text/javascript;base64,' + Buffer.from(code).toString('base64'))
const textAt = (seq) => Array.from({ length: seq }, (_, i) => `synthetic-${i + 1}`).join('')
const envelope = (seq, connection_id = 'conn') => ({ seq, connection_id, type: 'content_delta', text: `synthetic-${seq}` })
const snapshot = (subscription_id, event_seq, text = textAt(event_seq), connection_id = 'conn') => ({ type: 'snapshot', subscription_id, connection_id, snapshot: { connection_id, live_message: text ? { content: [{ kind: 'text', text }] } : null }, event_seq })
const replay = (subscription_id, events, high_water_seq, connection_id = 'conn') => ({ type: 'replay', subscription_id, connection_id, events, high_water_seq })
const event = (subscription_id, seq, connection_id = 'conn') => ({ type: 'event', subscription_id, envelope: envelope(seq, connection_id) })
const frames = () => [snapshot('cold', 0), event('cold', 1), replay('replay', [envelope(2), envelope(3)], 3), event('replay', 4), snapshot('gap', 37), snapshot('expired', 167), snapshot('future', 167), event('future', 168)]
function run(items, subscription = 's') { return items.reduce(reduceAcpFrame, createAcpReducerState('conn', subscription)) }
function harness(onStop = () => {}) {
  assert.equal(typeof createAcpProbe, 'function', 'the production probe must guard callback generations and verify content')
  const listeners = [], updates = [], stops = []
  const probe = createAcpProbe((listener) => {
    const index = listeners.push(listener) - 1
    return () => { stops.push(index); onStop(listeners[index]) }
  }, (state) => updates.push(state), 'conn')
  return { probe, listeners, updates, stops }
}
function deliver(listener, items = frames()) { for (const frame of items) listener(JSON.stringify(frame)) }

test('snapshots hydrate, replace, and clear authoritative text instead of retaining stale deltas', () => {
  const before = run([snapshot('s', 0), event('s', 1)])
  const replaced = reduceAcpFrame(before, snapshot('s', 37, 'authoritative replacement'))
  assert.deepEqual(replaced.appliedTexts, ['authoritative replacement'])
  assert.deepEqual(reduceAcpFrame(replaced, snapshot('s', 38, '')).appliedTexts, [])
})

test('explicit subscription transitions recover exact seq168 content through snapshots, replay and live', () => {
  assert.equal(typeof expectAcpSubscription, 'function')
  let state = createAcpReducerState('conn', 'cold')
  for (const frame of frames()) {
    if (frame.type !== 'event') state = expectAcpSubscription(state, frame.subscription_id)
    state = reduceAcpFrame(state, frame)
    assert.equal(state.error, undefined)
  }
  assert.equal(state.appliedTexts.join(''), textAt(168))
  assert.equal(state.lastAppliedSeq, 168)
  assert.equal(state.frameCount, 8)
  assert.equal(state.snapshotCount, 4)
  assert.equal(state.replayEventCount, 2)
  assert.equal(state.liveEventCount, 3)
})

test('suppresses duplicate live events without moving cursor or content', () => {
  const base = run([snapshot('s', 0), event('s', 1)])
  assert.deepEqual(reduceAcpFrame(base, event('s', 1)), base)
})

test('counts only newly applied replay entries including duplicates inside one batch', () => {
  const base = run([snapshot('s', 0), event('s', 1)])
  const result = reduceAcpFrame(base, replay('s', [envelope(2), envelope(2), envelope(3)], 3))
  assert.equal(result.replayEventCount, 2)
  assert.equal(result.appliedTexts.join(''), textAt(3))
})

test('rejects gaps, connection mismatches and invalid high-water atomically', () => {
  const base = run([snapshot('s', 0), event('s', 1)])
  for (const [frame, reason] of [
    [event('s', 3), /gap/], [event('wrong', 2), /subscription/],
    [event('s', 2, 'other'), /connection/],
    [replay('s', [envelope(2), envelope(4)], 4), /gap/],
    [replay('s', [envelope(2)], 9), /high-water/],
  ]) {
    const result = reduceAcpFrame(base, frame)
    assert.equal(result.lastAppliedSeq, 1)
    assert.deepEqual(result.appliedTexts, base.appliedTexts)
    assert.match(result.error, reason)
  }
})

test('stale same-watermark snapshots and unsolicited replays cannot switch subscriptions', () => {
  const base = run([snapshot('future', 167)], 'future')
  for (const frame of [snapshot('expired', 167), replay('expired', [], 167)]) {
    const result = reduceAcpFrame(base, frame)
    assert.equal(result.subscriptionId, 'future')
    assert.match(result.error, /subscription/)
    assert.equal(result.lastAppliedSeq, 167)
  }
})

test('snapshot outer and body connection identities must agree', () => {
  const bad = snapshot('s', 1)
  bad.snapshot.connection_id = 'other'
  const result = reduceAcpFrame(createAcpReducerState('conn', 's'), bad)
  assert.match(result.error, /connection/)
  assert.equal(result.lastAppliedSeq, -1)
})

test('production probe validates every authoritative intermediate state and final seq168 text', () => {
  const h = harness()
  h.probe.start()
  deliver(h.listeners[0])
  const last = h.updates.at(-1)
  assert.equal(last.error, undefined)
  assert.equal(last.frameCount, 8)
  assert.equal(last.appliedTexts.join(''), textAt(168))
})

test('corrupted snapshots, missing or reordered deltas fail permanently instead of counting success', () => {
  const mutations = [
    (f) => { f[4].snapshot.live_message.content[0].text = 'CORRUPTED' },
    (f) => { f[1].envelope.text = 'CORRUPTED' },
    (f) => { delete f[1].envelope.text },
    (f) => { f[2].events.reverse() },
    (f) => { f.splice(1, 1) },
    (f) => { f[6] = snapshot('expired', 167) },
  ]
  for (const mutate of mutations) {
    const h = harness(), items = frames()
    mutate(items)
    h.probe.start()
    deliver(h.listeners[0], items)
    const failed = h.updates.at(-1)
    assert.ok(failed.error, 'payload corruption must not produce a success state')
    assert.ok(failed.frameCount < 8)
    deliver(h.listeners[0])
    assert.equal(h.updates.at(-1), failed, 'later good frames cannot erase a failed probe')
  }
})

test('restart invalidates queued callbacks before invoking the old native stop', () => {
  const h = harness((listener) => deliver(listener))
  h.probe.start()
  h.listeners[0](JSON.stringify(frames()[0]))
  h.probe.start()
  const before = h.updates.length
  deliver(h.listeners[0])
  assert.equal(h.updates.length, before)
  assert.deepEqual(h.stops, [0])
  deliver(h.listeners[1])
  assert.equal(h.updates.at(-1).lastAppliedSeq, 168)
  assert.equal(h.updates.at(-1).error, undefined)
})

test('dispose rejects already-queued callbacks and does not restart a disposed owner', () => {
  const h = harness((listener) => deliver(listener))
  h.probe.start()
  h.probe.dispose()
  const before = h.updates.length
  deliver(h.listeners[0])
  h.probe.start()
  assert.equal(h.updates.length, before)
  assert.equal(h.listeners.length, 1)
  assert.deepEqual(h.stops, [0])
})
