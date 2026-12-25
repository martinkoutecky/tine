import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { expectOrderedIn } from "./testOrder.test.support";

/**
 * The system-inset contract (GH #205, master a0afeb665 + e3b1c3868), checked
 * as text: jsdom applies no layout, so these pin the stylesheet shape that the
 * headless-Chromium harness (scripts/check-mobile-safe-area.mjs) measures.
 */
describe("mobile safe-area insets", () => {
  const sheets = readdirSync("src/styles").filter((f) => f.endsWith(".css"));
  const allCss = sheets.map((f) => readFileSync(`src/styles/${f}`, "utf8")).join("\n");
  const css = readFileSync("src/styles/app.css", "utf8");
  const help = readFileSync("src/styles/help.css", "utf8");
  const main = readFileSync("src/main.tsx", "utf8");
  const block = (sheet: string, selector: string) => {
    const at = sheet.startsWith(`${selector} {`) ? 0 : sheet.indexOf(`\n${selector} {`);
    expect(at, `${selector} exists`).toBeGreaterThanOrEqual(0);
    return sheet.slice(at, sheet.indexOf("\n}", at));
  };

  it("centralizes each platform inset behind one system token", () => {
    for (const side of ["top", "right", "bottom", "left"]) {
      expect(css).toContain(`--system-inset-${side}: env(safe-area-inset-${side}, 0px);`);
      expect(css).toContain(`--overlay-inset-${side}: var(--system-inset-${side});`);
    }
    // Every call site reads a token; env() appears only in the four definitions.
    expect(allCss.match(/env\(safe-area-inset-(?:top|right|bottom|left)(?:, 0px)?\)/gu)).toHaveLength(4);
    // Inline styles too: a raw env() would lift the Android keyboard dock a
    // second time above the already-inset native viewport (GH #716).
    const sources = readdirSync("src", { recursive: true, encoding: "utf8" })
      .filter((f) => /\.tsx?$/u.test(f) && !/\.test\.tsx?$/u.test(f));
    for (const f of sources) {
      expect(readFileSync(`src/${f}`, "utf8"), f).not.toMatch(/env\(safe-area-inset-[a-z]/u);
    }
  });

  it("gives Android's already-inset native viewport sole ownership", () => {
    const installation = "installSystemInsetOwner();";
    expect(main).toContain(installation);
    expectOrderedIn(main, installation, "applyTheme();");
    expect(css).toContain('html[data-system-insets="native-viewport"]');
    for (const side of ["top", "right", "bottom", "left"]) {
      expect(css).toContain(`--system-inset-${side}: 0px;`);
    }
  });

  it("reapplies the insets on every viewport-fixed overlay that lays out content", () => {
    for (const selector of [
      ".modal-overlay",
      ".switcher-overlay",
      ".welcome-overlay",
      ".audio-overlay",
      ".lightbox-overlay",
      // og 19A retired the Settings sync-merge modal (.sync-merge-overlay): the
      // resolver is in-page now and has no viewport-fixed overlay to inset.
    ]) {
      // Rules may live in any split sheet (e.g. .welcome-overlay moved to
      // pdf-workspace.css); allCss joins every src/styles sheet.
      const rule = block(allCss, selector);
      for (const side of ["top", "right", "bottom", "left"]) {
        expect(rule, `${selector} ${side}`).toContain(`var(--overlay-inset-${side})`);
      }
    }
    // A reintroduced viewport-fixed conflict modal must rejoin the list above.
    expect(allCss).not.toContain(".sync-merge-overlay");
    expect(block(css, ".toast-stack")).toContain("calc(var(--overlay-inset-bottom) + 18px)");
    expect(block(css, ".parser-error-banner")).toContain("calc(var(--overlay-inset-top) + 8px)");
    expect(block(help, ".help-corner")).toContain("var(--overlay-inset-bottom, 0px) + 16px");
    const narrowHelp = help.slice(help.indexOf("@media (max-width: 720px)"));
    expect(narrowHelp.slice(0, narrowHelp.indexOf("\n  }"))).toContain("var(--overlay-inset-bottom, 0px) + 12px");
  });

  it("lifts the help FAB above a docked mobile selection toolbar", () => {
    // Martin 2026-10-25: the "?" covered the last buttons of the bottom-docked
    // selection toolbar, with and without the keyboard. Its lift must track the
    // toolbar's own bottom expression plus its measured height (32px before layout; GH #826) and a gap.
    const touch = readFileSync("src/styles/touchGestures.css", "utf8");
    const bottomOf = (selector: string) => {
      const rule = block(touch, selector).replace(/\s+/gu, " ");
      return rule.slice(rule.indexOf("bottom: ") + 8, rule.indexOf(";", rule.indexOf("bottom: "))).replace(/\( /gu, "(").replace(/ \)/gu, ")");
    };
    const flat = (selector: string) => block(help, selector).replace(/\s+/gu, " ");
    expect(flat(":root:has(.sel-toolbar-mobile:not(.rendered-selection-toolbar)) .help-corner"))
      .toContain(`bottom: calc(${bottomOf(".sel-toolbar-mobile")} + var(--mobile-selection-toolbar-height, 32px) + 8px);`);
    expect(flat(":root:has(.sel-toolbar-mobile.rendered-selection-toolbar) .help-corner"))
      .toContain(`bottom: calc(${bottomOf(".sel-toolbar-mobile.rendered-selection-toolbar")} + var(--mobile-selection-toolbar-height, 32px) + 8px);`);
    // The 32px is the toolbar height; a resize must move the lift with it.
    const bar = block(css, ".sel-toolbar");
    expect(bar).toContain("padding: 3px;");
    expect(bar).toContain("border: 1px solid");
    expect(block(css, ":is(.sel-toolbar, .sel-toolbar-overflow) button")).toContain("height: 24px;");
  });

  it("puts a phone-width modal's top edge on the inset and fills the inset box", () => {
    const phone = css.slice(css.indexOf("@media (max-width: 480px)"));
    const overlay = phone.slice(phone.indexOf(".modal-overlay"), phone.indexOf(".settings-modal"));
    expect(overlay).toContain("padding-top: var(--overlay-inset-top);");
    const modal = phone.slice(phone.indexOf(".settings-modal"), phone.indexOf(".settings-nav"));
    expect(modal).toContain("height: 100%;");
    expect(modal).not.toMatch(/height:\s*96vh/u);
  });
});
