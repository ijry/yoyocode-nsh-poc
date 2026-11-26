# NSH desktop PoC

This standalone spike continues session 30. It is not an installer or a replacement release.

## Documentation

- [Desktop-variant assessment and acceptance record](docs/nsh-desktop-poc-assessment.md) — the canonical detailed assessment, evidence, limitations and remaining release gates (Chinese).
- This README is the setup and validation entry point; the pass summaries below do not replace the assessment. PoC documentation lives with this project, not as a second copy in the main checkout.

## Scope

- Desktop only; the mobile client stays on uni-app-x.
- Target design: one installed YoYoCode variant (Tauri or NSH), shared data/port/deep links, separate update channels.
- `nsh.json` declares `app.yoyocode`; the current Tauri source still declares `app.codeg`. Installation identity and data migration are NOT validated.
- The UI starts with demo rows. The load button reads an isolated real SQLite database through `codeg_lib`/SeaORM and replaces those rows. Selecting a database row calls `get_by_id` through nshm.

## Reproduce on Windows

Prerequisites: NSH 0.7.1, rustup toolchain 1.97 (tested with rustc 1.97.1), MSVC, Python 3, Node.js, the sibling `../YoYoCode` checkout, with its pnpm dependencies installed (the loader tests use its TypeScript compiler), and sherpa-onnx v2.0.3 Windows x64 static MT release libraries.

```powershell
./scripts/validate.ps1 -SherpaLibDir 'D:/tmp/sherpa/sherpa-onnx-v2.0.3-win-x64-static-MT-Release-lib/lib'
```

The script explicitly puts rustup's shims first on PATH. `RUSTUP_TOOLCHAIN` alone does not override a standalone Rust installation already ahead of rustup on PATH. It temporarily disables compiler wrappers (sccache failed with error 10054 during this run) and restores the process environment in `finally`. The prototype-local `.cargo/config.toml` disables optimization for `codeg` and `nsh-base` in dev builds to keep cold validation practical; release settings are unchanged.

The script runs two Python fixture-guard regression tests (including optimized Python), `nsh check`, empty-database tests, real migrations to create a fixture DB, seeds six synthetic conversations, runs list/detail/filter/error tests, then verifies SQLite integrity and fixture preservation. Each run has its own `.validation/<uuid>/` directory and JUnit reports. No downloads or user-data migrations are performed by this script.

Do not run the app or tests against the default data directory to evaluate the UI: the current prototype's resolver can rename the legacy `app.codeg` directory, and `init_database` applies migrations, pending restores, cleanup, and app-version metadata updates. Always set an explicit disposable `CODEG_DATA_DIR` for manual experiments too.

For manual UI use, set `PATH`, `RUSTUP_TOOLCHAIN=1.97`, `SHERPA_ONNX_LIB_DIR` and an isolated `CODEG_DATA_DIR` before `nsh run`. Native window/tray/shortcut/notification/overlay validation is a separate acceptance pass. Headless test success does not establish those capabilities.

## Limits of this spike

- Reads use real codeg_lib services. A guarded rename write and conversation-change event subscription are wired. ACP session startup/streaming and live transcript parsing are not wired. A short-lived real HTTP/WS router probe is implemented; production Web Service bootstrap remains open.
- `get_conversation` returns conversation summary metadata, not a message transcript.
- Native desktop calls swallow errors for headless compatibility; their visible buttons are not proof they work on a real desktop.
- The updater key is a placeholder. The marker probe is not integrated into an updater or either installer.
- The legacy directory rename is a prototype, not a validated migration/rollback protocol. App identity, shared install location, uninstall registry entries and cross-variant single-instance behavior remain open.
- The configured version `0.49.0` is a PoC value, not a release/versioning decision (the checked backend is currently `0.48.1`).
- Full codeg_lib brings in sherpa native dependencies even with `default-features=false`. `DOCS_RS=1` cannot substitute for linkable libraries.
- Do not extrapolate all command work from the two reads and one rename/event bridge. Event/ACP/file/sidecar/window paths have different dependencies and still need representative measurements.

## Validated on 2026-11-26

- `nsh check`: passed, including TypeScript.
- Nine NSH headless tests (including rename/event tests): real DB creation, empty-state reset, UI skeleton, real list/detail/filtering, error display, fresh refresh results with selection retained.
- Rust cancellation regression: passed. DB futures run in a Tokio task so dropping the NSH bridge on its engine thread cannot drop SQLx pooled connections without Tokio context. Bounded reads and accepted rename writes may finish after the requester closes. Cancellation is not rollback; future production writes need idempotency and result recovery.
- Two Python checks reject nonempty seed targets and changed fixture contents even with `python -O`.
- SQLite integrity and foreign keys: passed; fixture contents preserved.
- A previous run printed a SQLx panic while returning exit 0. The helper was fixed, and the validator now treats panic text as failure even if the CLI returns success.
- MSVC still prints LNK4098 (`LIBCMT` default-library conflict); release/native CRT compatibility is not established by headless tests.
- Two Node tests run the production async loader for paused responses/errors, out-of-order results and disposal. Initial fetch/event races are covered by a headless delayed-snapshot test. Rust tests cover channel filtering, lag/resync, close, write validation and cancellation cleanup (4 total).

Use `scripts/validate.ps1`, not a bare `nsh test`: the empty and fixture-backed cases require different disposable databases. Reports and the command transcript remain under the printed `.validation/<uuid>` path.

## Write/event spike

The title input calls `renameConversation`, which reuses `update_conversation_title_core`, then emits `ConversationChange::Upsert` through the existing `EventEmitter::WebOnly`. `onConversationChange` subscribes through NSH CallCx/Stop and awaits each callback to bound outstanding work. Lagged receivers request resync. The UI subscribes before snapshots, rejects stale request results, and checks subscription generations on completion. Pause stops delivery; Resume subscribes then reloads the snapshot.

Writes are disabled unless `CODEG_NSH_POC_WRITES=1` and an absolute `CODEG_DATA_DIR` was explicitly configured before the resolver ran. The validation script clears inherited permission, enables it only for the fresh fixture, and restores the environment. Never enable writes on your daily database for this spike. The save response does not update the list: cross-window tests require actual events. Tests restore the original title and verify the persistent title lock.

Final validation: 9 NSH + 4 Rust + 2 Node + 2 Python tests, `nsh check`, SQLite integrity/foreign keys and fixture verification passed without panic. Reports: `.validation/20b0d03395d142d98fa9d9457b9adb64/`. The readonly and write tests are run separately by the script. Event receiver/callback allocation release has not been quantitatively measured.

This is a conversation-change sample, not ACP streaming/replay. External chat-channel title synchronization is not wired. App identity/installer/update gates and the LNK4098 warning remain open.

## HTTP/WebSocket probe (third pass)

`验证本机 Web Service` is an explicit diagnostic, gated by `CODEG_NSH_POC_WEB=1` plus the existing write/absolute-data-directory gates. The validation script enables it only against a new synthetic fixture. It binds an ephemeral loopback port with a fresh random token, reuses codeg_lib's real router/auth/HTTP/WS handlers and shared DB/event buses, and allows only health, child-conversation list, title update and event WebSocket routes. No static site, agents, background queues, CLI/delegation listeners, sidecars, Tailscale or LAN listener start.

Verified HTTP missing/wrong-token 401 and challenge, authenticated health/version and nonempty DB payload; WS missing/wrong-token 401, base64url token subprotocol, `__ready__`, ping/pong and unknown-connection attach; HTTP/native writes reaching WS and the NSH UI; title restoration; live WS close on shutdown; same-port restart with old token rejected/new token accepted; final port release.

A timed-out client may leave an HTTP write running. Failure cleanup drains accepted requests before restoring the title. If cleanup exceeds the UI wait, a background task keeps the write lock until drain and restoration complete. It reports cleanup pending, not success. An indefinitely stuck handler keeps prototype writes blocked until the prototype process is ended; this is not the final runtime recovery policy. Rust regressions cover client timeout, shutdown timeout, lock retention, restoration ordering and port release. Removing the lock retention makes the regression fail.

Third-pass full validation: 11 NSH + 7 Rust + 2 Node + 2 Python tests; type check and SQLite integrity/foreign keys passed, no panic or cleanup errors. Reports: `.validation/503821d4893c44509369f15d0269b0ce/`. Known LNK4098 remains. The disabled-gate test establishes rejection/no change events, not an independent listener-count observation.

This demonstrates protocol reuse inside NSH, not full server startup, LAN/mobile-device pairing, active ACP snapshot/replay, sidecar delivery or installation/update compatibility. The first three passes did not change the main repository's production code; the fourth pass below extracts only a shared attach helper.


## ACP snapshot/replay probe (fourth pass, session 34 continuation)

The main repository now exposes `web::ws_attach::attach_session`; its WebSocket `handle_attach` retains the manager lookup and delegates the same decision-and-subscribe operation. Receiver registration is still inside the SessionState read lock. No Tauri/React UI, install, data-migration or release configuration changed.

`ext/yoyocode-core/src/acp_probe.rs` creates a synthetic SessionState, uses the real `emit_with_state` and shared attach implementation, and streams eight native callbacks: snapshot@0, live@1, replay@2–3, live@4, large-gap snapshot@37, expired-cursor snapshot@167, future-cursor snapshot@167, live@168. Callback answers retain cancellation and a three-second timeout. These are logical reattachments, not real network disconnects.

`src/acp-reducer.ts` is the UI's actual reducer and probe owner. Snapshots replace authoritative main-thread text, including clearing empty snapshots. Replay/live deltas are ordered and deduplicated. Expected subscriptions come from caller intent/the known diagnostic steps, not from an incoming frame, and snapshot body/outer connection identities must match. The probe checks exact accumulated synthetic text after **every frame**, including snapshot-covered events 5–167. Four snapshots/two replay events/three live events are supporting counters, not the success criterion. This is not a full transcript/tool/permission reducer.

Review caught an initial false positive where snapshots only advanced the cursor, plus stale callbacks, unsolicited initial subscriptions, duplicate replay counting and clipped status text. Regression tests failed before the fixes. The component now uses a dedicated callback generation invalidated before the old Stop is invoked and on owner disposal; a failed diagnostic cannot later turn green. Node tests execute the same owner/reducer used by the UI, including queued callbacks delivered during stop/restart/disposal and corrupted, missing or reordered content. Conversation-change subscription generations no longer control this ACP owner.

The right pane uses native NSH `Scroll` and keeps previous status-label ordering. Existing App tests keep their original 1000×760 viewport and assertions. A new test scrolls to the ACP controls and verified result at that viewport. These are headless layout checks, not Windows native drawing acceptance.

Final validation on 2026-11-26: **13 NSH + 8 Rust + 13 Node + 2 Python tests**, `nsh check`, SQLite integrity/foreign-key/fixture/title-restoration checks passed without panic or Web cleanup errors. Reports: `.validation/ff0edffe536f450795ebe1ac8343b7e8/`, including `acp.xml`, the other UI JUnit reports, `rust-tests.log`, `validation.log` and isolated databases. Known LNK4098 remains. An additional 43 existing React remote-desktop transport/lifecycle tests passed in the main checkout.

The eight Rust tests are seven existing extension tests plus `shared-attach-session`. That Cargo target references the exact main-repository integration-test source at `../YoYoCode/src-tauri/tests/ws_attach_session.rs` (relative to this project), against the real shared library and this PoC's existing sherpa-onnx 2.0.3 dependency graph. It is included automatically in `scripts/validate.ps1`; no copied/mock attach implementation is used.

This repository is published standalone, but that one Cargo target is intentionally **not self-contained**: clone `YoYoCode` as a sibling directory (`../YoYoCode`) if you want to run `shared-attach-session` or the full validator. The test source is deliberately referenced rather than vendored so it cannot drift from the production helper it exercises. All other PoC code and tests live in this repository.

Do not report the main repository's entire Rust suite as passing: existing library-unit-test compile blockers remain (a stale `codeg_server.rs` include, an outdated `persist_fork_outcome` call and a missing `reasoning_efforts` initializer). Its lockfile also uses sherpa-onnx 2.0.1, whose link script omits two libraries needed by the installed 2.0.3 native binaries; a direct main-manifest integration-test attempt therefore failed native linking. Neither lockfile nor the global toolchain was changed to conceal these boundaries.

Still unvalidated: real ACP/agent processes and manager lifecycle, active WebSocket attach/reconnect/replay, token-throughput/backpressure performance, tool approval/abort, resource-release counts, sidecars, native desktop rendering and installer/update/data-rollback compatibility. No daily database was read or migrated. The source is now committed in this standalone repository; the PoC itself was not installed, packaged or published as a release. The mobile plan remains uni-app-x.

## Documentation ownership and current-source compatibility continuation

The canonical assessment now lives in this project's `docs/`, linked above; its duplicate in the main checkout was removed. A current-source baseline failed because AppState gained the required `turn_limit_continuation_config` field. The PoC initializer now constructs the public default runtime config only; it does not install or run the continuation worker.

After that compatibility repair, the existing validator passed: **13 NSH + 8 Rust + 13 Node + 2 Python**, `nsh check`, and fixture integrity/restoration checks. Eight JUnit reports independently total 13 tests, zero failures/errors/skips. The main checkout's existing transport/lifecycle tests also passed **43/43**. Reports and copied full/baseline/transport logs: `.validation/05500ab63e9644f18fc471797eabe01b/`. Tests were not added or weakened. Build-warning summaries and the existing Vite config warning were not suppressed.

This continuation does not start the queued real-process/WebSocket spike; its draft is deferred and no new fixture/test was implemented. See the canonical assessment's final section for the exact evidence and unchanged release gates. The main repository's entire Rust suite was not revalidated or repaired by this PoC run.