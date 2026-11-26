import * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "@/lib/utils";

const badgeVariants = cva(
  "inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10.5px] font-semibold uppercase tracking-wider transition-colors",
  {
    variants: {
      variant: {
        default: "border-transparent bg-primary/15 text-primary",
        outline: "border-border/80 text-muted-foreground",
        nvidia: "border-[#76b900]/30 bg-[#76b900]/12 text-[#a6e02a]",
        amd: "border-[#ed1c24]/30 bg-[#ed1c24]/12 text-[#ff6b6b]",
        verified: "border-neon-teal/35 bg-neon-teal/10 text-neon-teal",
        orange: "border-neon-orange/35 bg-neon-orange/10 text-neon-orange",
        pink: "border-neon-pink/35 bg-neon-pink/10 text-neon-pink",
        green: "border-neon-green/35 bg-neon-green/10 text-neon-green",
        red: "border-neon-red/35 bg-neon-red/10 text-neon-red",
      },
    },
    defaultVariants: { variant: "default" },
  },
);

export interface BadgeProps
  extends React.HTMLAttributes<HTMLDivElement>,
    VariantProps<typeof badgeVariants> {}

function Badge({ className, variant, ...props }: BadgeProps) {
  return <div className={cn(badgeVariants({ variant }), className)} {...props} />;
}

export { Badge, badgeVariants };
