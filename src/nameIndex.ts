import { createEffect, createMemo, createSignal, type Accessor } from "solid-js";
import { backend } from "./backend";
import { bindingCurrent, captureBinding, clearOnBindingInvalidated, type Binding } from "./binding";
import { graphEpoch, graphMeta } from "./graphSession";
import { bindingOwner, readOwned } from "./owned";
import type { PageKind } from "./types";
import { parserReady } from "./render/parse";
import { NameIndex } from "./render/wasm/lsdoc_wasm";

type Destination = { path: string; title: string; kind: PageKind; day: number | null; diagnostic?: string };
declare const identityBrand: unique symbol;
declare const targetBrand: unique symbol;
type Identity = { readonly [identityBrand]: true };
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
  loading?: Promise<void>;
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
  const recovery = state.recovery;
  const owner = bindingOwner(() => held === state);
  state.loading = readOwned(owner, api.nameSnapshot()).then(snapshot => {
    if (snapshot.kind === "stale") return;
    state.loading = undefined;
    const result = state.index.load(snapshot.value);
    if (result === APPLIED) changed(value => value + 1);
    else if (recovery !== state.recovery) requestSnapshot(state);
  }).catch(() => {
    state.loading = undefined;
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
    held = { binding, index: new NameIndex(BigInt(binding.backendGeneration)), recovery: 0 };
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
    held = { binding, index: new NameIndex(BigInt(binding.backendGeneration)), recovery: 0 };
    requestSnapshot(held);
  }
}

export function resolveName(name: string): NameAnswer {
  return resolveRequest(name, false);
}

export function resolveLegacyJournal(name: string): NameAnswer {
  return resolveRequest(name, true);
}

function resolveRequest(name: string, legacyJournal: boolean): NameAnswer {
  revision();
  const state = held;
  if (!state || !bindingCurrent(state.binding)) return unknown;
  try {
    return JSON.parse(state.index.resolve(name, legacyJournal)) as NameAnswer;
  } catch {
    return unknown;
  }
}

export async function publishedName(name: string): Promise<NameAnswer> {
  await held?.loading;
  return resolveName(name);
}

export function createNamedResolution(target: Accessor<{ name: string; pageKind?: PageKind } | undefined>) {
  return createMemo(() => {
    const subject = target();
    return subject ? resolveRequest(subject.name, subject.pageKind === "journal") : unknown;
  }, unknown, { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) });
}

