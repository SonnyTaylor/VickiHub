import { CheckCircle2, CircleDot, Download, HardDrive, Play, Zap } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { cn } from "@/lib/utils";
import type { Project, RepoState } from "@/lib/api";

export function gpuVariant(gpu: string) {
  const g = gpu.toLowerCase();
  if (g.includes("nvidia")) return "nvidia" as const;
  if (g.includes("amd") || g.includes("rdna")) return "amd" as const;
  return "outline" as const;
}

export function ProjectRow({
  project,
  selected,
  state,
  forMine,
  onClick,
}: {
  project: Project;
  selected: boolean;
  state?: RepoState;
  /** Made for the card in this machine. */
  forMine?: boolean;
  onClick: () => void;
}) {
  const hasUpdate =
    !!state?.installed && !!state.remote && !!state.built && state.built !== "local" && state.built !== state.remote;

  return (
    <button
      onClick={onClick}
      className={cn(
        "group relative w-full overflow-hidden rounded-xl border px-3.5 py-3 text-left transition-all duration-200",
        selected
          ? "border-primary/50 bg-gradient-to-br from-primary/[0.16] via-primary/[0.06] to-transparent shadow-glow"
          : "border-white/[0.06] bg-white/[0.02] hover:-translate-y-px hover:border-white/15 hover:bg-white/[0.05]",
      )}
    >
      <span
        className={cn(
          "absolute inset-y-2 left-0 w-[3px] rounded-full transition-opacity",
          selected ? "bg-brand-gradient opacity-100" : "opacity-0",
        )}
      />

      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="flex items-center gap-1.5">
            <span className="truncate text-[15px] font-semibold tracking-tight">{project.name}</span>
            {project.local_exe && (
              <HardDrive className="h-3.5 w-3.5 shrink-0 text-neon-teal" aria-label="local build" />
            )}
            {hasUpdate && (
              <span className="flex items-center gap-1 rounded-full bg-neon-orange/15 px-1.5 py-px text-[9.5px] font-bold uppercase tracking-wider text-neon-orange">
                <Download className="h-2.5 w-2.5" /> update
              </span>
            )}
          </div>
          <div className="mt-0.5 truncate font-mono text-[11px] text-muted-foreground/80">{project.repo}</div>
        </div>

        <div className="flex shrink-0 flex-col items-end gap-1">
          <span
            className={cn(
              "font-mono text-[13px] font-semibold tabular-nums",
              project.fps === null
                ? "text-muted-foreground/60"
                : project.fps >= 20
                  ? "text-neon-green"
                  : project.fps >= 8
                    ? "text-neon-orange"
                    : "text-neon-red",
            )}
          >
            {project.fps === null ? "—" : `${Math.round(project.fps)} fps`}
          </span>
          {state?.installed && (
            <span className="flex items-center gap-1 text-[10px] font-medium uppercase tracking-wider text-neon-teal/80">
              <CircleDot className="h-2.5 w-2.5" /> ready
            </span>
          )}
          {state?.last_fps != null && (
            <span
              className="flex items-center gap-1 font-mono text-[10px] text-muted-foreground"
              title={`measured on this PC over ${state.sessions} run${state.sessions === 1 ? "" : "s"}${state.worst_fps != null ? ` · worst ${state.worst_fps.toFixed(1)} fps` : ""}${state.best_fps != null ? ` · best ${state.best_fps.toFixed(1)} fps` : ""}`}
            >
              <Play className="h-2.5 w-2.5" />
              {state.last_fps.toFixed(1)}
            </span>
          )}
        </div>
      </div>

      <div className="mt-2 flex flex-wrap items-center gap-1.5">
        {forMine && (
          <span title="Made for the graphics card in this PC">
            <Badge variant="verified">yours</Badge>
          </span>
        )}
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
        {project.no_repo && (
          <span title={project.note ?? "PortWatch lists this build, but its code is offline — nothing to clone"}>
            <Badge variant="outline">no repo</Badge>
          </span>
        )}
        {project.custom && <Badge variant="pink">custom</Badge>}
        {project.render !== null && (
          <span className="ml-auto flex items-center gap-1 font-mono text-[10px] text-muted-foreground/70">
            <Zap className="h-2.5 w-2.5" />
            {Math.round(project.render)} ms
          </span>
        )}
      </div>
    </button>
  );
}
