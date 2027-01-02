// Safe outline tree rendering with cycle, depth, and item-count bounds (hostile-PDF rule 2).
import type { PdfDest } from "pdfjs-dist/web/pdf_viewer.mjs";
import { say } from "../../speech";
import { MAX_OUTLINE_DEPTH, MAX_OUTLINE_ITEMS } from "./limits";

export interface RawOutlineItem {
  readonly title: string;
  readonly dest?: PdfDest | null | undefined;
  readonly url?: string | null | undefined;
  readonly unsafeUrl?: string | undefined;
  readonly items?: readonly RawOutlineItem[] | undefined;
}

export interface OutlineHandlers {
  readonly onDest: (dest: PdfDest) => void;
  readonly onExternal: (url: string) => void;
}

/** Renders a PDF outline into `container`, guarding against cyclic, ultra-deep, or huge outlines. */
export function renderOutline(container: HTMLElement, items: readonly RawOutlineItem[] | null, handlers: OutlineHandlers): void {
  container.replaceChildren();
  if (!items || !items.length) {
    const empty = document.createElement("p");
    empty.className = "pdf-empty";
    empty.textContent = say("pdf.noOutline");
    container.append(empty);
    return;
  }
  const seen = new WeakSet<RawOutlineItem>();
  let count = 0;
  let isCut = false;

  const build = (nodes: readonly RawOutlineItem[], depth: number): HTMLUListElement | null => {
    if (depth > MAX_OUTLINE_DEPTH || count >= MAX_OUTLINE_ITEMS) return ((isCut = true), null);
    const ul = document.createElement("ul");
    ul.className = "pdf-outline-list";
    for (const node of nodes) {
      if (seen.has(node)) continue;
      if (count >= MAX_OUTLINE_ITEMS) {
        isCut = true;
        break;
      }
      seen.add(node);
      count++;
      const li = document.createElement("li");
      const row = document.createElement("div");
      row.className = "pdf-outline-row";
      const children = node.items && node.items.length > 0 ? build(node.items, depth + 1) : null;
      if (children) {
        const toggle = document.createElement("button");
        toggle.type = "button";
        toggle.className = "pdf-outline-toggle";
        toggle.setAttribute("aria-expanded", "true");
        toggle.textContent = "▾";
        toggle.addEventListener("click", () => {
          const open = toggle.getAttribute("aria-expanded") === "true";
          toggle.setAttribute("aria-expanded", String(!open));
          toggle.textContent = open ? "▸" : "▾";
          children.hidden = open;
        });
        row.append(toggle);
      } else {
        const spacer = document.createElement("span");
        spacer.className = "pdf-outline-spacer";
        row.append(spacer);
      }
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "pdf-outline-item";
      btn.textContent = node.title.trim() || "—";
      btn.title = btn.textContent;
      const dest = node.dest ?? null;
      const extUrl = node.url ?? node.unsafeUrl ?? null;
      btn.addEventListener("click", () => {
        if (dest !== null) handlers.onDest(dest);
        else if (extUrl) handlers.onExternal(extUrl);
      });
      row.append(btn);
      li.append(row);
      if (children) li.append(children);
      ul.append(li);
    }
    return ul.childElementCount > 0 ? ul : null;
  };

  const tree = build(items, 0);
  if (tree) container.append(tree);
  else {
    const empty = document.createElement("p");
    empty.className = "pdf-empty";
    empty.textContent = say("pdf.noOutline");
    container.append(empty);
  }
  if (!isCut) return;
  const more = document.createElement("p");
  more.className = "pdf-empty";
  more.textContent = say("pdf.moreOutline");
  container.append(more);
}
