import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
const require = createRequire(import.meta.url)
// This spike already requires the adjacent YoYoCode checkout; use its TS compiler.
const ts = require('../../YoYoCode/node_modules/typescript')
const source = readFileSync(new URL('../src/conversation-loader.ts', import.meta.url), 'utf8')
const code = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } }).outputText
const { createConversationLoader } = await import('data:text/javascript;base64,' + Buffer.from(code).toString('base64'))
function setup() {
  const pending = []
  const state = { rows: [{title:'original'}], status:'ready', generation:1, disposed:false }
  const load = createConversationLoader({
    read: () => new Promise((resolve, reject) => pending.push({resolve,reject})),
    generation: () => state.generation,
    disposed: () => state.disposed,
    loading: () => { state.status='loading' },
    apply: rows => { state.rows=rows; state.status='ready' },
    failed: () => { state.status='error' },
    cancelled: () => { state.status='ready' },
  })
  return { pending, state, load }
}

test('pause discards both a pending event response and its error', async () => {
  for (const fails of [false,true]) {
    const {pending,state,load}=setup()
    const request=load(1)
    state.generation++
    if (fails) pending[0].reject(new Error('late failure'))
    else pending[0].resolve(JSON.stringify([{title:'changed after pause'}]))
    await request
    assert.deepEqual(state.rows,[{title:'original'}])
    assert.equal(state.status,'ready')
  }
})

test('new event result wins over an earlier snapshot and disposed UI ignores results', async () => {
  const {pending,state,load}=setup()
  const initial=load()
  const event=load(1)
  pending[1].resolve(JSON.stringify([{title:'current'}]))
  await event
  pending[0].resolve(JSON.stringify([{title:'stale'}]))
  await initial
  assert.deepEqual(state.rows,[{title:'current'}])
  const closing=load(1)
  state.disposed=true
  pending[2].resolve(JSON.stringify([{title:'after close'}]))
  await closing
  assert.deepEqual(state.rows,[{title:'current'}])
})
