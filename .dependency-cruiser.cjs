/**
 * Module boundaries of the window code, checked by `npm run check:window`.
 * Every form of import counts: static imports and re-exports, type-only imports, `import()` and
 * `typeof import()`.
 */
module.exports = {
  forbidden: [
    {
      name: "document-index-only",
      comment: "src/document is entered through src/document/index.ts only (tests and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/document/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$"] },
      to: { path: "^src/document/", pathNot: "^src/document/index\\.ts$" },
    },
  ],
  options: {
    tsConfig: { fileName: "tsconfig.json" },
    tsPreCompilationDeps: true,
    exclude: { path: "^node_modules/" },
    doNotFollow: { path: "^node_modules/" },
    enhancedResolveOptions: { extensions: [".ts", ".tsx", ".js", ".jsx", ".mjs"] },
  },
};
