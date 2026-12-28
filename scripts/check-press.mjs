// A press and a drag on a block, in a real layout with real mouse input, in Chromium and in WebKit
// (WebKitGTK on Linux, Playwright's WebKit on a Mac; CI scope `press` runs the two that Linux cannot stand for).
// From the press to the release the block keeps the drawing that was pressed, and what is selected is what the pointer
// passed over. The browser build over the mock; no native backend and no personal graph.
//
//   node scripts/check-press.mjs [group...]                    the working tree; asserts
//   TINE_PRESS_BASE_REF=<commit> node scripts/check-press.mjs  the source files of that commit; reports only
//   TINE_PRESS_ENGINES=chromium                                one engine
//   TINE_PRESS_PAGES=2                                         pages side by side in each engine
//   TINE_PRESS_CASE=<regular expression>                       only the cases whose name matches
import { closeBrowsers, missingDriver, openPage } from "./lib/press-browsers.mjs";
import { serve } from "./lib/press-fixture.mjs";
import { groups } from "./lib/press-cases.mjs";
import { probe } from "./lib/press-probe.mjs";

const reference = process.env.TINE_PRESS_BASE_REF, only = process.argv.slice(2);
const engines = (process.env.TINE_PRESS_ENGINES ?? "chromium,webkit").split(",");
if (engines.some(missingDriver)) throw new Error("WebKitWebDriver is not installed; set TINE_PRESS_ENGINES=chromium to run without WebKitGTK");
for (const name of only) if (!groups[name]) throw new Error(`no group ${name}; there are ${Object.keys(groups).join(", ")}`);

const { url, app, picture, close } = await serve(reference), rows = [];
const size = { width: 760, height: 1000 };
const label = ({ group, name }) => `${group}: ${name}`;
const casesFor = engine => Object.entries(groups).filter(([name]) => !only.length || only.includes(name))
  .flatMap(([group, cases]) => cases({ picture, engine }).map(entry => ({ group, ...entry }))).filter(({ name }) => new RegExp(process.env.TINE_PRESS_CASE ?? "").test(name));
const run = async engine => {
  const open = async (at, options) => probe(await openPage(engine, at, size, options), app, (at, ready) => open(at, { ready }));
  const queue = casesFor(engine);
  // What the case files leave to Chromium's driver is named, not dropped silently.
  const here = new Set(queue.map(label));
  for (const entry of casesFor("chromium")) if (!here.has(label(entry))) console.log(`NOT RUN ${engine} (the case needs Chromium's driver) ${label(entry)}`);
  const worker = async () => {
    let page, at;
    for (let next; (next = queue.shift());) {
      const { group, name, test, plain } = next, wanted = plain ? `${url}?plain` : url;
      try {
        if (page && at !== wanted) { if (page.errors.length) throw new Error(String(page.errors)); await page.close(); page = undefined; }
        page ??= await open(at = wanted);
        await page.settled();
        const { ok, seen } = await test(page);
        rows.push({ engine, group, name, ok: !!ok, seen });
      } catch (error) {
        rows.push({ engine, group, name, ok: false, seen: String(error.stack).slice(0, 400) });
        await page?.close();
        page = undefined;
      }
    }
    if (page?.errors.length) rows.push({ engine, group: "page errors", name: engine, ok: false, seen: page.errors });
    await page?.close();
  };
  await Promise.all(Array.from({ length: Number(process.env.TINE_PRESS_PAGES ?? 3) }, worker));
};
await Promise.all(engines.map(run));
await closeBrowsers();
await close();

const failed = rows.filter(row => !row.ok);
for (const { engine, group, name, seen } of failed) console.log(`DIFF ${engine} ${group}: ${name}: ${JSON.stringify(seen)}`);
for (const engine of engines) for (const group of new Set(rows.map(row => row.group))) {
  const mine = rows.filter(row => row.engine === engine && row.group === group);
  if (mine.length) console.log(`${reference ?? "working tree"} ${engine} ${group}: ${mine.filter(row => row.ok).length} of ${mine.length}`);
}
if (failed.length && !reference) process.exitCode = 1;
process.exit();
