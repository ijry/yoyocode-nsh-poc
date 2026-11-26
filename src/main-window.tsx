import { cleanup, computed, signal, Scroll, Text, View } from "nsh"
import { Input } from "nsh/base"
import { Window } from "nsh/desktop"
import { YoyocodeCore } from "yoyocode-core"
import { notify, showPet } from "./desktop-integrations"
import { createConversationLoader } from "./conversation-loader"
import { createAcpProbe } from "./acp-reducer"
import { sampleConversations } from "./sample-data"
import type { Conversation, DbConversationSummary } from "./types"

export function MainWindow() {
  const conversations = signal<Conversation[]>(sampleConversations)
  const selectedId = signal(sampleConversations[0]?.id ?? "")
  const selected = computed(() => conversations().find((c) => c.id === selectedId()))
  const probeText = signal("检测中…")
  const realDbText = signal("未读取")
  const detailText = signal("")
  const draftTitle = signal("")
  const saveText = signal("")
  const webText = signal("")
  const acpText = signal("未验证")
  let probing = false
  const syncEnabled = signal(false)
  const eventCount = signal(0)
  let stopEvents: (() => void) | undefined
  let eventGeneration = 0
  let databaseLoaded = false
  let databaseRequested = false
  let saving = false
  let detailRequest = 0
  let disposed = false
  cleanup(() => {
    disposed = true
    eventGeneration++
    stopEvents?.()
    acpProbe.dispose()
  })

  async function selectConversation(conversation: Conversation | undefined) {
    const request = ++detailRequest
    const changed = selectedId() !== (conversation?.id ?? "")
    selectedId.set(conversation?.id ?? "")
    if (changed) draftTitle.set(conversation?.title ?? "")
    detailText.set("")
    if (conversation?.databaseId === undefined) return
    detailText.set("读取详情中…")
    try {
      const raw = await YoyocodeCore.getConversation(conversation.databaseId)
      if (disposed || request !== detailRequest) return
      const row = JSON.parse(raw) as DbConversationSummary
      detailText.set(`会话 #${row.id} · ${row.status} · ${row.message_count} 条消息`)
    } catch (error) {
      if (!disposed && request === detailRequest) {
        detailText.set(`详情读取失败: ${String(error)}`)
      }
    }
  }

  const loadSnapshot = createConversationLoader<DbConversationSummary>({
    read: () => YoyocodeCore.listConversations(),
    generation: () => eventGeneration,
    disposed: () => disposed,
    loading: () => realDbText.set("读取中…"),
    apply: (rows) => {
      const items: Conversation[] = rows.map((row) => ({
        id: String(row.id), databaseId: row.id,
        title: row.title ?? "未命名会话", agent: row.agent_type, updated: row.updated_at,
      }))
      const next = items.find((item) => item.id === selectedId()) ?? items[0]
      databaseLoaded = true
      conversations.set(items)
      realDbText.set(`真实会话数: ${items.length}`)
      void selectConversation(next)
    },
    failed: (error) => realDbText.set(`读取失败: ${String(error)}`),
    cancelled: () => realDbText.set(databaseLoaded ? `真实会话数: ${conversations().length}` : "未读取"),
  })

  async function loadConversations(sourceGeneration?: number) {
    databaseRequested = true
    await loadSnapshot(sourceGeneration)
  }

  function subscribeChanges() {
    stopEvents?.()
    const generation = ++eventGeneration
    stopEvents = YoyocodeCore.onConversationChange(async () => {
      if (disposed || generation !== eventGeneration) return
      eventCount.set(eventCount() + 1)
      if (databaseRequested) await loadConversations(generation)
    })
    syncEnabled.set(true)
  }

  function toggleSync() {
    if (syncEnabled()) {
      eventGeneration++
      stopEvents?.()
      stopEvents = undefined
      syncEnabled.set(false)
    } else {
      subscribeChanges()
      // Snapshot after subscribe closes the pause gap without losing new events.
      if (databaseRequested) void loadConversations(eventGeneration)
    }
  }

  async function saveTitle() {
    const id = selected()?.databaseId
    if (id === undefined || saving) return
    saving = true
    saveText.set("保存中…")
    try {
      await YoyocodeCore.renameConversation(id, draftTitle())
      if (!disposed) saveText.set("标题已保存")
      // List refresh belongs to the event callback, never the write response.
    } catch (error) {
      if (!disposed) saveText.set(`保存失败: ${String(error)}`)
    } finally {
      saving = false
    }
  }

  const acpProbe = createAcpProbe(
    (listener) => YoyocodeCore.acpSnapshotReplayProbe(listener),
    (state) => {
      if (state.error) {
        acpText.set(`ACP 验证失败：${state.error}`)
      } else if (state.frameCount === 8) {
        acpText.set(`ACP 验证通过：快照 ${state.snapshotCount}、重放 ${state.replayEventCount}、实时 ${state.liveEventCount}，游标 ${state.lastAppliedSeq}（正文逐帧校验通过）`)
      } else {
        acpText.set(`ACP 验证中：已收到 ${state.frameCount}/8 帧，游标 ${state.lastAppliedSeq}`)
      }
    }
  )

  function runAcpProbe() {
    acpProbe.start()
  }

  async function runWebProbe() {
    const id = selected()?.databaseId
    if (id === undefined || probing) return
    probing = true
    webText.set("Web 验证中…")
    try {
      const result = JSON.parse(await YoyocodeCore.webProbe(id))
      if (!disposed) webText.set(result.passed
        ? "Web 验证通过：认证、HTTP、WebSocket、停止与重启"
        : "Web 验证失败")
    } catch (error) {
      if (!disposed) webText.set(`Web 验证失败: ${String(error)}`)
    } finally {
      probing = false
    }
  }

  subscribeChanges()

  async function refreshProbe() {
    try {
      const raw = await YoyocodeCore.probe()
      const data = JSON.parse(raw)
      if (disposed) return
      probeText.set(
        `数据目录: ${data.dataDir} | 变体: ${data.variant} | 可检查更新: ${data.canCheckUpdates}`
      )
    } catch (error) {
      if (!disposed) probeText.set(String(error))
    }
  }

  void refreshProbe()

  return (
    <Window id="main" title="YoYoCode">
      <View class="flex-1 bg-background">
        <View
          class="h-10 flex-row items-center border-b border-border px-3"
          desktop={{ windowDrag: true }}
        >
          <Text class="flex-1 text-sm font-semibold">YoYoCode</Text>
          <View class="flex-row items-center gap-2" desktop={{ windowDrag: false }}>
            <View desktop={{ windowControl: "minimize" }} class="size-3 rounded-full bg-amber-400" />
            <View desktop={{ windowControl: "maximize" }} class="size-3 rounded-full bg-green-500" />
            <View desktop={{ windowControl: "close" }} class="size-3 rounded-full bg-red-500" />
          </View>
        </View>

        <View class="flex-1 flex-row">
          <View class="w-72 border-r border-border p-3">
            <Text class="mb-2 text-xs text-muted-foreground">会话</Text>
            <If when={conversations().length === 0}>
              <Text class="text-sm text-muted-foreground">暂无会话</Text>
            </If>
            <Each of={conversations()}>
              {(c) => (
                <View
                  class={`mb-1 rounded-md px-3 py-2 ${
                    c().id === selectedId() ? "bg-accent" : ""
                  }`}
                  onPress={() => { void selectConversation(c()) }}
                >
                  <Text class="text-sm">{c().title}</Text>
                  <Text class="text-xs text-muted-foreground">
                    {c().agent} · {c().updated}
                  </Text>
                </View>
              )}
            </Each>
          </View>

          <Scroll class="flex-1" contentClass="p-6">
            <If when={selected()} else={<Text class="text-sm">选择一个会话</Text>}>
              {(c) => (
                <View>
                  <Text class="text-lg font-semibold">{c().title}</Text>
                  <Text class="mt-2 text-sm text-muted-foreground">
                    {detailText() || `会话详情占位 · ${c().agent}`}
                  </Text>
                </View>
              )}
            </If>

            <View class="mt-6 gap-2">
              <View
                class="rounded-md bg-accent px-3 py-2"
                onPress={() => {
                  void notify("YoYoCode", "PoC 1 UI 骨架已就绪")
                }}
              >
                <Text>发送测试通知</Text>
              </View>
              <View class="rounded-md bg-accent px-3 py-2" onPress={showPet}>
                <Text>打开桌面宠物（overlay）</Text>
              </View>
              <View
                class="rounded-md bg-accent px-3 py-2"
                onPress={() => {
                  void refreshProbe()
                }}
              >
                <Text>刷新探针</Text>
              </View>
              <View
                class="rounded-md bg-accent px-3 py-2"
                onPress={() => {
                  void loadConversations()
                }}
              >
                <Text>读取真实会话（codeg_lib）</Text>
              </View>
              <Input testID="conversation-title" value={draftTitle()}
                placeholder="会话标题" onChange={({ value }) => draftTitle.set(value)} />
              <View class="rounded-md bg-accent px-3 py-2" onPress={() => { void saveTitle() }}>
                <Text>保存会话标题</Text>
              </View>
              <View class="rounded-md bg-accent px-3 py-2" onPress={toggleSync}>
                <Text>{syncEnabled() ? "暂停实时同步" : "恢复实时同步"}</Text>
              </View>
              <Text>{syncEnabled() ? "实时同步已开启" : "实时同步已暂停"}</Text>
              <Text>{`收到变更: ${eventCount()}`}</Text>
              <Text>{saveText()}</Text>
              <View class="rounded-md bg-accent px-3 py-2" onPress={() => { void runWebProbe() }}>
                <Text>验证本机 Web Service</Text>
              </View>
              <Text>{webText()}</Text>
              <Text class="text-xs font-mono">{realDbText()}</Text>
              <Text class="text-xs font-mono">{probeText()}</Text>
              <View class="rounded-md bg-accent px-3 py-2" onPress={runAcpProbe}>
                <Text>验证 ACP Snapshot/Replay</Text>
              </View>
              <Text>{acpText()}</Text>
            </View>
          </Scroll>
        </View>
      </View>
    </Window>
  )
}



