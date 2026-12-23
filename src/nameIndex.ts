import { createEffect, createMemo, createSignal, type Accessor } from "solid-js";
import { backend } from "./interface";
import { bindingCurrent, captureBinding, clearOnBindingInvalidated, type Binding } from "./binding";
import { graphEpoch, graphMeta } from "./graphSession";
import { bindingOwner, readOwned } from "./owned";
import type { NameAnswer } from "./interface/ipc.gen";
import type { PageKind } from "./types";
import { pageIdentityKey } from "./pageIdentity";
import { parseJournalTitle } from "./journal";
import { parserReady } from "./text/parse";
import { NameIndex } from "./interface/wasm/lsdoc_wasm";

const unknown: NameAnswer = { kind: "unknown" };
const [revision, changed] = createSignal(0);
const APPLIED = 1;
const SNAPSHOT_REQUIRED = 2;
interface BoundIndex {
  binding: Binding;
  index: NameIndex;
  loading: boolean;
  recovery: number;
}
let held: BoundIndex | undefined;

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
    const result = state.index.load(snapshot.value);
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
    const binding = captureBinding();
    held = { binding, index: new NameIndex(BigInt(binding.backendGeneration)), loading: false, recovery: 0 };
    requestSnapshot(held);
  });
}

export function applyNameDelta(wire: string) {
  const state = held;
  if (!state || !bindingCurrent(state.binding)) return;
  try {
    const result = state.index.apply(wire);
    if (result === APPLIED || result === SNAPSHOT_REQUIRED) changed(value => value + 1);
    if (result === SNAPSHOT_REQUIRED) {
      state.recovery++;
      requestSnapshot(state);
    }
  } catch {
    clear();
    const binding = captureBinding();
    held = { binding, index: new NameIndex(BigInt(binding.backendGeneration)), loading: false, recovery: 0 };
    requestSnapshot(held);
  }
}

export function resolveName(name: string, kind: PageKind): NameAnswer {
  revision();
  const state = held;
  if (!state || !bindingCurrent(state.binding)) return unknown;
  try {
    return JSON.parse(state.index.resolve(name, kind === "journal")) as NameAnswer;
  } catch {
    return unknown;
  }
}

function claimedIdentity(name: string): string | undefined {
  revision();
  return held && bindingCurrent(held.binding) ? held.index.identity(name) : undefined;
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

