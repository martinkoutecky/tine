import { createEffect } from "solid-js";
import { cm6EditorEnabled, cm6EditorLoading } from "./cm6Setting";
import { preloadCm6Editor } from "./EditorGate";

/** Load the chosen engine once this window's stored choice has been read. */
export function preloadChosenEditor(): void {
  createEffect(() => { if (!cm6EditorLoading() && cm6EditorEnabled()) void preloadCm6Editor(); });
}
