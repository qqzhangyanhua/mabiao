import { useCallback, useState } from "react";
import {
  deleteFilterPreset,
  readFilterPresets,
  saveFilterPreset,
  writeFilterPresets,
  type FilterPreset,
  type SaveFilterPresetInput,
  type SaveFilterPresetResult,
} from "../lib/filterPresets";

export type UseFilterPresetsResult = {
  presets: FilterPreset[];
  savePreset: (input: SaveFilterPresetInput) => SaveFilterPresetResult;
  removePreset: (id: string) => void;
};

export function useFilterPresets(storage?: Storage | null): UseFilterPresetsResult {
  const [presets, setPresets] = useState<FilterPreset[]>(() => readFilterPresets(storage));

  const savePreset = useCallback(
    (input: SaveFilterPresetInput): SaveFilterPresetResult => {
      const result = saveFilterPreset(presets, input);
      if (result.saved) {
        writeFilterPresets(result.presets, storage);
        setPresets(result.presets);
      }
      return result;
    },
    [presets, storage],
  );

  const removePreset = useCallback(
    (id: string) => {
      setPresets((current) => {
        const next = deleteFilterPreset(current, id);
        if (next !== current) {
          writeFilterPresets(next, storage);
        }
        return next;
      });
    },
    [storage],
  );

  return { presets, savePreset, removePreset };
}
