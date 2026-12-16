import { cn } from "../../lib/cn";

export function Segmented<T extends string>({
  label,
  value,
  onChange,
  options,
  size = "default",
}: {
  label: string;
  value: T;
  onChange: (value: T) => void;
  options: { id: T; label: string }[];
  size?: "default" | "compact";
}) {
  const compact = size === "compact";
  return (
    <div
      className={cn(
        "inline-flex flex-wrap rounded-lg border border-border bg-muted/85",
        compact ? "gap-0.5 p-0.5" : "gap-0.5 p-0.5",
      )}
      role="radiogroup"
      aria-label={label}
    >
      {options.map((option) => {
        const active = option.id === value;
        return (
          <button
            key={option.id}
            type="button"
            role="radio"
            aria-checked={active}
            onClick={() => onChange(option.id)}
            className={cn(
              "rounded-[6px] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring",
              compact ? "px-2.5 py-1 text-xs" : "px-3 py-1 text-[13px]",
              active
                ? "bg-card font-medium text-foreground shadow-[0_1px_2px_rgb(15_23_42/8%)] ring-1 ring-border"
                : "font-normal text-muted-foreground hover:text-foreground",
            )}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}
