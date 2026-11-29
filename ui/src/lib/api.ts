import { invoke } from "@tauri-apps/api/core";
import { convertFileSrc } from "@tauri-apps/api/core";

/** A project the player can pick. Mirrors `backend::Project`. */
export type Project = {
  name: string;
  repo: string;
  branch: string | null;
  gpu: string[];
  fps: number | null;
  render: number | null;
  verified: boolean;
  summary: string;
  custom: boolean;
  local_exe: string | null;
  /** PortWatch lists it, but the code is offline: nothing to clone. */
  no_repo: boolean;
  /** PortWatch's own words on why it is unavailable, when it is. */
  note: string | null;
};

/** What is kept between runs. Mirrors `backend::Saved`. */
export type Saved = {
  game_dir: string;
  fix_8gb: boolean;
  bright_shadows: boolean;
  defaults_set: boolean;
  fullscreen: boolean;
  install_dir: string;
  later: [string, string][];
  selected: string | null;
  custom: Project[];
  series_s: boolean;
  render_scale: number;
  extra_env: string;
  gpu_filter: number;
  dumps: Dump[];
  auto_update: boolean;
  branches: Record<string, string>;
  mods: ModEntry[];
  save_profile: string;
  isolate_saves: string[];
  auto_input: boolean;
  own_upscaler: boolean;
  memory_guard: boolean;
};

export type RepoState = {
  installed: boolean;
  built: string | null;
  remote: string | null;
  /** `built` by VickiHub, `release` from an extracted ZIP, `local` an exe path. */
  kind: "built" | "release" | "local" | "recipe" | "";
  exe: string | null;
  /** What this build actually did here, from its own frame reports. */
  last_fps: number | null;
  last_ms: number | null;
  sessions: number;
  last_exit: number | null;
  last_played: number | null;
  best_fps: number | null;
  worst_fps: number | null;
  /** `vickihub.json` or `built-in recipe` when the project is not the default shape. */
  recipe: string | null;
};

export type PlayedEvent = {
  repo: string;
  fps: number | null;
  ms: number | null;
  worst: number | null;
  exit: number;
  samples: number;
};

export type Dump = { name: string; dir: string };

export type ModStep = { id: string; name: string; cmd: string; note: string };
export type ModInfo = {
  name: string;
  repo: string;
  dir: string;
  steps: ModStep[];
  /** The repo shipped a vickihub.json saying what its steps are. */
  declarado: boolean;
};
export type ModEntry = { name: string; repo: string };

export type KeptBuild = { commit: string; path: string; size: number };
export type BuildsInfo = { repo: string; current: string | null; kept: KeptBuild[] };

export type Backup = { path: string; at: number; size: number };
export type SavesInfo = {
  profile: string;
  dir: string;
  size: number;
  files: number;
  last_write: number;
  backups: Backup[];
  profiles: [string, number][];
  isolated: string[];
  strays: [string, string, number][];
};

export type FileItem = { name: string; ok: boolean };
export type FilesCheck = { dir: string; empty: boolean; ok: boolean; items: FileItem[] };
export type ToolsInfo = { ready: boolean; missing: string[] };

/** The card actually in this machine, read from the registry. */
export type GpuInfo = {
  name: string;
  /** `nvidia`, `amd`, `intel`, or empty when unknown. */
  vendor: string;
  vram_gb: number;
};
export type Bootstrap = {
  saved: Saved;
  workspace: string;
  tools: ToolsInfo;
  /** repo -> the mirror standing in for it (upstream gone). */
  mirrors: Record<string, string>;
  gpu: GpuInfo;
  /** What each install looked like last run: badges paint before any probe. */
  states: Record<string, RepoState>;
};

export type DoneEvent = { repo: string; stage: string; failed: boolean };

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  fetchProjects: () => invoke<Project[]>("fetch_projects"),
  addCustom: (link: string) => invoke<Project>("add_custom", { link }),
  removeCustom: (repo: string) => invoke<void>("remove_custom", { repo }),
  addLocalExe: (path: string) => invoke<Project>("add_local_exe", { path }),
  pickExe: (title: string) => invoke<string | null>("pick_exe", { title }),
  probe: (project: Project) => invoke<RepoState>("probe", { project }),
  checkFiles: (dir: string) => invoke<FilesCheck>("check_files", { dir }),
  pickFolder: (title: string) => invoke<string | null>("pick_folder", { title }),
  findGame: () => invoke<string>("find_game"),
  saveSettings: (saved: Saved) => invoke<Saved>("save_settings", { saved }),
  detectTools: () => invoke<ToolsInfo>("detect_tools"),
  startupDialog: () => invoke<string | null>("startup_dialog"),
  startupDo: () => invoke<string | null>("startup_do"),
  exitAfterJob: () => invoke<boolean>("exit_after_job"),
  quit: (code: number) => invoke<void>("quit", { code }),
  setMirror: (repo: string, mirror: string) => invoke<Bootstrap>("set_mirror", { repo, mirror }),
  sendPress: (repo: string, buttons: string) => invoke<void>("send_press", { repo, buttons }),
  backgrounds: () => invoke<string[]>("backgrounds"),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  openProjectFolder: (project: Project) => invoke<void>("open_project_folder", { project }),
  scanBuilds: () => invoke<Project[]>("scan_builds"),
  builds: (project: Project) => invoke<BuildsInfo>("builds", { project }),
  rollback: (project: Project, commit: string) => invoke<BuildsInfo>("rollback", { project, commit }),
  setDump: (dir: string) => invoke<Saved>("set_dump", { dir }),
  addDump: (name: string, dir: string) => invoke<Dump[]>("add_dump", { name, dir }),
  removeDump: (dir: string) => invoke<Dump[]>("remove_dump", { dir }),
  addMod: (link: string) => invoke<ModInfo>("add_mod", { link }),
  modInfo: (repo: string) => invoke<ModInfo>("mod_info", { repo }),
  modReadme: (repo: string) => invoke<string>("mod_readme", { repo }),
  removeMod: (repo: string) => invoke<ModEntry[]>("remove_mod", { repo }),
  runModStep: (repo: string, step: string) => invoke<void>("run_mod_step", { repo, step }),
  saves: () => invoke<SavesInfo>("saves_info_cmd"),
  setSaveProfile: (profile: string) => invoke<SavesInfo>("set_save_profile", { profile }),
  setSavesIsolated: (repo: string, on: boolean) => invoke<SavesInfo>("set_saves_isolated", { repo, on }),
  backupSaves: (repo: string) => invoke<SavesInfo>("backup_saves_cmd", { repo }),
  restoreBackup: (from: string) => invoke<SavesInfo>("restore_backup", { from }),
  deleteBackup: (path: string) => invoke<SavesInfo>("delete_backup", { path }),
  adoptSaves: (from: string) => invoke<SavesInfo>("adopt_saves", { from }),
  openSaves: () => invoke<void>("open_saves"),
  saveLog: (lines: string[]) => invoke<string | null>("save_log", { lines }),
  install: (project: Project) => invoke<void>("install", { project }),
  play: (project: Project) => invoke<void>("play", { project }),
  uninstall: (project: Project) => invoke<void>("uninstall", { project }),
  deferUpdate: (repo: string, commit: string) => invoke<void>("defer_update", { repo, commit }),
  updateNotes: (project: Project) => invoke<string[]>("update_notes", { project }),
  installTools: () => invoke<void>("install_tools"),
};

export const assetUrl = (path: string) => convertFileSrc(path);
