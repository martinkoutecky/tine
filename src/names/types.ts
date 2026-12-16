import type { DayDestination as SelectedDay, Route } from "../routeTypes";
import type { PageKind } from "../types";

declare const intentBrand: unique symbol;
declare const fileBrand: unique symbol;
declare const keyBrand: unique symbol;
declare const admittedBrand: unique symbol;
declare const filterBrand: unique symbol;
declare const commandBrand: unique symbol;

export type IntentBrand = { readonly [intentBrand]: true };
export type FileBrand = { readonly [fileBrand]: true };
export type KeyBrand = { readonly [keyBrand]: true };
export type AdmittedBrand = { readonly [admittedBrand]: true };
export type FilterBrand = { readonly [filterBrand]: true };
export type CommandBrand = { readonly [commandBrand]: true };

/** Folded page identity key produced only by the names owner. */
export type PageKey = string & KeyBrand;

/** Compile-time guard against empty literal file paths; blank widened paths also throw at runtime. */
export type NonEmptyPath<P extends string = string> = P extends "" ? never : P;

export interface NamedPageLocation {
  name: string;
  pageKind: PageKind;
  path?: string;
  day?: never;
  proposed?: never;
}

/** Branded page target constructed only by the names module or the day owner. */
export type BrandedPageTarget = (NamedPageLocation & IntentBrand) | SelectedDay;

/** Selected journal day target passed through from the day owner. */
export type SelectedDayTarget = SelectedDay;

/** Branded exact physical file target. */
export type FileTarget = NamedPageLocation & { path: string } & IntentBrand & FileBrand;

/** Branded written-spelling intent, kept unresolved until host admission or description. */
export type WrittenIntent = {
  readonly origin: "written";
  readonly text: string;
} & IntentBrand;

/** Any intent accepted by `names.describe` / `names.open` / `names.adopt`. */
export type NameIntent = WrittenIntent | (BrandedPageTarget & { block?: string; blockPos?: number[] });

export interface RowInput {
  readonly name: string;
  readonly pageKind: PageKind;
  readonly path?: string;
  readonly block?: string;
  readonly blockPos?: number[];
}

export interface Description {
  readonly name: string;
  readonly kind: PageKind;
  readonly path?: string;
  readonly day?: number | null;
  readonly missing: boolean;
  readonly guide: boolean;
  readonly existing: boolean;
  readonly alias: boolean;
}

export type PathUpdate =
  | { readonly op: "keep" }
  | { readonly op: "clear" }
  | { readonly op: "set"; readonly path: string };

export type RestoredRecord =
  | {
    readonly ok: true;
    readonly target: BrandedPageTarget & { block?: string; blockPos?: number[] };
    readonly pathUpdate: PathUpdate;
  }
  | {
    readonly ok: false;
    readonly reason: string;
  };

export interface AdmittedSlot extends AdmittedBrand {
  readonly name: string;
  readonly kind: PageKind;
  readonly path: string | null;
  readonly day?: number;
  readonly proposed?: boolean;
}

export interface NameRefusal {
  readonly kind: "refused";
  readonly reason: string;
}

export interface FilterAddress extends FilterBrand {
  readonly storageKey: string;
  readonly canonical: (name: string) => string;
  readonly resolveMap: <V>(raw: Readonly<Record<string, V>>) => Record<string, V>;
}

export type CaptureAction = "capture-typed" | "capture-computed" | "capture-legacy-journal";

export type CaptureCommand = ({
  readonly action: CaptureAction;
  readonly name: string;
  readonly pageKind: PageKind;
  readonly followAdmitted: boolean;
}) & CommandBrand;

export interface LoadedSlotLike {
  readonly name: string;
  readonly kind: PageKind;
  readonly id?: string;
  readonly day?: number;
  readonly proposalPath?: string;
}

export type MissingTargetDisposition =
  | { readonly kind: "none" }
  | { readonly kind: "empty"; readonly name: string; readonly pageKind: PageKind }
  | { readonly kind: "retire"; readonly target: BrandedPageTarget };

export type PlacementWhere = "here" | "tab" | "background" | "pane" | "sidebar";

/** Navigation placement port passed into `names.open` so `src/names` never imports `src/navigation`. */
export interface PlacementPort<TResult = void> {
  readonly place: (resolved: NameIntent, where: PlacementWhere) => TResult;
}

export type PageRouteLike = Extract<Route, { kind: "page" }>;
