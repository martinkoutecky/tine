// GH #1012: a date picked on a block without title text is written after an
// empty first line; the next character typed goes into that title line, in both
// editors, with hidden rows and with the block shown twice.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block, SurfaceContext } from "./BlockView";
import { DatePicker } from "../components/DatePicker";
import { resetStore } from "../document";
import { doc } from "../document/model";
import { loadSingle } from "../document/workingSet";
import { endEdit, startEditing } from "../document/editorController";
import { setCm6EditorEnabled } from "../editor/cm6Setting";
import { preloadCm6Editor } from "../editor/EditorGate";
import { editorIn } from "../tests/editorDriver";
import { initParser } from "../text/parse";
import { closeDatePicker, openDatePicker } from "../ui";
import { clearTransientLayersForTest } from "../actions/transientLayers";

beforeAll(async () => { await initParser(); await preloadCm6Editor(); });

const LB = ":LOGBOOK:\nCLOCK: [2026-10-01 Wed 10:00]--[2026-10-01 Wed 10:05] =>  00:05:00\n:END:";
let dispose: (() => void) | undefined;

function mount(raw: string, twice: boolean) {
  loadSingle({ name: "P", kind: "page", title: "P", format: "md", pre_block: null,
    blocks: [{ id: "b", raw, collapsed: false, children: [] }] });
  startEditing("b", 0);
  const root = document.createElement("div");
  document.body.append(root);
  const main = render(() => <><Block id="b" /><DatePicker /></>, root);
  let mirror: (() => void) | undefined;
  if (twice) {
    const other = document.createElement("div");
    document.body.append(other);
    mirror = render(() => <SurfaceContext.Provider value="sidebar:1012"><Block id="b" /></SurfaceContext.Provider>, other);
  }
  dispose = () => { mirror?.(); main(); };
  const editor = editorIn(root, "b");
  editor.focus();
  return editor;
}

describe.each(["textarea", "cm6"] as const)("%s: typing after a date picked on a block without title text", kind => {
  beforeEach(() => setCm6EditorEnabled(kind === "cm6"));
  afterEach(() => {
    dispose?.(); dispose = undefined;
    closeDatePicker(); endEdit("page-navigation"); resetStore(); clearTransientLayersForTest();
    document.body.innerHTML = ""; vi.restoreAllMocks();
  });

  it.each([
    ["an empty block", "", false],
    ["a hidden logbook", LB, false],
    ["a hidden id", "id:: 6679a1b2-0000-4000-8000-000000000001", false],
    ["the block shown twice", "", true],
  ] as const)("%s: the character goes into the title line", async (_name, raw, twice) => {
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const editor = mount(raw, twice);
    openDatePicker("b", "scheduled", 0, 0);
    await vi.waitFor(() => expect(document.activeElement?.closest(".date-picker")).not.toBeNull());
    document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    const dated = doc.byId.b.raw;
    expect(dated).toMatch(/^\nSCHEDULED: <\d{4}-\d\d-\d\d [A-Z][a-z]{2}>/);
    expect(dated.endsWith(raw)).toBe(true);
    await vi.waitFor(() => expect(document.activeElement).toBe(editor.element));
    editor.type("x");
    expect(doc.byId.b.raw).toBe(`x${dated}`);
  });

  it.each([
    ["the date an older Tine wrote there gives its time and repeat", "SCHEDULED: <2026-11-21 Sat 09:00 .+1w>", /^\nSCHEDULED: <2026-11-22 Sun 09:00 \.\+1w>$/],
    ["a date without a weekday is kept, with its time range", "SCHEDULED: <2026-11-21 09:00-10:00>", /^SCHEDULED: <2026-11-21 09:00-10:00>\nSCHEDULED: <\d{4}-\d\d-\d\d [A-Z][a-z]{2}>$/],
    ["a second date on the line is kept", "DEADLINE: <2026-11-20 Fri> SCHEDULED: <2026-11-21 Sat 09:00-10:00>", /^DEADLINE: <2026-11-20 Fri> SCHEDULED: <2026-11-21 Sat 09:00-10:00>\nSCHEDULED: <\d{4}-\d\d-\d\d [A-Z][a-z]{2}>$/],
    ["words in angle brackets are kept", "SCHEDULED: <ask Alice about the release>", /^SCHEDULED: <ask Alice about the release>\nSCHEDULED: <\d{4}-\d\d-\d\d [A-Z][a-z]{2}>$/],
  ] as const)("a date picked over the first line: %s", async (_name, raw, expected) => {
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    mount(raw, false);
    openDatePicker("b", "scheduled", 0, 0);
    await vi.waitFor(() => expect(document.activeElement?.closest(".date-picker")).not.toBeNull());
    for (const key of ["ArrowRight", "Enter"]) {
      document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
      await Promise.resolve();
    }
    expect(doc.byId.b.raw).toMatch(expected);
  });

  it.each([
    ["the date an older Tine wrote on the first line", "SCHEDULED: <2026-11-21 Sat 09:00 .+1w>", ""],
    ["it and the one below it that ends the block", "SCHEDULED: <2026-11-21 Sat>\nSCHEDULED: <2026-11-22 Sun>", ""],
    ["the one below a date without a weekday, which stays", `SCHEDULED: <2026-11-21>\nSCHEDULED: <2026-11-22 Sun>\n${LB}`, `SCHEDULED: <2026-11-21>\n${LB}`],
  ] as const)("Clear removes %s", async (_name, raw, expected) => {
    mount(raw, false);
    openDatePicker("b", "scheduled", 0, 0);
    await vi.waitFor(() => expect(document.querySelector(".dp-clear")).not.toBeNull());
    document.querySelector<HTMLButtonElement>(".dp-clear")!.click();
    expect(document.querySelector(".date-picker")).toBeNull();
    expect(doc.byId.b.raw).toBe(expected);
  });

  it("the time and the repeat taken off in the picker stay off", async () => {
    mount("Call\nSCHEDULED: <2026-11-21 Sat 09:00 .+1w>", false);
    openDatePicker("b", "scheduled", 0, 0);
    await vi.waitFor(() => expect(document.querySelector(".dp-time-clear")).not.toBeNull());
    document.querySelector<HTMLButtonElement>(".dp-time-clear")!.click();
    const unit = document.querySelector<HTMLSelectElement>(".dp-rep-unit")!;
    unit.value = "";
    unit.dispatchEvent(new Event("change", { bubbles: true }));
    [...document.querySelectorAll<HTMLButtonElement>(".dp-btn")].find(button => button.textContent === "Done")!.click();
    expect(doc.byId.b.raw).toBe("Call\nSCHEDULED: <2026-11-21 Sat>");
  });
});
