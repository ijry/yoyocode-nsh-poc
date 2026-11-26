import { expect, open, test } from "nsh/test"

test("PoC 2 empty database clears sample rows and selection", async () => {
  const app = await open("../App.tsx", { platform: "windows", width: 1000, height: 760 })
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitFor("text:真实会话数: 0")
  expect(app.texts()).toContain("暂无会话")
  expect(app.texts()).toContain("选择一个会话")
  expect(app.texts()).not.toContain("迁移方案评审")
})
