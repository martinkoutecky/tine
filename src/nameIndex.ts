import { createEffect, createMemo, createSignal, untrack, type Accessor } from "solid-js";
import { backend } from "./interface";
import { bindingCurrent, captureBinding, clearOnBindingInvalidated, type Binding } from "./binding";
import { graphEpoch, graphMeta } from "./graphSession";
import { bindingOwner, readOwned } from "./owned";
import type { NameAnswer } from "./interface/ipc.gen";
import type { PageKind } from "./types";
import { pageIdentityKey } from "./pageIdentity";
import { parseJournalTitle } from "./journal";
import { parserReady } from "./text/parse";
import { NameIndex, __tineOnRestart } from "./interface/wasm/lsdoc_wasm";

const unknown: NameAnswer = { kind: "unknown" };
const [revision, changed] = createSignal(0);
const APPLIED = 1;
const SNAPSHOT_REQUIRED = 2;
interface BoundIndex {
  binding: Binding;
  index: NameIndex;
  loading: boolean;
  recovery: number;
  /** Times it was made again, since the last delta, for a restart no new text explains. Bounded, so a name that
   *  itself stops the parser, or a reader that stops it on the same text at each redraw, cannot loop. */
  renewals: number;
  /** `newStops` when it was made. */
  stops: number;
}
let held: BoundIndex | undefined;
const RENEWALS = 20;

/** Restarts caused by a reading of text that had not stopped the parser before. The index's own calls never count. */
let newStops = 0;
__tineOnRestart((name, _reason, first) => {
  if (first && !name.startsWith("NameIndex")) newStops++;
});

function hold(renewals = 0) {
  const binding = captureBinding();
  held = { binding, index: new NameIndex(BigInt(binding.backendGeneration)), loading: false, recovery: 0, renewals, stops: newStops };
  requestSnapshot(held);
}

/** The index lives in the parser's memory and is lost when the parser restarts (any text it stops on restarts it).
 *  Make it again; names read as unknown until its snapshot arrives. */
function renew(state: BoundIndex) {
  const repeated = state.stops === newStops;
  if (held !== state || !bindingCurrent(state.binding) || (repeated && state.renewals >= RENEWALS)) return;
  state.index.free();
  untrack(() => hold(state.renewals + (repeated ? 1 : 0)));
}

/** The one read of the held index. `unarrived` is the caller's answer for "the names have not arrived". */
function ask<T>(read: (index: NameIndex) => T, unarrived: T): T {
  const state = held;
  if (!state || !bindingCurrent(state.binding)) return unarrived;
  try {
    return read(state.index);
  } catch {
    renew(state);
    return unarrived;
  }
}

function clear() {
  const previous = held;
  held = undefined;
  previous?.index.free();
  changed(value => value + 1);
}

function requestSnapshot(state: BoundIndex) {
  const api = backend();
  if (state.loading || !api.nameSnapshot) return;
  state.loading = true;
  const recovery = state.recovery;
  const owner = bindingOwner(() => held === state);
  void readOwned(owner, api.nameSnapshot()).then(snapshot => {
    if (snapshot.kind === "stale") return;
    state.loading = false;
    let result: number;
    try {
      result = state.index.load(snapshot.value);
    } catch {
      return renew(state);
    }
    if (result === APPLIED) changed(value => value + 1);
    else if (recovery !== state.recovery) requestSnapshot(state);
  }).catch(() => {
    state.loading = false;
    if (held === state && bindingCurrent(state.binding)) console.warn("Name claims snapshot unavailable");
  });
}

export function installNameIndex() {
  clearOnBindingInvalidated(clear);
  createEffect(() => {
    graphEpoch();
    if (!graphMeta() || !parserReady() || !backend().nameSnapshot) return;
    if (held && bindingCurrent(held.binding)) return;
    if (held) clear();
    hold();
  });
}

export function applyNameDelta(wire: string) {
  const state = held;
  if (!state || !bindingCurrent(state.binding)) return;
  try {
    const result = state.index.apply(wire);
    state.renewals = 0;
    if (result === APPLIED || result === SNAPSHOT_REQUIRED) changed(value => value + 1);
    if (result === SNAPSHOT_REQUIRED) {
      state.recovery++;
      requestSnapshot(state);
    }
  } catch {
    state.renewals = 0;
    renew(state);
    changed(value => value + 1);
  }
}

export function resolveName(name: string, kind: PageKind): NameAnswer {
  revision();
  return ask(index => JSON.parse(index.resolve(name, kind === "journal")) as NameAnswer, unknown);
}

function claimedIdentity(name: string): string | undefined {
  revision();
  return ask(index => index.identity(name), undefined);
}
/** Whether the names have arrived. Before, `nameIdentity` cannot tell that a name is another one's alias. */
export const namesArrived = (): boolean => claimedIdentity("") !== undefined;

/** What makes two written names one thing (the names owner's answer); while no snapshot is held, the day it reads as,
 *  else the folded name. */
export function nameIdentity(name: string): string {
  const known = claimedIdentity(name), day = known ? null : parseJournalTitle(name);
  return known ?? (day ? `day:${day.getTime()}` : pageIdentityKey(name));
}

export function createNamedResolution(target: Accessor<{ name: string; pageKind: PageKind } | undefined>) {
  return createMemo(() => {
    const subject = target();
    return subject ? resolveName(subject.name, subject.pageKind) : unknown;
  }, unknown, { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) });
}

