# TODO

## Done (v0.1)
- [x] egui UI, white-blue accent, sidebar (Home / Discover / Skins / Modpacks / instances)
- [x] Instance create/delete/settings, persisted in `instances.json`
- [x] Mojang manifest: all jar types (release, snapshot, old beta, old alpha)
- [x] Client jar download with progress + browser-style downloads popup
- [x] Instance page: Play, settings, Content (mods list, add/remove), Files, Worlds, Logs
- [x] Discover: Modrinth mod search

- [x] Launch pipeline: libraries, assets, natives, JVM/game args, spawn java, Stop, live logs (offline account "Player")

- [x] Microsoft login (device code flow, auto refresh, "Playing as"); needs your own Azure client ID approved by Mojang
- [x] Mod loaders: Fabric, Quilt, Forge, NeoForge install per instance (legacy Forge installers not supported)
- [x] Microsoft OAuth client ID field in Account window (auto-saved)

- [x] Inline video player in project descriptions (WebView2 child, follows the card, pauses when hidden)
- [x] Seed Map tab (cubiomes): seed or world from an instance, version-matched biomes, structures, spawn, player; zoom in for a tilted 3D terrain view
- [x] Instance cards: map thumbnail of the last played world around the player's last position

## Next
- [ ] Put Minecraft Five font (FontStruct #2655924) in `assets/fonts/` (loaded at runtime; embed with `include_bytes!`)
- [x] Java runtime auto download (Adoptium) + default Java path in App settings
- [x] App settings (⚙ in sidebar): default Java + managed runtimes, app file locations, storage usage + cleanup (cache, unused versions, orphan instances), move app data to another folder
- [ ] Multiple accounts / account switcher, token storage in OS keyring
- [x] Discover: install mod / resource pack / shader from Modrinth, auto-filtered by instance version + loader, required dependencies, SHA1 check; outside an instance it asks for (or creates) the target instance
- [x] Modpacks: Modrinth search + install, import .mrpack / CurseForge .zip (needs free CurseForge API key), update/switch version
- [x] Skins: saved presets (gradient cards), 3D preview, edit texture/arm style/cape, apply via Mojang API
- [ ] Resource packs, shaders, datapacks tabs
- [ ] Share/export instance, instance icons, sort/search on Home
- [ ] Download retries, SHA1 verification, parallel downloads
- [x] Auto-update: startup check on GitHub releases, notification, in-app update + restart (publish by pushing a `vX.Y.Z` tag)
- [ ] App icon, installer
