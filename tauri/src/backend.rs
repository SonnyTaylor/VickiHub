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
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

use crate::tools;

pub const PORTWATCH: &str = "https://portwatch-vi.xyz/data/tracker.json";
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
}

/// A project's install on this PC and the newest version online.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct RepoState {
    pub installed: bool,
    /// The commit the installed build was made from.
    pub built: Option<String>,
    /// The newest commit online (`None` while unknown or unreachable).
    pub remote: Option<String>,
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
}

/// Everything the commands share.
#[derive(Default)]
pub struct Hub {
    pub saved: Mutex<Saved>,
    /// What is known about each project's install, by repo.
    pub repos: Mutex<HashMap<String, RepoState>>,
    /// The repo of the job running now, if any.
    pub busy: Mutex<Option<String>>,
}

impl Hub {
    /// Reads the settings from `%LOCALAPPDATA%\VickiHub\settings.json`.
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
        Hub { saved: Mutex::new(saved), ..Default::default() }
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
}

/// The launcher's own folder, where its settings live.
fn own_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("VickiHub")
}

fn settings_file() -> PathBuf {
    own_dir().join("settings.json")
}

/// `%LOCALAPPDATA%\VickiHub`, or a Mandyhub folder left by the launcher this
/// one is forked from — adopted as it is, under its own name: its repos,
/// builds and shader caches are gigabytes nobody wants to fetch twice.
fn workspace_of(saved: &Saved) -> PathBuf {
    if !saved.install_dir.trim().is_empty() {
        return PathBuf::from(saved.install_dir.trim());
    }
    let own = own_dir();
    if own.exists() {
        return own;
    }
    let forked = own_dir().with_file_name("Mandyhub");
    if forked.is_dir() {
        return forked;
    }
    own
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
fn remote_head(p: &Project) -> Option<String> {
    let url = format!("https://github.com/{}.git", p.repo);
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
    if let Some(exe) = &p.local_exe {
        return RepoState { installed: Path::new(exe).is_file(), built: Some("local".into()), remote: None };
    }
    RepoState {
        installed: built_exe(saved, &p.repo).is_file(),
        built: std::fs::read_to_string(built_file(saved, &p.repo)).ok().map(|s| s.trim().to_string()),
        remote: remote_head(p),
    }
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

/// `owner/name` from a GitHub link or `owner/name` itself.
fn parse_repo(link: &str) -> Option<String> {
    let s = link.trim().trim_end_matches('/').trim_end_matches(".git");
    let s = s
        .strip_prefix("https://github.com/")
        .or_else(|| s.strip_prefix("http://github.com/"))
        .or_else(|| s.strip_prefix("github.com/"))
        .unwrap_or(s);
    let mut parts = s.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let ok = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (ok(owner) && ok(name)).then(|| format!("{owner}/{name}"))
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
            let repo = e["repo"].as_str()?.to_string();
            parse_repo(&repo)?;
            if names_the_game(&repo) || names_the_game(e["name"].as_str().unwrap_or("")) {
                return None;
            }
            if e["stats"]["missing"].as_bool() == Some(true) || e["stats"]["archived"].as_bool() == Some(true) {
                return None;
            }
            Some(Project {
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
                repo,
            })
        })
        .collect();
    let score = |p: &Project| p.render.unwrap_or(0.0) * 10.0 + p.fps.unwrap_or(0.0) + if p.verified { 5.0 } else { 0.0 };
    out.sort_by(|a, b| score(b).total_cmp(&score(a)));
    Ok(out)
}

// ------------------------------------------------------------------ commands

#[tauri::command]
pub fn bootstrap(hub: tauri::State<'_, Hub>) -> Bootstrap {
    let saved = hub.saved.lock().unwrap().clone();
    let t = tools::detect();
    Bootstrap {
        workspace: workspace_of(&saved).display().to_string(),
        tools: ToolsInfo { ready: t.ready(), missing: t.missing().iter().map(|s| s.to_string()).collect() },
        saved,
    }
}

#[tauri::command]
pub async fn fetch_projects() -> Result<Vec<Project>, String> {
    tauri::async_runtime::spawn_blocking(fetch_portwatch).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn add_custom(hub: tauri::State<'_, Hub>, link: String) -> Result<Project, String> {
    let repo = parse_repo(&link).ok_or("That is not a GitHub repo link (github.com/owner/name).")?;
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
    hub.repos.lock().unwrap().insert(project.repo.clone(), st.clone());
    st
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
        let _ = app.emit("log", format!("ERROR: {e}"));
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
    let url = format!("https://github.com/{}.git", p.repo);
    if dir.join(".git").is_dir() {
        stage(app, "Downloading the new version");
        let refspec = p.branch.clone().unwrap_or_else(|| "HEAD".into());
        run_cmd(app, tools::git().args(["fetch", "--depth", "1", "origin", &refspec]).current_dir(&dir))?;
        run_cmd(app, tools::git().args(["reset", "--hard", "FETCH_HEAD"]).current_dir(&dir))?;
    } else {
        stage(app, "Downloading the project");
        let mut c = tools::git();
        c.args(["clone", "--depth", "1"]);
        if let Some(b) = &p.branch {
            c.args(["--branch", b]);
        }
        c.arg(&url).arg(&dir);
        run_cmd(app, &mut c)?;
    }
    stage(app, "Building (the first time takes several minutes)");
    let target = target_dir(saved, &p.repo);
    let profile = detect_build_profile(&dir);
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
            let _ = app.emit("log", format!("removing {}", dir.display()));
            std::fs::remove_dir_all(&dir).map_err(|e| format!("could not remove {}: {e}", dir.display()))?;
        }
    }
    Ok(())
}

/// Starts the installed build of `p`.
fn do_play(app: &AppHandle, saved: &Saved, p: &Project) -> Result<(), String> {
    let exe = match &p.local_exe {
        Some(e) => PathBuf::from(e),
        None => built_exe(saved, &p.repo),
    };
    if !exe.is_file() {
        return Err("this project is not installed yet: press Install".into());
    }
    if saved.game_dir.trim().is_empty() {
        return Err("choose the folder with your game files first".into());
    }
    stage(app, "Playing");
    let ws = workspace_of(saved);
    let mut c = Proc::new(&exe);
    c.arg("run").arg(PathBuf::from(&saved.game_dir).join(EXE_NAME)).arg("--execute");
    for (k, v) in detect_launch_env(&repo_dir(saved, &p.repo)) {
        c.env(k, v);
    }
    if saved.series_s {
        c.args(["--console", "series-s"]);
        c.env("VICTORY_OWN_UPSCALER", "1");
        c.env("VICTORY_RENDER_SCALE", format!("{:.2}", saved.render_scale));
    }
    let data = ws.join("data").join(slug(&p.repo));
    let cache = ws.join("cache").join(slug(&p.repo));
    let _ = std::fs::create_dir_all(&data);
    let _ = std::fs::create_dir_all(&cache);
    c.env("VICTORY_DATA_DIR", &data);
    c.env("VICTORY_CACHE_DIR", &cache);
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
    run_cmd_with(app, &mut c, |pid| {
        if fullscreen {
            crate::fullscreen::keep_borderless(pid);
        }
    })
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
            hub.repos.lock().unwrap().insert(project.repo.clone(), RepoState {
                installed: kind != Kind::Uninstall,
                built: std::fs::read_to_string(built_file(&saved, &project.repo)).ok().map(|s| s.trim().to_string()),
                remote: None,
            });
        }
        end(&hub, &app2, &project.repo, stage_text.to_string(), r);
    });
    Ok(())
}

// ------------------------------------------------------- talking to the page

fn stage(app: &AppHandle, text: &str) {
    let _ = app.emit("stage", text.to_string());
}

/// Runs `c`, its output lines to the page's log.
fn run_cmd(app: &AppHandle, c: &mut Proc) -> Result<(), String> {
    run_cmd_with(app, c, |_| {})
}

fn run_cmd_with(app: &AppHandle, c: &mut Proc, spawned: impl FnOnce(u32)) -> Result<(), String> {
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::hide_window(c);
    let mut child = c.spawn().map_err(|e| format!("could not start {:?}: {e}", c.get_program()))?;
    spawned(child.id());
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let pipe = |r: Box<dyn std::io::Read + Send>| {
        let app = app.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(r).lines().map_while(Result::ok) {
                let _ = app.emit("log", line);
            }
        })
    };
    let a = out.map(|o| pipe(Box::new(o)));
    let b = err.map(|e| pipe(Box::new(e)));
    let status = child.wait().map_err(|e| e.to_string())?;
    for t in [a, b].into_iter().flatten() {
        let _ = t.join();
    }
    if status.success() {
        Ok(())
    } else {
        Err(format!("{:?} ended with {status}", c.get_program()))
    }
}
