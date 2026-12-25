// What happens to the text while the button is down and right after: nothing that was dragged over is taken, no letter is
// lost, and a press names the character that was pressed. `args`: what the other groups share.
import { sleep } from "./press-browsers.mjs";

const raws = {
  text: "Some plain words and more after it",
  link: "Some [labelled text](https://example.org/a) words after it",
  table: "| name | price |\n|---|---|\n| apple pie | ten crowns |\n| plum jam | six crowns |",
  quote: "Intro text here\n> a quoted line with **bold words** in it\n> and its second line\n\nand text after",
  list: "Groceries to buy\n* first item with **bold** text\n* second item here\n* third item there",
  fenced: "Words above\n```js\nconst first = 1;\n```\nWords below",
};
// block, word pressed, offset, word reached, offset
const drags = [["text", "plain", 2, "more", 2], ["text", "more", 2, "plain", 2], ["link", "words", 2, "labelled", 3], ["link", "Some", 2, "words", 2], ["table", "price", 2, "plum", 2], ["table", "plum", 2, "apple", 3],
  ["quote", "second", 3, "after", 3], ["quote", "Intro", 2, "quoted", 3], ["list", "first", 2, "third", 3], ["list", "bold", 2, "Groceries", 3], ["fenced", "Words", 2, "first", 2]];
const plain = text => text.replace(/[^\p{L}\p{N}]/gu, "");
const cdp = p => p.raw.context().newCDPSession(p.raw);
const paste = (p, type) => p.eval(type => { const data = new DataTransfer(); data.setData("text/plain", "put"); const event = new ClipboardEvent(type, { clipboardData: data, bubbles: true, cancelable: true }); document.activeElement.dispatchEvent(event); return event.clipboardData.getData("text/plain"); }, type);
/** name, what it writes at the caret, characters taken on the left and on the right, how; and whether only Chromium's driver can do it. */
const ways = compose => [
  ["a letter", "x", 0, 0, p => p.type("x")], ["Backspace", "", 1, 0, p => p.key("Backspace")], ["Delete", "", 0, 1, p => p.key("Delete")],
  ["cutting", "", 0, 0, p => p.key("Control+x"), true], ["a word composed without a key", "\u4f60\u597d", 0, 0, compose, true],
  ["a word composed with its key", "\u4f60\u597d", 0, 0, async p => { await cdp(p).then(input => input.send("Input.dispatchKeyEvent", { type: "rawKeyDown", windowsVirtualKeyCode: 229, key: "Process" })); await compose(p); }, true],
  ["dictation", "said ", 0, 0, p => cdp(p).then(input => input.send("Input.insertText", { text: "said " })), true],
  ["beforeinput alone", "said ", 0, 0, p => p.eval(() => document.activeElement.dispatchEvent(new InputEvent("beforeinput", { inputType: "insertText", data: "said ", bubbles: true, cancelable: true })))],
  ["a paste from a menu", "put", 0, 0, p => paste(p, "paste")],
  ["the timestamp shortcut", "{{youtube-timestamp 42}} ", 0, 0, p => p.key("Control+Shift+Y"), true],
  ["an import that finishes", "![a](b.png)", 0, 0, p => p.eval(() => { const { view } = document.querySelector('[data-block-editor="cm6"] .cm-content').cmTile.root; view.dispatch(view.state.replaceSelection("![a](b.png)")); })],
];

export const text = ({ engine, fault, painting, compose }) => {
  const both = make => [false, true].flatMap(make), state = open => open ? "open" : "finished";
  const start = async (p, id, open, blocks = raws) => { await p.show({ first: "The block above", ...blocks, last: "The block below" }); if (open) await p.open(id, 0); await p.settled(); };
  const place = (raw, word, off) => raw.indexOf(word) + off;
  return [
    ...drags.flatMap(([id, from, o1, to, o2]) => both(open => ways(compose).filter(([, , , , , only]) => !only || engine === "chromium").map(([name, put, left, right, how]) => fault(`${name} during a drag, ${id}: ${from} to ${to}, ${state(open)}`, async p => {
      const raw = raws[id], at = place(raw, from, o1);
      await start(p, id, open);
      await p.eval(() => window.T.player());
      await p.drag(await p.at(id, from, o1), () => p.at(id, to, o2));
      const { text } = await p.state();
      // Within 200 ms of the focus CodeMirror's workaround for WebKit can send the caret to the start of the text.
      if (engine === "webkit") await sleep(220);
      await how(p);
      await sleep(40);
      const { doc, text: now, head } = await p.state();
      await p.up();
      const end = await p.state();
      // Nothing in a finished block that is only a table takes text without a key before it: it is dropped, and takes nothing.
      if (!open && id === "table" && ["dictation", "a word composed without a key"].includes(name)) return { ok: !!text && doc === raw && end.doc === raw, seen: [text, doc] };
      return { ok: !!text && doc === raw.slice(0, at - left) + put + raw.slice(at + right) && now === "" && head === at - left + put.length && end.text === "" && end.doc === doc, seen: [text, doc, now, head, at, end.text, end.doc === doc] };
    })))),
    ...["text", "link", "quote", "list"].flatMap(id => both(open => fault(`Enter during a drag, ${id}, ${state(open)}`, async p => {
      const [, from, o1, to, o2] = drags.find(drag => drag[0] === id);
      await start(p, id, open);
      await p.drag(await p.at(id, from, o1), () => p.at(id, to, o2));
      const { text } = await p.state();
      await p.key("Enter");
      await sleep(60);
      await p.up();
      const all = await p.eval(() => window.T.texts());
      return { ok: !!text && Object.values(raws).every(raw => plain(all.join("")).includes(plain(raw))) && all.length >= Object.keys(raws).length + 2, seen: [text, all] };
    }))),
    ...drags.flatMap(([id, from, o1, to, o2]) => both(open => fault(`a change from another pane during a drag, ${id}: ${from} to ${to}, ${state(open)}`, async p => {
      const raw = raws[id];
      await start(p, id, open);
      await p.drag(await p.at(id, from, o1), () => p.at(id, to, o2));
      const { text } = await p.state();
      await p.eval(([id, raw]) => window.T.write(id, raw), [id, `Zero\n${raw}\nlast`]);
      await sleep(40);
      const now = await p.state();
      await p.up();
      const end = await p.state();
      return { ok: !!text && now.doc === `Zero\n${raw}\nlast` && now.text === "" && end.text === "" && end.doc === now.doc, seen: [text, now.text, end.text, end.doc] };
    }))),
    ...drags.flatMap(([id, from, o1, to, o2]) => both(open => (engine === "chromium" ? ["Control+c", "copy"] : ["copy"]).map(how => fault(`${how} during a drag copies what is painted, ${id}: ${from} to ${to}, ${state(open)}`, async p => {
      const raw = raws[id];
      await start(p, id, open);
      await p.drag(await p.at(id, from, o1), () => p.at(id, to, o2));
      const { text, painted } = await painting(p);
      await p.eval(() => { window.copied = null; window.addEventListener("copy", event => { window.copied = event.clipboardData.getData("text/plain"); }, { once: true }); });
      if (how === "copy") await p.eval(() => document.activeElement.dispatchEvent(new ClipboardEvent("copy", { clipboardData: new DataTransfer(), bubbles: true, cancelable: true }))); else await p.key(how);
      await sleep(40);
      const now = await p.state(), copied = await p.eval(() => window.copied);
      await p.up();
      const after = await p.eval(id => window.T.raw(id), id), [a, b] = [place(raw, from, o1), place(raw, to, o2)].sort((x, y) => x - y);
      return { ok: !!painted && copied === raw.slice(a, b) && text === copied && now.text === copied && after === raw && (await p.state()).text === copied, seen: [text, painted, copied, now.text, after === raw] };
    })))),
    // (The page here does not draw the new block that Enter makes, so nothing can be typed there; in a list Enter makes an item.)
    // What is typed ends the press: a hand that shakes does not close the editor over the text that has moved under it.
    ...[["table", "price", "plum"], ["quote", "second", "after"], ["list", "first", "third"], ["link", "words", "labelled"]].flatMap(([id, from, to]) => both(open => [null, to].flatMap(to => [["x", "x"], ["Enter", ""]].map(([key, put]) => fault(`${key}, 1 px and two letters after a ${to ? "drag" : "press"}, ${id}, ${state(open)}`, async p => {
      const raw = raws[id], at = place(raw, from, 2);
      await start(p, id, open);
      let here = await p.at(id, from, 2);
      await p.drag(here, to && (async () => here = await p.at(id, to, 2)));
      if (engine === "webkit") await sleep(220);
      await p.key(key);
      await p.move(here.x + 1, here.y); await p.move(here.x + 2, here.y + 1);
      await p.type("y");
      await p.up();
      await p.type("z");
      const all = await p.eval(() => window.T.texts()), now = await p.state();
      return { ok: !!now.editing && !now.blocks.length && plain(all.join("")).includes(plain(raw.slice(0, at)) + (key === "Enter" && id !== "list" ? "" : `${put}yz`) + plain(raw.slice(at))), seen: [now.editing, now.blocks, all] };
    }))))),
    // The browser's own deletion or line break, whose key never reaches the page (a menu, dictation).
    ...drags.filter(([id]) => id !== "text").flatMap(([id, from, o1, to, o2]) => both(open => [["Backspace", 1, 0], ["Delete", 0, 1], ["Enter", 0, 0]].flatMap(([key, left, right]) => [false, true].map(dragged => fault(`${key} without its key after a ${dragged ? `drag to ${to}` : "press"}, ${id}: ${from}, ${state(open)}`, async p => {
      const raw = raws[id], at = place(raw, from, o1);
      await start(p, id, open);
      await p.drag(await p.at(id, from, o1), dragged && (() => p.at(id, to, o2)));
      if (engine === "webkit") await sleep(220);
      await p.eval(() => { window.mute = event => { if (event.isTrusted) event.stopImmediatePropagation(); }; window.came = 0; window.addEventListener("keydown", window.mute, true); window.addEventListener("beforeinput", () => window.came++, { once: true, capture: true }); });
      await p.key(key);
      await sleep(40);
      const came = await p.eval(() => { window.removeEventListener("keydown", window.mute, true); return window.came; });
      await p.up();
      const all = await p.eval(() => window.T.texts()), kept = raw.slice(0, at - left) + raw.slice(at + right);
      // Nothing takes text in a finished block that is only a table; and WebKit tells nothing of a deletion it finds nothing for.
      return { ok: !came && (!open && id === "table" || engine === "webkit" && id === "list" && key === "Backspace") ? all.includes(raw) : came > 0 && (key === "Enter" ? plain(all.join("")).includes(plain(raw)) && !all.includes(raw) && all.some(text => raw.startsWith(text.trim() || "\0") || text.includes(raw.slice(0, at) + "\n")) : all.includes(kept)), seen: [came, all] };
    }))))),
    // Beside the text of a cell, near it and at the far end; also in an empty one.
    ...both(open => [["aa", 1, "aax"], ["bb", 1, "bbx"], ["cc", 1, "ccx"], ["dd", 1, "ddx"], ["ee", 1, "eex"], ["ff", 1, "ffx"], ["dd", 0, "xdd"], ["ee", 0, "xee"]].flatMap(([word, side, wanted]) => [false, true].map(far => fault(`a letter after a press ${side ? "right" : "left"} of ${word} in a table, ${far ? "far" : "near"}, ${state(open)}`, async p => {
      const raw = "Above\n| aa | bb |\n|---|---|\n| cc | dd |\n| ee | ff |";
      await start(p, "it", open, { it: raw });
      const at = await p.at("it", word, side ? 2 : 0), cell = await p.eval(word => { const box = [...document.querySelectorAll("td, th")].find(el => el.textContent === word).getBoundingClientRect(); return [box.left, box.right]; }, word);
      await p.click({ x: far ? side ? cell[1] - 2 : cell[0] + 1 : at.x + (side ? 5 : -4), y: at.y });
      await p.type("x");
      const { doc } = await p.state();
      return { ok: doc === raw.replace(word, wanted), seen: doc };
    })))),
    ...both(open => [["| aa | bb |\n|---|---|\n| cc |  |\n|  | dd |\n|  |  |", [["1 1", "| cc | x |"], ["2 0", "| x | dd |"], ["3 0", "| x |  |"], ["3 1", "|  | x |"]]], ["| aa |  | bb |\n|---|---|---|\n|  |  | cc |", [["0 1", "| aa | x | bb |"], ["1 0", "| x |  | cc |"], ["1 1", "|  | x | cc |"]]]]
      .flatMap(([raw, cells]) => cells.map(([where, wanted]) => fault(`a letter after a press in an empty cell, ${where} of ${raw.split("\n").length} lines, ${state(open)}`, async p => {
        await start(p, "it", open, { it: `Above\n${raw}` });
        const [row, column] = where.split(" ").map(Number), at = await p.eval(([row, column]) => { const box = document.querySelectorAll("tr")[row].children[column].getBoundingClientRect(); return { x: Math.round((box.left + box.right) / 2), y: Math.round((box.top + box.bottom) / 2) }; }, [row, column]);
        await p.click(at);
        await p.type("x");
        const { doc } = await p.state();
        return { ok: doc.split("\n")[row ? row + 2 : 1] === wanted, seen: doc };
      })))),
    // The last letter of a word, pressed on its right half, belongs to the word.
    ...both(open => [["quote", "> one two **three** four", "two"], ["quote", "> one two **three** four", "three"], ["list", "intro\n* one two **three** four", "two"], ["list", "intro\n* one two **three** four", "three"], ["callout", "> [!NOTE] one two three\n> body", "two"]].map(([name, raw, word]) => fault(`a double click on the end of ${word}, ${name}, ${state(open)}`, async p => {
      const blocks = { it: `Above\n\n${raw}` };
      await start(p, "it", open, blocks);
      const at = await p.at("it", word, word.length);
      await p.drag({ x: at.x - 1, y: at.y }, null, { clicks: 2 });
      const { text } = await p.state();
      await p.up(2);
      return { ok: text === word, seen: text };
    }))),
    ...both(open => [1, 3].map(by => fault(`a click on a formula in a quote that slips by ${by} px over its middle selects nothing, ${state(open)}`, async p => {
      await start(p, "it", open, { it: "Above\n> the sum $a+b+c+d$ is right" });
      const box = await p.box("it", ".katex-html"), x = Math.round((box.left + box.right) / 2);
      await p.drag({ x: x - 1, y: box.y }, { x: x - 1 + by, y: box.y }, { steps: 1 });
      const now = await p.state();
      await p.up();
      const end = await p.state();
      return { ok: now.text === "" && end.text === "", seen: [now.text, end.text] };
    }))),
    // What scrolls sideways stays scrolled when the block opens, so both ends are read from the drawing that was pressed.
    ...[["code", "```js\nconst first = 'a line of code that is much longer than the card it is drawn in, so that the card scrolls sideways to its end';\nshort();\n```", "scrolls", 1, "sideways", 4], ["code below a line", "Words\n```js\nconst first = 'a line of code that is much longer than the card it is drawn in, so that the card scrolls sideways to its end';\nshort();\n```", "scrolls", 1, "sideways", 4],
      ["a table", `| ${Array.from({ length: 14 }, (_, i) => `column${i}`).join(" | ")} |\n|${"---|".repeat(14)}\n| ${Array.from({ length: 14 }, (_, i) => `entry${i}`).join(" | ")} |`, "column12", 2, "column12", 7]].map(([name, raw, from, o1, to, o2]) => fault(`a drag over a few letters of ${name}, scrolled sideways`, async p => {
      await start(p, "it", false, { it: raw });
      await p.eval(() => { for (const el of document.querySelectorAll('[data-block-id="it"] .block-content *')) if (el.scrollWidth > el.clientWidth + 1) el.scrollLeft = 1e6; });
      await sleep(40);
      const a = await p.at("it", from, o1), b = await p.at("it", to, o2);
      await p.drag(a, b);
      const { text, painted } = await painting(p), moved = await p.at("it", from, o1);
      await p.up();
      const end = await p.state(), wanted = raw.slice(place(raw, from, o1), place(raw, to, o2));
      return { ok: text === wanted && end.text === wanted && plain(painted) === plain(wanted) && Math.abs(moved.left - a.left) <= 2, seen: [text, painted, end.text, moved.left - a.left] };
    })),
    // Where the drag ends in a property, the highlight ends there.
    ...both(open => [["owner's value, first half", "Ada", 0, "owner"], ["owner's value, second half", "Lovelace", 7, "ownerAdaLovelace"], ["status' value, first half", "Open", 1, "ownerAdaLovelacestatus"]].map(([name, word, off, end]) => fault(`a drag from the title into ${name}, ${state(open)}`, async p => {
      const raw = "Title long enough\nowner:: Ada Lovelace\nstatus:: Open now";
      await start(p, "it", open, { it: raw });
      await p.drag(await p.at("it", "long", 1), await p.at("it", word, off));
      const { text, painted } = await painting(p);
      await p.up();
      return { ok: plain(text) === `ongenough${end}` && plain(painted) === plain(text), seen: [text, painted] };
    }))),
    // The first letter of the second row of a line belongs to that row.
    ...["", "* ", "> "].map(lead => fault(`a press on the first letter of a wrapped row does not move the text, ${lead || "text"}`, async p => {
      await start(p, "it", false, { it: `${lead}${"Words that go on and on until the row is full and ".repeat(4)}end` });
      const at = () => p.eval(() => { const walk = document.createTreeWalker(document.querySelector('[data-block-id="it"] .block-content'), 4), range = document.createRange(); let node = walk.nextNode(); while (!node.data.includes("Words")) node = walk.nextNode(); let top;
        for (let i = 0; i < node.length; i++) { range.setStart(node, i); range.setEnd(node, i + 1); const box = range.getBoundingClientRect(); if (node.data[i] === " " || !box.width) continue; if (top !== undefined && box.top > top + 5) return { x: box.left + 1, y: box.top + box.height / 2 }; top = box.top; } });
      const a = await at();
      await p.drag(a);
      const row = await p.eval(() => document.querySelector('[data-block-id="it"]').getBoundingClientRect().top), scrolled = await p.scroll(), { caret } = await p.state();
      await p.up();
      return { ok: scrolled === 0 && row > 0 && Math.abs(caret[1] - a.y) <= 4, seen: [a, row, scrolled, caret] };
    })),
  ];
};

/** An engine without CSS highlights (macOS before Safari 17.2, an old Android WebView); on a page of its own, since WebKit remembers what it once found there. */
export const boxes = ({ fault }) => drags.flatMap(([id, from, o1, to, o2]) => [false, true].map(open => ({ plain: true, ...fault(`without CSS highlights the drag is painted too, ${id}: ${from} to ${to}, ${open ? "open" : "finished"}`, async p => {
  await p.show({ first: "The block above", ...raws, last: "The block below" });
  if (open) await p.open(id, 0);
  await p.settled();
  const a = await p.at(id, from, o1);
  let b;
  await p.drag(a, async () => b = await p.at(id, to, o2));
  const { text } = await p.state();
  const seen = await p.eval(([[x1, y1], [x2, y2]]) => {
    const boxes = [...document.querySelectorAll(".cm6-press-box")].map(el => el.getBoundingClientRect()), over = (x, y) => boxes.some(box => x >= box.left - 1 && x <= box.right + 1 && y >= box.top && y <= box.bottom);
    const forward = y1 < y2 || y1 === y2 && x1 < x2, step = forward ? 3 : -5;
    return [boxes.length, over(x1 + step, y1), over(x2 - step - 2, y2), over(x1 - step - 2, y1), over(x2 + step, y2), !!window.Highlight];
  }, [[a.x, a.y], [b.x, b.y]]);
  await p.up();
  const left = await p.eval(() => document.querySelectorAll(".cm6-press-box").length);
  return { ok: !!text && seen[0] > 0 && seen[1] && seen[2] && !seen[3] && !seen[4] && !seen[5] && !left, seen: [text, seen, left] };
}) })));
