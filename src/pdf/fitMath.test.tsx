import { afterEach, expect, it, vi } from "vitest";
import { fitMathToPaper } from "./fitMath";

afterEach(() => { vi.restoreAllMocks(); document.body.replaceChildren(); });

/** jsdom lays nothing out: `data-w` is an element's inner width, and a formula is 5em wide. */
function sizeOf(body: string): string {
  document.body.innerHTML = `<main data-w="800">${body}</main>`;
  vi.spyOn(Element.prototype, "clientWidth", "get").mockImplementation(function (this: Element) { return Number(this.getAttribute("data-w")); });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue({ width: 499 } as DOMRect);
  const set: string[] = [];
  const math = document.querySelector<HTMLElement>(".math")!;
  Object.defineProperty(math.style, "fontSize", { set: (value: string) => { set.push(value); } });
  fitMathToPaper(document);
  return set.at(-1)!;
}
const formula = `<span class="math"><span class="katex-html">x</span></span>`;

it.each([
  ["a list", `<li data-w="760"><b>${formula}</b></li>`],
  ["a table cell", `<li data-w="760"><table data-w="300"><tbody><tr><td data-w="40">${formula}</td></tr></tbody></table></li>`],
  ["a table in a table", `<li data-w="760"><table data-w="300"><tbody><tr><td data-w="90"><table data-w="80"><tbody><tr><td data-w="20">${formula}</td></tr></tbody></table></td></tr></tbody></table></li>`],
  ["a sheet board's card", `<li data-w="760"><div class="sheet-board" data-w="760"><div class="sheet-board-col" data-w="200"><ul data-w="180"><li data-w="180">${formula}</li></ul></div></div></li>`],
])("in %s a formula has the paper's width less the indent of the block", (_, body) => {
  expect(sizeOf(body)).toBe("min(1em, calc((100cqi - 40px) / 5))");
});
