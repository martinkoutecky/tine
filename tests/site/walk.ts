// walk.ts SITE: what a reader does in a live site, and what he must not find. A line for each trial: `ok`, or what is wrong.
import fs from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
import path from "node:path";

const site = path.resolve(process.argv[2] ?? "");
const { TOOLS = "", PLAYWRIGHT_BROWSERS_PATH: BROWSERS = "", OUT = "" } = process.env;
const TYPES: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json", ".woff2": "font/woff2" };
const ID = "6a3f0c1e-9901-4c2b-9d5a-7e10b2c49901";

const wrong: string[] = [];
const server = http.createServer((asked, answer) => {
  const way = decodeURIComponent((asked.url ?? "/").split("?")[0] ?? "/");
  const file = path.join(site, way.endsWith("/") ? `${way}index.html` : way);
  if (!fs.existsSync(file)) {
    if (way !== "/favicon.ico") wrong.push(`asked for ${way}, which is not there`); // Firefox asks by itself
    return void answer.writeHead(404).end();
  }
  answer.writeHead(200, { "content-type": TYPES[path.extname(file)] ?? "application/octet-stream" });
  fs.createReadStream(file).pipe(answer);
});
await new Promise<void>((go) => server.listen(0, "127.0.0.1", go));
const address = server.address();
const url = `http://127.0.0.1:${typeof address === "object" ? address?.port : ""}/`;
const engines = createRequire(`${path.resolve(TOOLS)}/`)("playwright-core");
const ENGINE = process.env["ENGINE"] ?? "chromium"; // or firefox, where Playwright has it
const folder = fs.readdirSync(BROWSERS).find((name) => name.startsWith(ENGINE === "firefox" ? "firefox-" : "chromium_headless_shell-"));
const program = ENGINE === "firefox" ? "firefox/firefox" : "chrome-headless-shell-linux64/chrome-headless-shell";
const browser = await engines[ENGINE].launch({ executablePath: `${BROWSERS}/${folder}/${program}`, args: ENGINE === "firefox" ? [] : ["--no-sandbox"] });
const page = await browser.newPage({ viewport: { width: 1200, height: 800 } });
page.on("console", (said: any) => ["error", "warning"].includes(said.type()) && wrong.push(said.text()));
page.on("pageerror", (error: Error) => wrong.push(String(error.stack)));
page.on("request", (asked: any) => !asked.url().startsWith(url) && !/^(file|data|blob):/.test(asked.url()) && wrong.push(`asked somebody else: ${asked.url()}`));

const hash = (): Promise<string> => page.evaluate(() => decodeURIComponent(location.hash));
const text = (): Promise<string> => page.evaluate(() => (document.querySelector("#window") as HTMLElement).innerText.replace(/\s+/g, " "));
const picker = (): Promise<string> => page.evaluate(() => (document.querySelector("dialog, [role=dialog], .picker") as HTMLElement | null)?.innerText.replace(/\s+/g, " ") ?? "");
/** Until it is so, at most ten seconds. */
async function until(what: string, is: () => Promise<boolean>): Promise<void> {
  for (let i = 0; i < 100; i++) {
    if (await is().catch(() => false)) return;
    await page.waitForTimeout(100);
  }
  throw new Error(`not so: ${what}; ${await hash()} | ${(await text().catch(() => "")).slice(0, 600)}`);
}
const shows = (way: string, ...words: string[]): Promise<void> =>
  until(`${way} shows ${words.join(", ")}`, async () => (await hash()) === way && words.every(((all) => (word: string) => all.includes(word))(await text())));
/** On its words: on a bracket, which the browser has as a piece of its own, a press is none on the link. */
async function press(name: string): Promise<void> {
  const box = await page.locator(`.mark.PageLink[data-to="${name}"]`).first().boundingBox();
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
}
async function seek(typed: string): Promise<string> {
  await page.keyboard.press("Control+k");
  await until("the search is there", async () => (await picker()) !== "");
  await page.keyboard.type(typed);
  await page.waitForTimeout(1000); // nothing tells that no more comes
  const found = await picker();
  await page.keyboard.press("Escape");
  await until("the search is gone", async () => (await picker()) === "");
  return found;
}
const go = (way: string): Promise<void> => page.evaluate((way: string) => void (location.hash = way), way);

const trials: [string, () => Promise<unknown>][] = [
  ["the plain page draws its formulas, from a host and from disk", async () => {
    for (const from of [url, `file://${site}/`]) {
      await page.goto(`${from}pages/First.html`);
      await until("two formulas", async () => (await page.locator(".katex").count()) === 2);
    }
  }],
  ["the plain page leads to the same page of the live site", async () => {
    await page.goto(`${url}pages/First.html`);
    await page.click("a.live");
    await shows("#pages/First.html", "Hello from Second and Secret and Nowhere", "a grandchild", "with an id", "1 result", "a day with First");
    await until("its formulas", async () => (await page.locator(".katex").count()) === 2);
    await until("its drawing", () => page.evaluate(() => [...document.images].some((image) => image.naturalWidth > 0)));
  }],
  ["nothing of what only a writer needs is there", async () => {
    const all = await text();
    const there = ["Edit", "Build query", "Export…", "New page"].filter((word) => all.includes(word));
    if (there.length > 0) throw new Error(there.join(", "));
  }],
  ["who types writes nothing", async () => {
    await page.getByText("a grandchild").first().click();
    await page.keyboard.type("qqq");
    await page.keyboard.press("Enter");
    await page.keyboard.press("Backspace");
    await page.waitForTimeout(500);
    const all = await text();
    if (all.includes("qqq") || !all.includes("a grandchild TODO something")) throw new Error(all.slice(0, 600));
  }],
  ["a link leads on, and the browser's arrow back", async () => {
    await press("Second");
    await shows("#pages/Second.html", "second page");
    await page.goBack();
    await shows("#pages/First.html", "a grandchild");
  }],
  ["a link to a page that isn't published leads nowhere", async () => {
    for (const name of ["Secret", "Nowhere"]) {
      await press(name);
      await page.waitForTimeout(500);
      await shows("#pages/First.html", "a grandchild");
    }
  }],
  ["the address of a block leads there", async () => {
    await go(`#pages/Second.html#${ID}`);
    await shows(`#pages/Second.html#${ID}`, "second page");
  }],
  ["what one looks for is found, and nothing else", async () => {
    const [second, secret, nowhere, kanarek] = [await seek("Second"), await seek("Secret"), await seek("Nowhere"), await seek("kanarek")];
    if (!second.includes("PAGES 1 Second")) throw new Error(`Second: ${second}`);
    for (const found of [secret, nowhere]) if (found.includes("PAGES") || found.includes("Create")) throw new Error(found);
    if (!kanarek.startsWith("Nothing found")) throw new Error(kanarek);
  }],
  ["the address of a page that isn't published leads nowhere", async () => {
    await go("#pages/Secret.html");
    await page.waitForTimeout(500);
    if (!(await text()).includes("second page")) throw new Error(await text());
  }],
  ["all pages and the journal list what is published", async () => {
    await go("#pages.html");
    await shows("#pages.html", "First", "Second", "2 pages");
    if (/Secret|Nowhere/.test(await text())) throw new Error(await text());
    await go("#journals.html");
    await shows("#journals.html", "a day with First");
  }],
  ["light or dark is kept", async () => {
    const look = (): Promise<string> => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const before = await look();
    await page.keyboard.press("t");
    await page.keyboard.press("t");
    await until("another look", async () => (await look()) !== before);
    const after = await look();
    await page.reload();
    await until("the same look", async () => (await look()) === after);
  }],
  ["and back to the plain page", async () => {
    await go("#pages/Second.html");
    await shows("#pages/Second.html", "second page");
    await page.getByText("Plain page").first().click();
    await until("the plain page", async () => page.url() === `${url}pages/Second.html`);
  }],
  ["no file says what is not published", async () => {
    for (const way of fs.readdirSync(site, { recursive: true, encoding: "utf8" })) {
      const file = path.join(site, way);
      if (way.includes("kanarek") || (fs.statSync(file).isFile() && fs.readFileSync(file).includes("kanarek"))) throw new Error(way);
    }
  }],
];

let red = 0;
for (const [name, trial] of trials) {
  wrong.length = 0;
  const said = await trial().then(() => "", (error: Error) => error.message);
  const all = [said, ...wrong].filter((one) => one !== "");
  if (all.length > 0) {
    red++;
    await page.screenshot({ path: `${OUT}/${red}.png` });
  }
  console.log(all.length > 0 ? `${name} | ${all.join(" | ")} | ${OUT}/${red}.png` : `ok ${name}`);
}
await browser.close();
server.close();
process.exitCode = red > 0 ? 1 : 0;
