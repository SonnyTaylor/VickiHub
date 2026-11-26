import { useEffect, useState } from "react";
import { assetUrl } from "@/lib/api";
import { cn } from "@/lib/utils";

/**
 * The room behind the window: drifting neon light, a faint grid, and — if the
 * player put pictures in `%LOCALAPPDATA%\VickiHub\backgrounds` — those, slowly
 * cross-fading. Pure CSS, no canvas: the WebView composites it on the GPU.
 */
export function Aurora({ images }: { images: string[] }) {
  const [index, setIndex] = useState(0);

  useEffect(() => {
    if (images.length < 2) return;
    const id = window.setInterval(() => setIndex((i) => (i + 1) % images.length), 12000);
    return () => window.clearInterval(id);
  }, [images.length]);

  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      {images.map((src, i) => (
        <div
          key={src}
          className={cn(
            "absolute inset-0 bg-cover bg-center transition-opacity [transition-duration:2400ms] ease-in-out",
            i === index ? "opacity-[0.32]" : "opacity-0",
          )}
          style={{ backgroundImage: `url(${assetUrl(src)})` }}
        />
      ))}

      <div className="absolute inset-0 bg-[radial-gradient(120%_90%_at_15%_-10%,hsl(276_60%_14%/0.9),transparent_60%)]" />

      <div className="absolute -left-[15%] -top-[25%] h-[70vh] w-[65vw] animate-aurora rounded-full bg-neon-pink/25 blur-[130px]" />
      <div className="absolute -right-[10%] -top-[10%] h-[60vh] w-[55vw] animate-aurora rounded-full bg-neon-violet/25 blur-[140px] [animation-delay:-7s]" />
      <div className="absolute -bottom-[20%] left-[25%] h-[55vh] w-[60vw] animate-aurora rounded-full bg-neon-orange/20 blur-[150px] [animation-delay:-14s]" />

      <div
        className="absolute inset-0 opacity-[0.16]"
        style={{
          backgroundImage:
            "linear-gradient(to right, hsl(268 40% 60% / 0.18) 1px, transparent 1px), linear-gradient(to bottom, hsl(268 40% 60% / 0.18) 1px, transparent 1px)",
          backgroundSize: "58px 58px",
          maskImage: "radial-gradient(ellipse at 50% 120%, black 10%, transparent 72%)",
          WebkitMaskImage: "radial-gradient(ellipse at 50% 120%, black 10%, transparent 72%)",
        }}
      />

      <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_center,transparent_30%,hsl(264_60%_3%/0.9)_100%)]" />
    </div>
  );
}
