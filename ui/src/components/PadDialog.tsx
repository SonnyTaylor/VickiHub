import { useState } from "react";
import { Gamepad2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { api } from "@/lib/api";

const PAD: [string, string][] = [
  ["A", "A · Enter"],
  ["B", "B · Back"],
  ["UP", "D-pad up"],
  ["DOWN", "D-pad down"],
  ["LEFT", "D-pad left"],
  ["RIGHT", "D-pad right"],
  ["MENU", "Menu · Esc"],
  ["VIEW", "View · Tab"],
];

/**
 * A pad for a title that will not move without one.
 *
 * These runtimes read button names from a file every ~50ms, so the launcher can
 * press them: `A` is mapped to Enter, which is what "CONTROLLER DISCONNECTED —
 * press Enter" is waiting for. Works only while the game is running.
 */
export function PadDialog({
  open,
  onOpenChange,
  repo,
  playing,
  onLog,
}: {
  open: boolean;
  onOpenChange: (v: boolean) => void;
  repo: string | null;
  playing: boolean;
  onLog: (line: string) => void;
}) {
  const [custom, setCustom] = useState("");

  async function press(buttons: string) {
    if (!repo) return;
    try {
      await api.sendPress(repo, buttons);
      onLog(`== pad: ${buttons}`);
    } catch (e) {
      onLog(`ERROR: ${e}`);
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-[520px]">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2 text-[19px]">
            <Gamepad2 className="h-5 w-5 text-primary" /> Pad
          </DialogTitle>
          <DialogDescription>
            Presses buttons in the running title. <span className="font-mono">A</span> is Enter, which is what the
            controller-disconnected screen waits for.
          </DialogDescription>
        </DialogHeader>

        {!playing && (
          <p className="rounded-lg border border-neon-orange/25 bg-neon-orange/[0.07] px-3 py-2 text-[11.5px] text-neon-orange">
            Nothing is running — a press only reaches the game while it plays.
          </p>
        )}
        {!repo && (
          <p className="text-[11.5px] text-muted-foreground">Pick a project first.</p>
        )}

        <div className="grid grid-cols-4 gap-1.5">
          {PAD.map(([name, label]) => (
            <Button
              key={name}
              variant="outline"
              size="sm"
              className="h-auto flex-col gap-0.5 py-2"
              onClick={() => void press(name)}
            >
              <span className="font-mono text-[12px] font-semibold">{name}</span>
              <span className="text-[9.5px] text-muted-foreground">{label}</span>
            </Button>
          ))}
        </div>

        <div className="flex gap-2">
          <Input
            value={custom}
            onChange={(e) => setCustom(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                void press(custom);
                setCustom("");
              }
            }}
            placeholder="DOWN DOWN A"
            className="h-9 font-mono text-[12px]"
          />
          <Button
            variant="secondary"
            size="sm"
            className="h-9 shrink-0"
            onClick={() => {
              void press(custom);
              setCustom("");
            }}
          >
            Press
          </Button>
        </div>

        <p className="text-[10.5px] leading-relaxed text-muted-foreground/70">
          Held 150 ms each, in order. Setting <span className="font-mono">auto input</span> in Settings presses A every
          two seconds for the first two minutes so menus walk themselves.
        </p>
      </DialogContent>
    </Dialog>
  );
}
