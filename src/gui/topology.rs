//! Monitor topology watch for hot-plug recovery (task
//! `2026-12-08_overlay-monitor-hotplug`, spec §Approach): the eframe logic
//! pass re-enumerates monitors at ~1 Hz and pushes the fresh list to
//! `OverlayHost` (`set_monitors`) and the toast service (`ToastHandle::
//! set_monitors` → `ToastCommand::SetMonitors`) ONLY when the list changed.
//! This module holds the pure decision half — throttle, change detection,
//! and the empty-list guard — with ALL time INJECTED (`Instant` passed in
//! by the caller), so its tests are deterministic (no sleeps).
//!
//! Agreed API shape (RED stage — `topology.tests.rs` pins the contract):
//!
//! - `TopologyWatch::new(initial, interval)` caches the initial rects and
//!   the poll interval; the last-check clock is armed at construction (the
//!   startup enumeration counts as the first check, so the first `due`
//!   fires one interval after startup).
//! - `TopologyWatch::due(now)` is true once at least `interval` has passed
//!   since the last check (>= semantics — exactly at the deadline the watch
//!   is due); the caller enumerates only when true.
//! - `TopologyWatch::observe(now, fresh)` records a fresh enumeration: it
//!   returns `Some(fresh)` only when the fresh list differs from the cached
//!   one AND is non-empty (a transient mid-reconnect enumeration with zero
//!   monitors must not wipe the last known list), and it updates the time
//!   bookkeeping in ALL cases.
//!
//! Whole-list replacement, no identity matching (spec §Approach point 2):
//! `HMONITOR`/`\\.\DISPLAYn` are unstable across reconnects, so a changed
//! topology replaces the list wholesale — the comparison is plain `Vec`
//! equality on `overlay::MonitorRect` (physical rect + DPI scale; the type
//! already derives `Debug`/`Clone`/`Copy`/`PartialEq`).

use std::time::Duration;
use std::time::Instant;

use overlay::MonitorRect;

/// The pure decision half of the hot-plug watch: a cached monitor list plus a
/// throttle clock. Time is INJECTED (`Instant` passed in by the caller), so
/// the tests are deterministic (no sleeps) — see the module doc for the
/// contract each method pins.
pub(crate) struct TopologyWatch {
    /// Last known monitor list — what `due`/`observe` compare against and
    /// what downstream consumers get until the next change. Never replaced by
    /// an empty enumeration (the empty-list guard in [`observe`]).
    cached: Vec<MonitorRect>,
    /// When the last enumeration/check happened; the first poll is due
    /// `interval` after this. Armed at construction (the startup enumeration
    /// counts as the first check).
    last_check: Instant,
    /// Throttle: the minimum gap between enumerations (~1 Hz in the app loop).
    interval: Duration,
}

impl TopologyWatch {
    /// Cache `initial` and arm the throttle clock at construction: the startup
    /// enumeration is the first check, so the first poll fires one `interval`
    /// after `new` (no time parameter — the clock is `Instant::now()`).
    pub(crate) fn new(initial: Vec<MonitorRect>, interval: Duration) -> Self {
        Self {
            cached: initial,
            last_check: Instant::now(),
            interval,
        }
    }

    /// True once at least `interval` has elapsed since the last check —
    /// `>=` semantics: exactly at the deadline the watch IS due. The caller
    /// enumerates only when this is true.
    pub(crate) fn due(&self, now: Instant) -> bool {
        now - self.last_check >= self.interval
    }

    /// Record a fresh enumeration at `now`. Returns `Some(fresh)` only when
    /// the list differs from the cached one AND is non-empty — a transient
    /// mid-reconnect enumeration with zero monitors must never wipe the last
    /// known list — and updates the cache on that path only. The due clock
    /// resets in ALL cases (Some and None alike): every enumeration, changed
    /// or not, is a check.
    pub(crate) fn observe(
        &mut self,
        now: Instant,
        fresh: Vec<MonitorRect>,
    ) -> Option<Vec<MonitorRect>> {
        self.last_check = now;
        if fresh.is_empty() || fresh == self.cached {
            return None;
        }
        self.cached.clone_from(&fresh);
        Some(fresh)
    }
}

#[cfg(test)]
#[path = "topology.tests.rs"]
mod tests;
