import { expect, open, test } from "nsh/test"

const desktop = { platform: "windows" as const, width: 1100, height: 1000 }

async function enterTitle(app: Awaited<ReturnType<typeof open>>, title: string) {
  await app.clear("id:conversation-title")
  if (title) await app.type("id:conversation-title", title)
  await app.press("text:保存会话标题")
}

test("events: read-only gate rejects writes without changing the list", async () => {
  const app = await open("../App.tsx", desktop)
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitFor("text:真实会话数: 2")
  await enterTitle(app, "Must not persist")
  await app.waitUntil(() => app.texts().some((text) => text.includes("writes are disabled")))
  expect(app.texts()).toContain("NSH fixture newest")
  expect(app.texts()).toContain("收到变更: 0")
})

test("events: rename persists and broadcasts, unsubscribe stops delivery, resume resyncs", async () => {
  const app = await open("../App.tsx", desktop)
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitFor("text:真实会话数: 2")
  await app.waitFor("text:实时同步已开启")
  const observer = await open("../App.tsx", desktop)
  await observer.press("text:读取真实会话（codeg_lib）")
  await observer.waitFor("text:真实会话数: 2")
  await enterTitle(app, "NSH event first")
  await app.waitFor("text:标题已保存")
  await app.waitUntil(() => app.texts().includes("NSH event first"))
  await app.waitFor("text:收到变更: 1")
  await observer.waitUntil(() => observer.texts().includes("NSH event first"))
  await observer.waitFor("text:收到变更: 1")
  expect(app.texts()).not.toContain("NSH fixture newest")

  await app.press("text:暂停实时同步")
  await app.waitFor("text:实时同步已暂停")
  await enterTitle(app, "NSH event paused")
  await app.waitFor("text:标题已保存")
  await observer.waitUntil(() => observer.texts().includes("NSH event paused"))
  await observer.waitFor("text:收到变更: 2")
  expect(app.texts()).toContain("NSH event first")
  expect(app.texts()).not.toContain("NSH event paused")
  expect(app.texts()).toContain("收到变更: 1")

  await app.press("text:恢复实时同步")
  await app.waitUntil(() => app.texts().includes("NSH event paused"))
  await enterTitle(app, "")
  await app.waitUntil(() => app.texts().some((text) => text.includes("title must contain")))
  expect(app.texts()).toContain("收到变更: 1")
  expect(app.texts()).toContain("NSH event paused")

  await enterTitle(app, "NSH fixture newest")
  await app.waitFor("text:标题已保存")
  await app.waitUntil(() => app.texts().includes("NSH fixture newest"))
  await app.waitFor("text:收到变更: 2")
  await observer.waitUntil(() => observer.texts().includes("NSH fixture newest"))
  await observer.waitFor("text:收到变更: 3")
})


test("events: rename persists while initial snapshot is pending without losing the event", async () => {
  let resolveInitial: ((value: string) => void) | undefined
  let first = true
  const row = (title: string) => JSON.stringify([{
    id: 4101, title, agent_type: "codex", updated_at: "2026-11-26T02:00:00Z",
  }])
  const slow = await open("../App.tsx", {
    ...desktop,
    modules: { "yoyocode-core": {
      "YoyocodeCore.listConversations": () => {
        if (!first) return row("NSH event during load")
        first = false
        return new Promise<string>((resolve) => { resolveInitial = resolve })
      },
    } },
  })
  const initialLoad = slow.press("text:读取真实会话（codeg_lib）")
  const writer = await open("../App.tsx", desktop)
  await writer.press("text:读取真实会话（codeg_lib）")
  await writer.waitFor("text:真实会话数: 2")
  try {
    await enterTitle(writer, "NSH event during load")
    await writer.waitUntil(() => writer.texts().includes("NSH event during load"))
    resolveInitial!(row("NSH fixture newest"))
    await initialLoad
    await slow.waitUntil(() => slow.texts().includes("NSH event during load"))
    expect(slow.texts()).not.toContain("NSH fixture newest")
  } finally {
    resolveInitial?.(row("NSH fixture newest"))
    await enterTitle(writer, "NSH fixture newest")
    await writer.waitUntil(() => writer.texts().includes("NSH fixture newest"))
  }
})
