// The core over the published pages (crates/reader), beside the window's thread.
import type { BlockId, Device, FromWindow, Hello, InLanguage, PageName, ToWindow } from "../generated/types";
import init, { Worker as Core } from "./made/reader";

/** What the app writes beside the pages (`crates/doors/src/publish.rs`). */
export interface Site {
  readonly name: string;
  readonly version: string;
  readonly language: InLanguage;
  readonly device: Device;
}
export interface Begun {
  readonly hello: Hello;
  readonly site: Site;
}
/** What only the site's page is told (`Tells` in crates/reader). */
type OfPage = { readonly Opens: string } | { readonly Leads: readonly [PageName, BlockId | null] | null } | { readonly Address: { readonly way: string; readonly sign: string | null } };
export type FromWorker = { readonly begun: Begun } | { readonly fails: string } | { readonly tells: readonly (ToWindow | OfPage)[] };

// the worker lies in `live/assets`, and what it reads in `live`
const text = async (way: string): Promise<string> => {
  const answer = await fetch(new URL(`../${way}`, location.href));
  if (!answer.ok) throw new Error(`${way}: ${answer.status}`);
  return answer.text();
};
const helloOf: (written: string) => Hello = JSON.parse;
const siteOf: (written: string) => Site = JSON.parse;
const tellsOf: (written: string) => readonly (ToWindow | OfPage)[] = JSON.parse;
const tell = (message: FromWorker): void => postMessage(message);

const core = Promise.all([text("pages.json"), text("site.json"), init()]).then(([pages, site]) => {
  const core = new Core(pages);
  tell({ begun: { hello: helloOf(core.hello()), site: siteOf(site) } });
  return core;
});
core.catch((why: Error | string) => tell({ fails: String(why) }));

onmessage = async ({ data }: MessageEvent<readonly FromWindow[]>) => {
  const tells = tellsOf((await core).said(JSON.stringify(data)));
  if (tells.length) tell({ tells });
};
