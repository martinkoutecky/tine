import { expect, it } from "vitest";
import record from "../../tests/fixtures/rename-bytes.json";
import { ensurePageLoaded, resetStore, setRaw, withUndoUnit } from "../document";
import { pageToDto } from "../document/convert";
import { buildPeer, NativePeer, type NativeReply } from "../document/host/nativeConformance.test.support";
import type { PublishedRevision } from "../document/host/protocol";
import { facetsOf } from "../render/facets";
import type { BlockDto } from "../types";
import { writeField } from "./fields";
import { planSheetFieldRename } from "./renameField";

const executable = await buildPeer();
const path = "pages/Sheet.md";

async function openFixture(peer: NativePeer, bytes: string) {
  resetStore();
  await peer.rpc({ op: "reset" });
  const { session, nextId } = await peer.rpc<{ session: number; nextId: number }>({ op: "reload" });
  await peer.rpc({ op: "external", path, bytes });
  const { key } = await peer.rpc<{ key: string }>({ op: "open", session, id: nextId, path, name: "Sheet" });
  const page = (await peer.mail(nextId)).find(item => item.answer?.id === nextId)?.page;
  if (page?.text.kind !== "page") throw new Error("Missing the native opened page");
  return { session, key, id: nextId + 1, dto: page.text.dto, version: page.version };
}

async function saveFixture(peer: NativePeer, { session, key, id, dto, version }: Awaited<ReturnType<typeof openFixture>>, bytes: string) {
  const submitted = await peer.rpc<NativeReply>({
    op: "submit", session, id, key, dto: pageToDto(dto.name), version, resolve: null, kinds: ["save-block"],
  });
  expect(submitted).toMatchObject({ reply: null, custody: true, bytes });
  await peer.rpc({ op: "resume" });
  const admitted = (await peer.mail(id)).find(item => item.answer?.id === id)?.answer;
  expect(admitted?.took).toBe(true);
  await peer.rpc({ op: "save", session, keys: [key] });
  const needs = [{ key, version: admitted!.version }];
  let published: PublishedRevision[] | null = null;
  for (let attempt = 0; published === null && attempt < 20; attempt++) {
    published = await peer.rpc<PublishedRevision[] | null>({ op: "wait", session, needs });
  }
  expect(published).toEqual([expect.objectContaining(needs[0])]);
}

it("keeps the recorded guarded-save bytes for Rename field", async () => {
  const peer = new NativePeer(executable);
  const recognizeProperties = (raw: string, format: "md" | "org") => facetsOf(raw, format).properties;
  try {
    for (const fixture of record) {
      const fixturePage = await openFixture(peer, fixture.input);
      const { dto } = fixturePage;
      const table = dto.blocks[0];
      const source = (block: BlockDto) => ({
        id: block.id, page: dto.name, raw: block.raw, format: "md" as const,
        recognizedProperties: recognizeProperties(block.raw, "md"),
      });
      const result = planSheetFieldRename({
        rowSource: "children", ownerWritable: true, schemaHome: "block",
        owner: source(table), rows: table.children.map(source), recognizeProperties,
        oldField: `prop:${fixture.oldName}`, newName: fixture.newName,
      });
      expect(result.ok, fixture.name).toBe(!fixture.refused);
      if (!result.ok) {
        expect(fixture.input, fixture.name).toBe(fixture.output);
        continue;
      }

      expect(ensurePageLoaded({ ...dto, id: path })).toBeNull();
      const plan = result.plan;
      withUndoUnit("sheet:rename-field", [plan.page], () => {
        setRaw(plan.ownerId, plan.ownerRaw, { timetracking: false });
        for (const row of plan.rows) setRaw(row.id, row.raw, { timetracking: false });
      });
      await saveFixture(peer, fixturePage, fixture.output);
    }
  } finally {
    resetStore();
    await peer.close();
  }
});

it("saves cell edits, clears and additions with the intended property spelling", async () => {
  const peer = new NativePeer(executable);
  const file = (lines: string) => `- Table\n  tine.view:: table\n  tine.fields:: status=text\n  - Row\n${lines}- Sibling\n`;
  try {
    for (const [before, value, after] of [
      ["    Status:: open\n", "done", "    Status:: done\n"],
      ["    Status:: done\n", "", ""],
      ["", "open", "    status:: open\n"],
      ["    Status:: open\n    status:: shadow\n", "done", "    Status:: done\n    status:: shadow\n"],
    ]) {
      const fixturePage = await openFixture(peer, file(before));
      expect(ensurePageLoaded({ ...fixturePage.dto, id: path })).toBeNull();
      const row = fixturePage.dto.blocks[0].children[0];
      expect(writeField(row.id, "prop:status", value)).toBe(true);
      await saveFixture(peer, fixturePage, file(after));
    }
  } finally {
    resetStore();
    await peer.close();
  }
});
