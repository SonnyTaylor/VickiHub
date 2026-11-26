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
};

export type RepoState = {
  installed: boolean;
  built: string | null;
  remote: string | null;
};

export type FileItem = { name: string; ok: boolean };
export type FilesCheck = { dir: string; empty: boolean; ok: boolean; items: FileItem[] };
export type ToolsInfo = { ready: boolean; missing: string[] };
export type Bootstrap = { saved: Saved; workspace: string; tools: ToolsInfo };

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
  backgrounds: () => invoke<string[]>("backgrounds"),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  install: (project: Project) => invoke<void>("install", { project }),
  play: (project: Project) => invoke<void>("play", { project }),
  uninstall: (project: Project) => invoke<void>("uninstall", { project }),
  deferUpdate: (repo: string, commit: string) => invoke<void>("defer_update", { repo, commit }),
  installTools: () => invoke<void>("install_tools"),
};

export const assetUrl = (path: string) => convertFileSrc(path);
