// What the driver asks the page. Strings, because they run in the app's WebView.

/** Records the input events the page sees, on the document and on a CodeMirror EditContext. The text is the rig's own. */
export const RECORD = `(() => {
  if (window.__rig) return true;
  const log = window.__rig = [], t0 = performance.now(), seen = new WeakSet();
  const add = on => e => log.push([Math.round(performance.now() - t0), on, e.type, e.key ?? e.inputType ?? "",
    e.data ?? e.text ?? "", e.updateRangeStart === undefined ? "" : e.updateRangeStart + "-" + e.updateRangeEnd,
    e.isComposing ? "composing" : "", e.clientX === undefined ? "" : Math.round(e.clientX) + "," + Math.round(e.clientY)].join(" | "));
  for (const type of ["pointerdown", "click", "focusin", "focusout", "keydown", "keyup", "beforeinput", "input", "compositionstart", "compositionupdate", "compositionend"])
    document.addEventListener(type, add("element"), true);
  document.addEventListener("focusin", e => { const c = e.target.editContext; if (!c || seen.has(c)) return; seen.add(c);
    log.push("editContext in use"); for (const type of ["textupdate", "compositionstart", "compositionend"]) c.addEventListener(type, add("editContext")); }, true);
  // A paste: what the event carried, who stopped it, and the block's text right after and a little later.
  document.addEventListener("paste", e => {
    const at = () => Math.round(performance.now() - t0), root = e.target.closest?.(".cm-content"), ec = document.activeElement?.editContext;
    const show = () => JSON.stringify([root ? root.textContent : e.target.value ?? "", ec ? ec.text + " @" + ec.selectionStart : "", root ? root.isConnected : "", document.hasFocus(), document.activeElement === root]);
    log.push([at(), "paste", e.target.tagName + "." + e.target.className, JSON.stringify([...e.clipboardData.types]),
      JSON.stringify(e.clipboardData.getData("text/plain")), show()].join(" | "));
    queueMicrotask(() => log.push(at() + " | paste stopped " + e.defaultPrevented + " | " + show()));
    for (const ms of [0, 20, 60, 150, 400]) setTimeout(() => log.push(at() + " | paste +" + ms + " | " + e.defaultPrevented + " | " + show()), ms);
  }, true);
  document.addEventListener("visibilitychange", () => log.push("visibility " + document.visibilityState));
  return true;
})()`;
/** The journal's blocks as shown. Drawn text only: a widget's hidden markup is not read. */
export const SCREEN = `[...document.querySelectorAll(".ls-block")].filter(b => b.getClientRects().length).map(b => {
  const cm = b.querySelector(".cm-content"), area = b.querySelector("textarea");
  return cm ? [...cm.querySelectorAll(".cm-line")].map(l => l.textContent).join("\\n") : area ? area.value : (b.querySelector(".block-content")?.innerText ?? ""); })
  .map(t => t.replace(/[\\u200b\\ufeff]/g, "").trimEnd())`;
/** The caret's offset in the edited block. */
export const CARET = `(() => { const a = document.activeElement; if (a.tagName === "TEXTAREA") return a.selectionStart;
      const s = getSelection(), r = document.createRange(); r.selectNodeContents(a); r.setEnd(s.focusNode, s.focusOffset); return r.toString().replace(/[\\u200b\\ufeff]/g, "").length; })()`;
/** A point at the end of block i's text. */
export const RECT = i => `(() => { const b = [...document.querySelectorAll(".ls-block")].filter(b => b.getClientRects().length)[${i}];
  const r = (b.querySelector(".block-content-wrapper") ?? b).getBoundingClientRect(); return { x: r.right - 12, y: r.bottom - Math.min(12, r.height / 2), left: r.left }; })()`;
/** A point below the last block that belongs to no block, button or toolbar. */
export const BLANK = `(() => { const bs = [...document.querySelectorAll(".ls-block")].filter(b => b.getClientRects().length), y0 = bs.at(-1).getBoundingClientRect().bottom;
  const h = visualViewport.height;
  for (let y = y0 + 30; y < h - 10; y += 10) { const e = document.elementFromPoint(innerWidth / 2, y);
    if (e && !e.closest("button, a, input, textarea, .ls-block, [role=toolbar], [class*=toolbar]")) return { x: innerWidth / 2, y }; }
  return null; })()`;
