// Whether the window is dark now: as he chose, or as the system is.
import { createSignal } from "solid-js";
import type { Look } from "../channel";

const system = matchMedia("(prefers-color-scheme: dark)");
const [isSystemDark, setSystemDark] = createSignal(system.matches);
system.addEventListener("change", () => setSystemDark(system.matches));

export const isDark = (look: Look): boolean => look === "Dark" || (look === "AsTheSystem" && isSystemDark());
