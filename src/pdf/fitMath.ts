/** Shrink every formula wider than the paper to it. Paper cannot scroll, and only
 *  the printer knows how wide it is, so each formula's narrowest width is measured
 *  here (in its own font size) and the paper's width, through `main`'s container
 *  unit, decides at print time; a formula that fits keeps its size. Call once the
 *  fonts are ready, in a frame that has a width. One layout for all formulas. */
export function fitMathToPaper(doc: Document): void {
  const main = doc.querySelector("main"), view = doc.defaultView;
  if (!main || !view) return;
  const inner = (el: Element) => {
    const style = view.getComputedStyle(el);
    return el.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
  };
  // A cell or a board's card is only as wide as its column: what holds the outermost table or board
  // says how far in it starts.
  const holder = (el: Element): Element => {
    const out = el.closest("table, .sheet-board") ?? (view.getComputedStyle(el).display.startsWith("inline") ? el : null);
    return out ? holder(out.parentElement!) : el;
  };
  const formulas = [...main.querySelectorAll<HTMLElement>(".math")].flatMap(math => {
    const typeset = math.querySelector<HTMLElement>(".katex-html");
    return typeset ? [{ math, typeset }] : [];
  });
  // Display formulas never break on paper; inline ones break between their parts.
  // Measured large: a screen rounds the letter widths of small text, paper does not.
  for (const { math, typeset } of formulas) math.style.fontSize = "100px", typeset.style.cssText = `display:inline-block;width:min-content;white-space:${math.classList.contains("math-display") ? "nowrap" : "normal"}`;
  const room = inner(main);
  const sizes = formulas.map(({ math, typeset }) => ({
    indent: Math.max(0, room - inner(holder(math.parentElement!))),
    ems: (typeset.getBoundingClientRect().width + 1) / 100,
  }));
  main.style.setProperty("container-type", "inline-size");
  formulas.forEach(({ math, typeset }, i) => {
    typeset.removeAttribute("style");
    math.style.fontSize = ""; // stays so where container units are unknown
    math.style.fontSize = `min(1em, calc((100cqi - ${sizes[i].indent}px) / ${sizes[i].ems}))`;
  });
}
