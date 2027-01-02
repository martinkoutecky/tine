// Links on the screen that lead to nothing look weaker, a reference to a block that is gone looks broken, and with whatever
// names a page stands its icon (chapter 04). The text knows nothing of it: a link says what it names, and a style sheet says
// how these names look.
import { each } from "../channel";
import type { Answer, Asking, Core, Icon, Question } from "../channel";
import { givenId, idAsWritten, pageName, said } from "../surface";
import { namesDrawn, whenDrawn } from "./drawn";

interface Kind {
  /** What names something, and where it says so. */
  readonly names: string;
  readonly nameOf: (element: HTMLElement) => string | undefined;
  readonly question: (names: string[]) => Question;
  /** How each looks that is not as any other; null: that is not known yet. */
  readonly look: (answer: Answer) => ReadonlyMap<string, Look> | null;
}
/** The rules for one name; null: its picture isn't there yet. */
type Look = (addressOf: AddressOf) => string | null;

/** By which a file of the graph is drawn; null: it isn't there, or not known yet. */
type AddressOf = (file: string) => string | null;

const quoted = (text: string): string => `"${CSS.escape(text)}"`;

/** The icon stands before the name, in a link before its brackets. A picture is as high as a capital letter with some room. */
function iconOf(name: string, icon: Icon, addressOf: AddressOf): string | null {
  const is = quoted(name);
  const links = `.mark:is(.PageLink, .Tag):not(.written)[data-to=${is}]`;
  const others = `:is(.title[data-title=${is}], [data-page=${is}])`;
  const inList = `.icon:has(+ [data-page=${is}]){display:none;}`; // a place in a list has one picture, and this one is its own
  if ("Words" in icon) {
    return `${inList}${links}::before{content:${quoted(icon.Words)} "\\2009";}${others}::before{content:${quoted(icon.Words)};margin-inline-end:var(--icon-room,.3em);}`;
  }
  const address = addressOf(icon.Picture);
  if (address === null) return null;
  return `${inList}:is(${links},${others})::before{padding-left:1.4em;background:url("${CSS.escape(address)}") 0 50%/1.1em 1.1em no-repeat;content:"";}`;
}

const kinds: readonly Kind[] = [
  {
    // the one that is being written keeps its colour until the cursor has left it
    names: ".mark:is(.PageLink, .Tag.bare):not(.here)",
    nameOf: ({ dataset }) => dataset["to"],
    question: (names) => ({ Named: { names: names.map(pageName) } }),
    look({ rows, whole }) {
      if (whole !== "Yes" || !("Names" in rows)) return null;
      const missing = rows.Names.filter((n) => n.page === null).map((n) => said(n.name));
      return new Map(missing.map((is) => [is, () => `.mark:is(.PageLink, .Tag.bare)[data-to=${quoted(is)}]{color: var(--tine-missing-page-color, var(--missing, var(--weak-link))); text-decoration: var(--missing-line);}`]));
    },
  },
  {
    names: ".mark:is(.PageLink, .Tag), .title, [data-page]",
    nameOf: ({ dataset }) => dataset["to"] ?? dataset["title"] ?? dataset["page"],
    question: (names) => ({ Named: { names: names.map(pageName) } }),
    look({ rows, whole }) {
      if (whole !== "Yes" || !("Names" in rows)) return null;
      return new Map(rows.Names.flatMap(({ name, icon }): [string, Look][] => (icon ? [[said(name), (addressOf) => iconOf(said(name), icon, addressOf)]] : [])));
    },
  },
  {
    names: ".mark.BlockLink:not(.slot)", // one without words of its own says it itself (`quoted.ts`)
    nameOf: ({ dataset }) => dataset["to"],
    question: (ids) => ({ Quotes: { ids: ids.map(givenId) } }),
    look({ rows, whole, not_read }) {
      if (whole !== "Yes" || !("Quotes" in rows)) return null;
      if (not_read.length) return new Map(); // it may stand on that page (F5)
      const gone = rows.Quotes.filter((q) => !q.of).map((q) => idAsWritten(q.id));
      return new Map(gone.map((id) => [id, () => `.mark.BlockLink:not(.slot)[data-to=${quoted(id)}]{text-decoration: line-through; color: var(--quiet);}`]));
    },
  },
];

/** Of so many it is known how they look, also when they have left the screen: who comes back is drawn so at once, and not once more a moment later. */
const KEPT = 500;

export function markLinks(core: Core): void {
  const looks = kinds.map((kind) => looksAfter(core, kind));
  whenDrawn(() => each(looks, (look) => look()));
}

function looksAfter(core: Core, kind: Kind): () => void {
  let asked: Asking | null = null;
  let last = "";
  /** By name. */
  const known = new Map<string, Look>();
  /** The rules that the page has, by name. */
  const given = new Map<string, string>();
  let sheets: readonly CSSStyleSheet[] = [];
  /** The pictures that are drawn now: another address comes when one changes. */
  const pictures = new Map<string, { address: string | null; readonly end: () => void }>();
  let used = new Set<string>();
  const addressOf = (file: string): string | null => {
    used.add(file);
    if (!pictures.has(file)) {
      const take = (address: string | null): void => {
        const picture = pictures.get(file);
        if (picture) picture.address = address;
        draw();
      };
      pictures.set(file, { address: null, end: core.file(file, (address) => queueMicrotask(() => take(address))) });
    }
    return pictures.get(file)!.address;
  };
  /** What is new comes in a sheet of its own: then WebKit asks only the elements it is about how they look. For a sheet that is another than before it asks all (1 ms and 45). */
  function draw(): void {
    used = new Set();
    const now = new Map([...known].flatMap(([name, look]) => ((rules) => (rules === null ? [] : [[name, rules] as const]))(look(addressOf))));
    for (const [file, { end }] of pictures) if (!used.has(file)) (pictures.delete(file), end());
    if ([...given].some(([name, rules]) => now.get(name) !== rules)) {
      document.adoptedStyleSheets = document.adoptedStyleSheets.filter((sheet) => !sheets.includes(sheet));
      sheets = [];
      given.clear();
    }
    const more = [...now].filter(([name]) => !given.has(name));
    if (!more.length) return;
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(`@layer tine{${more.map(([, rules]) => rules).join("\n")}}`);
    sheets = [...sheets, sheet];
    document.adoptedStyleSheets.push(sheet);
    for (const [name, rules] of more) given.set(name, rules);
  }
  return () => {
    const names = namesDrawn(kind.names, kind.nameOf);
    if (names.join("\n") === last) return;
    last = names.join("\n");
    asked?.end();
    asked = !names.length
      ? null
      : core.ask(kind.question(names), names.length, (answer) => {
          const looks = answer && kind.look(answer);
          if (!looks) return;
          if (known.size > KEPT) known.clear();
          for (const name of names) {
            const look = looks.get(name);
            if (look) known.set(name, look);
            else known.delete(name);
          }
          draw();
        });
  };
}
