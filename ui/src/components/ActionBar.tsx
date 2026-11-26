import { AlertCircle, CheckCircle2, ChevronDown, ChevronUp, Download, FolderSearch, Play, TerminalSquare, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import type { FilesCheck, Project, RepoState } from "@/lib/api";

/**
 * The strip under the detail pane: whether the game files are there, and the
 * three things a player does — install, play, uninstall.
 */
export function ActionBar({
  project,
  state,
  files,
  busy,
  stage,
  logOpen,
  onToggleLog,
  onInstall,
  onPlay,
  onUninstall,
  onChooseFolder,
  onFindGame,
  onShowFiles,
}: {
  project: Project | null;
  state?: RepoState;
  files: FilesCheck | null;
  busy: boolean;
  stage: string;
  logOpen: boolean;
  onToggleLog: () => void;
  onInstall: () => void;
  onPlay: () => void;
  onUninstall: () => void;
  onChooseFolder: () => void;
  onFindGame: () => void;
  onShowFiles: () => void;
}) {
  const installed = !!state?.installed;
  const hasUpdate =
    installed && !!state?.remote && !!state?.built && state.built !== "local" && state.built !== state.remote;

  const label = busy ? stage || "Working…" : hasUpdate ? "Update" : installed ? "Reinstall" : "Install";

  return (
    <div className="glass flex items-center gap-3 rounded-2xl px-4 py-3">
      <div className="flex min-w-0 flex-1 items-center gap-2.5">
        {files?.ok ? (
          <CheckCircle2 className="h-4 w-4 shrink-0 text-neon-green" />
        ) : (
          <AlertCircle className="h-4 w-4 shrink-0 text-neon-red" />
        )}
        <div className="min-w-0">
          <button
            onClick={onShowFiles}
            className={cn(
              "flex items-center gap-1.5 text-[12.5px] font-semibold transition-colors",
              files?.ok ? "text-neon-green hover:text-neon-green/80" : "text-neon-red hover:text-neon-red/80",
            )}
          >
            {files?.ok ? "Game files found" : "Game files not found"}
            <ChevronUp className="h-3 w-3" />
          </button>
          <p className="truncate font-mono text-[10.5px] text-muted-foreground/70">
            {files?.dir || "no folder chosen"}
          </p>
        </div>
        <div className="ml-2 flex shrink-0 items-center gap-1">
          <Button variant="ghost" size="sm" className="h-7 px-2 text-[11.5px]" onClick={onChooseFolder}>
            Browse
          </Button>
          <Button variant="ghost" size="sm" className="h-7 px-2 text-[11.5px]" onClick={onFindGame}>
            <FolderSearch className="h-3.5 w-3.5" /> Find
          </Button>
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-2">
        <Button variant="ghost" size="sm" className="h-9 gap-1.5 text-[12px]" onClick={onToggleLog}>
          <TerminalSquare className="h-4 w-4" />
          {logOpen ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronUp className="h-3.5 w-3.5" />}
        </Button>

        {installed && !hasUpdate && (
          <Button
            variant="brand"
            size="lg"
            className="min-w-[130px]"
            disabled={!project || busy || !files?.ok}
            onClick={onPlay}
          >
            <Play className="h-4 w-4" /> PLAY
          </Button>
        )}

        <Button
          variant={installed && !hasUpdate ? "outline" : "brand"}
          size="lg"
          className={cn("min-w-[130px]", installed && !hasUpdate && "min-w-0")}
          disabled={!project || busy || !!project?.local_exe}
          onClick={onInstall}
        >
          <Download className={cn("h-4 w-4", busy && "animate-pulse")} />
          {label.toUpperCase()}
        </Button>

        {installed && !project?.local_exe && (
          <Button variant="ghost" size="icon" className="text-muted-foreground hover:text-neon-red" onClick={onUninstall} disabled={busy}>
            <Trash2 className="h-4 w-4" />
          </Button>
        )}
      </div>
    </div>
  );
}
