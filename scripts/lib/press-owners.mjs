// Who owns what a press meets: the key that copies, the text a macro was drawn from, the side of a digit, the caret that
// is shown, and drawn pieces whose class a custom block of the user can also have.
import { sleep } from "./press-browsers.mjs";

const both = make => [false, true].flatMap(make), state = open => open ? "open" : "finished";
/** The point at `part` of the width of character `off` of `word`, from its left edge. */
const inside = (p, word, off, part) => p.eval(([word, off, part]) => {
  const walk = document.createTreeWalker(document.querySelector('[data-block-id="it"]'), 4), range = document.createRange();
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const i = n.data.indexOf(word);
    if (i < 0 || n.parentElement.closest(".gutter-mirror, .katex-mathml")) continue;
    range.setStart(n, i + off); range.setEnd(n, i + off + (n.data.codePointAt(i + off) > 0xffff ? 2 : 1));
    const box = [...range.getClientRects()].findLast(box => box.width);
    return { x: box.left + box.width * part, y: box.top + box.height / 2, left: box.left, right: box.right };
  }
  return null;
}, [word, off, part]);
const show = async (p, raw, open, options) => { await p.show({ first: "The block above", it: raw, last: "The block below" }, options); if (open) await p.open("it", options?.at ?? 0); await p.settled(); };
const insert = (raw, at, text) => raw.slice(0, at) + text + raw.slice(at);

// The digits of a script, and whether its numbers run from right to left (N'Ko; Unicode gives its digits the class R).
const digits = { ascii: ["12345"], persian: ["\u06f1\u06f2\u06f3\u06f4\u06f5"], "arabic-indic": ["\u0661\u0662\u0663\u0664\u0665"], devanagari: ["\u0967\u0968\u0969\u096a\u096b"], "n'ko": ["\u07c1\u07c2\u07c3\u07c4\u07c5", true] };
const lines = { "right to left": n => `\u0634\u0645\u0627\u0631\u0647 ${n} \u0627\u0633\u062a`, "left to right": n => `Number ${n} is it`, "right to left, in a quote": n => `> \u05e9\u05dc\u05d5\u05dd ${n} \u05d8\u05d5\u05d1`, "right to left, bold": n => `\u05e9\u05dc\u05d5\u05dd **${n}** \u05d8\u05d5\u05d1` };

const macros = { code: "```js\nconst inner = 1;\n```", words: "some inner words", item: "* inner item" };
const homes = {
  "a callout": m => `> [!NOTE] Title\n> before it\n> ${m}\n> after it`, "a callout of its own": m => `#+BEGIN_NOTE\nbefore it\n${m}\nafter it\n#+END_NOTE`,
  "a quote": m => `Above\n> before it\n> ${m}\n> after it`, "a quote with nothing else": m => `> ${m}`, "a list": m => `Above\n* before it\n* ${m}\n* after it`, "a list with nothing else": m => `* ${m}`, "a line": m => `before ${m} after`,
};

/** Names a custom block may have, which are also classes of what Tine draws. */
const names = ["cm6-preview", "cm6-press-box", "calc-block", "v2-table-cell", "macro-blocks", "block-property", "block-priority", "callout-label", "katex"];

export const owners = ({ fault, engine }) => [
  // Ctrl+Alt+C, AltGr+C, Ctrl+Shift+C and a Ctrl+C with another meaning do the same after a drag as after a press.
  ...(engine === "chromium" ? both(open => [["text", "Some plain words and more after it", "more", "plain"], ["link", "Some [labelled text](https://example.org/a) words after it", "words", "labelled"], ["quote", "Intro\n> a quoted **bold** line\n> and more", "more", "quoted"]]
    .flatMap(([id, raw, from, to]) => [["Ctrl+Alt+C for the timestamp", { "editor/insert-youtube-timestamp": "mod+alt+c" }, "Control+Alt+c", "{{youtube-timestamp 42}} "], ["Ctrl+C for the timestamp", { "editor/insert-youtube-timestamp": "mod+c" }, "Control+c", null],
      ["Ctrl+Shift+C", {}, "Control+Shift+C", ""], ["AltGr+C", {}, "AltGr", "\u00a9"]].map(([name, keys, key, put]) => fault(`${name} during a drag, ${id}, ${state(open)}`, async p => {
      const seen = [];
      for (const dragged of [false, true]) {
        await show(p, raw, false);
        await p.eval(keys => window.T.player(keys), keys);
        if (open) await p.open("it", 0);
        await p.drag(await p.at("it", from, 2), dragged && (() => p.at("it", to, 2)));
        const { text } = await p.state();
        if (key === "AltGr") { // as Windows reports it
          const input = await p.raw.context().newCDPSession(p.raw);
          await input.send("Input.dispatchKeyEvent", { type: "rawKeyDown", modifiers: 3, key: "\u00a9", code: "KeyC", windowsVirtualKeyCode: 67 });
          await input.send("Input.insertText", { text: "\u00a9" });
        } else await p.key(key);
        await sleep(60);
        const now = await p.state();
        await p.up();
        seen.push({ text, doc: now.doc, left: now.text, after: (await p.state()).text });
      }
      await p.eval(() => window.T.player());
      const [pressed, dragged] = seen, at = raw.indexOf(from) + 2;
      return { ok: !!dragged.text && dragged.left === "" && dragged.after === "" && dragged.doc === pressed.doc && (put === null || dragged.doc === insert(raw, at, put)), seen };
    })))) : []),
  // What a macro draws stands for the macro.
  ...both(open => Object.entries(homes).flatMap(([home, line]) => Object.entries({ code: ["const", ";"], words: ["some", "words"], item: ["inner", "item"] }).flatMap(([name, ends]) => [["left", ends[0], 0], ["right", ends[1], ends[1].length - 1]].map(([side, drawn, off]) =>
    fault(`a letter after a press on the ${side} of {{${name}}} in ${home}, ${state(open)}`, async p => {
      await p.eval(macros => window.T.macros(macros), macros);
      const raw = line(`{{${name}}}`);
      await show(p, raw, open, { at: home.includes("nothing") ? 0 : 1e6 });
      const at = await inside(p, drawn, off, side === "left" ? 0.2 : 0.8);
      if (!at) return open && !line("").trim().includes(" ") ? { ok: true, seen: "its source shows" } : { ok: false, seen: "not drawn" };
      const pressed = await p.drag(at);
      await p.up();
      await p.type("x");
      const { doc } = await p.state(), start = raw.indexOf("{{");
      return { ok: doc === insert(raw, side === "left" ? start : raw.indexOf("}}") + 2, "x"), seen: [doc, pressed.head] };
    }))))),
  // A query's results are other blocks' text and name no character here; the caret goes after what holds them, never before its mark.
  ...both(open => [["a quote", "Above\n> before it\n> {{query (page-property nothing-has-this)}}"], ["a list", "Above\n* before it\n* {{query (page-property nothing-has-this)}}"]].map(([home, raw]) => fault(`a letter after a press on a query in ${home}, ${state(open)}`, async p => {
    await show(p, raw, open);
    const box = await p.box("it", ".query-block");
    if (!box) return { ok: false, seen: "not drawn" };
    await p.click({ x: box.left + 4, y: box.bottom - 4 });
    await p.type("x");
    const { doc } = await p.state();
    return { ok: doc === `${raw}x`, seen: doc };
  }))),
  // Left and right of a digit, whatever its script and the direction of its line.
  ...both(open => Object.entries(digits).flatMap(([script, [number, back]]) => Object.entries(lines).flatMap(([line, make]) => [1, 2, 3].map(off => fault(`both halves of digit ${off + 1}, ${script}, ${line}, ${state(open)}`, async p => {
    const raw = make(number), seen = [];
    for (const part of [0.2, 0.8]) {
      await show(p, raw, open);
      const point = await inside(p, number, off, part);
      await p.click(point);
      const { head, doc } = await p.state();
      seen.push(head - doc.indexOf(number) - off);
      await p.eval(() => window.T.close());
    }
    return { ok: String(seen) === (back ? "1,0" : "0,1"), seen };
  }))))),
  // The caret shown while the button is down stands where the letter goes.
  ...both(open => [["a property's value", "Title long enough\nowner:: Ada Lovelace of London\nlast line", "Lovelace", 1, "Ada", 0, "¦Ada"], ["a property's value, its end", "Title long enough\nowner:: Ada Lovelace of London\nlast line", "London", 1, "London", 5, "London¦"],
    ["a macro in a quote", "Above\n> before {{words}} after\n> more", "inner", 0, "some", 0, "¦{{words}}"], ["a macro in a quote, its end", "Above\n> before {{words}} after\n> more", "words", 1, "words", 4, "{{words}}¦"], ["a word in a quote", "Above\n> before it goes\n> more", "before", 3, "before", 3, "bef¦ore"],
    ["a word in a table", "Above\n| aa | bb |\n|---|---|\n| cccc | dd |", "cccc", 2, "cccc", 2, "cc¦cc"], ["a right-to-left word in a quote", "Above\n> \u05e9\u05dc\u05d5\u05dd \u05d8\u05d5\u05d1", "\u05e9\u05dc\u05d5\u05dd", 2, "\u05e9\u05dc\u05d5\u05dd", 2, "\u05e9\u05dc¦\u05d5\u05dd"]]
    .map(([name, raw, word, off, edge, char, named]) => fault(`the caret of a held press stands where the letter goes, ${name}, ${state(open)}`, async p => {
      await p.eval(macros => window.T.macros(macros), macros);
      await show(p, raw, open, {});
      const rtl = /[\u0590-\u05ff]/.test(word), at = await inside(p, word, off, rtl ? 0.8 : 0.2);
      if (!at) return { ok: false, seen: "not drawn" };
      const pressed = await p.drag(at), box = await inside(p, edge, char, 0), wanted = named.endsWith("¦") !== rtl ? box.right : box.left;
      const shown = await p.eval(() => { const box = document.querySelector(".cm6-held-caret")?.getBoundingClientRect(); return box && [box.left, box.top, box.bottom]; });
      await p.type("x");
      const { doc } = await p.state();
      await p.up();
      return { ok: !!shown && Math.abs(shown[0] - wanted) <= 2 && shown[1] < box.y && shown[2] > box.y && doc === raw.replace(named.replace("¦", ""), named.replace("¦", "x")), seen: [shown, wanted, doc, pressed.head] };
    }))),
  ...both(open => [0.2, 0.8].map(part => fault(`the caret of a held press stands in an empty cell, at ${part} of it, ${state(open)}`, async p => {
    await show(p, "Above\n| aa | bb |\n|---|---|\n| cccc |  |", open);
    const cell = await p.box("it", "tbody td:last-child"), above = await inside(p, "bb", 0, 0);
    await p.drag({ x: cell.left + (cell.right - cell.left) * part, y: cell.y });
    const shown = await p.eval(() => { const box = document.querySelector(".cm6-held-caret")?.getBoundingClientRect(); return box && [box.left, box.top]; });
    await p.up();
    return { ok: !!shown && Math.abs(shown[0] - above.left) <= 2 && shown[1] >= cell.top - 1, seen: [shown, above.left, cell] };
  }))),
  ...both(open => ["$a+b+c+d+e+f$"].flatMap(formula => [["first", 0.2], ["second", 0.8]].map(([half, part]) => fault(`the caret of a held press on the ${half} half of a formula in a quote, ${state(open)}`, async p => {
    const raw = `Above\n> before ${formula} after`;
    await show(p, raw, open);
    const box = await p.box("it", ".katex-html");
    await p.drag({ x: box.left + (box.right - box.left) * part, y: box.y });
    const shown = await p.eval(() => document.querySelector(".cm6-held-caret")?.getBoundingClientRect().left);
    await p.type("x");
    const { doc } = await p.state();
    await p.up();
    return { ok: Math.abs(shown - (part < 0.5 ? box.left : box.right)) <= 3 && doc === insert(raw, raw.indexOf(formula) + (part < 0.5 ? 0 : formula.length), "x"), seen: [shown, box.left, box.right, doc] };
  })))),
  // A custom block may be called as anything Tine draws is.
  ...both(open => names.flatMap(name => [["in it", "plain", 2, "pl¦ain"], ["beside it", "words", null, "words¦"], ["on a formula in it", null, 0.8, "b$¦"]].map(([where, word, off, named]) => fault(`a letter after a press on a custom block called ${name}, ${where}, ${state(open)}`, async p => {
    const raw = `Above it\n#+BEGIN_${name}\nsome $a+b$ and plain | words\nand more | here\n#+END_${name}\nbelow it`;
    await show(p, raw, open);
    const formula = await p.box("it", ".katex-html"), at = word ? await inside(p, word, off ?? word.length - 1, 0.2) : { x: formula.left + (formula.right - formula.left) * off, y: formula.y };
    if (!at) return { ok: false, seen: "not drawn" };
    await p.click(off === null ? { x: at.right + (name === "calc-block" ? 8 : 60), y: at.y } : at);
    const still = await p.eval(() => !!document.querySelector('[data-block-id="it"]').textContent.includes("and more"));
    await p.type("x");
    const { doc } = await p.state();
    return { ok: still && doc === raw.replace(named.replace("¦", ""), () => named.replace("¦", "x")), seen: doc };
  })))),
  ...both(open => [fault(`a letter after a press on markup in a property's value with the class of a key, ${state(open)}`, async p => {
    const raw = "Title\nstatus:: [:span {:class \"prop-key\"} \"open now\"]\nlast";
    await show(p, raw, open);
    const at = await inside(p, "now", 2, 0.8);
    if (!at) return { ok: false, seen: "not drawn" };
    await p.click(at);
    await p.type("x");
    const { doc } = await p.state();
    return { ok: doc === raw.replace("]\n", "]x\n"), seen: doc };
  })]),
];
