const featureEntries = {
  comments: {
    quote: ["(?:document/commentThreads|text/commentProperties|render/export/export(?:Markup|Projection))\\.ts", "comments\\.ts"],
    "margin-pref": ["document/commentOrder\\.ts", "commentMarginPref\\.ts"],
    "router-margin": ["navigation/router\\.ts", "commentMargin\\.ts"],
  },
  references: {
    "section-state": ["document/workingSet\\.ts", "referenceSectionState\\.ts"],
    "namespace-tree": ["components/Sidebar\\.tsx", "view/Namespace\\.tsx"],
  },
  pdf: {
    "graph-ownership": ["graph\\.ts", "pdfOwnership\\.ts"],
    panes: ["navigation/panes\\.ts", "(?:externalPdfSource|pdfNavigation)\\.ts"],
    router: ["navigation/router\\.ts", "pdfNavigation\\.ts"],
  },
  plugins: {
    grammar: ["packageIdentity\\.ts", "grammar\\.mjs"],
  },
};

/**
 * Module boundaries of the window code, checked by `npm run check:window`.
 * Every form of import counts: static imports and re-exports, type-only imports, `import()` and
 * `typeof import()`.
 */
module.exports = {
  forbidden: [
    {
      name: "document-index-only",
      comment: "src/document is entered through src/document/index.ts only (clipboardSlot is locked to copyBlockOutline's module; tests and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/document/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$"] },
      to: { path: "^src/document/", pathNot: "^src/document/(?:index|clipboardSlot)\\.ts$" },
    },
    {
      name: "document-clipboard-slot-only",
      comment: "publishClipboardPayload and rollbackClipboardPayload stay off document/index.ts so only copyBlockOutline can create a cut grant",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/document/", "^src/actions/clipboard\\.ts$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$"] },
      to: { path: "^src/document/clipboardSlot\\.ts$" },
    },
    {
      name: "prefs-entry-only",
      comment: "src/prefs is entered through index, state, themes, settingsForm, cssEditor, smoothScroll or WindowOverlays views only (tests, test setup and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/prefs/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/prefs/", pathNot: "^src/prefs/(?:(?:index|state|themes|settingsForm|cssEditor|smoothScroll)\\.ts|view/(?:Settings|CssEditor)\\.tsx)$" },
    },
    {
      name: "prefs-settings-overlays-only",
      comment: "Settings (lazy chunk) and CssEditor (app overlay) are mounted only by WindowOverlays",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/prefs/", "^src/components/WindowOverlays\\.tsx$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/prefs/view/(?:Settings|CssEditor)\\.tsx$" },
    },
    {
      name: "prefs-css-editor-only",
      comment: "src/prefs/cssEditor.ts imports graph/ui and stays out of prefs/themes so Quick Capture does not load graph state",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/prefs/", "^src/(?:App|graph|actions/keybindings)\\.tsx?$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/prefs/cssEditor\\.ts$" },
    },
    {
      name: "prefs-smooth-scroll-only",
      comment: "src/prefs/smoothScroll.ts pulls lenis and stays out of prefs/state so Quick Capture does not load it",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/prefs/", "^src/App\\.tsx$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/prefs/smoothScroll\\.ts$" },
    },
    {
      name: "navigation-index-only",
      comment: "src/navigation is entered through src/navigation/index.ts or src/navigation/views.ts only (tests and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/navigation/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$"] },
      to: { path: "^src/navigation/", pathNot: "^src/navigation/(?:index|views)\\.ts$" },
    },
    {
      name: "actions-index-only",
      comment: "Enter actions through index, views, focusedSurface, focusFullscreen, blockLinkCopy, or a locked narrow entry (tests and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/actions/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$"] },
      to: { path: "^src/actions/", pathNot: "^src/actions/(?:index|views|focusedSurface|focusFullscreen|blockLinkCopy|carry|clipboardImage|keybindings|shortcutKey|transientLayers)\\.ts$" },
    },
    {
      name: "actions-shortcut-key-only",
      comment: "Only navigation/navProtocol and capture enter the zero-import shortcutKey leaf directly so graph/navigation and Capture do not pull actions/index for imeOwnsKey",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/actions/", "^src/(?:navigation/navProtocol\\.ts|capture\\.tsx)$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/actions/shortcutKey\\.ts$" },
    },
    {
      name: "actions-transient-layers-only",
      comment: "Only mobileDrawers, GraphNamePrompt and LinkSchemePrompt enter transientLayers directly to keep ui -> mobileDrawers cycle-free and standalone prompts/Capture off actions/index",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/actions/", "^src/(?:mobileDrawers\\.ts|components/(?:GraphNamePrompt|LinkSchemePrompt)\\.tsx)$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/actions/transientLayers\\.ts$" },
    },
    {
      name: "actions-carry-only",
      comment: "Only Page enters carry directly outside actions so Page tests do not pull keybindings",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/actions/", "^src/components/Page\\.tsx$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/actions/carry\\.ts$" },
    },
    {
      name: "actions-clipboard-image-only",
      comment: "Only backend, copyImage and editorAssets enter the pure PNG/size clipboardImage leaf without pulling actions/index",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/actions/", "^src/(?:backend|copyImage|editor/editorAssets)\\.ts$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/actions/clipboardImage\\.ts$" },
    },
    {
      name: "actions-keybindings-only",
      comment: "Only App, capture, Settings and QuickSwitcher enter keybindings directly so actions/index stays below navigation and features",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/actions/", "^src/(?:App|capture|prefs/view/Settings|references/view/QuickSwitcher)\\.tsx$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/actions/keybindings\\.ts$" },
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
      comment: "src/editor's engine and mobile toolbar are entered through src/editor/index.ts only (tests, test setup and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/editor/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/editor/(Cm6BlockEditor|EditorGate|MobileKeyboardToolbar|cm6[A-Z][^/]*)\\.tsx?$", pathNot: "\\.test\\." },
    },
    {
      name: "editor-classic-only",
      comment: "ClassicBlockEditor stays out of src/editor/index.ts so Quick Capture and Settings do not load sheet/navigation through src/editor/index.ts; only BlockView and sheet editors mount Editor",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/editor/", "^src/render/BlockView\\.tsx$", "^src/sheet/Sheet(?:Board|Grid|Table)\\.tsx$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/editor/ClassicBlockEditor\\.tsx$" },
    },
    {
      name: "editor-formula-overlays-only",
      comment: "FormulaEditor stays out of src/editor/index.ts so Quick Capture does not load sheet/navigation; only WindowOverlays mounts it",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/editor/", "^src/components/WindowOverlays\\.tsx$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/editor/FormulaEditor\\.tsx$" },
    },
    {
      name: "query-entry-only",
      comment: "src/query exposes its model, result-identity, UI, render and settings entry points (tests, test setup and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/query/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/query/", pathNot: "^src/query/((index|ui|queryResultIdentity)\\.ts|(BeginQuery|QueryMacro|QueryExportLimitSetting)\\.tsx)$" },
    },
    {
      name: "sheet-index-only",
      comment: "Use the sheet index. The document, query and pane imports below stay direct to preserve initialization order.",
      severity: "error",
      from: { path: "^src/", pathNot: [
        "^src/sheet/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\.",
        "^src/document/(history|model|workingSet)\\.ts$", "^src/query/(queryDisplayDraft|queryViewProperties)\\.ts$",
        "^src/navigation/panes\\.ts$",
      ] },
      to: { path: "^src/sheet/", pathNot: "^src/sheet/index\\.ts$" },
    },
    {
      name: "sheet-document-config-only",
      severity: "error",
      from: { path: "^src/document/model\\.ts$" },
      to: { path: "^src/sheet/", pathNot: "^src/sheet/config\\.ts$" },
    },
    {
      name: "sheet-document-matrix-only",
      severity: "error",
      from: { path: "^src/document/(history|workingSet)\\.ts$" },
      to: { path: "^src/sheet/", pathNot: "^src/sheet/matrix\\.ts$" },
    },
    {
      name: "sheet-query-aggregate-only",
      severity: "error",
      from: { path: "^src/query/queryViewProperties\\.ts$" },
      to: { path: "^src/sheet/", pathNot: "^src/sheet/aggregate\\.ts$" },
    },
    {
      name: "sheet-query-draft-codecs-only",
      severity: "error",
      from: { path: "^src/query/queryDisplayDraft\\.ts$" },
      to: { path: "^src/sheet/", pathNot: "^src/sheet/(aggregate|tablePresentation)\\.ts$" },
    },
    {
      name: "sheet-panes-selection-only",
      severity: "error",
      from: { path: "^src/navigation/panes\\.ts$" },
      to: { path: "^src/sheet/", pathNot: "^src/sheet/selection\\.ts$" },
    },
    ...Object.entries(featureEntries).flatMap(([folder, direct]) => [
      {
        name: `${folder}-index-only`,
        severity: "error",
        from: { path: "^src/", pathNot: [
          `^src/${folder}/`, "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\.",
          ...Object.values(direct).map(([source]) => `^src/${source}$`),
        ] },
        to: { path: `^src/${folder}/`, pathNot: `^src/${folder}/(?:index|settingsViews)\\.ts$` },
      },
      // The second entry holds views only Settings shows, so they stay in its lazy chunk.
      {
        name: `${folder}-settings-views-only`,
        severity: "error",
        from: { path: "^src/", pathNot: [`^src/${folder}/`, "^src/prefs/view/Settings\\.tsx$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
        to: { path: `^src/${folder}/settingsViews\\.ts$` },
      },
      // Lower-level callers keep their existing dependency without loading feature views.
      ...Object.entries(direct).map(([name, [source, target]]) => ({
        name: `${folder}-${name}-only`,
        severity: "error",
        from: { path: `^src/${source}$` },
        to: { path: `^src/${folder}/`, pathNot: `^src/${folder}/${target}$` },
      })),
    ]),
    {
      name: "names-index-only",
      comment: "src/names is entered through src/names/index.ts only (tests, test setup and mocks excepted)",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/names/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/names/", pathNot: "^src/names/index\\.ts$" },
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
      comment: "The block outline renderer enters through src/render/index.ts",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/render/", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/render/(?:AnnotationBody|outlineWindowModel|MeasuredContentWindow|Block(?:Bullet|List|RefCountBadge|References|View)|body|DeferredStandaloneMacro|EmbedMacro|inline|OpeningText|PageEmbedHeader|PagePropertyValue|PeekPopup|PropertyKey|RefBlocks|Rendered|StickyAncestor|block/rowChrome)\\.tsx?$" },
    },
    {
      name: "render-popover-fit-only",
      severity: "error",
      from: { path: "^src/", pathNot: ["^src/render/", "^src/query/(?:QueryBuilderView|querySheetParts)\\.tsx$", "\\.test\\.", "\\.d\\.ts$", "/mock\\.ts$", "^src/tests/", "^src/testSetup\\."] },
      to: { path: "^src/render/popoverFit\\.ts$" },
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
      comment: "src/prefs/{index,settingsFile}.ts stay a strict leaf (only toasts and i18n) so backend/publishedBackend can import them without cycles",
      severity: "error",
      from: { path: "^src/prefs/(?:index|settingsFile)\\.ts$" },
      to: { pathNot: ["^src/prefs/(?:index|settingsFile)\\.(?:ts|json)$", "^src/toasts\\.ts$", "^src/i18n/"] },
    },
    {
      name: "prefs-controllers-clean",
      comment: "Non-view modules in src/prefs/ never import other window units (document, editor, actions, navigation, render, features)",
      severity: "error",
      from: { path: "^src/prefs/", pathNot: ["^src/prefs/view/", "\\.test\\."] },
      to: { path: "^src/(?:document|editor|actions|navigation|render|sheet|query|plugins|comments|pdf|references)/|^src/editorController\\.ts$" },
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
