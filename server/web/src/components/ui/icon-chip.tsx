import type { ReactNode } from "react";
import { cn } from "../../lib/cn";

export type ChipTone = "brand" | "violet" | "blue" | "cyan" | "amber" | "emerald" | "rose";

const TONE: Record<ChipTone, string> = {
  brand: "bg-accent text-accent-foreground ring-1 ring-primary/20",
  violet: "bg-indigo-500/12 text-indigo-600 dark:text-indigo-300",
  blue: "bg-blue-500/12 text-blue-600 dark:text-blue-300",
  cyan: "bg-cyan-500/12 text-cyan-700 dark:text-cyan-300",
  amber: "bg-amber-500/12 text-amber-600 dark:text-amber-300",
  emerald: "bg-emerald-500/12 text-emerald-600 dark:text-emerald-300",
  rose: "bg-rose-500/12 text-rose-600 dark:text-rose-300",
};

export const CHIP_CYCLE: ChipTone[] = ["violet", "blue", "emerald", "cyan", "amber", "rose"];

export function IconChip({
  children,
  tone = "brand",
  size = "md",
  className,
}: {
  children: ReactNode;
  tone?: ChipTone;
  size?: "sm" | "md" | "lg";
  className?: string;
}) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "grid shrink-0 place-items-center",
        size === "sm" && "size-6 rounded-md",
        size === "md" && "size-8 rounded-lg",
        size === "lg" && "size-9 rounded-xl",
        TONE[tone],
        className,
      )}
    >
      {children}
    </span>
  );
}
