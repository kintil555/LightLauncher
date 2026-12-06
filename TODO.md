# TODO

## Done (v0.1)
- [x] egui UI, white-blue accent, sidebar (Home / Discover / Skins / Modpacks / instances)
- [x] Instance create/delete/settings, persisted in `instances.json`
- [x] Mojang manifest: all jar types (release, snapshot, old beta, old alpha)
- [x] Client jar download with progress + browser-style downloads popup
- [x] Instance page: Play, settings, Content (mods list, add/remove), Files, Worlds, Logs
- [x] Discover: Modrinth mod search

## Next
- [ ] Put Minecraft Five font (FontStruct #2655924) in `assets/fonts/` (loaded at runtime; embed with `include_bytes!`)
- [ ] Launch pipeline: libraries, assets index/objects, natives, JVM/game args, spawn java, running state + Stop, live logs
- [ ] Java runtime detection / auto download (Adoptium)
- [ ] Microsoft/Xbox auth (Playing as, account switcher)
- [ ] Mod loaders: Fabric, Quilt, Forge, NeoForge install per instance
- [ ] Discover: install mod/modpack/resource pack/shader from Modrinth (version + loader filter, dependencies)
- [ ] Modpacks: import .mrpack / CurseForge zip, update/switch version
- [ ] Skins: preview + upload via Mojang API
- [ ] Resource packs, shaders, datapacks tabs
- [ ] Share/export instance, instance icons, sort/search on Home
- [ ] Download retries, SHA1 verification, parallel downloads
- [ ] App icon, installer, auto-update
