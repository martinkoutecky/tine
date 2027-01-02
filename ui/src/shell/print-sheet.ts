// Renders one frozen print snapshot in the hidden print window (`index.html?print={ticket}`), always in light theme
// on white paper, awaits KaTeX formulas, picture decoding, and fonts, then signals `print_ready` / `print_failed`.
import { fileUrl, printData, printFailed, printOver, printReady, type PrintMargins, type PrintPayload } from "../channel";
import "./formula.css";
// what the core writes for paper has the names of these
import "./queries.css";
import "./answer-table.css";
import "./calculated.css";
import "./entries.css";
import "./quoted.css";
import "./slots.css";
import "./tree.css";
import "./way.css";
import "./worked.css";
import "./print.css";

const MARGIN_MM: Readonly<Record<PrintMargins, number>> = { Narrow: 10, Normal: 18, Wide: 28 };

function setPageRule(margins: PrintMargins): void {
  const mm = MARGIN_MM[margins];
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(
    `@page { margin: ${mm}mm; @bottom-center { content: counter(page) " / " counter(pages); font-size: 9pt; } }`,
  );
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
}

async function typesetFormulas(root: ParentNode): Promise<void> {
  const nodes = [...root.querySelectorAll<HTMLElement>(".slot.math .formula[data-tex]")];
  if (!nodes.length) return;
  const katex = (await import("./katex")).default;
  for (const el of nodes) {
    const tex = el.dataset["tex"] ?? "";
    const displayMode = el.dataset["display"] === "1";
    const written = el.textContent ?? tex;
    try {
      el.textContent = "";
      katex.render(tex, el, { displayMode, throwOnError: true, strict: false, trust: false, maxSize: 100, maxExpand: 1000 });
    } catch {
      el.textContent = written;
      el.classList.add("bad");
    }
  }
}

function hydratePictures(root: ParentNode, pictures: Readonly<Record<string, string | null | undefined>>): Promise<void> {
  const imgs = [...root.querySelectorAll<HTMLImageElement>("img[data-file]")];
  const wait = imgs.map(
    (img) =>
      new Promise<void>((resolve) => {
        const file = img.dataset["file"] ?? "";
        const version = pictures[file] ?? null;
        const missing = (): void => {
          const fallback = document.createElement("span");
          fallback.className = "missing";
          fallback.textContent = img.alt || file.slice(file.lastIndexOf("/") + 1);
          img.replaceWith(fallback);
          resolve();
        };
        if (version === null) return missing();
        img.onload = () => void img.decode().catch(() => undefined).finally(resolve);
        img.onerror = missing;
        img.src = fileUrl(`${file}?${version}`);
      }),
  );
  return Promise.all(wait).then(() => undefined);
}

/**
 * In a deep outline each step in becomes smaller, so that half of the width stays for words: WebKitGTK makes the page smaller
 * only so far, and then cuts it off. A table wider than the paper is made smaller, too, and only then its words are broken.
 * The width stays for a PDF, whose paper is known: else a long table has gaps, of a first pass at another width.
 */
function fit(root: HTMLElement, { margins, target }: PrintPayload): void {
  root.style.width = `${210 - 2 * MARGIN_MM[margins]}mm`;
  const depths = [...root.querySelectorAll<HTMLElement>(".row")].map((row) => Number(row.style.getPropertyValue("--depth")));
  root.style.setProperty("--deepest", String(depths.reduce((a, b) => Math.max(a, b), 0)));
  for (const table of root.querySelectorAll("table")) {
    const [room, wide] = [table.parentElement!.clientWidth, table.offsetWidth];
    if (wide <= room) continue;
    table.classList.add("narrowed");
    table.style.fontSize = `${Math.max(0.5, room / wide)}em`;
    table.classList.toggle("broken", table.offsetWidth > room + 1);
  }
  if (target !== "Pdf") root.style.width = "";
}

const settle = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

export async function runPrintSheet(ticket: number): Promise<void> {
  try {
    const payload = await printData(ticket);
    const root = document.getElementById("window");
    if (!payload || !root) return void (await printFailed(ticket, ""));
    document.title = payload.title;
    document.documentElement.dataset.look = "Light";
    document.documentElement.dir = payload.sides.is_mirrored ? "rtl" : "ltr";
    document.documentElement.classList.toggle("outline-right", payload.sides.outline_from_right);
    document.body.classList.add("print-sheet", `size-${payload.size}`);
    setPageRule(payload.margins);
    root.innerHTML = payload.html;
    await Promise.all([typesetFormulas(root), hydratePictures(root, payload.pictures)]);
    await Promise.race([document.fonts.ready.catch(() => undefined), settle(2000)]);
    fit(root, payload);
    window.addEventListener("afterprint", () => void printOver(ticket));
    await printReady(ticket);
  } catch (e) {
    await printFailed(ticket, e instanceof Error ? e.message : String(e)).catch(() => undefined);
  }
}
