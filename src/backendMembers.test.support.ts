import { readFileSync } from "node:fs";
import ts from "typescript";

/** The generated native surface plus the window's explicit additions and overrides. */
export function backendMembers() {
  const file = ts.createSourceFile("backendInterface.ts", readFileSync(new URL("./backendInterface.ts", import.meta.url), "utf8"), ts.ScriptTarget.Latest, true);
  const explicit = file.statements.find((item): item is ts.InterfaceDeclaration =>
    ts.isInterfaceDeclaration(item) && item.name.text === "WindowMethods");
  if (!explicit) throw new Error("Missing the explicit Backend declarations");
  const generated = ts.createSourceFile("ipc.gen.ts", readFileSync(new URL("./ipc.gen.ts", import.meta.url), "utf8"), ts.ScriptTarget.Latest, true);
  const native = generated.statements.find((item): item is ts.ClassDeclaration =>
    ts.isClassDeclaration(item) && item.name?.text === "NativePassThrough");
  if (!native) throw new Error("Missing the generated native Backend");
  const methods = new Set(native.members.filter((member) => ts.isMethodDeclaration(member)
    && !ts.getModifiers(member)?.some(({ kind }) => kind === ts.SyntaxKind.ProtectedKeyword || kind === ts.SyntaxKind.PrivateKeyword))
    .map((member) => member.name!.getText(generated)));
  const declared = new Set(methods);
  const optional = new Set<string>();
  for (const member of explicit.members) {
    if (!member.name) continue;
    const name = member.name.getText(file);
    declared.add(name);
    if (ts.isMethodSignature(member) || (ts.isPropertySignature(member) && member.type && ts.isFunctionTypeNode(member.type))) methods.add(name);
    if (member.questionToken) optional.add(name);
  }
  return { declared, methods, optional };
}
