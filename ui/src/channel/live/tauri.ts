// A published site (chapter 15): stands where the window looks for the app. What the window asks goes to the core in a worker
// (crates/reader), and whatever needs a computer with the notes on it is refused.
import type { Arrangement, BlockId, Device, FromWindow, Look, Opening, PageName, Show, ToWindow } from "../generated/types";
import type { Begun, FromWorker } from "./worker";

/** As Tauri calls a `Channel`: with the count of the message. */
type Hears = (message: { readonly index: number; readonly message: ToWindow }) => void;
interface Given {
  readonly stream?: { readonly id: number };
  readonly messages?: readonly FromWindow[];
}

const TOP = "../";
const callbacks = new Map<number, Hears>();
let numbers = 0;

const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
let hears: (message: ToWindow) => void = () => undefined;
const begun = new Promise<Begun>((go, fails) => {
  worker.onmessage = ({ data }: MessageEvent<FromWorker>) => {
    if ("begun" in data) return go(data.begun);
    if ("fails" in data) return fails(new Error(data.fails));
    for (const message of data.tells) {
      if (typeof message !== "object") hears(message);
      else if ("Opens" in message) open(/^[a-z]+:/i.test(message.Opens) ? message.Opens : TOP + coded(message.Opens), "_blank", "noopener");
      else if ("Leads" in message) leads(message.Leads);
      else if ("Address" in message) stands(message.Address.way, message.Address.sign);
      else hears(message);
    }
  };
  worker.onerror = ({ message }) => fails(new Error(message));
});

// Addresses: behind `#` stands the one that the place has among the plain pages, from the top of the site.
const JOURNALS = "journals.html";
const PAGES = "pages.html";
const allPages: Show = { View: { name: "all-pages", about: null } };
const coded = (way: string): string => way.split("/").map(encodeURIComponent).join("/");
const read = (coded: string): string => {
  try {
    return decodeURIComponent(coded);
  } catch {
    return coded;
  }
};
/** The way and the sign of the block. */
const addressHere = (): readonly [string, string] => {
  const [way = "", sign = ""] = location.hash.slice(1).split("#").map(read);
  return [way, sign];
};
type Place = readonly [PageName, BlockId | null];
let leads: (to: Place | null) => void = () => undefined;
const placeHere = (): Promise<Place | null> => {
  const [way, sign] = addressHere();
  return new Promise((go) => {
    leads = go;
    worker.postMessage([{ Seek: { way, sign } }]);
  });
};
/** What the address says; null: nothing that is there. */
async function shownHere(): Promise<readonly [Show, BlockId | null] | null> {
  const [way] = addressHere();
  if (way === JOURNALS) return ["Journal", null];
  if (way === PAGES) return [allPages, null];
  const place = way ? await placeHere() : null;
  return place && [{ Page: place[0] }, place[1]];
}
/** The browser's own way back leads through the places where he was. */
function stands(way: string, sign: string | null): void {
  const [wayNow, signNow] = addressHere();
  if (way === wayNow && (sign ?? signNow) === signNow) return;
  history[location.hash ? "pushState" : "replaceState"](null, "", `#${coded(way)}${sign === null ? "" : `#${coded(sign)}`}`);
}
function isArranged({ splits, here }: Arrangement): void {
  const split = splits[here]!;
  const tab = split.tabs[split.front]!;
  const { show } = tab.visits[tab.at]!;
  if (show === "Journal") stands(JOURNALS, null);
  else if ("Page" in show) worker.postMessage([{ AddressOf: { page: show.Page, block: null } }]);
  else if ("Block" in show) worker.postMessage([{ AddressOf: { page: show.Block.page, block: show.Block.block } }]);
  else if (show.View.name === "all-pages") stands(PAGES, null);
}
addEventListener("popstate", () => void shownHere().then((to) => to && hears({ Go: [to[0], to[1]] })));

// Light or dark is the one thing that a reader sets, and his browser keeps it.
const LOOK = "tine.look";
let device: Device;
function deviceHere(given: Device): Device {
  let kept: string | null = null;
  try {
    kept = localStorage.getItem(LOOK);
  } catch {} // his browser keeps nothing
  device = kept === "Light" || kept === "Dark" ? { ...given, dress: { ...given.dress, look: kept } } : given;
  window.wears(device.dress); // in the program this is done before the page is read
  return device;
}
function looks(look: Look): void {
  try {
    localStorage.setItem(LOOK, look);
  } catch {}
  hears({ Device: (device = { ...device, dress: { ...device.dress, look } }) });
}

function streamOf({ id }: NonNullable<Given["stream"]>): (message: ToWindow) => void {
  const take = callbacks.get(id)!;
  let index = 0;
  return (message) => take({ index: index++, message });
}

async function opened(stream: NonNullable<Given["stream"]>): Promise<Opening> {
  const { hello, site } = await begun;
  const to = await shownHere();
  hears = streamOf(stream);
  // once the window is there
  if (to && to[1] !== null) setTimeout(() => hears({ Go: [to[0], to[1]] }));
  return {
    interrupted: false,
    log_redirected: false,
    hello,
    show: to?.[0] ?? (hello.settings.home === null ? "Journal" : { Page: hello.settings.home }),
    arrangement: null,
    recent: [],
    workspaces: { all: [], here: null },
    device: deviceHere(site.device),
    usual: site.device.dress,
    styles: { text: null, of_device: null, lies_typed: false, are_off: false, trouble: null, name_the_web: false, are_new: false },
    system_language: site.language,
    device_unread: null,
    are_workspaces_unread: false,
    folder: `/${site.name}`,
    version: site.version,
    signs: 0,
    is_box: false,
    capture_key: "None",
    tray: "None",
  };
}

Object.assign(window, {
  __TAURI_INTERNALS__: {
    transformCallback(take: Hears): number {
      callbacks.set(++numbers, take);
      return numbers;
    },
    unregisterCallback: (number: number) => void callbacks.delete(number),
    /** A file by its way in the site; a drawing that stands in the site's material comes as an address of its own. */
    convertFileSrc: (way: string): string => TOP + coded(way),
    async invoke(what: string, { stream, messages = [] }: Given): Promise<Opening | void> {
      if (what === "opened" && stream) return opened(stream);
      if (what === "said") {
        for (const message of messages) {
          if (typeof message !== "object") continue;
          if ("Arranged" in message) isArranged(message.Arranged.arrangement);
          else if ("SetDevice" in message && "Look" in message.SetDevice) looks(message.SetDevice.Look);
        }
        return worker.postMessage(messages);
      }
      if (what === "not_begun") return location.replace(TOP); // the plain pages can be read always
      throw new Error("not in a published site");
    },
  },
});
