export { decodeFormulaExpr } from "../../text";
import { parseFormula } from "./parser";

/** The spelling of a formula's property key. Stored formulas are read by this alone. */
export function formulaNameValid(name: string): boolean {
  return /^[a-z0-9-]+$/.test(name);
}

/** A name a new formula may take: the key spelling, and `formula.<name>` must read as that formula. */
export function newFormulaNameValid(name: string): boolean {
  const parsed = parseFormula(`formula.${name}`);
  return formulaNameValid(name) && parsed.ok && parsed.ast.kind === "formulaRef" && parsed.ast.name === name;
}

function encodeParenArmor(src: string): string {
  let out = "";
  for (let i = 0; i < src.length; i += 1) {
    const ch = src[i];
    out += ch;
    if (ch !== "(") continue;
    let j = i + 1;
    while (src[j] === " ") j += 1;
    if (src[j] === "(") out += " ";
  }
  return out;
}

function encodeHashArmor(src: string): string {
  let out = "";
  let quote: "'" | "\"" | null = null;
  let escaped = false;

  for (let i = 0; i < src.length; i += 1) {
    const ch = src[i];
    if (!quote) {
      out += ch;
      if (ch === "'" || ch === "\"") quote = ch;
      continue;
    }

    out += ch === "#" ? "\\#" : ch;
    if (escaped) escaped = false;
    else if (ch === "\\") escaped = true;
    else if (ch === quote) quote = null;
  }

  return out;
}

export function encodeFormulaExpr(expr: string): string {
  // `( (` is the serialized block-ref armor for a raw `((`. A user's real
  // spaces between opening parens are escaped by adding one extra space; decode
  // subtracts exactly one only when another `(` follows.
  return encodeHashArmor(encodeParenArmor(expr));
}
