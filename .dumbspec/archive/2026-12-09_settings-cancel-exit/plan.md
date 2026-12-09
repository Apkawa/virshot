# 2026-12-09_settings-cancel-exit: implementation plan (Cancel hides settings to tray)

Spec — [spec.md](./spec.md); research — [research.md](./research.md).

**Format:** each stage = TDD (red test → green implementation → refactor) + a commit at the end.
This file is a **living progress journal** — update statuses as work proceeds.

Legend: `[ ]` not started · `[~]` in progress · `[x]` done.

---

## Stage 0 — Research + spec + plan
- [x] Capture draft from the user request (`draft.md`)
- [x] Git pre-checks: clean tree on `master`; branch `2026-12-09_settings-cancel-exit` created
- [x] Research: Cancel-vs-X causal chain, spec/test pinning, constraints (`research.md`)
- [x] Spec v1 written (Created + Changes seeded)
- [x] Plan written; commit the task files

**Criterion:** task dir contains draft/research/spec/plan committed on the task branch.
**Commit:** `docs(dumbspec): add 2026-12-09_settings-cancel-exit task files` (d4908e6)

## Stage 1 — Cancel hides settings to tray (TDD)
- [x] RED: add test `settings_cancel_hides_to_tray_and_reverts_draft` in `src/gui/app.tests.rs` — Cancel action must send `Visible(false)` to the settings CHILD (never `Close` to ROOT/child), revert the dirty draft, clear `settings_shown`, and leave the app resident (no exit path taken); run it and confirm it FAILS against current code
- [x] RED/cleanup: rename/rescope `close_decision_ok_or_cancel_button_closes_for_real` in `src/gui/chrome.tests.rs:108-113` to OK-only semantics (`close_decision` itself unchanged — only OK sets the exit flag now); keep the plain-close and tray-exit assertions
- [x] GREEN: in `src/gui/app.rs` rewire the `SettingsAction::Cancel` arm (~1133-1137) to the hide-to-tray path shared with X-close (~1176-1183): revert draft + cancel bind-capture (keep), `Visible(false)` to the settings child, clear `settings_shown`, do NOT call `request_window_exit` / do NOT set `close_for_exit`; update doc comments: `SettingsAction::Cancel` (~258), `close_for_exit` (~544-548), `request_window_exit` (~909-918), module contract (~35-40)
- [x] GATES: `./scripts/check.sh` green (test + clippy -D warnings); Windows cross-compile gate `./cargo.sh test --no-run --target x86_64-pc-windows-gnu`; `cargo fmt` via `./scripts/check_full.sh` before commit

**Criterion:** the new Cancel test passes; `./scripts/check.sh` and the Windows compile gate pass; OK/tray-Exit behavior tests still green. — MET, independent acceptance on d524408: all 6 checks PASS.
**Commit:** `fix(gui): Cancel button hides settings to tray instead of exiting` (d524408)

## Stage 2 — Product spec and stale comments
- [x] Update `docs/spec.md` §4.4: Cancel «откатывает draft, отменяет capture и скрывает окно настроек в трей (как крестик)» — remove «закрывает так же, как OK»
- [x] Update `docs/spec.md` §4.5: выход — только `Exit` из меню трея и кнопка `OK`; X и «Отмена» скрывают в трей
- [x] Update stale comment `src/tray.rs:48-49` («Exit — the only exit path») to match: exit via tray `Exit` or `OK`; update the `## Changes`-relevant spec wording consistency check (extra stale comments aligned: `src/main.rs:43-47`, `src/gui/mod.rs:6-9`)
- [x] GATES: `./scripts/check.sh` + `cargo fmt`

**Criterion:** docs/spec.md and code comments match the shipped behavior; gates green.
**Commit:** `docs(spec): Cancel hides to tray; exit via tray Exit or OK`

## Stage 3 — Final verification
- [x] Full gate: `./scripts/check.sh` (with e2e, no SKIP_E2E) — exit 0, e2e ran for real (9 passed / 1 ignored-by-design); Windows compile gate — exit 0
- [x] Report to the user; ask for confirmation before archiving the task

**Criterion:** all gates green on the final HEAD; user confirmed. — gates green on dab58ea (independent verification); user confirmed done on 2026-12-10 and requested squash-merge to master.
**Commit:** N/A