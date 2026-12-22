import { expect, it } from "vitest";
import { t } from "./index";

it("counted notices and reference labels preserve English sentences at singular, plural and large counts", () => {
  expect(t("editor-block-inserted-file", { count: 1 })).toBe("Inserted 1 file");
  expect(t("editor-block-inserted-file", { count: 3 })).toBe("Inserted 3 files");
  expect(t("editor-block-inserted-file", { count: 1001 })).toBe("Inserted 1001 files");
  expect(t("editor-references-linked-reference", { count: 1 })).toBe("1 Linked Reference");
  expect(t("editor-references-linked-reference", { count: 2 })).toBe("2 Linked References");
  expect(t("editor-references-linked-reference", { count: 1001 })).toBe("1001 Linked References");
  expect(t("editor-block-skipped-item-folders-and-oversized-byte-only-files-aren-t-pasted", { count: 1, mib: 64 })).toBe("Skipped 1 item; folders and byte-only files over 64 MiB aren't pasted");
  expect(t("editor-references-references-from", { action: "expand", page: "作者" })).toBe("Expand references from 作者");
  expect(t("editor-references-references-from", { action: "collapse", page: "作者" })).toBe("Collapse references from 作者");
});
