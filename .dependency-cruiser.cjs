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
      name: "actions-index-only",
      comment: "src/actions is entered through src/actions/index.ts only (tests and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/actions/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$"] },
      to: { path: "^src/actions/", pathNot: "^src/actions/index\\.ts$" },
    },
    {
      name: "document-below-actions",
      comment: "src/document never imports src/actions (its tests excepted): the selection reads the document, not the reverse",
      severity: "error",
      from: { path: "^src/document/", pathNot: "\\.test\\." },
      to: { path: "^src/actions/" },
    },
    {
      name: "editor-engine-index-only",
      comment: "src/editor's engine (Cm6BlockEditor, EditorGate, cm6*) is entered through src/editor/index.ts only (tests, test setup and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/editor/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/editor/(Cm6BlockEditor|EditorGate|cm6[A-Z][^/]*)\\.tsx?$", pathNot: "\\.test\\." },
    },
    {
      name: "query-index-only",
      comment: "src/query is entered through src/query/index.ts only (tests, test setup and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/query/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/query/", pathNot: "^src/query/index\\.ts$" },
    },
    {
      name: "text-index-only",
      comment: "src/text is entered through src/text/index.ts only (tests, test setup and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/text/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/text/", pathNot: "^src/text/index\\.ts$" },
    },
    {
      name: "render-index-only",
      comment: "The block outline renderer is entered through src/render/index.ts",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/render/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/render/(?:AnnotationBody|BeginQueryView|Block(?:Bullet|List|RefCountBadge|References|View)|body|DeferredStandaloneMacro|EmbedMacro|inline|OpeningText|PageEmbedHeader|PagePropertyValue|PeekPopup|PropertyKey|RefBlocks|Rendered|StickyAncestor|block/rowChrome)\\.tsx$" },
    },
    {
      name: "render-export-index-only",
      comment: "src/render/export is entered through src/render/export/index.ts only (tests, test setup and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/render/export/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/render/export/", pathNot: "^src/render/export/index\\.ts$" },
    },
    {
      name: "document-below-editor",
      comment: "src/document never imports src/editor (its tests excepted): the editor reads the document, not the reverse",
      severity: "error",
      from: { path: "^src/document/", pathNot: "\\.test\\." },
      to: { path: "^src/editor/" },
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
