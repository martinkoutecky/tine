import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Block } from "../render/BlockView";
import { DatePicker } from "./DatePicker";
import { blockRegions, initParser } from "../text/parse";
import { loadSingle } from "../document/workingSet";
import { node, resetStore } from "../document";
import { closeDatePicker, datePicker, openDatePicker } from "../ui";
import type { BlockDto } from "../types";
import { clearTransientLayersForTest, dismissTopTransient } from "../actions/transientLayers";

// One rule for every way the picker ends: what the user chose is written, and leaving with nothing chosen
// writes nothing. Enter and Done confirm the day the picker shows; Escape never writes (GH #30).
let mounted: (() => void) | undefined;
beforeAll(() => initParser());
afterEach(() => { mounted?.(); mounted = undefined; closeDatePicker(); resetStore(); clearTransientLayersForTest(); document.body.replaceChildren(); });

const now = new Date(), pad = (n: number) => String(n).padStart(2, "0");
const other = now.getDate() === 15 ? 16 : 15;
const iso = (d: number) => `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(d)}`;
const press = (el: Element, key: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
const overlay = () => document.querySelector<HTMLElement>(".dp-overlay")!;
const button = (text: string) => [...document.querySelectorAll<HTMLButtonElement>(".dp-btn")].find(b => b.textContent?.trim() === text);
const day = (d: number) => document.querySelector<HTMLButtonElement>(`[data-day="${d}"]`)!;

const targets = {
  field: { line: (v: string) => `due:: ${v}`, date: "2026-07-08", text: "awaiting confirmation", days: "date" },
  datetime: { line: (v: string) => `due:: ${v}`, date: "2026-07-08 09:30", text: "awaiting confirmation", days: "datetime" },
  scheduled: { line: (v: string) => `SCHEDULED: ${v}`, date: "<2026-07-08 Wed>", text: null, days: "" },
  deadline: { line: (v: string) => `DEADLINE: ${v}`, date: "<2026-07-08 Wed>", text: null, days: "" },
} as const;
type Target = keyof typeof targets;
type Content = "date" | "text" | "nothing";

async function open(target: Target, content: Content): Promise<string> {
  const { line, days, ...t } = targets[target];
  const value = content === "nothing" ? null : t[content];
  const raw = value === null ? "Task" : `Task\n${line(value)}`;
  // The facets a read page carries with each block.
  const block = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({ id, raw, children, collapsed: false,
    properties: blockRegions(raw, "md").properties.filter(p => p.primary).map(p => [p.key, p.value]) });
  loadSingle({ name: "P", kind: "page", title: "P", format: "md", pre_block: null,
    blocks: [block("table", `Table\ntine.view:: table\ntine.fields:: due=${days || "date"}`, [block("row", raw)])] });
  const root = document.createElement("div"); document.body.append(root);
  mounted = render(() => <><Block id="table" /><DatePicker /></>, root);
  // A field opens from its table cell; a planning line as its chip and the slash command open it.
  if (target === "scheduled" || target === "deadline") openDatePicker("row", target, 0, 0);
  else {
    const cell = await vi.waitFor(() => { const el = root.querySelector<HTMLElement>('.sheet-cell[data-row="0"][data-col="1"]'); expect(el).not.toBeNull(); return el!; });
    (cell.querySelector<HTMLElement>(".date-chip") ?? cell).click();
  }
  expect(datePicker()).toBeTruthy();
  return raw;
}
const endings: Record<string, () => void> = {
  "press outside": () => overlay().click(),
  "right press outside": () => { overlay().dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); },
  Escape: () => press(document.querySelector(".date-picker")!, "Escape"),
  "Android back": () => { dismissTopTransient("back"); },
  "window closed": () => { mounted!(); mounted = undefined; },
};
const looks: Record<string, () => void> = {
  nothing: () => {},
  "another month": () => document.querySelector<HTMLButtonElement>(".dp-nav")!.click(),
  "the arrow keys": () => press(document.querySelector(".dp-cell[tabindex='0'], .dp-cell.selected, .dp-cell:not(.dp-empty)")!, "ArrowRight"),
};

describe.each(Object.keys(targets) as Target[])("the picker on %s", (target) => {
  const contents = (["date", "text", "nothing"] as const).filter(c => c !== "text" || targets[target].text !== null);
  describe.each(contents)("holding %s", (content) => {
    it.each(Object.keys(endings).flatMap(end => Object.keys(looks).map(look => [end, look])))("%s after %s writes nothing", async (end, look) => {
      const raw = await open(target, content);
      looks[look]();
      endings[end]();
      expect(node("row")!.raw).toBe(raw);
      if (end !== "window closed") expect(datePicker()).toBeNull();
    });
    it("Clear removes a date and is not offered without one", async () => {
      const raw = await open(target, content);
      expect(!!button("Clear")).toBe(content === "date");
      button("Clear")?.click();
      expect(node("row")!.raw).toBe(content === "date" ? "Task" : raw);
    });
    it.each(["Done", "Enter"])("%s writes the shown day", async (end) => {
      await open(target, content);
      if (end === "Done") button("Done")!.click(); else press(document.activeElement!.matches(".dp-cell") ? document.activeElement! : document.querySelector(".date-picker")!, "Enter");
      expect(node("row")!.raw).toContain(content === "date" ? "2026-07-08" : iso(now.getDate()));
    });
  });
});

describe.each(["scheduled", "deadline"] as const)("a choice on %s", (target) => {
  const choices: Record<string, [() => void, string]> = {
    "a day": [() => day(other).click(), iso(other)],
    "the shown day": [() => day(now.getDate()).click(), iso(now.getDate())],
    "a time": [() => document.querySelector<HTMLButtonElement>(".dp-addtime")!.click(), iso(now.getDate())],
    "a repeater": [() => { const s = document.querySelector<HTMLSelectElement>(".dp-rep-unit")!; s.value = "w"; s.dispatchEvent(new Event("change", { bubbles: true })); }, "+1w>"],
  };
  it.each(["press outside", "right press outside"].flatMap(end => Object.keys(choices).map(c => [end, c])))("%s applies %s", async (end, choice) => {
    await open(target, "nothing");
    const [choose, written] = choices[choice];
    choose(); endings[end]();
    expect(node("row")!.raw).toContain(written);
  });
  it.each(["Escape", "Android back", "window closed"])("%s drops it", async (end) => {
    const raw = await open(target, "nothing");
    day(other).click(); endings[end]();
    expect(node("row")!.raw).toBe(raw);
  });
});

it.each(["field", "datetime"] as const)("a day on %s is written at once, over a date and over text", async (target) => {
  for (const content of ["date", "text", "nothing"] as const) {
    await open(target, content);
    day(8).click();
    expect(node("row")!.raw).toMatch(/due:: \d{4}-\d\d-08/);
    mounted!(); resetStore(); document.body.replaceChildren();
  }
});

it.each(Object.keys(endings))("a template's journal link: %s with nothing chosen inserts none", async (end) => {
  const links: string[] = [];
  mounted = render(() => <DatePicker />, document.body.appendChild(document.createElement("div")));
  openDatePicker("row", { insertJournal: title => { links.push(title); } }, 0, 0);
  endings[end]();
  expect(links).toEqual([]);
  if (end === "window closed") return;
  openDatePicker("row", { insertJournal: title => { links.push(title); } }, 0, 0);
  day(other).click(); endings[end]();
  expect(links).toHaveLength(end.includes("press") ? 1 : 0);
});
