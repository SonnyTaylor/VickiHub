import { useEffect, useState } from "react";
import { Archive, FolderOpen, HardDriveDownload, RotateCcw, ShieldCheck, Trash2 } from "lucide-react";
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
import { api, type Project, type SavesInfo } from "@/lib/api";
import { cn } from "@/lib/utils";

const kb = (n: number) => (n < 1024 ? `${n} B` : n < 1024 * 1024 ? `${(n / 1024).toFixed(0)} KB` : `${(n / 1048576).toFixed(1)} MB`);

const when = (epoch: number) =>
  epoch === 0
    ? "never"
    : new Date(epoch * 1000).toLocaleString(undefined, {
        day: "2-digit",
        month: "short",
        hour: "2-digit",
        minute: "2-digit",
      });

/**
 * Saves, which are the one thing here that cannot be re-downloaded.
 *
 * VIctory writes a build's saves into `VICTORY_DATA_DIR`, and every launcher in
 * this space names that folder after the build — so swapping builds used to
 * mean starting over. This window keeps one shared profile (with snapshots
 * before every launch and update), and can isolate a single build instead.
 */
export function SavesDialog({
  open,
  onOpenChange,
  project,
  installed,
  onLog,
}: {
  open: boolean;
  onOpenChange: (v: boolean) => void;
  project: Project | null;
  installed: Project[];
  onLog: (line: string) => void;
}) {
  const [info, setInfo] = useState<SavesInfo | null>(null);
  const [profile, setProfile] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    void api.saves().then((s) => {
      setInfo(s);
      setProfile(s.profile);
    });
  }, [open]);

  const isolated = (repo: string) => info?.isolated.includes(repo) ?? false;

  async function guard(fn: () => Promise<SavesInfo>) {
    try {
      setError(null);
      setInfo(await fn());
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[86vh] max-w-[680px] overflow-y-auto">
        <DialogHeader>
          <DialogTitle className="text-[20px]">Saves</DialogTitle>
          <DialogDescription>
            One profile shared by every build, snapshotted before each launch and each update.
          </DialogDescription>
        </DialogHeader>

        {info && (
          <>
            <div className="rounded-xl border border-white/[0.07] bg-white/[0.02] px-4 py-3">
              <div className="flex items-start justify-between gap-3">
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <ShieldCheck className="h-4 w-4 text-neon-teal" />
                    <span className="text-[13px] font-semibold">Profile “{info.profile}”</span>
                    <Badge variant="outline">{info.files} files</Badge>
                    <Badge variant="outline">{kb(info.size)}</Badge>
                  </div>
                  <p className="mt-1 break-all font-mono text-[10.5px] text-muted-foreground/80">{info.dir}</p>
                  <p className="mt-0.5 text-[11px] text-muted-foreground/70">last saved {when(info.last_write)}</p>
                </div>
                <div className="flex shrink-0 gap-1">
                  <Button variant="outline" size="sm" className="h-8" onClick={() => void api.openSaves()}>
                    <FolderOpen className="h-3.5 w-3.5" /> Open
                  </Button>
                  <Button
                    variant="brand"
                    size="sm"
                    className="h-8"
                    disabled={!project}
                    onClick={() => project && guard(() => api.backupSaves(project.repo))}
                  >
                    <Archive className="h-3.5 w-3.5" /> Backup now
                  </Button>
                </div>
              </div>
            </div>

            <div className="flex items-end gap-2">
              <div className="flex-1">
                <label className="text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground/80">
                  Profile name
                </label>
                <Input
                  value={profile}
                  onChange={(e) => setProfile(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && guard(() => api.setSaveProfile(profile))}
                  className="mt-1 h-9 font-mono text-[12px]"
                  placeholder="main"
                />
              </div>
              <Button variant="secondary" size="sm" className="h-9" onClick={() => guard(() => api.setSaveProfile(profile))}>
                Use profile
              </Button>
            </div>

            {info.profiles.length > 1 && (
              <div className="flex flex-wrap gap-1.5">
                {info.profiles.map(([name, size]) => (
                  <button
                    key={name}
                    onClick={() => {
                      setProfile(name);
                      void guard(() => api.setSaveProfile(name));
                    }}
                    className={cn(
                      "rounded-full border px-2.5 py-1 text-[11px] transition-colors",
                      name === info.profile
                        ? "border-primary/50 bg-primary/10 text-primary"
                        : "border-white/10 text-muted-foreground hover:border-white/25 hover:text-foreground",
                    )}
                  >
                    {name} · {kb(size)}
                  </button>
                ))}
              </div>
            )}

            {info.strays.length > 0 && (
              <>
                <Separator />
                <div>
                  <h3 className="text-[11px] font-bold uppercase tracking-[0.2em] text-neon-orange/90">
                    Saves from single builds
                  </h3>
                  <p className="mt-1 text-[11.5px] text-muted-foreground">
                    These were left in the old per-build folders. Copy one into “{info.profile}” and it will follow you
                    between builds.
                  </p>
                  <div className="mt-2 space-y-1.5">
                    {info.strays.map(([label, dir, size]) => (
                      <div key={dir} className="flex items-center gap-2 rounded-lg border border-white/[0.07] bg-white/[0.02] px-3 py-2">
                        <span className="truncate font-mono text-[11px] text-muted-foreground">{label}</span>
                        <Badge variant="outline">{kb(size)}</Badge>
                        <Button
                          size="sm"
                          variant="outline"
                          className="ml-auto h-7 text-[11px]"
                          onClick={() => guard(() => api.adoptSaves(dir))}
                        >
                          <HardDriveDownload className="h-3 w-3" /> Adopt
                        </Button>
                      </div>
                    ))}
                  </div>
                </div>
              </>
            )}

            <Separator />

            <div>
              <h3 className="text-[11px] font-bold uppercase tracking-[0.2em] text-muted-foreground/80">Snapshots</h3>
              {info.backups.length === 0 ? (
                <p className="mt-2 text-[12px] text-muted-foreground">None yet — one is taken on every launch.</p>
              ) : (
                <div className="mt-2 space-y-1.5">
                  {info.backups.map((b) => (
                    <div key={b.path} className="flex items-center gap-2 rounded-lg border border-white/[0.07] bg-white/[0.02] px-3 py-2">
                      <span className="font-mono text-[11.5px]">{when(b.at)}</span>
                      <Badge variant="outline">{kb(b.size)}</Badge>
                      <div className="ml-auto flex gap-1">
                        <Button
                          size="sm"
                          variant="ghost"
                          className="h-7 text-[11px]"
                          onClick={() => guard(() => api.restoreBackup(b.path))}
                        >
                          <RotateCcw className="h-3 w-3" /> Restore
                        </Button>
                        <Button
                          size="icon"
                          variant="ghost"
                          className="h-7 w-7 text-muted-foreground hover:text-neon-red"
                          onClick={() => guard(() => api.deleteBackup(b.path))}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>

            {installed.length > 0 && (
              <>
                <Separator />
                <div>
                  <h3 className="text-[11px] font-bold uppercase tracking-[0.2em] text-muted-foreground/80">
                    Give a build its own saves
                  </h3>
                  <p className="mt-1 text-[11.5px] text-muted-foreground">
                    For trying a fork without letting it near the real save. Everything else keeps sharing “{info.profile}”.
                  </p>
                  <div className="mt-2 space-y-1.5">
                    {installed.map((p) => (
                      <label
                        key={p.repo}
                        className="flex cursor-pointer items-center gap-2 rounded-lg border border-white/[0.07] bg-white/[0.02] px-3 py-2"
                      >
                        <span className="truncate text-[12px]">{p.name}</span>
                        <span className="truncate font-mono text-[10.5px] text-muted-foreground/70">{p.repo}</span>
                        <input
                          type="checkbox"
                          checked={isolated(p.repo)}
                          onChange={(e) => guard(() => api.setSavesIsolated(p.repo, e.target.checked))}
                          className="ml-auto h-4 w-4 accent-[hsl(var(--primary))]"
                        />
                      </label>
                    ))}
                  </div>
                </div>
              </>
            )}

            {error && (
              <p className="rounded-md border border-neon-red/25 bg-neon-red/10 px-3 py-2 text-[11.5px] text-neon-red">
                {error}
              </p>
            )}
            <p className="text-[10.5px] text-muted-foreground/60" onClick={() => onLog("")}>
              Saves stay when a build is uninstalled — they are the player's, not the build's.
            </p>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
