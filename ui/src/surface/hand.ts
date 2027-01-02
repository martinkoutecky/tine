// What the hand did comes here by two ways that overtake each other, keys and the mouse. The app keeps them in order
// (app/src/hand.rs), and asks here what has come.
const FIRST_SIGN = 0xf0000; // the same in app/src/sign.rs

const ROUND = 0xfffe; // so many letters there are; then the first comes again

/** The app puts signs behind keys: letters for private use, which no keyboard has. The number nearest to the last one. */
function signOf(e: KeyboardEvent): number | null {
  const letter = e.isTrusted ? (e.key.codePointAt(0) ?? 0) - FIRST_SIGN : -1;
  if (letter < 0 || letter >= ROUND) return null;
  const ahead = (((letter - last) % ROUND) + ROUND) % ROUND;
  return last + (ahead < ROUND / 2 ? ahead : ahead - ROUND);
}

const painted = new MessageChannel(); // one for good: WebKit never gives them back
let drawn: (() => void)[] = [];
painted.port1.onmessage = () => void drawn.splice(0).forEach((come) => come());

let last = 0;
/** So many presses and releases were given to the web view and have not come. */
let owed = 0;
/** So many were waited for no longer. */
let missed = 0;
/** So many things that a key or a click has begun, and that say where the keys behind it go, are not done yet. */
let underWay = 0;
let waiting: { readonly isThere: () => boolean; readonly come: () => void }[] = [];

function look(): void {
  const there = waiting.filter((w) => w.isThere());
  waiting = waiting.filter((w) => !there.includes(w));
  for (const { come } of there) come();
}
const until = (isThere: () => boolean): Promise<void> => new Promise((come) => (waiting.push({ isThere, come }), look()));

/** The keys and clicks that have come are done with only when this is, too: until then the app holds back what follows them. */
export function holdsHand(does: Promise<void>): void {
  underWay++;
  const ends = (): void => (underWay--, look());
  void does.then(ends, ends);
}

/** All that was given before this sign has come; or the input method does not answer, and what it has still goes to the page loaded next. */
export function hasCome(sign: number): Promise<void> {
  return Promise.race([until(() => last >= sign), new Promise<void>((come) => window.addEventListener("nomore", () => come(), { once: true }))]);
}

let hears = (_: number): void => {};
/** `hears(sign)`: all keys pressed before that one have come too (N13). `before`: so many were given before the page listened. */
export function hearHand(before: number, does: (sign: number) => void): void {
  hears = does;
  last = Math.max(last, before);
  hears(last);
  look();
}

/** From the page's first moment: a window can get the keyboard, and lose it, before there is anything to be seen in it. */
export function listensToHand(): void {
  const takes = (sign: number): void => {
    last = Math.max(last, sign);
    hears(last);
    look();
  };
  // With a key without a name and place WebView2 is asked for a copy or a paste (crates/desk/src/view.rs). It is none of his, and would
  // wait behind the paste that it is to bring.
  const isNone = (e: KeyboardEvent): boolean => !e.keyCode && !e.code && (!e.key || e.key === "Unidentified");
  window.addEventListener("keydown", (e) => void (e.isTrusted && isNone(e) && e.stopImmediatePropagation()), true);
  window.addEventListener("sign", (e) => takes((e as CustomEvent<number>).detail));
  window.addEventListener(
    "keyup",
    (e) => {
      const sign = signOf(e);
      if (sign === null) return;
      e.stopImmediatePropagation();
      takes(sign);
    },
    true,
  );
  for (const type of ["mousedown", "mouseup"]) {
    window.addEventListener(type, (e) => {
      if (!e.isTrusted) return;
      if (!owed && missed) document.dispatchEvent(new CustomEvent("handlate", { detail: missed-- })); // for tests: nobody in the program hears it
      owed = Math.max(0, owed - 1); // a finger makes presses too that the app knows nothing of
      setTimeout(look); // what it does comes first
    }, true);
  }
  Object.assign(window, { hand });
}

let begins = (): boolean => false;
/** All that takes keys here is there, but for the first page: that is when `hasPage`. Before it a composed word would find no row. */
export function takesKeys(hasPage: () => boolean): void {
  begins = hasPage;
}

const hand = {
  begins: (): boolean => begins(),
  /** A press or a release was given to the web view. */
  expect: (): void => void owed++,
  /** Is that a press on the notice that the input method does not answer? */
  isToGoOn: (x: number, y: number): boolean => !!document.elementFromPoint(x, y)?.closest("[data-goes-on]"),
  sign: (sign: number): Promise<void> => until(() => last >= sign && !underWay),
  /** The page has had all presses and releases, or never will. */
  async mouse(): Promise<void> {
    await Promise.resolve();
    // WebKit gives them one by one, and before each there may be one move, which is answered when a picture is drawn. So after
    // so many pictures all are here, but for those that it keeps for itself (its own menu, a scroll bar)
    for (let pictures = 2 * owed + 1; pictures > 0 && owed > 0 && !document.hidden; pictures--) {
      await Promise.race([
        until(() => owed <= 0),
        new Promise<void>((come) => document.addEventListener("visibilitychange", () => come(), { once: true })),
        new Promise<void>((come) => requestAnimationFrame(() => (drawn.push(come), painted.port2.postMessage(null)))),
      ]);
    }
    [missed, owed] = [owed, 0];
    await until(() => !underWay);
  },
};
