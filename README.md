# VickiHub

A community launcher for VIctory-based projects — games emulated natively on PC from files you supply.

> **VickiHub is a fork of [Mandyhub](https://github.com/Z-rox/mandyhub) by Zettrox.**
> Mandyhub is the work this project exists because of: the launcher itself, its design, its project list and the whole idea of it are his. What we changed is listed below, honestly and in order.

| | Mandyhub (upstream) | VickiHub (this fork) |
|---|---|---|
| Crate / binary | `mandyhub` | `vickihub`, plus `vickihub-tauri` |
| Window title, header, credits | "Mandyhub" | "VickiHub" |
| Its folder | `%LOCALAPPDATA%\Mandyhub` | `%LOCALAPPDATA%\VickiHub` |
| Existing install of the other one | — | **adopted as-is** |
| Interface | egui, immediate mode (kept) | egui **and** a new Tauri/React front end |
| Licence | GPL-3.0-or-later | GPL-3.0-or-later (unchanged) |

## What is whose

Upstream's, essentially untouched — this is the part that does the work:

- `src/tools.rs` (finding git / cargo / the MSVC linker, winget installs) — reused **verbatim** by both front ends.
- `src/fullscreen.rs` (raw Win32 borderless window) — reused **verbatim** by both front ends.
- the launcher logic in `src/main.rs`: PortWatch parsing, `git clone` → `cargo build` → run, the game-folder check, the update check, the design language in `design.rs` / `look.rs`.

Changed by us in upstream's files: the rename (crate, window, header, credits, User-Agent), the folder name, and the **workspace adoption** rule — if `%LOCALAPPDATA%\VickiHub` does not exist but a `Mandyhub` folder does, VickiHub keeps using the Mandyhub folder under its own name rather than renaming a directory a running game may be reading. Repos, `target\` builds and shader caches are gigabytes of fetching and compiling and are not worth losing to a fork.

Written for this fork:

- `tauri/` — a Tauri 2 shell around the same backend, with the launcher's work exposed as `#[tauri::command]`s and three events (`stage`, `log`, `done`) instead of an `Arc<Mutex<Job>>` the UI polls.
- `ui/` — the new front end: React 18 + TypeScript + Tailwind, with shadcn/ui-style components (Radix primitives + CVA, the same ones `npx shadcn@latest init` would drop in, placed by hand so no interactive CLI is needed).
- `README.md`, `NOTICE`, `LICENSE` (upstream shipped no licence file; the same GPL-3.0 text applies either way).

See [NOTICE](NOTICE) for the per-file attribution. Nothing here is hidden: everything upstream did is still in the tree and still builds.

## Two front ends

Both are wired to the same machinery and both work.

**egui (upstream's interface, rebranded):**

```powershell
cargo build --release
.\target\release\vickihub.exe
```

**Tauri + React (the new one):**

```powershell
cd ui
npm install
npm run build
cd ..\tauri
cargo build --release
.\target\release\vickihub-tauri.exe
```

`ui` must be built before the Tauri crate: its `dist/` is compiled into the executable (`build.frontendDist`). For UI work, `npm run dev` serves at `127.0.0.1:1420` and `cargo tauri dev` points the window at it with live reload.

## Made for a scene that moves daily

The port's builds change every few hours, so the launcher is built around
swapping and updating rather than around one install:

- **Every build on the PC is found and listed.** A `victory.exe` compiled by the
  launcher, an extracted release ZIP dropped into `repos\`, an exe anywhere on
  disk — all show as *ready*, each labelled with where it came from. Nothing is
  re-downloaded to be able to press Play.
- **Rollback on every update.** Before a project is rebuilt, the working exe is
  copied to `target\<repo>\keepictory-<commit>.exe` (four kept). A build that
  turns out slower or broken is one click from the one that worked yesterday.
- **Updates by themselves, if you want.** A 15-minute check (as upstream did);
  with *Settings → Update builds by themselves* the newest commit is installed
  while nothing is running — and the previous build stays kept.
- **Branches per project.** Track a fork's `dev` branch instead of its default.

### Which build is actually faster

Every build prints its own frame reports (`1.3 fps, 786.4 ms/frame`). The
launcher reads them while the game runs and records the session average, the
best average ever seen and how the run ended — so the card shows **your**
number next to the advertised one, and "25 fps" on a project page stops being
the only thing there is to go on.

### When a build falls over

A crash gets a sentence instead of a number: `-1073741819` is reported as *"access
violation — the title wrote somewhere it should not (0xC0000005)"*, the dump and
crash log the title left in its temp folder are copied to
`<workspace>\crashes\<repo>\<epoch>\` before the next launch can overwrite them,
and if the title's crash handler logged its own memory figures the launcher says
so (your last one: 88% load, 1.8 GB free).

A non-zero exit code is treated as a result, not a console error: the run is
recorded, the log opens, and the detail pane offers the build that was working
before it, because that is the one you want at 11pm. The log has a **Save**
button, which is the first thing anyone will ask you for.

## A pad, when there is no pad

These titles open on account pickers and title screens that do not move without
a controller — a keyboard alone leaves you looking at "CONTROLLER DISCONNECTED".
The runtimes carry an input path for exactly this and nothing turns it on:
`VICTORY_PRESS_FILE` (button names polled from a file every ~50 ms) and
`VICTORY_AUTO_INPUT`. VickiHub sets the first to a file of its own in the cache
folder, offers **Pad** in the action bar to press A/B/d-pad/Menu live while the
game runs, and a Settings switch that presses A every two seconds for the first
two minutes so the menus walk themselves.

## Memory: the wall that is not the launcher's to remove

Every build near the top of PortWatch was measured on a **64 GB** machine, and
one of them reports using ~30 GB of RAM plus 12 GB of VRAM at its 22 fps. A title
that asks for 30-46 GB of private memory cannot be fitted into 16 GB of RAM and
a 23 GB pagefile: Windows spends the pagefile faster than the disk can feed it,
the commit limit is reached, and the *desktop* stops responding — not just the
game.

VickiHub cannot make that fit. What it does:

- **Before the run**, it logs what the machine can offer: commit free of total,
  RAM free of total, and a warning when the commit limit is below what these
  builds usually ask for.
- **During the run**, a guard reads `GlobalMemoryStatusEx` every 1.5 s and
  terminates the title at 1.5 GB of free commit (or no free RAM with little
  commit left), with a line in the log saying why. Losing a run beats losing the
  session. Turn it off in Settings → *Stop a title before Windows freezes*.
- It reports the stop as deliberate, not as a crash, so the run history and the
  rollback offer are not polluted by it.

The real fix is more RAM, or a build whose working set is smaller — PortWatch's
candidate list is the place to look for one.

## Saves

Saves are the only thing here that cannot be re-downloaded, and every launcher
in this space names the data folder after the build — so swapping builds used to
mean starting over. VickiHub gives every build **one shared save profile**
(`workspace\saves\main`, or any name you type), with:

- **A snapshot before every launch and every update** (`workspace\saves-backups`,
  twelve kept, kilobytes each — the game's telemetry scratch is excluded).
- **Adopt** for saves left in an old per-build folder, so nothing is stranded —
  and that happens by itself on the first launch of a build that played before
  profiles existed, because nobody should have to know this happened.
- **Restore** any snapshot, and the profile being replaced is snapshotted first,
  so even a mistaken restore is reversible.
- **Isolate** a single build (`Settings`, or the Saves window) when trying a fork
  you do not trust with the real save.

Saves survive uninstalling: they are the player's, not the build's.

## Mods

Mods in this scene are repos — this one patches `data.rpf` and `platform.ttpf`
and builds a hardlinked **mirror folder**; that one adds a splash, icon and
cursor. So instead of pretending they are all one shape:

- **Add by repo link.** Cloned once into `workspace\mods\<repo>`, never run by
  itself.
- **Steps are found, not assumed.** A repo can ship a `vickihub.json` naming its
  steps; otherwise the ones this launcher knows are offered (e.g.
  `windows\instalar.ps1`, `tools\pasta_pc.ps1`). Each shows the exact command.
- **The README is readable in the window**, because for most of these it is the
  only honest documentation.
- **Nothing runs without a confirmation** that says what it is about to do.

A mod's mirror folder is added as another **game folder** in the action bar, so
you can swap between stock and modded without touching the dump itself.

## Features

Both front ends:

- **Projects from PortWatch:** the public list, live, with reported frame rate, the GPUs they were made for, and whether PortWatch verified them.
- **Custom repo links: any git host, not just GitHub.** `owner/name` stays GitHub; a link whose first segment carries a dot keeps its host, so
  `https://codefloe.com/TrustNo1/Darner` is cloned, updated and probed like
  anything else. **Local builds:** a `victory.exe` already on your PC can be added and launched without cloning or compiling anything.
- **Projects that describe themselves.** Not every project is a cargo workspace with a `victory` binary at its root. A repo can ship a `vickihub.json` saying how it builds (`steps`: commands, working directories, skip-if markers) and how it runs (`exe`, `args` with `${GAME_EXE}`/`${GAME_DIR}`, `env`, one-time `setup` steps). Darner (below) and [ScarlettPort](https://github.com/ZigZagBoi1/ScarlettPort) are the worked examples — its runtime lives under `runtimeictory`, needs two `/EXPORT` link arguments and the Agility SDK, and sets `VICTORY_NO_WATCHDOG=1` so slow first runs are not killed; the launcher ships that recipe and follows it. Repos without one build the plain VIctory way, as before.
- **Ordered for you, not for a website.** What a run on this PC measured beats
  what a project advertises; a build made for your card carries a bonus; a build
  with no repo sinks to the bottom until it is installed, because it cannot be.
- **Knows your graphics card.** Read from the display class in the registry at
  start (no WMI, no subprocess), skipping the virtual adapters that share it —
  this machine has three. Projects made for your vendor are marked **yours** and
  a **Mine** filter shows them, because the NVIDIA/AMD chips next to it are only
  PortWatch's tags and cannot tell a 12 GB 3060 from a 24 GB 7900 XTX.
- **Mirrors for repos that are gone.** Upstreams in this scene get deleted, and a deleted repo takes every fork's link with it. The launcher ships with the mirrors it knows — `codec-d/cool_fox` → [DoubleGhosty/cool_fox](https://github.com/DoubleGhosty/cool_fox), an unmodified mirror at the same commit — and uses a mirror for both the clone and the update check. Your own mirrors are added in Settings and win over the built-in ones.
- **Install once, play many times:** downloaded and built on your PC once, then stays installed. Updates are checked and can be applied now or later.
- **Install folder:** choose where projects are downloaded and built.
- **Uninstall:** removes download, build and shader cache. Saves stay.
- **Game files check:** Play stays off until the folder with your own game files is chosen.
- **Borderless fullscreen, letterboxed.** An Xbox title renders 16:9; on an ultrawide monitor a window stretched to the whole screen is a stretched picture, and VIctory has no option to fix it. The launcher sizes the game window to 16:9 (or `VICKIHUB_ASPECT=21:9`) and paints a black window behind it, so you get bars rather than distortion. `VICKIHUB_LETTERBOX=0` restores the old stretch.
- The Series S profile, render scale, the "8 GB card" and "brighter shadows" switches, and a free-form `VICTORY_NAME=value` box for experts.

Anti-virus note: an unsigned Rust binary that spawns `git`, `cargo` and a game executable trips heuristics occasionally — Defender once flagged the release ZIP as `Trojan:Script/Sabsik.EN.A!ml`. If you build it yourself from this tree, that is visible and verifiable.

## Run history

Every run appends a line to `<workspace>\history.csv` — epoch, repo, median fps,
median frame time, worst fps, exit code, session number, build kind — and the
detail pane shows the change from the previous run, so "is this build better"
has an answer that survives the next launch.

## Unattended runs

An install can be driven without anyone clicking, which is how the install path
gets tested:

```powershell
$env:VICKIHUB_DO = 'install:ZigZagBoi1/ScarlettPort'   # or 'play:owner/repo'
$env:VICKIHUB_EXIT_AFTER = '1'
.ickihub-tauri.exe
```

The window opens, runs that one job, and closes with exit code 0 when it worked
(or 1 when the job failed). Everything it did is in
`%LOCALAPPDATA%\VickiHub\logs\session-<epoch>.log`, written line by line as it
happens — including when the window is closed while a build is still going.

## Requirements

- Windows 10 or 11, 64-bit. The Tauri front end needs the WebView2 runtime (present on Windows 11 and on up-to-date Windows 10).
- To build projects: Git, Rust and the C++ build tools. VickiHub finds them where their installers put them, and **Install missing tools for me** fetches what is missing with winget (Windows asks for permission).
- To build the launcher itself: Rust (egui) and Node 18+ (React UI).

## Settings and folders

- Settings: `%LOCALAPPDATA%\VickiHub\settings.json`; what each install was last seen as, `state.json` beside it (kept apart, so the window cannot send stale state back). The egui build keeps its settings in egui's own storage, keyed by app name.
- Saves: `<workspace>\saves\<profile>`, snapshots in `<workspace>\saves-backups\<profile>\<epoch>`. `VICTORY_DATA_DIR` is pointed at the profile, which is why every build sees the same progress.
- Projects, builds, caches and saves: an adopted `%LOCALAPPDATA%\Mandyhub`, or `%LOCALAPPDATA%\VickiHub`, or whatever *Settings → Install folder* says.
- Pictures: put your own `.jpg` / `.png` / `.webp` in `%LOCALAPPDATA%\VickiHub\backgrounds` (or `…\Mandyhub\backgrounds`). They cross-fade behind the launcher; without them, the animated scene is shown.

## Licence

GPL-3.0-or-later, as upstream. See [LICENSE](LICENSE).

## Credits

- **Mandyhub** by **Zettrox** — the launcher, its design and this project's foundation.
- Project list from [PortWatch](https://portwatch-vi.xyz).
- **Darner** (`codefloe.com/TrustNo1/Darner`) — the same lineage under its own
  emulator name, with its own `DARNER_*` switches and its own data folder; the
  shipped recipe maps `DARNER_DATA_DIR`/`DARNER_CACHE_DIR` onto the launcher's
  shared saves and cache so progress still follows you between builds.
- [DoubleGhosty/cool_fox](https://github.com/DoubleGhosty/cool_fox) — the mirror that keeps `codec-d/cool_fox` installable now that its upstream is gone.
- [ScarlettPort](https://github.com/ZigZagBoi1/ScarlettPort) by ZigZagBoi1 — the project whose build shape forced `vickihub.json` into existence.
- **VIctory** by Marvisak and its contributors — the compatibility layer these projects are built on.
- `codec-d/cool_fox` and every other listed project belongs to its author.

No game files are included or downloaded: you need your own copy of the game. Nothing here is affiliated with or endorsed by the game's publisher.
