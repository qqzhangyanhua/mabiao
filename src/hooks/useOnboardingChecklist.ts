import { useCallback, useState } from "react";
import {
  clearOnboardingDismissed,
  readOnboardingDismissed,
  writeOnboardingDismissed,
} from "../lib/onboardingChecklist";

export function useOnboardingChecklist(): {
  dismissed: boolean;
  dismiss: () => void;
  restore: () => void;
} {
  const [dismissed, setDismissed] = useState<boolean>(readOnboardingDismissed);

  const dismiss = useCallback(() => {
    writeOnboardingDismissed(true);
    setDismissed(true);
  }, []);

  const restore = useCallback(() => {
    clearOnboardingDismissed();
    setDismissed(false);
  }, []);

  return { dismissed, dismiss, restore };
}
