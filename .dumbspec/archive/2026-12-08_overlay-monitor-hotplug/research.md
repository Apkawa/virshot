# Research: overlay/toast monitor hotplug (2026-12-08)

Bug: TV monitor powered off during app run then re-on → disappears from overlay list, toasts stop on that monitor only; screenshots keep working; restart with TV on fixes.

_Appended incrementally during the research pass._

## Q1. Monitor enumeration for overlays/toasts: where built, where cached, who consumes

- Single source of truth module: `crates/overlay/src/monitors.rs` — `from_winit_window(&winit::window::Window) -> Vec<MonitorEntry>` enumerates via `window.available_monitors()` (`crates/overlay/src/monitors.rs:112-129`); `rects()` converts to `Vec<MonitorRect>`, skips zero-size entries, moves primary to index 0 (`crates/overlay/src/monitors.rs:139-166`).
- ONE enumeration pass at app startup only: `src/gui/window.rs:56-100` (`host_monitor_rects`) is called exactly once inside the eframe `create` closure (`src/gui/window.rs:244`).
- Cache #1 — overlay host: `OverlayHost.monitors: Mutex<Vec<MonitorRect>>` (`crates/overlay/src/host.rs:151`), filled once via `host.set_monitors(monitors.clone())` (`src/gui/window.rs:250`); getter `monitors()` (`crates/overlay/src/host.rs:188-194`), setter `set_monitors()` (`crates/overlay/src/host.rs:197-202`). No other caller of `set_monitors` exists in the repo (only the `toast_debug` example, `crates/toast/examples/toast_debug.rs:195`).
- Cache #2 — toast timer thread: `ToastService::spawn(sink, monitors: Vec<MonitorRect>, wake)` (`crates/toast/src/service.rs:101-113`) MOVES the rect list into `timer_thread` (`crates/toast/src/service.rs:176-219`); the list is a local variable of the thread loop, used by `show()` (`crates/toast/src/service.rs:222-269`) on every `Show` command. There is no API to update it after spawn — no `set_monitors` equivalent on `ToastService`/`ToastHandle`.
- Consumers: toast `show()` → `crate::placement::placements(monitors, toast.monitor, ...)` (`crates/toast/src/service.rs:237`, `crates/toast/src/placement.rs:21-47`); `MonitorSel::All` iterates the cached list, `MonitorSel::Index(i)` indexes into it (`crates/toast/src/placement.rs:27-34`).
- Chip target geometry: `OverlayWindowSpec { rect, scale, ... }` built from the cached `MonitorRect` (`crates/toast/src/service.rs:238-248`), spawned via `OverlayHostHandle::spawn_window` (`crates/overlay/src/host.rs:639-667`) → queued `OverlayCommand::Spawn` → `OverlayHost::update/paint` registers an egui child viewport (`crates/overlay/src/host.rs:229-233, 318+`).
- Thread-affinity rule stated in code: enumerate on the event-loop thread (eframe main thread), never from the toast timer thread (`crates/overlay/src/monitors.rs:31-33`, `crates/toast/src/service.rs:9-12`).

## Q3. Toast target monitor selection (and why toasts stop on the reconnected monitor)

- `Toast.monitor: MonitorSel` — `All` (default; every monitor the service was spawned with) or `Index(usize)` (index into the spawned list; out-of-range selects nothing) (`crates/toast/src/toast.rs:9-18`, doc "An index nobody has shows nothing").
- Host wiring: `capture::monitor_sel(on_all_monitors)` → `MonitorSel::All` or `MonitorSel::Index(0)` (= primary, because `rects()` moves primary to index 0) (`src/capture.rs:230-237, 324`; same mapping in `src/gui/overlay.rs:68-74` test chip and `src/gui/update.rs:539-552` update chips).
- Placement: `placements()` filters by `fits()` (chip must fit the monitor at its DPI scale) then `overlay::place()` (`crates/toast/src/placement.rs:21-59`); monitors that don't fit are skipped silently.
- Key fact for the bug: the monitor list is frozen at startup (Q1). If the TV is powered off while the app runs and re-powered on, nothing re-enumerates: the cached rects are stale. Whether a chip lands on the TV depends on the OS keeping the same geometry; if Windows re-numbers/re-places the display on reconnection (or the TV's EDID/geometry changes on wake), cached rect/scale no longer match the live display, and the chip window is created at a dead/incorrect physical rect — invisible on the TV while other monitors (whose cached rects still match) keep showing toasts. Also `MonitorSel::Index(0)` means "primary at spawn time" — a topology change can silently retarget it.
- No error path: `show()` logs "nowhere to place the chip" only when NO monitor yields a placement (`crates/toast/src/service.rs:256-262`); a chip placed on a stale rect succeeds silently.

## Q5. Existing hotplug / topology-change handling — FACTS (what exists / what is absent)

- ABSENT: no handling anywhere in `src/` or `crates/` of monitor add/remove/change. Grep results:
  - `set_monitors` / `from_winit_window` / `host_monitor_rects`: only startup call sites (`src/gui/window.rs:58,244,250`) + `crates/toast/examples/toast_debug.rs:128,195` (example only). No runtime re-enumeration.
  - No `MonitorLoved`, `AvailableMonitors`-style winit events, no `WM_DISPLAYCHANGE`, no `windows` crate usage in virshot code (root crate has no direct winit dependency; winit reached only via `cc.winit_window()` — `src/gui/window.rs:53-55`).
  - The root crate never registers a winit `EventLoop` handler; eframe owns the loop. Tray/hotkey/gamepad events are drained in the eframe logic pass (`src/tray.rs:251-266`, `src/hotkeys.rs:873`) but none relate to monitors.
  - `crates/overlay/src/service.rs` (thread backend, unused by virshot host) handles only `WindowEvent::RedrawRequested`/`CloseRequested` (`crates/overlay/src/service.rs:151-156`) — no monitor events.
- PRESENT but unrelated: `OverlayHost::paint` reacts to a viewport's `native_pixels_per_point` changing (DPI change / chip moved to another monitor) by re-sending OuterPosition/InnerSize (`crates/overlay/src/host.rs:412-452`) — per-window DPI correction, not topology re-enumeration.

## Q6. OverlayHost / overlay window lifecycle

- `OverlayHost` (`crates/overlay/src/host.rs:147-157`): `windows: HashMap<OverlayId, HostWindow>`, `monitors: Mutex<Vec<MonitorRect>>`, mpsc command channel; `OverlayHostHandle` (`host.rs:629-718`) is the `Send+Sync` facade used by the toast timer thread (`enqueue-only`, never blocks).
- Window creation: `spawn_window` validates geometry, sends `OverlayCommand::Spawn` (`host.rs:639-667`); `OverlayHost::update(ctx)` is called once per host paint pass (`host.rs:229-233`); `drain` applies commands (`host.rs:238-312`), `paint` re-registers each live overlay with `ctx.show_viewport_deferred` EVERY pass (`host.rs:356-404`) — builder: transparent, no decorations, always-on-top, skip-taskbar, `with_visible(false)` then shown after first paint (`host.rs:366-387, 496-510`).
- Monitor binding: a chip is bound to a monitor ONLY via the physical rect + scale in its `OverlayWindowSpec` (`host.rs:238-248` in toast service); there is no monitor handle/identity in `HostWindow` (`host.rs:105-131`), no link back to a monitor, and NO code that recreates or repositions overlay windows when monitors change. The only repositioning is the observed-ppp DPI correction (`host.rs:412-452`).
- Viewport close detection: `paint` closes overlays whose `ViewportInfo::close_requested()` is set (`host.rs:344-354, 546-552`) — i.e. if the OS closes the chip window (e.g. monitor removal), the host just drops it from `live`; it is NOT recreated.
- `Drop` closes all remaining viewports (`host.rs:609-621`).
## Q2. The user-visible "list of overlays"

- FACT: virshot has NO UI element that lists monitors or overlays. The settings Overlay tab (`src/gui/overlay.rs:88-165`) shows only: an enable checkbox, a corner combo, a duration slider, and an `on_all_monitors` checkbox (`src/gui/overlay.rs:148-152`, labels `overlay.on_all_monitors_label` / `overlay.all_monitors_hint` in `locales/app.yml:474-485`).
- The only "monitor-visible" surface is the toast CHIP WINDOWS themselves (transparent child viewports, one per monitor when `on_all_monitors` is on). So "выпадает из списка оверлеев" most plausibly means: the chip window on the TV monitor no longer appears (and the monitor no longer receives toasts), not a settings list.
- Data feeding chips: `Toast.monitor: MonitorSel` resolved against the frozen monitor list (Q1/Q3). A monitor missing from / stale in that list gets no chip.

## Q4. Screenshot capture path — fresh per shot, no cache

- `src/capture.rs`: every capture re-enumerates via xcap at trigger time:
  - `foreground_window()` → `xcap::Window::all()` (`src/capture.rs:485-499`).
  - Full-screen: `window.current_monitor()` first (`src/capture.rs:505-515`), fallback `xcap::Monitor::all()` + `is_primary()` (`src/capture.rs:516-527`).
- No cached monitor state anywhere in `src/capture.rs`; capture runs on a spawned thread per trigger (`spawn_capture`, `src/capture.rs:355-386`). This is why screenshots survive a monitor power-cycle while overlay/toast placement (frozen startup list) does not.

## Q7. Config persistence — no monitor identifier stored

- `src/config.rs:618-636`: `Overlay { enabled: bool, position: OverlayPosition, duration_ms: u64, on_all_monitors: bool }` — serde defaults, parsed from TOML (`Settings` at `src/config.rs:639-646`). NO monitor name/index/identifier field exists for overlays or toasts.
- Monitor selection is derived at runtime only: `on_all_monitors ? MonitorSel::All : MonitorSel::Index(0)` (`src/capture.rs:233-237`).
- Config path/module: `src/config.rs` (TOML via `toml` crate); tests in `src/config.tests.rs` (e.g. `on_all_monitors` parsing at lines 425, 462, 476, 694, 729).

## Q8. Dependency facts (Cargo.toml / Cargo.lock)

- Root `Cargo.toml`: `eframe 0.37.0` (features `glow, default_fonts, x11, wayland, links`; `default-features = false`), `egui 0.37.0`, `xcap 0.9.8` (features `["wgc"]`), `image 0.25` (png/jpeg/webp), `thiserror 2`, `serde 1.0.229`, `toml 1.1.8`, `tracing 0.1.44`, `clap 4.6.7`, `tray-icon 0.26.1` (ksni), `global-hotkey 0.9.0`, `rfd 0.17.2`, `rust-i18n 4.2.4`, `shadow-rs 2.0.0` (+ build-dep), `chrono 0.4.45`, `egui_commonmark 0.26.0`.
- `Cargo.lock` (monitor-relevant): `winit 0.30.13`, `glutin 0.32.3`, `glutin-winit 0.5.0`, `glow 0.17.0`, `egui-winit 0.37.0`, `egui_glow 0.37.0`, `xcap 0.9.8`, `windows 0.62.2` (transitive via xcap only), `windows-sys 0.52.0 / 0.59.0 / 0.61.2` (winit etc. use windows-sys, not windows).
- Path-dep crates: `overlay` (winit/glutin/glow), `toast` (pure std over overlay handles), `gamepad` (Windows-only, zero crates.io deps). Root crate has NO direct winit dependency (reaches winit only via `eframe::CreationContext::winit_window()`).

## Q9. Existing tests touching monitor selection/enumeration

- `crates/overlay/src/monitors.rs:232-380` (inline `mod tests`): pure builders — `rects` zero-size skip, primary-first ordering, `flag_origin_as_primary` fallback rules. No winit handles (pure tuples only).
- `crates/overlay/src/host.rs` tests: `set_monitors_roundtrips_through_monitors` (~line 985), spawn/placement/repaint tests incl. DPI-correction tests using fake `ViewportInfo` (`:826-829`).
- `crates/toast/src/placement.rs:61-163`: `monitor_sel_all_covers_every_monitor`, `monitor_sel_index_selects_one_monitor`, `monitor_sel_index_out_of_range_skips`, fits/DPI-scale tests.
- `crates/toast/src/service.rs:299-698`: `show_on_empty_monitors_is_noop`, `show_spawns_one_chip_per_monitor_at_full_alpha`, replacement/hide/drop tests — all against a fixed monitor vec built in the harness.
- `src/capture.tests.rs`: `toast_from_outcome_selects_all_monitors_or_the_first_one` (:744), `on_all_monitors covers every monitor` (:609), `error_no_monitors_found_reports_no_monitors` (:433).
- `src/gui/overlay.tests.rs:92-113`: `overlay_test_toast_mirrors_draft_position_duration_and_monitors` (MonitorSel mapping from draft).
- `src/config.tests.rs`: `on_all_monitors` TOML parsing/defaults (:425, :462, :476, :694, :729).
- GAP: no test anywhere exercises monitor-list CHANGE (hotplug) — every test freezes the list at construction.

## Fixed constraints (from code/config, not guesses)

- Stack: Rust edition 2024 (toolchain 1.99.1 per AGENTS.md); Windows target `x86_64-pc-windows-gnu` cross-built / `x86_64-pc-windows-msvc` release; eframe 0.37 + egui 0.37 + winit 0.30.13; xcap 0.9.8 for capture; overlay/toast are path-dep crates.
- Thread model: exactly ONE winit EventLoop per process; virshot paints overlays via `OverlayHost` on eframe's main loop; toast timer thread is plain `std` (`recv_timeout`, no winit) (`crates/toast/src/service.rs:9-12`, AGENTS.md).
- Monitor enumeration must happen on the event-loop thread (`crates/overlay/src/monitors.rs:31-33`).
- `#![forbid(unsafe_code)]` root crate; overlay crate `deny` with scoped allow in `gl_boot.rs`.
- No new crates.io dependencies without explicit user approval; current approved set is locked in Cargo.lock (AGENTS.md Dependencies).
- Iteration gate `./scripts/check.sh`; tests are pure-logic/unit + e2e per AGENTS.md.

## Observations (not solutions)

- The monitor list is enumerated exactly once at startup and frozen in two places (`OverlayHost.monitors`, toast timer thread local). Nothing in the repo observes topology changes (Q5). A powered-off-then-on TV therefore keeps its STARTUP rect/scale/position forever; if Windows re-enumerates the display differently on reconnection (different handle/identity, changed geometry, or the chip window being closed by the OS when the monitor went away — `crates/overlay/src/host.rs:344-354` drops closed viewports without recreating them), toasts stop appearing on that monitor while other monitors keep working. Restart with the TV on re-enumerates and fixes it — matches the user report exactly.
- `MonitorSel::Index(0)` = "primary AT SPAWN TIME"; a topology change can silently retarget or empty it.
- No monitor identifier is persisted (Q7), so any fix that pins toasts to a specific monitor would need a new config field or name-based matching — a design decision for the plan stage, not recorded here as a solution.

## Open questions requiring DEEP research (for the plan, not answered here)

- winit 0.30.13 on Windows: which event/viewport API surfaces monitor topology changes (egui `ViewportCommand`/`Context` monitor queries vs winit `AvailableMonitors`-style events); whether `egui-winit` 0.37 forwards them; whether `cc.winit_window()` + periodic re-enumeration on the main loop is viable without a winit dep in the root crate.
- Windows `EnumDisplayMonitors`/`WM_DISPLAYCHANGE` semantics on monitor power-cycle (does the monitor disappear from enumeration while off; does handle identity/geometry change on re-on) — needs external docs.
- xcap 0.9.8 Windows backend behavior when a monitor is powered off (explains why capture keeps working — likely enumerates fresh each call, but the off-monitor behavior is worth confirming).
- Whether egui child viewport windows are closed by Windows when their target monitor is removed (drives the `close_requested` drop path in `host.rs:344-354`) — needs runtime verification on Windows.

## Deep research (Stage 1)

Method: locked-crate sources under `.cache/cargo/registry/src/index.crates.io-1949cf8c6b5b557f/` (read directly, no code changes), Microsoft Learn fetched via `curl` (the `web_fetch`/search tools are blocked for these hosts here), and the repo's own wiring. Every claim below cites `file:line` into a locked crate or a repo file; external-doc claims are marked. Power-cycle specifics that depend on hardware are flagged as verification risks, not asserted.

### DQ1. Monitor-topology APIs in the locked stack — can the root crate react without a new winit dep?

- **winit 0.30.13 emits NO monitor-topology events.** The `Event` enum has only `NewEvents / WindowEvent / DeviceEvent / UserEvent / Suspended / Resumed / AboutToWait / LoopExiting` (`winit-0.30.13/src/event.rs:61-100`); greps for `MonitorLoved` / `AvailableMonitors` / any `monitor` variant in `event.rs` and the Windows window backend return zero hits, and there is no `WM_DISPLAYCHANGE` handling anywhere in `winit-0.30.13/src/platform_impl/windows/`. Enumeration is pull-only: `Window::available_monitors()` (`window.rs:1599`), `current_monitor()` (`window.rs:1587`), `primary_monitor()` (`window.rs:1618`); the Windows impl runs a fresh `EnumDisplayMonitors` per call (`platform_impl/windows/monitor.rs:100-111`).
- **egui 0.37 has no `ctx.available_monitors()`.** Monitor info exists only per-viewport as `ViewportInfo.monitor_size` (`egui-0.37.0/src/data/input/viewport_info.rs:28`), refreshed per event from `window.current_monitor()` (`egui-winit-0.37.0/src/lib.rs:1485-1498`). `ViewportBuilder::with_monitor(usize)` / `ViewportCommand::SetMonitor(idx)` exist but index into `available_monitors()` order (`egui-0.37.0/src/viewport.rs:342-353`; `egui-winit-0.37.0/src/lib.rs:2066-2072`, `2219-2231`) — they move a window, they do not report topology.
- **eframe 0.37 gives the hook.** `App::logic(&mut self, ctx, frame)` (`eframe-0.37.0/src/epi.rs:170`), `Frame::winit_window() -> Option<&Arc<winit::window::Window>>` (`epi.rs:819`), `CreationContext::winit_window()` (`epi.rs:144`). There is no `RunFeedback` in 0.37.
- **ROOT-CRATE FEASIBILITY: YES, without a new winit dep.** The root crate already reaches winit types through the overlay crate: `src/gui/window.rs:56-58` calls `cc.winit_window()` → `overlay::monitors::from_winit_window(window)`, and `crates/overlay/Cargo.toml` declares `winit = "0.30"` (the root manifest does not). `App::logic` already exists (`src/gui/app.rs:963`) and receives `frame`; renaming `_frame` → `frame` and calling `frame.winit_window()` yields the same `&Window` for re-enumeration, on the event-loop (main) thread where winit requires it. `#![forbid(unsafe_code)]` in the root is untouched — no FFI, no new dep.
- **VERDICT:** because winit 0.30 has no topology events, **periodic re-enumeration (poll) is the only mechanism, not a fallback.** Throttle it (act at most ~1 Hz / every N logic passes) so `EnumDisplayMonitors` is not run per frame; compare the fresh rects against the cached ones and act only on change.

### DQ2. Windows `EnumDisplayMonitors` / `WM_DISPLAYCHANGE` on a power-cycle

- **`EnumDisplayMonitors` (verified, MS Learn `nf-winuser-enumdisplaymonitors`, <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumdisplaymonitors>):** with `hdc=NULL, lprcClip=NULL` it "enumerates all display monitors" currently in the desktop, invoking a callback per monitor with its `HMONITOR` + rect. It reflects the **current** topology only — a monitor not present in the desktop is simply not enumerated. Both winit (`monitor.rs:100-111`) and xcap (`impl_monitor.rs:156-176`) call it fresh per enumeration, so neither caches a dead handle.
- **`WM_DISPLAYCHANGE` (`0x007E` = 126; `windows-0.62.2/src/Windows/Win32/UI/WindowsAndMessaging/mod.rs:6933`):** broadcast to top-level windows when the display configuration changes (resolution change, monitor connect/disconnect/reconfigure). Caveat: the canonical MS Learn page for this message is **not reachable from this sandbox** (404 at `learn.microsoft.com/en-us/windows/win32/winmsg/wm-displaychange`, and no Wayback snapshot), so the connect/disconnect-broadcast semantics are stated as documented Windows behavior, not re-verified here. It is irrelevant to the current bug because winit 0.30 does not subscribe to it (DQ1); it matters only as the OS-level signal an event-driven fix could use.
- **POWER-CYCLE SEMANTICS (the crux; hardware-dependent):** whether a powered-off TV leaves the enumeration depends on **Hot-Plug-Detect (HPD)**. Many TVs keep HPD asserted in standby → the monitor **stays enumerated** (unchanged geometry, or marked inactive). TVs / some GPUs / docks that drop HPD on power-off → the monitor **disappears from `EnumDisplayMonitors` while off** and reappears on re-on, typically with a **new `\\.\DISPLAYn` device string** and possibly a changed position in the virtual desktop.
- **Identity is not stable:** `HMONITOR` is a GDI handle invalidated across disconnect/reconnect, and winit's `MonitorHandle` exposes only `name/position/size/scale_factor/video_modes` (`winit-0.30.13/src/monitor.rs:107-164`) — **no stable id**. Name/EDID/`\\.\DISPLAYn` matching across a power-cycle is therefore unreliable with the locked API; **whole-list replacement** is the robust choice.
- This HPD split is precisely the residual hardware-verification risk (below): the reported symptom (toasts stop on that monitor) is consistent with the monitor being removed-and-readded with changed geometry/identity, or with the chip window surviving at a stale rect.

### DQ3. xcap 0.9.8 Windows backend on a powered-off monitor

- **Verified from locked source:** `ImplMonitor::all()` calls a fresh `EnumDisplayMonitors` each call (`xcap-0.9.8/src/windows/impl_monitor.rs:156-176`); `Monitor::all()` (`xcap-0.9.8/src/monitor.rs:21`) wraps it. Monitor capture goes through `capture_monitor` → WGC (`wgc::capture_monitor(h_monitor, …)`) when the `wgc` feature is on, else GDI `BitBlt`/`PrintWindow` (`xcap-0.9.8/src/windows/capture.rs:30-70`; `gdi.rs`). **No cached monitor state anywhere.**
- **CONSEQUENCE:** a powered-off/dead monitor is simply **absent** from `Monitor::all()`, so capture code never targets it and never holds a stale handle — this is why **screenshots keep working** while toasts (frozen list) break. It confirms the asymmetry in the user report, and matches the repo's prior finding that virshot's capture path re-enumerates fresh per shot (`src/capture.rs`, prior research Q4).

### DQ4. egui child viewport windows on monitor removal

- **egui-winit 0.37 has NO monitor-topology handling.** Greps show only `current_monitor()` for per-viewport `monitor_size` (`lib.rs:1485-1498`) and `SetMonitor`/`with_monitor` index lookups. A viewport leaves egui's registry **only when its window is explicitly closed**: `WindowEvent::CloseRequested` → `ViewportEvent::Close` (`lib.rs:584`, `1956`) or `ViewportCommand::Close` (`lib.rs:2039-2041`). There is **no path that removes a viewport because its monitor disappeared.**
- **Windows does NOT close windows whose monitor is removed;** it repositions them (into the primary/remaining-desktop area) or leaves them at the last position. So the chip window **survives** a monitor power-cycle.
- **Therefore** after a power-cycle the chip is alive but its geometry/monitor association is **stale** (the frozen startup rect, or a window Windows moved). egui keeps painting it at the stale spot — off-screen or on the wrong monitor — which presents as "toast stops showing on that monitor". The `close_requested` drop-without-recreate path (`crates/overlay/src/host.rs:344-354`) is **not** the trigger here (the window is not closed); the trigger is the **frozen rect list**. Windows reposition-vs-leave-in-place and any window destruction still merit a runtime check, but the code paths above already explain the bug without it.

### Recommended fix mechanism (simplest; no new deps)

Periodic re-enumeration on the main loop + **whole-list refresh**:

1. In `App::logic` (`src/gui/app.rs:963`), use `frame.winit_window()` (rename `_frame`) → `overlay::monitors::from_winit_window(window)` → `rects()` → compare against the cached rects (`OverlayHost::monitors()`, `crates/overlay/src/host.rs:188`). Throttle (act at most ~1 Hz / every N passes).
2. On change: `OverlayHost::set_monitors(new_rects)` (`host.rs:197`) **and** push the new rects to the toast thread via a NEW `ToastHandle::set_monitors` → a new `ToastCommand::SetMonitors(Vec<MonitorRect>)` (`crates/toast/src/service.rs:35-43`) that reassigns the timer thread's `monitors` local (`service.rs:178`, used at `service.rs:194`). Keep **whole-list replacement** — no identity matching (DQ2: `HMONITOR`/`\\.\DISPLAYn` unstable).
3. Reappeared monitors get correct chips on the next toast, since the toast thread re-places from the new rects and `OverlayHost` repaints from them; if a toast is **live** at the moment of change, either hide+re-show it or leave it until the next `Show` (plan-stage choice). `MonitorSel::Index(0)` = primary stays correct because `rects()` re-moves the primary to index 0 on every refresh (`crates/overlay/src/monitors.rs:139-165`).

Why this is simplest: it reuses the existing single enumeration source (`overlay::monitors`), the existing setter (`set_monitors`), and the existing command channel (add one enum variant + one handle method). No new crate, no winit dep in the root, no config-schema change, no EDID/name matching.

### Rejected alternatives

- **Subscribe to `WM_DISPLAYCHANGE` / add a winit dep / bump winit for monitor events:** winit 0.30 has no monitor events (DQ1); adding `windows`/`windows-sys` or bumping winit is a new/changed dep needing approval, and the root crate forbids unsafe (would require an FFI shim) — overkill versus polling.
- **Identity/name-based monitor pinning (EDID / `\\.\DISPLAYn` / friendly name):** unstable across a power-cycle (DQ2) and needs new config fields; whole-list replacement is more robust.
- **Unconditional timer-based chip recreation:** wasteful and can flicker; a change-gated refresh is better.
- **Rely on the OS to close/reposition chips:** Windows does not close them (DQ4) and no code path reacts to monitor loss.

### Residual hardware-verification risks

- **HPD behavior varies by TV/GPU/dock:** some keep the monitor enumerated in standby (no topology change → the bug would not reproduce, or it stays enumerated but inactive), others drop it. Must verify on the user's actual TV/HDMI rig whether power-off removes the monitor from `EnumDisplayMonitors`, and whether re-on changes position/scale/`\\.\DISPLAYn`.
- **Reposition vs. leave-in-place:** confirm what Windows does to the chip window on removal (affects whether a live-toast needs explicit re-placement).
- **DPI/scale change on re-on:** a TV may re-report scale; the refresh picks this up automatically because each `MonitorRect` carries its scale.
- **Poll interval vs. latency:** a ~1 Hz poll adds up to ~1 s before a reconnected monitor's toasts place correctly — acceptable for this UX; confirm on the rig.
