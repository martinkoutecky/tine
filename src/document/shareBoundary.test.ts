import { expectTypeOf, it } from "vitest";
import type { NativeTineLinks } from "../nativeTineLinks";
// @ts-expect-error The recovery record is private to the document owner.
import type { ShareRecovery } from "./edits/share";

type Inbox = NonNullable<NativeTineLinks["inbox"]>;
type Listing = Awaited<ReturnType<Inbox["list"]>>;
type Item = Listing["items"][number];
type Append = Listing["appendToDay"];
type Written = Extract<Awaited<ReturnType<Append>>, { kind: "written" }>;

it("takes only intake data and returns an opaque block receipt", () => {
  expectTypeOf<keyof Inbox>().toEqualTypeOf<"list" | "subscribe">();
  expectTypeOf<keyof Item>().toEqualTypeOf<"id" | "ordinal" | "state" | "content">();
  expectTypeOf<keyof Item["content"]>().toEqualTypeOf<"source" | "created" | "text" | "title" | "url" | "resources">();
  expectTypeOf<Parameters<Append>>().toEqualTypeOf<[Item["ordinal"], Item["id"], Item["content"]]>();
  expectTypeOf<keyof Written["receipt"]>().toEqualTypeOf<never>();
});
