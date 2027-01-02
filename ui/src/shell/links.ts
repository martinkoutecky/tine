// Following a link by key: the one at the cursor, or one in the blocks that are selected; of several the user chooses (chapter 02).
import { createRoot } from "solid-js";
import { type Column, type Found, said } from "../surface";
import { say } from "../speech";
import type { Do } from "./do";
import type { How } from "./frame";
import { blocksOf } from "./leading";
import { openChoices, room } from "./parts";

/** In the column in which the user is (the one the command was given). */
export function followHere(all: Do, column: Column, how: How): void {
  const links = column.aims.links();
  const [first, second] = links;
  if (!first) return all.tell(say(column.aims.now().on?.at === null ? "links.none" : "command.nothingHere"), "soon");
  if (!second) return void all.follow(first.link, how);
  createRoot((closed) => {
    // a reference without words of its own shows an `id::`, by which nobody can choose: the block says more, once the core has answered
    const idOf = ({ link, words }: Found) => ("block" in link && words === String(link.block) ? link.block : null);
    const blockAt = blocksOf(all.frame.core, () => links.flatMap((found) => idOf(found) ?? []));
    const entries = links.map((found) => ({
      get words(): string {
        const id = idOf(found);
        return (id && blockAt(id)?.words) || wordsOf(found);
      },
      is: found.link,
    }));
    const at = column.boxOf(first.from, first.to) ?? { ...room(), bottom: room().top };
    void openChoices(at, say("links.menu"), entries).then((link) => (closed(), link && all.follow(link, how)));
  });
}

/** As one reads it in the text, and where it leads, if that does not say it. */
function wordsOf({ link, words }: Found): string {
  const to = "page" in link ? said(link.page) : "address" in link ? link.address.replace(/^mailto:/i, "") : "";
  return words.includes(to) ? words : `${words} → ${to}`;
}
