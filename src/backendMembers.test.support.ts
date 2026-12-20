import path from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

let cached: { declared: Set<string>; methods: Set<string>; optional: Set<string> } | undefined;

/** Inspect the resolved `Backend` contract through the TypeScript type checker. */
export function backendMembers() {
  if (cached) return cached;
  const entry = fileURLToPath(new URL("./interface/backend.ts", import.meta.url));
  const root = path.dirname(path.dirname(path.dirname(entry)));
  const configPath = path.join(root, "tsconfig.json");
  const { config } = ts.readConfigFile(configPath, ts.sys.readFile);
  const parsed = ts.parseJsonConfigFileContent(config, ts.sys, root);
  const program = ts.createProgram([entry], { ...parsed.options, noEmit: true, skipLibCheck: true });
  const checker = program.getTypeChecker();
  const sourceFile = program.getSourceFile(entry);
  if (!sourceFile) throw new Error(`Missing Backend definition at ${entry}`);
  const moduleSymbol = checker.getSymbolAtLocation(sourceFile);
  const backendExport = moduleSymbol && checker.getExportsOfModule(moduleSymbol).find((sym) => sym.name === "Backend");
  if (!backendExport) throw new Error("Missing exported Backend type");
  const backendType = checker.getDeclaredTypeOfSymbol(backendExport);
  const declared = new Set<string>();
  const methods = new Set<string>();
  const optional = new Set<string>();
  for (const prop of backendType.getProperties()) {
    declared.add(prop.name);
    if ((prop.flags & ts.SymbolFlags.Optional) !== 0) optional.add(prop.name);
    const propType = checker.getNonNullableType(checker.getTypeOfSymbolAtLocation(prop, sourceFile));
    if (propType.getCallSignatures().length > 0) methods.add(prop.name);
  }
  cached = { declared, methods, optional };
  return cached;
}
