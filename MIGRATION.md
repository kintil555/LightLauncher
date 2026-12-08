# Migration: egui → Tauri 2 + Vue 3 (branch `migration`)

Goal: same launcher and same look, but Modrinth-App-style architecture:
Tauri 2 shell · Vue 3 + Vue Router + Vite frontend (`ui/`) · UI-free Rust backend (`crates/core`) called through
Tauri commands (`src-tauri/src/lib.rs`). The egui app was DELETED from `main` (last egui commit: `8c36b06`, use `git show 8c36b06:src/<file>` to port a page); every feature not listed under Done below is not available yet.
Only the *architecture* is copied from Modrinth; no Modrinth code/design (their frontend is GPL-3.0).

**Do not compile locally; CI (`.github/workflows/migration.yml`) is the compiler.** The code on this branch has
NEVER been compiled — expect to fix small errors from the first CI run.

## Layout
- `crates/core` — backend crate (UI-free). Moved: `modrinth`, `nbt`, `files`, `jarmeta`, `seedgen`, `auth`, `config`, `content`,
  `curseforge`, `hub`, `launch`, `loader`, `modpack`, `mojang`, `runtime`, `store`, plus new `notify` (`Notify` callback),
  `html` (HTML→markdown, was in `md.rs`) and `settings` (data half of `appsettings.rs`).
  The egui app re-exports them in `src/main.rs` (`pub use emeraldlauncher_core::{...}`) so `crate::modrinth` still resolves;
  egui call sites pass `nfy(ctx)` (wraps `ctx.request_repaint()` in a `Notify`).
- `src-tauri` — Tauri app. Commands: Modrinth (`search_projects`, `project_info`, `project_versions`), versions (`game_versions`, `loader_list`, `loader_versions`),
  instances (`list/create/update/delete/duplicate_instance`, `play`, `stop`, `running_instances`, `instance_logs`, `instance_content`,
  `open_instance_folder`, `install_content`), `downloads`, `clear_finished_downloads`, `get/save_settings`.
  Long jobs emit a throttled `progress` event (100 ms, trailing edge kept); the UI refetches on it (`onProgress` in `ui/src/api.ts`).
- `ui` — Vue app. Tokens in `src/styles/tokens.css` (from `src/theme.rs`). Pages: Home (cards + play/stop), Instances (list + create), InstanceDetail (Play/Stop, content tabs, logs, duplicate/delete),
  Discover (type tabs, instance filter, install), Settings (default Java), SeedMap (iframe); Downloads popup in `App.vue`.
- Root `Cargo.toml` is a virtual workspace (`crates/core`, `src-tauri`).

## Done (~75%)
- [x] Workspace, core crate, Tauri shell, CSP allow-list, capabilities, Vue shell, tokens, fonts
- [x] Step 1: backend decoupled from egui (`Notify`), 11 modules + `html` + `settings` moved to core
- [x] Step 2 (core part): instances CRUD, play/stop, downloads, logs, content install, settings commands + `progress` event
- [x] Step 3 (partial): Home, Instances, InstanceDetail, Discover (filter + install), Settings (Java), Downloads popup
- [ ] Still not compiled: first CI run will show the real errors; fix them first.

## Ported from egui on `feat/port-egui` (UI parity pass)
- [x] Home (centered 3D head), Instances tiles, Instance page (Content/Files/Worlds/Logs, add file, details, open world in Seed Map), instance settings window (5 tabs), Project page (header + Compatibility/Links/Creators/Details), egui button look, SVG icons, sliding dock pill, bottom fade
- New Rust commands (not compiled locally, CI is the compiler): `instance_info`, `content_meta`, `resolve_installed`, `add_content`, `pick_files`

## Next (in this order)
1. Fix the first CI run (`migration` workflow: `cargo check --workspace`, `cargo test -p emeraldlauncher-core`, `npm run build`).
2. Pages still missing: Skins (3D preview via skinview3d or three.js; `src/skins.rs` + `skinview.rs` still egui), account window
   (`auth` is in core, needs `login_start`/`account` commands + event), modpacks (`modpack` is in core, needs commands + Discover tab),
   project page (description via `project_info`), Home world thumbnails (`nbt` in core), instance settings (Java/RAM/launch opts via `update_instance`),
   app settings beyond Java (storage cleanup, move data folder: logic is still in `src/appsettings.rs`; move the non-egui functions to core `settings`).
3. Seed map: iframe cannot fill WKD's seed form (cross-origin). Options: reverse-engineer WKD's `s=` token
   (protobuf-like; example `1.WgQyNi4zAACABNTvoATsjrwBgPCF2iwAAQ4B…` contains the version string "26.3"), or ask WKD for a seed URL param.
   Keep `seedgen` in core if a native fallback is wanted; otherwise remove cubiomes (`crates/core/vendor`, `build.rs`).
4. Markdown/video: render descriptions as HTML (sanitize; allow only iframes from the CSP hosts). YouTube works as a normal iframe here;
   `src/player.rs` (child WebView, loopback server for the Referer) is NOT needed in Tauri.
5. Updater (`updater.rs`), packaging (`bundle.active = true`, release workflow), delete egui code and the root package last.

## Rules learned in the egui app (keep them)
- Cap anything that grows (logs, texture caches); write settings once after editing ends, not per keystroke.
- One embedded web view at most; never navigate it outside the allow-list.

## Still to port from the egui code (see `git show 8c36b06:src/...`)
skins.rs, skinview.rs, seedmap.rs, blocks.rs, appsettings.rs (storage cleanup, move data folder), updater.rs, icons.rs, theme.rs (accent/glass/dock look).

## Fix pass (UI freezes, instance creation, Modrinth parity)
- UI freeze root cause: sync `#[tauri::command]`s run on the main thread (blocks the webview event loop). All
  commands except `map_show` / `map_hide` / `restart_app` are now `#[tauri::command(async)]` or `async fn`.
- Seed Map: the native child webview could be re-shown after leaving the page (async `map_show` finishing after unmount)
  and then swallowed every click. Guarded with an `alive` flag + `mapHide()` on every route change (App.vue).
- New instance = Modrinth flow (`components/LoaderPicker.vue` + `lib/loaderPick.ts`): loader chips greyed when the
  Minecraft version has no build (`loader_support` command, `loader::game_versions`), Stable / Latest / Other.
  Creating installs everything at once (`launch::install`: Java, loader, libraries, client, assets).
- Instance settings: Modrinth sidebar layout; Installation tab changes version / loader and Repair (`reinstall_instance`).
- Project page: `project_info` no longer downloads the full version list (MBs); members load in parallel, info is cached,
  versions come from `project_version_rows` (no changelogs) when the tab opens. Description HTML is cached, images lazy.
- Loader icons: `ui/public/loaders/{neoforge,forge,quilt}.svg` (NeoForge = pixel-grid fox traced cell by cell, Forge anvil, Quilt patch grid).
