import { expect, open, test } from "nsh/test"

const desktop = { platform: "windows" as const, width: 1200, height: 1100 }

test("ACP snapshot replay bridge applies snapshots, replay, and live events", async () => {
  const app = await open("../App.tsx", desktop)
  await app.press("text:验证 ACP Snapshot/Replay")
  await app.waitFor("text:ACP 验证通过：快照 4、重放 2、实时 3，游标 168（正文逐帧校验通过）", { timeout: 25000 })
  expect(app.texts()).not.toContain("ACP 验证失败")
})


test("ACP controls and result stay reachable in the established small viewport", async () => {
  const app = await open("../App.tsx", { ...desktop, width: 1000, height: 760 })
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitFor("text:真实会话数: 0")
  await app.scroll("text:读取真实会话（codeg_lib）", 800)
  await app.press("text:验证 ACP Snapshot/Replay")
  await app.waitFor("text:ACP 验证通过：快照 4、重放 2、实时 3，游标 168（正文逐帧校验通过）", { timeout: 25000 })
})
