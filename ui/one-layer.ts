// All sheets of Tine's own lie in one layer, so a sheet in none, as the user's own (shell/own-styles.ts), has the last word, however
// its selectors are made (chapter 17). Among themselves they are as strong as before. CodeMirror's come as a text while the program runs; those
// that the shell makes itself say their layer where they are made.
import type { Plugin } from "vite";

const LAYER = "tine";
const CODEMIRRORS = "this.styleTag.textContent = text";

export const oneLayer: Plugin = {
  name: "one-layer",
  enforce: "post",
  transform(code, id) {
    if (!/style-mod\/src\/style-mod\.js$/.test(id)) return null;
    if (code.split(CODEMIRRORS).length !== 2) throw new Error("one-layer: style-mod has changed");
    return code.replace(CODEMIRRORS, `this.styleTag.textContent = "@layer ${LAYER}{" + text + "}"`);
  },
  generateBundle(_, bundle) {
    for (const file of Object.values(bundle)) {
      if (file.type !== "asset" || !file.fileName.endsWith(".css")) continue;
      const css = String(typeof file.source === "string" ? file.source : new TextDecoder().decode(file.source)).replace(/^@charset "[^"]*";/i, "");
      const whole: string[] = []; // what holds for the whole page has no place in a layer
      const layered = css.replace(/@property[^{]*\{[^}]*\}/g, (one) => (whole.push(one), ""));
      if (/@import/.test(css)) throw new Error(`one-layer: ${file.fileName} takes in another sheet`); // which a layer may not
      file.source = `${whole.join("")}@layer ${LAYER}{${layered}}`;
    }
  },
};
