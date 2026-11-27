import {
  AlertCircle,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Download,
  FolderOpen,
  FolderPlus,
  FolderSearch,
  Gamepad2,
  Play,
  RotateCw,
  Save,
  TerminalSquare,
  Trash2,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/pane";
import { cn } from "@/lib/utils";
import type { Dump, FilesCheck, Project, RepoState } from "@/lib/api";

/**
 * The strip under the detail pane: which game folder is in use, whether its
 * files are there, and the things a player does — install, play, uninstall.
 *
 * The left half is allowed to shrink (`min-w-0` everywhere down to the path) so
 * a long folder name truncates instead of pushing the buttons under each other.
 */
export function ActionBar({
  project,
  state,
  files,
  dumps,
  busy,
  stage,
  logOpen,
  onToggleLog,
  onInstall,
  onPlay,
  onUninstall,
  onChooseFolder,
  onAddDump,
  onPickDump,
  onFindGame,
  onShowFiles,
  onOpenSaves,
  onOpenPad,
}: {
  project: Project | null;
  state?: RepoState;
  files: FilesCheck | null;
  dumps: Dump[];
  busy: boolean;
  stage: string;
  logOpen: boolean;
  onToggleLog: () => void;
  onInstall: () => void;
  onPlay: () => void;
  onUninstall: () => void;
  onChooseFolder: () => void;
  onAddDump: () => void;
  onPickDump: (dir: string) => void;
  onFindGame: () => void;
  onShowFiles: () => void;
  onOpenSaves: () => void;
  onOpenPad: () => void;
}) {
  const installed = !!state?.installed;
  const hasUpdate =
    installed &&
    state?.kind === "built" &&
    !!state?.remote &&
    !!state?.built &&
    state.built !== state.remote;
  const builtHere = state?.kind === "built";

  const label = busy ? stage || "Working…" : hasUpdate ? "Update" : installed && builtHere ? "Rebuild" : "Install";

  const activeDump = dumps.find((d) => d.dir === files?.dir);

  return (
    <div className="glass relative flex items-center gap-3 overflow-hidden rounded-2xl py-2.5 pl-3.5 pr-3">
      {/* game folder + files */}
      <div className="flex min-w-0 items-center gap-2">
        {files?.ok ? (
          <CheckCircle2 className="h-4 w-4 shrink-0 text-neon-green" />
        ) : (
          <AlertCircle className="h-4 w-4 shrink-0 text-neon-red" />
        )}

        <div className="flex min-w-0 flex-col">
          <button
            onClick={onShowFiles}
            className={cn(
              "flex items-center gap-1 self-start text-[12px] font-semibold transition-colors",
              files?.ok ? "text-neon-green hover:text-neon-green/80" : "text-neon-red hover:text-neon-red/80",
            )}
          >
            {files?.ok ? "Game files found" : "Game files not found"}
            <ChevronUp className="h-3 w-3" />
          </button>

          <div className="flex min-w-0 items-center gap-1">
            {dumps.length > 0 ? (
              <select
                value={activeDump?.dir ?? files?.dir ?? ""}
                onChange={(e) => onPickDump(e.target.value)}
                title={files?.dir || "game folder in use"}
                className="max-w-[168px] min-w-0 truncate rounded border border-white/10 bg-black/30 px-1.5 py-px text-[10.5px] font-medium text-foreground/90 focus:border-primary/50 focus:outline-none"
              >
                {!activeDump && <option value={files?.dir ?? ""}>{files?.dir || "no folder chosen"}</option>}
                {dumps.map((d) => (
                  <option key={d.dir} value={d.dir}>
                    {d.name}
                  </option>
                ))}
              </select>
            ) : null}
            <span
              className="min-w-0 flex-1 truncate font-mono text-[10px] text-muted-foreground/70"
              title={files?.dir || "no folder chosen"}
            >
              {files?.dir || "no folder chosen"}
            </span>
          </div>
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-0.5">
        <IconButton label="Choose another game folder" onClick={onChooseFolder}>
          <FolderOpen className="h-3.5 w-3.5" />
        </IconButton>
        <IconButton label="Keep another game folder (a mod's mirror, for instance)" onClick={onAddDump}>
          <FolderPlus className="h-3.5 w-3.5" />
        </IconButton>
        <IconButton label="Look for the game on every drive" onClick={onFindGame}>
          <FolderSearch className="h-3.5 w-3.5" />
        </IconButton>
        <IconButton label="Saves, snapshots and profiles" onClick={onOpenSaves}>
          <Save className="h-3.5 w-3.5" />
        </IconButton>
      </div>

      <div className="ml-auto flex shrink-0 items-center gap-1.5">
        <IconButton label="Pad: press buttons in the running title" onClick={onOpenPad}>
          <Gamepad2 className="h-4 w-4" />
        </IconButton>
        <IconButton label={logOpen ? "Hide the log" : "Show the log"} onClick={onToggleLog} active={logOpen}>
          <TerminalSquare className="h-4 w-4" />
        </IconButton>

        {installed && !hasUpdate && (
          <Button
            variant="brand"
            size="lg"
            className="h-10 min-w-[104px] px-5"
            disabled={!project || busy || !files?.ok}
            onClick={onPlay}
          >
            <Play className="h-4 w-4" /> PLAY
          </Button>
        )}

        {!(installed && !hasUpdate) ? (
          <Button
            variant="brand"
            size="lg"
            className="h-10 min-w-[116px] px-5"
            disabled={!project || busy || !!project?.local_exe || !!project?.no_repo}
            title={project?.no_repo ? "PortWatch lists this build, but its code is offline" : undefined}
            onClick={onInstall}
          >
            <Download className={cn("h-4 w-4", busy && "animate-pulse")} />
            {label.toUpperCase()}
          </Button>
        ) : (
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="outline"
                size="icon"
                className="h-10 w-10"
                disabled={!project || busy || !!project?.local_exe}
                onClick={onInstall}
              >
                <RotateCw className={cn("h-4 w-4", busy && "animate-spin")} />
              </Button>
            </TooltipTrigger>
            <TooltipContent>Rebuild from the source (keeps the current build)</TooltipContent>
          </Tooltip>
        )}

        {installed && builtHere && (
          <IconButton label="Uninstall (saves stay)" onClick={onUninstall} disabled={busy} danger>
            <Trash2 className="h-4 w-4" />
          </IconButton>
        )}
      </div>

      {busy && stage ? (
        <span className="pointer-events-none absolute bottom-0 left-0 h-px w-full animate-shimmer bg-[linear-gradient(90deg,transparent,hsl(var(--primary)),transparent)] bg-[length:200%_100%]" />
      ) : null}
    </div>
  );
}

function IconButton({
  children,
  label,
  onClick,
  disabled,
  active,
  danger,
}: {
  children: React.ReactNode;
  label: string;
  onClick: () => void;
  disabled?: boolean;
  active?: boolean;
  danger?: boolean;
}) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <button
          onClick={onClick}
          disabled={disabled}
          className={cn(
            "flex h-8 w-8 items-center justify-center rounded-md text-muted-foreground transition-colors",
            "hover:bg-white/[0.07] hover:text-foreground disabled:opacity-40",
            active && "bg-white/[0.07] text-foreground",
            danger && "hover:text-neon-red",
          )}
        >
          {children}
        </button>
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  );
}
