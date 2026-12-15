import { useState } from "react";
import type { ResolvedTheme } from "../hooks/useTheme";
import type { ApplicationAnalyticsDto, Filter, Grain } from "../types";
import { ApplicationAnalytics } from "./ApplicationAnalytics";
import { BehaviorPortrait } from "./BehaviorPortrait";
import { Segmented } from "./ui/Segmented";

type Section = "efficiency" | "portrait";

export function ApplicationAnalyticsPage(props: {
  analytics: ApplicationAnalyticsDto | null;
  grain: Grain;
  setGrain: (grain: Grain) => void;
  theme: ResolvedTheme;
  filter: Filter;
  revision: string;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onError?: (error: unknown) => void;
}) {
  const [section, setSection] = useState<Section>("efficiency");
  return (
    <div className="stack">
      <Segmented
        value={section}
        ariaLabel="来源视图"
        onChange={setSection}
        options={[
          { value: "efficiency", label: "效率与趋势" },
          { value: "portrait", label: "行为画像与健康" },
        ]}
      />
      {section === "portrait" ? (
        <BehaviorPortrait
          filter={props.filter}
          revision={props.revision}
          theme={props.theme}
          onError={props.onError}
        />
      ) : (
        <ApplicationAnalytics {...props} />
      )}
    </div>
  );
}
