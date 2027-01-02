// drive.mjs ENGINE [FILTER]: runs the trials of trials.mjs whose name matches FILTER, a regular expression,, prints one line for each and writes everything to $OUT/ENGINE.json
// engines: chromium (desktop), android (Android's user agent, EditContext), android-old (the same without EditContext): input by the test protocol's Input.imeSetComposition;
//   chromium-ibus, webkit, webkit-fcitx: a real input method (started by input-methods.sh), keys from the X server
import http from 'node:http'
import fs from 'node:fs'
import {spawn, execFileSync} from 'node:child_process'
import {trials} from './trials.mjs'

const [name, filter = ''] = process.argv.slice(2), HERE = import.meta.dirname, OUT = process.env.OUT, wait = ms => new Promise(r => setTimeout(r, ms))
const bin = (kind, file) => `${process.env.PLAYWRIGHT_BROWSERS_PATH}/${fs.readdirSync(process.env.PLAYWRIGHT_BROWSERS_PATH).find(d => d.startsWith(kind + '-'))}/${file}`
const kids = [], start = (cmd, args, env = {}) => { const p = spawn(cmd, args, {env: {...process.env, ...env}, stdio: ['ignore', log, log]}); kids.push(p); return p }
const log = fs.openSync(`${OUT}/${name}.log`, 'a')

let stream, answers = new Map, count = 0
const server = http.createServer(async (q, r) => {
  const p = q.url.split('?')[0]
  if (p === '/commands') { r.writeHead(200, {'content-type': 'text/event-stream'}); r.write('\n'); stream = r; return }
  if (p === '/answer') { let b = ''; for await (const c of q) b += c; const a = JSON.parse(b); answers.get(a.n)?.(a); answers.delete(a.n); r.end(); return }
  try { const b = fs.readFileSync(p === '/page.js' ? `${OUT}/page.js` : `${HERE}/page.html`); r.writeHead(200, {'content-type': p.endsWith('js') ? 'text/javascript' : 'text/html'}); r.end(b) } catch { r.writeHead(404); r.end() }
}).listen(0, '127.0.0.1')
await new Promise(r => server.once('listening', r))
const url = `http://127.0.0.1:${server.address().port}/page.html`

const E = {name, real: /ibus|webkit/.test(name), webkit: /webkit/.test(name), android: /android/.test(name)}
let browser
if (E.real) {
  const d = process.env.DISPLAY = `:${300 + process.pid % 600}`
  start('Xvfb', [d, '-screen', '0', '1300x1000x24', '-nolisten', 'tcp']); await wait(700); start('openbox', []); await wait(200)
  if (/fcitx/.test(name)) {
    const c = process.env.XDG_CONFIG_HOME + '/fcitx5'; fs.mkdirSync(c, {recursive: true})
    fs.writeFileSync(c + '/profile', '[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=anthy\n\n[Groups/0/Items/0]\nName=keyboard-us\nLayout=\n\n[Groups/0/Items/1]\nName=anthy\nLayout=\n\n[GroupOrder]\n0=Default\n')
    start('fcitx5', []); await wait(1500); process.env.GTK_IM_MODULE = 'fcitx'
    E.input = m => { E.wanted = m; execFileSync('fcitx5-remote', m === 'none' ? ['-c'] : ['-o']); if (m === 'words') throw new Error('fcitx has no words') }
  } else {
    start('ibus-daemon', ['--panel', 'disable', '--config', 'disable', '--emoji-extension', 'disable']); await wait(1500); start('/usr/bin/python3', [`${HERE}/words.py`]); await wait(800); process.env.GTK_IM_MODULE = 'ibus'
    E.input = m => { const e = {none: 'xkb:us::eng', ja: 'anthy', en: 'words'}[m], ask = a => { try { return execFileSync('ibus', ['engine', ...a], {stdio: ['ignore', 'pipe', log]}).toString().trim() } catch { return '' } }
      if (ask([]) !== e) { ask([e]); if (ask([]) !== e) throw new Error('no engine ' + e) } } // `ibus engine NAME` ends with 1 here although it did it
  }
}
if (E.webkit) {
  start(process.env.HOST || '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser', [url + '?rpc'])
  for (let i = 0; !stream; i++) { if (i > 100) throw new Error('the page did not come'); await wait(100) }
  E.call = (fn, ...args) => new Promise((ok, no) => { const n = ++count, t = setTimeout(() => no(new Error('no answer to ' + fn)), 60000); answers.set(n, a => { clearTimeout(t); a.error ? no(new Error(a.error)) : ok(a.value) }); stream.write(`data: ${JSON.stringify({n, fn, args})}\n\n`) })
} else {
  const {chromium} = await import('playwright-core')
  browser = await chromium.launch({headless: !E.real, executablePath: E.real ? bin('chromium', 'chrome-linux64/chrome') : bin('chromium_headless_shell', 'chrome-headless-shell-linux64/chrome-headless-shell'), args: ['--no-sandbox', ...(E.real ? ['--window-size=1280,950', '--window-position=0,0', '--gtk-version=3'] : [])]})
  const ctx = await browser.newContext({viewport: E.real ? null : {width: 1200, height: 800}, ...(E.android ? {userAgent: 'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/' + browser.version().split('.')[0] + '.0.0.0 Mobile Safari/537.36'} : {})})
  const page = E.page = await ctx.newPage(); await page.goto(url)
  E.cdp = await ctx.newCDPSession(page); E.call = (fn, ...args) => page.evaluate(([fn, args]) => T[fn](...args), [fn, args])
}
if (E.real) {
  await wait(500); const X = (...a) => execFileSync('xdotool', a.map(String), {stdio: ['ignore', 'pipe', log]}).toString()
  E.X = X; let at; for (let i = 0; !at && i < 40; i++) { X('mousemove', 600 + i % 2, 500); await wait(100); at = await E.call('sawMouse') } const [mx, my] = X('getmouselocation').match(/\d+/g).map(Number), dx = mx - at[0], dy = my - at[1]
  E.click = async (x, y) => X('mousemove', Math.round(x + dx), Math.round(y + dy), 'click', 1)
  E.keys = async (list, gap = 40) => X('key', '--delay', gap, ...list)
  X('mousemove', 700, 400, 'click', 1); await wait(200); E.browser = await browserName()
} else {
  E.input = () => {}
  E.click = async (x, y) => { const m = t => E.cdp.send('Input.dispatchMouseEvent', {type: t, x, y, button: 'left', clickCount: 1}); await Promise.all([m('mousePressed'), m('mouseReleased')]) }
  const one = k => { const named = {Return: ['Enter', 13, '\r'], Down: ['ArrowDown', 40], Up: ['ArrowUp', 38], space: [' ', 32, ' '], BackSpace: ['Backspace', 8]}[k] || [k, k.toUpperCase().charCodeAt(0), k], b = {key: named[0], code: named[0], windowsVirtualKeyCode: named[1], nativeVirtualKeyCode: named[1]}; return [E.cdp.send('Input.dispatchKeyEvent', {type: named[2] ? 'keyDown' : 'rawKeyDown', text: named[2], ...b}), E.cdp.send('Input.dispatchKeyEvent', {type: 'keyUp', ...b})] }
  E.keys = async (list, gap = 40) => { const all = []; for (const k of list) { all.push(...one(k)); if (gap) await wait(gap) } await Promise.all(all) }
  E.browser = 'Chromium ' + browser.version()
}
async function browserName() { return browser ? 'Chromium ' + browser.version() : 'WebKitGTK ' + execFileSync('dpkg-query', ['-W', '-f', '${Version}', 'libwebkit2gtk-4.1-0']) }

// One word, composed. The real input method gets keys; the protocol gets what a keyboard would set, with a key 229 before it as Android and Windows send.
E.word = {ja: {steps: ['に', 'にほ', 'にほん', '日本'], keys: [['n', 'i'], ['h', 'o'], ['n', 'n'], ['space']], end: ['Return'], text: '日本'}, en: {steps: ['g', 'ga', 'gar', 'gard', 'garde', 'garden'], keys: [...'garden'].map(c => [c]), end: ['space'], text: 'garden '}}
E.compose = async (lang, a, b, base = 0) => { const w = E.word[lang]; for (let i = a; i < b; i++) {
  if (E.real) await E.keys(w.keys[i], 25); else { const k = {key: 'Unidentified', windowsVirtualKeyCode: 229, nativeVirtualKeyCode: 229}, t = i < w.steps.length - 1 || lang === 'en' ? w.steps[i].slice(base) : base ? w.steps[i - 1].slice(base) : w.steps[i]
    E.said = t; await E.cdp.send('Input.dispatchKeyEvent', {type: 'rawKeyDown', ...k}); await E.cdp.send('Input.imeSetComposition', {text: t, selectionStart: t.length, selectionEnd: t.length}); await E.cdp.send('Input.dispatchKeyEvent', {type: 'keyUp', ...k}) }
  await wait(E.pace || (E.real ? 60 : 30)) } }
E.commit = async lang => { if (E.real) await E.keys(E.word[lang].end); else { await E.cdp.send('Input.insertText', {text: E.said}); if (lang === 'en') await E.cdp.send('Input.insertText', {text: ' '}) } }
E.reset = async () => { if (E.real) { E.X('key', 'Escape', 'Escape', 'Escape'); await wait(60) } else await E.cdp.send('Input.imeSetComposition', {text: '', selectionStart: 0, selectionEnd: 0}).catch(() => {}) }
E.wait = wait
E.setup = async (way, o = {}) => { const r = await E.call('setup', way, {editContext: name !== 'android-old', ...o}); if (/fcitx/.test(name)) { E.input(E.wanted); await wait(80) } return r } // fcitx switches only what has the focus
E.imeLog = () => { try { return fs.readFileSync(process.env.WORK + '/words.log', 'utf8').trim().split('\n') } catch { return [] } }

const results = []
try {
  for (let n = +process.env.REPEAT || 1; n--;) for (const t of trials(E)) {
    if (!new RegExp(filter).test(t.name) || t.name.startsWith('time') && !/^\^?\(?time/.test(filter)) continue // times only when asked for
    let r; try { r = await t.run() } catch (e) { r = {says: 'FAILED ' + e.message.split('\n')[0]} }
    if (r.skip) continue
    results.push({name: t.name, ...r}); console.log(`${name} | ${t.name} | ${r.says}`)
  }
} finally {
  fs.writeFileSync(`${OUT}/${name}${filter && '.' + filter.replace(/\W+/g, '_').slice(0, 80)}.json`, JSON.stringify({browser: E.browser, results}, null, 1))
  await browser?.close(); for (const p of kids.reverse()) p.kill(); server.close(); server.closeAllConnections()
}
