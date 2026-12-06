import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("I-12: feature file formats use tine_base::format::Format::from_path", () => {
  const files = {
    conflicts: "crates/tine-graph-features/src/conflicts.rs",
    pdf: "crates/tine-ops/src/pdf_graph.rs",
    pages: "crates/tine-ops/src/pages.rs",
    print: "crates/tine-graph-features/src/print.rs",
    parsed_text: "crates/tine-store/src/parsed_text.rs",
  };
  for (const [name, file] of Object.entries(files)) {
    let source = readFileSync(file, "utf8");
    // The derived conflict queue is a child module of conflicts.rs; scan both.
    if (name === "conflicts") source += readFileSync("crates/tine-graph-features/src/conflicts/queue.rs", "utf8");
    // print.rs reads no file and decides no format: Store::page and DocBlock::is_org carry it.
    if (name !== "print") {
      expect(source).toContain("use tine_base::format::Format;");
      expect(source, `I-12: ${name} must use Format::from_path, never a case-sensitive suffix twin`).toContain("Format::from_path(");
    }
    expect(source).not.toMatch(/ends_with\("\.org"\)/);
  }
});
