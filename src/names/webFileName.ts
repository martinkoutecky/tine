/** The readable name of the file an address ends in; one that does not decode stays as written. */
export function webFileName(url: string): string {
  const name = url.slice(url.lastIndexOf("/") + 1);
  try { return decodeURIComponent(name); } catch { return name; }
}
