import { Show, type JSX } from "solid-js";
import { graphStopped, graphTransitioning } from "../graphSession";
import { render, t } from "../i18n";
import { DrawerBackground } from "./MobileDrawerShell";

/** Covers the window while a graph is opened, left or restored, and for good
 * when none can be edited until Tine starts again: then it says what to do. */
export function GraphTransitionShield(): JSX.Element {
  return <Show when={graphTransitioning()}>
    <DrawerBackground class={`graph-transition-shield${graphStopped() ? " stopped" : ""}`} blockedBy="any" role="status" ariaLive="polite">
      <Show when={graphStopped()} fallback={t("app-finishing-graph-operation")}>{why => <p>{render(why())}</p>}</Show>
    </DrawerBackground>
  </Show>;
}
