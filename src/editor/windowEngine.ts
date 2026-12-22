import { createEffect } from "solid-js";
import { cm6EditorEnabled, cm6EditorLoading } from "./cm6Setting";
import { preloadCm6Editor } from "./EditorGate";

/** Load the chosen engine once this window's stored choice has been read. */
export function preloadChosenEditor(): () => Promise<void> | undefined {
  let loaded: Promise<void> | undefined;
  createEffect(() => { if (!cm6EditorLoading()) loaded = cm6EditorEnabled() ? preloadCm6Editor() : undefined; });
  return () => loaded;
}
