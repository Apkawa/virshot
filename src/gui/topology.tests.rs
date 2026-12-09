use super::*;

use std::time::{Duration, Instant};

use overlay::{MonitorRect, Rect};

/// Poll interval under test: the ~1 Hz throttle the app logic pass will use.
const INTERVAL: Duration = Duration::from_secs(1);
/// Sub-interval epsilon: small enough to stay inside the interval, large
/// enough to be a real instant difference.
const EPSILON: Duration = Duration::from_millis(1);

/// The two-monitor baseline: 1920×1080 at (0,0) scale 1.0 (primary) plus
/// 1280×1024 at (1920,0) scale 1.25 — real values following the existing
/// `overlay::monitors` / `toast::placement` test builders.
fn baseline() -> Vec<MonitorRect> {
    vec![
        MonitorRect::new(Rect::new(0.0, 0.0, 1920.0, 1080.0), 1.0),
        MonitorRect::new(Rect::new(1920.0, 0.0, 1280.0, 1024.0), 1.25),
    ]
}

/// A different non-empty list: the second monitor is gone and the remaining
/// one reports different geometry — a hot-plug-shaped change.
fn changed() -> Vec<MonitorRect> {
    vec![MonitorRect::new(Rect::new(0.0, 0.0, 1280.0, 720.0), 1.0)]
}

/// A third distinct list, for "the watch stays functional" checks.
fn third() -> Vec<MonitorRect> {
    vec![
        MonitorRect::new(Rect::new(0.0, 0.0, 2560.0, 1440.0), 1.5),
        MonitorRect::new(Rect::new(2560.0, 0.0, 1920.0, 1080.0), 1.0),
    ]
}

/// Instant arithmetic helper: tests NEVER sleep — every instant is built
/// from `Instant::now()` plus an explicit duration.
fn at(base: Instant, offset: Duration) -> Instant {
    base.checked_add(offset)
        .expect("instant + offset must not overflow in tests")
}

/// Instant arithmetic helper for sub-interval probes: `base - offset`.
fn before(base: Instant, offset: Duration) -> Instant {
    base.checked_sub(offset)
        .expect("instant - offset must not overflow in tests")
}

/// A fresh watch (and one that just observed) is NOT due before the interval
/// elapsed: the throttle must not fire an enumeration immediately after the
/// startup enumeration or after every observe.
#[test]
fn topology_watch_not_due_before_interval() {
    let watch = TopologyWatch::new(baseline(), INTERVAL);
    assert!(
        !watch.due(Instant::now()),
        "a watch fresh from `new` must not be due"
    );

    let mut observed = TopologyWatch::new(baseline(), INTERVAL);
    let t = Instant::now();
    observed.observe(t, baseline());
    assert!(
        !observed.due(at(t, EPSILON)),
        "observe must not make the watch due within the interval"
    );
}

/// Once the interval elapsed since the last check, `due` turns true — the
/// last check is the construction moment (the startup enumeration counts as
/// the first check), so `new` + interval arms the first poll.
#[test]
fn topology_watch_due_after_interval() {
    let watch = TopologyWatch::new(baseline(), INTERVAL);
    let base = Instant::now();
    assert!(
        watch.due(at(base, INTERVAL)),
        "due must turn true once the interval elapsed since the last check"
    );
}

/// A changed non-empty list comes back as the new list (`Some(fresh)`), and
/// observing the SAME list again returns `None` — change detection compares
/// the whole list, no identity matching.
#[test]
fn topology_watch_observe_changed_list_returns_new_list() {
    let mut watch = TopologyWatch::new(baseline(), INTERVAL);
    let t = Instant::now();
    let fresh = changed();
    assert_eq!(
        watch.observe(t, fresh.clone()),
        Some(fresh.clone()),
        "a changed non-empty list must come back as the new list"
    );
    assert_eq!(
        watch.observe(t, fresh),
        None,
        "observing the SAME list again must return None"
    );
}

/// An unchanged list returns `None` — both for a list equal to the cached
/// one and for the same list observed twice in a row.
#[test]
fn topology_watch_observe_unchanged_list_returns_none() {
    let mut watch = TopologyWatch::new(baseline(), INTERVAL);
    let t = Instant::now();
    assert_eq!(
        watch.observe(t, baseline()),
        None,
        "a list equal to the cached one must return None"
    );
    assert_eq!(
        watch.observe(at(t, Duration::from_millis(500)), baseline()),
        None,
        "the same list twice in a row must return None the second time"
    );
}

/// The empty-list guard: a transient mid-reconnect enumeration with ZERO
/// monitors returns `None` and does NOT wipe the last known list —
/// re-observing the original list afterwards is still "unchanged" (`None`),
/// and the watch stays functional (a third, different list returns `Some`).
#[test]
fn topology_watch_observe_empty_list_returns_none_and_keeps_last() {
    let mut watch = TopologyWatch::new(baseline(), INTERVAL);
    let t = Instant::now();
    let step = Duration::from_millis(100);

    // Transient mid-reconnect enumeration: zero monitors reported.
    assert_eq!(
        watch.observe(t, Vec::new()),
        None,
        "an empty enumeration must never be pushed downstream"
    );

    // The last known list survived the empty enumeration: observing it
    // again is still "unchanged" → None.
    assert_eq!(
        watch.observe(at(t, step), baseline()),
        None,
        "the empty enumeration must not have wiped the cached list"
    );

    // The watch stays functional: a third, different list is returned.
    let third_list = third();
    assert_eq!(
        watch.observe(at(t, step * 2), third_list.clone()),
        Some(third_list),
        "the watch must stay functional after an empty enumeration"
    );
}

/// `observe` resets the due clock in ALL cases: after observing at time T,
/// `due(T + interval - epsilon)` is false and `due(T + interval)` is true
/// (>= semantics at the exact deadline). The None-path observe (unchanged
/// list) must reset the clock too — afterwards the OLD deadline `T + 500 ms
/// + interval` is no longer due, because the last check moved forward.
#[test]
fn topology_watch_observe_resets_due_clock() {
    let mut watch = TopologyWatch::new(baseline(), INTERVAL);
    let t = Instant::now();
    watch.observe(t, changed());

    // Some-path: the clock now reads from `t`.
    assert!(
        !watch.due(before(at(t, INTERVAL), EPSILON)),
        "due must stay false one epsilon short of the interval"
    );
    assert!(
        watch.due(at(t, INTERVAL)),
        "due must turn true exactly at last-check + interval (>= semantics)"
    );

    // None-path: observe updates the bookkeeping in ALL cases.
    let t2 = at(t, Duration::from_millis(500));
    assert_eq!(watch.observe(t2, changed()), None);
    assert!(
        !watch.due(at(t, INTERVAL)),
        "a None observe must also reset the due clock"
    );
    assert!(
        !watch.due(before(at(t2, INTERVAL), EPSILON)),
        "the reset deadline must hold one epsilon before the interval"
    );
    assert!(
        watch.due(at(t2, INTERVAL)),
        "due must turn true exactly at the reset last-check + interval"
    );
}
