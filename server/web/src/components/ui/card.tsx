import type { ComponentProps } from "react";
import { cn } from "../../lib/cn";

/** 放长表格、长列表的卡片：纯色低噪 + 1px 内高光。 */
export const panelClass = "panel rounded-xl text-card-foreground";

/** 指标卡、图表卡与悬浮条：克制玻璃表面 + 1px 内高光。 */
export const glassClass = "panel rounded-xl text-card-foreground";

export const cardPadClass = "p-4";

export function Card({ className, ...props }: ComponentProps<"div">) {
  return <div className={cn(panelClass, className)} {...props} />;
}
