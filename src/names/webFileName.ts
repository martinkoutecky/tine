/** The readable name of the file an address ends in; one that does not decode stays as written. */
export function webFileName(url: string): string {
  let path = url;
  try { path = new URL(url, "file:///").pathname; } catch { /* not an address: a path as written */ }
  const name = path.slice(path.lastIndexOf("/") + 1);
  try { return decodeURIComponent(name); } catch { return name; }
}
