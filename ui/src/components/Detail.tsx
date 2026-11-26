import type { ReactNode } from "react";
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
import { Button } from "@/components/ui/button";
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
}: {
  project: Project | null;
  state?: RepoState;
  onOpenFolder: () => void;
  onUninstall: () => void;
  onDeferUpdate: () => void;
  busy: boolean;
}) {
  if (!project) return <Empty />;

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

        {hasUpdate && (
          <div className="mt-3 flex items-center gap-2 rounded-xl border border-neon-orange/25 bg-neon-orange/[0.07] px-3.5 py-2.5">
            <Boxes className="h-4 w-4 shrink-0 text-neon-orange" />
            <p className="text-[12.5px] text-neon-orange/90">A newer version is online.</p>
            <Button
              size="sm"
              variant="ghost"
              className="ml-auto h-7 text-[11.5px] text-neon-orange/80 hover:text-neon-orange"
              onClick={onDeferUpdate}
            >
              Later
            </Button>
          </div>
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

function Empty() {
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
    </div>
  );
}
