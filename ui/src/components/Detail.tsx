import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { api, type BuildsInfo } from "@/lib/api";
import {
  ArrowUpRight,
  Boxes,
  CheckCircle2,
  Cpu,
  FolderOpen,
  Gauge,
  HardDrive,
  Info,
  MonitorPlay,
  Timer,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { RotateCcw } from "lucide-react";
import { Button } from "@/components/ui/button";
import type { FilesCheck } from "@/lib/api";
import { Separator } from "@/components/ui/pane";
import { gpuVariant } from "@/components/ProjectRow";
import { cn } from "@/lib/utils";
import type { Project, RepoState } from "@/lib/api";

export function Detail({
  project,
  state,
  onOpenFolder,
  onUninstall,
  onDeferUpdate,
  busy,
  files,
  crashed,
  mirror,
  onChooseFolder,
  onFindGame,
}: {
  project: Project | null;
  state?: RepoState;
  onOpenFolder: () => void;
  onUninstall: () => void;
  onDeferUpdate: () => void;
  busy: boolean;
  files: FilesCheck | null;
  /** The last run ended badly: offer the build that was working before it. */
  crashed: boolean;
  /** The mirror this repo's code comes from, when upstream is gone. */
  mirror?: string | null;
  onChooseFolder: () => void;
  onFindGame: () => void;
}) {
  if (!project) return <Empty files={files} onChooseFolder={onChooseFolder} onFindGame={onFindGame} />;

  return <DetailBody project={project} state={state} crashed={crashed} mirror={mirror} busy={busy} files={files} onOpenFolder={onOpenFolder} onUninstall={onUninstall} onDeferUpdate={onDeferUpdate} onChooseFolder={onChooseFolder} onFindGame={onFindGame} />;
}

function DetailBody({
  project,
  state,
  crashed,
  mirror,
  busy,
  files,
  onOpenFolder,
  onUninstall,
  onDeferUpdate,
  onChooseFolder,
  onFindGame,
}: {
  project: Project;
  state?: RepoState;
  crashed: boolean;
  mirror?: string | null;
  busy: boolean;
  files: FilesCheck | null;
  onOpenFolder: () => void;
  onUninstall: () => void;
  onDeferUpdate: () => void;
  onChooseFolder: () => void;
  onFindGame: () => void;
}) {
  const [notes, setNotes] = useState<string[] | null>(null);
  const [notesError, setNotesError] = useState<string | null>(null);

  const hasUpdate =
    !!state?.installed && !!state.remote && !!state.built && state.built !== "local" && state.built !== state.remote;

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="px-8 pb-5 pt-7">
        <div className="flex items-start justify-between gap-4">
          <div className="min-w-0">
            <h2 className="truncate text-[34px] font-extrabold leading-tight tracking-tight">
              {project.name}
            </h2>
            <a
              href="#"
              onClick={(e) => e.preventDefault()}
              className="mt-1 inline-flex items-center gap-1.5 font-mono text-[12px] text-muted-foreground transition-colors hover:text-primary"
              title={project.repo}
            >
              {project.repo}
              <ArrowUpRight className="h-3 w-3" />
            </a>
          </div>
          <div className="flex shrink-0 flex-col items-end gap-1.5">
            <div className="flex flex-wrap justify-end gap-1.5">
              {project.gpu.length === 0 && <Badge variant="outline">any gpu</Badge>}
              {project.gpu.map((g) => (
                <Badge key={g} variant={gpuVariant(g)}>
                  {g}
                </Badge>
              ))}
              {project.verified && (
                <Badge variant="verified">
                  <CheckCircle2 className="h-2.5 w-2.5" /> verified
                </Badge>
              )}
            </div>
            {project.no_repo && (
              <span title="its code went offline; PortWatch lists it for the record">
                <Badge variant="outline">no public repo</Badge>
              </span>
            )}
            {mirror && (
              <span title={`upstream ${project.repo} is gone from GitHub; cloned from ${mirror}`}>
                <Badge variant="orange">via mirror</Badge>
              </span>
            )}
            {notes && notes.length > 0 && (
          <div className="mt-2 rounded-xl border border-white/[0.07] bg-black/25 px-3.5 py-2.5">
            <p className="mb-1 text-[10.5px] font-semibold uppercase tracking-[0.16em] text-muted-foreground/70">
              come in since this build
            </p>
            {notes.map((n, i) => (
              <p
                key={i}
                className={
                  n.startsWith("(")
                    ? "mt-1 font-mono text-[10.5px] text-muted-foreground/60"
                    : "truncate font-mono text-[11px] text-neon-orange/90"
                }
                title={n}
              >
                {n}
              </p>
            ))}
          </div>
        )}
        {notesError && (
          <p className="mt-2 rounded-lg border border-neon-red/25 bg-neon-red/10 px-3 py-1.5 text-[11.5px] text-neon-red">
            {notesError}
          </p>
        )}

        {project.local_exe && (
              <Badge variant="verified">
                <HardDrive className="h-2.5 w-2.5" /> local build
              </Badge>
            )}
          </div>
        </div>

        <div className="mt-6 grid grid-cols-3 gap-2.5">
          <Stat
            icon={<Gauge className="h-3.5 w-3.5" />}
            label="reported fps"
            value={project.fps === null ? "—" : `${Math.round(project.fps)}`}
            tone={
              project.fps === null ? "plain" : project.fps >= 20 ? "good" : project.fps >= 8 ? "warn" : "bad"
            }
          />
          <Stat
            icon={<Timer className="h-3.5 w-3.5" />}
            label="ms / frame"
            value={project.render === null ? "—" : `${Math.round(project.render)}`}
            tone="plain"
          />
          <Stat
            icon={<Cpu className="h-3.5 w-3.5" />}
            label="made for"
            value={project.gpu.length ? project.gpu.join(", ") : "any GPU"}
            tone="plain"
            mono={false}
          />
        </div>
      </div>

      <Separator className="mx-8 w-auto opacity-60" />

      <div className="min-h-0 flex-1 overflow-y-auto px-8 py-5">
        <p className="max-w-[70ch] text-[13.5px] leading-relaxed text-muted-foreground">
          {project.summary || "No description given."}
        </p>

        {state?.installed && (
          <div className="mt-5 flex items-center gap-2 rounded-xl border border-neon-teal/20 bg-neon-teal/[0.06] px-3.5 py-2.5">
            <MonitorPlay className="h-4 w-4 shrink-0 text-neon-teal" />
            <p className="text-[12.5px] text-neon-teal/90">
              Installed and ready. {state.built && state.built !== "local" && (
                <span className="font-mono opacity-70">{state.built.slice(0, 10)}</span>
              )}
            </p>
            <Button size="sm" variant="ghost" className="ml-auto h-7 text-[11.5px]" onClick={onOpenFolder}>
              <FolderOpen className="h-3.5 w-3.5" /> Folder
            </Button>
            {!project.local_exe && (
              <Button
                size="sm"
                variant="ghost"
                className="h-7 text-[11.5px] text-neon-red/80 hover:text-neon-red"
                onClick={onUninstall}
                disabled={busy}
              >
                Uninstall
              </Button>
            )}
          </div>
        )}

        {project.note && (
          <div className="mt-3 rounded-xl border border-neon-red/25 bg-neon-red/[0.06] px-3.5 py-2.5">
            <p className="text-[11px] font-semibold uppercase tracking-[0.16em] text-neon-red/80">unavailable</p>
            <p className="mt-1 text-[12px] leading-relaxed text-neon-red/90">{project.note}</p>
          </div>
        )}

        {state?.installed && <BuildsBlock project={project} state={state} crashed={crashed} />}

        {hasUpdate && (
          <div className="mt-3 flex items-center gap-2 rounded-xl border border-neon-orange/25 bg-neon-orange/[0.07] px-3.5 py-2.5">
            <Boxes className="h-4 w-4 shrink-0 text-neon-orange" />
            <p className="text-[12.5px] text-neon-orange/90">A newer version is online.</p>
            <Button
              size="sm"
              variant="ghost"
              className="ml-auto h-7 text-[11.5px] text-neon-orange/80 hover:text-neon-orange"
              onClick={async () => {
                setNotesError(null);
                try {
                  setNotes(await api.updateNotes(project));
                } catch (e) {
                  setNotesError(String(e));
                }
              }}
            >
              What changed?
            </Button>
            <Button
              size="sm"
              variant="ghost"
              className="h-7 text-[11.5px] text-neon-orange/80 hover:text-neon-orange"
              onClick={onDeferUpdate}
            >
              Later
            </Button>
          </div>
        )}

        {notes && notes.length > 0 && (
          <div className="mt-2 rounded-xl border border-white/[0.07] bg-black/25 px-3.5 py-2.5">
            <p className="mb-1 text-[10.5px] font-semibold uppercase tracking-[0.16em] text-muted-foreground/70">
              come in since this build
            </p>
            {notes.map((n, i) => (
              <p
                key={i}
                className={
                  n.startsWith("(")
                    ? "mt-1 font-mono text-[10.5px] text-muted-foreground/60"
                    : "truncate font-mono text-[11px] text-neon-orange/90"
                }
                title={n}
              >
                {n}
              </p>
            ))}
          </div>
        )}
        {notesError && (
          <p className="mt-2 rounded-lg border border-neon-red/25 bg-neon-red/10 px-3 py-1.5 text-[11.5px] text-neon-red">
            {notesError}
          </p>
        )}

        {project.local_exe && (
          <p className="mt-4 break-all rounded-lg border border-white/[0.07] bg-black/25 px-3 py-2 font-mono text-[11px] text-muted-foreground">
            {project.local_exe}
          </p>
        )}
      </div>

      <div className="flex items-center gap-2 border-t border-white/[0.06] px-8 py-3.5 text-[11.5px] text-muted-foreground/80">
        <Info className="h-3.5 w-3.5" />
        No game files are included or downloaded: you supply your own copy.
      </div>
    </div>
  );
}

/**
 * What is installed, where it came from, and the builds kept from before each
 * update. These land here at an absurd rate; being one click from the build
 * that worked yesterday is the point.
 */
function BuildsBlock({
  project,
  state,
  crashed,
}: {
  project: Project;
  state: RepoState;
  crashed: boolean;
}) {
  const [info, setInfo] = useState<BuildsInfo | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  useEffect(() => {
    if (state.kind === "local") return;
    void api.builds(project).then(setInfo).catch(() => setInfo(null));
  }, [project, state.kind, state.built]);

  const kindLabel =
    state.kind === "built"
      ? "built here"
      : state.kind === "release"
        ? "extracted release — playable, nothing was compiled"
        : state.kind === "local"
          ? "local exe"
          : state.kind === "recipe"
            ? `built by its own recipe${state.recipe ? ` (${state.recipe})` : ""}`
            : "";

  return (
    <div className="mt-3 rounded-xl border border-white/[0.07] bg-white/[0.02] px-3.5 py-2.5">
      <div className="flex min-w-0 items-center gap-2">
        <span className="shrink-0 text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground/80">build</span>
        {kindLabel && (
          <Badge variant={state.kind === "built" || state.kind === "recipe" ? "verified" : "orange"}>{kindLabel}</Badge>
        )}
        {state.built && state.built !== "local" && (
          <span className="font-mono text-[11px] text-muted-foreground">{state.built.slice(0, 10)}</span>
        )}
        {state.exe && (
          <span className="min-w-0 flex-1 truncate font-mono text-[10px] text-muted-foreground/60" title={state.exe}>
            {state.exe}
          </span>
        )}
      </div>

      {state.last_played != null && (
        <p className="mt-1.5 text-[11px] text-muted-foreground">
          last run:{" "}
          {state.last_fps != null ? (
            <>
              <span className="font-mono text-foreground/90">{state.last_fps.toFixed(1)} fps</span>
              <span className="text-muted-foreground/70"> median</span>
            </>
          ) : (
            "no frame reports"
          )}
          {state.worst_fps != null && (
            <span className="font-mono text-neon-orange/90"> · {state.worst_fps.toFixed(1)} worst</span>
          )}
          {state.last_ms != null && <span className="font-mono"> · {Math.round(state.last_ms)} ms</span>}
          {state.last_exit != null && state.last_exit !== 0 && (
            <span className="text-neon-red"> · exited {state.last_exit}</span>
          )}
          {state.sessions > 0 && <span> · {state.sessions} runs</span>}
          {state.best_fps != null && <span> · best {state.best_fps.toFixed(1)} fps</span>}
        </p>
      )}

      {crashed && info && info.kept.length > 0 && (
        <div className="mt-2 flex items-center gap-2 rounded-lg border border-neon-red/25 bg-neon-red/[0.07] px-2.5 py-2">
          <span className="text-[11.5px] text-neon-red/90">
            That run ended badly. The build from before is still here.
          </span>
          <Button
            size="sm"
            variant="outline"
            className="ml-auto h-7 shrink-0 text-[11px]"
            disabled={busy === info.kept[0].commit}
            onClick={async () => {
              setBusy(info.kept[0].commit);
              try {
                setInfo(await api.rollback(project, info.kept[0].commit));
              } finally {
                setBusy(null);
              }
            }}
          >
            <RotateCcw className="h-3 w-3" /> Use the previous build
          </Button>
        </div>
      )}

      {info && info.kept.length > 0 && (
        <div className="mt-2 space-y-1">
          <p className="text-[10.5px] uppercase tracking-[0.16em] text-muted-foreground/60">kept from before</p>
          {info.kept.map((k) => (
            <div key={k.path} className="flex items-center gap-2">
              <span className="font-mono text-[11px] text-muted-foreground">{k.commit.slice(0, 10)}</span>
              <span className="font-mono text-[10px] text-muted-foreground/60">{Math.round(k.size / 1048576)} MB</span>
              <Button
                size="sm"
                variant="ghost"
                className="ml-auto h-6 px-2 text-[10.5px]"
                disabled={busy === k.commit}
                onClick={async () => {
                  setBusy(k.commit);
                  try {
                    setInfo(await api.rollback(project, k.commit));
                  } finally {
                    setBusy(null);
                  }
                }}
              >
                <RotateCcw className="h-3 w-3" /> {busy === k.commit ? "Restoring…" : "Use this one"}
              </Button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function Stat({
  icon,
  label,
  value,
  tone,
  mono = true,
}: {
  icon: ReactNode;
  label: string;
  value: string;
  tone: "good" | "warn" | "bad" | "plain";
  mono?: boolean;
}) {
  return (
    <div className="rounded-xl border border-white/[0.07] bg-white/[0.025] px-3.5 py-2.5 shadow-inset">
      <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-[0.16em] text-muted-foreground/80">
        {icon}
        {label}
      </div>
      <div
        className={cn(
          "mt-1 truncate text-[19px] font-bold leading-tight",
          mono && "font-mono tabular-nums",
          tone === "good" && "text-neon-green",
          tone === "warn" && "text-neon-orange",
          tone === "bad" && "text-neon-red",
          tone === "plain" && "text-foreground",
        )}
      >
        {value}
      </div>
    </div>
  );
}

function Empty({
  files,
  onChooseFolder,
  onFindGame,
}: {
  files: FilesCheck | null;
  onChooseFolder: () => void;
  onFindGame: () => void;
}) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-5 px-10 text-center">
      <div className="relative">
        <div className="absolute inset-0 animate-pulse rounded-full bg-primary/20 blur-2xl" />
        <svg
          viewBox="0 0 64 64"
          className="relative h-24 w-24 text-primary/70"
          fill="none"
          stroke="currentColor"
          strokeWidth="2.5"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <path d="M12 44 L32 16 L52 44" />
          <path d="M20 52 L32 38 L44 52" opacity="0.55" />
        </svg>
      </div>
      <div>
        <p className="text-[17px] font-semibold">Pick a project on the left</p>
        <p className="mt-1 max-w-[38ch] text-[13px] text-muted-foreground">
          Each one is downloaded and built on this PC once, then stays installed. Your game files stay yours.
        </p>
      </div>

      {!files?.ok && (
        <div className="mt-1 flex flex-col items-center gap-2 rounded-2xl border border-white/[0.07] bg-white/[0.02] px-5 py-4">
          <p className="text-[12.5px] font-medium text-neon-orange">Your game folder is not chosen yet</p>
          <p className="max-w-[42ch] text-[11.5px] text-muted-foreground">
            Play stays off until the folder holding game_scarlett_master.exe and its archives is picked.
          </p>
          <div className="mt-1 flex gap-2">
            <Button variant="brand" size="sm" onClick={onChooseFolder}>
              Choose game folder
            </Button>
            <Button variant="outline" size="sm" onClick={onFindGame}>
              Find it for me
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
