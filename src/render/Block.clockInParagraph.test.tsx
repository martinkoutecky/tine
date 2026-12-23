import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { startEditing, endEdit, editingId } from "../document/editorController";
import { installKeybindings } from "../actions/keybindings";
import { initParser } from "../text/parse";
import { loadedPage, resetStore, setRaw } from "../document";
import { setMarker } from "../text/marker";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { pageToDto } from "../document/convert";
import { trailingVisibleEmptyLeaf } from "../document/tree";
import { timestampText, renderedBlockText } from "./renderedText";
import { visibleBody } from "./block";
import { logbookInfo } from "../logbook";
import { toasts, setToasts, dismissToast } from "../toasts";
import * as properties from "../text/properties";
import type { TimestampInline } from "../text/ast";
import type { BlockDto, PageDto } from "../types";
import { Block } from "./BlockView";
import { setWorkflow } from "../ui";

// GH #741: typing DOING makes Tine write the :LOGBOOK: clock-in immediately.
// (1) Text typed after it must stay on the task line, not land after `:END:`.
// (2) A CLOCK line that is NOT inside a recognised drawer (`:END:  test`,
//     an unterminated drawer, a pasted fragment) parses to a paragraph with a
//     `Clock` timestamp inline whose `date` is a [kind, value] pair. The
//     renderer read `.date.year` off that pair and threw, which blanked the
//     whole page behind the page-level failure boundary. OG renders it.

let disposeKeys: (() => void) | null = null;
beforeAll(async () => {
  await initParser();
  disposeKeys = installKeybindings();
});
afterAll(() => disposeKeys?.());
afterEach(() => {
  endEdit("page-navigation");
  resetStore();
  document.body.innerHTML = "";
});

let seq = 0;
function mountPage(raw: string, editing: boolean, format: "md" | "org" = "md", next = false) {
  const name = `Clock${++seq}`;
  const block: BlockDto = { id: `clock-${seq}`, raw, collapsed: false, children: [] };
  const page: PageDto = { name, kind: "page", title: name, pre_block: null, blocks: [block, ...(next ? [{id: `next-${seq}`, raw: "next", collapsed: false, children: []}] : [])], format };
  loadSingle(page);
  if (editing) startEditing(block.id, 0);
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(
    () => (<For each={loadedPage(name)?.roots ?? []}>{(id): JSX.Element => <Block id={id} />}</For>),
    root,
  );
  return { root, dispose, blockId: block.id, textarea: maybeEditorIn(root) as EditorDriver | null };
}

function typeChar(ta: EditorDriver, ch: string) {
  ta.type(ch);
}

const CLOCK = "CLOCK: [2026-10-21 Wed 08:54:45]";

it.each(['md', 'org'] as const)('GH741 F2 typing DONE over bare DOING closes its clock (%s)', format => {
  const { textarea, blockId, dispose } = mountPage(`DOING\n:LOGBOOK:\n${CLOCK}\n:END:`, true, format);
  try {
    textarea!.input('', 0, { inputType: 'deleteContentBackward' });
    for (const ch of 'DONE') typeChar(textarea!, ch);
    const info = logbookInfo(doc.byId[blockId].raw, format);
    expect(info.rows).toHaveLength(1);
    expect(info.rows[0].end).not.toBeNull();
    expect(doc.byId[blockId].raw.split('\n')[0]).toBe('DONE');
  } finally { dispose(); }
});

it.each(['md', 'org'] as const)('GH741 F2 Ctrl+Enter on bare DOING completes it (%s)', format => {
  const { textarea, blockId, dispose } = mountPage(`DOING\n:LOGBOOK:\n${CLOCK}\n:END:`, true, format);
  try {
    textarea!.element.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true, cancelable: true }));
    expect(doc.byId[blockId].raw.split('\n')[0].trim()).toBe('DONE');
    expect(logbookInfo(doc.byId[blockId].raw, format).rows[0].end).not.toBeNull();
  } finally { dispose(); }
});

it.each(['md', 'org'] as const)('GH741 F2 explicit marker command on full raw closes the bare task clock (%s)', format => {
  const { blockId, dispose } = mountPage(`DOING\n:LOGBOOK:\n${CLOCK}\n:END:`, false, format);
  try {
    setRaw(blockId, setMarker(doc.byId[blockId].raw, 'DONE'));
    expect(doc.byId[blockId].raw.split('\n')[0].trim()).toBe('DONE');
    const info = logbookInfo(doc.byId[blockId].raw, format);
    expect(info.rows).toHaveLength(1);
    expect(info.rows[0].end).not.toBeNull();
  } finally { dispose(); }
});

it('review r2 refused Org edit survives switching blocks', () => {
  const raw = `plain\n:PROPERTIES:\n:collapsed: false\n:END:\n:LOGBOOK:\n${CLOCK}\n:END:`;
  const {root, textarea, blockId, dispose} = mountPage(raw,true,'org',true);
  const errors:unknown[]=[];
  const onError=(e:ErrorEvent)=>{errors.push(e.error);e.preventDefault();};
  window.addEventListener('error',onError);
  try {
    setToasts([]);
    const typed = 'plain\n:PROPERTIES:\n:COLLAPSED: true\n:END:\nmy newly typed text';
    textarea!.input(typed, undefined, {inputType:'insertFromPaste',data:null});
    textarea!.reportInput({bubbles:true,inputType:'insertText'});
    const next = root.querySelector(`[data-block-id="next-${seq}"] .block-content-wrapper`)!;
    next.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,button:0,cancelable:true}));
    document.dispatchEvent(new MouseEvent('mouseup',{bubbles:true,button:0}));
    startEditing(blockId,0);
    expect(maybeEditorIn(root)?.value()).toContain('my newly typed text');
    expect(errors).toEqual([]);
    expect(toasts()).toEqual([]);
    expect(logbookInfo(doc.byId[blockId].raw, 'org').rows).toHaveLength(1);
  } finally {window.removeEventListener('error',onError);dispose();}
});

it("retains a draft that would lose a Markdown drawer ID and lets the user correct it", () => {
  const rows = "\n:PROPERTIES:\n:id: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f\n:END:";
  const raw = "one" + rows;
  const { textarea, blockId, dispose } = mountPage(raw, true);
  const onError = (e: ErrorEvent) => e.preventDefault();
  window.addEventListener("error", onError);
  try {
    setToasts([]);
    textarea!.input("draft", undefined, { inputType: "insertFromPaste", data: null });
    expect(doc.byId[blockId].raw).toBe(raw);
    expect(textarea!.value()).toBe("draft");
    expect(toasts()[0]).toMatchObject({ kind: "error", sticky: true, copyText: "draft" });
    expect(toasts()[0].message).toContain("Copy");
    expect(toasts()[0].message).not.toContain("identity-change");
    textarea!.input("draft" + rows, undefined, { inputType: "insertFromPaste", data: null });
    expect(doc.byId[blockId].raw).toBe("draft" + rows);
  } finally {
    window.removeEventListener("error", onError);
    dispose();
    setToasts([]);
  }
});

// Texts near a refusal of the id guard: each is saved with its id, or refused with the notice and kept in the editor.
it.each([
  ["a clock under an Org quote", "org", `:PROPERTIES:\n:id: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f\n:END:\n> q`, `\n:LOGBOOK:\n${CLOCK}\n:END:`, false],
  ["a formula after a drawer on the task line", "md", "TODO \nid:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f", ":NOTES:\nx\n:END:\n\\begin{x}\nmore", false],
  ["$$ right after a closed formula", "md", "\\begin{align}\nx\n\\end{align}\nid:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f", "$$ more", true],
] as [string, "md" | "org", string, string, boolean][])("%s keeps the id, and the typed text is saved or kept with a notice", (_name, format, raw, typed, refused) => {
  const { textarea, blockId, dispose } = mountPage(raw, true, format);
  const onError = (e: ErrorEvent) => e.preventDefault();
  window.addEventListener("error", onError);
  try {
    setToasts([]);
    const start = textarea!.value();
    for (const [at, ch] of [...typed].entries()) {
      textarea!.select(start.length + at, start.length + at);
      typeChar(textarea!, ch);
    }
    expect(textarea!.value()).toBe(start + typed);
    expect(doc.byId[blockId].raw).toContain("6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f");
    if (refused) expect(toasts()[0]).toMatchObject({ kind: "error", sticky: true, copyText: start + typed });
    else {
      expect(toasts()).toEqual([]);
      for (const line of typed.split("\n")) expect(doc.byId[blockId].raw).toContain(line);
    }
  } finally {
    window.removeEventListener("error", onError);
    dispose();
    setToasts([]);
  }
});

it("accepts typing a new id character by character into an id-less block", () => {
  const { textarea, blockId, dispose } = mountPage("one", true, "md");
  try {
    setToasts([]);
    textarea!.select(3, 3);
    const typed = "\nid:: 6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
    for (const ch of typed) typeChar(textarea!, ch);
    expect(doc.byId[blockId].raw).toBe("one" + typed);
    expect(toasts()).toEqual([]);
  } finally {
    dispose();
    setToasts([]);
  }
});

it.each(['md', 'org'] as const)('review r2 refused genuine join keeps the buffer and reports recovery (%s)', format => {
  const raw = `plain\n:LOGBOOK:\n${CLOCK}\n:END:`;
  const { root, textarea, blockId, dispose } = mountPage(raw, true, format, true);
  // Exercise a release-kernel refusal independently of the casing correction.
  const join = vi.spyOn(properties, 'joinSession').mockImplementation(() => {
    throw new Error('Drawer reattachment refused: metadata ownership would change');
  });
  const onError = (e: ErrorEvent) => e.preventDefault();
  let disposed = false;
  window.addEventListener('error', onError);
  try {
    setToasts([]);
    const typed = 'my newly typed text';
    textarea!.input(typed, undefined, { inputType: 'insertFromPaste', data: null });
    expect(doc.byId[blockId].raw).toBe(raw);
    expect(toasts()).toHaveLength(1);
    expect(toasts()[0]).toMatchObject({ kind: 'error', sticky: true, copyText: typed });
    expect(toasts()[0].message).toContain('Copy');
    const next = root.querySelector(`[data-block-id="next-${seq}"] .block-content-wrapper`)!;
    next.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0, cancelable: true }));
    document.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));
    endEdit('blur');
    startEditing(blockId, 0);
    expect(editingId()).toBe(blockId);
    expect(textarea!.element.isConnected).toBe(true);
    expect(textarea!.value()).toBe(typed);
    expect(doc.byId[blockId].raw).toBe(raw);
    // Correcting the buffer releases the edit hold; ordinary navigation works.
    join.mockRestore();
    textarea!.reportInput({ bubbles: true, inputType: 'insertText' });
    expect(doc.byId[blockId].raw).toContain(typed);
    expect(logbookInfo(doc.byId[blockId].raw, format).rows).toHaveLength(1);
    startEditing(`next-${seq}`, 0);
    expect(maybeEditorIn(root)?.value()).toBe('next');
    startEditing(blockId, 0);
    expect(maybeEditorIn(root)?.value()).toBe(typed);
    // Dismissing an error then closing the surface still retains its last
    // refused buffer through the ordinary error toast's Copy recovery.
    const refusedAgain = vi.spyOn(properties, 'joinSession').mockImplementation(() => {
      throw new Error('metadata ownership would change');
    });
    try {
      const reopened = maybeEditorIn(root)!;
      const finalText = typed + ' before closing';
      reopened.input(finalText, undefined, { inputType: 'insertFromPaste', data: null });
      for (const toast of toasts()) dismissToast(toast.id);
      dispose();
      disposed = true;
      expect(toasts()).toHaveLength(1);
      expect(toasts()[0]).toMatchObject({ kind: 'error', sticky: true, copyText: finalText });
      expect(doc.byId[blockId].raw).not.toContain('before closing');
      expect(logbookInfo(doc.byId[blockId].raw, format).rows).toHaveLength(1);
      // Identical errors in another editor must retain both recovery copies.
      const other = mountPage(raw, true, format);
      try {
        other.textarea!.input('another refused draft', undefined, { inputType: 'insertFromPaste', data: null });
      } finally { other.dispose(); }
      expect(toasts().map(toast => toast.copyText)).toEqual([finalText, 'another refused draft']);
    } finally { refusedAgain.mockRestore(); }
  } finally {
    join.mockRestore();
    window.removeEventListener('error', onError);
    if (!disposed) dispose();
    setToasts([]);
  }
});

it.each(['md','org'] as const)('review manual drawer typing preserves subsequent text (%s)', format => {
  const { textarea, blockId, dispose } = mountPage('plain', true, format);
  try {
    textarea!.select(5, 5);
    const typed = `\n:LOGBOOK:\n${CLOCK}\n:END: suffix`;
    for (const ch of typed) typeChar(textarea!,ch);
    expect(doc.byId[blockId].raw).toBe('plain'+typed);
    expect(textarea!.value()).toBe('plain'+typed);
  } finally {dispose();}
});

it.each(['md', 'org'] as const)('manual drawer prefixes and Escape retain the authored save buffer (%s)', async format => {
  const { root, textarea, blockId, dispose } = mountPage('plain', true, format);
  const typed = `plain\n:LOGBOOK:\n${CLOCK}\n:END: suffix`;
  try {
    textarea!.select(5, 5);
    let prefix = 'plain';
    for (const ch of typed.slice(5)) {
      if (ch === '\n') {
        textarea!.keydown(new KeyboardEvent("keydown", { key: 'Enter', shiftKey: true, bubbles: true, cancelable: true }));
        await new Promise<void>(resolve => queueMicrotask(resolve));
      } else typeChar(textarea!, ch);
      prefix += ch;
      // The textarea pairs the timestamp bracket until its closer is typed.
      const buffer = prefix.includes('[') && !prefix.includes(']') ? prefix + ']' : prefix;
      expect(textarea!.value()).toBe(buffer);
      expect(doc.byId[blockId].raw).toBe(buffer);
      // Save trims convenience spaces; soft newlines still reach the host.
      expect(pageToDto(doc.byId[blockId].page)!.blocks[0].raw).toBe(buffer.endsWith(' ') ? buffer.slice(0, -1) : buffer);
    }
    textarea!.keydown(new KeyboardEvent("keydown", { key: 'Escape', bubbles: true, cancelable: true }));
    expect(maybeEditorIn(root)).toBeNull();
    expect(pageToDto(doc.byId[blockId].page)!.blocks[0].raw).toBe(typed);
  } finally { dispose(); }
});

it.each(["md", "org"] as const)("Backspace preserves a titleless logbook-only first block (%s)", (format) => {
  const raw = `:LOGBOOK:\n${CLOCK}\n:END:`;
  const { textarea, blockId, dispose } = mountPage(raw, true, format, true);
  try {
    expect(textarea!.value()).toBe("");
    expect(trailingVisibleEmptyLeaf({roots: [blockId]})).toBeNull();
    textarea!.keydown(new KeyboardEvent("keydown", {key: "Backspace", bubbles: true, cancelable: true}));
    expect(doc.byId[blockId]?.raw).toBe(raw);
  } finally { dispose(); }
});

describe("a CLOCK line outside a recognised drawer renders (GH #741)", () => {
  it.each([
    ["text after :END:", `DOING\n:LOGBOOK:\n${CLOCK}\n:END:  test`, "test"],
    ["backtick after :END:", `\`DOING\n:LOGBOOK:\n${CLOCK}\n:END:  \``, "DOING"],
    ["unterminated drawer", `DOING x\n:LOGBOOK:\n${CLOCK}`, "x"],
    ["closed clock in a paragraph", `a\nCLOCK: [2026-10-21 Wed 08:54:45]--[2026-10-21 Wed 09:00:00] =>  00:05:15\nb`, "00:05:15"],
  ])("%s", (_name, raw, visible) => {
    const { root, dispose } = mountPage(raw, false);
    try {
      expect(root.textContent).toContain(visible);
      expect(root.textContent).toContain("2026-10-21");
    } finally {
      dispose();
    }
  });
});

// Every consumer of a parsed clock/logbook/planning date, over both literal
// samples of the report, their org spellings, and every prefix and every
// single-character deletion of them (the shapes a user passes through while
// typing, and the damaged shapes an external edit leaves behind).
describe("no reader of a clock/logbook date throws on a damaged logbook (GH #741)", () => {
  const samples = [
    `DOING\n:LOGBOOK:\n${CLOCK}\n:END:  test`,
    `\`DOING\n:LOGBOOK:\n${CLOCK}\n:END:  \``,
    `DONE x\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]--[2026-10-21 Wed 09:00:00] =>  00:05:15\n:END:`,
    `TODO x\nSCHEDULED: <2026-10-21 Wed>\n:LOGBOOK:\n${CLOCK}\n:END:`,
  ];
  const variants = new Set<string>();
  for (const sample of samples) {
    variants.add(sample);
    for (let i = 0; i <= sample.length; i++) variants.add(sample.slice(0, i));
    for (let i = 0; i < sample.length; i++) variants.add(sample.slice(0, i) + sample.slice(i + 1));
  }
  const readers = (raw: string, format: "md" | "org") => {
    logbookInfo(raw, format);
    visibleBody(raw, "md");
    renderedBlockText(raw, format, { typographicGlyphs: false, stripLinks: false, removeTags: false, removeProperties: false });
  };
  it("the parse-only readers never throw", () => {
    for (const raw of variants) {
      for (const format of ["md", "org"] as const) {
        try { readers(raw, format); } catch (e) { throw new Error(`${format} ${JSON.stringify(raw)}: ${String(e)}`); }
      }
    }
  });
  it("a block renders, read-only and open for editing", () => {
    for (const raw of variants) {
      for (const editing of [false, true]) {
        let mounted: ReturnType<typeof mountPage> | null = null;
        try { mounted = mountPage(raw, editing); } catch (e) { throw new Error(`${editing ? "editing" : "reading"} ${JSON.stringify(raw)}: ${String(e)}`); }
        finally { mounted?.dispose(); endEdit("page-navigation"); resetStore(); document.body.innerHTML = ""; }
      }
    }
  }, 60_000); // ~2 s here, over 5 s on the hosted Linux runner (full CI 39694278146)
});

describe("timestampText never throws on a timestamp shape it does not know (GH #741)", () => {
  const point = (hour: number, min: number) => ({ active: false, date: { year: 2026, month: 10, day: 21 }, wday: "Wed", time: { hour, min } });
  const ts = (kind: string, date: unknown) => ({ k: "timestamp", ts: kind, date, span: [0, 1] }) as unknown as TimestampInline;
  it("formats a clock start, a stopped clock, a range and a date", () => {
    expect(timestampText(ts("Clock", ["Started", point(8, 54)]))).toEqual({ text: "[2026-10-21 Wed 08:54]", active: false });
    expect(timestampText(ts("Clock", ["Stopped", { start: point(8, 54), stop: point(9, 0) }]))).toEqual({
      text: "[2026-10-21 Wed 08:54--2026-10-21 Wed 09:00]", active: false });
    expect(timestampText(ts("Date", point(8, 54))).text).toBe("[2026-10-21 Wed 08:54]");
  });
  it.each([
    ["null date", null], ["empty object", {}], ["empty array", []], ["unknown pair", ["Paused", {}]],
    ["pair with junk", ["Started", 7]], ["range missing stop", { start: point(1, 2) }], ["date without fields", { date: {} }],
    ["a string", "x"],
  ])("%s", (_name, date) => {
    for (const kind of ["Date", "Range", "Scheduled", "Deadline", "Closed", "Clock", "Other"]) {
      const out = timestampText(ts(kind, date));
      expect(typeof out.text).toBe("string");
      expect(typeof out.active).toBe("boolean");
    }
  });
});

describe("typing DOING keeps the caret on the task line (GH #741)", () => {
  it("text typed after the auto-filled clock-in lands after DOING, not after :END:", () => {
    const { textarea, blockId, dispose } = mountPage("", true);
    try {
      for (const ch of "DOING test") typeChar(textarea!, ch);
      const raw = doc.byId[blockId].raw;
      expect(raw).toMatch(/^DOING test\n:LOGBOOK:\nCLOCK: \[\d{4}-\d\d-\d\d \w{3} \d\d:\d\d:\d\d\]\n:END:$/);
      expect(textarea!.value()).toBe("DOING test");
      expect(textarea!.selection()[0]).toBe("DOING test".length);
      expect(textarea!.selection()[1]).toBe("DOING test".length);
    } finally {
      dispose();
    }
  });

  it("the same in an Org page", () => {
    const { textarea, blockId, dispose } = mountPage("", true, "org");
    try {
      for (const ch of "DOING test") typeChar(textarea!, ch);
      expect(doc.byId[blockId].raw).toMatch(/^DOING test\n:LOGBOOK:\nCLOCK: \[[^\]]+\]\n:END:$/);
      expect(textarea!.selection()[0]).toBe("DOING test".length);
    } finally {
      dispose();
    }
  });

  it("a caret inside the title survives the clock-in of a longer task", () => {
    const { textarea, blockId, dispose } = mountPage("TODO task", true);
    try {
      textarea!.select(0, 4);
      for (const ch of "DOING") typeChar(textarea!, ch); // select "TODO", type over it
      expect(doc.byId[blockId].raw).toMatch(/^DOING task\n:LOGBOOK:\nCLOCK: \[[^\]]+\]\n:END:$/);
      expect(textarea!.selection()[0]).toBe(5);
      typeChar(textarea!, "!");
      expect(doc.byId[blockId].raw).toMatch(/^DOING! task\n:LOGBOOK:/);
    } finally {
      dispose();
    }
  });
});

// A marker change made by a command (Ctrl+Enter here; the slash marker, paste and
// format edits share the path) writes the clock-in/out into the store. The
// textarea must take the store's text, or the next keystroke commits the
// pre-transition text and drops the clock change (review R1 of GH #741).
describe("a command marker change keeps its clock change when you keep typing (GH #741)", () => {
  const ctrlEnter = (ta: EditorDriver) =>
    ta.keydown(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
  const flush = () => new Promise<void>((r) => queueMicrotask(r));

  it.each(["md", "org"] as const)("GH829 Ctrl+Enter twice then Enter preserves the clock on the original task (%s)", async format => {
    setWorkflow("todo");
    const { root, textarea, blockId, dispose } = mountPage("", true, format);
    try {
      for (const ch of "测试") typeChar(textarea!, ch);
      ctrlEnter(textarea!);
      await flush();
      expect(textarea!.value()).toBe("TODO 测试");
      ctrlEnter(textarea!);
      await flush();
      expect(textarea!.value()).toBe("DOING 测试");
      expect(textarea!.selection()).toEqual([8, 8]);
      const clocked = doc.byId[blockId].raw;
      expect(logbookInfo(clocked, format).rows).toHaveLength(1);
      textarea!.keydown({ key: "Enter" });
      await flush();
      expect(doc.byId[blockId].raw).toBe(clocked);
      const sibling = maybeEditorIn(root)!;
      expect(sibling.blockId).not.toBe(blockId);
      expect(sibling.value()).toBe("");
      sibling.type("next block");
      expect(doc.byId[sibling.blockId!].raw).toBe("next block");
      expect(root.textContent).not.toMatch(/LOGBOOK|CLOCK:|:END:/);
    } finally { dispose(); setWorkflow("now"); }
  });

  it.each(["md", "org"] as const)("GH829 a mid-title split or DONE cycle keeps the drawer with its task (%s)", async format => {
    setWorkflow("todo");
    try { for (const done of [false, true]) {
      const { root, textarea, blockId, dispose } = mountPage("", true, format);
      try {
        for (const ch of "first second") typeChar(textarea!, ch);
        ctrlEnter(textarea!);
        await flush();
        ctrlEnter(textarea!);
        await flush();
        if (done) {
          ctrlEnter(textarea!);
          await flush();
          expect(textarea!.value()).toBe("DONE first second");
          expect(logbookInfo(doc.byId[blockId].raw, format).rows[0].end).not.toBeNull();
        }
        const prefix = done ? "DONE first " : "DOING first ";
        const drawer = doc.byId[blockId].raw.slice(doc.byId[blockId].raw.indexOf("\n"));
        textarea!.select(prefix.length);
        textarea!.keydown({ key: "Enter" });
        await flush();
        expect(doc.byId[blockId].raw).toBe(prefix + drawer);
        const sibling = maybeEditorIn(root)!;
        expect(sibling.value()).toBe("second");
        expect(doc.byId[sibling.blockId!].raw).toBe("second");
        expect(root.textContent).not.toMatch(/LOGBOOK|CLOCK:|:END:/);
      } finally { dispose(); }
    } } finally { setWorkflow("now"); }
  });

  it("DOING to DONE clocks out and stays clocked out", async () => {
    const { textarea, blockId, dispose } = mountPage(`DOING taskA\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:00:00]\n:END:`, true);
    try {
      textarea!.select(11, 11);
      ctrlEnter(textarea!);
      await flush();
      expect(textarea!.value()).toBe("DONE taskA");
      typeChar(textarea!, "x");
      expect(doc.byId[blockId].raw).toMatch(/^DONE taskAx\n:LOGBOOK:\nCLOCK: \[2026-10-21 Wed 08:00:00\]--\[[^\]]+\] =>\s+\d{2,}:\d\d:\d\d\n:END:$/);
    } finally {
      dispose();
    }
  });

  it("TODO to DOING keeps the new clock-in next to an old one", async () => {
    const closed = "CLOCK: [2026-10-20 Tue 08:00:00]--[2026-10-20 Tue 09:00:00] =>  01:00:00";
    const { textarea, blockId, dispose } = mountPage(`TODO taskB\n:LOGBOOK:\n${closed}\n:END:`, true);
    try {
      textarea!.select(10, 10);
      ctrlEnter(textarea!);
      await flush();
      expect(doc.byId[blockId].raw.match(/CLOCK:/g)).toHaveLength(2);
      typeChar(textarea!, "x");
      const raw = doc.byId[blockId].raw;
      expect(raw).toMatch(/^DOING taskBx\n:LOGBOOK:\n/);
      expect(raw.match(/CLOCK:/g)).toHaveLength(2);
    } finally {
      dispose();
    }
  });
});
