# 2026-12-08_lossy-webp: implementation plan (lossy WebP saving)

Spec — [spec.md](./spec.md); research — [research.md](./research.md).

**Format:** each stage = TDD (red test → green implementation → refactor) + a commit at the end.
This file is a **living progress journal** — update statuses as work proceeds.

Legend: `[ ]` not started · `[~]` in progress · `[x]` done.

---

## Stage 0 — Research + spec + plan
- [x] Capture raw request into `draft.md`; form task tag and branch `2026-12-08_lossy-webp`
- [x] Clarify with user: lossy by default via existing `webp_quality` setting (default 90), quality=100 → lossless, no migration of old files
- [x] Research current save pipeline, dead `webp_quality` setting, locked deps, tests, spec (§ see research.md)
- [x] Verify user hint: `image-webp` 0.2.5 (2026-12-02) adds pure-Rust lossy VP8 encoding (`EncoderParams { use_lossy, lossy_quality }`); satisfies `image` 0.25.10's `^0.2.0` requirement (addendum in research.md)
- [x] Write spec v1 and plan; get user approval (dependency approval: user pointed at image-webp 0.2.5)

**Criterion:** draft.md, spec.md (v1), research.md, plan.md committed on branch `2026-12-08_lossy-webp`; user approved the plan.
**Commit:** `docs(spec): add lossy webp task spec, research and plan`

## Stage 1 — Dependency: image-webp 0.2.5 as direct dep
- [x] `cargo update -p image-webp --precise 0.2.5` via `./cargo.sh` (stays within existing lock; `image` 0.25.10 unchanged)
- [x] Add `image-webp = "0.2.5"` to `[dependencies]` in root `Cargo.toml` (pure Rust, no native deps — Windows-gnu cross-build unaffected)
- [x] Run `./scripts/check.sh` — must pass (existing lossless path still compiles/works)

**Criterion:** `Cargo.lock` shows `image-webp 0.2.5`; `image` still 0.25.10; `./scripts/check.sh` exits 0. — VERIFIED 2026-12-08: lock 0.2.5 / image 0.25.10, gate exit 0 (637 passed, 0 failed, clippy clean).
**Commit:** `chore(deps): bump image-webp to 0.2.5 for lossy WebP encoding`

## Stage 2 — Lossy WebP encoding in `encode_image` (TDD)
- [x] RED: rewrite `encode_image_webp_roundtrip_decodes_valid_file` (src/capture.tests.rs:152) — at `webp_quality: 50` the file is now lossy: decoded output must NOT equal the original, but must decode to a valid image of the same dimensions; add `encode_image_webp_quality_100_roundtrips_losslessly` (decoded == original, byte-exact pixels) — done via new `detailed_image` LCG-noise helper (64×64); VP8 decode through image 0.25.10 confirmed working
- [x] RED: add `encode_image_webp_lossy_smaller_than_lossless` — same image, quality 50 vs 100: lossy file strictly smaller (mirrors the jpeg analogue test at capture.tests.rs:127) — RED confirmed: 12446 vs 12446 bytes today
- [x] GREEN: in `encode_image` (src/capture.rs:610) replace the `Format::Webp` arm with a single `image_webp::WebPEncoder` path: `EncoderParams { use_lossy: quality < 100, lossy_quality: quality, ..Default }` → `encode(image.as_raw(), width, height, ColorType::Rgba8)`; map `image_webp::EncodingError` into the existing typed error (check `Error::Save`/`image::ImageError` shape — research: save_image wraps into `image::ImageError`; adapt minimally, no new error variants unless required) — done: `EncoderParams` is `#[non_exhaustive]` → `default()` + field mutation; error mapping mirrors image crate's own webp wrapper (`IoError → ImageError::IoError`, else `ImageError::Encoding`); all 3 tests green
- [x] Update the stale doc comment on `encode_image` (capture.rs:603-609 claims lossy is impossible) and remove the now-unused `image::codecs::webp::WebPEncoder` import if fully replaced — done: comment rewritten (webp honors webp_quality, <100 lossy VP8, 100 lossless VP8L), import removed, `cargo check` zero warnings
- [x] `cargo fmt` not hand-applied; run `./scripts/check.sh` green — VERIFIED 2026-12-08: exit 0, 639 passed / 0 failed / 3 ignored across targets, clippy clean

**Criterion:** new/updated unit tests pass; lossy output decodes via `image`'s webp decoder; quality=100 stays byte-lossless; `./scripts/check.sh` exits 0.
**Commit:** `feat(capture): lossy WebP encoding driven by webp_quality (100 = lossless)`

## Stage 3 — Locale label + product spec update
- [x] Update `general.webp_quality_label` in locales/app.yml:160-163 (en/ru/zh-CN): drop the "lossless in MVP — quality not applied" note; state that 100 means lossless — NOTE: the entry actually has 6 locale values (en, ru, zh-CN, es, ja, ko); all six carry the same false claim and are being rewritten together — done: all 6 rewritten, `cargo check` green, en = "WebP quality (100 is lossless; lower values are lossy)"
- [x] Update the stale en assertion in src/i18n.tests.rs:62-65 (`catalog_en_entries_resolve_to_original_english_text`) to the new `general.webp_quality_label` value — discovered during the locale step; the old assert pins the pre-lossy wording and would fail the gate otherwise — done: assert updated, 17 i18n tests pass, repo-wide sweep confirms no other pinned old wording
- [x] Update docs/spec.md §4.2 (:337-339): webp is now lossy with quality (default 90), quality=100 → lossless VP8L; remove the "lossy deferred" clause — done: bullet rewritten in Russian matching doc style; repo-wide sweep of docs/spec.md found no other lossless-only/deferred claims (all other webp mentions neutral/consistent)
- [x] Run `./scripts/check.sh` (locales are parsed/used by rust_i18n — ensure keys still resolve) — VERIFIED 2026-12-08: exit 0, 639 passed / 0 failed / 3 ignored, all 17 i18n catalog tests pass, clippy clean

**Criterion:** label text matches new behavior in all three locales; docs/spec.md §4.2 updated; gate green.
**Commit:** `docs: mark lossy WebP as shipped in spec and locale label`

## Stage 4 — Verification: 1080p size/time + full gates + acceptance
- [x] Measure on a real 1920×1080 RGBA frame (temp harness in ./.tmp/): encoded size lossy q90 vs lossless, and encode wall time; record numbers in the task dir (research note) — expect ~2 MB → few hundred KB; if encode time is unacceptable (> ~2 s), report back before proceeding — DONE 2026-12-08 (release profile, synthetic UI-heavy frame): lossy q90 = 505,726 B @ ~180 ms median; lossless q100 = 679,764 B @ ~32 ms; reduction 1.34×; lossy decode sanity OK; threshold PASS (180 ms ≪ 2 s); numbers recorded in research.md "## Measurement (2026-12-08)"
- [x] Independent acceptance run (dedicated agent): `./scripts/check.sh` + `./scripts/check_full.sh` + `./cargo.sh test --workspace`, confirm Criterion of Stage 2 via tests, confirm no `unsafe`, confirm Windows-gnu cross-compile still configured unchanged (`./cargo.sh check --target x86_64-pc-windows-gnu` if feasible in sandbox) — ACCEPT 2026-12-08: all 7 checks pass (gate green 630+9 tests clippy clean, no fmt drift, workspace tests green, 3 webp criterion tests pass, zero unsafe, cargo config untouched except the single image-webp line, windows-gnu check compiles)
- [x] Commit task-dir journal updates (plan checkboxes, measurement note) — done: 66e9435 `chore: record 1080p lossy webp measurements` (amended to include this checkbox)

**Criterion:** measured size reduction documented; all gates green incl. workspace tests; acceptance agent reports pass.
**Commit:** `chore: record 1080p lossy webp measurements` (journal-only if no code changes)

---

**Out of scope (per spec):** migrating existing files, CLI `--quality` flag, png/jpg changes, animated WebP, metadata in WebP.