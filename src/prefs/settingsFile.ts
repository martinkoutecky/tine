import settings from "./settingsFile.json";

type Settings = typeof settings;
type Name = keyof Settings;
type Default<N extends Name> = Settings[N] extends string[] ? string : Settings[N];
type Parameter<N extends Name> = Settings[N] extends string[] ? [sub: string] : [];
declare const filePrefBrand: unique symbol;
declare class FilePrefBrand {
  private readonly [filePrefBrand]: true;
}
type FilePref<T> = FilePrefBrand & { readonly key: string; readonly defaultValue: T };

/** Resolve a settings-file key and its absent value. No I/O. Family parameters are stored verbatim. */
export function filePref<N extends Name>(name: N, ...parameter: Parameter<N>): FilePref<Default<N>> {
  const entry = settings[name];
  const pref = Array.isArray(entry)
    ? { key: entry[0] + parameter[0] + entry[1], defaultValue: entry[2] }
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
