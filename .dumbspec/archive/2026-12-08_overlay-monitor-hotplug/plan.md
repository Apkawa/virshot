# 2026-12-08_overlay-monitor-hotplug: implementation plan (overlay/toast monitor hotplug recovery)

Spec — [spec.md](./spec.md); research — [research.md](./research.md).

**Format:** each stage = TDD (red test → green implementation → refactor) + a commit at the end.
This file is a **living progress journal** — update statuses as work proceeds.

Legend: `[ ]` not started · `[~]` in progress · `[x]` done.

---

## Stage 0 — Research + spec + plan

- [x] Capture user report into `draft.md` (raw, verbatim + facts)
- [x] Initial spec skeleton from draft
- [x] Refinement gate: user clarification applied (toasts fail on the TV monitor only; other monitors keep working)
- [x] Research pass (superficial, delegated to one subagent): monitor enumeration/caching, toast placement, capture path, hotplug handling absence, config, deps, tests → `research.md`
- [x] Refine spec to v1 (scope, approach, constraints, open questions)
- [x] Write this plan

**Criterion:** task files exist (`draft.md`, `research.md`, `spec.md` v1, `plan.md`); scope agreed with user; task committed on branch `2026-12-08_overlay-monitor-hotplug`.
**Commit:** `docs(dumbspec): add overlay-monitor-hotplug task (draft, research, spec v1, plan)`

## Stage 1 — Deep research: topology-change detection on Windows

Answers the four open questions from spec.md (external docs / crate source via `./scripts/cratedoc.sh`, web search where needed). Research only — no code changes.

- [x] winit 0.30.13 / egui-winit 0.37: which API surfaces monitor topology changes on Windows (events vs periodic `available_monitors()` polling); feasibility from the eframe loop without adding a winit dep to the root crate (`cc.winit_window()` path) — ANSWER: no monitor events in winit 0.30; polling is the only mechanism; feasible via `frame.winit_window()` with no new dep (research.md DQ1)
- [x] Windows `EnumDisplayMonitors` / `WM_DISPLAYCHANGE` semantics on monitor power-cycle: does the monitor disappear from enumeration while off; does identity/geometry change on re-power-on — ANSWER: `EnumDisplayMonitors` lists current desktop monitors only; identity unstable → whole-list replacement (DQ2)
- [x] xcap 0.9.8 Windows backend behavior on a powered-off monitor (confirms the capture-survival mechanism) — ANSWER: fresh enumeration per call, no cache; dead monitor absent → capture survives (DQ3)
- [x] Confirm/refute: does Windows close egui child viewport windows when their target monitor is removed (drives the drop-without-recreate path in `crates/overlay/src/host.rs:344-354`) — REFUTED: Windows does not close them; chips survive with stale geometry; frozen rect list is the trigger (DQ4)
- [x] Decide the detection mechanism + chip-recreation strategy; record decisions in `research.md` under a new "Deep research" section (English) — DECIDED: throttled ~1 Hz poll in `App::logic` + whole-list refresh (`set_monitors` + new `ToastCommand::SetMonitors`); no chip recreation needed (next toast places from fresh list); live toasts left untouched
- [x] Update `spec.md` with the decisions (v2 + `## Changes` entry)

**Criterion:** `research.md` has a "Deep research" section answering all four open questions with sources; `spec.md` v2 records the chosen mechanism; no blocking unknowns remain for implementation.
**Commit:** `docs(dumbspec): record deep-research decisions for monitor hotplug`

## Stage 2 — Toast service: live monitor-list update (TDD)

Exact step decomposition is finalized after Stage 1 (the update path shape depends on the chosen mechanism); one atomic checkbox = one agent.

- [x] Red: unit test in `crates/toast` — service updates its monitor list while running (currently frozen after `spawn`, `crates/toast/src/service.rs:101-113`); placement re-resolves `MonitorSel` against the new list — 3 tests added (red evidence: E0599 `set_monitors` not found on `ToastHandle`)
- [x] Green: implement the monitor-list update path — `ToastCommand::SetMonitors` + timer-thread drain arm (`monitors` reassignment) + `ToastHandle::set_monitors` (enqueue-only, mirrors `show`/`dismiss`); live toasts left untouched until next Show (v2 decision)
- [x] Refactor + run `./cargo.sh test -p toast` — 46 passed / 0 failed (independently re-verified by orchestrator); `clippy -p toast -D warnings` clean; Cargo.toml/Cargo.lock untouched

**Criterion:** new test fails before / passes after; existing toast tests green; no winit dependency added to the toast crate.
**Commit:** `feat(toast): allow updating the monitor list of a running toast service`

## Stage 3 — Overlay host: scope revised after Stage 1 (verify-then-fix)

DQ4 REFUTED the chip-recreation premise: Windows does not close chip windows on monitor removal, so chips survive with stale geometry and the v2 decision is "leave live toasts untouched; the next Show places from the fresh list". Host-side scope therefore shrinks to: verify whether the existing `set_monitors` (host.rs:197) already covers every host-side need on a list change, and add minimal reaction only if a concrete gap is found.

- [x] Verify (delegated, read-only) how `OverlayHost` consumes its `monitors` list — VERDICT: NO GAP. `drain`/`paint`/`update` never read `self.monitors`; placement uses per-window `spec.rect/.scale`; DPI correction uses observed ppp (host.rs:422-452), not the list; no indexing/panic assumptions; chips fully bound to spec; live chip on a power-cycled monitor stays at stale position until expiry/dismiss — no crash path
- [x] If a gap is found: red test + green implementation — N/A, no gap; no overlay-crate change needed
- [x] Run `./cargo.sh test -p overlay` — 54 passed / 0 failed (also `-p toast`: 46 passed)

Stage 4 wiring risks carried forward (from the verdict): push BOTH `host.set_monitors` and `toast.set_monitors` on change; re-enumerate via `overlay::monitors::from_winit_window` + `rects` (primary-first invariant); throttle via getter comparison; **execution-time decision: skip pushing an EMPTY fresh list** (transient mid-reconnect enumeration must not wipe the last known list — empty list would make the next Show a no-op).

**Criterion:** host-side need resolved with evidence (gap fixed or none proven); existing overlay tests (incl. DPI-correction tests) green; `#![deny(unsafe_code)]` discipline kept.
**Commit:** N/A (no code change; verdict recorded in plan + spec v3)

## Stage 4 — Root wiring on the eframe main loop + gates

- [x] Red: pure unit tests for the topology-poll helper — `src/gui/topology.rs` + sibling `topology.tests.rs`, 6 tests (`topology_watch_*`); red evidence: 7× E0433 (`.tmp/red-topology-test.log`); `MonitorRect` already derived `PartialEq` (no derive change needed)
- [x] Green: `TopologyWatch` implemented per pinned contract (`new` arms clock internally; `due` >= semantics; `observe` resets clock on all paths; empty-list guard keeps cache) + wired into `App::logic` (`_frame` → `frame`): when due, enumerate via `frame.winit_window()` → `overlay::monitors::from_winit_window` + `rects` (primary-first), push changed non-empty list to BOTH `overlay_host.set_monitors` and `toast_service.handle().set_monitors` (one justified clone); watch seeded at startup via `seed_topology_watch` (forced deviation: `new`'s signature pinned by sibling tests — seed runs back-to-back in the same create closure, no logic pass sees the empty cache); no winit type named in root crate, no new deps
- [x] Full gates: `./scripts/check_full.sh` exit=0 at the stage boundary (root 636 passed incl. 6 topology tests; toast 46; overlay 54; e2e 9 passed/1 ignored; clippy `-D warnings` clean; fmt applied). Note: the first run hit a rustc ICE from a CORRUPT incremental cache left by the WSL crash ("corrupt incremental compilation artifact ... may not deal well with OS crashes"); resolved by `rm -rf target/debug/incremental` — not a code defect

**Criterion:** all gates green; behavior locked by unit tests (topology change → updated lists → next toast places correctly on the reappeared monitor); hardware acceptance (user's TV power-cycle) is a separate user-side step after merge readiness.
**Commit:** `fix(gui): recover toast overlays after monitor topology change`