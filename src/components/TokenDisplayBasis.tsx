import { createContext, useContext, type ReactNode } from "react";
import { t } from "../i18n/index";
import type { TokenDisplayBasis } from "../lib/tokenDisplayBasis";
import { Button } from "./ui/Button";

const TokenDisplayBasisContext = createContext<TokenDisplayBasis>("with_cache");

export function TokenDisplayBasisProvider({
  basis,
  children,
}: {
  basis: TokenDisplayBasis;
  children: ReactNode;
}) {
  return (
    <TokenDisplayBasisContext.Provider value={basis}>{children}</TokenDisplayBasisContext.Provider>
  );
}

export function useTokenDisplayBasis(): TokenDisplayBasis {
  return useContext(TokenDisplayBasisContext);
}

export function TokenDisplayBasisSwitch({
  basis,
  disabled,
  onChange,
}: {
  basis: TokenDisplayBasis;
  disabled?: boolean;
  onChange: (basis: TokenDisplayBasis) => void;
}) {
  return (
    <div className="quota-display-mode" role="group" aria-label={t("Token 口径")}>
      <Button
        size="sm"
        aria-pressed={basis === "with_cache"}
        disabled={disabled}
        onClick={() => onChange("with_cache")}
      >
        {t("含缓存")}
      </Button>
      <Button
        size="sm"
        aria-pressed={basis === "without_cache"}
        disabled={disabled}
        onClick={() => onChange("without_cache")}
      >
        {t("不含缓存")}
      </Button>
    </div>
  );
}
