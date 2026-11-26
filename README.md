# VickiHub

A community launcher for VIctory-based projects — a fork of [Mandyhub](https://github.com/Z-rox/mandyhub) by **Zettrox**.

- **Projects from PortWatch:** the list of public projects, live, with their reported frame rate, the graphics cards they were made for, and whether PortWatch has verified them.
- **Custom repo links:** add any GitHub repo by its link.
- **Install once, play many times:** a project is downloaded and built on your PC once and stays installed.
- **Updates:** installed projects are checked for new versions at start and every 15 minutes; an update can be installed now or later.
- **Install folder:** choose where projects are downloaded and built (a big drive is best); installed projects can be moved there.
- **Uninstall:** removes a project's download, build and shader cache (saves stay).
- **Game files check:** Play stays off until the folder with your own game files is chosen.
- **Fullscreen:** optional borderless fullscreen for the game window.

No game files are included or downloaded. You need your own copy of the game.

## What this fork changes

Only the identity, so far — the behaviour is upstream's:

| | Mandyhub | VickiHub |
|---|---|---|
| Crate / binary | `mandyhub` | `vickihub` |
| Window title, header, credits | "Mandyhub" | "VickiHub" |
| Its folder | `%LOCALAPPDATA%\Mandyhub` | `%LOCALAPPDATA%\VickiHub` |
| Existing install of the other one | — | **adopted as-is** |

The adoption is deliberate: if `%LOCALAPPDATA%\VickiHub` does not exist but a `Mandyhub` folder does, VickiHub keeps using the Mandyhub folder under its own name. Repos, `target\` builds and shader caches are gigabytes of downloading and compiling, and renaming a folder a running game may be reading is not worth the risk. Backgrounds follow the same rule. Nothing is moved or deleted to switch back to upstream later.

## Requirements

- Windows 10 or 11, 64-bit
- To build projects: Git, Rust and the C++ build tools. VickiHub finds them where their installers put them, and **Install missing tools for me** installs what is missing with winget (Windows asks for permission).

## Build

```powershell
cargo build --release
```

The launcher is `target\release\vickihub.exe`.

## Backgrounds

Put your own `.jpg` or `.png` pictures in `%LOCALAPPDATA%\VickiHub\backgrounds` (or in an adopted `%LOCALAPPDATA%\Mandyhub\backgrounds`). They slowly move and fade into each other behind the launcher. Without pictures, an animated scene is shown.

## Licence

GPL-3.0-or-later, as upstream. See [LICENSE](LICENSE).

## Credits

VickiHub by **Zettrox** — a fork of **Mandyhub**, which is his work. Project list from [PortWatch](https://portwatch-vi.xyz). The projects are their authors' work, built on [VIctory](https://github.com/Marvisak/VIctory) by Marvisak and its contributors.
