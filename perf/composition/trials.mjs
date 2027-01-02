// What is tried. Each trial says in one line what happened; the events are kept beside it.
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b)
const after = (log, what) => { const i = log.findIndex(e => e[1] === what); return i < 0 ? [] : log.slice(i) }
const ended = l => l.some(e => /compositionend$/.test(e[1]))
const raw = s => s.log.some(e => e[1] === 'RAW LINE BREAK') || s.rows.some(r => r.text.includes('\n')) ? 'ENTER BECAME A LINE BREAK IN THE TEXT; ' : ''
export const lines = l => l.map(e => `${e[0]} ${e[1]}${e[2] ? ': ' + e[2] : ''}`)

export function* trials(E) {
  const ways = ['column', 'block', 'over'], langs = E.name === 'webkit-fcitx' ? ['ja'] : ['ja', 'en']

  // 1. a change from elsewhere while a word is being composed; `keyboard`: "goes on" sends the whole word again, as a keyboard does that was not told; "starts anew" sends only what is new if the composition was ended
  const ops = ['none', 'aboveAdd', 'belowAdd', 'aboveRemove', 'belowRemove', 'aboveChange', 'belowChange', 'farAdd', 'depth', 'box', 'moveDown.cut', 'moveDown.around', 'moveUp.cut', 'moveUp.around', 'moveDown.moveBefore', 'textBefore', 'textBehind', 'remove']
  for (const way of ways) for (const lang of langs) for (const op of ops) for (const anew of E.real ? [false] : [false, true]) {
    if (op.endsWith('moveBefore') && (E.webkit || way !== 'block') || op.endsWith('around') && way === 'over') continue
    yield {name: `1 ${op} ${way} ${lang}${anew ? ' anew' : ''}`, run: () => during(way, lang, op, anew)}
  }
  async function during(way, lang, op, anew, o = {}) {
    E.input(lang); await E.setup(way, o); const w = E.word[lang], want = await E.call('rows'), last = w.steps.length
    await E.compose(lang, 0, 2); await E.call('act', op); await E.wait(60)
    let mid = await E.call('state'); const cut = ended(after(mid.log, 'ACT')), shift = anew && cut
    if (anew && !cut) return {says: 'as without', skip: true}
    await E.compose(lang, 2, last, shift ? 2 : 0); await E.commit(lang); await E.wait(250)
    const end0 = await E.call('state'), out = judge(want, op, lang, mid, end0, cut, shift, o)
    if (/remove/.test(op) && !/Re/.test(op) || /cut|moveBefore/.test(op)) { // does the keyboard work afterwards?
      E.input('none'); await E.wait(100); const a = await E.call('state'); await E.keys(['x', 'y', 'z']); await E.wait(150); const b = await E.call('state'), g = b.rows.filter((r, i) => r.text !== a.rows[i]?.text).map(r => `${r.id} "${r.text.slice(0, 24)}"`)
      out.says += `; then xyz: ${g.length ? 'in ' + g.join(', ') : 'LOST'}`
      if (!g.length && end0.focus !== 'nothing') { await E.call('refocus'); await E.wait(100); await E.keys(['x', 'y', 'z']); await E.wait(150); const c = await E.call('state'); out.says += `, after blur and focus: ${c.rows.some((r, i) => r.text !== b.rows[i]?.text) ? 'they come' : 'LOST'}` } }
    return out
  }
  function judge(want, op, lang, mid, end, cut, shift, o) {
    const w = E.word[lang], text = shift && lang === 'ja' ? 'にほん' : w.text, off = o.offset ?? 8
    const i = want.findIndex(r => r.id === 'r100'), r = want[i]; r.text = r.text.slice(0, off) + text + r.text.slice(off); let caret = off + text.length
    const put = (k, x) => want.splice(k, 0, x)
    if (op === 'aboveAdd') put(i, {id: 'x1', depth: 1, text: 'new above'}); if (op === 'belowAdd') put(i + 1, {id: 'x1', depth: 1, text: 'new below'})
    if (op === 'aboveRemove') want.splice(i - 1, 1); if (op === 'belowRemove') want.splice(i + 1, 1)
    if (op === 'aboveChange') want[i - 1].text = 'CHANGED ' + want[i - 1].text; if (op === 'belowChange') want[i + 1].text = 'CHANGED ' + want[i + 1].text
    if (op === 'farAdd') for (let k = 0; k < 5; k++) put(3, {id: 'x' + k, depth: 0, text: 'new far above'})
    if (op === 'depth') r.depth += 2; if (op.startsWith('moveDown')) { want.splice(i, 1); put(i + 3, r) } if (op.startsWith('moveUp')) { want.splice(i, 1); put(i - 3, r) }
    if (op === 'textBefore') { r.text = 'TODO ' + r.text; caret += 5 } if (op === 'textBehind') r.text += ' LATER'
    if (op === 'wordBefore') { r.text = 'journey' + r.text.slice(4); caret += 3 } if (op === 'twoBefore') { r.text = 'TODO journey' + r.text.slice(4); caret += 8 }
    if (op === 'nextTo') { r.text = 'trip into ' + r.text.slice(8); caret += 2 } if (op === 'behindIt') r.text = r.text.slice(0, -4) + ' END'
     if (/^remove/.test(op)) want.splice(i, 1)
    const got = end.rows, bad = []
    if (!same(end.rows.map(r => r.text), end.shown)) bad.push('screen and rows differ')
    if (!/^remove/.test(op)) { const g = got.find(x => x.id === 'r100'); bad.unshift(!g ? 'ROW GONE' : g.text === r.text ? 'word whole' : `WORD WRONG "${g.text.slice(Math.max(0, off - 20), off + 30)}"`)
      const other = want.filter(x => x.id !== 'r100' && !same(got.find(y => y.id === x.id), x)).length; if (other || got.length !== want.length || !same(got.map(x => x.id), want.map(x => x.id))) bad.push(`OTHER ROWS WRONG (${other})`)
      bad.push(cut ? 'composition ended' : 'composition alive', same(end.caret, {id: 'r100', offset: caret}) ? 'caret right' : `CARET ${end.caret ? end.caret.id + ':' + end.caret.offset + ' not ' + caret : 'nowhere'}`)
    } else { const x = got.filter(g => !same(g, want.find(y => y.id === g.id))); bad.unshift(x.length ? `LETTERS IN ANOTHER ROW "${x[0].text.slice(0, 30)}"` : 'letters nowhere', cut ? 'composition ended' : 'NO compositionend', `focus: ${end.focus}`) }
    const j = mid.seen.after - mid.seen.before; if (mid.seen.after === null) bad.push('no caret shown'); else if (/^move/.test(op) || /^remove/.test(op)) bad.push(`caret line moved ${j}px`); else if (j) bad.push(`JUMP ${j}px`); else bad.push('still')
    const err = end.log.filter(e => e[1] === 'ERROR'); if (err.length) bad.push('ERROR ' + err[0][2])
    return {says: bad.join('; '), events: lines(after(end.log, 'ACT'))}
  }

  // 1d. changes to the row's own text that lie nearer; the row removed after the composition was ended by a blur; whether a blur and focus wakes a keyboard that has gone deaf
  for (const way of ways) for (const lang of langs) for (const op of ['wordBefore', 'twoBefore', 'nextTo', 'behindIt', 'remove', 'removeAfterBlur']) for (const anew of E.real ? [false] : [false, true]) yield {name: `1d ${op} ${way} ${lang}${anew ? ' anew' : ''}`, run: () => during(way, lang, op, anew)}
  // the same with the window's own rule: after the change the caret's line is scrolled back to where it stood
  for (const way of ways) for (const lang of langs) for (const op of ['aboveAdd', 'aboveRemove', 'farAdd']) yield {name: `1a ${op}, line held in place ${way} ${lang}`, run: () => during(way, lang, op, false, {anchor: true})}
  // 1b. a change to the composing row's own text held back until the composition ends, and the next word begun at once
  for (const way of ways) for (const lang of langs) for (const how of ['sync', 'task', '100ms', 'never', 'never, slowly']) yield {name: `1b held ${how} ${way} ${lang}`, run: async () => {
    E.input(lang); await E.setup(way); const w = E.word[lang]; await E.compose(lang, 0, 2); if (!how.startsWith('never')) await E.call('hold', 'textBefore', how); await E.compose(lang, 2, w.steps.length); await E.commit(lang); if (/slowly/.test(how)) await E.wait(400); await E.compose(lang, 0, w.steps.length); await E.commit(lang); await E.wait(300)
    const s = await E.call('state'), g = s.rows.find(r => r.id === 'r100').text, t = (how.startsWith('never') ? '' : 'TODO ') + 'trip to ' + w.text + w.text + ' end'; return {says: g === t ? 'both words whole' : `WRONG "${g}", in the page "${s.page}"`, events: lines(s.log)} }}
  // composing inside a tag, whose colour is a decoration that grows with the word
  for (const way of ways) for (const lang of langs) yield {name: `1c in a tag ${way} ${lang}`, run: () => during(way, lang, 'none', false, {text: 'trip to #a end', offset: 10})}

  // 1e. the word composed right behind text that ends like it, or not
  for (const way of ways) for (const [what, text] of [['日本', '日本'], ['東京', '東京'], ['本', '本'], ['garden', 'garden']]) for (const lang of langs) yield {name: `1e right behind ${what} ${way} ${lang}`, run: () => during(way, lang, 'none', false, {text: `trip to ${text} end`, offset: 8 + text.length})}

  // 2. a button that changes the row being composed in
  for (const way of ways) for (const lang of langs) for (const [id, button, end] of [['keep', 'depth'], ['keep', 'textBefore'], ['keep', 'textBefore', 'wait'], ['keep', 'textBefore', 'blur'], ['take', 'depth'], ['take', 'textBefore']]) for (const anew of E.real ? [false] : [false, true])
    yield {name: `2 button ${id} ${button}${end ? ' ' + end : ''} ${way} ${lang}${anew ? ' anew' : ''}`, run: async () => {
      E.input(lang); await E.setup(way, {button, end}); const w = E.word[lang], n = w.steps.length; await E.compose(lang, 0, 2); await E.wait(100); const pressed = (await E.call('now')); await E.click(...await E.call('where', id)); await E.wait(200)
      const mid = await E.call('state'), a = mid.log.slice(mid.log.map(e => e[1]).lastIndexOf('keydown') + 1).filter(e => e[0] >= pressed), cut = ended(a); if (anew && !cut) return {says: 'as without', skip: true}
      await E.compose(lang, 2, n, anew ? 2 : 0); await E.commit(lang); await E.wait(300); const s = await E.call('state'), g = s.rows.find(r => r.id === 'r100')
      return {says: `"${g.text}" depth ${g.depth}; composition ${cut ? 'ended by the press' : 'went on'}; order: ${a.map(e => /^(beforeinput|input)$/.test(e[1]) ? e[1] + ' ' + e[2].split(' ')[0] : e[1]).join(', ')}`, events: lines(s.log.filter(e => e[0] >= pressed))} }}

  // 3. Enter
  for (const way of ways) for (const lang of langs) for (const enter of ['local', 'late']) for (const gap of [0, 30, 150]) for (const by of ['', 'caught', 'own']) yield {name: `3 word, Enter after ${gap} ms, word; split ${enter} ${way} ${lang} ${by}`, run: async () => {
    E.input(lang); await E.setup(way, {enter, [by]: true}); const w = E.word[lang], n = w.steps.length; await E.compose(lang, 0, n); await E.wait(150)
    if (E.real && gap === 0) await E.keys([...w.end, 'Return'], 0); else { await E.commit(lang); if (gap) await E.wait(gap); await E.keys(['Return'], 0) }
    if (enter === 'late') E.pace = 130; await E.compose(lang, 0, n); E.pace = 0; await E.commit(lang); await E.wait(600) // slowly, so that the answer comes in the middle of the word
    const s = await E.call('state'), i = s.rows.findIndex(r => r.id === 'r100'), got = [s.rows[i].text, s.rows[i + 1].text], want = ['trip to ' + w.text, w.text + ' end']
    return {says: same(got, want) ? 'both rows right' + (same(s.caret, {id: s.rows[i + 1].id, offset: w.text.length}) ? '' : `, CARET ${JSON.stringify(s.caret)}`) : raw(s) + `WRONG ${JSON.stringify(got)}`, events: lines(s.log)} }}
  for (const way of ways) for (const lang of langs) for (const by of ['', 'caught', 'own']) yield {name: `3b Enter pressed while composing ${way} ${lang} ${by}`, run: async () => {
    E.input(lang); await E.setup(way, {[by]: true}); await E.compose(lang, 0, 2); await E.wait(150)
    if (E.real) await E.keys(['Return']); else { await E.cdp.send('Input.dispatchKeyEvent', {type: 'rawKeyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13}); await E.cdp.send('Input.insertText', {text: E.said}) }
    await E.wait(500); const s = await E.call('state'), i = s.rows.findIndex(r => r.id === 'r100'); return {says: raw(s) + JSON.stringify(s.rows.slice(i, i + 2).map(r => r.text.slice(0, 20))), events: lines(s.log)} }}
  for (const way of ways) for (const enter of ['local', 'late']) for (const gap of [0, 30]) for (const by of ['', 'caught', 'own']) yield {name: `3c plain letters, Enter, letters, ${gap} ms apart; split ${enter} ${way} ${by}`, run: async () => {
    E.input('none'); await E.setup(way, {enter, [by]: true}); await E.keys([...'abc', 'Return', ...'defgh', 'Return', ...'ijk'], gap); await E.wait(900); const s = await E.call('state'), i = s.rows.findIndex(r => r.id === 'r100'), got = s.rows.slice(i, i + 3).map(r => r.text), want = ['trip to abc', 'defgh', 'ijk end']
    return {says: same(got, want) ? 'right' : raw(s) + `WRONG ${JSON.stringify(got)}`, events: lines(s.log)} }}

  // 4. from block to block while keys keep coming
  for (const way of ways) for (const lag of way === 'block' ? [false, true] : [false]) for (const lang of E.real && E.name !== 'webkit-fcitx' ? ['none', 'en'] : ['none']) for (const by of ['arrows', 'clicks']) for (const gap of [0, 10, 60]) for (const own of lang === 'en' && way !== 'column' && by === 'arrows' ? [false, true] : [false]) yield {name: `4 ${by} ${gap} ms ${way}${lag ? ' opened a frame later' : ''}${lang === 'en' ? ' composing' : ''}${own ? ' own' : ''}`, run: async () => {
    E.input(lang); await E.setup(way, {flat: true, lag: false, still: true, row: 95, own}); if (lag) await E.call('setLag', true); const n = 10, before = await E.call('rows'), l0 = E.imeLog().length
    const visit = i => `r${95 + i}`
    if (by === 'arrows') await E.keys(Array.from({length: n}, (_, i) => [...(i ? ['Down'] : []), 'a', 'b', 'c']).flat(), gap)
    else { const at = []; for (let i = 0; i < n; i++) at.push(await E.call('where', visit(i))); for (const p of at) { await E.click(...p); if (gap) await E.wait(gap); await E.keys(['a', 'b', 'c'], gap) } }
    await E.wait(500); if (lang === 'en') { await E.keys(['space']); await E.wait(300) }
    const s = await E.call('state'); let ok = 0; const odd = []; for (const r of before) { const g = s.rows.find(x => x.id === r.id).text, visited = +r.id.slice(1) >= 95 && +r.id.slice(1) < 95 + n, i = g.indexOf('abc'), good = visited ? i >= 0 && [g.slice(i + 3), g.slice(i + 4)].some((rest, k) => g.slice(0, i) + rest === r.text && (!k || g[i + 3] === ' ')) : g === r.text; if (good) ok++; else odd.push(`${r.id} "${g.slice(0, 24)}"`) }
    const f = s.log.filter(e => /^focus(in|out)$/.test(e[1])), typed = s.rows.map(r => r.text).join('').length - before.map(r => r.text).join('').length
    return {says: `${odd.length ? `WRONG in ${odd.length} rows, ${typed} of ${3 * n} letters there: ${odd.slice(0, 3).join(', ')}` : 'all right'}; focus left the editor ${f.filter(e => e[1] === 'focusout').length} times`, events: lines(s.log).slice(0, 60), ime: E.imeLog().slice(l0)} }}

  // 5. a long line
  for (const blanks of [true, false]) for (const way of ways) for (const piece of [0, 4000]) for (const lang of [langs[0]]) for (const op of ['none', 'belowAdd', 'depth', ...(piece && way === 'column' ? ['recut'] : [])])
    yield {name: `5 ${op} in 100,000 characters ${blanks ? 'with' : 'without'} blanks, ${piece ? 'pieces of ' + piece : 'whole'} ${way} ${lang}`, run: () => during(way, lang, op, false, {long: {n: 100000, blanks, at: 50010}, offset: 50010, piece})}
  for (const blanks of [true, false]) for (const way of ways) for (const [piece, nowrap] of [[0, false], [0, true], [8000, false], [4000, false], [1000, false]]) yield {name: `time 100,000 characters ${blanks ? 'with' : 'without'} blanks, ${piece ? 'pieces of ' + piece : nowrap ? 'whole, not wrapped' : 'whole'} ${way}`, run: async () => {
    E.input('none'); await E.setup(way, {long: {n: 100000, blanks, at: 50010}, piece, nowrap}); await E.wait(500); await E.call('timing'); await E.keys(Array(60).fill('x'), 60); await E.wait(1500); const t = await E.call('timed')
    return {says: t.n ? `key to painted ${t.total.join(' (')}); own ${t.own.join(' (')}); n=${t.n}` : 'no keys', t} }}
  for (const way of ways) yield {name: `time ordinary rows ${way}`, run: async () => { E.input('none'); await E.setup(way); await E.wait(300); await E.call('timing'); await E.keys(Array(60).fill('x'), 60); await E.wait(500); const t = await E.call('timed'); return {says: `key to painted ${t.total.join(' (')}); own ${t.own.join(' (')}); n=${t.n}`, t} }}
}
