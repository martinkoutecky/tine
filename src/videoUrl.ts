import { VIDEO } from "./interface/wasm/lsdoc_wasm_bytes";

const INSERT_RE = new RegExp(VIDEO.insert);
const FRAMES = VIDEO.frames.map(([kind, prefix, id, flags, before, after]) => ({
  kind, url: new RegExp(`${prefix}(${id})`, flags), bare: new RegExp(`^${id}$`), before, after,
}));

export const videoInsertion = (raw: string): string | null => (raw && INSERT_RE.test(raw) ? `{{video ${raw}}}` : null);

export function videoFrame({ name, arg }: { name: string; arg: string }, admit: (url: string) => unknown) {
  const admitted = admit(arg);
  for (const f of FRAMES) {
    const id = admitted ? f.url.exec(arg)?.[1] : f.kind === name && f.bare.test(arg) ? arg : null;
    if (id) return { kind: f.kind, src: `${f.before}${id}${f.after}` };
  }
  return null;
}
