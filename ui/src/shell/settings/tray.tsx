// The icon in the system tray or the menu bar (chapter 19).
import { createSignal, type JSX, Show as When } from "solid-js";
import type { Tray } from "../../channel";
import { say } from "../../speech";
import type { Notices } from "../notices";

const [tray, isNow] = createSignal<Tray>("None");

export const seesMinimized = (): boolean => {
  const now = tray();
  return typeof now === "object" && now.Stands.sees_minimized;
};

export function takeTray(now: Tray, notices: Notices): void {
  isNow(now);
  if (now === "Not") notices.put("tray", say("tray.none"), { passes: "withAPress" });
  else notices.away("tray");
}

export function TraySays(): JSX.Element {
  return <When when={tray() === "Not"}><p class="note" role="status">{say("tray.none")}</p></When>;
}
