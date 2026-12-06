# LightLauncher

Modern Minecraft Java launcher, 100% Rust ([egui](https://github.com/emilk/egui)). White-blue accent.

```
cargo run --release
```

Font: place *Minecraft Five* (.ttf) in `assets/fonts/`. Status and roadmap: [TODO.md](TODO.md).

## Microsoft login
1. Azure Portal -> App registrations -> New registration, account type **Personal Microsoft accounts only**, enable *public client flows*.
2. Submit the client ID for Mojang approval: https://aka.ms/mce-reviewappid (until approved, login fails with "Invalid app registration").
3. Paste the client ID in the Account window, saved automatically (or set `LIGHTLAUNCHER_CLIENT_ID`).

## Mod loaders
Pick Fabric, Quilt, Forge or NeoForge in **New instance**. Forge/NeoForge run their official installer, so Java must be installed.
