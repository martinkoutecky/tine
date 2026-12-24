import { render } from "solid-js/web";
import { afterEach, expect, it } from "vitest";
import { graphTransitioning, setGraphStopped, setGraphTransitioning } from "../graphSession";
import { msg } from "../i18n";
import { GraphTransitionShield } from "./GraphTransitionShield";

afterEach(() => { setGraphStopped(null); setGraphTransitioning(false); document.body.replaceChildren(); });

it("covers the window during a transition, and until a restart when no graph can be edited", () => {
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <GraphTransitionShield />, host);
  expect(host.textContent).toBe("");
  setGraphTransitioning(true);
  expect(host.textContent).toBe("Finishing graph operation…");
  setGraphStopped(msg("graph-move-stopped", { error: "why" }));
  // The transition that found out ends; a declined close ends one too.
  setGraphTransitioning(false);
  expect(graphTransitioning()).toBe(true);
  expect(host.querySelector(".graph-transition-shield.stopped")?.textContent).toContain("close Tine and open it again. (why)");
  dispose();
});
