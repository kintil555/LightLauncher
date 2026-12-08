# EmeraldLauncher

> NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.

Modern Minecraft Java launcher. Tauri 2 shell, Vue 3 + Vite frontend (`ui/`), UI-free Rust backend (`crates/core`).

```
cd ui && npm install && cd ..
npx --prefix ui tauri dev      # development
npx --prefix ui tauri build --no-bundle   # release exe in target/release/emeraldlauncher-tauri.exe
```

CI (`.github/workflows/tauri.yml`) builds the Windows exe on every push; a push to `main` or a `vX.Y.Z` tag publishes a release (`release.yml`).

Status and roadmap: [TODO.md](TODO.md), migration notes: [MIGRATION.md](MIGRATION.md).

## Config (client ID + CurseForge key)
Copy `emeraldlauncher.config.example.json` to `emeraldlauncher.config.json` (next to the exe or in the working dir), or edit `config.json` in the data dir (Windows `%APPDATA%\EmeraldLauncher`, Linux `~/.local/share/EmeraldLauncher`, macOS `~/Library/Application Support/EmeraldLauncher`).

| Field | Where to get it | Env var | Build-time embed |
|---|---|---|---|
| `microsoft_client_id` | Azure Portal -> App registrations | `EMERALDLAUNCHER_CLIENT_ID` | `EMERALDLAUNCHER_DEFAULT_CLIENT_ID` |
| `curseforge_api_key` | https://console.curseforge.com | `EMERALDLAUNCHER_CF_KEY` | `EMERALDLAUNCHER_DEFAULT_CF_KEY` |
