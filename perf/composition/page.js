// The trial page. Three ways to edit an outline: "column" (one CodeMirror for all rows), "block" (a new CodeMirror in the row being edited), "over" (one CodeMirror, never taken out of the page, laid over the row being edited).
import {EditorState, StateField, StateEffect, Annotation, EditorSelection} from '@codemirror/state'
import {EditorView, Decoration, WidgetType, ViewPlugin, keymap} from '@codemirror/view'
import {standardKeymap} from '@codemirror/commands'

const app = document.getElementById('app'), t0 = performance.now()
let log = [], W, opt, rows, serial
const note = (what, more = '') => log.push([Math.round((performance.now() - t0) * 10) / 10, what, more])
const describe = n => !n || n === document.body ? 'nothing' : n.id || (n.closest?.('.cm-editor') ? 'editor' + (n.closest('.cm-editor').serial ?? '') : n.className || n.nodeName)
for (const t of ['keydown', 'compositionstart', 'compositionupdate', 'compositionend', 'beforeinput', 'input', 'focusin', 'focusout', 'pointerdown', 'mousedown', 'mouseup', 'click'])
  document.addEventListener(t, e => note(t, /^comp/.test(t) ? e.data : /input/.test(t) ? `${e.inputType} ${e.data ?? ''}${e.isComposing ? ' (composing)' : ''}${t === 'input' && /omposition/.test(e.inputType) ? ' -> ' + (getSelection().focusNode?.textContent ?? '').slice(0, 40) : ''}` : t === 'keydown' ? `${e.key} ${e.keyCode}${e.isComposing ? ' (composing)' : ''}` : describe(e.target)), true)
addEventListener('error', e => note('ERROR', e.message))
const Native = window.EditContext
if (Native) window.EditContext = class extends Native { constructor(o) { super(o); for (const t of ['textupdate', 'compositionstart', 'compositionend']) this.addEventListener(t, e => note('EC ' + t, t === 'textupdate' ? `${e.updateRangeStart}-${e.updateRangeEnd} ${e.text}` : e.data ?? '')) } }

const from = Annotation.define()                                   // set on what does not come from the keyboard
const frame = () => new Promise(r => requestAnimationFrame(() => { const c = new MessageChannel; c.port1.onmessage = () => r(); c.port2.postMessage(0) }))
const row = id => rows.find(r => r.id === id), at = id => rows.findIndex(r => r.id === id)
class Box extends WidgetType { eq() { return true } toDOM() { const b = document.createElement('span'); b.className = 'box'; return b } }
const tags = view => { const o = []; for (const {from: a, to: b} of view.visibleRanges) for (let p = a; p <= b;) { const l = view.state.doc.lineAt(p); if (l.length < 9000) for (const m of l.text.matchAll(/#\S+/g)) o.push(Decoration.mark({class: 'tag'}).range(l.from + m.index, l.from + m.index + m[0].length)); p = l.to + 1 } return Decoration.set(o) }
const marks = ViewPlugin.fromClass(class { constructor(v) { this.decorations = tags(v) } update(u) { if (u.docChanged || u.viewportChanged) this.decorations = tags(u.view) } }, {decorations: p => p.decorations})
const base = () => [marks, opt.nowrap ? [] : EditorView.lineWrapping, // Enter as a key, or (caught) only as what the browser is about to do with it
  keymap.of([...(opt.caught ? [] : [{key: 'Enter', run: () => (split(), true)}]), ...(W.keys || []), ...standardKeymap.filter(k => k.key !== 'Enter')]), opt.caught ? EditorView.domEventHandlers({beforeinput: e => { if (!/^insert(Paragraph|LineBreak)$/.test(e.inputType)) return false /* Chromium says LineBreak, with or without Shift; WebKit Paragraph */; note('caught at beforeinput'); split(); return true }}) : [], EditorView.inputHandler.of((v, a, b, t) => { const at = v.state.doc.lineAt(a).from; note('cm read', `${a - at}..${b - at} "${t}", its caret ${v.state.selection.main.anchor - at}..${v.state.selection.main.head - at}, nodes ${[...(getSelection().focusNode?.parentElement?.childNodes ?? [])].map(n => n.nodeName + ':' + n.textContent.slice(0, 20)).join('|')}`); return false }), EditorView.updateListener.of(u => { if (u.docChanged) { if (rows.length < 1000) note('doc', u.changes.toString().slice(0, 80)); W.typed(u) } })]
const minimal = EditorView.theme({'.cm-content': {padding: 0}, '.cm-line': {padding: 0}, '.cm-scroller': {fontFamily: 'inherit', lineHeight: 'inherit'}})
const make = (doc, parent, more = []) => { const v = new EditorView({parent, state: EditorState.create({doc, extensions: [base(), minimal, more]})}); v.dom.serial = ++serial; return v }

// ---- column: the document is all rows; a long row is cut into several lines (cut: true on those that go on)
const heads = StateEffect.define()
const headsField = StateField.define({
  create: () => W.heads, update(v, tr) { for (const e of tr.effects) if (e.is(heads)) return e.value; return v },
  provide: f => EditorView.decorations.compute([f, 'doc'], s => Decoration.set(s.field(f).flatMap((h, i) => { const p = s.doc.line(i + 1).from; return [Decoration.line({attributes: {class: 'r', 'data-id': h.id, style: `margin-left:${h.depth * 24}px`}}).range(p), ...(h.box ? [Decoration.widget({widget: new Box, side: -1}).range(p)] : [])] })))
})
const column = {
  start() { this.heads = []; const lines = []; for (const r of rows) for (const [i, p] of pieces(r.text).entries()) { this.heads.push({id: r.id, depth: r.depth, cut: i > 0}); lines.push(p) }
    app.style.overflow = 'hidden'; this.view = make(lines.join('\n'), app, [headsField, EditorView.theme({'&': {height: '600px'}, '.cm-scroller': {overflow: 'auto'}})]) },
  scroller() { return this.view.scrollDOM },
  lines(id) { const h = this.view.state.field(headsField), a = h.findIndex(x => x.id === id); let b = a; while (h[b + 1]?.id === id) b++; return [a, b] },
  pos(id, offset) { const d = this.view.state.doc; let [n] = this.lines(id); for (n++; ; n++) { const l = d.line(n); if (offset <= l.length) return l.from + offset; offset -= l.length } },
  place(p) { const l = this.view.state.doc.lineAt(p), h = this.view.state.field(headsField)[l.number - 1]; if (!h) return null; const [a] = this.lines(h.id); let o = p - l.from; for (let n = a + 1; n < l.number; n++) o += this.view.state.doc.line(n).length; return {id: h.id, offset: o} },
  edit(id, offset) { const p = this.pos(id, offset); this.view.dispatch({selection: {anchor: p}, effects: opt.still && !opt.centre ? [] : EditorView.scrollIntoView(p, {y: 'center'}), annotations: from.of('us')}); this.view.focus() },
  typed(u) { if (u.transactions.some(t => t.annotation(from))) return; const d = u.state.doc, h = u.state.field(headsField); if (d.lines !== h.length) { note('RAW LINE BREAK'); return } // a break that came past the keymap; a real app would have to make a row of it
    u.changes.iterChangedRanges((_a, _b, a, b) => { for (let n = d.lineAt(a).number; n <= d.lineAt(b).number; n++) { const id = h[n - 1].id; row(id).text = this.text(id) } }) },
  text(id) { const [a, b] = this.lines(id), d = this.view.state.doc; let s = ''; for (let n = a + 1; n <= b + 1; n++) s += d.line(n).text; return s },
  apply(changes, list, selection) { this.view.dispatch({changes, effects: heads.of(list), selection, annotations: from.of('us')}) },
  list() { return this.view.state.field(headsField).slice() },
  insert(i, r) { const l = this.list(), [n] = i < rows.length - 1 ? this.lines(rows[i + 1].id) : [l.length], d = this.view.state.doc; l.splice(n, 0, {id: r.id, depth: r.depth}); this.apply(n < d.lines ? {from: d.line(n + 1).from, insert: r.text + '\n'} : {from: d.length, insert: '\n' + r.text}, l) },
  cutOut(a, b) { const d = this.view.state.doc; return b + 1 < d.lines ? {from: d.line(a + 1).from, to: d.line(b + 2).from} : {from: d.line(a + 1).from - 1, to: d.length} },
  remove(id) { const l = this.list(), [a, b] = this.lines(id); l.splice(a, b - a + 1); this.apply(this.cutOut(a, b), l) },
  setText(id, a, b, s) { this.apply({from: this.pos(id, a), to: this.pos(id, b), insert: s}, this.list()) },
  paint(id) { const r = row(id); this.apply([], this.list().map(h => h.id === id ? {...h, depth: r.depth, box: r.box, seen: r.seen} : h)) },
  move(id, by, how) { // rows is already in the new order; by: +n down, -n up
    const l = this.list(), [a] = this.lines(id), d = this.view.state.doc, t = n => d.line(n + 1), me = l[a], h = l.slice(); h.splice(a, 1); h.splice(a + by, 0, me)
    if (how === 'cut') this.apply([{from: t(a).from, to: t(a + 1).from}, {from: t(a + by + (by > 0 ? 1 : 0)).from, insert: t(a).text + '\n'}], h)
    else { const [x, y] = by > 0 ? [a + 1, a + by + 1] : [a + by, a], s = d.sliceString(t(x).from, t(y).from), to = t(by > 0 ? a : a + 1).from; this.apply([{from: t(x).from, to: t(y).from}, {from: to, insert: s}], h) } },
  // the new row: `upper` false: what follows the cut is the new row; the cursor goes there
  split(id, p, neu, move) { const l = this.list(), [a] = this.lines(id); l.splice(a + 1, 0, {id: neu.id, depth: neu.depth}); const q = this.pos(id, p); this.apply({from: q, insert: '\n'}, l, move ? {anchor: q + 1} : undefined) },
  caret() { const p = this.view.state.selection.main.head; return this.place(p) },
  recut(max) { // cuts pieces that have grown
    const l = this.list(), d = this.view.state.doc, ch = [], h = []; l.forEach((x, i) => { h.push(x); const q = d.line(i + 1); if (q.length > max) { const m = q.length >> 1; ch.push({from: q.from + m, insert: '\n'}); h.push({...x, cut: true}) } }); this.apply(ch, h); return ch.length },
}
const pieces = t => { const n = opt.piece; if (!n || t.length <= n) return [t]; const o = []; for (let i = 0; i < t.length;) { let j = Math.min(t.length, i + n); if (j < t.length) { const b = t.lastIndexOf(' ', j - 1); if (b > i) j = b + 1 } o.push(t.slice(i, j)); i = j } return o }

// ---- block and over: rows are plain HTML; the one being edited has an editor
const draw = r => { const e = document.createElement('div'); e.className = 'row'; e.dataset.id = r.id; const dot = document.createElement('span'), t = document.createElement('div'); dot.className = 'dot'; t.className = 'text'; e.append(dot, t); r.el = e; r.t = t; paint(r); write(r); return e }
const paint = r => { r.el.style.marginLeft = r.depth * 24 + 'px'; r.el.firstChild.classList.toggle('box', !!r.box) }
const write = r => { r.t.textContent = ''; let i = 0; for (const m of r.text.matchAll(/#\S+/g)) { r.t.append(r.text.slice(i, m.index)); const s = document.createElement('span'); s.className = 'tag'; s.textContent = m[0]; r.t.append(s); i = m.index + m[0].length } r.t.append(r.text.slice(i)) }
// a long row: only the piece with the cursor is in the editor, the others are drawn before and behind it
const cutAt = (text, offset) => { const p = pieces(text); let i = 0, a = 0; while (i < p.length - 1 && a + p[i].length < offset) a += p[i++].length; return [p.slice(0, i), p[i], p.slice(i + 1), a] }
const go = d => v => { const s = v.state.selection.main, l = v.moveVertically(s, d > 0); if (l.head !== s.head && l.head !== (d > 0 ? v.state.doc.length : 0)) return false; const n = rows[at(W.id) + d]; if (!n) return true; W.edit(n.id, Math.min(n.text.length, s.head)); return true }
const shared = {
  keys: [{key: 'ArrowDown', run: v => go(1)(v)}, {key: 'ArrowUp', run: v => go(-1)(v)}],
  start() { app.style.overflow = ''; this.home = document.createElement('div'); this.home.style.position = 'relative'; this.home.append(...rows.map(draw)); app.append(this.home); this.id = null; this.off = 0
    app.onmousedown = e => { const el = e.target.closest?.('.row'); if (!el || e.target.closest('.cm-editor')) return; const p = document.caretRangeFromPoint(e.clientX, e.clientY); e.preventDefault(); const r = row(el.dataset.id); let o = 0; if (p && r.t.contains(p.startContainer)) { const x = document.createRange(); x.setStart(r.t, 0); x.setEnd(p.startContainer, p.startOffset); o = x.toString().length } this.edit(r.id, o) } },
  scroller: () => app,
  typed(u) { if (u.transactions.some(t => t.annotation(from))) return; const r = row(this.id); r.text = r.text.slice(0, this.off) + this.view.state.doc.toString() + r.text.slice(this.off + u.startState.doc.length); this.after?.() },
  text(id) { return row(id).text },
  insert(i, r) { this.home.insertBefore(draw(r), rows[i + 1]?.el || null); this.after?.() },
  paint(id) { paint(row(id)); this.after?.() },
  setText(id, a, b, s) { if (id === this.id) this.view.dispatch({changes: {from: a - this.off, to: b - this.off, insert: s}, annotations: from.of('us')}); else write(row(id)); this.after?.() },
  caret() { return this.view && this.id ? {id: this.id, offset: this.off + this.view.state.selection.main.head} : null },
  split(id, p, neu, move) { const old = row(id); this.home.insertBefore(draw(neu), rows[at(id) + 2]?.el || null)
    if (move) { this.edit(neu.id, 0); return }
    // the answer came late and what was typed since belongs to the new row: the editor goes on as the new row, and what stands before the cut leaves it
    const keep = this.off; this.become(neu.id); this.view.dispatch({changes: {from: 0, to: p - keep}, annotations: from.of('us')}); write(old); this.after?.() },
}
const block = {...shared,
  edit(id, offset) { const old = this.view, was = this.id, open = () => { const r = row(id), [a, mine, b, off] = cutAt(r.text, offset); this.off = off; r.t.textContent = ''; r.t.append(...a.map(plain)); this.view = make(mine, r.t); r.t.append(...b.map(plain)); this.view.dispatch({selection: {anchor: offset - off}, annotations: from.of('us')}); this.id = id
      if (!opt.still || opt.centre) r.el.scrollIntoView({block: opt.centre ? 'center' : 'nearest'}); this.view.focus(); if (old) { old.destroy(); if (row(was)) write(row(was)) } }
    opt.lag ? requestAnimationFrame(open) : open() },
  become(id) { const a = row(this.id), b = row(id); this.home.insertBefore(b.el, a.el); [a.el, b.el, a.t, b.t] = [b.el, a.el, b.t, a.t]; a.el.dataset.id = a.id; b.el.dataset.id = b.id; this.id = id },
  remove(id, r) { r.el.remove(); if (id === this.id) { this.view.destroy(); this.view = this.id = null } },
  move(id, by, how) { const me = row(id).el, i = at(id), next = rows[i + 1]?.el || null
    if (how === 'cut') this.home.insertBefore(me, next); else if (how === 'moveBefore') this.home.moveBefore(me, next)
    else if (by > 0) this.home.prepend, rows.slice(i - by, i).forEach(r => this.home.insertBefore(r.el, me)); else rows.slice(i + 1, i + 1 - by).reverse().forEach(r => this.home.insertBefore(r.el, me.nextSibling)) },
}
const plain = s => { const e = document.createElement('div'); e.textContent = s; return e }
const over = {...shared,
  edit(id, offset) { const r = row(id), was = row(this.id); if (!this.view) { this.lay = document.createElement('div'); this.lay.className = 'over'; this.home.append(this.lay); this.view = make('', this.lay) }
    const [a, mine, b, off] = cutAt(r.text, offset); this.off = off; if (was) { was.t.style.visibility = ''; write(was) }
    this.id = id; r.t.style.visibility = 'hidden'; const st = this.view.state; this.view.setState(EditorState.create({doc: mine, selection: {anchor: offset - off}, extensions: [base(), minimal]}))
    this.after(); if (!opt.still || opt.centre) r.el.scrollIntoView({block: opt.centre ? 'center' : 'nearest'}); if (!this.view.hasFocus) this.view.focus() },
  after() { const r = row(this.id); if (!r) return; write(r); this.lay.style.top = r.el.offsetTop + 'px'; this.lay.style.left = r.el.offsetLeft + 20 + 'px' },
  become(id) { row(this.id).t.style.visibility = ''; this.id = id; row(id).t.style.visibility = 'hidden' },
  remove(id, r) { r.el.remove(); if (id === this.id) { this.lay.remove(); this.view.destroy(); this.view = this.id = null } else this.after() },
  move(id) { this.home.insertBefore(row(id).el, rows[at(id) + 1]?.el || null); this.after() },
}
const ways = {column, block, over}

// ---- Enter: the window splits at once and the core's answer comes later ("local"), or the row is split when the answer comes ("late")
let asked = []
function split() {
  const c = W.caret(); let r = row(c.id); const neu = {id: 'n' + ++serial, depth: r.depth, text: ''}
  note('split', `${c.id} at ${c.offset}`)
  const cut = (p, move) => { if (W === column) W.split(c.id, p, neu, move); const s = r.text; neu.text = s.slice(p); r.text = s.slice(0, p); rows.splice(at(c.id) + 1, 0, neu); if (W !== column) W.split(c.id, p, neu, move) }
  // a later Enter waits in `asked`; the answers before it move its place, as the shared rules for edits would
  if (opt.enter === 'late') { asked.push(c); setTimeout(() => { note('answer'); asked.shift(); r = row(c.id); neu.depth = r.depth; cut(c.offset, false); for (const q of asked) if (q.id === c.id && q.offset >= c.offset) { q.id = neu.id; q.offset -= c.offset } measure() }, 300) }
  else { cut(c.offset, true); setTimeout(() => { note('answer'); neu.seen = true; W.paint(neu.id); measure() }, 300) }
}

// ---- changes from elsewhere, to the row being composed in or its neighbours
let seen = {}, trial = 0
const spot = () => { const v = W.view, r = v && v.coordsAtPos(v.state.selection.main.head); return r ? Math.round(r.top) : null }
async function measure() { seen.composing = W.view?.composing ?? null; await frame(); await frame(); seen.after = spot() }
const ops = {
  none() {},
  aboveAdd(i) { const r = {id: 'x1', depth: 1, text: 'new above'}; rows.splice(i, 0, r); W.insert(i, r) },
  belowAdd(i) { const r = {id: 'x1', depth: 1, text: 'new below'}; rows.splice(i + 1, 0, r); W.insert(i + 1, r) },
  aboveRemove(i) { const [r] = rows.splice(i - 1, 1); W.remove(r.id, r) },
  belowRemove(i) { const [r] = rows.splice(i + 1, 1); W.remove(r.id, r) },
  aboveChange(i) { const r = rows[i - 1]; r.text = 'CHANGED ' + r.text; W.setText(r.id, 0, 0, 'CHANGED ') },
  belowChange(i) { const r = rows[i + 1]; r.text = 'CHANGED ' + r.text; W.setText(r.id, 0, 0, 'CHANGED ') },
  farAdd() { for (let k = 0; k < 5; k++) { const r = {id: 'x' + k, depth: 0, text: 'new far above'}; rows.splice(3, 0, r); W.insert(3, r) } },
  depth(i) { rows[i].depth += 2; W.paint(rows[i].id) },
  box(i) { rows[i].box = true; W.paint(rows[i].id) },
  textBefore(i) { const r = rows[i]; r.text = 'TODO ' + r.text; W.setText(r.id, 0, 0, 'TODO ') },
  textBehind(i) { const r = rows[i], n = r.text.length; r.text += ' LATER'; W.setText(r.id, n, n, ' LATER') },
  nextTo(i) { const r = rows[i]; r.text = 'trip into ' + r.text.slice(8); W.setText(r.id, 5, 8, 'into ') },                 // touches the composition from before
  behindIt(i) { const r = rows[i], n = r.text.length; r.text = r.text.slice(0, n - 4) + ' END'; W.setText(r.id, n - 4, n, ' END') }, // and from behind
  wordBefore(i) { const r = rows[i]; r.text = 'journey' + r.text.slice(4); W.setText(r.id, 0, 4, 'journey') },
  twoBefore(i) { ops.textBefore(i); ops.wordAfterTodo(i) }, wordAfterTodo(i) { const r = rows[i]; r.text = 'TODO journey' + r.text.slice(9); W.setText(r.id, 5, 9, 'journey') },
  remove(i) { const [r] = rows.splice(i, 1); W.remove(r.id, r) },
  removeAfterBlur(i) { const v = W.view; v.contentDOM.blur(); v.observer.flush(); ops.remove(i); W.view?.focus() },
  recut() { note('recut', String(W.recut?.(opt.recut || 3000))) },
}
for (const how of ['cut', 'around', 'moveBefore']) for (const [name, by] of [['Down', 3], ['Up', -3]]) ops[`move${name}.${how}`] = i => { const [r] = rows.splice(i, 1); rows.splice(i + by, 0, r); W.move(r.id, by, how) }
function act(name) { note('ACT', name); seen.before = spot(); const c = W.caret() || {id: seen.id}; ops[name](at(c.id)); if (opt.anchor) { const d = spot() - seen.before; if (d) W.scroller().scrollTop += d } note('acted', `composing=${W.view?.composing ?? null}`); return measure() }
// held back until the composition is over
function hold(name, how) { const mine = trial, run = () => { if (mine === trial) act(name) }; const end = () => how === 'sync' ? run() : how === 'task' ? setTimeout(run, 0) : setTimeout(run, 100); let done = false; const once = () => { if (!done) { done = true; end() } }
  document.addEventListener('compositionend', once, {once: true}); W.view.observer.editContext?.editContext.addEventListener('compositionend', once, {once: true}) }

// ---- buttons. keep: the button does not take the focus; take: it does. The act: 'depth' or 'textBefore'; end: how the composition is ended before it
const keep = document.getElementById('keep'), take = document.getElementById('take')
keep.addEventListener('mousedown', e => { e.preventDefault(); if (opt.end === 'blur') { note('blur and focus'); W.view.contentDOM.blur(); W.view.focus() } if (opt.end === 'wait') hold(opt.button, 'task'); else act(opt.button) })
take.addEventListener('click', () => { act(opt.button); W.view.focus() })

// own: Enter and the arrows are taken before CodeMirror sees them, by a rule of our own for whose key it is
app.addEventListener('keydown', e => { if (!opt?.own || e.isComposing || e.keyCode === 229 || !W?.view) return; const d = {ArrowDown: 1, ArrowUp: -1}[e.key]
  if (e.key !== 'Enter' && (!d || W === column)) return; W.view.observer.flush(); if (e.key === 'Enter') split(); else if (!go(d)(W.view)) return; e.preventDefault(); e.stopPropagation() }, true)

const words = 'path that goes round the lake and back'
window.T = {
  async setup(way, o = {}) {
    if (W?.view) W.view.destroy(); app.textContent = ''; app.onmousedown = null; document.activeElement?.blur?.(); W = null; EditorView.EDIT_CONTEXT = o.editContext !== false
    opt = {n: 200, row: 100, text: 'trip to  end', offset: 8, centre: true, ...o}; serial = 0; seen = {}; trial++; asked = []
    rows = Array.from({length: opt.n}, (_, i) => ({id: 'r' + i, depth: opt.flat ? 0 : i % 4, text: `${String(i).padStart(3, '0')} ${words}`}))
    const r = rows[opt.row]; r.text = opt.long ? (opt.long.blanks ? 'garden path ' : 'gardenpaths-').repeat(Math.ceil(opt.long.n / 12)).slice(0, opt.long.n) : opt.text; if (opt.long) opt.offset = opt.long.at
    W = ways[way]; W.view = W.id = null; W.start(); W.edit(r.id, opt.offset); await frame(); await frame(); await new Promise(r => setTimeout(r, 60)); opt.centre = false; seen.id = r.id; log = []
    return {top: spot(), editContext: !!W.view.contentDOM.editContext}
  },
  W: () => W, heads: n => { const l = column.list(); l.splice(n, 0, {id: 'q' + ++serial, depth: 0}); return heads.of(l) }, // for a look from outside
  now: () => performance.now() - t0,
  refocus() { W.view.contentDOM.blur(); W.view.focus() },
  act, hold, setLag: v => { opt.lag = v },
  where: id => { if (id === 'keep' || id === 'take') { const b = document.getElementById(id).getBoundingClientRect(); return [b.x + 20, b.y + 10] } const r = row(id), el = document.querySelector(`[data-id="${id}"]`).getBoundingClientRect(); return [el.x + 20 + 4.5 * 9.6, el.y + 12] },
  rows: () => rows.map(r => ({id: r.id, depth: r.depth, text: r.text})),
  state: () => ({rows: rows.map(r => ({id: r.id, depth: r.depth, text: r.text})), shown: rows.map(r => W === column ? W.text(r.id) : r.id === W.id ? r.text.slice(0, W.off) + W.view.state.doc.toString() + r.text.slice(W.off + W.view.state.doc.length) : r.t.textContent), caret: W.caret(), composing: W.view?.composing ?? null, page: W.view ? getSelection().focusNode?.parentElement?.closest('.cm-line')?.textContent : null, focus: describe(document.activeElement), seen, log}),
  // cost of a key: from the key event to the end of the frame that shows it
  async timing() { const R = T.keys = []; if (!T.listening) { T.listening = true; let cur; document.addEventListener('input', () => { const r = cur; let k = 4; const f = () => { if (--k) queueMicrotask(f); else if (r && !r.input) r.input = performance.now() }; queueMicrotask(f) }, true)
      document.addEventListener('keydown', () => { const r = cur = {start: performance.now()}; requestAnimationFrame(() => { const f = performance.now(), c = new MessageChannel; c.port1.onmessage = () => { const e = performance.now(); T.keys.push({total: e - r.start, own: Math.min(e - r.start, (r.input || e) - r.start + e - f)}) }; c.port2.postMessage(0) }) }, true) } },
  timed: () => { const s = f => { const v = T.keys.map(f).sort((a, b) => a - b), n = v.length; return n ? [v[n >> 1], v[Math.min(n - 1, n * .95 | 0)]].map(x => Math.round(x * 10) / 10) : null }; return {n: T.keys.length, total: s(k => k.total), own: s(k => k.own)} },
}
// WebKitGTK: commands come by an event stream, answers go back by POST
if (location.search.includes('rpc')) { const es = new EventSource('/commands'); es.onmessage = async e => { const {n, fn, args} = JSON.parse(e.data); let out; try { out = {value: await T[fn](...args)} } catch (x) { out = {error: String(x.stack || x)} } fetch('/answer', {method: 'POST', body: JSON.stringify({n, ...out})}) } }
document.addEventListener('mousemove', e => { T.mouse = [e.clientX, e.clientY] }, true); T.sawMouse = () => T.mouse || null; T.focused = () => document.hasFocus()
