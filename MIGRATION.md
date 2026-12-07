# Migration: egui → Tauri 2 + Vue 3 (branch `migration`)

Goal: same launcher and same look, but Modrinth-App-style architecture:
Tauri 2 shell · Vue 3 + Vue Router + Vite frontend (`ui/`) · UI-free Rust backend (`crates/core`) called through
Tauri commands (`src-tauri/src/lib.rs`). `main` (egui) keeps working until every page is ported.
Only the *architecture* is copied from Modrinth; no Modrinth code/design (their frontend is GPL-3.0).

**Do not compile locally; CI (`.github/workflows/migration.yml`) is the compiler.** The code on this branch has
NEVER been compiled — expect to fix small errors from the first CI run.

## Layout
- `crates/core` — backend crate. Moved so far: `modrinth`, `nbt`, `files`, `jarmeta`, `seedgen` (+ `vendor/` C, `build.rs`).
  The egui app re-exports them in `src/main.rs` (`pub use lightlauncher_core::{...}`) so `crate::modrinth` still resolves.
- `src-tauri` — Tauri app. Commands so far: `search_projects`, `project_info`, `project_versions`.
- `ui` — Vue app. Tokens in `src/styles/tokens.css` (from `src/theme.rs`). Pages: Home/Instances (stubs), Discover (search works), SeedMap (iframe).
- `src` — the old egui app (still builds from the root package).

## Done (~50%)
- [x] Workspace, core crate with 5 leaf modules, Serialize on Modrinth types
- [x] Tauri shell, CSP allow-list (wkd.gg, YouTube, Vimeo, Twitch), capabilities
- [x] Vue shell: dock, hash router, breadcrumb back button, design tokens, fonts
- [x] Discover search → Modrinth, SeedMap page as plain iframe

## Next (in this order)
1. **Decouple backend from egui** — `launch`, `auth`, `loader`, `mojang`, `modpack`, `content`, `runtime` take `egui::Context`
   only to call `request_repaint()`. Replace with `type Notify = Arc<dyn Fn() + Send + Sync>` in core; in Tauri pass a closure
   that emits a Tauri event (`app.emit("progress", ..)`), in egui pass `move || ctx.request_repaint()`.
   Also: `store` imports `appsettings` (split the settings *data* from its egui window), `curseforge` imports `md` (egui markdown) —
   move only the data-fetching parts. Then `git mv` the modules into `crates/core/src` + add to `lib.rs` + re-export in `src/main.rs`.
2. Commands + events: instances CRUD, play/stop, downloads progress, logs (core already caps logs at 4000 lines: `launch::push_log`).
3. Pages: Instances/instance page (tabs Content, Files, Worlds, Logs), Home (world thumbnails from `nbt`), Discover (tabs, filters, project page, install),
   Skins (3D preview via skinview3d or three.js), account window, app settings.
4. Seed map: iframe cannot fill WKD's seed form (cross-origin). Options: reverse-engineer WKD's `s=` token
   (protobuf-like; example `1.WgQyNi4zAACABNTvoATsjrwBgPCF2iwAAQ4B…` contains the version string "26.3"), or ask WKD for a seed URL param.
   Keep `seedgen` in core if a native fallback is wanted; otherwise remove cubiomes (`crates/core/vendor`, `build.rs`).
5. Markdown/video: render descriptions as HTML (sanitize; allow only iframes from the CSP hosts). YouTube works as a normal iframe here;
   `src/player.rs` (child WebView, loopback server for the Referer) is NOT needed in Tauri.
6. Updater (`updater.rs`), packaging (`bundle.active = true`, release workflow), delete egui code and the root package last.

## Rules learned in the egui app (keep them)
- Cap anything that grows (logs, texture caches); write settings once after editing ends, not per keystroke.
- One embedded web view at most; never navigate it outside the allow-list.
