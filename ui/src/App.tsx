// SPDX-License-Identifier: GPL-3.0-or-later
// VickiHub — new in this fork; a fork of Mandyhub by Zettrox. See NOTICE.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Aurora } from "@/components/Aurora";
import { Sidebar } from "@/components/Sidebar";
import { Detail } from "@/components/Detail";
import { ActionBar } from "@/components/ActionBar";
import { LogPanel, type LogLine } from "@/components/LogPanel";
import { FilesDialog, SettingsDialog } from "@/components/SettingsDialog";
import { SavesDialog } from "@/components/SavesDialog";
import { PadDialog } from "@/components/PadDialog";
import { ModsDialog } from "@/components/ModsDialog";
import { Button } from "@/components/ui/button";
import { TooltipProvider } from "@/components/ui/pane";
import {
  api,
  type DoneEvent,
  type FilesCheck,
  type Project,
  type RepoState,
  type Saved,
  type ToolsInfo,
  type ModEntry,
  type PlayedEvent,
  type GpuInfo,
} from "@/lib/api";

export default function App() {
  const [saved, setSaved] = useState<Saved | null>(null);
  const [workspace, setWorkspace] = useState("");
  const [mirrors, setMirrors] = useState<Record<string, string>>({});
  const [gpu, setGpu] = useState<GpuInfo | null>(null);
  const [tools, setTools] = useState<ToolsInfo | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [states, setStates] = useState<Record<string, RepoState>>({});
  const [files, setFiles] = useState<FilesCheck | null>(null);
  const [busy, setBusy] = useState(false);
  const [stage, setStage] = useState("");
  const [logs, setLogs] = useState<LogLine[]>([]);
  const [logOpen, setLogOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [filesOpen, setFilesOpen] = useState(false);
  const [images, setImages] = useState<string[]>([]);
  const [scanning, setScanning] = useState(false);
  /** The repo whose last run ended badly, for the rollback offer. */
  const [crashed, setCrashed] = useState<string | null>(null);
  /** Unattended run: close the window (with an exit code) when the job ends. */
  const exitAfter = useRef(false);
  const [savesOpen, setSavesOpen] = useState(false);
  const [modsOpen, setModsOpen] = useState(false);
  const [padOpen, setPadOpen] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  const logId = useRef(0);

  const all = useMemo(() => {
    const custom = saved?.custom ?? [];
    const seen = new Set(custom.map((p) => p.repo));
    return [...custom, ...projects.filter((p) => !seen.has(p.repo))];
  }, [projects, saved?.custom]);

  const project = useMemo(() => all.find((p) => p.repo === selected) ?? null, [all, selected]);
  const allRef = useRef<Project[]>([]);
  allRef.current = all;
  const state = selected ? states[selected] : undefined;

  const pushLog = useCallback((text: string) => {
    logId.current += 1;
    const line = { id: logId.current, text };
    setLogs((l) => (l.length > 2400 ? [...l.slice(-2000), line] : [...l, line]));
  }, []);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setProjects(await api.fetchProjects());
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  // Boot: settings, game files, pictures, then the list.
  useEffect(() => {
    (async () => {
      try {
        const b = await api.bootstrap();
        setSaved(b.saved);
        setWorkspace(b.workspace);
        setTools(b.tools);
        setMirrors(b.mirrors ?? {});
        setGpu(b.gpu ?? null);
        setSelected(b.saved.selected ?? null);
        setStates(b.states ?? {});
        setFiles(await api.checkFiles(b.saved.game_dir));
      } catch (e) {
        setError(String(e));
      }
      setImages(await api.backgrounds().catch(() => []));
      await refresh();
      const job = await api.startupDo().catch(() => null);
      if (job) {
        exitAfter.current = await api.exitAfterJob().catch(() => false);
        const [kind, repo] = job.split(":", 2);
        if ((kind === "install" || kind === "play") && repo) {
          let target: Project | null = null;
          for (let i = 0; i < 40 && !target; i++) {
            target = allRef.current.find((p) => p.repo === repo) ?? null;
            if (!target) await new Promise((r) => setTimeout(r, 250));
          }
          if (!target) target = await api.addCustom(repo);
          pushLog(`== unattended: ${kind} ${repo}`);
          void run(kind as "install" | "play", target);
        }
      }
      const ask = await api.startupDialog().catch(() => null);
      if (ask === "saves") setSavesOpen(true);
      if (ask === "mods") setModsOpen(true);
      if (ask === "settings") setSettingsOpen(true);
      if (ask === "files") setFilesOpen(true);
    })();
  }, [refresh]);

  // What each project has on this PC and online, one at a time so the disk and
  // the network are not hammered while the list is being read.
  const probeAll = useCallback(async (list: Project[], alive: () => boolean) => {
    for (const p of list) {
      if (!alive()) return;
      try {
        const st = await api.probe(p);
        if (alive()) setStates((s) => ({ ...s, [p.repo]: st }));
      } catch {
        /* unreachable repo: leave it unknown */
      }
    }
  }, []);

  useEffect(() => {
    if (all.length === 0) return;
    let cancelled = false;
    void probeAll(all, () => !cancelled);
    return () => {
      cancelled = true;
    };
  }, [all, probeAll]);

  // Auto-update: the 15-minute pass found something newer and the switch is on.
  // Only when the launcher is idle and the game is not the thing being played.
  const autoRan = useRef<string | null>(null);
  useEffect(() => {
    if (!saved?.auto_update || busy) return;
    const stale = all.find((p) => {
      const st = states[p.repo];
      return (
        st?.installed &&
        st.kind === "built" &&
        st.remote &&
        st.built &&
        st.built !== st.remote &&
        !saved.later.some(([r, c]) => r === p.repo && c === st.remote)
      );
    });
    if (stale && autoRan.current !== `${stale.repo}:${states[stale.repo]?.remote}`) {
      autoRan.current = `${stale.repo}:${states[stale.repo]?.remote}`;
      pushLog(`== auto-update: ${stale.name}`);
      void run("install", stale);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [states, saved?.auto_update, busy]);

  // Upstream checked every 15 minutes; so does this, quietly, while open.
  useEffect(() => {
    if (all.length === 0) return;
    const id = window.setInterval(() => void probeAll(all, () => true), 15 * 60 * 1000);
    return () => window.clearInterval(id);
  }, [all, probeAll]);

  // The jobs talk back through three events.
  useEffect(() => {
    const subs = [
      listen<string>("stage", (e) => setStage(e.payload)),
      listen<string>("log", (e) => pushLog(e.payload)),
      listen<PlayedEvent>("played", (e) => {
        const p = e.payload;
        setStates((s) => {
          const prev = s[p.repo];
          if (!prev) return s;
          return {
            ...s,
            [p.repo]: {
              ...prev,
              last_fps: p.fps ?? prev.last_fps,
              last_ms: p.ms ?? prev.last_ms,
              worst_fps: p.worst ?? prev.worst_fps,
              last_exit: p.exit,
              last_played: Math.floor(Date.now() / 1000),
              sessions: prev.sessions + 1,
              best_fps: p.fps != null ? Math.max(p.fps, prev.best_fps ?? 0) : prev.best_fps,
            },
          };
        });
        const name = all.find((x) => x.repo === p.repo)?.name ?? p.repo;
        pushLog(
          p.fps != null
            ? `== ${name}: ${p.fps.toFixed(1)} fps median${p.worst != null ? `, ${p.worst.toFixed(1)} worst` : ""} over ${p.samples} frame reports`
            : `== ${name}: run finished with no frame reports`,
        );
        if (p.exit !== 0) {
          setCrashed(p.repo);
          pushLog(`== ${name} exited with code ${p.exit}`);
        }
      }),
      listen<DoneEvent>("done", (e) => {
        setBusy(false);
        setStage(e.payload.stage);
        pushLog(`== ${e.payload.stage}`);
        const repo = e.payload.repo;
        const p = all.find((x) => x.repo === repo);
        if (p) api.probe(p).then((st) => setStates((s) => ({ ...s, [repo]: st }))).catch(() => {});
        if (e.payload.failed) setLogOpen(true);
        if (exitAfter.current) setTimeout(() => void api.quit(e.payload.failed ? 1 : 0), 400);
      }),
    ];
    return () => {
      subs.forEach((p) => p.then((off) => off()).catch(() => {}));
    };
  }, [all, pushLog]);

  async function run(kind: "install" | "play" | "uninstall", target?: Project) {
    const which = target ?? project;
    if (!which) return;
    setBusy(true);
    setLogOpen(true);
    if (kind === "play") setCrashed(null);
    setStage(kind === "play" ? "Playing" : "Starting");
    try {
      await api[kind](which);
    } catch (e) {
      setBusy(false);
      pushLog(`ERROR: ${e}`);
      setLogOpen(true);
    }
  }

  async function chooseFolder() {
    const p = await api.pickFolder("Folder holding game_scarlett_master.exe");
    if (p) {
      setFiles(await api.checkFiles(p));
      setFilesOpen(false);
    }
  }

  async function findGame() {
    try {
      const p = await api.findGame();
      setFiles(await api.checkFiles(p));
      setFilesOpen(false);
    } catch (e) {
      pushLog(`ERROR: ${e}`);
      setLogOpen(true);
    }
  }

  function select(repo: string | null) {
    setSelected(repo);
    if (saved) {
      const next = { ...saved, selected: repo };
      setSaved(next);
      void api.saveSettings(next).catch(() => {});
    }
  }

  async function addCustom(link: string) {
    const p = await api.addCustom(link);
    setSaved((s) => (s ? { ...s, custom: [...s.custom.filter((c) => c.repo !== p.repo), p], selected: p.repo } : s));
    setSelected(p.repo);
  }

  async function removeCustom(repo: string) {
    await api.removeCustom(repo);
    setSaved((s) => (s ? { ...s, custom: s.custom.filter((c) => c.repo !== repo) } : s));
    if (selected === repo) setSelected(null);
  }

  /** A victory.exe already on this PC, launched without cloning or building. */
  async function addLocal() {
    const path = await api.pickExe("Pick a victory.exe already on this PC");
    if (!path) return;
    const p = await api.addLocalExe(path);
    setSaved((s) => (s ? { ...s, custom: [...s.custom.filter((c) => c.repo !== p.repo), p], selected: p.repo } : s));
    setSelected(p.repo);
  }

  async function scan() {
    setScanning(true);
    setLogOpen(true);
    try {
      const custom = await api.scanBuilds();
      setSaved((s) => (s ? { ...s, custom } : s));
      const locals = custom.filter((c) => c.local_exe);
      pushLog(
        locals.length === 0
          ? "== Scanned: no victory.exe found yet (install a project, or drop an extracted release in the workspace)"
          : `== Scanned: ${locals.length} build${locals.length === 1 ? "" : "s"} ready to play`,
      );
      for (const c of locals) pushLog(`   ${c.name}  ${c.local_exe}`);
    } catch (e) {
      pushLog(`ERROR: ${e}`);
    } finally {
      setScanning(false);
    }
  }

  async function pickDump(dir: string) {
    if (!dir) return;
    const s = await api.setDump(dir);
    setSaved(s);
    setFiles(await api.checkFiles(dir));
  }

  /** Another game folder kept alongside this one: a mod's mirror, usually. */
  async function addDump() {
    const dir = await api.pickFolder("Add a game folder (a mod's mirror folder, for instance)");
    if (!dir) return;
    const dumps = await api.addDump("", dir);
    setSaved((s) => (s ? { ...s, dumps, game_dir: dir } : s));
    setFiles(await api.checkFiles(dir));
  }

  async function toolsAgain() {
    setTools(await api.detectTools());
  }

  async function installTools() {
    setBusy(true);
    setLogOpen(true);
    try {
      await api.installTools();
    } catch (e) {
      setBusy(false);
      pushLog(`ERROR: ${e}`);
    }
  }

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      const typing =
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement ||
        (e.target instanceof HTMLElement && e.target.isContentEditable);
      if ((e.ctrlKey || e.metaKey) && (e.key === "f" || e.key === "k")) {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
        return;
      }
      if (typing) return;
      if (e.key === "/") {
        e.preventDefault();
        searchRef.current?.focus();
        return;
      }
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const i = all.findIndex((p) => p.repo === selected);
        const next = e.key === "ArrowDown" ? Math.min(all.length - 1, i + 1) : Math.max(0, i - 1);
        if (all[next]) select(all[next].repo);
        return;
      }
      if (e.key === "Enter" && project) {
        const ready = states[project.repo]?.installed;
        void (ready && files?.ok ? run("play") : run("install"));
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [all, selected, project, states, files]);

  return (
    <TooltipProvider delayDuration={350}>
      <div className="relative flex h-full w-full flex-col overflow-hidden">
        <Aurora images={images} />

        <div className="relative z-10 flex min-h-0 flex-1">
          <Sidebar
            projects={all}
            selected={selected}
            states={states}
            loading={loading}
            error={error}
            tools={tools}
            onSelect={select}
            onRefresh={refresh}
            onAddCustom={addCustom}
            onAddLocal={addLocal}
            onSettings={() => setSettingsOpen(true)}
            onScan={scan}
            scanning={scanning}
            searchRef={searchRef}
            onOpenMods={() => setModsOpen(true)}
            onOpenSaves={() => setSavesOpen(true)}
            modCount={saved?.mods.length ?? 0}
            gpu={gpu}
            onRemoveCustom={removeCustom}
            onInstallTools={installTools}
          />

          <main className="flex min-h-0 min-w-0 flex-1 flex-col gap-2.5 p-3">
            <section className="glass flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl">
              <Detail
                project={project}
                state={state}
                busy={busy}
                files={files}
                crashed={crashed === project?.repo}
                mirror={project ? mirrors[project.repo] : undefined}
                onChooseFolder={chooseFolder}
                onFindGame={findGame}
                onOpenFolder={() => project && api.openProjectFolder(project)}
                onUninstall={() => run("uninstall")}
                onDeferUpdate={() => {
                  if (project && state?.remote) {
                    void api.deferUpdate(project.repo, state.remote).catch(() => {});
                    setStates((s) => ({ ...s, [project.repo]: { ...(s[project.repo] ?? state), remote: null } }));
                  }
                }}
              />
            </section>

            <ActionBar
              project={project}
              state={state}
              files={files}
              busy={busy}
              stage={stage}
              logOpen={logOpen}
              onToggleLog={() => setLogOpen((v) => !v)}
              onInstall={() => run("install")}
              onPlay={() => run("play")}
              onUninstall={() => run("uninstall")}
              onChooseFolder={chooseFolder}
              onFindGame={findGame}
              onShowFiles={() => setFilesOpen(true)}
              dumps={saved?.dumps ?? []}
              onPickDump={pickDump}
              onAddDump={addDump}
              onOpenSaves={() => setSavesOpen(true)}
              onOpenPad={() => setPadOpen(true)}
            />

            <LogPanel
              open={logOpen}
              stage={stage}
              busy={busy}
              lines={logs}
              onClear={() => setLogs([])}
              onSave={async () => {
                const saved = await api.saveLog(logs.map((l) => l.text));
                if (saved) pushLog(`== log written to ${saved}`);
              }}
            />
          </main>
        </div>

        <SettingsDialog
          open={settingsOpen}
          onOpenChange={setSettingsOpen}
          mirrors={mirrors}
          onMirror={async (repo, mirror) => {
            const b = await api.setMirror(repo, mirror);
            setMirrors(b.mirrors ?? {});
        setGpu(b.gpu ?? null);
            setSaved(b.saved);
            pushLog(`== mirror for ${repo}: ${mirror || "none"}`);
          }}
          saved={saved}
          workspace={workspace}
          tools={tools}
          busy={busy}
          onSaved={async (s) => {
            setSaved(s);
            setWorkspace(s.install_dir || workspace);
            setFiles(await api.checkFiles(s.game_dir));
          }}
          onDetectTools={toolsAgain}
          onInstallTools={installTools}
        />

        <PadDialog
          open={padOpen}
          onOpenChange={setPadOpen}
          repo={project?.repo ?? null}
          playing={busy && stage === "Playing"}
          onLog={pushLog}
        />

        <SavesDialog
          open={savesOpen}
          onOpenChange={setSavesOpen}
          project={project}
          installed={all.filter((p) => states[p.repo]?.installed && states[p.repo]?.kind === "built")}
          onLog={pushLog}
        />

        <ModsDialog
          open={modsOpen}
          onOpenChange={setModsOpen}
          mods={saved?.mods ?? []}
          onMods={(mods: ModEntry[]) => setSaved((s) => (s ? { ...s, mods } : s))}
          onLog={pushLog}
        />

        <FilesDialog
          open={filesOpen}
          onOpenChange={setFilesOpen}
          files={files}
          onChooseFolder={chooseFolder}
          onFindGame={findGame}
        />
      </div>
    </TooltipProvider>
  );
}
