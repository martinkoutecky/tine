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
    {
      name: "prefs-index-only",
      comment: "src/prefs is entered through src/prefs/index.ts only (tests and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/prefs/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$"] },
      to: { path: "^src/prefs/", pathNot: "^src/prefs/index\\.ts$" },
    },
    {
      name: "navigation-index-only",
      comment: "src/navigation is entered through src/navigation/index.ts only (tests and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/navigation/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$"] },
      to: { path: "^src/navigation/", pathNot: "^src/navigation/index\\.ts$" },
    },
    {
      name: "prefs-leaf",
      comment: "src/prefs imports only src/toasts.ts and src/i18n/ (its tests excepted)",
      severity: "error",
      from: { path: "^src/prefs/", pathNot: "\\.test\\." },
      to: { pathNot: ["^src/prefs/", "^src/toasts\\.ts$", "^src/i18n/"] },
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
