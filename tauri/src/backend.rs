// SPDX-License-Identifier: GPL-3.0-or-later
// VickiHub — new in this fork; a fork of Mandyhub by Zettrox. See NOTICE.

//! The launcher's work, kept out of the window.
//!
//! Everything that touches the disk, the network or another process lives
//! here: finding the tools (git/cargo/msvc), reading PortWatch's list,
//! downloading a project, building it, starting the game. The React frontend
//! in `ui/` calls these through the `#[tauri::command]`s below and listens to
//! three events: `stage` (what the running job is doing), `log` (one line of
//! its output) and `done` (it ended: whether it failed, and how).
//!
//! Ported from the egui build in `../src`, which stays as it was.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command as Proc, Stdio};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};

use crate::tools;

pub const PORTWATCH: &str = "https://portwatch-vi.xyz/data/tracker.json";

/// How a project builds and runs, read from a `vickihub.json` in its repo, or
/// from the recipes below for the projects known to need one.
///
/// Not every project is a workspace with a `victory` binary at its root: one has
/// its runtime under `runtimeictory` and needs two `/EXPORT` link args or the
/// Agility SDK never loads. A launcher that assumes one shape can only run the
/// projects that happen to fit it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub build: BuildSpec,
    #[serde(default)]
    pub runtime: RuntimeSpec,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BuildSpec {
    #[serde(default)]
    pub steps: Vec<RecipeStep>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RecipeStep {
    pub name: String,
    /// A command line, run through `cmd /c` in the repo (or `cwd`).
    pub run: String,
    #[serde(default)]
    pub cwd: Option<String>,
    /// Skip the step when this path (relative to the repo) already exists.
    #[serde(default, alias = "skipIf")]
    pub skip_if: Option<String>,
    /// A step whose failure does not stop the build. Downloading DLSS files is
    /// worth trying and not worth refusing to install over.
    #[serde(default)]
    pub optional: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RuntimeSpec {
    /// The exe to start, relative to the repo root.
    #[serde(default)]
    pub exe: Option<String>,
    /// Arguments; `${GAME_EXE}`, `${GAME_DIR}`, `${REPO_DIR}`, `${CACHE_DIR}` and
    /// `${DATA_DIR}` are substituted.
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// Steps to run once, before the first launch (a precompile, say).
    #[serde(default)]
    pub setup: Vec<RecipeStep>,
}

/// What graphics card this PC actually has.
///
/// PortWatch tags each project NVIDIA or AMD, and the launcher could only filter
/// by those tags - not by the card in the machine. Read from the display class
/// in the registry: no subprocess, no WMI, no timing out at boot. Virtual
/// adapters (Parsec, SudoMaker, Meta, "Microsoft Basic Display") sit in the same
/// class and are skipped, which on a machine with three of them matters.
#[derive(Clone, Default, Serialize)]
pub struct GpuInfo {
    pub name: String,
    /// `nvidia`, `amd`, `intel` or empty.
    pub vendor: String,
    /// Dedicated memory in GB, 0 when the driver does not say.
    pub vram_gb: f64,
}

#[cfg(windows)]
pub fn detect_gpu() -> GpuInfo {
    use windows_sys::Win32::System::Registry::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Reads a value as a string, and as a number when the driver stores one.
    unsafe fn read_value(hkey: HKEY, name: &str) -> (Option<String>, Option<u64>) {
        let name = wide(name);
        let mut kind = 0u32;
        let mut size = 0u32;
        // SAFETY: an open key; the first call only asks for the size.
        let rc = unsafe { RegQueryValueExW(hkey, name.as_ptr(), std::ptr::null(), &mut kind, std::ptr::null_mut(), &mut size) };
        if rc != 0 || size == 0 || size > 4096 {
            return (None, None);
        }
        let mut buf = vec![0u8; size as usize];
        // SAFETY: the buffer is at least `size` bytes, as reported above.
        let rc = unsafe { RegQueryValueExW(hkey, name.as_ptr(), std::ptr::null(), &mut kind, buf.as_mut_ptr(), &mut size) };
        if rc != 0 {
            return (None, None);
        }
        match kind {
            REG_SZ | REG_EXPAND_SZ => {
                let u16s: Vec<u16> = buf
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .take_while(|c| *c != 0)
                    .collect();
                (Some(String::from_utf16_lossy(&u16s)), None)
            }
            REG_QWORD => {
                let mut b = [0u8; 8];
                b.copy_from_slice(&buf[..8.min(buf.len())]);
                (None, Some(u64::from_le_bytes(b)))
            }
            REG_DWORD => {
                let mut b = [0u8; 4];
                b.copy_from_slice(&buf[..4.min(buf.len())]);
                (None, Some(u32::from_le_bytes(b) as u64))
            }
            _ => (None, None),
        }
    }

    let class = wide(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}");
    let mut class_key: HKEY = std::ptr::null_mut();
    // SAFETY: a valid key path; the handle is closed below.
    let ok = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, class.as_ptr(), 0, KEY_READ, &mut class_key) };
    if ok != 0 {
        return GpuInfo::default();
    }

    let mut best: Option<(u64, String)> = None;
    for i in 0..32u32 {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: the buffer and its length are consistent.
        let rc = unsafe {
            RegEnumKeyExW(class_key, i, name.as_mut_ptr(), &mut len, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
        };
        if rc != 0 {
            break;
        }
        let sub = String::from_utf16_lossy(&name[..len as usize]);
        if !sub.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let sub_wide = wide(&sub);
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: a subkey of an open key, closed below.
        if unsafe { RegOpenKeyExW(class_key, sub_wide.as_ptr(), 0, KEY_READ, &mut key) } != 0 {
            continue;
        }
        // SAFETY: `key` is open for the duration of these reads.
        let (desc, _) = unsafe { read_value(key, "DriverDesc") };
        // SAFETY: as above.
        let (_, vram) = unsafe { read_value(key, "HardwareInformation.qwMemorySize") };
        // SAFETY: our own handle.
        unsafe { RegCloseKey(key) };

        let Some(desc) = desc else { continue };
        let lower = desc.to_lowercase();
        let virtual_card = ["basic display", "remote", "virtual", "parsec", "sudomaker", "meta", "idd"]
            .iter()
            .any(|v| lower.contains(v));
        if virtual_card {
            continue;
        }
        let vram = vram.unwrap_or(0);
        if best.as_ref().map(|(m, _)| vram > *m).unwrap_or(true) {
            best = Some((vram, desc));
        }
    }
    // SAFETY: our own handle.
    unsafe { RegCloseKey(class_key) };

    let Some((vram, name)) = best else { return GpuInfo::default() };
    let lower = name.to_lowercase();
    let vendor = if lower.contains("nvidia") {
        "nvidia"
    } else if lower.contains("amd") || lower.contains("radeon") || lower.contains("ati ") {
        "amd"
    } else if lower.contains("intel") {
        "intel"
    } else {
        ""
    };
    GpuInfo { name, vendor: vendor.to_string(), vram_gb: (vram as f64 / 1024.0 / 1024.0 / 1024.0 * 10.0).round() / 10.0 }
}

#[cfg(not(windows))]
pub fn detect_gpu() -> GpuInfo {
    GpuInfo::default()
}

/// PortWatch ids whose project is listed without a repo (the code went offline)
/// but which still have a known home, so an install can follow the mirror
/// instead of the entry being dropped from the list entirely.
// Deliberately NOT belobug: PortWatch reports that GitHub removed that repo *and
// the account* for a Terms of Service violation on 27 Nov. Pointing a launcher at
// a mirror of it would be routing around a takedown the platform made. A repo
// that merely vanished (codec-d) is a different thing and is mirrored above.
const ID_ALIASES: &[(&str, &str)] = &[("cgbj", "codec-d/cool_fox")];

/// Recipes for projects whose own instructions do not fit the default shape.
/// A `vickihub.json` in the repo always wins over these.
const KNOWN_RECIPES: &[(&str, &str)] = &[
    ("ZigZagBoi1/ScarlettPort", include_str!("../recipes/scarlettport.json")),
    ("trustno1-coder/VIctory-NVIDIA", include_str!("../recipes/victory-nvidia.json")),
    ("codefloe.com/TrustNo1/Darner", include_str!("../recipes/darner.json")),
];

/// The manifest in force for a repo, and where it came from.
pub fn manifest_for(saved: &Saved, repo: &str) -> Option<(Manifest, String)> {
    let dir = repo_dir(saved, repo);
    if let Ok(text) = std::fs::read_to_string(dir.join("vickihub.json")) {
        if let Ok(m) = serde_json::from_str::<Manifest>(&text) {
            return Some((m, "vickihub.json".to_string()));
        }
    }
    KNOWN_RECIPES
        .iter()
        .find(|(r, _)| *r == repo)
        .and_then(|(_, json)| serde_json::from_str::<Manifest>(json).ok())
        .map(|m| (m, "built-in recipe".to_string()))
}

/// A `PSModulePath` that PowerShell can actually load its own modules from.
///
/// This machine's path includes a Store install of PowerShell 7
/// (`...\WindowsApps\Microsoft.PowerShellPreview_...\Modules`), and 5.1's
/// Microsoft.PowerShell.Security then fails with duplicated type data - which
/// breaks `Get-AuthenticodeSignature` for every script on the box, including the
/// ones these projects ship to verify downloaded DLLs. Entries that belong to
/// another PowerShell major version are dropped; the rest is left alone.
fn clean_ps_module_path() -> Option<String> {
    let current = std::env::var_os("PSModulePath")?;
    let kept: Vec<PathBuf> = std::env::split_paths(&current)
        .filter(|p| {
            let s = p.to_string_lossy().to_lowercase();
            let is_other_major = s.contains("windowsapps") || s.contains("powershellpreview") || s.contains("powershell/7") || s.contains("powershell\\7");
            !is_other_major
        })
        .collect();
    if kept.is_empty() {
        return None;
    }
    std::env::join_paths(kept).ok().map(|p| p.to_string_lossy().to_string())
}

/// `${GAME_EXE}` and friends, filled in.
fn expand(text: &str, vars: &[(&str, String)]) -> String {
    let mut out = text.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("${{{k}}}"), v);
    }
    out
}

/// Upstream repositories that are gone, and unmodified mirrors of them. GitHub
/// removes a repo and every fork's link still points at it; a mirror is the only
/// way the build survives, so the launcher knows where to look instead of
/// failing with "repository not found" and leaving the player to work it out.
/// Anyone can add their own in Settings; theirs wins.
pub const MIRRORS: &[(&str, &str)] = &[
    ("codec-d/cool_fox", "DoubleGhosty/cool_fox"),
];
pub const EXE_NAME: &str = "game_scarlett_master.exe";
/// What a game folder must hold: the executable, its config and the main archives.
pub const REQUIRED: &[&str] = &[
    EXE_NAME,
    "MicrosoftGame.Config",
    "common.rpf",
    "data.rpf",
    "levels.rpf",
    "script.rpf",
    "shaders.rpf",
    "textures.rpf",
];

// ---------------------------------------------------------------- the types

/// A project the player can pick.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    /// `owner/name` on GitHub, or `local/<slug>` for a build already on this PC.
    pub repo: String,
    pub branch: Option<String>,
    pub gpu: Vec<String>,
    pub fps: Option<f64>,
    pub render: Option<f64>,
    pub verified: bool,
    pub summary: String,
    pub custom: bool,
    /// A build already on this PC (not downloaded or built by the launcher).
    #[serde(default)]
    pub local_exe: Option<String>,
    /// PortWatch lists this build but has no public repo for it (its code went
    /// offline). Nothing can be cloned; it is listed for the record, and stays
    /// playable only if a build of it is already on this PC.
    #[serde(default)]
    pub no_repo: bool,
    /// Why it has no repo, in PortWatch's words - "removed by GitHub for a Terms
    /// of Service violation" is a different situation from "went private", and a
    /// player deciding what to run deserves the difference.
    #[serde(default)]
    pub note: Option<String>,
}

/// What is kept between runs.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub game_dir: String,
    /// "8 GB graphics card fix": smaller textures and a grey stand-in for missing ones.
    pub fix_8gb: bool,
    /// "Brighter shadows": a constant ambient light where ray tracing does not run.
    pub bright_shadows: bool,
    pub defaults_set: bool,
    /// Play in borderless fullscreen (off: a normal window).
    pub fullscreen: bool,
    /// Where projects are downloaded and built (empty: the default folder).
    pub install_dir: String,
    /// Updates put off with "Later": (repo, the new version's commit).
    pub later: Vec<(String, String)>,
    pub selected: Option<String>,
    pub custom: Vec<Project>,
    pub series_s: bool,
    pub render_scale: f32,
    pub extra_env: String,
    pub gpu_filter: usize,
    /// Every game folder known: the plain dump, and the mirror folders mods
    /// make. `game_dir` is the one in use.
    #[serde(default)]
    pub dumps: Vec<Dump>,
    /// Update installed projects by themselves when a newer commit appears.
    #[serde(default)]
    pub auto_update: bool,
    /// A branch other than the project's own, by repo.
    #[serde(default)]
    pub branches: HashMap<String, String>,
    /// Mod repos added by the player.
    #[serde(default)]
    pub mods: Vec<ModEntry>,
    /// The save folder every build shares ("main" when empty). The data dir is
    /// named after the build, so without this, swapping builds starts the
    /// player at zero.
    #[serde(default)]
    pub save_profile: String,
    /// Builds that keep their own saves anyway (trying a fork without putting
    /// the real save in its way).
    #[serde(default)]
    pub isolate_saves: Vec<String>,
    /// Mirrors the player added, by the repo they stand in for.
    #[serde(default)]
    pub mirrors: HashMap<String, String>,
    /// Stop a title at the edge of memory exhaustion, instead of letting the
    /// desktop stop responding. Costs the run; saves the session.
    #[serde(default = "default_true")]
    pub memory_guard: bool,
    /// Ask for the title's own upscaler (FSR). Its pipeline state is AMD-shaped:
    /// on other cards every FSR4 pass fails to deserialize and falls back, and
    /// that is the last thing in the log before this title stops on some builds.
    #[serde(default = "default_true")]
    pub own_upscaler: bool,
    /// Press A every couple of seconds for the first two minutes: these titles
    /// open on menus and title screens that will not move without a pad, and a
    /// keyboard alone leaves the player looking at "CONTROLLER DISCONNECTED".
    #[serde(default)]
    pub auto_input: bool,
}

/// A game folder: the stock dump, or a mirror a mod built (hardlinks with the
/// patched archives swapped in).
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Dump {
    pub name: String,
    pub dir: String,
}

/// A mod repo the player added. Its steps are read from the checkout.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ModEntry {
    pub name: String,
    pub repo: String,
}

#[derive(Serialize)]
pub struct ModStep {
    pub id: String,
    pub name: String,
    pub cmd: String,
    pub note: String,
}

#[derive(Serialize)]
pub struct ModInfo {
    pub name: String,
    pub repo: String,
    pub dir: String,
    pub steps: Vec<ModStep>,
    /// True when the repo shipped a `vickihub.json` saying what its steps are,
    /// false when they were guessed from the files it has.
    pub declarado: bool,
}

/// A build kept beside the installed one, so a bad update can be undone.
#[derive(Serialize)]
pub struct KeptBuild {
    pub commit: String,
    pub path: String,
    pub size: u64,
}

#[derive(Serialize)]
pub struct BuildsInfo {
    pub repo: String,
    /// The commit the exe in place was built from.
    pub current: Option<String>,
    pub kept: Vec<KeptBuild>,
}

/// A project's install on this PC and the newest version online.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct RepoState {
    pub installed: bool,
    /// The commit the installed build was made from.
    pub built: Option<String>,
    /// The newest commit online (`None` while unknown or unreachable).
    pub remote: Option<String>,
    /// What would be started: `built` by VickiHub, `release` from an extracted
    /// release ZIP in the workspace, or `local` (the project is an exe path).
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub exe: Option<String>,
    /// What this build actually did on this PC, read from its own frame reports:
    /// the number a project advertises and the number you get are rarely the
    /// same, and the difference is the whole reason to try another build.
    #[serde(default)]
    pub last_fps: Option<f64>,
    #[serde(default)]
    pub last_ms: Option<f64>,
    /// Runs recorded, and the last exit code (0 = the game ended by itself).
    #[serde(default)]
    pub sessions: u32,
    #[serde(default)]
    pub last_exit: Option<i32>,
    #[serde(default)]
    pub last_played: Option<u64>,
    /// The best average seen, so a build that used to be good is not forgotten.
    #[serde(default)]
    pub best_fps: Option<f64>,
    /// The worst frame report of the last run: a mean is flattered by menus and
    /// loading screens, and the worst frame is what a player remembers.
    #[serde(default)]
    pub worst_fps: Option<f64>,
    /// The median of the run before this one, so a change can be read as a
    /// change rather than a number in isolation.
    #[serde(default)]
    pub prev_fps: Option<f64>,
    /// The recipe this project is built and run by, when it is not the default
    /// VIctory shape: `vickihub.json` or `built-in recipe`.
    #[serde(default)]
    pub recipe: Option<String>,
}

#[derive(Serialize)]
pub struct FilesCheck {
    pub dir: String,
    pub empty: bool,
    pub ok: bool,
    pub items: Vec<FileItem>,
}

#[derive(Serialize)]
pub struct FileItem {
    pub name: String,
    pub ok: bool,
}

#[derive(Serialize)]
pub struct ToolsInfo {
    pub ready: bool,
    pub missing: Vec<String>,
}

#[derive(Serialize)]
pub struct Bootstrap {
    pub saved: Saved,
    pub workspace: String,
    pub tools: ToolsInfo,
    /// What was known about each install last time: badges show at once and
    /// the probes that follow correct them, instead of starting blank.
    pub states: HashMap<String, RepoState>,
    /// Repo -> mirror in force, built-in ones merged under the player's own.
    pub mirrors: HashMap<String, String>,
    pub gpu: GpuInfo,
}

/// Everything the commands share.
#[derive(Default)]
pub struct Hub {
    pub saved: Mutex<Saved>,
    /// Every line of every job, appended to a file as it happens. The window can
    /// be closed, or the run can be unattended; the log is still there.
    pub log: Mutex<Option<std::fs::File>>,
    /// What is known about each project's install, by repo.
    pub repos: Mutex<HashMap<String, RepoState>>,
    /// The repo of the job running now, if any.
    pub busy: Mutex<Option<String>>,
}

impl Hub {
    /// Reads the settings from `%LOCALAPPDATA%\VickiHub\settings.json` and the
    /// remembered installs from `state.json` beside it.
    pub fn load() -> Hub {
        let mut saved: Saved = std::fs::read_to_string(settings_file())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if !saved.defaults_set {
            saved.defaults_set = true;
            saved.fix_8gb = true;
            saved.bright_shadows = true;
            saved.series_s = true;
            saved.render_scale = 0.5;
        }
        if saved.render_scale <= 0.0 {
            saved.render_scale = 0.5;
        }
        let repos: HashMap<String, RepoState> = std::fs::read_to_string(state_file())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Hub { saved: Mutex::new(saved), repos: Mutex::new(repos), busy: Mutex::new(None), log: Mutex::new(None) }
    }

    /// Opens (once) the session log for this run: `logs\session-<epoch>.log`.
    pub fn log_file(&self) -> std::sync::MutexGuard<'_, Option<std::fs::File>> {
        let mut guard = self.log.lock().unwrap();
        if guard.is_none() {
            let dir = own_dir().join("logs");
            let _ = std::fs::create_dir_all(&dir);
            if let Ok(f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join(format!("session-{}.log", epoch_now())))
            {
                *guard = Some(f);
            }
        }
        guard
    }

    pub fn persist(&self) {
        let saved = self.saved.lock().unwrap().clone();
        let file = settings_file();
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&saved) {
            let _ = std::fs::write(file, text);
        }
    }

    /// Remembers what a probe found, so the next start shows it before asking
    /// GitHub anything. Kept apart from the settings: the page sends those back
    /// whole, and would overwrite this with what it happened to be showing.
    pub fn remember(&self, repo: &str, mut state: RepoState) {
        {
            let mut m = self.repos.lock().unwrap();
            // A probe knows what is on disk, not what the last run measured:
            // keep the measurements rather than wiping them on every refresh.
            if let Some(prev) = m.get(repo) {
                if state.last_played.is_none() {
                    state.last_fps = prev.last_fps;
                    state.last_ms = prev.last_ms;
                    state.sessions = prev.sessions;
                    state.last_exit = prev.last_exit;
                    state.last_played = prev.last_played;
                    state.best_fps = prev.best_fps;
                    state.worst_fps = prev.worst_fps;
                    state.prev_fps = prev.prev_fps;
                }
            }
            m.insert(repo.to_string(), state);
        }
        self.persist_states();
    }

    /// Records what a run measured, and how it ended.
    pub fn note_session(&self, repo: &str, fps: Option<f64>, ms: Option<f64>, worst: Option<f64>, exit: i32) {
        {
            let mut m = self.repos.lock().unwrap();
            let e = m.entry(repo.to_string()).or_default();
            e.prev_fps = e.last_fps;
            e.installed = true;
            e.sessions += 1;
            e.last_exit = Some(exit);
            e.last_played = Some(epoch_now());
            if let (Some(f), Some(msec)) = (fps, ms) {
                e.last_fps = Some(f);
                e.last_ms = Some(msec);
                e.best_fps = Some(e.best_fps.map(|b| b.max(f)).unwrap_or(f));
            }
            if let Some(w) = worst {
                e.worst_fps = Some(w);
            }
        }
        self.persist_states();
    }

    fn persist_states(&self) {
        let states = self.repos.lock().unwrap().clone();
        let file = state_file();
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(&states) {
            let _ = std::fs::write(file, text);
        }
    }
}

/// The launcher's own folder, where its settings live.
fn own_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("VickiHub")
}

fn settings_file() -> PathBuf {
    own_dir().join("settings.json")
}

/// What each install was last seen as; not settings, so the page cannot send
/// it back stale.
fn state_file() -> PathBuf {
    own_dir().join("state.json")
}

/// `%LOCALAPPDATA%\VickiHub`, or a Mandyhub folder left by the launcher this
/// one is forked from — adopted as it is, under its own name: its repos,
/// builds and shader caches are gigabytes nobody wants to fetch twice.
///
/// Note what is tested: whether a folder *holds projects*, not whether it
/// exists. Our own folder appears the moment the first setting is written, and
/// taking that as "this is the workspace" would quietly start from empty with
/// the previous project's build sitting next door.
fn workspace_of(saved: &Saved) -> PathBuf {
    if !saved.install_dir.trim().is_empty() {
        return PathBuf::from(saved.install_dir.trim());
    }
    let own = own_dir();
    let forked = own.with_file_name("Mandyhub");
    let holds_projects = |d: &Path| d.join("repos").is_dir() || d.join("target").is_dir() || d.join("cache").is_dir();
    if holds_projects(&own) || !holds_projects(&forked) {
        return own;
    }
    forked
}

/// The mirror standing in for `repo`, the player's own first.
fn mirror_for(saved: &Saved, repo: &str) -> Option<String> {
    if let Some(m) = saved.mirrors.get(repo) {
        if !m.trim().is_empty() {
            return Some(m.trim().to_string());
        }
    }
    MIRRORS.iter().find(|(from, _)| *from == repo).map(|(_, to)| to.to_string())
}

/// What to actually clone for `repo`: itself, or the mirror, and which.
fn source_for(saved: &Saved, repo: &str) -> (String, Option<String>) {
    match mirror_for(saved, repo) {
        Some(m) => (m.clone(), Some(m)),
        None => (repo.to_string(), None),
    }
}

fn default_true() -> bool {
    true
}

fn slug(repo: &str) -> String {
    repo.replace('/', "_")
}

fn repo_dir(saved: &Saved, repo: &str) -> PathBuf {
    workspace_of(saved).join("repos").join(slug(repo))
}

fn target_dir(saved: &Saved, repo: &str) -> PathBuf {
    workspace_of(saved).join("target").join(slug(repo))
}

fn built_exe(saved: &Saved, repo: &str) -> PathBuf {
    let dir = repo_dir(saved, repo);
    let profile = detect_build_profile(&dir);
    target_dir(saved, repo).join(profile).join("victory.exe")
}

fn built_file(saved: &Saved, repo: &str) -> PathBuf {
    target_dir(saved, repo).join("built-from.txt")
}

/// Checks a cloned repo's Cargo.toml for a custom build profile (e.g. `diag`).
fn detect_build_profile(repo_dir: &Path) -> &'static str {
    if let Ok(text) = std::fs::read_to_string(repo_dir.join("Cargo.toml")) {
        if text.contains("[profile.diag]") {
            return "diag";
        }
    }
    "release"
}

/// Reads VICTORY_* environment variables from a project's scripts/play.ps1.
fn detect_launch_env(repo_dir: &Path) -> Vec<(String, String)> {
    let Ok(text) = std::fs::read_to_string(repo_dir.join("scripts").join("play.ps1")) else {
        return Vec::new();
    };
    let mut vars = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_end_matches(';').trim();
        for part in line.split(';') {
            let part = part.trim();
            if let Some((k, v)) = part.split_once('=') {
                let k = k.trim().trim_start_matches("$settings.");
                let v = v.trim().trim_matches('\'').trim_matches('"');
                if k.starts_with("VICTORY_") && !k.contains(' ') {
                    vars.push((k.to_string(), v.to_string()));
                }
            }
        }
    }
    vars
}

/// The newest commit of `p`'s branch online (`git ls-remote`, no download).
fn remote_head(saved: &Saved, p: &Project) -> Option<String> {
    let (source, _) = source_for(saved, &p.repo);
    let url = url_for(&source);
    let mut c = tools::git();
    c.arg("ls-remote").arg(&url);
    match &p.branch {
        Some(b) => c.arg(format!("refs/heads/{b}")),
        None => c.arg("HEAD"),
    };
    crate::hide_window(&mut c);
    let out = c.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.split_whitespace().next().filter(|h| h.len() == 40).map(str::to_string)
}

fn repo_state(saved: &Saved, p: &Project) -> RepoState {
    let found = resolve_exe(saved, p);
    if let Some(exe) = &p.local_exe {
        return RepoState {
            installed: Path::new(exe).is_file(),
            built: Some("local".into()),
            remote: None,
            kind: "local".into(),
            exe: Some(exe.clone()),
            ..RepoState::default()
        };
    }
    RepoState {
        installed: found.is_some(),
        built: std::fs::read_to_string(built_file(saved, &p.repo)).ok().map(|s| s.trim().to_string()),
        remote: remote_head(saved, p),
        kind: found.as_ref().map(|f| f.kind.clone()).unwrap_or_default(),
        exe: found.map(|f| f.path.display().to_string()),
        recipe: manifest_for(saved, &p.repo).map(|(_, from)| from),
        ..RepoState::default()
    }
}

/// An exe that can be started for `p`, and where it came from.
pub struct Found {
    pub path: PathBuf,
    pub kind: String,
}

/// What to run for `p`, in the order it makes sense: a build VickiHub made,
/// then a release ZIP somebody extracted into `repos\`, then nothing.
///
/// The middle case is what makes an already-unpacked build show as installed:
/// `repos\codec-d_cool_fox-release\victory-3d-rtx-pareto-residency.exe` is
/// playable without the launcher having ever compiled it.
fn resolve_exe(saved: &Saved, p: &Project) -> Option<Found> {
    if let Some(exe) = &p.local_exe {
        let path = PathBuf::from(exe);
        return path.is_file().then(|| Found { path, kind: "local".into() });
    }
    // A project that describes itself: its own exe is the one to start.
    if let Some((m, _)) = manifest_for(saved, &p.repo) {
        if let Some(rel) = m.runtime.exe {
            let path = repo_dir(saved, &p.repo).join(rel.trim_start_matches(['\\', '/']));
            if path.is_file() {
                return Some(Found { path, kind: "recipe".into() });
            }
        }
    }
    let built = built_exe(saved, &p.repo);
    if built.is_file() {
        return Some(Found { path: built, kind: "built".into() });
    }
    // An extracted release: a folder in `repos\` named after the repo (with
    // `-release` and the like on the end), holding a victory executable.
    let base = slug(&p.repo).to_lowercase();
    let repos = workspace_of(saved).join("repos");
    let entries = std::fs::read_dir(&repos).ok()?;
    let mut best: Option<(u64, Found)> = None;
    for e in entries.flatten() {
        let dir = e.path();
        if !dir.is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name != base && !name.starts_with(&format!("{base}-")) && !name.starts_with(&format!("{base}_")) {
            continue;
        }
        let Ok(inner) = std::fs::read_dir(&dir) else { continue };
        for f in inner.flatten() {
            let path = f.path();
            let is_exe = path.extension().map(|x| x.eq_ignore_ascii_case("exe")).unwrap_or(false);
            let looks_right = path
                .file_name()
                .map(|n| {
                    let n = n.to_string_lossy().to_lowercase();
                    n.contains("victory") || n.contains("paraeta") || n.contains("pareto")
                })
                .unwrap_or(false);
            if is_exe && looks_right {
                let size = f.metadata().map(|m| m.len()).unwrap_or(0);
                let candidate = Found { path, kind: "release".into() };
                if best.as_ref().map(|(s, _)| size > *s).unwrap_or(true) {
                    best = Some((size, candidate));
                }
            }
        }
    }
    best.map(|(_, f)| f)
}

/// A folder from what the player typed or picked: quotes and spaces off, and
/// the folder of a file if a file was given (the game's exe, say).
fn normalize_dir(s: &str) -> PathBuf {
    let t = s.trim().trim_matches('"').trim();
    let p = PathBuf::from(t);
    if p.is_file() {
        p.parent().map(Path::to_path_buf).unwrap_or(p)
    } else {
        p
    }
}

/// The folder holding the game's exe: `dir` itself or a folder under it, at
/// most `depth` levels down.
fn find_game_in(dir: &Path, depth: u32) -> Option<PathBuf> {
    if dir.join(EXE_NAME).is_file() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let skip = ["windows", "program files", "program files (x86)", "programdata", "appdata"];
        if name.starts_with('$') || name.starts_with('.') || skip.contains(&name.as_str()) {
            continue;
        }
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            if let Some(found) = find_game_in(&e.path(), depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

/// Every drive's folders, three levels down, for the game's exe.
fn search_drives() -> Result<String, String> {
    for letter in b'C'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if !root.is_dir() {
            continue;
        }
        if let Some(found) = find_game_in(&root, 3) {
            return Ok(found.display().to_string());
        }
    }
    Err("The game was not found on any drive. Choose its folder with Browse.".into())
}

// ------------------------------------------------- names kept out of the source

/// Words kept out of the source as text: the game's name in the ways other
/// sites write it, to replace or skip (`clean_text`, `names_the_game`), and
/// PortWatch's field name for scores. Each byte is XORed with 0x5A.
const NAMES: &[&[u8]] = &[
    &[29, 40, 59, 52, 62, 122, 14, 50, 63, 60, 46, 122, 27, 47, 46, 53, 122, 12, 19],
    &[29, 40, 59, 52, 62, 122, 14, 50, 63, 60, 46, 122, 27, 47, 46, 53, 122, 108],
    &[29, 14, 27, 122, 12, 19],
    &[29, 14, 27, 122, 108],
    &[29, 14, 27, 108],
    &[29, 14, 27, 12, 19],
    &[61, 46, 59, 108],
    &[61, 46, 59, 122, 108],
];
const KEYS: &[&[u8]] = &[
    &[61, 46, 59, 108],
    &[61, 46, 59, 44, 51],
    &[61, 40, 59, 52, 62, 46, 50, 63, 60, 46, 59, 47, 46, 53],
];
const FIELD: &[u8] = &[61, 46, 59];

fn hidden(words: &[&[u8]]) -> Vec<String> {
    words.iter().map(|w| w.iter().map(|b| (b ^ 0x5A) as char).collect()).collect()
}

/// Text from other sites without the game's name: "the game" in its place.
fn clean_text(s: &str) -> String {
    let mut out = s.to_string();
    for pat in hidden(NAMES) {
        let pat = pat.as_str();
        for (from, to) in [(format!("{pat}'s"), "the game's".to_string()), (pat.to_string(), "the game".to_string())] {
            out = out.replace(&from, &to);
        }
    }
    out.replace(" PC port of the game", " PC port").replace("the game PC", "the game on PC")
}

/// Whether a repo's own name carries the game's name (not shown).
fn names_the_game(s: &str) -> bool {
    let l = s.to_lowercase().replace(['-', '_', ' ', '.'], "");
    hidden(KEYS).iter().any(|k| l.contains(k.as_str()))
}

/// Where a project's code lives: `https://host/owner/name.git`.
///
/// GitHub is the common case and stays as bare `owner/name`, which is also what
/// PortWatch and every mirror in this file use. A repo string whose first
/// segment carries a dot is taken to name its own host - some of this scene
/// lives on git servers that are not GitHub at all.
pub fn url_for(repo: &str) -> String {
    match repo.split('/').next() {
        Some(first) if first.contains('.') => format!("https://{repo}.git"),
        _ => format!("https://github.com/{repo}.git"),
    }
}

/// `owner/name` (GitHub) or `host/owner/name` (anywhere else), from a link or
/// from the string itself.
fn parse_repo(link: &str) -> Option<String> {
    let s = link.trim().trim_end_matches('/').trim_end_matches(".git");
    let s = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).unwrap_or(s);
    let ok = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let segs: Vec<&str> = s.split('/').filter(|p| !p.is_empty()).collect();
    match segs.as_slice() {
        [owner, name] if ok(owner) && ok(name) && !owner.contains('.') => Some(format!("{owner}/{name}")),
        [host, owner, name, ..] if ok(host) && ok(owner) && ok(name) && host.contains('.') => {
            Some(format!("{host}/{owner}/{name}"))
        }
        _ => None,
    }
}

/// The public projects on PortWatch, best first.
fn fetch_portwatch() -> Result<Vec<Project>, String> {
    let body: serde_json::Value = ureq::get(PORTWATCH)
        .set("User-Agent", "vickihub")
        .call()
        .map_err(|e| format!("PortWatch could not be reached: {e}"))?
        .into_json()
        .map_err(|e| format!("PortWatch sent something unreadable: {e}"))?;
    let efforts = body["efforts"].as_array().ok_or("PortWatch's list has no projects")?;
    // PortWatch keeps each project's scores under a field named after the game.
    let field = hidden(&[FIELD]).remove(0);
    let mut out: Vec<Project> = efforts
        .iter()
        .filter_map(|e| {
            let name = e["name"].as_str().unwrap_or("");
            let listed_repo = e["repo"].as_str().map(str::to_string);
            let alias = e["id"]
                .as_str()
                .and_then(|id| ID_ALIASES.iter().find(|(from, _)| *from == id))
                .map(|(_, to)| to.to_string());
            // No repo and no alias: still listed, just not installable.
            let (repo, no_repo) = match (listed_repo, alias) {
                (Some(r), _) => (r, false),
                (None, Some(a)) => (a, false),
                (None, None) => (format!("listed:{}", e["id"].as_str().unwrap_or(name)), true),
            };
            if !no_repo {
                parse_repo(&repo)?;
                if names_the_game(&repo) || names_the_game(name) {
                    return None;
                }
            }
            if e["stats"]["missing"].as_bool() == Some(true) || e["stats"]["archived"].as_bool() == Some(true) {
                return None;
            }
            Some(Project {
                note: e["nuked"]["note"].as_str().map(|s| clean_text(s)),
                name: clean_text(e["name"].as_str().unwrap_or(&repo)),
                branch: e["branch"].as_str().map(str::to_string),
                gpu: e["gpu"]
                    .as_array()
                    .map(|g| g.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                    .unwrap_or_default(),
                fps: e[field.as_str()]["fps"].as_f64(),
                render: e[field.as_str()]["render"].as_f64(),
                verified: e["verification"].as_str() == Some("portwatch"),
                summary: clean_text(e["summary"].as_str().unwrap_or("")),
                custom: false,
                local_exe: None,
                no_repo,
                repo,
            })
        })
        .collect();
    // A mirror should outlive the row that led to it. PortWatch already lists
    // CGBJ without a repo; if it ever drops the row too, the alias would find
    // nothing and the only build of that project would vanish from the launcher
    // even though its code is still on GitHub under a mirror.
    for (id, repo) in ID_ALIASES {
        if out.iter().any(|p| &p.repo == repo) {
            continue;
        }
        out.push(Project {
            name: id.to_uppercase(),
            repo: repo.to_string(),
            branch: None,
            gpu: Vec::new(),
            fps: None,
            render: None,
            verified: false,
            summary: "Listed by VickiHub rather than PortWatch: the project's own repo is gone, and this is its mirror.".into(),
            custom: false,
            local_exe: None,
            no_repo: false,
            note: None,
        });
    }

    // The array arrives in PortWatch's own order, which is their ranking. This
    // used to re-sort by an invented score (render*10 + fps + verified); when
    // their top project changed, the launcher showed a different order than the
    // site and the list looked wrong to anyone comparing the two.
    Ok(out)
}

// ------------------------------------------------------------------ commands

#[tauri::command]
pub fn bootstrap(hub: tauri::State<'_, Hub>) -> Bootstrap {
    let saved = hub.saved.lock().unwrap().clone();
    let states = hub.repos.lock().unwrap().clone();
    let t = tools::detect();
    let mut mirrors: HashMap<String, String> = MIRRORS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    mirrors.extend(saved.mirrors.clone());
    Bootstrap {
        workspace: workspace_of(&saved).display().to_string(),
        tools: ToolsInfo { ready: t.ready(), missing: t.missing().iter().map(|s| s.to_string()).collect() },
        saved,
        states,
        mirrors,
        gpu: detect_gpu(),
    }
}

/// Points a repo at a mirror of itself (or clears it with an empty mirror).
#[tauri::command]
pub fn set_mirror(hub: tauri::State<'_, Hub>, repo: String, mirror: String) -> Bootstrap {
    {
        let mut saved = hub.saved.lock().unwrap();
        if mirror.trim().is_empty() {
            saved.mirrors.remove(repo.trim());
        } else if let Some(clean) = parse_repo(&mirror) {
            saved.mirrors.insert(repo.trim().to_string(), clean);
        }
    }
    hub.persist();
    bootstrap(hub)
}

#[tauri::command]
pub async fn fetch_projects() -> Result<Vec<Project>, String> {
    tauri::async_runtime::spawn_blocking(fetch_portwatch).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn add_custom(hub: tauri::State<'_, Hub>, link: String) -> Result<Project, String> {
    let repo = parse_repo(&link).ok_or("That is not a git repo link (github.com/owner/name, or another host's link).")?;
    if names_the_game(&repo) {
        return Err("That repo's name carries the game's name; it is not listed here.".into());
    }
    let mut saved = hub.saved.lock().unwrap();
    if let Some(p) = saved.custom.iter().find(|p| p.repo == repo) {
        let p = p.clone();
        saved.selected = Some(repo);
        drop(saved);
        hub.persist();
        return Ok(p);
    }
    let name = repo.split('/').nth(1).unwrap_or(&repo).to_string();
    let p = Project {
        name,
        repo: repo.clone(),
        branch: None,
        gpu: Vec::new(),
        fps: None,
        render: None,
        verified: false,
        summary: "Added by link.".into(),
        custom: true,
        local_exe: None,
        no_repo: false,
        note: None,
    };
    saved.custom.push(p.clone());
    saved.selected = Some(repo);
    drop(saved);
    hub.persist();
    Ok(p)
}

#[tauri::command]
pub fn remove_custom(hub: tauri::State<'_, Hub>, repo: String) -> Result<(), String> {
    let mut saved = hub.saved.lock().unwrap();
    saved.custom.retain(|p| p.repo != repo);
    if saved.selected.as_deref() == Some(repo.as_str()) {
        saved.selected = None;
    }
    drop(saved);
    hub.persist();
    Ok(())
}

/// A key that can be a folder name: an exe's path is not one (colons, slashes,
/// backslashes) and it becomes `repos/<key>` and `cache/<key>`.
fn local_key(path: &Path) -> String {
    let text = path.display().to_string();
    let mut key: String = text
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' })
        .collect();
    if key.len() > 48 {
        key = key.split_off(key.len() - 48);
    }
    key.trim_matches('-').to_string()
}

/// Adds a build already on this PC (a `victory.exe` from a release, say): no
/// clone, no compile — an entry that just runs it.
#[tauri::command]
pub fn add_local_exe(hub: tauri::State<'_, Hub>, path: String) -> Result<Project, String> {
    let exe = PathBuf::from(path.trim());
    if !exe.is_file() {
        return Err(format!("{} is not a file", exe.display()));
    }
    let name = exe
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "local build".into());
    let repo = format!("local/{}", local_key(&exe));
    let p = Project {
        name,
        repo: repo.clone(),
        branch: None,
        gpu: Vec::new(),
        fps: None,
        render: None,
        verified: false,
        summary: format!("Started from {} — nothing is downloaded or built.", exe.display()),
        custom: true,
        local_exe: Some(exe.display().to_string()),
        no_repo: false,
        note: None,
    };
    let mut saved = hub.saved.lock().unwrap();
    saved.custom.retain(|c| c.repo != repo);
    saved.custom.push(p.clone());
    saved.selected = Some(repo);
    drop(saved);
    hub.persist();
    Ok(p)
}

#[tauri::command]
pub fn probe(hub: tauri::State<'_, Hub>, project: Project) -> RepoState {
    let saved = hub.saved.lock().unwrap().clone();
    let st = repo_state(&saved, &project);
    hub.remember(&project.repo, st.clone());
    st
}

/// Opens the folder a project actually lives in: its download for a repo, the
/// folder of the exe for a local build, else the workspace.
#[tauri::command]
pub fn open_project_folder(hub: tauri::State<'_, Hub>, project: Project) {
    let saved = hub.saved.lock().unwrap().clone();
    let candidates: Vec<PathBuf> = match &project.local_exe {
        Some(exe) => PathBuf::from(exe).parent().map(|p| vec![p.to_path_buf()]).unwrap_or_default(),
        None => vec![repo_dir(&saved, &project.repo), target_dir(&saved, &project.repo)],
    };
    for dir in candidates.iter().filter(|d| d.exists()) {
        let _ = Proc::new("explorer").arg(dir).spawn();
        return;
    }
    let _ = Proc::new("explorer").arg(workspace_of(&saved)).spawn();
}

/// Builds already on this PC, added as entries that play without any download
/// or compile: the `target\<repo>\release|diag\victory.exe` of earlier installs,
/// and any `victory*.exe` sitting in an extracted release folder.
#[tauri::command]
pub fn scan_builds(hub: tauri::State<'_, Hub>) -> Vec<Project> {
    let saved = hub.saved.lock().unwrap().clone();
    let ws = workspace_of(&saved);
    let mut found: Vec<PathBuf> = Vec::new();

    if let Ok(entries) = std::fs::read_dir(ws.join("target")) {
        for e in entries.flatten() {
            for profile in ["release", "diag"] {
                let exe = e.path().join(profile).join("victory.exe");
                if exe.is_file() {
                    found.push(exe);
                }
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(ws.join("repos")) {
        for e in entries.flatten() {
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            if let Ok(inner) = std::fs::read_dir(&path) {
                for f in inner.flatten() {
                    let p = f.path();
                    let is_exe = p.extension().map(|x| x.eq_ignore_ascii_case("exe")).unwrap_or(false);
                    let named = p.file_name().map(|n| n.to_string_lossy().to_lowercase().contains("victory")).unwrap_or(false);
                    if is_exe && named {
                        found.push(p);
                    }
                }
            }
        }
    }

    let mut made: Vec<Project> = Vec::new();
    let mut saved = hub.saved.lock().unwrap();
    for exe in found {
        let p = local_project(&exe);
        if saved.custom.iter().any(|c| c.local_exe.as_deref() == p.local_exe.as_deref()) {
            continue;
        }
        saved.custom.push(p.clone());
        made.push(p);
    }
    let custom = saved.custom.clone();
    drop(saved);
    hub.persist();
    let _ = made;
    custom
}

/// A project entry for an exe: `victory.exe` takes its repo folder's name,
/// anything else keeps its own.
fn local_project(exe: &Path) -> Project {
    let stem = exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let name = if stem.eq_ignore_ascii_case("victory") || stem.is_empty() {
        exe.parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or(stem)
    } else {
        stem
    };
    Project {
        name,
        repo: format!("local/{}", local_key(exe)),
        note: None,
        branch: None,
        gpu: Vec::new(),
        fps: None,
        render: None,
        verified: false,
        summary: format!("Started from {} — nothing is downloaded or built.", exe.display()),
        custom: true,
        local_exe: Some(exe.display().to_string()),
        no_repo: false,
    }
}

#[tauri::command]
pub fn check_files(hub: tauri::State<'_, Hub>, dir: String) -> FilesCheck {
    let mut saved = hub.saved.lock().unwrap();
    saved.game_dir = dir;
    let mut path = normalize_dir(&saved.game_dir);
    if !saved.game_dir.trim().is_empty() && !path.join(EXE_NAME).is_file() {
        if let Some(found) = find_game_in(&path, 2) {
            path = found;
        }
    }
    let text = path.display().to_string();
    if !saved.game_dir.trim().is_empty() && text != saved.game_dir {
        saved.game_dir = text.clone();
    }
    let empty = !saved.game_dir.is_empty() && std::fs::read_dir(&path).map(|mut d| d.next().is_none()).unwrap_or(true);
    let items: Vec<FileItem> = REQUIRED
        .iter()
        .map(|f| FileItem { name: (*f).to_string(), ok: !saved.game_dir.is_empty() && path.join(f).is_file() })
        .collect();
    let ok = !items.is_empty() && items.iter().all(|i| i.ok);
    let game_dir = saved.game_dir.clone();
    drop(saved);
    hub.persist();
    FilesCheck { dir: game_dir, empty, ok, items }
}

/// The folder picker, on a thread of its own: the dialog blocks until the
/// player answers.
#[tauri::command]
pub async fn pick_folder(title: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new().set_title(title).pick_folder().map(|p| p.display().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
pub async fn find_game() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(search_drives).await.map_err(|e| e.to_string())?
}

/// Picks an executable already on this PC (a local build, not a repo).
#[tauri::command]
pub async fn pick_exe(title: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter("Windows executable", &["exe"])
            .pick_file()
            .map(|p| p.display().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
pub fn save_settings(hub: tauri::State<'_, Hub>, saved: Saved) -> Saved {
    {
        let mut s = hub.saved.lock().unwrap();
        *s = saved;
        if s.render_scale <= 0.0 {
            s.render_scale = 0.5;
        }
    }
    hub.persist();
    hub.saved.lock().unwrap().clone()
}

/// `VICKIHUB_OPEN=saves|mods|settings|files` opens that window on start.
/// A way to look at a dialog without a human clicking it (screenshots, tests).
#[tauri::command]
pub fn startup_dialog() -> Option<String> {
    std::env::var("VICKIHUB_OPEN").ok().filter(|v| !v.trim().is_empty())
}

/// `VICKIHUB_DO=install:owner/repo` (or `play:`) runs that job on start, with
/// no hands. `VICKIHUB_EXIT_AFTER=1` closes the window when it finishes, its
/// exit code saying whether it worked — how an install path can be tested (or a
/// machine left to build something) without someone clicking.
#[tauri::command]
pub fn startup_do() -> Option<String> {
    std::env::var("VICKIHUB_DO").ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Presses buttons in the running game: names the runtime understands, one
/// per word ("A", "DOWN DOWN A"). The runtime reads the file within ~50ms,
/// empties it, and holds each button for 150ms.
#[tauri::command]
pub fn send_press(hub: tauri::State<'_, Hub>, repo: String, buttons: String) -> Result<(), String> {
    let saved = hub.saved.lock().unwrap().clone();
    let path = press_file(&saved, &repo);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let known = ["A", "B", "UP", "DOWN", "LEFT", "RIGHT", "MENU", "START", "VIEW"];
    let clean: Vec<&str> = buttons
        .split_whitespace()
        .filter(|b| known.contains(&b.to_ascii_uppercase().as_str()) || b.to_ascii_uppercase().starts_with("LS_") || b.to_ascii_uppercase().starts_with("RS_"))
        .collect();
    if clean.is_empty() {
        return Err(format!("\"{buttons}\" has no button this runtime knows (A, B, UP, DOWN, LEFT, RIGHT, MENU, VIEW, LS_*, RS_*)"));
    }
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| e.to_string())?;
    writeln!(f, "{}", clean.join(" ")).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn exit_after_job() -> bool {
    std::env::var("VICKIHUB_EXIT_AFTER").map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false)
}

#[tauri::command]
pub fn quit(app: AppHandle, code: i32) {
    app.exit(code);
}

#[tauri::command]
pub fn detect_tools() -> ToolsInfo {
    let t = tools::detect();
    ToolsInfo { ready: t.ready(), missing: t.missing().iter().map(|s| s.to_string()).collect() }
}

#[tauri::command]
pub fn backgrounds() -> Vec<String> {
    let mut dirs = vec![own_dir().join("backgrounds")];
    dirs.push(own_dir().with_file_name("Mandyhub").join("backgrounds"));
    let mut out = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ["jpg", "jpeg", "png", "webp"].contains(&ext.as_str()) {
                out.push(p.display().to_string());
            }
        }
    }
    out.sort();
    out
}

#[tauri::command]
pub fn open_path(path: String) {
    let _ = Proc::new("explorer").arg(path).spawn();
}

#[tauri::command]
pub fn install(app: AppHandle, project: Project) -> Result<(), String> {
    start(app, project, Kind::Install)
}

#[tauri::command]
pub fn play(app: AppHandle, project: Project) -> Result<(), String> {
    start(app, project, Kind::Play)
}

#[tauri::command]
pub fn uninstall(app: AppHandle, project: Project) -> Result<(), String> {
    start(app, project, Kind::Uninstall)
}

#[tauri::command]
pub fn defer_update(hub: tauri::State<'_, Hub>, repo: String, commit: String) {
    hub.saved.lock().unwrap().later.push((repo, commit));
    hub.persist();
}

/// Installs Git/Rust/the C++ build tools with winget, when the player asks.
#[tauri::command]
pub fn install_tools(app: AppHandle, hub: tauri::State<'_, Hub>) -> Result<(), String> {
    begin(&hub, "tools".into())?;
    let app2 = app.clone();
    std::thread::spawn(move || {
        let hub = app2.state::<Hub>();
        let have = tools::detect();
        let result = if !tools::has_winget() {
            Err("winget (the Windows package manager) is not on this PC. Install them by hand: git-scm.com, rustup.rs and the Visual Studio Build Tools (Desktop development with C++).".to_string())
        } else {
            let mut r = Ok(());
            for (what, args) in tools::install_steps(&have) {
                stage(&app2, &format!("Installing {what} (this can take a while)"));
                let mut c = Proc::new("winget");
                c.args(&args);
                r = run_cmd(&app2, &mut c);
                if r.is_err() {
                    break;
                }
            }
            r
        };
        let _ = tools::detect();
        end(&hub, &app2, "tools", "Tools ready".into(), result);
    });
    Ok(())
}

// ------------------------------------------------------- game folders & mods

fn mods_dir(saved: &Saved) -> PathBuf {
    workspace_of(saved).join("mods")
}

fn mod_dir(saved: &Saved, repo: &str) -> PathBuf {
    mods_dir(saved).join(slug(repo))
}

/// Where the pad writes button names for the runtime to pick up
/// (`VICTORY_PRESS_FILE`). In the launcher's cache folder, not the repo: the
/// runtime empties this file, and a checkout should not change while it plays.
pub fn press_file(saved: &Saved, repo: &str) -> PathBuf {
    workspace_of(saved).join("cache").join(slug(repo)).join("press.txt")
}

fn keep_dir(saved: &Saved, repo: &str) -> PathBuf {
    target_dir(saved, repo).join("keep")
}

/// Switches to another game folder (the stock dump or a mod's mirror).
#[tauri::command]
pub fn set_dump(hub: tauri::State<'_, Hub>, dir: String) -> Saved {
    {
        let mut saved = hub.saved.lock().unwrap();
        saved.game_dir = dir;
    }
    hub.persist();
    hub.saved.lock().unwrap().clone()
}

/// Remembers a game folder under a name, and switches to it.
#[tauri::command]
pub fn add_dump(hub: tauri::State<'_, Hub>, name: String, dir: String) -> Vec<Dump> {
    {
        let mut saved = hub.saved.lock().unwrap();
        let name = if name.trim().is_empty() {
            PathBuf::from(&dir).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| dir.clone())
        } else {
            name.trim().to_string()
        };
        saved.dumps.retain(|d| !d.dir.eq_ignore_ascii_case(dir.trim()));
        saved.dumps.push(Dump { name, dir: dir.trim().to_string() });
        saved.game_dir = dir.trim().to_string();
        saved.dumps.clone()
    }
    .tap_persist(&hub)
}

/// Small helper so a command can hand back the list after persisting.
trait Persisted {
    fn tap_persist(self, hub: &Hub) -> Self;
}
impl Persisted for Vec<Dump> {
    fn tap_persist(self, hub: &Hub) -> Self {
        hub.persist();
        self
    }
}

#[tauri::command]
pub fn remove_dump(hub: tauri::State<'_, Hub>, dir: String) -> Vec<Dump> {
    let dumps = {
        let mut saved = hub.saved.lock().unwrap();
        saved.dumps.retain(|d| !d.dir.eq_ignore_ascii_case(dir.trim()));
        if saved.game_dir.eq_ignore_ascii_case(dir.trim()) {
            saved.game_dir = String::new();
        }
        saved.dumps.clone()
    };
    hub.persist();
    dumps
}

/// The builds on this PC for a project: the one installed, and the ones kept
/// from before each update.
#[tauri::command]
pub fn builds(hub: tauri::State<'_, Hub>, project: Project) -> BuildsInfo {
    let saved = hub.saved.lock().unwrap().clone();
    let current = std::fs::read_to_string(built_file(&saved, &project.repo)).ok().map(|s| s.trim().to_string());
    let mut kept = Vec::new();
    if let Ok(entries) = std::fs::read_dir(keep_dir(&saved, &project.repo)) {
        for e in entries.flatten() {
            let path = e.path();
            let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let commit = name.trim_start_matches("victory-").trim_end_matches(".exe").to_string();
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            kept.push(KeptBuild { commit, path: path.display().to_string(), size });
        }
    }
    kept.sort_by(|a, b| b.commit.cmp(&a.commit));
    BuildsInfo { repo: project.repo, current, kept }
}

/// Puts a kept build back in place (no rebuild: the exe is copied over and the
/// commit recorded, so an update that broke something is one click away from
/// being undone).
#[tauri::command]
pub fn rollback(hub: tauri::State<'_, Hub>, project: Project, commit: String) -> Result<BuildsInfo, String> {
    let saved = hub.saved.lock().unwrap().clone();
    let from = keep_dir(&saved, &project.repo).join(format!("victory-{commit}.exe"));
    if !from.is_file() {
        return Err(format!("{} is not there any more", from.display()));
    }
    let to = built_exe(&saved, &project.repo);
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::copy(&from, &to).map_err(|e| format!("could not put {} back: {e}", to.display()))?;
    let _ = std::fs::write(built_file(&saved, &project.repo), &commit);
    hub.remember(&project.repo, RepoState {
        installed: true,
        built: Some(commit),
        remote: None,
        kind: "built".into(),
        exe: Some(to.display().to_string()),
        ..RepoState::default()
    });
    Ok(builds(hub, project))
}

/// The steps a mod repo offers: its `vickihub.json` if it has one, otherwise
/// the scripts its layout is known for.
fn mod_steps(dir: &Path) -> (Vec<ModStep>, bool) {
    if let Ok(text) = std::fs::read_to_string(dir.join("vickihub.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(list) = v["steps"].as_array() {
                let steps = list
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| {
                        Some(ModStep {
                            id: s["id"].as_str().map(str::to_string).unwrap_or_else(|| format!("step{i}")),
                            name: s["name"].as_str()?.to_string(),
                            cmd: s["run"].as_str()?.to_string(),
                            note: s["note"].as_str().unwrap_or("").to_string(),
                        })
                    })
                    .collect::<Vec<_>>();
                if !steps.is_empty() {
                    return (steps, true);
                }
            }
        }
    }

    let mut steps = Vec::new();
    if dir.join("windows").join("instalar.ps1").is_file() {
        steps.push(ModStep {
            id: "windows-look".into(),
            name: "Windows look: splash, window icon and cursor".into(),
            cmd: "powershell -NoProfile -ExecutionPolicy Bypass -File windows\\instalar.ps1".into(),
            note: "Runs the mod's own installer. It does not touch the game files.".into(),
        });
    }
    if dir.join("tools").join("pasta_pc.ps1").is_file() {
        steps.push(ModStep {
            id: "mirror".into(),
            name: "Build a mirror folder with the patched files".into(),
            cmd: "powershell -NoProfile -ExecutionPolicy Bypass -File tools\\pasta_pc.ps1".into(),
            note: "Hardlinks your dump and swaps in the patched archives; the dump itself is not written to. Add the folder it makes as a game folder afterwards.".into(),
        });
    }
    (steps, false)
}

fn mod_info_of(saved: &Saved, entry: &ModEntry) -> Result<ModInfo, String> {
    let dir = mod_dir(saved, &entry.repo);
    if !dir.is_dir() {
        return Err(format!("{} is not on this PC any more", entry.name));
    }
    let (steps, declarado) = mod_steps(&dir);
    Ok(ModInfo {
        name: entry.name.clone(),
        repo: entry.repo.clone(),
        dir: dir.display().to_string(),
        steps,
        declarado,
    })
}

/// Adds a mod repo: cloned once into the workspace's `mods` folder, never run
/// by itself.
#[tauri::command]
pub async fn add_mod(hub: tauri::State<'_, Hub>, link: String) -> Result<ModInfo, String> {
    let repo = parse_repo(&link).ok_or("That is not a git repo link (github.com/owner/name, or another host's link).")?;
    let saved = hub.saved.lock().unwrap().clone();
    let dir = mod_dir(&saved, &repo);
    if !dir.join(".git").is_dir() {
        let _ = std::fs::create_dir_all(mods_dir(&saved));
        let url = url_for(&repo);
        let mut c = tools::git();
        c.args(["clone", "--depth", "1"]).arg(&url).arg(&dir);
        crate::hide_window(&mut c);
        let out = c.output().map_err(|e| format!("git could not start: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let err = err.lines().last().unwrap_or("git failed").trim().to_string();
            return Err(format!("could not download {repo}: {err}"));
        }
    }
    let name = repo.split('/').nth(1).unwrap_or(&repo).to_string();
    let entry = ModEntry { name, repo: repo.clone() };
    {
        let mut saved = hub.saved.lock().unwrap();
        saved.mods.retain(|m| m.repo != repo);
        saved.mods.push(entry.clone());
    }
    hub.persist();
    let saved = hub.saved.lock().unwrap().clone();
    mod_info_of(&saved, &entry)
}

#[tauri::command]
pub fn mod_info(hub: tauri::State<'_, Hub>, repo: String) -> Result<ModInfo, String> {
    let saved = hub.saved.lock().unwrap().clone();
    let entry = saved.mods.iter().find(|m| m.repo == repo).cloned().ok_or("that mod is not added")?;
    mod_info_of(&saved, &entry)
}

/// The mod's README, for reading in the window: these repos are wildly
/// different and the instructions are the only honest description of them.
#[tauri::command]
pub fn mod_readme(hub: tauri::State<'_, Hub>, repo: String) -> String {
    let saved = hub.saved.lock().unwrap().clone();
    let dir = mod_dir(&saved, &repo);
    for name in ["README.md", "README.pt-BR.md", "README.txt", "readme.md", "README"] {
        if let Ok(text) = std::fs::read_to_string(dir.join(name)) {
            return text.chars().take(20000).collect();
        }
    }
    "(this repo has no README)".into()
}

#[tauri::command]
pub fn remove_mod(hub: tauri::State<'_, Hub>, repo: String) -> Vec<ModEntry> {
    let mods = {
        let saved = hub.saved.lock().unwrap();
        let dir = mod_dir(&saved, &repo);
        if dir.exists() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        let mut s = hub.saved.lock().unwrap();
        s.mods.retain(|m| m.repo != repo);
        s.mods.clone()
    };
    hub.persist();
    mods
}

/// Runs one of a mod's steps, its console output going to the launcher's log.
/// This executes code from a repo the player added — the window asks first.
#[tauri::command]
pub fn run_mod_step(app: AppHandle, hub: tauri::State<'_, Hub>, repo: String, step: String) -> Result<(), String> {
    let saved = hub.saved.lock().unwrap().clone();
    let entry = saved.mods.iter().find(|m| m.repo == repo).cloned().ok_or("that mod is not added")?;
    let info = mod_info_of(&saved, &entry)?;
    let chosen = info.steps.into_iter().find(|s| s.id == step).ok_or("that step is gone")?;
    begin(&hub, format!("mod:{repo}"))?;
    let app2 = app.clone();
    std::thread::spawn(move || {
        let hub = app2.state::<Hub>();
        stage(&app2, &chosen.name);
        let _ = app2.emit("log", format!("== {} ({} )", chosen.name, entry.name));
        let _ = app2.emit("log", format!("   in {}", info.dir));
        let mut c = Proc::new("cmd");
        c.args(["/c", &chosen.cmd]);
        c.current_dir(&info.dir);
        c.env("VICKIHUB_GAME_DIR", &saved.game_dir);
        c.env("VICKIHUB_MOD_DIR", &info.dir);
        if let Some(ps) = clean_ps_module_path() {
            c.env("PSModulePath", ps);
        }
        let r = run_cmd(&app2, &mut c);
        end(&hub, &app2, &entry.repo, if r.is_ok() { "Step finished".into() } else { "Step failed".into() }, r);
    });
    Ok(())
}

// ------------------------------------------------------------- save files

#[derive(Serialize)]
pub struct Backup {
    pub path: String,
    /// Seconds since the epoch; the page formats it.
    pub at: u64,
    pub size: u64,
}

#[derive(Serialize)]
pub struct SavesInfo {
    pub profile: String,
    pub dir: String,
    pub size: u64,
    pub files: usize,
    /// Seconds since the epoch of the newest file in there (0 when empty).
    pub last_write: u64,
    pub backups: Vec<Backup>,
    /// Every profile folder that exists, and how much is in it.
    pub profiles: Vec<(String, u64)>,
    /// Builds with saves of their own.
    pub isolated: Vec<String>,
    /// Save folders left in the old per-build place, worth adopting.
    pub strays: Vec<(String, String, u64)>,
}

fn profile_name(saved: &Saved) -> String {
    let raw = saved.save_profile.trim();
    if raw.is_empty() {
        return "main".into();
    }
    let clean: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
        .take(40)
        .collect();
    let clean = clean.trim().to_string();
    if clean.is_empty() {
        "main".into()
    } else {
        clean
    }
}

fn saves_root(saved: &Saved) -> PathBuf {
    workspace_of(saved).join("saves")
}

fn backups_root(saved: &Saved) -> PathBuf {
    workspace_of(saved).join("saves-backups")
}

/// Where a build's saves go: the shared profile, unless this build is isolated.
fn data_dir(saved: &Saved, repo: &str) -> PathBuf {
    if saved.isolate_saves.iter().any(|r| r == repo) {
        workspace_of(saved).join("data").join(slug(repo))
    } else {
        saves_root(saved).join(profile_name(saved))
    }
}

/// Copies a save folder without its scratch space (`temp`, MBs of telemetry).
fn copy_saves(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let name = e.file_name();
        if name == "temp" {
            continue;
        }
        let path = e.path();
        let dest = to.join(&name);
        if path.is_dir() {
            copy_saves(&path, &dest)?;
        } else if e.metadata().map(|m| m.len() < 8 * 1024 * 1024).unwrap_or(false) {
            let _ = std::fs::copy(&path, &dest);
        }
    }
    Ok(())
}

fn dir_stats(dir: &Path) -> (u64, usize, u64) {
    fn walk(dir: &Path, size: &mut u64, files: &mut usize, newest: &mut u64) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                walk(&e.path(), size, files, newest);
            } else {
                *size += meta.len();
                *files += 1;
                if let Ok(t) = meta.modified() {
                    if let Ok(d) = t.duration_since(std::time::UNIX_EPOCH) {
                        *newest = (*newest).max(d.as_secs());
                    }
                }
            }
        }
    }
    let (mut size, mut files, mut newest) = (0u64, 0usize, 0u64);
    walk(dir, &mut size, &mut files, &mut newest);
    (size, files, newest)
}

/// Copies `data\<build>` into the shared profile when the profile is still
/// empty and that folder has something in it. Only then: once the player has
/// played under the profile, its contents win.
fn adopt_stray_saves(saved: &Saved, repo: &str) -> Option<PathBuf> {
    let dest = data_dir(saved, repo);
    if dest.ends_with(profile_name(saved)) == false && std::env::var_os("VICKIHUB_DEBUG").is_some() {
        return None;
    }
    let (_, have, _) = dir_stats(&dest);
    if have > 0 {
        return None;
    }
    let stray = workspace_of(saved).join("data").join(slug(repo));
    if !stray.is_dir() || stray == dest {
        return None;
    }
    let (_, count, _) = dir_stats(&stray);
    if count == 0 {
        return None;
    }
    copy_saves(&stray, &dest).ok()?;
    Some(stray)
}

/// Copies crash artefacts the title left in its temp folder into the
/// workspace, so they survive the next launch and can be attached to a report.
/// The title's own T: drive is `<data dir>\<title id>	emp`.
fn collect_crash_files(saved: &Saved, repo: &str, since: std::time::SystemTime) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let root = data_dir(saved, repo);
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            let interesting = name.ends_with(".dmp") || name.contains(".crash.log");
            // Written during this run, not before it: a dump from an earlier
            // crash sits in the same folder, and copying it again would report
            // today's crash with yesterday's evidence.
            let fresh = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(since).ok())
                .map(|d| d.as_secs() < 3600)
                .unwrap_or(false);
            if interesting && fresh {
                found.push(path);
            }
        }
    }
    if found.is_empty() {
        return found;
    }
    let base = workspace_of(saved).join("crashes").join(slug(repo));
    let dest_dir = base.join(epoch_now().to_string());
    let _ = std::fs::create_dir_all(&dest_dir);
    let mut kept = Vec::new();
    for from in found {
        let name = from.file_name().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("crash.bin"));
        let to = dest_dir.join(name);
        if std::fs::copy(&from, &to).is_ok() {
            kept.push(to);
        }
    }
    // Three crashes is plenty to keep: dumps are ~30 MB each.
    if let Ok(entries) = std::fs::read_dir(&base) {
        let mut dirs: Vec<(u64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let at = e.file_name().to_string_lossy().parse::<u64>().ok()?;
                Some((at, e.path()))
            })
            .collect();
        dirs.sort();
        while dirs.len() > 3 {
            let (_, oldest) = dirs.remove(0);
            let _ = std::fs::remove_dir_all(oldest);
        }
    }
    kept
}

fn epoch_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn saves_info(saved: &Saved) -> SavesInfo {
    let profile = profile_name(saved);
    let dir = saves_root(saved).join(&profile);
    let (size, files, last_write) = dir_stats(&dir);

    let mut backups = Vec::new();
    if let Ok(entries) = std::fs::read_dir(backups_root(saved).join(&profile)) {
        for e in entries.flatten() {
            let path = e.path();
            let at = path
                .file_name()
                .and_then(|n| n.to_string_lossy().parse::<u64>().ok())
                .unwrap_or(0);
            let (sz, _, _) = dir_stats(&path);
            backups.push(Backup { path: path.display().to_string(), at, size: sz });
        }
    }
    backups.sort_by(|a, b| b.at.cmp(&a.at));

    let mut profiles = Vec::new();
    if let Ok(entries) = std::fs::read_dir(saves_root(saved)) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                let (sz, _, _) = dir_stats(&e.path());
                profiles.push((e.file_name().to_string_lossy().to_string(), sz));
            }
        }
    }
    profiles.sort();

    // Save folders left in the old per-build place, which a shared profile does
    // not use: worth offering to adopt.
    let mut strays = Vec::new();
    if let Ok(entries) = std::fs::read_dir(workspace_of(saved).join("data")) {
        for e in entries.flatten() {
            let path = e.path();
            let label = e.file_name().to_string_lossy().to_string();
            if path.is_dir() && !label.is_empty() {
                let (sz, count, _) = dir_stats(&path);
                if count > 0 {
                    strays.push((label, path.display().to_string(), sz));
                }
            }
        }
    }
    strays.sort();

    SavesInfo {
        profile,
        dir: dir.display().to_string(),
        size,
        files,
        last_write,
        backups,
        profiles,
        isolated: saved.isolate_saves.clone(),
        strays,
    }
}

/// A snapshot before anything that could write the saves badly: every launch
/// and every update. Saves here are kilobytes, so keeping a dozen is nothing.
fn backup_saves(saved: &Saved, repo: &str) -> Option<PathBuf> {
    let from = data_dir(saved, repo);
    if !from.is_dir() {
        return None;
    }
    let (_, files, _) = dir_stats(&from);
    if files == 0 {
        return None;
    }
    let label = if saved.isolate_saves.iter().any(|r| r == repo) { slug(repo) } else { profile_name(saved) };
    let dest = backups_root(saved).join(&label).join(epoch_now().to_string());
    copy_saves(&from, &dest).ok()?;

    // Twelve snapshots is plenty; the oldest go first.
    if let Ok(entries) = std::fs::read_dir(backups_root(saved).join(&label)) {
        let mut dirs: Vec<(u64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let at = e.file_name().to_string_lossy().parse::<u64>().ok()?;
                Some((at, e.path()))
            })
            .collect();
        dirs.sort();
        while dirs.len() > 12 {
            let (_, oldest) = dirs.remove(0);
            let _ = std::fs::remove_dir_all(oldest);
        }
    }
    Some(dest)
}

#[tauri::command]
pub fn saves_info_cmd(hub: tauri::State<'_, Hub>) -> SavesInfo {
    let saved = hub.saved.lock().unwrap().clone();
    saves_info(&saved)
}

#[tauri::command]
pub fn set_save_profile(hub: tauri::State<'_, Hub>, profile: String) -> SavesInfo {
    {
        let mut saved = hub.saved.lock().unwrap();
        saved.save_profile = profile;
    }
    hub.persist();
    let saved = hub.saved.lock().unwrap().clone();
    saves_info(&saved)
}

#[tauri::command]
pub fn set_saves_isolated(hub: tauri::State<'_, Hub>, repo: String, on: bool) -> SavesInfo {
    {
        let mut saved = hub.saved.lock().unwrap();
        saved.isolate_saves.retain(|r| r != &repo);
        if on {
            saved.isolate_saves.push(repo);
        }
    }
    hub.persist();
    let saved = hub.saved.lock().unwrap().clone();
    saves_info(&saved)
}

#[tauri::command]
pub fn backup_saves_cmd(hub: tauri::State<'_, Hub>, repo: String) -> SavesInfo {
    let saved = hub.saved.lock().unwrap().clone();
    let _ = backup_saves(&saved, &repo);
    saves_info(&saved)
}

#[tauri::command]
pub fn restore_backup(hub: tauri::State<'_, Hub>, from: String) -> Result<SavesInfo, String> {
    let saved = hub.saved.lock().unwrap().clone();
    let src = PathBuf::from(&from);
    if !src.is_dir() {
        return Err(format!("{from} is not there any more"));
    }
    let dest = saves_root(&saved).join(profile_name(&saved));
    // Keep what is being replaced, so a mistaken restore is reversible too.
    if dest.is_dir() {
        let keep = backups_root(&saved).join(profile_name(&saved)).join(epoch_now().to_string());
        let _ = copy_saves(&dest, &keep);
        std::fs::remove_dir_all(&dest).map_err(|e| format!("could not clear the profile: {e}"))?;
    }
    copy_saves(&src, &dest).map_err(|e| format!("could not restore: {e}"))?;
    Ok(saves_info(&saved))
}

#[tauri::command]
pub fn delete_backup(hub: tauri::State<'_, Hub>, path: String) -> SavesInfo {
    let saved = hub.saved.lock().unwrap().clone();
    let _ = std::fs::remove_dir_all(PathBuf::from(path));
    saves_info(&saved)
}

/// Copies a build's own save folder into the shared profile: the "I already
/// played, do not make me start over" button.
#[tauri::command]
pub fn adopt_saves(hub: tauri::State<'_, Hub>, from: String) -> Result<SavesInfo, String> {
    let saved = hub.saved.lock().unwrap().clone();
    let src = PathBuf::from(&from);
    if !src.is_dir() {
        return Err(format!("{from} is not there any more"));
    }
    let dest = saves_root(&saved).join(profile_name(&saved));
    copy_saves(&src, &dest).map_err(|e| format!("could not copy those saves in: {e}"))?;
    Ok(saves_info(&saved))
}

/// Writes the session log to a file the player picks: these builds fail in
/// ways only their own output explains.
#[tauri::command]
pub async fn save_log(lines: Vec<String>) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = rfd::FileDialog::new()
            .set_title("Save the log")
            .set_file_name("vickihub-log.txt")
            .add_filter("Text", &["txt", "log"])
            .save_file()?;
        std::fs::write(&path, lines.join("

")).ok()?;
        Some(path.display().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
pub fn open_saves(hub: tauri::State<'_, Hub>) {
    let saved = hub.saved.lock().unwrap().clone();
    let dir = saves_root(&saved).join(profile_name(&saved));
    let _ = std::fs::create_dir_all(&dir);
    let _ = Proc::new("explorer").arg(dir).spawn();
}

// ----------------------------------------------------------------- the jobs

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Install,
    Play,
    Uninstall,
}

fn begin(hub: &Hub, repo: String) -> Result<(), String> {
    let mut busy = hub.busy.lock().unwrap();
    if busy.is_some() {
        return Err("Another job is running: let it finish (or close the game).".into());
    }
    *busy = Some(repo);
    Ok(())
}

fn end(hub: &Hub, app: &AppHandle, repo: &str, stage_text: String, result: Result<(), String>) {
    *hub.busy.lock().unwrap() = None;
    if let Err(e) = &result {
        emit_line(app, format!("ERROR: {e}"));
    }
    let _ = app.emit(
        "done",
        serde_json::json!({ "repo": repo, "stage": stage_text, "failed": result.is_err() }),
    );
}

/// Downloads `p` (or its newest version) and builds it, once.
fn do_install(app: &AppHandle, saved: &Saved, p: &Project) -> Result<(), String> {
    if let Some(exe) = &p.local_exe {
        return if Path::new(exe).is_file() {
            Ok(())
        } else {
            Err(format!("{exe} is not there any more."))
        };
    }
    let ws = workspace_of(saved);
    std::fs::create_dir_all(ws.join("repos")).map_err(|e| format!("cannot make {}: {e}", ws.display()))?;
    let dir = repo_dir(saved, &p.repo);
    let (source, mirror) = source_for(saved, &p.repo);
    let url = url_for(&source);
    let refspec = saved.branches.get(&p.repo).cloned().or_else(|| p.branch.clone()).unwrap_or_else(|| "HEAD".into());
    if let Some(m) = &mirror {
        emit_line(app, format!("{0} is gone from GitHub: using the mirror {m}", p.repo));
        stage(app, &format!("Downloading the mirror {m}"));
    }

    if dir.join(".git").is_dir() {
        stage(app, "Downloading the new version");
        run_cmd(app, tools::git().args(["fetch", "--depth", "1", "origin", &refspec]).current_dir(&dir))?;
        run_cmd(app, tools::git().args(["reset", "--hard", "FETCH_HEAD"]).current_dir(&dir))?;
    } else if dir.is_dir() && std::fs::read_dir(&dir).map(|mut d| d.next().is_some()).unwrap_or(false) {
        // Source already sitting there without a checkout - an unpacked release
        // or a hand-copied tree. Adopt it into a repo rather than refuse to
        // clone into a folder that is not empty.
        stage(app, "Adopting the source already on this PC");
        run_cmd(app, tools::git().args(["init"]).current_dir(&dir))?;
        let mut add = tools::git();
        add.args(["remote", "add", "origin", &url]).current_dir(&dir);
        let _ = run_cmd(app, &mut add);
        let mut set = tools::git();
        set.args(["remote", "set-url", "origin", &url]).current_dir(&dir);
        run_cmd(app, &mut set)?;
        run_cmd(app, tools::git().args(["fetch", "--depth", "1", "origin", &refspec]).current_dir(&dir))?;
        run_cmd(app, tools::git().args(["reset", "--hard", "FETCH_HEAD"]).current_dir(&dir))?;
    } else {
        stage(app, "Downloading the project");
        let mut c = tools::git();
        c.args(["clone", "--depth", "1"]);
        let branch = saved.branches.get(&p.repo).cloned().or_else(|| p.branch.clone());
        if let Some(b) = &branch {
            c.args(["--branch", b]);
        }
        c.arg(&url).arg(&dir);
        run_cmd(app, &mut c)?;
    }
    if let Some(kept) = backup_saves(saved, &p.repo) {
        emit_line(app, format!("saves backed up to {} before the new build", kept.display()));
    }

    // A project that describes how it builds is built that way. Everything below
    // this point assumes the plain VIctory shape (a `victory` binary at the root
    // of a cargo workspace), which is not every project.
    if let Some((manifest, from)) = manifest_for(saved, &p.repo) {
        if !manifest.build.steps.is_empty() {
            emit_line(app, format!("building by its own recipe ({from})"));
            for step in &manifest.build.steps {
                if let Some(skip) = &step.skip_if {
                    let marker = dir.join(skip.trim_start_matches(std::path::is_separator));
                    if marker.exists() {
                        emit_line(app, format!("skipping \"{}\" ({} is there)", step.name, skip));
                        continue;
                    }
                }
                stage(app, &step.name);
                emit_line(app, format!("$ {}", step.run));
                let mut c = Proc::new("cmd");
                c.args(["/c", &step.run]);
                c.current_dir(match &step.cwd {
                    Some(sub) => dir.join(sub.trim_start_matches(std::path::is_separator)),
                    None => dir.clone(),
                });
                c.env("VICKIHUB_GAME_DIR", &saved.game_dir);
                c.env("VICKIHUB_REPO_DIR", &dir);
                if let Some(ps) = clean_ps_module_path() {
                    c.env("PSModulePath", ps);
                }
                match run_cmd(app, &mut c) {
                    Ok(()) => emit_line(app, format!("   {} finished", step.name)),
                    Err(e) if step.optional => {
                        emit_line(app, format!("   {} failed, carrying on: {e}", step.name));
                    }
                    Err(e) => return Err(e),
                }
            }
            let mut c = tools::git();
            c.args(["rev-parse", "HEAD"]).current_dir(&dir);
            crate::hide_window(&mut c);
            if let Ok(out) = c.output() {
                let commit = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let file = built_file(saved, &p.repo);
                if let Some(parent) = file.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&file, &commit);
                if !commit.is_empty() {
                    emit_line(app, format!("built from {}", &commit[..commit.len().min(12)]));
                }
            }
            return Ok(());
        }
    }

    stage(app, "Building (the first time takes several minutes)");
    let target = target_dir(saved, &p.repo);
    let profile = detect_build_profile(&dir);

    // Keep the exe in place before it is replaced: an update that turns out
    // worse than the build it replaced is one click away from being undone.
    let current = built_exe(saved, &p.repo);
    if current.is_file() {
        if let Ok(prev) = std::fs::read_to_string(built_file(saved, &p.repo)) {
            let commit: String = prev.trim().chars().take(12).collect();
            if !commit.is_empty() {
                let keep = keep_dir(saved, &p.repo);
                let dest = keep.join(format!("victory-{commit}.exe"));
                if !dest.exists() {
                    let _ = std::fs::create_dir_all(&keep);
                    if std::fs::copy(&current, &dest).is_ok() {
                        emit_line(app, format!("kept the build now in place as {}", dest.display()));
                    }
                    // Four keeps is plenty: older ones go, oldest first.
                    if let Ok(entries) = std::fs::read_dir(&keep) {
                        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
                        paths.sort_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
                        while paths.len() > 4 {
                            if let Some(oldest) = paths.first().cloned() {
                                let _ = std::fs::remove_file(&oldest);
                                paths.remove(0);
                            }
                        }
                    }
                }
            }
        }
    }

    let mut c = tools::cargo();
    c.args(["build", "--profile", profile, "-p", "victory", "--target-dir"]);
    c.arg(&target);
    if dir.join("Cargo.lock").is_file() {
        c.arg("--locked");
    }
    c.current_dir(&dir);
    run_cmd(app, &mut c)?;
    let exe = built_exe(saved, &p.repo);
    if !exe.is_file() {
        return Err(format!("the build made no {}", exe.display()));
    }
    let mut c = tools::git();
    c.args(["rev-parse", "HEAD"]).current_dir(&dir);
    crate::hide_window(&mut c);
    if let Ok(out) = c.output() {
        let _ = std::fs::write(built_file(saved, &p.repo), String::from_utf8_lossy(&out.stdout).trim());
    }
    Ok(())
}

/// Deletes `p`'s download and build (and its shader cache); its saves stay.
fn do_uninstall(app: &AppHandle, saved: &Saved, p: &Project) -> Result<(), String> {
    if p.local_exe.is_some() {
        return Err("this build was not installed by VickiHub".into());
    }
    stage(app, "Uninstalling");
    let ws = workspace_of(saved);
    for dir in [
        repo_dir(saved, &p.repo),
        target_dir(saved, &p.repo),
        ws.join("cache").join(slug(&p.repo)),
    ] {
        if dir.exists() {
            emit_line(app, format!("removing {}", dir.display()));
            std::fs::remove_dir_all(&dir).map_err(|e| format!("could not remove {}: {e}", dir.display()))?;
        }
    }
    Ok(())
}

/// Starts the installed build of `p`.
fn do_play(app: &AppHandle, saved: &Saved, p: &Project) -> Result<(), String> {
    let exe = match resolve_exe(saved, p) {
        Some(f) => f.path,
        None => return Err("this project is not installed yet: press Install".into()),
    };
    if saved.game_dir.trim().is_empty() {
        return Err("choose the folder with your game files first".into());
    }
    stage(app, "Playing");
    let started = std::time::SystemTime::now();
    let ws = workspace_of(saved);
    let manifest = manifest_for(saved, &p.repo);
    let game_exe = PathBuf::from(&saved.game_dir).join(EXE_NAME);
    let vars: Vec<(&str, String)> = vec![
        ("GAME_EXE", game_exe.display().to_string()),
        ("GAME_DIR", saved.game_dir.clone()),
        ("REPO_DIR", repo_dir(saved, &p.repo).display().to_string()),
        ("CACHE_DIR", ws.join("cache").join(slug(&p.repo)).display().to_string()),
        ("DATA_DIR", data_dir(saved, &p.repo).display().to_string()),
        ("CONSOLE", if saved.series_s { "series-s" } else { "series-x" }.to_string()),
    ];

    // One-time steps a recipe asks for before the first run (a shader precompile).
    if let Some((m, _)) = &manifest {
        for step in &m.runtime.setup {
            let marker = target_dir(saved, &p.repo).join(format!(".setup-{}", step.name.replace([' ', '/'], "_")));
            if marker.exists() {
                continue;
            }
            stage(app, &step.name);
            let mut c = Proc::new("cmd");
            c.args(["/c", &expand(&step.run, &vars)]);
            c.current_dir(&repo_dir(saved, &p.repo));
            c.env("VICKIHUB_GAME_DIR", &saved.game_dir);
            run_cmd(app, &mut c)?;
            let _ = std::fs::create_dir_all(marker.parent().unwrap_or(&workspace_of(saved)));
            let _ = std::fs::write(&marker, "done");
        }
    }

    let mut c = Proc::new(&exe);
    match manifest.as_ref().map(|(m, _)| &m.runtime) {
        Some(rt) if !rt.args.is_empty() => {
            for a in &rt.args {
                c.arg(expand(a, &vars));
            }
        }
        _ => {
            c.arg("run").arg(&game_exe).arg("--execute");
        }
    }
    for (k, v) in detect_launch_env(&repo_dir(saved, &p.repo)) {
        c.env(k, v);
    }
    if let Some((m, _)) = &manifest {
        for (k, v) in &m.runtime.env {
            c.env(k, expand(v, &vars));
        }
    }
    // The console profile and render scale are ours to set only when the recipe
    // does not already say how it wants to be started.
    let recipe_has_args = manifest.as_ref().map(|(m, _)| !m.runtime.args.is_empty()).unwrap_or(false);
    if saved.series_s && !recipe_has_args {
        c.args(["--console", "series-s"]);
        if saved.own_upscaler {
            c.env("VICTORY_OWN_UPSCALER", "1");
        } else {
            emit_line(app, "own upscaler off for this run".to_string());
        }
        c.env("VICTORY_RENDER_SCALE", format!("{:.2}", saved.render_scale));
    }
    let data = data_dir(saved, &p.repo);
    let cache = ws.join("cache").join(slug(&p.repo));
    // A build that played before save profiles existed keeps its progress in
    // `data\<build>`; take it in on the first launch rather than making the
    // player press Adopt to carry on where they were.
    if let Some(from) = adopt_stray_saves(saved, &p.repo) {
        let _ = app.emit(
            "log",
            format!("took the saves from {} into {}", from.display(), data.display()),
        );
    }
    if let Some(kept) = backup_saves(saved, &p.repo) {
        emit_line(app, format!("saves backed up to {}", kept.display()));
    }
    let _ = std::fs::create_dir_all(&data);
    let _ = std::fs::create_dir_all(&cache);
    c.env("VICTORY_DATA_DIR", &data);
    c.env("VICTORY_CACHE_DIR", &cache);
    let pad = press_file(saved, &p.repo);
    if let Some(dir) = pad.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&pad, "");
    c.env("VICTORY_PRESS_FILE", &pad);
    if saved.auto_input {
        c.env("VICTORY_AUTO_INPUT", "1");
        emit_line(app, "auto input: A every 2s for the first two minutes".to_string());
    }
    emit_line(app, format!("pad file: {}", pad.display()));
    let mut extra = saved.extra_env.clone();
    if saved.fix_8gb {
        extra.push_str("\nVICTORY_TEXTURE_DROP_MIPS=2\nVICTORY_NULL_COLOR=grey");
    }
    if saved.bright_shadows {
        extra.push_str("\nVICTORY_AMBIENT=0.6");
    }
    for line in extra.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            if k.starts_with("VICTORY_") {
                c.env(k, v.trim());
            }
        }
    }
    let fullscreen = saved.fullscreen;

    // What is left before the title starts. These builds ask for 30-46 GB of
    // commit; a machine that cannot offer it will thrash and then freeze, and a
    // number in the log is the cheapest warning there is.
    let mem = memory_now();
    if mem.total_commit > 0 {
        let gb = |b: u64| b as f64 / 1024.0 / 1024.0 / 1024.0;
        emit_line(
            app,
            format!(
                "memory before the run: {:.1} GB of {:.1} GB commit free, {:.1} GB of {:.1} GB RAM free (these builds ask for 30-46 GB of commit)",
                gb(mem.avail_commit),
                gb(mem.total_commit),
                gb(mem.avail_phys),
                gb(mem.total_phys)
            ),
        );
        if mem.avail_commit < 32 * 1024 * 1024 * 1024 {
            emit_line(
                app,
                "this machine has less commit than the build usually wants; expect swapping, and consider the 8 GB graphics switches".to_string(),
            );
        }
    }

    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let killed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (stop_flag, killed_flag) = (stop.clone(), killed.clone());
    let guard_on = saved.memory_guard;
    let app_for_guard = app.clone();
    let session = Arc::new(Mutex::new(Session::default()));
    let code = run_cmd_code(
        app,
        &mut c,
        move |pid| {
            if fullscreen {
                crate::fullscreen::keep_borderless(pid);
            }
            if guard_on {
                guard_memory(app_for_guard, pid, stop_flag, killed_flag);
            }
        },
        Some(session.clone()),
    )?;
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let was_guarded = killed.load(std::sync::atomic::Ordering::Relaxed);

    let (summary, memory) = {
        let s = session.lock().unwrap();
        (s.summary(), s.memory)
    };
    let (fps, ms, worst) = match summary {
        Some((f, m, w)) => (Some(f), Some(m), Some(w)),
        None => (None, None, None),
    };
    {
        let hub = app.state::<Hub>();
        hub.note_session(&p.repo, fps, ms, worst, code);
    }
    let _ = app.emit(
        "played",
        serde_json::json!({
            "repo": p.repo,
            "fps": fps,
            "ms": ms,
            "worst": worst,
            "exit": code,
            "samples": session.lock().unwrap().samples.len(),
        }),
    );
    if was_guarded {
        emit_line(
            app,
            "the title was stopped on purpose: Windows was about to run out of commit and freeze".to_string(),
        );
        return Err("stopped to keep Windows alive — the machine was out of memory (see the log for the figures)".into());
    }
    if code != 0 {
        let why = classify_exit(code);
        emit_line(app, format!("the title stopped: {why}"));
        let kept = collect_crash_files(saved, &p.repo, started);
        if kept.is_empty() {
            emit_line(app, "no crash dump was written".to_string());
        } else {
            for f in &kept {
                emit_line(app, format!("crash file kept: {}", f.display()));
            }
        }
        if let Some((load, free)) = memory {
            if load >= 80.0 || free < 2048.0 {
                emit_line(
                    app,
                    format!(
                        "the title reported {load:.0}% memory load with {free:.0} MB free - these builds expect far more than this machine has, which is a common reason to stop like this"
                    ),
                );
            }
        }
        return Err(format!("{why}"));
    }
    Ok(())
}


fn start(app: AppHandle, project: Project, kind: Kind) -> Result<(), String> {
    {
        let hub = app.state::<Hub>();
        begin(&hub, project.repo.clone())?;
    }
    let updating = kind == Kind::Install && {
        let hub = app.state::<Hub>();
        let saved = hub.saved.lock().unwrap().clone();
        built_exe(&saved, &project.repo).is_file()
    };
    let app2 = app.clone();
    std::thread::spawn(move || {
        let hub = app2.state::<Hub>();
        let saved = hub.saved.lock().unwrap().clone();
        stage(&app2, "Starting");
        let r = match kind {
            Kind::Install => do_install(&app2, &saved, &project),
            Kind::Play => do_play(&app2, &saved, &project),
            Kind::Uninstall => do_uninstall(&app2, &saved, &project),
        };
        let stage_text = match (&r, kind) {
            (Ok(()), Kind::Install) if updating => "Updated: ready to play",
            (Ok(()), Kind::Install) => "Installed: ready to play",
            (Ok(()), Kind::Play) => "Game closed",
            (Ok(()), Kind::Uninstall) => "Uninstalled",
            (Err(_), Kind::Install) if updating => "Update failed: the old version is still installed",
            (Err(_), Kind::Install) => "Install failed",
            (Err(_), _) => "Failed",
        };
        if kind != Kind::Play && r.is_ok() {
            // Ask the disk what happened: "built" was a guess, and a project
            // built by its own recipe is not the same thing (nor is one that was
            // never compiled at all).
            if kind == Kind::Uninstall {
                hub.remember(&project.repo, RepoState::default());
            } else {
                let st = repo_state(&saved, &project);
                hub.remember(&project.repo, st);
            }
        }
        end(&hub, &app2, &project.repo, stage_text.to_string(), r);
    });
    Ok(())
}

// ------------------------------------------------------- talking to the page

/// One line of job output: to the window, and to the session log on disk.
pub fn emit_line(app: &AppHandle, line: String) {
    if let Some(hub) = app.try_state::<Hub>() {
        use std::io::Write;
        if let Some(f) = hub.log_file().as_mut() {
            let _ = writeln!(f, "{line}");
        }
    }
    let _ = app.emit("log", line);
}

fn stage(app: &AppHandle, text: &str) {
    emit_line(app, format!("== {text}"));
    let _ = app.emit("stage", text.to_string());
}

/// What has landed upstream since this build: the commits, newest first.
///
/// "A newer version is online" is not enough in a scene where a fork pushes 300
/// files in an afternoon and one of the commits changes whether the title can
/// accept keyboard input at all. Fetching is deliberate - this only runs when the
/// player asks - and the checkout is otherwise left alone.
#[tauri::command]
pub fn update_notes(hub: tauri::State<'_, Hub>, project: Project) -> Result<Vec<String>, String> {
    let saved = hub.saved.lock().unwrap().clone();
    let dir = repo_dir(&saved, &project.repo);
    if !dir.join(".git").is_dir() {
        return Err("this project has no checkout to compare against".into());
    }
    let built = std::fs::read_to_string(built_file(&saved, &project.repo))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let branch = saved
        .branches
        .get(&project.repo)
        .cloned()
        .or_else(|| project.branch.clone())
        .unwrap_or_else(|| "HEAD".into());

    let mut fetch = tools::git();
    fetch.args(["fetch", "--depth", "40", "--quiet", "origin", &branch]).current_dir(&dir);
    crate::hide_window(&mut fetch);
    let out = fetch.output().map_err(|e| format!("git could not start: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("could not reach GitHub: {}", err.lines().last().unwrap_or("unknown error")));
    }

    let mut log = tools::git();
    let range = if built.is_empty() { "FETCH_HEAD".to_string() } else { format!("{built}..FETCH_HEAD") };
    log.args(["log", "--format=%h %s", "--no-decorate", &range]).current_dir(&dir);
    crate::hide_window(&mut log);
    let out = log.output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let notes: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(12)
        .map(str::to_string)
        .collect();
    if notes.is_empty() {
        return Err("nothing new in that branch".into());
    }
    // How much code it is, which says whether to expect a rebuild to matter.
    let mut stat = tools::git();
    stat.args(["diff", "--shortstat", &range]).current_dir(&dir);
    crate::hide_window(&mut stat);
    if let Ok(o) = stat.output() {
        let line = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if !line.is_empty() {
            let mut out = notes.clone();
            out.push(format!("({line})"));
            return Ok(out);
        }
    }
    Ok(notes)
}

/// The frame reports a build prints while it runs: "1.3 fps, 786.4 ms/frame".
/// Averaged over a session, this is the honest answer to "which build should I
/// use", which no project's advertised number can be.
#[derive(Default, Clone)]
pub struct Session {
    pub samples: Vec<(f64, f64)>,
    /// What the title reported about memory, if it said (its crash handler logs
    /// it): (load percent, free MB).
    pub memory: Option<(f64, f64)>,
}

impl Session {
    fn watch(&mut self, line: &str) {
        if let Some((fps, ms)) = parse_frame_report(line) {
            self.samples.push((fps, ms));
        }
        if let Some((key, value)) = backtick_pair(line) {
            match key.as_str() {
                "memory.load_percent" => {
                    if let Ok(pct) = value.parse::<f64>() {
                        let free = self.memory.map(|m| m.1).unwrap_or(0.0);
                        self.memory = Some((pct, free));
                    }
                }
                "system.memory.free" => {
                    if let Ok(kb) = value.parse::<f64>() {
                        let load = self.memory.map(|m| m.0).unwrap_or(0.0);
                        self.memory = Some((load, kb / 1024.0));
                    }
                }
                _ => {}
            }
        }
    }

    /// The median report of the session and its worst, in that order.
    ///
    /// The median rather than the mean: a session spends its first minutes in
    /// menus at the frame cap, and averaging that in would make every build look
    /// fine. The worst is reported because it is what a player actually feels.
    pub fn summary(&self) -> Option<(f64, f64, f64)> {
        if self.samples.is_empty() {
            return None;
        }
        let mut fps: Vec<f64> = self.samples.iter().map(|s| s.0).collect();
        fps.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = fps.len();
        // An even count takes the mean of the two middles; the frame time is
        // then the reciprocal, so the two numbers always describe one frame.
        let median = if n % 2 == 1 { fps[n / 2] } else { (fps[n / 2 - 1] + fps[n / 2]) / 2.0 };
        let worst = fps[0];
        let ms = if median > 0.0 { 1000.0 / median } else { 0.0 };
        Some((median, ms, worst))
    }
}

/// What the machine can still give, in bytes of commit and of RAM.
#[derive(Clone, Copy, Default)]
pub struct Memory {
    pub total_commit: u64,
    pub avail_commit: u64,
    pub total_phys: u64,
    pub avail_phys: u64,
}

#[cfg(windows)]
pub fn memory_now() -> Memory {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut s = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: a correctly sized struct with the length it expects.
    if unsafe { GlobalMemoryStatusEx(&mut s) } == 0 {
        return Memory::default();
    }
    Memory {
        total_commit: s.ullTotalPageFile,
        avail_commit: s.ullAvailPageFile,
        total_phys: s.ullTotalPhys,
        avail_phys: s.ullAvailPhys,
    }
}

#[cfg(not(windows))]
pub fn memory_now() -> Memory {
    Memory::default()
}

/// The point at which Windows itself starts to seize up: commit nearly gone, or
/// no physical memory left at all while the pagefile thrashes.
///
/// These titles ask for 30-46 GB of private memory. On a 16 GB machine with a
/// ~23 GB pagefile the commit limit is around 39 GB, and once it is reached the
/// whole desktop stops responding — not just the game. Killing the game at this
/// line costs a run; not killing it costs the session and a hard power cycle.
pub fn memory_critical(m: Memory) -> Option<String> {
    const LOW_COMMIT: u64 = 1_500 * 1024 * 1024;
    const LOW_PHYS: u64 = 250 * 1024 * 1024;
    if m.total_commit == 0 {
        return None;
    }
    let gb = |b: u64| b as f64 / 1024.0 / 1024.0 / 1024.0;
    if m.avail_commit < LOW_COMMIT {
        return Some(format!(
            "commit almost gone: {:.1} GB of {:.1} GB left, of {:.1} GB in all",
            gb(m.avail_commit),
            gb(m.avail_phys),
            gb(m.total_commit)
        ));
    }
    if m.avail_phys < LOW_PHYS && m.avail_commit < 4 * 1024 * 1024 * 1024 {
        return Some(format!(
            "physical memory exhausted ({:.0} MB free) with commit down to {:.1} GB",
            m.avail_phys as f64 / 1024.0 / 1024.0,
            gb(m.avail_commit)
        ));
    }
    None
}

/// Windows exception codes, said in words. A launcher that reports
/// "-1073741819" has told the player nothing.
pub fn classify_exit(code: i32) -> String {
    let name = match code as u32 {
        0xC000_0005 => "access violation — the title wrote somewhere it should not",
        0xC000_001D => "illegal instruction",
        0xC000_008C => "array bounds exceeded",
        0xC000_0094 => "integer divide by zero",
        0xC000_00FD => "stack overflow",
        0xC000_0135 => "a DLL was not found",
        0xC000_0139 => "a DLL entry point was not found",
        0xC000_0374 => "heap corruption",
        0xC000_0409 => "the process was terminated (fail fast)",
        0xC000_0420 => "the process could not be created",
        0xC000_0602 => "fail fast exception",
        0x8000_0003 => "a breakpoint was hit",
        0xC000_041D => "out of memory — the allocation the title asked for was refused",
        _ => {
            if code == 0 {
                return "finished".into();
            }
            return format!("exited with code {code}");
        }
    };
    format!("{name} (0x{:08X})", code as u32)
}

/// `… parameter `memory.load_percent`, value: `88`` → ("memory.load_percent", "88")
fn backtick_pair(line: &str) -> Option<(String, String)> {
    // "… parameter `memory.load_percent`, value: `88`"
    //   [0] before   [1] key              [2] ", value: "   [3] value
    let parts: Vec<&str> = line.split('`').collect();
    if parts.len() < 4 {
        return None;
    }
    Some((parts[1].to_string(), parts[3].to_string()))
}

/// `… 1.3 fps, 786.4 ms/frame …` → (1.3, 786.4)
pub fn parse_frame_report(line: &str) -> Option<(f64, f64)> {
    let at = line.find(" fps, ")?;
    let before = &line[..at];
    let start = before
        .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map(|i| i + 1)
        .unwrap_or(0);
    let fps: f64 = before[start..].trim().parse().ok()?;
    let rest = &line[at + " fps, ".len()..];
    let end = rest.find(" ms/frame")?;
    let ms: f64 = rest[..end].trim().parse().ok()?;
    (fps >= 0.0 && ms >= 0.0).then_some((fps, ms))
}

/// tracing writes ANSI colour codes; a log panel is not a terminal.
fn strip_ansi(s: &str) -> String {
    const ESC: char = '\x1b';
    if !s.contains(ESC) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ESC && chars.peek() == Some(&'[') {
            chars.next();
            for n in chars.by_ref() {
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// Watches the machine while a title runs and stops it at the edge, so that the
/// failure is "the game closed" instead of "the desktop stopped responding and I
/// held the power button".
#[cfg(windows)]
fn guard_memory(app: AppHandle, pid: u32, stop: Arc<std::sync::atomic::AtomicBool>, killed: Arc<std::sync::atomic::AtomicBool>) {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if let Some(why) = memory_critical(memory_now()) {
                emit_line(&app, format!("stopping the title before Windows does: {why}"));
                // SAFETY: opening and terminating a process we started.
                unsafe {
                    let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
                    if !h.is_null() {
                        TerminateProcess(h, 1);
                        windows_sys::Win32::Foundation::CloseHandle(h);
                    }
                }
                killed.store(true, Ordering::Relaxed);
                stop.store(true, Ordering::Relaxed);
                return;
            }
        }
    });
}

#[cfg(not(windows))]
fn guard_memory(_: AppHandle, _: u32, _: Arc<std::sync::atomic::AtomicBool>, _: Arc<std::sync::atomic::AtomicBool>) {}

/// Runs `c`, its output lines to the page's log.
fn run_cmd(app: &AppHandle, c: &mut Proc) -> Result<(), String> {
    run_cmd_with(app, c, |_| {})
}

fn run_cmd_with(app: &AppHandle, c: &mut Proc, spawned: impl FnOnce(u32)) -> Result<(), String> {
    let code = run_cmd_code(app, c, spawned, None)?;
    if code == 0 {
        Ok(())
    } else {
        Err(format!("{:?} ended with exit code {code}", c.get_program()))
    }
}

/// [`run_cmd_with`], giving the exit code back instead of turning a non-zero
/// one into an error (a game that crashed is a result, not a failure), and
/// feeding every line to `session` when one is given.
fn run_cmd_code(app: &AppHandle, c: &mut Proc, spawned: impl FnOnce(u32), session: Option<Arc<Mutex<Session>>>) -> Result<i32, String> {
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::hide_window(c);
    let mut child = c.spawn().map_err(|e| format!("could not start {:?}: {e}", c.get_program()))?;
    spawned(child.id());
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let pipe = |r: Box<dyn std::io::Read + Send>| {
        let app = app.clone();
        let session = session.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(r).lines().map_while(Result::ok) {
                let clean = strip_ansi(&line);
                if let Some(s) = &session {
                    s.lock().unwrap().watch(&clean);
                }
                let _ = app.emit("log", clean);
            }
        })
    };
    let a = out.map(|o| pipe(Box::new(o)));
    let b = err.map(|e| pipe(Box::new(e)));
    let status = child.wait().map_err(|e| e.to_string())?;
    for t in [a, b].into_iter().flatten() {
        let _ = t.join();
    }
    Ok(status.code().unwrap_or(-1))
}

#[cfg(test)]
mod tests {
    use super::{parse_frame_report, Session};

    #[test]
    fn reads_a_frame_report_out_of_a_log_line() {
        let line = "2026-11-26T08:22:16.319094Z  INFO victory_gpu::host: 1.3 fps, 786.4 ms/frame (636.0 preparing: copies 295.1 ms 101.4 MB, textures 9.6 ms 61.8 MB; 86.6 on the GPU)";
        assert_eq!(parse_frame_report(line), Some((1.3, 786.4)));
    }

    #[test]
    fn reads_a_whole_number_report() {
        assert_eq!(
            parse_frame_report("INFO title: 30 fps, 33.3 ms/frame"),
            Some((30.0, 33.3))
        );
    }

    #[test]
    fn ignores_lines_that_are_not_reports() {
        assert_eq!(parse_frame_report("INFO victory_gpu::pipeline: shader translated stage=0"), None);
        assert_eq!(parse_frame_report(""), None);
        assert_eq!(parse_frame_report("1.3 fps but no frame time"), None);
    }

    #[test]
    fn a_session_averages_what_it_saw() {
        let mut s = Session::default();
        s.watch("x 10.0 fps, 100.0 ms/frame y");
        s.watch("x 20.0 fps, 50.0 ms/frame y");
        let (fps, ms, worst) = s.summary().unwrap();
        assert!((fps - 15.0).abs() < 1e-9, "median of 10 and 20 is 15, got {fps}");
        assert!((ms - 1000.0 / 15.0).abs() < 1e-9, "the frame time must belong to the median fps, got {ms}");
        assert!((worst - 10.0).abs() < 1e-9);
        assert!(Session::default().summary().is_none());
    }
}

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod manifest_tests;
