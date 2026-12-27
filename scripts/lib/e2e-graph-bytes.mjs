// What a journey that must not write compares: every file and folder of a whole
// graph, before and after.
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

/** Tine writes this file once, when it opens a graph that has none. It is the one
 * new file a journey that writes nothing may find. */
const GRAPH_ID_FILE = "logseq/tine-graph-id";

/** Graph-relative path → SHA-256 of the file's bytes; a folder is `path/`. */
export function graphBytes(graph) {
  const found = new Map();
  const walk = (dir, prefix) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const name = prefix + entry.name, full = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        found.set(`${name}/`, "directory");
        walk(full, `${name}/`);
      } else found.set(name, crypto.createHash("sha256").update(fs.readFileSync(full)).digest("hex"));
    }
  };
  walk(graph, "");
  return found;
}

/** What differs between two `graphBytes`. A graph id that was there before is a
 * file like any other: changing or removing it is reported. */
export function graphChanges(before, after) {
  return {
    changed: [...before.keys()].filter(name => after.has(name) && before.get(name) !== after.get(name)),
    added: [...after.keys()].filter(name => !before.has(name) && name !== GRAPH_ID_FILE),
    removed: [...before.keys()].filter(name => !after.has(name)),
  };
}

/** Throw, naming the files, unless the graph is as it was in `before`. */
export function assertGraphUnchanged(before, graph, what) {
  const changes = graphChanges(before, graphBytes(graph));
  if (Object.values(changes).some(names => names.length)) {
    throw new Error(`${what}: graph files changed on disk: ${JSON.stringify(changes)}`);
  }
}
