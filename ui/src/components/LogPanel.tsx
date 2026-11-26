import { useEffect, useRef } from "react";
import { Loader2, Save, Trash } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export type LogLine = { id: number; text: string };

export function LogPanel({
  open,
  stage,
  busy,
  lines,
  onClear,
  onSave,
}: {
  open: boolean;
  stage: string;
  busy: boolean;
  lines: LogLine[];
  onClear: () => void;
  onSave: () => void;
}) {
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (open) end.current?.scrollIntoView({ block: "end" });
  }, [lines.length, open]);

  if (!open) return null;

  return (
    <div className="glass flex h-[240px] shrink-0 flex-col overflow-hidden rounded-2xl">
      <div className="flex items-center gap-2 border-b border-white/[0.06] px-4 py-2">
        {busy ? (
          <Loader2 className="h-3.5 w-3.5 animate-spin text-neon-teal" />
        ) : (
          <span className="h-2 w-2 rounded-full bg-muted-foreground/50" />
        )}
        <span className="text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">
          {stage || "Log"}
        </span>
        <Button variant="ghost" size="sm" className="ml-auto h-7 px-2 text-[11px]" onClick={onSave}>
          <Save className="h-3.5 w-3.5" /> Save
        </Button>
        <Button variant="ghost" size="sm" className="h-7 px-2 text-[11px]" onClick={onClear}>
          <Trash className="h-3.5 w-3.5" /> Clear
        </Button>
      </div>
      <div className="min-h-0 flex-1 overflow-auto px-4 py-2">
        {lines.length === 0 ? (
          <p className="pt-6 text-center text-[12px] text-muted-foreground/60">
            Nothing yet. Installing or playing writes here.
          </p>
        ) : (
          lines.map((l) => (
            <div
              key={l.id}
              className={cn(
                "log-line",
                l.text.startsWith("== ") && "stage",
                (l.text.startsWith("ERROR") || l.text.includes("error:")) && "error",
              )}
            >
              {l.text}
            </div>
          ))
        )}
        <div ref={end} />
      </div>
    </div>
  );
}
