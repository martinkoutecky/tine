import { searchFold } from "./searchFold";

/** Typed text and a list's names as search compares them. Keep one per list: it folds each name once per accent setting. */
export function nameFolds() {
  let folded = new Map<string, string>(), foldedWith: boolean | undefined, asked = ["", ""];
  return (typed: string, removeAccents: boolean) => {
    if (removeAccents !== foldedWith) [folded, foldedWith, asked] = [new Map(), removeAccents, ["", ""]];
    if (typed !== asked[0]) asked = [typed, searchFold(typed, removeAccents)]; // once, however many names it meets
    const names = folded;
    const fold = (name: string): string => names.get(name) ?? names.set(name, searchFold(name, removeAccents)).get(name)!;
    return [asked[1], fold] as const;
  };
}
