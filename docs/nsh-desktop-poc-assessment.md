# NSH 桌面变体评估与 PoC 交接（2026-11-26）

延续会话 30。范围仅 PC 桌面端；移动端继续 uni-app-x。目标是 YoYoCode 的 Tauri / NSH 两个可选构建变体，同机只安装、运行其中一份，共享数据、端口和深链，更新通道独立。

## 判断

值得继续独立 PoC；现有证据不足以把 NSH 当作可发布的等价变体。`codeg_lib` 的数据库服务可作为 nshm 的复用入口，但桌面身份、安装/升级、事件与 ACP 生命周期、Web Service、sidecar 和复杂 UI 仍有独立验收工作。

文档归属：本文件是 PoC 的完整评估与验收记录，由 `yoyocode-nsh-poc/docs/` 维护；[README](../README.md) 是操作入口，不在主仓库保留第二份完整评估。下文的原型源码、脚本和 `.validation/` 路径均相对于 PoC 根目录，主仓库路径显式使用 `../YoYoCode/` 前缀。

原型目录为本项目根目录。前三轮未修改主仓库生产代码；第四轮本 PoC 对主仓库的生产改动仅为从 `../YoYoCode/src-tauri/src/web/ws_attach.rs` 提取共享 `attach_session`，并增加独立的 `../YoYoCode/src-tauri/tests/ws_attach_session.rs`，未改动 Tauri/React UI、安装器、数据迁移或发布配置。原型仍位于主仓库外，尚未独立纳入版本控制，应独立归档或后续正式接入源码树。

## 可复现验证

详见 [README](../README.md) 和 [验证脚本](../scripts/validate.ps1)。Windows 环境：NSH 0.7.1（f78eace）、Rust 1.97.1、MSVC、Python 3、sherpa-onnx 2.0.3 Windows x64 static MT 库。

```powershell
# 在 yoyocode-nsh-poc 根目录执行
./scripts/validate.ps1 -SherpaLibDir 'D:/tmp/sherpa/sherpa-onnx-v2.0.3-win-x64-static-MT-Release-lib/lib'
```

每次运行创建独立 `.validation/<uuid>/`。脚本临时关闭 `RUSTC_WRAPPER` / `RUSTC_WORKSPACE_WRAPPER`，避免本机 sccache 连接重置（实测 10054），结束后恢复。原型 `.cargo/config.toml` 将 dev profile 的 `codeg` 与 `nsh-base` 设为 opt-level=0、line-tables-only；不改 release profile，也不据此声称性能收益。脚本用真实 `codeg_lib::db::init_database` 建库，再写合成测试记录，避免读取或迁移日常数据库。脚本先把 rustup shims 放到 PATH 首位：本机独立安装的 Rust 1.94.1 原先排在 rustup 前，单设 `RUSTUP_TOOLCHAIN=1.97` 不生效。

`SHERPA_ONNX_LIB_DIR` 必须指向可链接的静态库。`DOCS_RS=1` 只跳过下载/构建配置，不能通过真实链接；该变量在验证进程中清除并在结束后恢复。首次编译存在 NSH describe、原生 crate 测试、NSH headless runner 等不同构建目标，不能将它们的编译时长当作应用运行性能。

## 发现与边界

| 项目 | 当前源码事实 | 对迁移的影响 |
| --- | --- | --- |
| Rust 复用 | `codeg_lib` 是 rlib，可关闭默认 feature；公开 `db::service::conversation_service` | 可以封装读接口；不代表全部桌面业务都能无改动链接 |
| 列表入口 | `commands::conversations::list_all_conversations_core` 及 options 是 `pub(crate)`，还会刷新标题并依赖 EventEmitter / ChatChannelManager | 原型直接用 `conversation_service::list_all`，并非完整列表命令行为 |
| Web Service | 正式启动函数仍是 `pub(crate)`；原型已用公开 build_router 和最小 AppState 验证 HTTP/WS | 认证、事件及 loopback 停止/重启可复用；正式启动的持久配置、LAN、队列/sidecar 生命周期仍待接入 |
| Windows 测试链接 | 原生 crate 默认 dev profile 的 codeg_lib 归档达到 4,478,135,904 字节，MSVC 报 LNK4003 / LNK2019 | 设置 line-tables-only 后归档降为 1,134,341,426 字节，cargo test 链接通过（0 Rust 测试）；保留 LIBCMT 冲突警告待后续原生运行验收 |
| 原生依赖 | sherpa-onnx 是非 optional 依赖 | 关闭 Tauri feature 仍需本地库；CI 需要带校验的缓存或拆可选 feature |
| 事件 | 已通过 WebOnly / WebEventBroadcaster → NSH callback 的会话改名事件；第四轮新增共享 attach 路径上的合成 ACP snapshot/replay probe | 会话变更与 ACP per-connection stream 不同；合成主线程文本不代表真实 ACP 进程、WebSocket attach 或断线恢复已验收 |
| 身份 | Tauri 当前 productName=codeg / id=app.codeg；NSH name=YoYoCode / id=app.yoyocode | 尚不满足两个变体身份一致；不能据此宣称覆盖安装、单实例互斥成立 |
| 数据 | NSH 默认路径会尝试把 app.codeg rename 到 app.yoyocode | 现有 Tauri 仍用旧 id；直接运行可能使 Tauri 找不到原数据。正式迁移必须两版协调并可回滚 |
| 初始化副作用 | init_database 会迁移、应用 pending restore、清理临时备份目录、更新版本元数据 | “读取数据库”按钮实际可能写库；评估必须用独立数据目录 |
| 更新 | NSH 公钥仍是占位符；canCheckUpdates 只是探针，没有 updater/安装流程接线 | 尚未验证通道隔离；需要签名与 manifest 错配拒绝、安装标记和两个安装器协作 |
| 桌面集成 | 按钮和调用存在；headless 下错误被 catch | headless UI 通过不能证明托盘、通知、快捷键、overlay 或深链在 Windows 可用 |
| 平台 | 本次只在 Windows 做验证 | macOS / Linux 最低系统版本、打包和实机验收仍独立进行 |

## 下一阶段验收顺序

1. **身份/数据/安装协议**：按用户要求采用 YoYoCode / app.yoyocode，但同时修改两版数据解析和迁移路径；在可丢弃用户环境中验证 Tauri→NSH→Tauri，安装目录、卸载项、进程互斥、深链、共享数据及 schema 回退保护。
2. **完整桥接样本**：保留已验证的 DB 读；再测真实写命令、文件授权路径、事件订阅与取消、ACP 启停/工具审批/中止，记录各类工作量。当前两个读接口加一个改名写/事件样本仍不支持“单个耗时 × 765”的总成本结论。
3. **Web Service 与 sidecar**：提供窄的公共 runtime 接口，复用认证和 WebSocket，验证 uni-app-x 所依赖协议不变；分别验证 MCP、CLI、computer-helper 的定位、启动、版本及退出回收。
4. **关键桌面 UI**：长会话 Markdown/代码块、Terminal、Editor、DiffView、中文输入法、剪贴板/拖放、可访问性和窗口 overlay；真实窗口测试与 headless 测试分开记录。
5. **CI 双产物**：前述能力通过后才接入独立构建/缓存、安装包、签名和更新 manifest；先生成本地可审核产物，再进行发布决策。

本次未安装另一变体、未重命名用户数据目录、未调用真实更新端点或发布产物。后续实施以这些验收门槛为依据，而不是以 UI 骨架或成功编译代替功能等价性。

## 本轮验证结果

- 旧版测试已复现：真实空库读取成功，但 `text:真实会话数:` 匹配不到 `真实会话数: 0`；NSH text selector 要完整匹配。新测试改为明确完整值，动态错误文本用 `waitUntil`。
- 新测试先失败再修复：旧 UI 已显示计数 2，却继续展示全部示例行；空库也保留示例及旧选中态。修复后读取结果替换列表，空库清空选中态，详情调用 `get_by_id`。
- 固定数据包含 6 条会话，只应显示 4101 / 4102。覆盖普通会话排序、软删除、已删除目录、delegate / loop 过滤、选择详情及刷新保留选择。
- 最终 NSH 测试 6/6：App.test.tsx 4 项（UI 骨架、真实 SQLite 列表/详情、桥接错误、刷新结果），Empty 1 项，Bootstrap 1 项。真实列表/详情路径不 mock 数据库或 Rust 服务；错误和刷新行为另用受控桥接响应覆盖。
- 新增 Rust 回归测试：NSH engine 在线程退出/组件取消时可在 Tokio 上下文外丢弃 future，SQLx PoolConnection 的 Drop 会 panic。将数据库工作交给 Tokio task，桥接只 await JoinHandle；模拟取消的测试先失败再通过。
- 最终一键验证通过：nsh check、6 项 NSH 测试、1 项 Rust 取消清理回归、2 项 Python 优化模式回归，以及 SQLite integrity_check / foreign_key_check / fixture 保留验证。修复后日志无 panic。
- 最终报告：`.validation/f78d65cc73bb45f3968713e6b8373970/`，含 `validation.log`、`empty.xml`、`bootstrap.xml`、`app.xml` 和两份独立数据库。验证入口是 `scripts/validate.ps1`；直接全目录 nsh test 不会自动准备两组不同数据。
- 尚有 MSVC LNK4098（LIBCMT）警告，未消音；本轮未证明 native release 的运行库/打包兼容性。

独立审阅修复：Python fixture guard 改用显式检查，覆盖 python -O；刷新测试改为验证 3→9 的新详情值，避免旧文本假阳性。少量未覆盖场景：乱序响应和 UI 卸载期间的 JS 状态更新仍未做独立 UI 断言；Rust 层取消清理由单独回归测试覆盖。

## 第二轮：改名写入与事件订阅

已扩展独立原型。`renameConversation` 调用现有 `update_conversation_title_core`，读取持久化 summary，再通过 `EventEmitter::WebOnly` 发出既有 `ConversationChange::Upsert`。现有 `emit_conversation_upsert` 是 crate 私有入口，因此原型使用相同 DTO 组装事件，没有修改生产仓库可见性。

`onConversationChange` 使用 NSH 的 `CallCx` / `Stop`：先创建广播 receiver，事件在 NSH engine 线程用 callback 送给 TSX；Stop 和组件清理停止订阅。单个回调完成后再读下一条，限制 JS 待处理任务量；Rust broadcaster 的 Lagged 转为 resync 通知。恢复订阅时先订阅再读取快照。UI 保存响应只显示结果，列表由订阅回调刷新。

本轮测试数据的写入条件是 `CODEG_NSH_POC_WRITES=1` 且启动时显式给出绝对 `CODEG_DATA_DIR`。数据目录解析器随后发布默认目录到环境变量不会自动满足写入条件。验证脚本默认清除此开关，只在新建的 fixture 库运行写入测试时开启，结束恢复环境。

验证项：

- 两个 headless 界面同时订阅；一个界面改名，另一个不执行刷新按钮也能看到新的列表标题。
- 暂停的界面收不到新事件且保持旧列表；另一界面继续收到。恢复后快照补齐暂停期间的修改，再次改名双方正常更新。
- 只读开关拒绝写入；空标题拒绝写入；两种错误都不增加事件计数。
- 测试结束恢复原始标题，额外验证 `title_locked=1` 已持久化、另一会话仍未锁定，并继续检查 SQLite 完整性与外键。
- Rust 单元覆盖通道过滤、事件转发、溢出 resync、关闭 receiver、写入参数校验，以及前一轮 Tokio 取消清理。

当前完整结果：9 项 NSH 测试 + 4 项 Rust 测试 + 2 项异步加载测试（Node）+ 2 项 Python 测试通过；`nsh check` 通过；无 panic；保留既有 LNK4098 警告。报告目录：`.validation/20b0d03395d142d98fa9d9457b9adb64/`。此次脚本明确执行 `cargo test` 并保存 `rust-tests.log`，不依赖 `nsh test <单文件>` 是否执行原生测试。

范围边界：未启动 ACP/代理进程；未同步外部聊天频道的改名（完整 Tauri wrapper 还有 ChatChannelManager 操作）；未验证高频 token 流、跨进程断线重放或安装升级。已接受的有限写操作在 UI 关闭后仍会完成，UI 取消不是事务回滚；正式写接口需要幂等与结果恢复约定。主仓库生产代码、移动端方案及用户日常数据库均未修改。

独立审阅后的修复：首次列表请求进行中也启用事件刷新，用请求序号防止旧快照覆盖新结果；事件触发的加载携带订阅代次，在暂停/恢复后的成功及失败返回点均校验。`src/conversation-loader.ts` 是组件实际调用的加载模块，Node 测试直接编译并执行它，覆盖暂停后的旧结果/错误、乱序响应和组件销毁。移除代次保护时该测试失败，恢复后通过。首次快照与改名竞争由 NSH 双 engine 用延迟快照单独复现并验证。

验证依赖补充：异步加载测试使用 Node.js 和相邻 YoYoCode 已安装的 TypeScript 编译器（`pnpm install` 提供）；生产运行不新增 Node 依赖。订阅停止的 UI 结果已测，但 Rust receiver / JS callback 的内存释放数量没有做独立测量；并未据此宣称完全无泄漏。所有本轮源码仍位于独立原型，未提交、安装或发布。

## 第三轮：HTTP / WebSocket 服务复用

新增 `ext/yoyocode-core/src/web_probe.rs` 与显式 UI 验证入口。原型使用公开的 `web::router::build_router`、真实认证中间件、真实 HTTP handlers / WebSocket handler；最小 AppState 与 NSH 共用同一数据库连接池、EventEmitter、WebEventBroadcaster 和 InternalEventBus。没有开启 test-utils，没有修改正式仓库接口可见性。

范围：服务只临时监听 `127.0.0.1:0`，每次生成随机 token，外层允许列表只开放 `POST /api/health`、`POST /api/list_child_conversations`、`POST /api/update_conversation_title`、`GET /ws/events`。使用有真实子会话的合成库，避免完整列表 API 扫描代理目录。显式开关 `CODEG_NSH_POC_WEB=1` 和既有写入开关/绝对数据目录同时满足才允许运行；验证脚本清除继承开关，直到测试阶段才开启，并恢复环境。

实际验证：

- HTTP 缺少/错误 token 返回 401 且挑战头保持 `Bearer realm="codeg"`；正确 token 返回健康状态与版本、正确的数据库子会话 JSON。
- WebSocket 缺少/错误 token 返回 401；`codeg-token.<base64url>` 认证和 `codeg-events` 协商正常，收到 `__ready__`，ping→pong，未知连接 attach→`connection_gone`。
- HTTP 改名发出真实 `conversation://changed`，WebSocket 收到内容匹配的 upsert；原生改名也到达同一 WebSocket；恢复原标题的第三个事件也被核对。NSH UI 同时收到三次事件并显示恢复后的标题。
- 带活动 WebSocket 停服，连接收到 Close；同一端口重新绑定，新 token 成功、旧 token 被拒绝；再次停服后可重新绑定端口。
- 允许列表拒绝未初始化的代理启动入口。没有运行真实代理、队列排空、自动化、委托监听、computer-helper 或 CLI listener。

独立审阅修复了两个清理问题：客户端超时不代表服务端停止写入，因此错误路径先 drain 再恢复；Axum 会单独派生连接任务，不能把 abort 外层 serve 当成清理。现在后台清理拥有写锁，等待所有已接收请求结束后恢复。超过 UI 等待预算会明确报“cleanup pending”，清理继续持锁；不会报告成功或允许新写入与未结束的请求并发。若 handler 永不结束，原型写操作保持阻塞，需要终止原型进程；这是安全的诊断失败状态，不是正式运行时恢复方案。

新增 Rust 回归使用本机延迟 HTTP handler 覆盖客户端超时后的提交/恢复顺序，以及停服超时后写锁保持、最终恢复和端口释放。反向去掉写锁保持时测试失败，恢复后通过。禁用入口测试只证明拒绝和无变更事件，不声称独立观测了监听器数量。

本轮最终结果：11 项 NSH + 7 项 Rust + 2 项 Node 异步加载 + 2 项 Python 回归全部通过，`nsh check` 与 SQLite 完整性/外键/原标题恢复检查通过；无 panic 或清理失败日志，仍有已知 LNK4098 警告。报告：`.validation/503821d4893c44509369f15d0269b0ce/`，包含 `web.xml`、`web-disabled.xml`、`rust-tests.log`、`validation.log` 和既有 JUnit 报告。边界仍包括：没有真实移动设备/LAN 配对、ACP 活连接的 snapshot/replay、静态前端资源打包、正式服务配置持久化、Tailscale、sidecar 或安装升级测试。本轮共用协议的结果无需修改 uni-app-x 客户端方案。


## 第四轮：ACP Snapshot/Replay 合成桥接（延续会话 34）

主仓库仅提取 `web::ws_attach::attach_session`。原 `handle_attach` 仍从 ConnectionManager 查找会话；快照/重放决策与 receiver 注册仍在同一 SessionState 读锁内完成，没有复制另一套协议，也未修改现有 WebSocket 消息格式。新增 `../YoYoCode/src-tauri/tests/ws_attach_session.rs` 直接测试导出的生产 helper，覆盖冷快照、实时接收、小缺口 replay、大缺口/过期/未来游标回退、快照正文和 metrics。

原型 `ext/yoyocode-core/src/acp_probe.rs` 创建独立合成 SessionState，通过真实 `emit_with_state` 和共享 attach 路径生成八帧，再经 NSH 原生 callback 交给组件实际使用的 reducer：

| 帧 | 类型/订阅 | 游标或事件 |
| --- | --- | --- |
| 1 | snapshot / cold | 0 |
| 2 | live / cold | 1 |
| 3 | replay / replay | 2、3；high-water 3 |
| 4 | live / replay | 4 |
| 5 | snapshot / gap | 37；缺口 33 |
| 6 | snapshot / expired | 167；游标已过期 |
| 7 | snapshot / future | 167；请求游标 200 |
| 8 | live / future | 168 |

四次快照、两条重放事件、三条实时事件只是辅助计数。真正的通过条件是每一帧后的正文都精确等于 `synthetic-1` 到该帧游标的有序拼接；最终恢复到 seq168，包含未逐条发送的 seq5–167，不能只凭收到八帧报告成功。此 reducer 仅验证合成主线程文本，不是完整 ACP transcript/tool/permission reducer。

### 审阅发现与回归修复

- 初版快照只更新游标、忽略正文，原 smoke test 仍会通过。现从真实 `snapshot.live_message.content` 替换已有文本；覆盖非空快照、替换旧内容及空快照清空。
- 初版 snapshot/replay 可凭收到的 ID 擅自更换订阅。现由调用方的 attach 意图/固定 probe 步骤指定预期订阅，并检查快照内外 connection_id；覆盖同游标旧快照、未请求 replay 和身份不一致。
- 初版 ACP 复用会话改名订阅的代次，重启时旧 callback 可能覆盖新结果。组件现在使用独立的生产 `createAcpProbe` owner，在调用旧 Stop 前即递增代次，使排队旧回调失效，销毁后忽略排队回调；失败在单次 probe 内保持终态。Node 测试直接执行组件使用的同一实现，覆盖 Stop 期间回调重入、重启和销毁。
- 增加坏快照、损坏/缺失 delta、正文顺序错误和缺帧的负例，确认后续正常帧也不能把失败洗成成功。重复 replay 的计数改为实际新应用条数。
- 新增 ACP 控件使既有 1000×760 窗口的状态/错误文字落到不可见区域。保留原状态文字顺序并增加 NSH 原生 Scroll；旧 App 测试不改窗口尺寸或原断言，新增小窗口滚动到 ACP 控件和结果的回归。这里只验证 headless 布局与滚动，不冒充 Windows 原生绘制验收。

以上缺陷先由 Node/NSH 回归复现再修复；初次完整验证中的两个 App 测试失败未被跳过或放宽。

### 本轮最终证据

- 完整 `scripts/validate.ps1` 通过：**13 项 NSH、8 项 Rust、13 项 Node、2 项 Python**，以及 `nsh check`、SQLite 完整性/外键/fixture 保留和原标题恢复检查。未见 panic 或 Web 清理失败；已知 MSVC LNK4098 仍未消音。
- Rust 8 项为既有 7 项加共享 attach 集成回归 1 项。原型 manifest 的 `shared-attach-session` target 直接引用主仓库测试源文件，随一键验证运行，不是复制或 mock 生产 attach 实现。
- Node 13 项为 ACP reducer/owner/content 11 项加既有异步 loader 2 项。现有 React remote-desktop transport/lifecycle 另有 **43/43** 项通过。
- 最终报告：`.validation/ff0edffe536f450795ebe1ac8343b7e8/`，含 `acp.xml`、其他 UI JUnit 报告、`rust-tests.log`、`validation.log` 和隔离数据库。额外失败/通过过程及主仓库检查日志保存在主仓库本地 `../YoYoCode/.superpowers/nsh-acp-continuation/`。

主仓库完整库单元测试仍不能通过编译，既有阻塞为 `harness/updates/tests.rs` 引用不存在的 `bin/codeg_server.rs`、`acp/manager.rs` 的旧 `persist_fork_outcome` 调用缺两个参数、`acp/model_switch.rs` 测试初始化缺 `reasoning_efforts`。这些内容均存在于 HEAD，未为本轮 PoC 顺带修改。此前新增测试中 receiver 缺 mut 已修正，并移到独立集成测试源文件。

另外，主仓库 lockfile 使用 sherpa-onnx 2.0.1，其构建脚本未链接本机 2.0.3 静态库所需的 `kaldi-hmm-gmm-core` / `kaldi-native-io-core`，因此直接运行主仓库独立测试还遇到原生链接错误。本轮通过的是原型既有 sherpa-onnx 2.0.3 依赖图下的同一集成测试，不声称主仓库锁定依赖下的完整构建已修复；未修改任一锁文件或全局工具链。

### 仍未覆盖

未启动真实 ACP/代理进程；未验证 ConnectionManager 活连接的 WebSocket attach、网络断线重连/重放、真实 token 速率或 backpressure 性能、工具审批/中止、sidecar 生命周期或资源释放数量。八帧之间的逻辑重新 attach 不等于真实断线。原生 callback 保留取消与三秒回答超时，但不声称已对所有超时/资源回收边界做独立测量。未访问日常数据库、安装另一变体、提交、打包或发布。移动端仍是 uni-app-x。

结论仍是继续独立 PoC，而非已完成 NSH 替换。下一批协议验收应补真实 ACP manager/进程生命周期及活动 WebSocket attach/断线恢复；身份、数据回滚、安装/更新和关键桌面 UI 的发布门槛仍全部保留。

## 文档归属与当前源码兼容续接（2026-11-26）

本次仅收尾用户要求的文档归属及当前源码兼容性，不开启排队的后续实现：

- 完整评估已迁入本项目 `docs/nsh-desktop-poc-assessment.md`；README 是入口，主仓库的未跟踪重复原文已移除。文内报告路径以 PoC 根目录为基准，主仓库源码路径使用 `../YoYoCode/` 前缀。
- 本次先运行当前源码 Rust 基线，实际观察到 E0063：共享 `AppState` 新增必需字段 `turn_limit_continuation_config`，而原型初始化器未补齐。仅在 `ext/yoyocode-core/src/web_probe.rs` 的 AppState 初始化器添加公开的 `TurnLimitContinuationRuntimeConfig::new()`；没有安装 continuation injection、启动 worker 或改变正式仓库源码。
- 修复后完整既有验证脚本成功退出：**13 项 NSH、8 项 Rust、13 项 Node、2 项 Python**；`nsh check`、SQLite 完整性/外键/fixture 保留/原标题恢复检查通过。独立解析 8 份 JUnit：13 项测试、0 失败、0 错误、0 跳过。既有 React 传输/生命周期回归另外 **43/43** 通过。本次没有增加、删除或弱化测试。
- 本次报告：`.validation/05500ab63e9644f18fc471797eabe01b/`。除既有 JUnit、`validation.log`、`rust-tests.log` 和隔离数据库，还归档了 `baseline-compile.log`（修复前失败）、`full-validation.log`（完整验证）及 `main-transport-tests.log`（43 项传输测试），并核对复制前后 SHA-256 一致。
- 本轮 NSH 构建摘要仍报告 1 项警告；既有 Vite native-config 警告亦未隐藏。没有把成功编译的耗时当作运行性能证据。只读限定范围审阅未发现重要问题，审阅本身不替代上述运行结果。

[真实 ACP 进程 / WebSocket spike 草案](2026-11-26-acp-process-ws-spike.md) 已明确标记为 **deferred / 未实施**，没有创建其计划中的 fixture 或测试。第四轮的八帧合成桥接仍不是实际 ACP 进程或网络断线验收。本次也未重跑主仓库完整 Rust 库单元测试或修复第四轮记录的主仓库测试/锁定原生依赖边界；PoC 通过不代表主仓库全套构建通过。未读取日常数据库、安装、打包、提交或发布，移动端继续 uni-app-x。