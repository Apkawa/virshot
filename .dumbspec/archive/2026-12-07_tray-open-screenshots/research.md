# Research: tray menu item "Открыть папку со скриншотами" (open screenshots folder)

> Superficial context research only — NOT solution design, NOT implementation.
> Branch: `2026-12-07_tray-open-screenshots`. Read-only pass over the codebase
> (rg/fd + vendored crate sources under `.cache/cargo/registry/src`).

---

## Q1. Tray menu implementation

**Primary file: `src/tray.rs`** (257 lines). Module doc (lines 1–2) states the
contract explicitly: *"System tray (spec §4.5): tray lifecycle + event mapping
ONLY. GUI/main wire the mapped actions; this module never touches windows or
capture."* This is a hard SRP constraint — the new item's *action* (opening a
folder) does not belong inside `tray.rs`; `tray.rs` only maps a menu id to a
`TrayAction` variant.

### Menu construction
- `build_menu()` — `src/tray.rs:112-135`. Single seam used by BOTH the startup
  menu (`TrayController::new`, line 191) and the locale-switch rebuild
  (`TrayController::refresh_menu`, line 219), so ids/order/labels cannot drift.
- Labels resolved from the i18n catalog via `menu_labels()` (lines 96–103):
  `tray.take_screenshot`, `tray.settings`, `tray.exit`, `tray.about` (spec §2:
  every tray string is a catalog lookup).

### Current item list / order (build_menu, lines 116–132)
| # | Item id const | id string | Label key | Action |
|---|---------------|-----------|-----------|--------|
| 1 | `MENU_ID_TAKE_SCREENSHOT` | `virshot-take-screenshot` | `tray.take_screenshot` | `TakeScreenshot` |
| — | `PredefinedMenuItem::separator()` | | | |
| 2 | `MENU_ID_SETTINGS` | `virshot-settings` | `tray.settings` ("Настройки") | `ShowSettings` |
| 3 | `MENU_ID_ABOUT` | `virshot-about` | `tray.about` | `About` |
| — | `PredefinedMenuItem::separator()` | | | |
| 4 | `MENU_ID_EXIT` | `virshot-exit` | `tray.exit` | `Exit` |

Id constants: `src/tray.rs:81-84`. **The new item goes immediately after
`MENU_ID_SETTINGS` (item #2), i.e. between Settings and About** (draft/spec both
say "сразу после пункта «Настройки»").

### tray-icon API used
- Imports (`src/tray.rs:31-32`): `tray_icon::menu::{Menu, MenuEvent, MenuId,
  MenuItem, PredefinedMenuItem}` and `tray_icon::{Icon, MouseButton,
  MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent}`.
- Builder chain (`TrayController::new`, lines 193–202):
  `TrayIconBuilder::new().with_icon(icon).with_menu(Box::new(menu))
  .with_tooltip(tooltip()).with_menu_on_left_click(false).build() -> Result<TrayIcon>`.
- **No custom SNI implementation and no `MenuEventListener` trait.** Events are
  drained from GLOBAL crossbeam receivers: `TrayIconEvent::receiver()` and
  `menu::MenuEvent::receiver()`, via `try_recv()` (no thread, no mutex).
- `TrayController` (lines 176–179) owns the `TrayIcon` (ref-counted; icon dies
  when dropped) and is `#[derive(Clone)]`.

### Event-handling loops (where actions are consumed)
- `TrayController::poll()` — `src/tray.rs:227-252`. Drains both receivers,
  filters icon events to `self.tray.id()`, maps menu events by id only (menu
  events carry no icon id). Returns `Vec<TrayAction>`.
- Mapping helpers: `action_for_click()` (lines 150–158; Left+Up → ShowSettings)
  and `action_for_menu_id()` (lines 161–169; id → `TrayAction`, unknown → None).
- **GUI dispatch:** `SettingsApp::logic` — `src/gui/app.rs:961-1005`
  (`for action in tray.poll() { match action { ... } }`).
- **Park-loop (no-GUI) dispatch:** `park_without_gui` — `src/main.rs:791-816`
  (same `match`; ShowSettings/About only log a WARN there).
- `TrayAction` enum — `src/tray.rs:36-46`: `ShowSettings`, `TakeScreenshot`,
  `About`, `Exit`. A new item needs a new variant here plus arms in BOTH match
  sites (gui/app.rs and main.rs).

### Menu rebuild on locale change
- `refresh_menu()` — `src/tray.rs:218-222`; called from `SettingsApp::apply`
  (`src/gui/app.rs:813-818`) after `rust_i18n::set_locale`. `TrayIcon::set_menu`
  is infallible in 0.26.1 (verified, see Q4).

---

## Q2. Save path setting ("Путь сохранения")

**Module: `src/config.rs`.**

- **Struct field:** `pub(crate) save_path: String` on `General` —
  `src/config.rs:480` (struct `General`, lines 476–498, `#[serde(default)]`).
- **TOML key:** `save_path` (field name verbatim; no `#[serde(rename)]`).
- **Default:** `default_save_path(home)` — `src/config.rs:356-361`:
  `<home>/Pictures/ViRShot` (Windows `%USERPROFILE%\Pictures\ViRShot`, Linux
  `~/Pictures/ViRShot`). With no home: cwd-relative `Pictures/ViRShot`
  (`FALLBACK_SAVE_DIR = "Pictures"`, line 364). Wired in `general_with_home()`
  line 514: `save_path: default_save_path(home).display().to_string()`.
- **Settings aggregate:** `struct Settings { general: General, controls:
  Controls, overlay: Overlay }` — `src/config.rs:643-647`. So the runtime value
  is `settings.general.save_path`.
- **Read/write functions** (`src/config.rs`): `load()` :93, `load_or_default()`
  :140, `load_or_create()` :169, `save()` :198.

### How the running app accesses the current config
- **GUI:** `SettingsApp` (`src/gui/app.rs:475-...`) owns `config_path: PathBuf`
  (:476), `applied: Settings` (:478 — last applied), `draft: Settings` (:479).
  The tray `TakeScreenshot` action reads `self.applied.clone()`
  (`src/gui/app.rs:~970`) — the "open folder" action should analogously read
  `self.applied.general.save_path` (applied = the effective runtime value).
- **Park loop (no GUI):** `park_without_gui(tray, settings: &Settings, ...)` —
  `src/main.rs:713-716`; reads `settings.general.*` directly.
- **Config load point:** `run_resident` — `src/main.rs:428-429`
  `config::load_or_create(config_path)`; also a shared
  `settings_mailbox: Arc<Mutex<Settings>>` (:493).

---

## Q3. Existing helpers (open folder/file, `std::process::Command`)

- **No existing "open folder/file with the OS" helper.** No `xdg-open`,
  `explorer`, `opener`, or `open::that` anywhere in `src/`, `crates/`, or
  `Cargo.toml`.
- **`std::process::Command` is already used** (precedent for spawning):
  - `src/instance.rs:197-199` — `Command::new("tasklist")` under
    `#[cfg(windows)]` (`std::os::windows::process::CommandExt`).
  - `src/main.rs:649` — `std::process::Command::new(exe).spawn()` (update
    restart).
  - `src/update/install.rs:11` — comment referencing `Command::new(current_exe())`.
- **Settings UI has a folder PICKER, not an opener:** `browse_save_path()` —
  `src/gui/general.rs:459-468` uses the blocking
  `rfd::FileDialog::new().set_directory(start).pick_folder()` and writes the
  result into `draft.general.save_path`. `browse_start_dir()`
  (`src/gui/general.rs:41-43`) already checks `save_path.is_dir()` as a fallback
  heuristic. This is picking only — there is no "open the folder" feature.
- **Directory-creation precedent:** `std::fs::create_dir_all` is used in
  `src/capture.rs:587` (creates the save dir's parent before writing a
  screenshot) and `src/config.rs:183,273`. Relevant for the "create if missing"
  half of the feature.

---

## Q4. tray-icon version and menu API

- **Cargo.lock:** `tray-icon` **0.26.1** (`Cargo.lock:4548-4551`, checksum
  `4f5cc585...`). Manifest: `Cargo.toml:32` —
  `tray-icon = { version = "0.26.1", default-features = false, features = ["ksni"] }`.
- **Vendored source inspected (read-only):**
  `.cache/cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tray-icon-0.26.1/`
  and `.../muda-0.21.2/`. `tray_icon::menu` is a re-export of **muda 0.21.2**
  (`tray-icon-0.26.1/src/lib.rs:162-164`: `pub mod menu { pub use muda::*; }`).
- **Menu API in this version (verified in source):**
  - `Menu::new() -> Menu` — `muda-0.21.2/src/items/menu.rs:86`.
  - `Menu::append(&self, item: &dyn IsMenuItem) -> crate::Result<()>` —
    `items/menu.rs:134` (returns `Result`; `tray.rs` maps failures via
    `unavailable()`).
  - `MenuItem::with_id<I: Into<MenuId>, S: AsRef<str>>(id, text, enabled: bool,
    accelerator: Option<Accelerator>) -> MenuItem` — `items/normal.rs:66-71`.
    (Note: the 4th arg is `Option<Accelerator>`, passed as `None` in tray.rs.)
  - `PredefinedMenuItem::separator()` — used in tray.rs:123,129.
  - `MenuId(pub String)` — `menu_id.rs:6`; `MenuId::new<S: AsRef<str>>(id)` :10.
  - `MenuEvent { pub id: MenuId }` — `menu_event.rs:13`; global
    `MenuEvent::receiver()` :37.
- **`TrayIcon::set_menu(&self, menu: Option<Box<dyn menu::ContextMenu>>)`** —
  `tray-icon-0.26.1/src/lib.rs:574`: **returns `()` (infallible)**, confirmed —
  matches the tray.rs:212-217 doc claim.
- **ksni feature:** `ksni = ["dep:ksni", ...]`
  (`tray-icon-0.26.1/Cargo.toml:41-42`); the ksni dep is Linux/BSD-only
  (`Cargo.toml:102`). Linux needs a D-Bus session bus; a missing bus fails
  `build()` with a typed `tray_icon::Error` (logged, app continues).
- **No `MenuEventListener` / callback API is used**; the project polls the global
  `MenuEvent::receiver()` in `poll()`. A new item simply adds a new id constant +
  a new arm in `action_for_menu_id`.

---

## Q5. Unit test placement & existing tray/config tests

- **Convention (AGENTS.md "Testing"):** private/`pub(crate)` internals → sibling
  `<module>.tests.rs` attached at the END of the module file:
  `#[cfg(test)] #[path = "tray.tests.rs"] mod tests;`. One test file per module;
  naming `<unit>_<scenario>_<expectation>`; unit tests are TDD, pure logic only.
- **Tray tests exist:** `src/tray.tests.rs` (attached at `src/tray.rs:255-257`).
  Covers: embedded-icon RGBA decode (128×128, transparent corners), click→action
  mapping, **menu-id→action mapping** (`tray_action_mapping_menu_ids_map_to_actions`,
  line 104), catalog label rendering (`tray_menu_labels_render_through_catalog_keys`,
  line 142), and locale-driven menu rebuild (lines 159, 218, 242). Uses a shared
  `crate::LOCALE_LOCK` guard + `assert_en_catalog` helper.
- **Config tests exist:** `src/config.tests.rs` (attached at `src/config.rs:649-651`).
  Covers defaults (`settings_defaults_match_spec_section_7`), `save_path`
  home-resolution, config path conventions.
- **i18n completeness test:** `src/i18n.tests.rs` — every shipped catalog key
  MUST carry non-empty `en/ru/zh-CN/es/ja/ko` values and (except notation keys)
  not be a byte-for-byte copy of `en`. `NOTATION_KEYS` (`:341-346`) currently
  lists `tray.tooltip`. **A new tray label key must be added to `locales/app.yml`
  in all 6 locales** or this test fails.
- **GUI/app tests:** `src/gui/app.tests.rs`, `src/gui/chrome.tests.rs` exist for
  the app/close-decision logic.

---

## Q6. Constraints relevant to the feature

- **Logging (`tracing`):** `tray.rs` itself is tracing-free (pure mapping);
  tracing lives at the call sites. Examples: `main.rs:531`
  `tracing::info!("System tray ready")`, `main.rs:535`
  `tracing::error!("System tray unavailable: {err}")`, `gui/app.rs:817`
  `tracing::warn!("Tray menu rebuild failed: {err}")`. The new action should log
  at its dispatch site(s), consistent with these.
- **Error handling pattern:** per-module `thiserror` enums (typed over
  `Err(String)`); `tray::Error::TrayUnavailable { message }` (`src/tray.rs:50-54`).
  App loop logs failures and keeps running; **no `unwrap()`/`expect()` outside
  tests and startup init** (AGENTS.md "Rust Best Practices"). Folder-open failure
  must be a logged, non-fatal path.
- **SRP / module boundaries:** `tray.rs` maps events only; it "never touches
  windows or capture" (module doc). The open-folder side effect belongs in a
  dedicated module or the GUI/main wiring, reached via a new `TrayAction` variant.
- **i18n:** new menu label needs a new catalog key with all 6 locales (spec §2;
  enforced by `i18n.tests.rs`).
- **Dependencies:** **new crates require explicit user confirmation** (AGENTS.md).
  Since `std::process::Command` is already an established pattern here, a
  hand-rolled open (no new crate) avoids the approval gate; a crate like `opener`
  would need user sign-off. (Decision deferred to design stage.)
- **`unsafe` forbidden** at crate root (`#![forbid(unsafe_code)]`).
- **Platform split:** Windows → `explorer`; Linux → `xdg-open`. Note (fact, not
  design): `explorer.exe` commonly returns a **non-zero exit code even on
  success**, so spawn-result checking must tolerate that — a known Windows quirk
  the design stage should account for.
- ** ksni/Linux:** menu activation arrives as `MenuEvent { id }` over D-Bus; a
  missing session bus degrades to "no tray" (already handled — typed error
  logged, app runs without tray).
- **Gate:** iteration uses `./scripts/check.sh` (check+test+clippy
  `-D warnings`); commit gate adds `cargo fmt`. Tests run via `./cargo.sh`.