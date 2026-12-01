import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  ONBOARDING_DISMISSED_STORAGE_KEY,
  writeOnboardingDismissed,
} from "../lib/onboardingChecklist";
import { useOnboardingChecklist } from "./useOnboardingChecklist";

describe("useOnboardingChecklist hook seam", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  afterEach(() => {
    window.localStorage.clear();
  });

  it("persists dismiss and reactively restores visibility", () => {
    const { result } = renderHook(() => useOnboardingChecklist());
    expect(result.current.dismissed).toBe(false);

    act(() => {
      result.current.dismiss();
    });
    expect(result.current.dismissed).toBe(true);
    expect(window.localStorage.getItem(ONBOARDING_DISMISSED_STORAGE_KEY)).toBe("1");

    act(() => {
      result.current.restore();
    });
    expect(result.current.dismissed).toBe(false);
    expect(window.localStorage.getItem(ONBOARDING_DISMISSED_STORAGE_KEY)).toBeNull();
  });

  it("hydrates previously persisted dismissed state on mount and allows restoring it", () => {
    writeOnboardingDismissed(true);

    const { result } = renderHook(() => useOnboardingChecklist());
    expect(result.current.dismissed).toBe(true);

    act(() => {
      result.current.restore();
    });
    expect(result.current.dismissed).toBe(false);
  });
});
