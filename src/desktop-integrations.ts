import { Notifications } from "nsh"
import { GlobalShortcut, Tray, Window } from "nsh/desktop"
import { Pet } from "./pet-overlay"

export async function setupDesktopIntegrations() {
  try {
    Tray.set({
      tooltip: "YoYoCode",
      onClick: () => Window.get("main")?.focus(),
      menu: [
        { label: "显示主窗口", onSelect: () => Window.get("main")?.focus() },
        { label: "桌面宠物", onSelect: showPet },
        { type: "separator" },
        { role: "quit" },
      ],
    })

    await GlobalShortcut.register("mod+shift+y", () => {
      Window.get("main")?.focus()
    })
  } catch {
    // headless 测试或非桌面平台上这些能力不可用，PoC 不因此失败。
  }
}

export function showPet() {
  Window.open(Pet, {
    id: "pet",
    title: "YoYoCode Pet",
    kind: "overlay",
    defaultSize: { width: 120, height: 48 },
  })
}

export async function notify(title: string, body: string) {
  try {
    const permission = await Notifications.requestPermission()
    if (permission !== "granted") return
    await Notifications.show({ id: `poc-${Date.now()}`, title, body })
  } catch {
    // 同上。
  }
}
