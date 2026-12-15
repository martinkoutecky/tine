import { createEffect, createMemo, createSignal, type Accessor } from "solid-js";
import { backend } from "./backend";
import { bindingCurrent, captureBinding, clearOnBindingInvalidated, type Binding } from "./binding";
import { graphEpoch, graphMeta } from "./graphSession";
import { bindingOwner, readOwned } from "./owned";
import type { PageKind } from "./types";
import { parserReady } from "./render/parse";
import { NameIndex } from "./render/wasm/lsdoc_wasm";

type Destination = { path: string; title: string; kind: PageKind; day: number | null; diagnostic?: string };
export type NameResolution = ({ kind: "existing"; id: string; others: string[]; destination: Destination | null }
  | { kind: "alias"; owners: string[]; destination: Destination | null }
  | { kind: "absent"; id: string }) & { day: number | null };
export type NameAnswer = NameResolution | { kind: "unknown" };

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

/** What written text opens, from the owner (`NameIndex::resolve_written`); a file's own kind when a file opens. */
export type WrittenAnswer = readonly [identity: string, existing: boolean, path: string, title: string, kind: PageKind, day: number | null];

/** The held claims snapshot's answer to written text; undefined until the snapshot arrives. */
export function resolveWritten(text: string): WrittenAnswer | undefined {
  revision();
  const state = held;
  return state && bindingCurrent(state.binding) ? answerFor(state.index, text) : undefined;
}

function answerFor(index: NameIndex, text: string) {
  return index.resolve_written(text) as WrittenAnswer | undefined;
}

/** After a host miss the held claims may still use yesterday's journal formats.
 * Read one fresh O(graph) snapshot without disturbing the live delta stream. */
export async function readWrittenFromGraphSnapshot(text: string): Promise<WrittenAnswer | undefined> {
  const api = backend();
  if (!api.nameSnapshot) return undefined;
  const binding = captureBinding();
  const wire = await readOwned(bindingOwner(), api.nameSnapshot());
  if (wire.kind === "stale" || !bindingCurrent(binding)) return undefined;
  const index = new NameIndex(BigInt(binding.backendGeneration));
  try {
    if (index.load(wire.value) === APPLIED) return answerFor(index, text);
  } finally { index.free(); }
}

export function createNamedResolution(target: Accessor<{ name: string; pageKind: PageKind } | undefined>) {
  return createMemo(() => {
    const subject = target();
    return subject ? resolveName(subject.name, subject.pageKind) : unknown;
  }, unknown, { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) });
}

