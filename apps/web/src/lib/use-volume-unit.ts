import { useSyncExternalStore } from "react";

export type VolumeUnit = "ml" | "oz";

// The browser's language does not change while the page is open.
const subscribe = () => () => null;
// US customary uses fl oz. Most other locales use ml.
const localeUnit = (): VolumeUnit =>
  navigator.language.startsWith("en-US") ? "oz" : "ml";
const serverUnit = (): VolumeUnit => "ml";

export const useVolumeUnit = () =>
  useSyncExternalStore(subscribe, localeUnit, serverUnit);
