import { useState } from "react";
import type { RefObject } from "react";
import { Cpu, HardDrive, Loader2, Plus, Puzzle, Radar, RefreshCw, Save, Search, Settings as SettingsIcon, Trash2, Wrench } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ProjectRow } from "@/components/ProjectRow";
import { cn } from "@/lib/utils";
import type { GpuInfo, Project, RepoState, ToolsInfo } from "@/lib/api";

const FILTERS = ["All", "NVIDIA", "AMD", "Verified"];

export function Sidebar({
  projects,
  selected,
  states,
  loading,
  error,
  tools,
  onSelect,
  onRefresh,
  onAddCustom,
  onAddLocal,
  onSettings,
  onScan,
  scanning,
  searchRef,
  onOpenMods,
  onOpenSaves,
  modCount,
  gpu,
  onRemoveCustom,
  onInstallTools,
}: {
  projects: Project[];
  selected: string | null;
  states: Record<string, RepoState>;
  loading: boolean;
  error: string | null;
  tools: ToolsInfo | null;
  onSelect: (repo: string | null) => void;
  onRefresh: () => void;
  onAddCustom: (link: string) => Promise<void>;
  onAddLocal: () => Promise<void>;
  onSettings: () => void;
  onScan: () => void;
  scanning: boolean;
  onOpenMods: () => void;
  onOpenSaves: () => void;
  modCount: number;
  gpu: GpuInfo | null;
  searchRef?: RefObject<HTMLInputElement>;
  onRemoveCustom: (repo: string) => void;
  onInstallTools: () => void;
}) {
  const [filter, setFilter] = useState("All");
  const [query, setQuery] = useState("");
  const [link, setLink] = useState("");
  const [addError, setAddError] = useState<string | null>(null);

  // The vendor of the card in this machine, if it was found.
  const mine = gpu?.vendor ?? "";
  const forMine = (p: Project) =>
    !!mine && p.gpu.some((g) => g.toLowerCase().includes(mine) || (mine === "amd" && /rdna|radeon/i.test(g)));

  /**
   * Best for this machine first.
   *
   * PortWatch's order is theirs; it does not know the card in this PC or what a
   * build actually did here. What a run measured on this PC beats what a project
   * advertises, a build made for this card beats one made for someone else's, and
   * PortWatch's own order settles the rest.
   */
  const rank = (p: Project, index: number) => {
    // A build nobody can install is not a candidate, however fast it claims to be
    // - unless it is already installed here, in which case it still plays.
    const usable = p.local_exe || !p.no_repo || states[p.repo]?.installed;
    if (!usable) return -1;
    const measured = states[p.repo]?.last_fps ?? null;
    const fps = measured ?? p.fps ?? 0;
    const suited = forMine(p) ? 1.2 : p.gpu.length === 0 ? 1.05 : 1;
    const known = measured !== null ? 1 : 0.9; // a number this PC produced counts for more
    return fps * suited * known;
  };

  const shown = projects
    .map((p, index) => ({ p, index }))
    .filter(({ p }) => {
    const q = query.trim().toLowerCase();
    if (q && !`${p.name} ${p.repo}`.toLowerCase().includes(q)) return false;
    if (filter === "Mine") return forMine(p) || p.gpu.length === 0;
    if (filter === "NVIDIA") return p.gpu.some((g) => g.toLowerCase().includes("nvidia"));
    if (filter === "AMD") return p.gpu.some((g) => /amd|rdna/i.test(g));
    if (filter === "Verified") return p.verified;
    return true;
    })
    .sort((a, b) => rank(b.p, b.index) - rank(a.p, a.index) || a.index - b.index)
    .map(({ p }) => p);

  async function add() {
    const v = link.trim();
    if (!v) return;
    try {
      setAddError(null);
      await onAddCustom(v);
      setLink("");
    } catch (e) {
      setAddError(String(e));
    }
  }

  return (
    <aside className="glass m-3 mr-0 flex w-[382px] shrink-0 flex-col overflow-hidden rounded-2xl">
      <div className="px-5 pb-3 pt-4">
        <div className="flex items-center gap-3">
          <Logo />
          <div className="min-w-0">
            <h1 className="text-gradient text-[25px] font-extrabold leading-none tracking-tight">VICKIHUB</h1>
            <p className="mt-1 text-[10px] font-semibold uppercase tracking-[0.22em] text-muted-foreground">
              community launcher
            </p>
          </div>
          <Button
            variant="ghost"
            size="icon"
            className="ml-auto h-9 w-9 shrink-0"
            title="Settings"
            onClick={onSettings}
          >
            <SettingsIcon className="h-4 w-4" />
          </Button>
        </div>
      </div>

      <div className="hairline mx-5" />

      <div className="space-y-2.5 px-5 py-4">
        <div className="flex gap-2">
          <div className="relative flex-1">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-muted-foreground" />
            <Input
              ref={searchRef}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search projects"
              className="h-9 pl-9 text-[13px]"
            />
          </div>
          <Button variant="outline" size="icon" className="h-9 w-9" onClick={onRefresh} title="Refresh the list">
            <RefreshCw className={cn("h-4 w-4", loading && "animate-spin")} />
          </Button>
        </div>

        <div className="flex flex-wrap gap-1.5">
          {[...(mine ? ["Mine"] : []), ...FILTERS].map((f) => (
            <button
              key={f}
              onClick={() => setFilter(f)}
              title={f === "Mine" ? `Made for your ${gpu?.name ?? "card"}` : undefined}
              className={cn(
                "rounded-full border px-2.5 py-1 text-[11px] font-semibold uppercase tracking-wider transition-all",
                filter === f
                  ? "border-transparent bg-brand-gradient text-black shadow-[0_8px_24px_-10px_hsl(330_100%_64%_/_0.9)]"
                  : "border-white/10 text-muted-foreground hover:border-white/25 hover:text-foreground",
              )}
            >
              {f}
            </button>
          ))}
        </div>

        <div className="flex gap-2">
          <Input
            value={link}
            onChange={(e) => setLink(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && add()}
            placeholder="any git host / owner / name"
            className="h-9 font-mono text-[12px]"
          />
          <Button variant="secondary" size="sm" className="h-9 shrink-0 px-3" onClick={add}>
            <Plus className="h-3.5 w-3.5" /> Add
          </Button>
          <Button
            variant="outline"
            size="icon"
            className="h-9 w-9 shrink-0"
            title="Add a build already on this PC"
            onClick={async () => {
              try {
                setAddError(null);
                await onAddLocal();
              } catch (e) {
                setAddError(String(e));
              }
            }}
          >
            <HardDrive className="h-3.5 w-3.5" />
          </Button>
        </div>
        {(addError || error) && (
          <p className="rounded-md border border-neon-red/25 bg-neon-red/10 px-2.5 py-1.5 text-[11.5px] text-neon-red">
            {addError ?? error}
          </p>
        )}
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto overflow-x-hidden px-5">
        <div className="space-y-2 pb-4">
          {loading && projects.length === 0 && (
            <div className="flex items-center justify-center gap-2 py-10 text-sm text-muted-foreground">
              <Loader2 className="h-4 w-4 animate-spin" /> Reading PortWatch…
            </div>
          )}
          {!loading && shown.length === 0 && (
            <p className="py-10 text-center text-sm text-muted-foreground">Nothing here matches.</p>
          )}
          {shown.map((p) => (
            <div key={p.repo} className="group/row relative">
              <ProjectRow
                project={p}
                selected={selected === p.repo}
                state={states[p.repo]}
                forMine={forMine(p)}
                onClick={() => onSelect(p.repo)}
              />
              {p.custom && (
                <button
                  onClick={() => onRemoveCustom(p.repo)}
                  title="Remove this link"
                  className="absolute right-2 top-2 rounded-md bg-black/60 p-1.5 text-muted-foreground opacity-0 transition-opacity hover:text-neon-red group-hover/row:opacity-100"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          ))}
        </div>
      </div>

      {gpu?.name && (
        <div className="flex items-center gap-1.5 border-t border-white/[0.06] px-4 py-2 text-[10.5px] text-muted-foreground/80">
          <Cpu className="h-3 w-3 shrink-0" />
          <span className="truncate" title={`${gpu.name}${gpu.vram_gb ? ` · ${gpu.vram_gb} GB` : ""}`}>
            {gpu.name}
            {gpu.vram_gb ? ` · ${gpu.vram_gb} GB` : ""}
          </span>
        </div>
      )}

      <div className="grid grid-cols-2 gap-1.5 border-t border-white/[0.06] px-4 py-2.5">
        <Button
          variant="ghost"
          size="sm"
          className="h-8 justify-start gap-1.5 px-2 text-[11px] text-muted-foreground hover:text-foreground"
          onClick={onScan}
          disabled={scanning}
          title="Find victory.exe builds already on this PC (no download, no build)"
        >
          {scanning ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Radar className="h-3.5 w-3.5" />}
          Scan
        </Button>
        <Button
          variant="ghost"
          size="sm"
          className="h-8 justify-start gap-1.5 px-2 text-[11px] text-muted-foreground hover:text-foreground"
          onClick={onOpenMods}
          title="Mod repos: clones, steps and their READMEs"
        >
          <Puzzle className="h-3.5 w-3.5" />
          Mods{modCount > 0 ? ` (${modCount})` : ""}
        </Button>
        <Button
          variant="ghost"
          size="sm"
          className="col-span-2 h-8 justify-start gap-1.5 px-2 text-[11px] text-muted-foreground hover:text-foreground"
          onClick={onOpenSaves}
          title="Save profile, snapshots and isolated builds"
        >
          <Save className="h-3.5 w-3.5" />
          Saves, snapshots & profiles
        </Button>
      </div>

      {tools && !tools.ready && (
        <div className="border-t border-white/[0.07] bg-neon-orange/[0.06] px-5 py-3">
          <p className="text-[11.5px] leading-relaxed text-neon-orange">
            To install projects you need {tools.missing.join(", ")}.
          </p>
          <Button size="sm" variant="outline" className="mt-2 h-8 w-full" onClick={onInstallTools}>
            <Wrench className="h-3.5 w-3.5" /> Install missing tools
          </Button>
        </div>
      )}
    </aside>
  );
}

function Logo() {
  return (
    <div className="relative flex h-11 w-11 items-center justify-center rounded-xl bg-brand-gradient shadow-[0_14px_36px_-14px_hsl(330_100%_64%_/_0.95)]">
      <svg viewBox="0 0 24 24" className="h-6 w-6" fill="none" stroke="black" strokeWidth="3.2" strokeLinecap="round" strokeLinejoin="round">
        <path d="M4 5l8 14 8-14" />
      </svg>
    </div>
  );
}
