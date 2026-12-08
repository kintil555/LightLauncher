# WorldCard format, version 1

A WorldCard is a single `.png` file that shows a thumbnail of a Minecraft Java world and also
opens as a ZIP archive of that world. First implemented in EmeraldLauncher
(`crates/core/src/worldcard.rs`), published December 2026 by the repository owner (kintil555).

## Layout

| Part | Content |
|---|---|
| PNG signature, `IHDR`, `IDAT` | 640x360 RGB thumbnail |
| `mcWd` chunk | length, type, complete ZIP archive, CRC-32 |
| `IEND` | standard 12 bytes |

`mcWd` is ancillary, private and safe-to-copy.

## Rules

1. ZIP offsets are counted from the start of the file, not from the start of the chunk.
2. The ZIP end-of-central-directory record declares a 16-byte comment. Those bytes are the
   `mcWd` CRC and the `IEND` chunk. The file is therefore valid as PNG and as ZIP.
3. The archive has one top-level folder, the world folder, ready to move into `saves/`.
4. `session.lock` and symbolic links are not stored.
5. The chunk holds at most 2^31 - 1 bytes, so larger worlds are rejected.

## Thumbnail

Biome map generated from the world seed around the last player position (spawn if none), with
the world's `icon.png` in the corner. Without a seed: the icon on a plain background. The map
shows generated terrain, not player builds.

## Use

Rename `name.png` to `name.zip`, extract, move the folder into `.minecraft/saves`.
Editing the image or sending it through a service that re-encodes pictures removes the world.

## Prior art and legal status

Files that are valid as both PNG and ZIP are a known technique. This document is a technical
specification and dated description. It is not a patent and claims no patent rights.
