# LightLauncher iced front-end (work in progress)

Real backdrop-blur glass via [iced_glass](https://github.com/maxbergmark/iced_glass) (needs its iced fork, fetched by Cargo from GitHub).

```
cd iced-ui
cargo run --release
```

Shares `settings.json` (accent, glass) and `instances.json` with the egui build.

Done: title bar, full-width dock (variant 1), Home, Discover (Modrinth search, read-only), Instance info, Preferences (accent, glass toggle).
Not done: Play/launch, install buttons, Skins, Modpacks, Account, App settings, downloads, updater.
Screenshot test hook: `LL_PAGE=home|discover|instance|prefs LL_SHOT=out.png cargo run`.
