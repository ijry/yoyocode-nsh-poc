# Offline ACP process + WebSocket acceptance spike

> **For agentic workers:** Use `executing-plans` inline. This continues the user-authorized disposable PoC; it is not a product implementation design or permission to ship the fixture.

**Status:** DEFERRED / NOT STARTED. The latest user instruction limits the current continuation to finishing interrupted work, not queued follow-ons. Only documentation ownership and compatibility of the existing validator were completed. No Task 2 fixture or test exists.

**Goal:** Replace the fourth pass's remaining transport/lifecycle assumptions with observations of a real local ACP child, the real ConnectionManager and real loopback WebSocket disconnect/reconnect.

**Architecture:** Keep the model/provider boundary fake and all host logic real. The proposed deterministic Python stdio ACP fixture would run under the existing manager. Tests reuse the PoC's router/bootstrap and drive actual TCP/WebSocket connections. There is no new production ACP adapter or NSH UI.

**Tech Stack:** Existing Rust/Tokio/Axum/tokio-tungstenite and Python standard library only.

**Spec:** [Assessment / fourth-pass remaining gates](nsh-desktop-poc-assessment.md#仍未覆盖).

## Approaches and boundary

- In-memory SessionState injection is cheap but repeats the fourth pass and does not exercise process/stdio/network boundaries.
- A real authenticated agent could test vendor compatibility, but requires credentials, may bill, and adds nondeterministic external state. Not used.
- **Proposed for a future throwaway spike (not implemented or independently approved):** a local deterministic ACP process, real manager, and real loopback sockets. It can prove host integration, not vendor-agent equivalence, real throughput or complete ACP/tool UI support.

## Global constraints

- Desktop only; mobile stays uni-app-x.
- All test writes stay in a new `.validation/` run; fail closed before bootstrap if CODEG_DATA_DIR is not an isolated PoC validation path.
- No paid agents, network downloads, user database, global toolchain changes, installer/update calls, commits or pushes.
- Keep unrelated in-progress main-checkout changes untouched. Adapt only the PoC's initializer if a new required AppState field prevents compilation.
- Fixture advertises no MCP support, exposes no filesystem/tool requests, has bounded lifetime, and exists only in test code/scripts.
- Preserve the eight-frame NSH native-callback probe and its tests; this new native test complements it, not a claim that the NSH UI now runs a real agent.

## File map

- `docs/nsh-desktop-poc-assessment.md` and `README.md`: canonical evidence and entry point (assessment relocated from the main checkout).
- `tests/acp-process-ws.rs`: test-only module using existing `web_probe` internals; actual manager/process/socket acceptance and cleanup.
- `scripts/acp_fixture.py`: deterministic offline stdio ACP child plus independent OS-process-exit observer.
- `ext/yoyocode-core/src/web_probe.rs`: test-module declaration; only a narrowly required bootstrap compatibility adjustment if the baseline proves one necessary.
- `scripts/validate.ps1`: ensure a resolved Python executable is available to native tests and restore the environment afterward.

## Tasks

### 1. Documentation ownership

- [x] Move the full assessment into this PoC, update relative paths and README, verify destination text/links, and remove the untracked duplicate from the main checkout.

### 2. Real manager/process/socket acceptance

- [ ] Add the test and observe the unimplemented fixture fail at the expected lifecycle boundary.
- [ ] Implement just initialize, session/new, one controlled streaming session/prompt, cancel and clean EOF handling in the fixture.
- [ ] Cold-attach a real socket, verify first live text, disconnect, emit two offline chunks, reconnect and verify ordered replay and exact text.
- [ ] Emit a gap over the replay threshold while disconnected; verify authoritative snapshot text and subsequent live delivery.
- [ ] Explicitly detach, use ping as an ordering barrier, emit another chunk and prove no subscription events leak; reattach and recover it.
- [ ] Disconnect the real manager connection and observe the actual child process exit with an OS-level watcher; an attach to the old id must return connection_gone.
- [ ] Spawn a fresh connection, prove a distinct session/process identity, then drain it. Always close sockets/server and bound failure cleanup.

**Mutation contract:** Omitting a real session/update, breaking the manager's event application, always returning snapshots instead of replay, ignoring since_seq, not removing an old subscription, or retaining the child process must make the test fail.

### 3. Regression/evidence

- [ ] Run the targeted native test, then the complete existing validator and relevant main transport tests. Record current build failures rather than reusing historical green claims.
- [ ] Review the bounded changed-file set, fix important findings with failing regressions, and read back the final documentation/links.
- [ ] Record exact report directories, test counts and the remaining vendor-agent/UI/tool/performance/install/data rollback gates in the canonical assessment.

## Review focus

- JSON-RPC ids and session identity must be checked by the fixture; the host may not get false success from accepting arbitrary input.
- Replay checks exact payload/order/high-water, not only event counts; sequence values are observed from the manager, not assumed to begin at zero after handshake.
- Every socket operation and fixture wait is bounded. Error paths still request manager teardown and server shutdown.
- Process observation must use a Windows process handle (not Windows os.kill(pid, 0), which is unsafe), with an explicit failed state on access errors/timeouts.
- A passing Rust-native acceptance does not validate native NSH rendering, every cancellation race, vendor agents or resource-leak absence.

## Execution ledger

- Documentation move complete and verified. Existing main-checkout modifications outside the PoC-owned attach change were observed and will be preserved.
- Baseline compile failed (exit 101): shared AppState now requires turn_limit_continuation_config. The error was observed before code changes; only the PoC initializer is being adapted using the public default runtime-config constructor. No continuation worker is installed or started.
- Latest user steering: finish the interrupted current task and do not start queued follow-on work. **Task 2 remains unimplemented/deferred.** This turn finishes documentation ownership, this necessary compatibility repair, and the existing validation only. No real-agent/process/socket test, fixture or new product behavior was added.
- Current limited continuation complete: existing validator passed 13 NSH + 8 Rust + 13 Node + 2 Python, plus nsh check and fixture integrity/restoration. All eight JUnit reports independently confirm 13 tests and no failures/errors/skips. Existing transport/lifecycle regressions passed 43/43. Reports: .validation/05500ab63e9644f18fc471797eabe01b/.
- Read-only bounded final review found no important issues. Main source, dependencies, test assertions and installation/release behavior were not changed by this continuation. The proposed new process/socket acceptance remains deferred.
