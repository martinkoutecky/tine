import { readFileSync } from "node:fs";
import ts from "typescript";
import { NativePassThrough } from "./ipc.gen";

/** The generated native surface plus the window's explicit additions and overrides. */
export function backendMembers() {
  const file = ts.createSourceFile("backendInterface.ts", readFileSync(new URL("./backendInterface.ts", import.meta.url), "utf8"), ts.ScriptTarget.Latest, true);
  const explicit = file.statements.find((item): item is ts.InterfaceDeclaration =>
    ts.isInterfaceDeclaration(item) && item.name.text === "WindowMethods");
  if (!explicit) throw new Error("Missing the explicit Backend declarations");
  const methods = new Set(Object.getOwnPropertyNames(NativePassThrough.prototype).filter(name => name !== "constructor"));
  const declared = new Set(methods);
  const optional = new Set<string>();
  for (const member of explicit.members) {
    if (!member.name) continue;
    const name = member.name.getText(file);
    declared.add(name);
    if (ts.isMethodSignature(member)) methods.add(name);
    if (member.questionToken) optional.add(name);
  }
  return { declared, methods, optional };
}
