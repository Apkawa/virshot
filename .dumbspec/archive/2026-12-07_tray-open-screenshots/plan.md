# 2026-12-07_tray-open-screenshots: implementation plan (tray item "Open screenshots folder")

Spec — [spec.md](./spec.md); research — [research.md](./research.md).

**Format:** each stage = TDD (red test → green implementation → refactor) + a commit at the end.
This file is a **living progress journal** — update statuses as work proceeds.

Legend: `[ ]` not started · `[~]` in progress · `[x]` done.

---

## Stage 0 — Research + spec + plan
- [x] Create task branch `2026-12-07_tray-open-screenshots` and record raw request in `draft.md`
- [x] Refine draft with user answers (item after Settings; create missing dir; label confirmed)
- [x] Research tray menu, save-path config, existing helpers, tray-icon version (findings in `research.md`)
- [x] Write spec v1 (scope, approach, constraints, no open questions)
- [x] Write this plan

**Criterion:** `spec.md` v1 and `plan.md` exist; task committed on the task branch.
**Commit:** `docs(spec): add tray open-screenshots-folder task spec and plan`

## Stage 1 — `open_folder` module (create-if-missing + open via OS)
- [x] Add failing unit tests in `src/open_folder.tests.rs` (attached sibling module): missing dir is created (`create_dir_all`), existing dir is not touched, error path returns typed error
- [x] Implement `src/open_folder.rs`: `pub(crate)` entry `open_screenshots_folder(path) -> Result<()>` that creates the dir if missing, then spawns the platform opener — `explorer <path>` under `#[cfg(windows)]`, `xdg-open <path>` under `#[cfg(target_os = "linux")]`; typed thiserror enum; tolerate explorer's non-zero exit on Windows
- [x] Run `SKIP_E2E=1 ./scripts/check.sh` — tests green, clippy clean

**Criterion:** new module compiles; its unit tests pass; `./scripts/check.sh` exits 0.
**Commit:** `feat(tray): add open_folder module for opening the screenshots directory`

## Stage 2 — tray menu item, action mapping, i18n labels
- [x] Add new menu-id constant and `TrayAction::OpenScreenshotsFolder` variant in `src/tray.rs`; map the id in `action_for_menu_id()`
- [x] Append the new item in `build_menu()` immediately after the Settings item (`src/tray.rs`)
- [x] Add the label key to `locales/app.yml` in all 6 locales (en/ru/zh-CN/es/ja/ko) — ru: «Открыть папку со скриншотами»
- [x] Update `src/tray.tests.rs`: menu-id → action mapping test for the new item, item order test (after Settings, before About), catalog label rendering
- [x] Run `SKIP_E2E=1 ./scripts/check.sh` — tray + i18n tests green

**Criterion:** tray tests cover the new item/order/mapping; `src/i18n.tests.rs` passes with the key in all 6 locales; `./scripts/check.sh` exits 0.
**Commit:** `feat(tray): add "Open screenshots folder" menu item after Settings`

## Stage 3 — dispatch wiring at both action sites
- [x] Handle `TrayAction::OpenScreenshotsFolder` in `SettingsApp::logic` (`src/gui/app.rs`): call `open_folder` with `self.applied.general.save_path`, log success/failure via `tracing`, never panic
- [x] Handle the same action in the no-GUI park loop (`src/main.rs`): call `open_folder` with `settings.general.save_path`
- [x] Run `SKIP_E2E=1 ./scripts/check.sh`, then full `./scripts/check.sh` (e2e included) at this boundary
- [x] Manual-verify note: on a Windows host the tray item opens Explorer at the save path; on Linux `xdg-open` opens the file manager (documented for the user; actual host verification happens on the user's machines)

**Criterion:** both dispatch sites handle the new action; `./scripts/check.sh` (full, incl. e2e compile+run) exits 0; app behavior unchanged for existing items.
**Commit:** `feat(tray): wire "Open screenshots folder" action to the open_folder module`

## Stage 4 — final gate
- [x] Run `./scripts/check_full.sh` (check + cargo fmt + fmt --check)
- [x] Ask the user to confirm the task is done; only then move `.dumbspec/current/…` → `.dumbspec/archive/…`

**Criterion:** `check_full.sh` exits 0; user confirmed completion (archive only after explicit approval).
**Commit:** `chore(spec): finalize tray open-screenshots-folder plan`