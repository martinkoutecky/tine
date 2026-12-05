import { createEffect, createMemo, createSignal, type Accessor } from "solid-js";
import { backend } from "./backend";
import { bindingCurrent, captureBinding, clearOnBindingInvalidated, type Binding } from "./binding";
import { graphEpoch, graphMeta } from "./graphSession";
import { bindingOwner, readOwned } from "./owned";
import type { PageKind } from "./types";
import { localDayKey, parseJournalTitle } from "./journal";
import { parserReady } from "./render/parse";
import { NameIndex } from "./render/wasm/lsdoc_wasm";
import type { NamedPageTarget } from "./routeTypes";

type Destination = { path: string; title: string; kind: PageKind; day: number | null; diagnostic?: string };
declare const identityBrand: unique symbol;
declare const targetBrand: unique symbol;
type Identity = { readonly [identityBrand]: true };
export const openingAnswer = Symbol("opening answer");
export type Target = ({ kind: "existing"; id: string; others: string[]; destination: Destination | null }
  | { kind: "alias"; owners: string[]; destination: Destination | null }
  | { kind: "absent"; id: string }) & { readonly [targetBrand]: true; identity: Identity; day: number | null };
export type NameAnswer = Target | { kind: "unknown" };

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
clearOnBindingInvalidated(clear);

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

export function resolveName(name: string): NameAnswer {
  revision();
  const state = held;
  if (!state || !bindingCurrent(state.binding)) return unknown;
  try {
    return JSON.parse(state.index.resolve(name)) as NameAnswer;
  } catch {
    return unknown;
  }
}

/** Transport the opening as an exact file or the original spelling and proposal. */
export function namedTarget(name: string): NamedPageTarget {
  const answer = resolveName(name);
  if (answer.kind === "unknown") {
    const date = parserReady() && parseJournalTitle(name);
    return date ? { name, pageKind: "journal", [openingAnswer]: { kind: "cold", day: localDayKey(date) } } : { name, pageKind: "page" };
  }
  if (answer.kind === "absent") return answer.day === null ? { name, pageKind: "page", [openingAnswer]: answer }
    : { name, pageKind: "journal", [openingAnswer]: { ...answer, day: answer.day } };
  const destination = answer.destination;
  return destination
    ? { name: destination.title, pageKind: destination.kind, path: destination.path }
    : { name, pageKind: "page" };
}

export function createNamedResolution(target: Accessor<{ name: string } | undefined>) {
  return createMemo(() => {
    const subject = target();
    return subject ? resolveName(subject.name) : unknown;
  }, unknown, { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) });
}

