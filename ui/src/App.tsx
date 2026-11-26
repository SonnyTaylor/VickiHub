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
} from "@/lib/api";

export default function App() {
  const [saved, setSaved] = useState<Saved | null>(null);
  const [workspace, setWorkspace] = useState("");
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
  const logId = useRef(0);

  const all = useMemo(() => {
    const custom = saved?.custom ?? [];
    const seen = new Set(custom.map((p) => p.repo));
    return [...custom, ...projects.filter((p) => !seen.has(p.repo))];
  }, [projects, saved?.custom]);

  const project = useMemo(() => all.find((p) => p.repo === selected) ?? null, [all, selected]);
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
        setSelected(b.saved.selected ?? null);
        setFiles(await api.checkFiles(b.saved.game_dir));
      } catch (e) {
        setError(String(e));
      }
      setImages(await api.backgrounds().catch(() => []));
      await refresh();
    })();
  }, [refresh]);

  // What each project has on this PC and online, one at a time so the disk and
  // the network are not hammered while the list is being read.
  useEffect(() => {
    if (all.length === 0) return;
    let cancelled = false;
    (async () => {
      for (const p of all) {
        if (cancelled) return;
        try {
          const st = await api.probe(p);
          if (!cancelled) setStates((s) => ({ ...s, [p.repo]: st }));
        } catch {
          /* unreachable repo: leave it unknown */
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [all]);

  // The jobs talk back through three events.
  useEffect(() => {
    const subs = [
      listen<string>("stage", (e) => setStage(e.payload)),
      listen<string>("log", (e) => pushLog(e.payload)),
      listen<DoneEvent>("done", (e) => {
        setBusy(false);
        setStage(e.payload.stage);
        pushLog(`== ${e.payload.stage}`);
        const repo = e.payload.repo;
        const p = all.find((x) => x.repo === repo);
        if (p) api.probe(p).then((st) => setStates((s) => ({ ...s, [repo]: st }))).catch(() => {});
        if (e.payload.failed) setLogOpen(true);
      }),
    ];
    return () => {
      subs.forEach((p) => p.then((off) => off()).catch(() => {}));
    };
  }, [all, pushLog]);

  async function run(kind: "install" | "play" | "uninstall") {
    if (!project) return;
    setBusy(true);
    setLogOpen(true);
    setStage(kind === "play" ? "Playing" : "Starting");
    try {
      await api[kind](project);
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
            onRemoveCustom={removeCustom}
            onInstallTools={installTools}
          />

          <main className="flex min-h-0 min-w-0 flex-1 flex-col gap-2.5 p-3">
            <section className="glass flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl">
              <Detail
                project={project}
                state={state}
                busy={busy}
                onOpenFolder={() => project && api.openPath(project.local_exe ?? workspace)}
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
            />

            <LogPanel
              open={logOpen}
              stage={stage}
              busy={busy}
              lines={logs}
              onClear={() => setLogs([])}
            />
          </main>
        </div>

        <SettingsDialog
          open={settingsOpen}
          onOpenChange={setSettingsOpen}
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
