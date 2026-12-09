# Research — settings «Cancel» button exits the app instead of hiding to tray

Task dir: `.dumbspec/current/2026-12-09_settings-cancel-exit/` · Date: 2026-12-09 · HEAD `dade8e3` (2026-12-09), working tree clean except untracked `.dumbspec/current/`.

Bug report (verbatim, from `draft.md`): «при открытом экране настроек если нажать на кнопку отмена - все приложение закрывается вместо сворачивания трея. просто закрыть экран настроек через крестик работает нормально.» Expected per `draft.md`: «Отмена» should close the settings window and collapse the app to tray, like the X button.

Observations only — no proposed fixes. Line refs verified against the working tree.

## 1. Settings UI module and the Cancel button

- The settings UI is painted by `SettingsUi::paint` in `src/gui/app.rs:357`; the root `ui` pass draws nothing (`src/gui/app.rs:1771-1776`).
- The settings window is a Deferred CHILD viewport `"virshot-settings"` (`settings_child_viewport_id`, `src/gui/app.rs:202-204`), registered on EVERY `logic` pass via `ctx.show_viewport_deferred` (`src/gui/app.rs:1236-1248`); its builder (`settings_child_builder`, `src/gui/app.rs:215-226`) has decorations, a close button, 720×520, and a constant `with_visible(false)` — visibility is driven by `ViewportCommand`, never by rebuilding the builder.
- Bottom bar: `egui::Panel::bottom(chrome::BOTTOM_BAR_PANEL_ID)` (`src/gui/app.rs:396`), `right_to_left` layout adding Cancel, OK, Apply (`src/gui/app.rs:414`). Cancel button: `src/gui/app.rs:415-420`, label `rust_i18n::t!("bottom.cancel")` — locale `bottom.cancel`: en "Cancel", ru "Отмена" (`locales/app.yml:250-252`).
- Cancel is always enabled in every draft state (`bottom_buttons_enabled`, `src/gui/chrome.rs:26-33`, `cancel_enabled: true`; pinned by `src/gui/chrome.tests.rs:59-66`).
- Clicks are recorded, not acted on: paint pushes `SettingsAction::Cancel` into `SettingsUi.actions` (`src/gui/app.rs:455-457`). Enum: `src/gui/app.rs:251-268`; the `Cancel` variant doc (`src/gui/app.rs:258`) states «discard the draft, end any capture, exit like OK».
- One-frame-later pattern: `logic` adopts the recorded actions via `std::mem::take(&mut state.actions)` (`src/gui/app.rs:1106`) and dispatches them (`src/gui/app.rs:1126-1142`). `SettingsUi` lives behind `Arc<Mutex<…>>` (`src/gui/app.rs:571`) because the viewport callback is `'static` (`src/gui/app.rs:270-276`).

## 2. Window-close (X) path

- X on the settings window: a CHILD paint pass is the ONLY place its OS close request is observable — eframe pushes `ViewportEvent::Close` into the CHILD's `ViewportInfo` and clears it after the pass (`src/gui/app.rs:358-362`, same fact re-documented for About at `src/gui/app.rs:1259-1267`). Paint stores it into the shared flag: `if ui.input(|i| i.viewport().close_requested()) { close.store(true, …) }` (`src/gui/app.rs:363-365`); the flag is `settings_close: Arc<AtomicBool>` (`src/gui/app.rs:577-580`, doc: «Set by the CHILD paint pass when the OS close button (X) was pressed. `logic` hides the child on the next pass — the HideToTray semantics»).
- The next `logic` pass acts on it (`src/gui/app.rs:1176-1183`): `settings_shown = false`; `ctx.send_viewport_cmd_to(settings, ViewportCommand::Visible(false))` — hide the child, KEEP it registered («hidden ≠ destroyed», comment `src/gui/app.rs:1171-1175`); discard the draft (`self.draft = self.applied.clone()`); request repaint.
- `ViewportCommand` usage inventory: `Visible(false)` to ROOT every pass as startup-hidden suppression (`src/gui/app.rs:1076-1078`; `startup_hidden` is never cleared, doc `src/gui/app.rs:549-565`); `Visible(true)`/`Focus` to the CHILD only, from tray show (`show_from_tray`, `src/gui/app.rs:717-726`) and the one-shot first-run reveal (`src/gui/app.rs:1190-1199`); `Close` to ROOT from `request_window_exit` (`src/gui/app.rs:916`), tray `Exit` (`src/gui/app.rs:1054`), and the install-restart close (`src/gui/app.rs:1625-1632`); `CancelClose` only in the defensive `HideToTray` branch (`src/gui/app.rs:1656`).
- The ROOT viewport is intentionally INERT — undecorated, 1×1, transparent, hidden, taskbar off (`root_viewport_builder`, `src/gui/window.rs:144-167`, doc `src/gui/window.rs:120-143`); it exists only to host the event loop and child viewports (`src/gui/window.rs:152-157`).
- Pinned by test `settings_child_close_hides_to_tray_and_reverts_draft` (`src/gui/app.tests.rs:775-880`): the CHILD receives exactly `Visible(false)` (never `Visible(true)`, never `Close`), the ROOT keeps only its per-pass suppression (no `CancelClose`), the dirty draft is reverted, `settings_shown` cleared, and a later tray show re-shows the same child. Its doc (`src/gui/app.tests.rs:765-774`) notes the root-era `CloseAction::HideToTray` branch stays unreachable under spec v3.

## 3. App-exit / tray-collapse logic

- eframe 0.37 has NO `App::should_exit`; exit is controlled entirely by viewport close commands (`src/gui/app.rs:13-15`, `src/gui/app.rs:35-40`).
- `request_window_exit` (`src/gui/app.rs:909-918`): sets `close_for_exit = true`, sends `ViewportCommand::Close` via `ctx.send_viewport_cmd` (targets the CURRENT viewport — the ROOT during `logic`; it is NOT `send_viewport_cmd_to(child)`), then `request_repaint`. Doc: «OK and Cancel are explicit decisions, not a hide-to-tray … with it set the request is not cancelled, so eframe shuts down (the same exit path as the tray `Exit`, §4.5)».
- `close_for_exit` field doc (`src/gui/app.rs:544-548`): «Set by the OK/Cancel buttons only (spec §4.4) … The plain X button leaves it `false` and keeps the hide-to-tray behaviour (§4.5)». `exit_requested` (`src/gui/app.rs:541-543`): set by the tray `Exit` only.
- Close-decision block (`src/gui/app.rs:1624-1662`): on ROOT `close_requested()`, first checks `restart_requested` (`src/gui/app.rs:1625-1632` — an install-restart close exits unconditionally), else `chrome::close_decision(self.exit_requested, self.close_for_exit)` (`src/gui/chrome.rs:61-71`: `exit_requested || closed_by_button` → `CloseAction::Exit`, otherwise `HideToTray`). The `Exit` arm (`src/gui/app.rs:1635-1647`) deliberately sends NOTHING — no `CancelClose` — so eframe shuts down, `run_native` returns, the process exits 0 (logs «virshot exiting: settings window button» / «tray menu»). The `HideToTray` arm (`src/gui/app.rs:1648-1659`) is a defensive fallback (`CancelClose` + `Visible(false)` + draft revert) that the comment states cannot be reached under spec v3 because the ROOT is undecorated and hidden.
- Process-exit tail: `eframe::run_native` (`src/gui/window.rs:231`, inside `gui::run` at `src/gui/window.rs:201`) returns → `gui::run` returns `Ok` → `main.rs` `run_resident`: restart tail (`src/main.rs:589-599`) then `ExitCode::SUCCESS` (`src/main.rs:615`); the instance guard drops there, removing the lock (`src/main.rs:593-594` comment: «the guard drops HERE, removing the lock, and the run exits 0»). Tray icon, hotkey registrations and the GL context are destroyed with the process.
- The tray keeps the process resident ONLY while the event loop runs: `logic` polls `tray.poll()` every pass (`src/gui/app.rs:1000-1059`; the `Exit` arm at `src/gui/app.rs:1052-1056` sets `exit_requested` + ROOT `Close`); tray events do not wake the winit loop, so `ctx.request_repaint_after(TRAY_POLL_TICK)` (500 ms, `src/gui/app.rs:133-137`) keeps logic-only ticks alive while the window is hidden (`src/gui/app.rs:1748-1752`; while hidden eframe runs `logic` only, no UI pass — `src/gui/app.rs:21-25`).
- The no-GUI park loop has its own tray exit: `TrayAction::Exit` → `RESIDENT_SHUTDOWN` (`src/main.rs:792-798`).
- Note: the `TrayAction::Exit` doc in `src/tray.rs:48-49` says «`Exit` menu item — the only exit path (spec §4.5)», which predates the current spec wording that also lists OK/Cancel as exits (`docs/spec.md` §4.5, «Выход — `Exit` из меню трея или кнопки `OK` / `Cancel`»).

## 4. Exact causal chain: Cancel vs X

Cancel chain:

1. User clicks Cancel («Отмена») → `SettingsUi::paint` records `SettingsAction::Cancel` (`src/gui/app.rs:415-420`, `src/gui/app.rs:455-457`).
2. Next `logic` pass adopts it (`src/gui/app.rs:1106`) and runs the `Cancel` arm (`src/gui/app.rs:1133-1137`): reverts the draft via `chrome::cancel_draft` (`src/gui/chrome.rs:41-51`), cancels any active bind capture, then calls `self.request_window_exit(ctx)`.
3. `request_window_exit` (`src/gui/app.rs:914-918`): `close_for_exit = true`; `ViewportCommand::Close` sent via `ctx.send_viewport_cmd` — the current viewport in `logic` is the ROOT, so the close request lands on the ROOT viewport, not on the settings child.
4. Next pass: ROOT `close_requested()` is true (`src/gui/app.rs:1624`); `restart_requested` false; `chrome::close_decision(false, true)` → `CloseAction::Exit` (`src/gui/chrome.rs:65-71`).
5. The `Exit` arm sends no `CancelClose` (`src/gui/app.rs:1635-1647`) → eframe shuts down the event loop → `run_native` returns (`src/gui/window.rs:231`) → `gui::run` returns `Ok` → `main` returns `ExitCode::SUCCESS` (`src/main.rs:615`) → process exits 0; the tray icon disappears with the process. (The `SettingsAction::Ok` doc states the same contract: «the same apply, then a real exit of the PROCESS (the ROOT viewport closes — the child window alone never shuts the loop down)», `src/gui/app.rs:255-257`.)

X chain:

1. User clicks X → the CHILD paint pass observes `close_requested()` on the child viewport and stores `settings_close` (`src/gui/app.rs:363-365`).
2. Next `logic` pass (`src/gui/app.rs:1176-1183`): hides the child via `Visible(false)` to the child viewport id, keeps the viewport registered, reverts the draft, clears `settings_shown`.
3. The ROOT never receives a close request; `close_for_exit` stays `false`; the loop keeps ticking via `TRAY_POLL_TICK` (`src/gui/app.rs:1752`); the process stays resident in the tray.

The difference: both paths revert the draft and end any capture, but Cancel routes through `request_window_exit` (`close_for_exit = true` + an uncancelled ROOT `Close` → full eframe shutdown), while X routes through the `settings_close` flag (child-only `Visible(false)` → hide). `close_decision` (`src/gui/chrome.rs:65-71`) is the single arbiter, and `close_for_exit` is the only flag the OK/Cancel buttons set (`src/gui/app.rs:544-548`).

This behavior is intentional and documented, not a regression:

- `docs/spec.md` §4.4 (lines 457-472): OK — «тот же `apply()` + реальное закрытие окна (не hide-to-tray)»; Cancel — «отбрасывает draft (ничего не сохраняется и не публикуется), отменяет активный bind-capture и закрывает окно так же, как OK».
- `docs/spec.md` §4.5 (~lines 630-645): X-close hides to tray, «приложение остаётся живым, выход — только `Exit` / OK / Cancel»; «Выход — `Exit` из меню трея или кнопки `OK` / `Cancel` (§4.4)».
- Introduced by `983e252` (2026-11-05) «feat(gui): bottom-right Apply/OK/Cancel and close-only window buttons» — commit message: «OK saves then closes for real (close_for_exit flag bypasses the hide-to-tray interception); Cancel restores the draft from applied and closes without writing or publishing.»
- The §4.4 wording «закрывает окно так же, как OK» dates to `8aee1a5` (2026-11-06). The pre-v3 spec's §4.5 said «Выход — только из меню трея» (docs/spec.md at `0816e07^`, line 637), contradicting its own §4.4; spec v3 (`0816e07`, 2026-11-16) resolved that by listing OK/Cancel as exits explicitly («X on the settings window hides it to the tray; exit stays Exit / OK / Cancel» — `0816e07` commit message).
- Pinned by tests: `close_decision_ok_or_cancel_button_closes_for_real` (`src/gui/chrome.tests.rs:108-113`, asserts `close_decision(false, true) == CloseAction::Exit`); the module doc contract at `src/gui/app.rs:35-40`.
- Contrast within the app: the update dialog's Cancel only closes the dialog (`UpdateDialogOutcome::Dismiss`, `src/gui/update.rs:222-230`, handled at `src/gui/app.rs:1607-1621`) — the user's mental model «Cancel just closes the dialog» matches the update dialog, not the settings spec.
- The reported expectation (Cancel → tray like X) therefore contradicts the current spec §4.4/§4.5; the task's `draft.md` already records the expected behavior as Cancel → hide-to-tray. The code has behaved this way consistently since `983e252`; no regression found between `983e252` and HEAD.

## 5. Repo constraints relevant to any change here

- Iteration gate: `./scripts/check.sh` — `cargo check` + `cargo test` + `clippy -D warnings` (`scripts/check.sh`; AGENTS.md). The commit gate runs it with `SKIP_E2E=1` (filters `cli_headless::` e2e tests but still compiles them); the formatting-aware gate is `./scripts/check_full.sh`, and the rusty-hook pre-commit runs `SKIP_E2E=1 ./scripts/check.sh && cargo fmt && cargo fmt --check` (AGENTS.md).
- Cargo must run through `./cargo.sh` (sets `CARGO_HOME=./.cache/cargo`); bare `cargo` fails in this sandbox (AGENTS.md). Windows compile gate: `./cargo.sh test --no-run --target x86_64-pc-windows-gnu` (the bug is reported on Windows).
- Tests pinning the CURRENT behavior (a semantics change must update them):
  - `src/gui/chrome.tests.rs:101-118` — `close_decision`: plain close → `HideToTray` (101-106); OK/Cancel button → `Exit` (108-113); tray exit → `Exit` (115-118).
  - `src/gui/app.tests.rs:765-880` — `settings_child_close_hides_to_tray_and_reverts_draft` (X-close path; asserts no `Close` to the child and no `CancelClose` to the ROOT).
  - `src/i18n.tests.rs:74` — `bottom.cancel == "Cancel"` (locale-key contract; ru «Отмена» at `locales/app.yml:250-252`).
  - Placement convention: sibling `<module>.tests.rs` attached at module end (`src/gui/chrome.rs:73-75`, `src/gui/app.rs:1779-1781`; AGENTS.md *Testing*).
- Headless mode: `virshot shot` one-shot CLI (`tests/e2e/cli_headless.rs`) and the no-GUI park loop (`park_without_gui`, `src/main.rs:714-830+`) never run the settings UI — unaffected by this bug or any fix.
- Multi-window management: ROOT inert (`src/gui/window.rs:144-167`); children: settings `"virshot-settings"` (`src/gui/app.rs:202-204`), About `"virshot-about"` (`src/gui/app.rs:1045-1048`, state `src/gui/app.rs:599-605`), update dialog `"virshot-update"` (`src/gui/app.rs:194-196`); toast/overlay chips are separate child viewports via `OverlayHost` (`crates/overlay/src/host.rs`). egui GCs a child viewport it did not see registered this pass (`src/gui/app.rs:41-49`, `src/gui/app.rs:1256-1269`) — the settings child is re-registered every pass (`src/gui/app.rs:1236-1248`), which is what makes «hide» (`Visible(false)`) distinct from «destroy» (stopping registration).
- eframe 0.37 constraints (verified in the locked source, `src/gui/app.rs:13-58`): no `App::should_exit`; exit only via viewport close commands; an X close is observable only in the owning viewport's paint pass (`src/gui/app.rs:358-362`, `src/gui/app.rs:1259-1267`); `CancelClose` must be emitted in the pass that observed `close_requested()` (`src/gui/app.rs:16-19`); eframe reveals the ROOT after its first painted frame (`src/gui/app.rs:26-34`, `src/gui/window.rs:120-143`).
- `unsafe` forbidden (`#![forbid(unsafe_code)]`); exactly one winit `EventLoop` per process (AGENTS.md).
- Tray: `tray-icon` with the ksni backend, polled in `logic` (`src/gui/app.rs:1000-1059`; AGENTS.md); tray events never wake the loop — the 500 ms `TRAY_POLL_TICK` repaint keeps polling alive (`src/gui/app.rs:133-137`, `src/gui/app.rs:1748-1752`).