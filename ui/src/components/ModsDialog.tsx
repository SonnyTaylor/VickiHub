import { useEffect, useState } from "react";
import { AlertTriangle, ExternalLink, Loader2, Play, Puzzle, Trash2 } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Separator } from "@/components/ui/pane";
import { api, type ModEntry, type ModInfo } from "@/lib/api";

/**
 * Mod repos. They are all different shapes — this one patches archives and
 * builds a mirror folder, that one adds a splash and an icon — so instead of
 * pretending otherwise, the window shows what the repo says and the steps its
 * layout or its `vickihub.json` offer, and runs them only when asked.
 */
export function ModsDialog({
  open,
  onOpenChange,
  mods,
  onMods,
  onLog,
}: {
  open: boolean;
  onOpenChange: (v: boolean) => void;
  mods: ModEntry[];
  onMods: (m: ModEntry[]) => void;
  onLog: (line: string) => void;
}) {
  const [infos, setInfos] = useState<Record<string, ModInfo>>({});
  const [readmes, setReadmes] = useState<Record<string, string>>({});
  const [link, setLink] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<{ repo: string; step: string; name: string; cmd: string } | null>(null);

  useEffect(() => {
    if (!open) return;
    (async () => {
      for (const m of mods) {
        try {
          if (!infos[m.repo]) setInfos((s) => ({ ...s, [m.repo]: undefined as unknown as ModInfo }));
          const info = await api.modInfo(m.repo);
          setInfos((s) => ({ ...s, [m.repo]: info }));
        } catch {
          /* a mod whose folder went away */
        }
      }
    })();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, mods.length]);

  async function add() {
    const v = link.trim();
    if (!v) return;
    setBusy("add");
    setError(null);
    try {
      const info = await api.addMod(v);
      setInfos((s) => ({ ...s, [info.repo]: info }));
      const next = [...mods.filter((m) => m.repo !== info.repo), { name: info.name, repo: info.repo }];
      onMods(next);
      setLink("");
      onLog(`== added mod ${info.repo}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  async function readme(repo: string) {
    if (readmes[repo] !== undefined) {
      setReadmes((s) => ({ ...s, [repo]: "" }));
      return;
    }
    const text = await api.modReadme(repo);
    setReadmes((s) => ({ ...s, [repo]: text }));
  }

  async function remove(repo: string) {
    const next = await api.removeMod(repo);
    onMods(next);
    setInfos((s) => {
      const c = { ...s };
      delete c[repo];
      return c;
    });
  }

  return (
    <>
      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogContent className="max-h-[86vh] max-w-[720px] overflow-y-auto">
          <DialogHeader>
            <DialogTitle className="text-[20px]">Mods</DialogTitle>
            <DialogDescription>
              Added by repo link and cloned into the launcher's <code className="font-mono text-[11px]">mods</code>{" "}
              folder. Nothing here runs by itself.
            </DialogDescription>
          </DialogHeader>

          <div className="flex gap-2">
            <Input
              value={link}
              onChange={(e) => setLink(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && add()}
              placeholder="github.com/neverresetbr/iconicpink-blue"
              className="h-9 font-mono text-[12px]"
            />
            <Button variant="secondary" size="sm" className="h-9 shrink-0" onClick={add} disabled={busy === "add"}>
              {busy === "add" ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Puzzle className="h-3.5 w-3.5" />} Add
            </Button>
          </div>
          {error && (
            <p className="rounded-md border border-neon-red/25 bg-neon-red/10 px-3 py-2 text-[11.5px] text-neon-red">
              {error}
            </p>
          )}

          {mods.length === 0 && (
            <p className="py-6 text-center text-[12.5px] text-muted-foreground">
              No mods yet. Try <span className="font-mono">github.com/neverresetbr/iconicpink-blue</span>.
            </p>
          )}

          {mods.map((m) => {
            const info = infos[m.repo];
            const showReadme = readmes[m.repo] !== undefined && readmes[m.repo] !== "";
            return (
              <div key={m.repo} className="rounded-xl border border-white/[0.08] bg-white/[0.02] p-3.5">
                <div className="flex items-start gap-2">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="text-[14px] font-semibold">{m.name}</span>
                      {info && !info.declarado && (
                        <Badge variant="orange" title="Steps guessed from the repo's layout">
                          guessed steps
                        </Badge>
                      )}
                      {info?.declarado && <Badge variant="verified">vickihub.json</Badge>}
                    </div>
                    <p className="font-mono text-[10.5px] text-muted-foreground/80">{m.repo}</p>
                  </div>
                  <div className="ml-auto flex shrink-0 gap-1">
                    <Button variant="ghost" size="sm" className="h-8 text-[11.5px]" onClick={() => void readme(m.repo)}>
                      <ExternalLink className="h-3.5 w-3.5" /> README
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      className="h-8 w-8 text-muted-foreground hover:text-neon-red"
                      onClick={() => void remove(m.repo)}
                      title="Remove this mod (deletes its download)"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                </div>

                {info && info.steps.length > 0 && (
                  <div className="mt-2.5 space-y-1.5">
                    {info.steps.map((s) => (
                      <div
                        key={s.id}
                        className="flex items-start gap-2 rounded-lg border border-white/[0.06] bg-black/20 px-3 py-2"
                      >
                        <div className="min-w-0">
                          <p className="text-[12px] font-medium">{s.name}</p>
                          {s.note && <p className="mt-0.5 text-[10.5px] leading-relaxed text-muted-foreground/80">{s.note}</p>}
                          <p className="mt-1 break-all font-mono text-[10px] text-muted-foreground/60">{s.cmd}</p>
                        </div>
                        <Button
                          size="sm"
                          variant="outline"
                          className="ml-auto h-7 shrink-0 text-[11px]"
                          onClick={() => setConfirm({ repo: m.repo, step: s.id, name: s.name, cmd: s.cmd })}
                        >
                          <Play className="h-3 w-3" /> Run
                        </Button>
                      </div>
                    ))}
                  </div>
                )}

                {info && info.steps.length === 0 && (
                  <p className="mt-2 text-[11.5px] text-muted-foreground">
                    No step this launcher knows how to run. Read the README for this one.
                  </p>
                )}

                {showReadme && (
                  <>
                    <Separator className="my-2.5" />
                    <pre className="max-h-[220px] overflow-auto whitespace-pre-wrap rounded-lg bg-black/30 p-3 font-mono text-[10.5px] leading-relaxed text-muted-foreground">
                      {readmes[m.repo]}
                    </pre>
                  </>
                )}
              </div>
            );
          })}
        </DialogContent>
      </Dialog>

      <Dialog open={!!confirm} onOpenChange={(v) => !v && setConfirm(null)}>
        <DialogContent className="max-w-[540px]">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2">
              <AlertTriangle className="h-5 w-5 text-neon-orange" /> Run a script from a mod?
            </DialogTitle>
            <DialogDescription>
              This runs code written by whoever made the mod, on your PC, with your permissions. Only do it for a mod you
              trust — and read its README first.
            </DialogDescription>
          </DialogHeader>
          <p className="rounded-lg border border-white/[0.07] bg-black/30 px-3 py-2 font-mono text-[11px] text-muted-foreground">
            {confirm?.cmd}
          </p>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setConfirm(null)}>
              Cancel
            </Button>
            <Button
              variant="brand"
              onClick={() => {
                if (!confirm) return;
                void api.runModStep(confirm.repo, confirm.step).catch((e) => onLog(`ERROR: ${e}`));
                setConfirm(null);
                onOpenChange(false);
              }}
            >
              <Play className="h-4 w-4" /> Run it
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </>
  );
}
