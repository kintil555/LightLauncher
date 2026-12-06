# EmeraldLauncher

> NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.

Modern Minecraft Java launcher, 100% Rust ([egui](https://github.com/emilk/egui)). White-blue accent.

```
cargo run --release
```

Font: Minecraft Five, embedded from `assets/fonts/MinecraftFive.otf` (hardcoded via `include_bytes!`). Status and roadmap: [TODO.md](TODO.md).

## App settings
Top bar ⚙: default Java (browse/test, managed runtimes), app file locations (open folders), storage usage with cleanup (cache, unused game versions, orphan instance folders) and moving all app data to another folder (copy with progress, rollback on failure, optional delete of the old folder). The custom location is remembered in `<config dir>/EmeraldLauncher/location.json`.

## Config (client ID + CurseForge key)
Copy `emeraldlauncher.config.example.json` to `emeraldlauncher.config.json` (next to the exe or in the working dir), or edit `config.json` in the data dir (Windows `%APPDATA%\\EmeraldLauncher`, Linux `~/.local/share/EmeraldLauncher`, macOS `~/Library/Application Support/EmeraldLauncher`; created on first run; the in-app fields write here).

| Field | Where to get it | In-app field | Env var | Build-time embed |
|---|---|---|---|---|
| `microsoft_client_id` | Azure Portal -> App registrations | Account window -> Microsoft OAuth Client ID | `EMERALDLAUNCHER_CLIENT_ID` | `EMERALDLAUNCHER_DEFAULT_CLIENT_ID` |
| `curseforge_api_key` | https://console.curseforge.com | Modpacks page -> CurseForge API key | `EMERALDLAUNCHER_CF_KEY` | `EMERALDLAUNCHER_DEFAULT_CF_KEY` |

Optional OAuth fields (all empty = official Microsoft defaults; resolved `config.json` > `emeraldlauncher.config.json` > build-time > default):

| Field | Default | Build-time var |
|---|---|---|
| `redirect_uri` | `http://localhost` + free port (must be loopback `http://localhost[:port][/path]`, registered on the Azure app) | `EMERALDLAUNCHER_REDIRECT_URI` |
| `oauth_scope` | `XboxLive.signin offline_access` | `EMERALDLAUNCHER_OAUTH_SCOPE` |
| `auth_url` | `https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize` | `EMERALDLAUNCHER_AUTH_URL` |
| `token_url` | `https://login.microsoftonline.com/consumers/oauth2/v2.0/token` | `EMERALDLAUNCHER_TOKEN_URL` |

These apply to browser sign-in, device code and token refresh. The device code endpoint is derived from `token_url` (`.../token` -> `.../devicecode`).

Priority: env var > `config.json` > `emeraldlauncher.config.json` > legacy `client_id.txt` / `curseforge_key.txt` > build-time default. Code: `src/config.rs`.

Embed like the Modrinth App: `EMERALDLAUNCHER_DEFAULT_CLIENT_ID=<id> cargo build --release` (CI: set repo secrets `LL_CLIENT_ID`, `LL_CF_KEY`). A client ID is public; a CurseForge key embedded in a binary is extractable, so prefer a per-user key for it.

## Microsoft login
1. Azure Portal -> App registrations -> New registration, account type **Personal Microsoft accounts only**, enable *public client flows*.
2. Submit the client ID for Mojang approval: https://aka.ms/mce-reviewappid (until approved, login fails with "Invalid app registration").
3. Put the client ID in the config (see above).
4. Two sign-in flows share the same client ID: **device code** (enter a code at microsoft.com/link) and **browser** (authorization code + PKCE on a local loopback port). Browser sign-in also needs the redirect URI `http://localhost` under *Mobile and desktop applications* on the Azure app.

## Discover and modpacks
- Open **Browse content** inside an instance: search is filtered to its Minecraft version and loader, Install goes straight into it (required dependencies included).
- Open **Discover** from the sidebar: Install asks which instance to use, or creates one first.
- **Modpacks**: search Modrinth, or import `.mrpack` / CurseForge `.zip`. CurseForge packs need a free API key (field on the Modpacks page or `EMERALDLAUNCHER_CF_KEY`). Modpack instances get an **Update modpack** button.

## Mod loaders
Pick Fabric, Quilt, Forge or NeoForge in **New instance**. Forge/NeoForge run their official installer, so Java must be installed.
