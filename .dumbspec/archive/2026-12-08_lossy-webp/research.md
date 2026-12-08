# Research: lossy WebP saving (2026-12-08_lossy-webp)

Superficial research only — facts, no design. English, file:line refs.

## Q1. Capture/save code path (encode + write)

- Module: `src/capture.rs` ("capture holds the capture/save pipeline", `src/main.rs:3`).
- Save entry: `src/capture.rs:585` `fn save_image(image: &RgbaImage, general: &General, path: &Path) -> Result<(), Error>` — creates parent dirs (`std::fs::create_dir_all`, :586-591), encodes to in-memory buffer via `encode_image` (:592-595), writes with `std::fs::write(path, &bytes)` (:596-599). No `image::save_path`/`write_to_file` helper used.
- Encoder selection: `src/capture.rs:610` `fn encode_image(image: &RgbaImage, general: &General) -> Result<Vec<u8>, image::ImageError>`; match on `general.format` (:613):
  - `Format::Png => PngEncoder::new(&mut buf).write_image(...Rgba8)` (:614-619)
  - `Format::Jpeg => JpegEncoder::new_with_quality(&mut buf, general.jpeg_quality).write_image(&rgb_bytes(image), ..., Rgb8)` (:620-625)
  - `Format::Webp => WebPEncoder::new_lossless(&mut buf).write_image(image.as_raw(), width, height, ExtendedColorType::Rgba8)` (:626-631)
- Import: `src/capture.rs:45` `use image::codecs::webp::WebPEncoder;` (PngEncoder/JpegEncoder imported nearby; verify exact lines: Png/Jpeg imports at top of capture.rs).
- Alpha handling for jpeg: `rgb_bytes()` at `src/capture.rs:637-645` drops alpha channel.

## Q2. Lossless WebP hard-coded vs configurable

- HARD-CODED lossless: `src/capture.rs:626` uses `WebPEncoder::new_lossless(&mut buf)` — the only constructor of `image::codecs::webp::WebPEncoder` in the locked `image` 0.25.10 (no quality/lossless setter exists on the wrapper; see Q4).
- Code comment acknowledging this, `src/capture.rs:603-609`:
  > "Encode to an in-memory buffer in the configured format: png lossless, jpg lossy with `jpeg_quality`, webp lossless — `image` 0.25 ships image-webp with VP8L lossless only, so `webp_quality` cannot affect the output yet; lossy WebP needs libwebp or the `wp` crate, a new dependency pending user approval (spec §4.2 lossy webp deferred, format still saves as `.webp`)."
- The comment mentions "`wp` crate" — actual crates.io name for the libwebp wrapper referenced by the image crate docs is `webp` (see Q4 vendored docs).

## Q3. WebP quality setting in config / UI

- Config field: `src/config.rs:485` `pub(crate) webp_quality: u8,` inside `pub(crate) struct General` (:476-498, `#[serde(default)]` at :477).
- Default: `src/config.rs:519` `webp_quality: 90,` in `general_with_home` (spec §7 defaults).
- Sibling field `jpeg_quality: u8` at `src/config.rs:484` (default 90, :518) — jpeg quality IS consumed in encode (:620).
- UI: `src/gui/general.rs:254` `egui::DragValue::new(&mut general.webp_quality).range(1..=100),` + label `rust_i18n::t!("general.webp_quality_label")` (:256). Format dropdown includes `Format::Webp => "webp"` at :240.
- i18n label text: `locales/` — `src/i18n.tests.rs:63-64` asserts
  `rust_i18n::t!("general.webp_quality_label")` == `"WebP quality (WebP is lossless in MVP — quality not applied yet)"` (en locale).
- Is `webp_quality` read during save? NO — only occurrences in non-test code: config field decl (:485), default (:519), GUI slider (:254, :256). `src/capture.rs` never reads it; comment at :604-605 says it "cannot affect the output yet". Unit test asserts it is unused-ish: `src/capture.tests.rs:163-165` "// image 0.25 ships image-webp with VP8L lossless only: pixels are exact, `webp_quality` cannot affect the output yet" and `assert_eq!(decoded, image, "webp (VP8L) is lossless")` (:165).
- Config test pinning default: `src/config.tests.rs:18` `assert_eq!(settings.general.webp_quality, 90);` (also :343, :450, :584); a custom TOML with `webp_quality = 77` parses (:674 field set, :406 TOML key line).

## Q4. Image-related crates & versions

- Root manifest `Cargo.toml:18`: `image = { version = "0.25", default-features = false, features = ["png", "jpeg", "webp"] }` (also `xcap = { version = "0.9.8", features = ["wgc"] }` at :17).
- `Cargo.lock`:
  - `image` 0.25.10 (Cargo.lock:2052-2053)
  - `image-webp` 0.2.4 (Cargo.lock:2069-2070)
  - `xcap` 0.9.8 (Cargo.lock:5624-5625)
- Vendored source checks (`.cache/cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`):
  - `image-0.25.10/src/codecs/webp/encoder.rs`: `pub struct WebPEncoder<W> { inner: image_webp::WebPEncoder<W> }`; ONLY constructor `pub fn new_lossless(w: W) -> Self` (:34, doc "Uses \"VP8L\" lossless encoding"); module doc (:9-26): "Right now only **lossless** encoding is supported. If you need **lossy** encoding, you'll have to use `libwebp`. … via the [`webp`] crate …". No `set_quality`/`set_lossless` methods exist on the wrapper.
  - `image-0.25.10/Cargo.toml`: feature `webp = ["dep:image-webp"]` (:121); `[dependencies.image-webp]` (:181).
  - `image-webp-0.2.4/src/encoder.rs:631`: doc on `pub fn new(w: W)`: "Only supports \"VP8L\" lossless encoding." Crate description: "WebP encoding and decoding in pure Rust" — pure Rust, no libwebp binding; encoder.rs has `set_params(&mut self, params: EncoderParams)` but lossy encoding is not implemented (only VP8L).
- CONCLUSION (fact): the locked dependency set (`image` 0.25.10 via pure-Rust `image-webp` 0.2.4) can only produce lossless VP8L WebP; lossy WebP requires a new dependency (libwebp wrapper `webp` crate per image docs, or similar) — consistent with the project comment at src/capture.rs:606-607 ("a new dependency pending user approval").
## Q5. docs/spec.md on format / quality / file size

Spec is in Russian. Relevant sections:

- §4.2 «Модуль захвата экрана» (docs/spec.md:337-339):
  > "Форматы: `png` (дефолт, без потерь), `jpg` (качество, дефолт 90), `webp` (качество, дефолт 90; в MVP — lossless VP8L, lossy перенесён: требует нативный dep с approval пользователя). Формат — **глобальная настройка**."
  (Translation: formats png (default, lossless), jpg (quality, default 90), webp (quality, default 90; in MVP — lossless VP8L, lossy deferred: requires a native dep with user approval). Format is a global setting.)
- §4.4 settings UI (docs/spec.md:500): "Формат файла; `jpeg_quality`; `webp_quality`." — the UI must expose all three.
- §7 default TOML example (docs/spec.md:955-957):
  ```toml
  format      = "png"        # png | jpg | webp
  jpeg_quality = 90
  webp_quality = 90
  ```
- §8 CLI (docs/spec.md:1002): `virshot shot [--window] [--out <path>] [--format png|jpg|webp]`; config is the default source, `--out`/`--format` override (docs/spec.md:1005).
- NO file-size requirement found anywhere in spec.md (grep for size/размер returns nothing relevant to screenshots).

## Q6. Tests touching saving/encoding

Unit tests (`src/capture.tests.rs`, attached at `src/capture.rs:647-649`):
- `encode_image_webp_roundtrip_decodes_valid_file` (src/capture.tests.rs:152-166): encodes a 4×4 synthetic RGBA image via `encode_image(&image, &general_with(Format::Webp, 90, 50))`; asserts `guess_format(&bytes) == ImageFormat::WebP` and `load_from_memory(&bytes).to_rgba8() == image` with comment:
  > "// image 0.25 ships image-webp with VP8L lossless only: pixels are exact, `webp_quality` cannot affect the output yet (see `encode_image`)."
  > `assert_eq!(decoded, image, "webp (VP8L) is lossless");`
  NOTE: passes `webp_quality: 50` and still expects lossless — this test encodes the CURRENT contract and would need updating if lossy becomes real.
- `encode_image_png_roundtrip_decodes_lossless` (:112-123), `encode_image_jpeg_quality_low_yields_smaller_file_than_high` (:127-144) — jpeg quality DOES affect size (the jpeg analogue of what lossy webp would need).
- `save_image_png_creates_missing_subfolders_and_writes_decodable_file` (:285-298): file exists at template path, decodes to 4×4.
- `save_image_parent_is_regular_file_returns_io_error` (:302+).
- Helper `general_with(format, jpeg_quality, webp_quality)` at :100-104.

Config tests (`src/config.tests.rs`): default `webp_quality == 90` asserted at :18, :343, :450, :584; custom TOML `webp_quality = 77` round-trips (:406 key line, :674); `format_extension_webp_returns_webp` (:67-68).

E2E (`tests/e2e/cli_headless.rs`): headless host has no display, so e2e only asserts failure paths:
- `cli_shot_format_override_webp_parses_and_headless_run_exits_one` (:182-211): runs `virshot shot --config … --log … --format webp`; asserts exit 1, non-empty stderr, empty stdout, log contains "Capture failed". Does NOT assert any written file/bytes.
- `cli_shot_invalid_format_value_rejected_by_clap_exits_two` (:256+): `--format bmp` → clap exit 2.
- No e2e test asserts successful webp file output (impossible headless).

## Q7. Config migration/versioning mechanism

NONE — no version field, no migration code. Mechanism in `src/config.rs`:
- Struct-level `#[serde(default)]` on `Settings` (src/config.rs:641-647) and `General` (:476-478): keys absent from an old TOML file fall back to spec §7 defaults per field/section (doc at :89: "Keys absent from the file fall back to the spec §7 defaults (`#[serde(default)]`)").
- Parse failure or non-missing I/O error → whole config resets to defaults, logged ERROR (`load_or_default`, :140-153; `fallback_reason` :104-110). Strict on purpose (doc at :431-433).
- Corrupt config is deliberately never rewritten (`load_or_create`, :155-176: `first_run = !path.exists()`).
- Only lenient repair: `general.language` normalized via `language_code` (:121-131).
- Precedent for adding a field: `autostart` is `#[cfg(windows)]`-gated (config.rs:492-497) — on other targets it is never serialized and a foreign key is ignored; old configs just get the serde default.
- Writing: `config::save` (:198-202) serializes the whole `Settings` via `toml::to_string_pretty` and writes the file; GUI edits are draft-based and persist only through Apply (`src/gui/general.rs:259-262` comment; `chrome::is_dirty` compares `Settings` by `PartialEq`).

## Additional facts

- CLI override scope: `run_shot` (src/main.rs:324-375) overrides ONLY `general.format` (from `--format`) and save path (from `--out`); there is no `--quality` flag, so quality always comes from config.
- xcap 0.9.8 itself depends on `image` (Cargo.lock xcap deps list includes "image"); vendored `xcap-0.9.8/Cargo.toml:82-85`: `[dependencies.image] version = "0.25" features = ["png"]` — unified with the root's image 0.25.10 in the single lockfile entry.
- No `webp`/`libwebp` crate anywhere in Cargo.lock (only `webpki-roots`, unrelated TLS roots).
- `image` crate feature wiring (vendored image-0.25.10/Cargo.toml:121): `webp = ["dep:image-webp"]`.
- Toast/notify after save: `run_capture` (capture.rs:376-387) calls `notify(toast, &outcome, &settings.overlay)`; success chip text from catalog `toast.saved` (capture.rs:250-258); log line `INFO "Saved: <path>"` (capture.rs:365).

## Summary: current save pipeline end-to-end

A trigger (global hotkey / pad button / GUI / headless CLI `virshot shot`) builds a `CaptureCommand { mode, settings }` and calls `capture::spawn_capture` (detached thread, src/capture.rs:361) or `capture::run_capture` (synchronous, CLI path, src/main.rs:361). `run_capture` → `capture_core` (capture.rs:394): determines the target (foreground window excluded for own windows; full-screen falls back to primary monitor), grabs pixels with `xcap` (`Monitor::capture_image()` / `Window::capture_image()` → `RgbaImage`, capture.rs:416-417, 433-434), renders a collision-free destination path from the configured template via `unique_path` with `%ext = general.format.extension()` (capture.rs:443-449), then `save_image` (capture.rs:585) creates missing parent dirs, calls `encode_image` (capture.rs:610) which matches `general.format`: PNG → `PngEncoder` (Rgba8), JPEG → `JpegEncoder::new_with_quality(jpeg_quality)` (RGB8, alpha dropped via `rgb_bytes`), WebP → `WebPEncoder::new_lossless` (Rgba8) — the only WebP constructor in the locked image 0.25.10, pure-Rust VP8L lossless, no quality knob exists; the configured `webp_quality` (config.rs:485, default 90, GUI slider src/gui/general.rs:254 enabled only when format==webp) is never read during save. Encoded bytes go to an in-memory `Vec<u8>` and are written with `std::fs::write` (capture.rs:596). Outcome: success → `INFO "Saved: <path>"` log + localized `toast.saved` chip via the toast handle (capture.rs:365, 250-258); failure → typed `Error` (Io/Save/NoActiveWindow/…) → ERROR log + `toast.*` chip; the app never aborts on capture failure.

## Addendum (2026-12-08, orchestrator follow-up): image-webp 0.2.5 has lossy

User pointed out image-webp may have gained lossy in 0.2.5. Verified from crates.io + downloaded source (.tmp/iw/image-webp-0.2.5):

- image-webp 0.2.5 published 2026-12-02 (0.2.4 was 2025-08-27). Pure Rust, `#![forbid(unsafe_code)]`, MSRV 1.80.1 (project rustc 1.99.1 — fine).
- New API: `image_webp::WebPEncoder::new(w)` + `set_params(EncoderParams { use_lossy: bool, lossy_quality: u8 /* 0..=100, default 95 */, use_predictor_transform: bool })` + `encode(data, width, height, ColorType::Rgba8)`. Lossy path = VP8 frames (`encode_frame_lossy`), lossless = VP8L as before. Lossy+alpha encodes alpha losslessly in a separate ALPH chunk (VP8 frame + ALPH chunk container).
- Dimension limit: width/height <= 16384, non-zero (EncoderParams path asserts/returns InvalidDimensions).
- `image` 0.25.10 depends on `image-webp = "0.2.0"` (caret) — 0.2.5 satisfies it, so `cargo update -p image-webp --precise 0.2.5` bumps within the existing lock; no new crate family. BUT image 0.25.10's own `WebPEncoder` wrapper (src/codecs/webp/encoder.rs) still only exposes `new_lossless` and does not pass params — lossy is NOT reachable through the `image` wrapper in 0.25.10 (latest image on crates.io is 0.25.10; no 0.26).
- Consequence: lossy encoding must call `image_webp::WebPEncoder` directly → `image-webp` becomes a direct dependency in Cargo.toml (already in the tree transitively; user explicitly pointed at this crate/version, which serves as the dependency approval per AGENTS.md — to be confirmed at plan review).
- Existing lossless behavior is preserved: default `EncoderParams` has `use_lossy: false`, and image's wrapper path is unchanged.
- Open perf note (for plan, not research): pure-Rust VP8 lossy encode speed on 1080p unmeasured — plan should include a size/time measurement on a real 1920x1080 frame.

## Measurement (2026-12-08): lossy q90 vs lossless q100 on 1920×1080

- Profile: **release** (`./cargo.sh test --release tmp_measure_webp -- --nocapture`; temporary `#[test]` in `src/capture.tests.rs`, removed after the run — tree clean). Path under test: production `encode_image` (src/capture.rs) via image-webp 0.2.5.
- Frame: synthetic screenshot-like 1920×1080 RGBA, deterministic (no real capture): smooth diagonal gradient background + solid UI panels (top bar, sidebar, light content panel, accent chips) + ~40 rows of sharp dark "word" bars (text-like, LCG-seeded widths) + two seeded LCG noise patches (460×320 and 240×240, ~10% of frame area). Mixed compressible/incompressible content.
- Lossy q90 (`webp_quality=90`, VP8): **505,726 bytes**; encode wall time median **179.9 ms** (runs: 187.1 / 179.3 / 179.9 ms).
- Lossless q100 (`webp_quality=100`, VP8L): **679,764 bytes**; encode wall time median **31.9 ms** (32.4 / 31.9 / 31.9 ms).
- Size reduction: 679,764 → 505,726 bytes = **1.34× smaller** (~26%). Modest factor because the frame is UI-heavy: flat/smooth regions compress very well losslessly, while the noise patches resist both codecs. Lossless size is below the ~2 MB ballpark for the same reason (content mix, not encoder behavior).
- Encode time verdict: 180 ms ≪ 2 s threshold (release, 1080p) — no perf concern. Lossy is ~5.6× slower than lossless but still fast; sizes are encoder-deterministic across runs.
- Decode sanity: lossy q90 output decodes via `image::load_from_memory` to 1920×1080 — OK.
