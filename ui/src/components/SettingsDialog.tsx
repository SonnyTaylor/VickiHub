import { useEffect, useState, type ReactNode } from "react";
import { FolderOpen, Loader2, RotateCcw, Save, Trash2, Wrench } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Separator, Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/pane";
import { Switch } from "@/components/ui/switch";
import { api, type Saved, type ToolsInfo } from "@/lib/api";
import { cn } from "@/lib/utils";

export function SettingsDialog({
  open,
  onOpenChange,
  saved,
  workspace,
  tools,
  mirrors,
  onMirror,
  onSaved,
  onDetectTools,
  onInstallTools,
  busy,
}: {
  open: boolean;
  onOpenChange: (v: boolean) => void;
  saved: Saved | null;
  workspace: string;
  tools: ToolsInfo | null;
  mirrors: Record<string, string>;
  onMirror: (repo: string, mirror: string) => Promise<void>;
  onSaved: (s: Saved) => void;
  onDetectTools: () => void;
  onInstallTools: () => void;
  busy: boolean;
}) {
  const [draft, setDraft] = useState<Saved | null>(saved);
  useEffect(() => {
    if (open) setDraft(saved);
  }, [open, saved]);

  if (!draft) return null;
  const set = <K extends keyof Saved>(k: K, v: Saved[K]) => setDraft({ ...draft, [k]: v });

  async function pickGame() {
    const p = await api.pickFolder("Folder holding game_scarlett_master.exe");
    if (p) set("game_dir", p);
  }
  async function pickInstall() {
    const p = await api.pickFolder("Where projects are downloaded and built");
    if (p) set("install_dir", p);
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[86vh] max-w-[640px] overflow-y-auto">
        <DialogHeader>
          <DialogTitle className="text-[20px]">Settings</DialogTitle>
          <DialogDescription>Where the game lives, how it is run, and the switches for slower PCs.</DialogDescription>
        </DialogHeader>

        <Section title="Folders">
          <Field label="Game files" hint="The folder with game_scarlett_master.exe and its archives.">
            <div className="flex gap-2">
              <Input
                value={draft.game_dir}
                onChange={(e) => set("game_dir", e.target.value)}
                placeholder="C:\Games\MyDump"
                className="font-mono text-[12px]"
              />
              <Button variant="outline" size="icon" onClick={pickGame} title="Browse">
                <FolderOpen className="h-4 w-4" />
              </Button>
            </div>
          </Field>
          <Field label="Install folder" hint={`Projects are downloaded and built here. Now: ${workspace}`}>
            <div className="flex gap-2">
              <Input
                value={draft.install_dir}
                onChange={(e) => set("install_dir", e.target.value)}
                placeholder={workspace}
                className="font-mono text-[12px]"
              />
              <Button variant="outline" size="icon" onClick={pickInstall} title="Browse">
                <FolderOpen className="h-4 w-4" />
              </Button>
              <Tooltip>
                <TooltipTrigger asChild>
                  <Button variant="outline" size="icon" onClick={() => set("install_dir", "")} title="Default">
                    <RotateCcw className="h-4 w-4" />
                  </Button>
                </TooltipTrigger>
                <TooltipContent>Back to the default folder</TooltipContent>
              </Tooltip>
            </div>
          </Field>
        </Section>

        <Separator />

        <Section title="How it runs">
          <Toggle
            label="Series S profile"
            hint="The console profile the projects are tuned for."
            checked={draft.series_s}
            onChange={(v) => set("series_s", v)}
          />
          <Toggle
            label="Borderless fullscreen"
            hint="The game window loses its frame and covers the monitor."
            checked={draft.fullscreen}
            onChange={(v) => set("fullscreen", v)}
          />
          <Toggle
            label="Stop a title before Windows freezes"
            hint="These builds ask for 30-46 GB of memory. At the edge of it the whole desktop stops responding; this closes the game first, so you lose the run and not the session."
            checked={draft.memory_guard}
            onChange={(v) => set("memory_guard", v)}
          />
          <Toggle
            label="The title's own upscaler (FSR)"
            hint="Its pipeline state is AMD-shaped. If a run ends badly right after 'FSR4 ... falling back', turn this off and try again."
            checked={draft.own_upscaler}
            onChange={(v) => set("own_upscaler", v)}
          />
          <Toggle
            label="Press A through the first menus"
            hint="Titles open on screens that need a pad. This presses A (Enter) every two seconds for the first two minutes."
            checked={draft.auto_input}
            onChange={(v) => set("auto_input", v)}
          />
          <Toggle
            label="Update builds by themselves"
            hint="When a newer commit appears, install it while nothing else is running. The previous build is kept, so you can roll back."
            checked={draft.auto_update}
            onChange={(v) => set("auto_update", v)}
          />
          <Field label="Render scale" hint="Series S runs below native; 0.50 is the tested value.">
            <div className="flex items-center gap-3">
              <input
                type="range"
                min={0.25}
                max={1}
                step={0.05}
                value={draft.render_scale}
                onChange={(e) => set("render_scale", Number(e.target.value))}
                className="h-1.5 w-full cursor-pointer appearance-none rounded-full bg-white/10 accent-[hsl(var(--primary))]"
              />
              <span className="w-12 shrink-0 text-right font-mono text-[13px] tabular-nums text-primary">
                {draft.render_scale.toFixed(2)}
              </span>
            </div>
          </Field>
        </Section>

        <Separator />

        <Section title="For slower PCs">
          <Toggle
            label="8 GB graphics card fix"
            hint="Smaller textures, grey stand-ins for the ones that do not fit."
            checked={draft.fix_8gb}
            onChange={(v) => set("fix_8gb", v)}
          />
          <Toggle
            label="Brighter shadows"
            hint="A constant ambient light where ray tracing does not run."
            checked={draft.bright_shadows}
            onChange={(v) => set("bright_shadows", v)}
          />
        </Section>

        <Separator />

        <Section title="Mirrors">
          <p className="text-[11.5px] leading-relaxed text-muted-foreground">
            Repos removed from GitHub still appear in the project list. A mirror of one can be cloned
            in its place — the launcher ships with the ones it knows and uses yours first.
          </p>
          <MirrorRows mirrors={mirrors} onMirror={onMirror} />
        </Section>

        <Separator />

        <Section title="Extras">
          <Field label="Extra switches" hint="One VICTORY_NAME=value per line, for experts.">
            <textarea
              value={draft.extra_env}
              onChange={(e) => set("extra_env", e.target.value)}
              rows={3}
              spellCheck={false}
              placeholder={"VICTORY_LOG=info\nVICTORY_AMBIENT=0.8"}
              className="w-full resize-y rounded-md border border-input bg-black/25 px-3 py-2 font-mono text-[11.5px] text-foreground placeholder:text-muted-foreground/60 focus-visible:border-primary/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/25"
            />
          </Field>
          <div className="flex items-center gap-2 rounded-xl border border-white/[0.07] bg-white/[0.02] px-3 py-2.5">
            {tools?.ready ? (
              <span className="text-[12px] text-neon-green">Git, Rust and the C++ build tools are all there.</span>
            ) : (
              <>
                <span className="text-[12px] text-neon-orange">
                  Missing: {tools?.missing.join(", ") || "checking…"}
                </span>
                <div className="ml-auto flex gap-1">
                  <Button variant="ghost" size="sm" className="h-7 text-[11.5px]" onClick={onDetectTools}>
                    Check again
                  </Button>
                  <Button variant="outline" size="sm" className="h-7 text-[11.5px]" onClick={onInstallTools} disabled={busy}>
                    <Wrench className="h-3.5 w-3.5" /> Install
                  </Button>
                </div>
              </>
            )}
          </div>
        </Section>

        <DialogFooter className="mt-1">
          <Button variant="ghost" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button
            variant="brand"
            onClick={async () => {
              const s = await api.saveSettings(draft);
              onSaved(s);
              onOpenChange(false);
            }}
          >
            <Save className="h-4 w-4" /> Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function MirrorRows({
  mirrors,
  onMirror,
}: {
  mirrors: Record<string, string>;
  onMirror: (repo: string, mirror: string) => Promise<void>;
}) {
  const [repo, setRepo] = useState("");
  const [mirror, setMirror] = useState("");
  const rows = Object.entries(mirrors);
  return (
    <div className="space-y-1.5">
      {rows.length === 0 && (
        <p className="text-[11.5px] text-muted-foreground/70">No mirrors in use.</p>
      )}
      {rows.map(([from, to]) => (
        <div
          key={from}
          className="flex items-center gap-2 rounded-lg border border-white/[0.07] bg-white/[0.02] px-3 py-2"
        >
          <span className="truncate font-mono text-[11px] text-muted-foreground line-through">{from}</span>
          <span className="text-muted-foreground/50">→</span>
          <span className="truncate font-mono text-[11px]">{to}</span>
          <Button
            variant="ghost"
            size="icon"
            className="ml-auto h-6 w-6 shrink-0 text-muted-foreground hover:text-neon-red"
            onClick={() => void onMirror(from, "")}
            title="Stop using this mirror"
          >
            <Trash2 className="h-3 w-3" />
          </Button>
        </div>
      ))}
      <div className="flex gap-2 pt-1">
        <Input
          value={repo}
          onChange={(e) => setRepo(e.target.value)}
          placeholder="owner/gone-repo"
          className="h-8 font-mono text-[11px]"
        />
        <Input
          value={mirror}
          onChange={(e) => setMirror(e.target.value)}
          placeholder="owner/mirror"
          className="h-8 font-mono text-[11px]"
        />
        <Button
          variant="outline"
          size="sm"
          className="h-8 shrink-0 text-[11px]"
          disabled={!repo.trim() || !mirror.trim()}
          onClick={async () => {
            await onMirror(repo.trim(), mirror.trim());
            setRepo("");
            setMirror("");
          }}
        >
          Use
        </Button>
      </div>
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="space-y-3">
      <h3 className="text-[11px] font-bold uppercase tracking-[0.2em] text-muted-foreground/80">{title}</h3>
      {children}
    </div>
  );
}

function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="space-y-1.5">
      <div className="flex items-baseline gap-2">
        <span className="text-[12.5px] font-medium">{label}</span>
        {hint && <span className="text-[11px] text-muted-foreground/70">{hint}</span>}
      </div>
      {children}
    </div>
  );
}

function Toggle({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  hint: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <label className={cn("flex cursor-pointer items-center justify-between gap-4 rounded-xl border px-3.5 py-2.5 transition-colors", checked ? "border-primary/25 bg-primary/[0.06]" : "border-white/[0.07] bg-white/[0.02]")}>
      <span>
        <span className="block text-[12.5px] font-medium">{label}</span>
        <span className="block text-[11px] text-muted-foreground/75">{hint}</span>
      </span>
      <Switch checked={checked} onCheckedChange={onChange} />
    </label>
  );
}

export function FilesDialog({
  open,
  onOpenChange,
  files,
  onChooseFolder,
  onFindGame,
}: {
  open: boolean;
  onOpenChange: (v: boolean) => void;
  files: { dir: string; empty: boolean; ok: boolean; items: { name: string; ok: boolean }[] } | null;
  onChooseFolder: () => void;
  onFindGame: () => void;
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-[560px]">
        <DialogHeader>
          <DialogTitle>Game files</DialogTitle>
          <DialogDescription>Every one of these must be in the folder you chose.</DialogDescription>
        </DialogHeader>

        <p className="break-all rounded-lg border border-white/[0.07] bg-black/25 px-3 py-2 font-mono text-[11px] text-muted-foreground">
          {files?.dir || "no folder chosen"}
        </p>

        {files?.empty && (
          <p className="text-[12px] text-neon-orange">That folder is empty. Is it the right one?</p>
        )}

        <div className="grid grid-cols-2 gap-1.5">
          {(files?.items ?? []).map((f) => (
            <div
              key={f.name}
              className={cn(
                "flex items-center gap-2 rounded-md border px-2.5 py-1.5 font-mono text-[11px]",
                f.ok ? "border-neon-green/20 bg-neon-green/[0.06] text-neon-green/90" : "border-neon-red/20 bg-neon-red/[0.06] text-neon-red/90",
              )}
            >
              <span className="truncate">{f.name}</span>
              <span className="ml-auto shrink-0">{f.ok ? "✓" : "✕"}</span>
            </div>
          ))}
        </div>

        <DialogFooter>
          <Button variant="ghost" onClick={onFindGame}>
            <Loader2 className="h-3.5 w-3.5" /> Find automatically
          </Button>
          <Button variant="brand" onClick={onChooseFolder}>
            <FolderOpen className="h-4 w-4" /> Choose folder
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
