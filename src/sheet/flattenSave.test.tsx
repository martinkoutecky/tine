import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { loadBrowserCore } from "../interface/browserCore";
import { ContextMenu } from "../actions/ContextMenu";
import { flushPage, resetStore, undo } from "../document";
import { bindTestHost } from "../document/host/wiring.test.support";
import { loadSingle } from "../document/workingSet";
import { installDiskHost } from "../diskHost.test.support";
import { setGraphMeta } from "../graphSession";
import { t } from "../i18n";
import { Block } from "../render/BlockView";
import { setToasts, toasts } from "../toasts";
import type { PageRead } from "../types";

afterEach(() => {
  resetStore();
  setGraphMeta(null);
  setToasts([]);
  vi.restoreAllMocks();
});

const tableMd = (key: string) => `- Table\n  tine.view:: table\n  tine.group-by:: prop:${key}\n`;
const tableOrg = (key: string) => `* Table\n:PROPERTIES:\n:tine.view: table\n:tine.group-by: prop:${key}\n:END:\n`;
const suffixed = "Row\n:PROPERTIES:\n:kept: original\n:END: trailing\n";
const written = (key: string) => `** Row\n:PROPERTIES:\n:kept: original\n:${key}: Friday\n:END: trailing\n`;

it.each([
  {
    format: "org", kind: "drawer closer with text after it",
    before: tableOrg("day") + "** Friday\n*** First\n*** " + suffixed,
    after: tableOrg("day") + "** First\n:PROPERTIES:\n:day: Friday\n:END:\n" + written("day"),
  },
  {
    format: "org", kind: "drawer closer with text, space-named key",
    before: tableOrg("Due Date") + "** Friday\n*** " + suffixed,
    after: tableOrg("Due Date") + written("due-date"),
  },
  {
    format: "org", kind: "refused row after an accepted row",
    before: tableOrg("Due [[Date]]") + "** Friday\n*** First\n:PROPERTIES:\n:Due [[Date]]: Old\n:END:\n*** Row\n",
    error: t("sheet-cell-refused", { value: "Friday", hasValue: 1 }),
  },
  {
    format: "md", kind: "invalid field key",
    before: tableMd("bad:key") + "\t- Friday\n\t\t- Row\n",
    error: t("sheet-cell-refused", { value: "Friday", hasValue: 1 }),
  },
  {
    format: "org", kind: "invalid field key",
    before: tableOrg("bad:key") + "** Friday\n*** Row\n",
    error: t("sheet-cell-refused", { value: "Friday", hasValue: 1 }),
  },
  {
    format: "md", kind: "accepted field write",
    before: tableMd("day") + "\t- Friday\n\t\t- Row\n",
    after: tableMd("day") + "\t- Row\n\t  day:: Friday\n",
  },
  {
    format: "org", kind: "accepted field write",
    before: tableOrg("day") + "** Friday\n*** Row\n",
    after: tableOrg("day") + "** Row\n:PROPERTIES:\n:day: Friday\n:END:\n",
  },
])("Flatten saves the whole action or keeps the original bytes ($format, $kind)", async ({ format, before, after, error }) => {
  const path = `pages/Flatten.${format}`;
  const { BrowserGraph } = await loadBrowserCore();
  const graph = new BrowserGraph([path], [new TextEncoder().encode(before)], '{"editable":true}');
  const read = (): PageRead => ({
    ...JSON.parse(graph.get_page_by_path_json(path)).page,
    rev: String(graph.version(path)),
  });
  let saved = before;
  const page = read();
  loadSingle(page);
  setGraphMeta({ root: "/graph" } as Parameters<typeof setGraphMeta>[0]);
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => name === page.name ? read() : null);
  installDiskHost(await bindTestHost(), {
    read: (key) => key === path ? read() : null,
    write: (key, dto) => {
      const result = JSON.parse(graph.submit_page_json(key, JSON.stringify(dto), graph.version(key)));
      saved = result.written.text;
      return String(graph.version(key));
    },
  });
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <><Block id={page.blocks[0].id} /><ContextMenu /></>, root);
  try {
    root.querySelector(".sheet-table")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    const action = [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((item) => item.textContent?.trim() === "Flatten");
    expect(action).toBeDefined();
    action!.click();
    expect(await flushPage(page.name)).toBe(true);
    expect(saved).toBe(after ?? before);
    expect(toasts().filter((toast) => toast.kind === "error").map((toast) => [toast.message, toast.count ?? 1]))
      .toEqual(error ? [[error, 1]] : []);
    expect(undo()).toBe(!!after);
    if (after) {
      expect(await flushPage(page.name)).toBe(true);
      expect(saved).toBe(before);
      expect(undo()).toBe(false);
    }
  } finally {
    dispose();
    root.remove();
    graph.free();
  }
});
