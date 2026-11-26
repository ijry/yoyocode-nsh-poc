import { expect, open, test } from "nsh/test"

test("PoC 2 initializes a disposable database through real migrations", async () => {
  const app = await open("../App.tsx", { platform: "windows", width: 1000, height: 760 })
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitFor("text:真实会话数: 0")
  expect(app.texts()).toContain("真实会话数: 0")
})
