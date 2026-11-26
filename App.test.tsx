import { expect, open, test } from "nsh/test"

const desktop = { platform: "windows" as const, width: 1000, height: 760 }

test("PoC 1 UI skeleton", async () => {
  const app = await open("./App.tsx", desktop)
  await app.waitFor("text:YoYoCode")
  expect(app.texts()).toContain("会话")
  expect(app.texts()).toContain("发送测试通知")
  expect(app.texts()).toContain("打开桌面宠物（overlay）")
})

test("PoC 2 loads the real SQLite list and selected conversation detail", async () => {
  const app = await open("./App.tsx", desktop)
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitFor("text:真实会话数: 2")
  expect(app.texts()).toContain("NSH fixture newest")
  expect(app.texts()).toContain("NSH fixture older")
  expect(app.texts()).not.toContain("NSH fixture deleted")
  expect(app.texts()).not.toContain("NSH fixture deleted folder")
  expect(app.texts()).not.toContain("NSH fixture delegate")
  expect(app.texts()).not.toContain("NSH fixture loop")
  expect(app.texts()).not.toContain("迁移方案评审")
  await app.waitFor("text:会话 #4101 · completed · 7 条消息")
  await app.press("text:NSH fixture older")
  await app.waitFor("text:会话 #4102 · in_progress · 3 条消息")
})

test("PoC 2 exposes a bridge error without replacing the current list", async () => {
  const app = await open("./App.tsx", {
    ...desktop,
    modules: {
      "yoyocode-core": {
        "YoyocodeCore.listConversations": () => { throw new Error("fixture database unavailable") },
      },
    },
  })
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitUntil(() => app.texts().some((text) => text.startsWith("读取失败:")))
  expect(app.texts().some((text) => text.includes("fixture database unavailable"))).toBe(true)
  expect(app.texts()).toContain("迁移方案评审")
})


test("PoC 2 refresh keeps selection and displays fresh detail", async () => {
  let reads = 0
  const app = await open("./App.tsx", {
    ...desktop,
    modules: {
      "yoyocode-core": {
        "YoyocodeCore.listConversations": () => {
          reads++
          return JSON.stringify([
            { id: 1, title: "First", agent_type: "codex", updated_at: "now" },
            { id: 2, title: "Second", agent_type: "codex", updated_at: "now" },
          ])
        },
        "YoyocodeCore.getConversation": (id: number) => JSON.stringify({
          id, status: "completed", message_count: reads === 1 ? 3 : 9,
        }),
      },
    },
  })
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitFor("text:会话 #1 · completed · 3 条消息")
  await app.press("text:Second")
  await app.waitFor("text:会话 #2 · completed · 3 条消息")
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitFor("text:会话 #2 · completed · 9 条消息")
})
