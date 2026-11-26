import { expect, open, test } from "nsh/test"

const desktop = { platform: "windows" as const, width: 1200, height: 1100 }

test("web: disabled probe is rejected without emitting changes", async () => {
  const app = await open("../App.tsx", desktop)
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitFor("text:真实会话数: 2")
  await app.press("text:验证本机 Web Service")
  await app.waitUntil(() => app.texts().some((text) => text.includes("web probe is disabled")))
  expect(app.texts()).toContain("收到变更: 0")
})

test("web: real HTTP auth and WebSocket events work then release the port", async () => {
  const app = await open("../App.tsx", desktop)
  await app.press("text:读取真实会话（codeg_lib）")
  await app.waitFor("text:真实会话数: 2")
  await app.press("text:验证本机 Web Service")
  await app.waitFor("text:Web 验证通过：认证、HTTP、WebSocket、停止与重启", { timeout: 25000 })
  await app.waitUntil(() => app.texts().includes("NSH fixture newest"))
  await app.waitFor("text:收到变更: 3")
  expect(app.texts()).not.toContain("NSH web probe 4101")
  expect(app.texts()).not.toContain("NSH native probe 4101")
})

