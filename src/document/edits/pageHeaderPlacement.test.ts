import { afterEach, expect, it, vi } from "vitest";
import { loadBrowserCore } from "../../interface/browserCore";
import { installDiskHost } from "../../diskHost.test.support";
import { openInHost } from "../../components/hostConflict.test.support";
import { endEdit, startEditing } from "../editorController";
import { focusPane, focusedPaneId, resetPaneLayoutToSingle, splitPane } from "../../navigation/panes";
import type { PageRead } from "../../types";
import { beginPageHeaderEdit, ensureEmptyBlock, finishPageHeaderEdit, flushPage, loadRoutedPage,
  loadedPage, promotePagePreamble, redo, resetStore, resolveConflict, setPageProperty, setRaw, undo } from "..";
import { bindTestHost } from "../host/wiring.test.support";
import { outlineChange } from "../kernel";
import { doc } from "../model";

const encode = (text: string) => new TextEncoder().encode(text);
const samples = [
  ["empty", "pages/Note.md", ""],
  ["blocks", "pages/Note.md", "- Body\n- Tail\n"],
  ["header and blocks", "pages/Note.md", "tags:: old\n- Body\n"],
  ["header only", "pages/Note.md", "tags:: old\n"],
  ["ordinary block with properties", "pages/Note.md", "- Body\n  tags:: block\n"],
  ["unmarked property root", "pages/Note.md", "- tags:: old\n- Body\n"],
  ["header above a property-only block", "pages/Note.md", "tags:: old\n- status:: body\n- Body\n"],
  ["preamble", "pages/Note.md", "Opening text.\n\n- Body\n"],
  ["header and preamble", "pages/Note.md", "tags:: old\n\nOpening text.\n\n- Body\n"],
  ["two property groups in the preamble", "pages/Note.md", "tags:: old\n\nstatus:: later\n\n- Body\n"],
  ["Org", "pages/Note.org", "#+tags: old\nOpening text.\n* Body\n"],
  ["journal", "journals/2026_10_19.md", "tags:: old\n- Body\n"],
  ["CRLF", "pages/Note.md", "tags:: old\r\n\r\nOpening text.\r\n\r\n- Body\r\n"],
] as const;

afterEach(() => {
  resetStore();
  vi.restoreAllMocks();
});

it.each(samples)("%s keeps its roots and exact file bytes through page-header edits", async (_sample, path, initial) => {
  const { BrowserGraph } = await loadBrowserCore();
  const rows: unknown[][] = [];
  for (const sequence of ["property", "header editor", "preamble", "active block", "two panes", "external"] as const) {
    resetStore();
    vi.restoreAllMocks();
    const graph = new BrowserGraph([path], [encode(initial)], '{"editable":true}');
    try {
      const read = (): PageRead => ({
        ...JSON.parse(graph.get_page_by_path_json(path)).page,
        rev: String(graph.version(path)),
      });
      let file: string = initial;
      const { name, kind } = read();
      expect(loadRoutedPage(read())).toBeNull();
      ensureEmptyBlock(name, { afterProperties: true });
      const errors: unknown[] = [];
      let writes = 0;
      installDiskHost(await bindTestHost(), {
        read,
        write: (key, dto) => {
          expect(key).toBe(path);
          const answer = JSON.parse(graph.submit_page_json(key, JSON.stringify(dto), graph.version(key)));
          if (!answer.written) {
            errors.push(answer.refused);
            throw new Error("Page save refused");
          }
          file = answer.written.text;
          writes++;
          return String(graph.version(key));
        },
      });
      const ids = new Map<string, number>();
      const record = async (label: string, result?: unknown) => {
        const saved = await flushPage(name);
        expect(writes, `${sequence}: ${label}`).toBeLessThanOrEqual(1);
        if (["open", "materialize", "ordinary insertion above a header", "second edit after external write"].includes(label)) {
          expect(writes, `${sequence}: ${label}`).toBe(0);
        }
        writes = 0;
        const roots = loadedPage(name)!.roots.map(id => {
          if (!ids.has(id)) ids.set(id, ids.size + 1);
          const root = doc.byId[id];
          return [ids.get(id), root.raw, root.originatedFromPageHeader === true];
        });
        rows.push([sequence, label, roots, file, saved, result ?? null, errors.splice(0)]);
      };
      const replay = async () => {
        await record("Undo", undo());
        redo();
        await record("Redo");
      };
      await record("open");
      if (sequence === "property") {
        setPageProperty(name, "status", "added");
        await record("add first key");
        await replay();
        setPageProperty(name, "status", "edited");
        await record("edit key");
        await replay();
        setPageProperty(name, "tags", null);
        await record("clear original key");
        await replay();
        setPageProperty(name, "status", null);
        await record("clear last key");
        await replay();
      } else if (sequence === "header editor") {
        setPageProperty(name, "tags", "old");
        await record("have a key");
        const header = beginPageHeaderEdit(name);
        await record("materialize", !!header);
        if (header) {
          setRaw(header, "tags:: edited");
          await record("type");
          await replay();
          setRaw(header, "");
          finishPageHeaderEdit(header);
          await record("erase and close");
          if (_sample === "two property groups in the preamble") {
            await record("open the exposed property group", !!beginPageHeaderEdit(name));
          }
          if (_sample === "header above a property-only block") {
            const insert = outlineChange({
              verb: "insert_outline", place: { at: "slot", page: name, parent: null, index: 0 },
              blocks: [{ raw: "tags:: edited", children: [] }],
            }, [name]);
            expect(insert).toEqual({ refused: "header_root" });
            await record("ordinary insertion above a header", insert);
          }
          await replay();
          if (undo()) {
            await record("restore");
            setPageProperty(name, "tags", null);
            await record("remove through panel");
            await replay();
          }
        }
      } else if (sequence === "preamble") {
        await record("materialize", !!beginPageHeaderEdit(name));
        await record("promote", !!promotePagePreamble(name));
        await replay();
      } else if (sequence === "active block") {
        const body = loadedPage(name)!.roots.at(-1);
        if (body) startEditing(body, 0);
        setPageProperty(name, "status", "active");
        await record("add while editing");
        await replay();
        endEdit("blur");
      } else if (sequence === "two panes") {
        const route = { kind: "page", name, pageKind: kind } as const;
        resetPaneLayoutToSingle({ tabs: [{ history: [route], pos: 0, pinned: false }], activeIndex: 0 });
        const left = focusedPaneId();
        const right = splitPane(left, "row", { focusNew: false })!;
        expect(right).toBeTruthy();
        setPageProperty(name, "status", "left");
        await record("add in first pane");
        focusPane(right);
        setPageProperty(name, "review", "right");
        await record("add in second pane");
        await replay();
        resetPaneLayoutToSingle();
      } else {
        setPageProperty(name, "status", "first");
        await record("first edit");
        // The page is open, so its text was typed on the one the file had.
        await openInHost(name);
        file = path.endsWith(".org") ? "* External text\n" : "- External text\n";
        expect(graph.replace_files([path], [encode(file)])).toBeTruthy();
        setPageProperty(name, "status", "second");
        endEdit("blur");
        await record("second edit after external write");
        await record("use disk", await resolveConflict(name, "disk"));
        await replay();
      }
    } finally {
      graph.free();
    }
  }
  expect(rows.map(row => JSON.stringify(row)).join("\n")).toMatchSnapshot();
});
