// Browser observation boundary: real components and shipped styles, bounded DTO fixture.
import { blockNow, pageNow } from "../../src/tests/shownNow.test.support";
import { render } from "solid-js/web";
import { backend } from "../../src/interface";
import { initParser } from "../../src/text/parse";
import { setDoc } from "../../src/document/model";
import { LinkedReferences } from "../../src/references/view/LinkedReferences";
import { UnlinkedReferences } from "../../src/references/view/UnlinkedReferences";
import { DatePicker } from "../../src/components/DatePicker";
import { openDatePicker } from "../../src/ui";
import { setSectionOverride } from "../../src/references/referenceSectionState";
import "../../src/styles/inter.css";
import "../../src/styles/theme.css";
import "../../src/styles/app.css";
import "../../src/styles/ls-shim.css";

await initParser();
const groups = [{ page: "Source", kind: "page" as const,
  blocks: [{ id: "mention", raw: "Target", collapsed: false, children: [] }] }];
backend().getBacklinks = async () => ({ rev: "0", answer: groups });
backend().getUnlinkedRefs = async () => ({ rev: "0", answer: groups });
setDoc({ byId: { task: { id: "task", raw: "TODO Calendar fixture", page: "Source", parent: null, collapsed: false, children: [], ...blockNow() } },
  pages: [{ name: "Source", kind: "page", title: "Source", roots: ["task"], preBlock: null, format: "md", readOnly: false, guide: false, ...pageNow() }], feed: [], loaded: true });
setSectionOverride("linked", "Target", true);
setSectionOverride("unlinked", "Target", false);
render(() => <main style={{ padding: "40px", width: "640px" }}>
  <h1>Reference controls</h1>
  <LinkedReferences name="Target" />
  <UnlinkedReferences name="Target" />
  <button id="open-calendar" onClick={() => openDatePicker("task", "scheduled", 360, 210)}>Schedule task</button>
  <DatePicker />
</main>, document.getElementById("root")!);
