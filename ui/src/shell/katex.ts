// The library that typesets formulas: KaTeX, as Logseq uses, with its chemistry (`\ce{…}`), its style sheet and its letters.
// All of it is part of the app, in a piece of its own that is read when the first formula is seen, so a start costs nothing.
import katex from "katex";
import "katex/contrib/mhchem";
import "katex/dist/katex.min.css";

export default katex;
