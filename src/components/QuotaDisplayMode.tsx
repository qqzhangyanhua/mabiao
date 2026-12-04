import { createContext, useContext, type ReactNode } from "react";
import { t } from "../i18n/index";
import { quotaDisplayMode, type QuotaDisplayMode } from "../lib/quotaPace";
import { Button } from "./ui/Button";

const QuotaDisplayModeContext = createContext<QuotaDisplayMode>("used");

export function QuotaDisplayModeProvider({
  mode,
  children,
}: {
  mode: string | null | undefined;
  children: ReactNode;
}) {
  return (
    <QuotaDisplayModeContext.Provider value={quotaDisplayMode(mode)}>
      {children}
    </QuotaDisplayModeContext.Provider>
  );
}

export function useQuotaDisplayMode(): QuotaDisplayMode {
  return useContext(QuotaDisplayModeContext);
}

export function QuotaDisplayModeSwitch({
  mode,
  disabled,
  onChange,
}: {
  mode: QuotaDisplayMode;
  disabled?: boolean;
  onChange: (mode: QuotaDisplayMode) => void;
}) {
  return (
    <div className="quota-display-mode">
      <Button
        size="sm"
        aria-pressed={mode === "used"}
        disabled={disabled}
        onClick={() => onChange("used")}
      >
        {t("已用 %")}
      </Button>
      <Button
        size="sm"
        aria-pressed={mode === "remaining"}
        disabled={disabled}
        onClick={() => onChange("remaining")}
      >
        {t("剩余 %")}
      </Button>
    </div>
  );
}
