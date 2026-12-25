import settings from "./settingsFile.json";

type Settings = typeof settings;
type Name = keyof Settings;
/** The table writes a graph's own setting `{ "graph": … }`; every other one is the device's. */
type Entry<N extends Name> = Settings[N] extends { graph: infer E } ? E : Settings[N];
type Default<N extends Name> = Entry<N> extends string[] ? string : Entry<N>;
type Parameter<N extends Name> = Settings[N] extends { graph: string[] } ? [graphKey: string & { readonly ofGraph: never } | undefined]
  : Settings[N] extends string[] ? [sub: string] : [];
declare const filePrefBrand: unique symbol;
declare class FilePrefBrand {
  private readonly [filePrefBrand]: true;
}
type FilePref<T> = FilePrefBrand & { readonly key: string; readonly defaultValue: T };

/** Resolve a settings-file key and its absent value. No I/O. Family parameters are stored verbatim; a graph's own
 * family takes the open graph's `graphKey()`, never a path. */
export function filePref<N extends Name>(name: N, ...parameter: Parameter<N>): FilePref<Default<N>> {
  const written = settings[name];
  const entry = typeof written === "object" && "graph" in written ? written.graph : written;
  const pref = Array.isArray(entry)
    ? { key: entry[0] + (parameter[0] ?? "") + entry[1], defaultValue: entry[2] }
    : { key: name, defaultValue: entry };
  return pref as FilePref<Default<N>>;
}

/** One read through the backend's boolean settings transport. Backend rejections propagate. */
export function readFileBool(
  reader: { getAppBool(key: string, fallback: boolean): Promise<boolean> },
  { key, defaultValue }: FilePref<boolean>,
): Promise<boolean> {
  return reader.getAppBool(key, defaultValue);
}

/** One read through the backend's string settings transport. Backend rejections propagate. */
export function readFileString(
  reader: { getAppString(key: string, fallback: string): Promise<string> },
  { key, defaultValue }: FilePref<string>,
): Promise<string> {
  return reader.getAppString(key, defaultValue);
}
