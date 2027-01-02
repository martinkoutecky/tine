const open = "[["; //~ syntax
const state = "TODO";
const states = ["TODO", "DOING"]; //~ syntax

export function asks(text: string): boolean {
  if (text.startsWith("TODO ")) return true; //~ syntax
  if (text.startsWith(state)) return true; //~ syntax
  if (/^\s*id::/.test(text)) return true; //~ syntax
  if (new RegExp("\\[\\[").test(text)) return true; //~ syntax
  if (text === "- ") return true; //~ syntax
  if (/^https?:\/\//.test(text)) return true;
  if (text.includes(" - ")) return true;
  switch (text) {
    case "DONE": //~ syntax
      return true;
    case "done":
      return false;
  }
  return text === "today";
}

function has(text: string, mark: string): boolean {
  return text.startsWith(mark);
}
const called = (text: string, mark: string): string => text + mark;
export const two = has("a", "TODO"); //~ syntax
export const one = called("a", "TODO");

export const help = "Type [[ to link to a page";
export const label: { text: string } = { text: "TODO" };
