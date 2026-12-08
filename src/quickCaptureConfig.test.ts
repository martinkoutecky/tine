import { describe, expect, it } from "vitest";
import { GRAPH_CONFIG_DEFAULTS as defaults } from "./graphConfigDefaults.gen";
import {
  captureDestination, shouldRedirect, templateOutline, QUICK_CAPTURE_PAGE,
} from "./quickCaptureConfig";

const ctx = { time: "14:37", date: "Nov 2nd, 2026", format: "md" as const };

describe("captureDestination (OG quick-capture page cond)", () => {
  it("keeps today's behaviour with no options", () => {
    expect(captureDestination("", defaults)).toEqual({ kind: "journal" });
    expect(captureDestination(undefined, defaults)).toEqual({ kind: "journal" });
    expect(captureDestination("  ", defaults)).toEqual({ kind: "journal" });
  });
  it("a typed title always wins", () => {
    const options = { ...defaults, quick_capture_default_page: "Inbox", quick_capture_insert_today: true };
    expect(captureDestination(" Idea ", options)).toEqual({ kind: "page", name: "Idea" });
  });
  it("uses the default page when set", () => {
    expect(captureDestination("", { ...defaults, quick_capture_default_page: "Inbox" })).toEqual({ kind: "page", name: "Inbox" });
  });
  it("insert-today? goes to the journal ahead of the default page", () => {
    expect(captureDestination("", { ...defaults, quick_capture_default_page: "Inbox", quick_capture_insert_today: true })).toEqual({ kind: "journal" });
  });
  it("a blank default page is no default page", () => {
    expect(captureDestination("", { ...defaults, quick_capture_default_page: "   " })).toEqual({ kind: "journal" });
    expect(captureDestination("", { ...defaults, quick_capture_default_page: null })).toEqual({ kind: "journal" });
  });
  it("with journals off, an untitled capture goes to OG's quick capture page", () => {
    const options = { ...defaults, enable_journals: false };
    expect(captureDestination("", options)).toEqual({ kind: "page", name: QUICK_CAPTURE_PAGE });
    expect(captureDestination("", { ...options, quick_capture_insert_today: true })).toEqual({ kind: "page", name: QUICK_CAPTURE_PAGE });
    expect(captureDestination("", { ...options, quick_capture_default_page: "Inbox" })).toEqual({ kind: "page", name: "Inbox" });
  });
});

describe("shouldRedirect", () => {
  it("only when asked and the page is not already open", () => {
    const written = "pages/Inbox.md";
    const redirect = { ...defaults, quick_capture_redirect_page: true };
    expect(shouldRedirect(defaults, written, null)).toBe(false);
    expect(shouldRedirect(redirect, written, null)).toBe(true);
    expect(shouldRedirect(redirect, written, "pages/inbox.md")).toBe(true);
    expect(shouldRedirect(redirect, written, written)).toBe(false);
  });
});

describe("templateOutline (OG :quick-capture-templates :text)", () => {
  const one = [{ raw: "Follow up with client", children: [] }];
  const options = (text: unknown) => ({ ...defaults, quick_capture_template_text: text as string | null });
  it("leaves the capture alone without a usable template", () => {
    for (const textTemplate of [undefined, null, ""]) expect(templateOutline(one, options(textTemplate), ctx)).toBe(one);
    expect(templateOutline(one, options(5), ctx)).toBe(one);
    expect(templateOutline([], options("{time} {text}"), ctx)).toEqual([]);
  });
  it("gives a timestamp through the template (GH #833)", () => {
    expect(templateOutline(one, options("[{time}] {text}"), ctx)).toEqual([{ raw: "[14:37] Follow up with client", children: [] }]);
    expect(templateOutline(one, options("{date} {time} - {text}"), ctx)[0].raw).toBe("Nov 2nd, 2026 14:37 - Follow up with client");
  });
  it("expands {url} to nothing and trims the tail", () => {
    expect(templateOutline(one, options("**{time}** {text} {url}"), ctx)[0].raw).toBe("**14:37** Follow up with client");
  });
  it("does not re-expand placeholders inside the typed text", () => {
    const typed = [{ raw: "literal {time}", children: [] }];
    expect(templateOutline(typed, options("{time}: {text}"), ctx)[0].raw).toBe("14:37: literal {time}");
  });
  it("shapes the first top-level block only; children and siblings follow", () => {
    const child = { raw: "child", children: [] };
    const nodes = [{ raw: "a", children: [child] }, { raw: "b", children: [] }];
    expect(templateOutline(nodes, options("{time} {text}"), ctx)).toEqual([
      { raw: "14:37 a", children: [child] }, { raw: "b", children: [] },
    ]);
  });
  it("a template that comes out blank keeps the capture", () => {
    expect(templateOutline(one, options("{url}"), ctx)).toBe(one);
  });
});
