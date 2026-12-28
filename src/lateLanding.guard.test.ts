import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";
import { backendMembers } from "./backendMembers.test.support";

function productionSources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(dir, entry.name);
    return entry.isDirectory() ? productionSources(file) : /\.tsx?$/.test(file) && !/\.test(?:\.support)?\.tsx?$/.test(file) ? [file] : [];
  });
}

// Named rule exemptions are pinned to exact backend method counts below.
const EXEMPT: Record<string, string> = {
  "src/quickCaptureReceiver.ts#unsavedCaptures": "asks this app, not a graph, whether the Quick Capture window runs; the answer is used by the close that asked; src/captureAtClose.test.tsx",
  "src/keptText.ts#step": "a typed text is written and removed for the graph it was typed in, whatever is open by then; the text's own record takes the answer and names its graph; src/keptText.test.ts",
  "src/keptText.ts#loadKeptTexts": "texts of no graph and of the asked graph; the answer is dropped when another graph is open, and a failure is named in the list; src/keptText.test.ts",
  "src/editor/editorAssets.ts#editorAssets.capturePhotoCmd": "asset editor token checks binding before insertion; an import failure is always reported",
  "src/editor/editorAssets.ts#editorAssets.voiceMemoToggle": "native recorder must be cancelled from a stale start result; the recording landing taken before the start guards insertion",
  "src/editor/editorAssets.ts#editorAssets.finishVoiceMemo": "the captured file is imported into the graph the recording began in; a stop or import failure is always reported",
  "src/debug.ts#startRecorder": "one-time device debug probe has no graph or route landing",
  "src/graph.ts#loadGraphPath": "the graph transition changes its own binding; its transition lock owns publication; the open-waiting subscription lives only inside its try/finally around loadGraph; moveGraph is the same transition under a new folder",
  "src/plugins/manager.ts#uninstall": "device-local plugin removal completes in the process-wide manager across graph navigation",
  "src/plugins/registry.ts#loadVerifiedCachedRegistry": "device-local verified registry cache load has no graph or route landing",
  "src/backgroundFlush.ts#installBackgroundFlush.flush": "close coordinator owns and reports flush outcome",
  "src/actions/clipboard.ts#copyBlockOutline": "clipboard slot generation owns rollback of a failed native write",
  "src/components/primitives.ts#openExternal": "external link has no in-app result landing",
  "src/debug.ts#dbg": "best-effort process log has no UI landing",
  "src/prefs/linkDefault.ts#initLinkDefault": "migration write reports failure independently of the current policy request",
  "src/prefs/launcherRanking.ts#initLauncherRankingSetting": "preference revision gates the device-local signal",
  "src/prefs/mediaEditorSettings.ts#initMediaEditorSettings": "preference revision gates the device-local signal",
  "src/plugins/manager.ts#loadSettings": "process-wide plugin settings have no graph owner",
  "src/plugins/manager.ts#storeSettings": "process-wide plugin settings queue owns writes",
  "src/plugins/registry.ts#loadSafetyReport": "process-wide safety cache owns its publication",
  "src/prefs/spellcheckSettings.ts#apply": "device spellcheck operation reports its own failure",
  "src/i18n/preference.ts#activate": "native shell relabel has no UI landing; only the latest language operation reports; failure logs fixed text",
  "src/i18n/preference.ts#setUiLanguage": "durable device-local write; a failure toasts and, if still the latest operation, re-reads the settings file",
  "src/prefs/themes/manager.ts#persist": "process-wide theme setting write reports failure",
  "src/prefs/themes/manager.ts#initThemePackages": "process-wide theme setting read has no graph owner",
  "src/prefs/systemBars.ts#update": "device system-bar effect has no asynchronous UI landing",
  "src/prefs/systemBars.ts#syncSystemBarAppearance": "device platform detection starts an app-lifetime appearance observer",
  "src/update.ts#openReleases": "external link has no in-app result landing",
  "src/prefs/tray.ts#persistTrayPreference": "device-local tray preference write then apply; writePreference owns rollback of a failed write and a failed apply toasts itself",
  "src/document/host/wiring.ts#hostPort.open": "the page-host client owns every reply: it drops one whose session is not current (client.ts session checks); host/client.test.ts",
  "src/document/host/wiring.ts#hostPort.submit": "the page-host client owns every reply: it drops one whose session is not current (client.ts session checks); host/client.test.ts",
  "src/document/host/wiring.ts#hostPort.move": "the page-host client owns every reply: it drops one whose session is not current (client.ts session checks); host/client.test.ts",
  "src/document/host/wiring.ts#hostPort.discard": "the page-host client owns every reply: it drops one whose session is not current (client.ts session checks); host/client.test.ts",
  "src/document/host/wiring.ts#hostPort.close": "the page-host client owns every reply: it drops one whose session is not current (client.ts session checks); host/client.test.ts",
  "src/document/host/wiring.ts#hostPort.shown": "it has no reply: the host drops one whose session is not current (binding_source.rs shown)",
  "src/document/host/wiring.ts#hostPort.saveNow": "the page-host client owns every reply: it drops one whose session is not current (client.ts session checks); host/client.test.ts",
  "src/document/host/wiring.ts#hostPort.waitPublished": "the page-host client owns every reply: it drops one whose session is not current (client.ts session checks); host/client.test.ts",
  "src/document/host/wiring.ts#hostPort.owed": "the page-host client owns every reply: it drops one whose session is not current (client.ts session checks); host/client.test.ts",
  "src/document/host/wiring.ts#hostPort.unsaved": "the page-host client owns every reply: it drops one whose session is not current (client.ts session checks); unsavedRecovery.test.tsx",
  "src/document/host/wiring.ts#applyLiveResolution": "the review ticket owns the read-only merge: submitReviewed drops it when the session, page instance, edit or version moved; host/client.test.ts",
  "src/gpu.ts#warnIfSoftwareRendering": "one-time device-wide best-effort probe has no graph or view owner",
  "src/quickShareGate.ts#primeQuickShareGate": "the quick share gate is a backend constant; one session-wide read has no graph or view owner",
  "src/plugins/manager.ts#install": "process-wide install writes and applies its returned record independent of graph navigation; plugins/manager.test.ts",
  "src/plugins/registry.ts#verifiedIndex": "pure process-wide signature check; callers own any UI publication; plugins/registry.test.ts",
};
// Exact backend methods and occurrence counts inside each exempt function.
// A new call to the same method or any new method must fail the guard.
const EXEMPT_CALLS: Record<string, string[]> = {
  "src/quickCaptureReceiver.ts#unsavedCaptures": ["captureAnswers"],
  "src/keptText.ts#step": ["keepText", "dropKeptText"],
  "src/keptText.ts#loadKeptTexts": ["keptTexts", "keptTexts"],
  "src/editor/editorAssets.ts#editorAssets.capturePhotoCmd": ["capturePhoto"],
  "src/editor/editorAssets.ts#editorAssets.voiceMemoToggle": ["startRecording"],
  "src/editor/editorAssets.ts#editorAssets.finishVoiceMemo": ["stopRecording"],
  "src/debug.ts#startRecorder": ["debugInfo"],
  "src/graph.ts#loadGraphPath": ["loadGraph", "moveGraph", "onGraphOpenWaiting", "onGraphOpenOwnerWaiting"],
  "src/plugins/manager.ts#uninstall": ["uninstallPlugin", "setAppString"],
  "src/plugins/registry.ts#loadVerifiedCachedRegistry": ["loadPluginRegistryCache"],
  "src/backgroundFlush.ts#installBackgroundFlush.flush": ["flushAll", "flushAll"],
  "src/actions/clipboard.ts#copyBlockOutline": ["writeRich"],
  "src/components/primitives.ts#openExternal": ["openExternal"],
  "src/debug.ts#dbg": ["debugLog"],
  "src/prefs/linkDefault.ts#initLinkDefault": ["setAppString"],
  "src/prefs/launcherRanking.ts#initLauncherRankingSetting": ["getAppBool"],
  "src/prefs/mediaEditorSettings.ts#initMediaEditorSettings": ["getAppString", "getAppString"],
  "src/plugins/manager.ts#loadSettings": ["getAppString"],
  "src/plugins/manager.ts#storeSettings": ["setAppString", "setAppString"],
  "src/plugins/registry.ts#loadSafetyReport": ["setAppString", "getAppString"],
  "src/prefs/spellcheckSettings.ts#apply": ["applySpellcheck"],
  "src/i18n/preference.ts#activate": ["setUiLocale"],
  "src/i18n/preference.ts#setUiLanguage": ["setAppString"],
  "src/prefs/themes/manager.ts#persist": ["setAppString"],
  "src/prefs/themes/manager.ts#initThemePackages": ["getAppString"],
  "src/prefs/systemBars.ts#update": ["setSystemBarAppearance"],
  "src/prefs/systemBars.ts#syncSystemBarAppearance": ["appPlatform", "appPlatform"],
  "src/update.ts#openReleases": ["openExternal"],
  "src/prefs/tray.ts#persistTrayPreference": ["setAppBool", "trayApply"],
  "src/document/host/wiring.ts#hostPort.open": ["pageOpen"],
  "src/document/host/wiring.ts#hostPort.submit": ["pageSubmit"],
  "src/document/host/wiring.ts#hostPort.move": ["pageMove"],
  "src/document/host/wiring.ts#hostPort.discard": ["pageDiscard"],
  "src/document/host/wiring.ts#hostPort.close": ["pageClose"],
  "src/document/host/wiring.ts#hostPort.shown": ["pageShown"],
  "src/document/host/wiring.ts#hostPort.saveNow": ["pageSaveNow"],
  "src/document/host/wiring.ts#hostPort.waitPublished": ["pageWait"],
  "src/document/host/wiring.ts#hostPort.owed": ["pageOwed", "pageOwed"], // .then and .catch
  "src/document/host/wiring.ts#hostPort.unsaved": ["pageUnsaved", "pageUnsaved"], // .then and .catch
  "src/document/host/wiring.ts#applyLiveResolution": ["mergeLiveConflict"],
  "src/gpu.ts#warnIfSoftwareRendering": ["gpuEnv"],
  "src/quickShareGate.ts#primeQuickShareGate": ["quickShareList", "quickShareList"],
  "src/plugins/manager.ts#install": ["installPlugin"],
  "src/plugins/registry.ts#verifiedIndex": ["verifyPluginRegistry"],
};
// `focusedSurfaceOwner` (src/navigation/focusedSurface.ts) is an owner constructor too: it
// composes graphOwner with the focused router, tab, intent and route. The test
// below pins that it really does start from graphOwner. `bindingOwner` is the
// write-side owner (graph binding without the display epoch, R4) from src/owned.ts.
const OWNERS = new Set(["graphOwner", "bindingOwner", "ownedWhen", "latestOwner", "revisionOwner", "focusedSurfaceOwner"]);
// `withFileConsent` (src/render/fileConsent.ts, tine#985) takes its owner first and
// lands each of its two calls and its prompt through readOwned.
const BOUNDARIES = new Set(["readOwned", "admitRead", "readOwnedResource", "writeOwned", "serializeOwned", "serializeDurable", "withFileConsent"]);
const PREF_READERS = new Map([["readFileBool", "getAppBool"], ["readFileString", "getAppString"]]);
// Durable backend operations are classified by interface verb, including names
// such as rename and paste that a write-prefix expression cannot recognize.
const DURABLE_BACKEND_METHODS = new Set([
  "keepText", "dropKeptText", "remindOfKeptElsewhere",
  "gitCloneGraph", "gitInitGraph", "gitSetupSignIn", "gitFinishSetup",
  "markPageSeen", "markGraphSeen", "forgetSeenState",
  "retryOwnerProtection",
  "approveExternalAssets", "forgetKnownGraph", "installPlugin", "uninstallPlugin", "setPluginEnabled",
  "storePluginRegistryCache", "setSystemBarAppearance", "createGraph", "copyGuideIntoGraph", "createWrittenPage",
  // The page host's writes: each takes or drops page text, a delete, or makes a save due.
  "pageSubmit", "pageMove", "pageDiscard", "pageClose", "pageDelete", "pageDeleteFile", "pageSaveNow",
  "setGuideAnnounced", "renamePage", "followPageIdentity", "publishQuery", "publishLive", "changeFavorites",
  "setPreferredWorkflow", "setDefaultHome", "setTimetrackingEnabled", "setShowBrackets", "setEnableTooltip", "setDocModeEnterForNewBlock",
  "setLogicalOutdenting", "setPreferredFormat", "setJournalTitleFormat", "setDefaultJournalTemplate",
  "setStartOfWeek", "editAssetExternal", "editCustomCss", "editGlobalCss", "trashAsset", "emptyAssetTrash", "trashJournalFile",
  "applyJournalFilenameMigrations",
  "mergePages", "mergeDuplicateJournalDay", "renameFileToPage", "resolveSyncConflict", "resolveVcsMarkerConflict", "resolveDuplicateJournalDay", "trashSyncConflict", "saveAsset",
  "importAsset", "captureImportAsset", "captureSaveAsset", "importNativeCapture", "writeText", "writeRich", "copyImageToClipboard", "copyAssetFileToClipboard",
  "writeHighlights", "savePdfAreaImage", "rollbackPdfAreaImage",
  "setBackupKeep", "setGitAutocommit", "gitSyncNow", "gitDisableLineEndings", "gitRemoveStaleLock", "gitSignIn", "gitSignOut", "gitAppLifecycle", "setCaptureEnterFiles", "setWatchMode", "restoreBackup", "recoverOrphanDrafts", "deleteOldBackups", "moveGraph", "deleteOldGraphCopy",
  "saveSession", "saveWorkspaces", "setSmoothScroll", "setAppBool", "setAppString", "applySpellcheck", "setUiLocale",
  "debugLog", "diagnosticFrontendEvent", "diagnosticTimingEvent", "clearDiagnostics", "saveDiagnosticReport", "diagnosticSessionActive",
  "saveGraphVerificationReport", "addDefenderExclusion", "dismissDefenderHint",
  // Quick share: a create uploads and records a share; Check records a found
  // gist; Delete, Forget and Disconnect rewrite app data; Connect starts the
  // flow that stores the account; Copy link writes the clipboard.
  "quickShareCreate", "quickShareCheck", "quickShareDelete", "quickShareForget", "quickShareDisconnect",
  "quickShareConnectStart", "quickShareCopyLink",
]);
// All remaining Backend methods are reads, resource subscriptions, dialogs,
// transient OS controls, or graph-binding controls. Adding a method requires
// an explicit durable/non-durable decision in the census test below.
const NON_DURABLE_BACKEND_METHODS = new Set([
  "keptTexts",
  "getPageLastChanged",
  "getPageChanges",
  "ownerProtectionStatus",
  "onOwnerPageRenamed",
  "createGraphVerification", "cancelGraphVerification", "onGraphVerificationProgress",
  "graphBindingGeneration", "inspectGraphAccess", "loadGraph", "openGraphWindow", "startupGraphPath",
  "captureAnswers", "captureTarget", "bindCaptureGraph", "captureReceipt", "listKnownGraphs", "revealKnownGraph", "appPlatform", "listInstalledPlugins",
  "readPluginEntry", "verifyPluginRegistry", "loadPluginRegistryCache", "requestGraphParent", "graphHome", "moveDestination", "suggestGraphName",
  "closeGraphWindow", "trayApply", "openDevtools", "pageInventory", "nameSnapshot", "writtenProposal", "publishedPage", "pageModified", "pageBacklinkCounts", "journalDay", "journalFeedPage", "journalContentDays",
  "getPage", "resolvePage", "pageAliasGroup", "renameWouldChange", "renameOffer",
  // The page host's reads and controls: opening a page takes custody and writes
  // nothing; the mail and graph-open events, the publication barrier and debt
  // queries, the draft I/O re-probe, the v1 drafts path, the read-only merge.
  "pageWindowReloaded", "pageOpen", "pageShown", "pageWait", "pageOwed", "pageUnsaved", "onPageMail", "onGraphOpenWaiting", "onGraphOpenOwnerWaiting", "pageDraftsRetry",
  "legacyDraftsFile", "mergeLiveConflict", "guidePages", "getBacklinks",
  "getBacklinkFilterContext", "getUnlinkedRefs", "registerUnlinkedReference", "registerQuerySubscription", "getBlockRefCounts", "getBlockReferrers",
  "pagePrintHtml", "printDocument", "cancelPrintDocument", "sheetExportInputs", "exportQuerySubtrees", "parseQuery", "printQuery", "queryOgExpressible", "queryRegistry",
  "queryRun", "taggedPages", "tagTableAvailable", "queryExplainEmpty", "queryFacets", "publishQueryPlan", "pageIcons",
  "readCustomCss", "openExternal", "openAsset", "openGraphFile", "openPageFile", "detectMediaEditor", "listOrphanAssets",
  "assetTrashStats", "listJournalConflicts", "listJournalFilenameMigrations", "readJournalFile", "getPageByPath",
  "syncConflictDiff", "duplicateJournalDiff", "conflictInventory", "vcsMarkerConflictDiff", "liveConflictDiff", "onConflictsChanged", "search", "runGraphSearch", "quickSwitch", "captureQuickSwitch",
  "listTemplates", "listTemplateNames", "resolveBlock", "resolveBlocks", "previewBlock", "readAsset", "pdfAssetSource", "readExternalPdf", "streamAsset",
  "readLocalImage", "readClipboardImage", "clipboardFiles", "readTextFile", "confirm", "pickFolder", "readCssFile", "saveCssFile", "revealExport",
  // prepareGraphFolder: iOS container check + iCloud download before a graph
  // bind; it writes no graph data (master 027b5ae15).
  "pickGraphFolder", "prepareGraphFolder", "pickFile", "fileName", "capturePhoto", "startRecording", "stopRecording", "cancelRecording",
  "openPdf", "readHighlights", "onGraphChanged", "onGraphChangedBulk", "onGraphWatchStatus", "onGraphRescanComplete", "rescanGraphNow", "onGraphConfigChanged", "onCustomCssChanged", "onAssetChanged", "onOwnerFlushRequest", "ownerFlushAnswer", "getBackupKeep", "gitAutocommitStatus", "gitSyncNotice", "getCaptureEnterFiles", "getLinkFirstMatch",
  "getWatchMode", "listBackups", "orphanDrafts", "keptElsewhere", "readKeptElsewhere", "loadSession", "loadWorkspaces", "localClock", "gpuEnv", "getSmoothScroll",
  "getAppBool", "getAppString", "listSpellcheckDictionaries", "getSpellcheckLanguages", "debugInfo",
  "diagnosticReport", "defenderHint", "appArchitecture", "watcherLatencyRecent", "takeDataHomeFallbackNotice", "takeIdentifierMigrationNotice",
  // Quick share reads and in-memory controls: prepare keeps a payload in memory,
  // discard and cancel drop one.
  "quickShareList", "quickSharePrepare", "quickShareDiscard", "quickShareFind", "quickShareConnectStatus",
  "quickShareConnectCancel", "quickShareTestConnection",
]);
// These helpers receive Owner from audited constructor call sites. Arbitrary
// Owner parameters do not prove provenance to this syntax scan.
const OWNER_PARAM_HELPERS = new Set([
  "src/App.tsx#installMobileExternalLinkHandler",
  "src/actions/carry.ts#ensureLoaded",
  "src/capture.tsx#Capture.refreshCaptureConfig", // both callers pass their latestOwner show/submit token
  "src/references/view/ExportModal.tsx#warmMacro",
  "src/query/queryResultsCopy.ts#readSourcePage", // its caller passes graphOwner(current)
  "src/references/view/ExportModal.tsx#warmQueryMacros",
  "src/document/workingSet.ts#admitPageFile",
  "src/render/journalFeedRead.ts#readJournalFeedWindow",
  "src/guide.ts#markGuideAnnounced",
  "src/query/queryTwin.ts#bothFamilies",
]);

function functionName(node: ts.Node): string {
  const names: string[] = [];
  for (let parent = node.parent; parent; parent = parent.parent) {
    if (ts.isFunctionDeclaration(parent) && parent.name) names.push(parent.name.text);
    if (ts.isMethodDeclaration(parent) && parent.name) names.push(parent.name.getText());
    if ((ts.isArrowFunction(parent) || ts.isFunctionExpression(parent)) && parent.parent) {
      const declaration = parent.parent;
      if (ts.isVariableDeclaration(declaration) && ts.isIdentifier(declaration.name)) names.push(declaration.name.text);
      if (ts.isPropertyAssignment(declaration)) names.push(declaration.name.getText());
    }
  }
  return names.reverse().join(".") || "<module>";
}

/** Report backend completions outside the owned-result boundary. This syntax
 * guard checks owner provenance; behavior tests must check the caller's stale
 * result branch separately. */
export function lateLandingViolations(file: string, source: string): string[] {
  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true,
    file.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const ownedConstructors = new Set<string>();
  const preferenceReaders = new Map<string, string>();
  for (const statement of tree.statements) {
    if (!ts.isImportDeclaration(statement) || !ts.isStringLiteral(statement.moduleSpecifier)) continue;
    const module = statement.moduleSpecifier.text;
    const names = statement.importClause?.namedBindings;
    if (!names || !ts.isNamedImports(names)) continue;
    for (const specifier of names.elements) {
      const imported = specifier.propertyName?.text ?? specifier.name.text;
      if (/\/?(owned|focusedSurface|navigation)$/.test(module) && OWNERS.has(imported)) ownedConstructors.add(specifier.name.text);
      const isPrefsDoor = module.endsWith("/prefs") || (file.startsWith("src/prefs/") && (module === ".." || /^\.\.?\/index$/.test(module)));
      const backendMethod = isPrefsDoor ? PREF_READERS.get(imported) : undefined;
      if (backendMethod) preferenceReaders.set(specifier.name.text, backendMethod);
    }
  }
  const aliases = new Set(["api", "deps"]);
  const collectAliases = (node: ts.Node): void => {
    if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.initializer &&
      ts.isCallExpression(node.initializer) && ts.isIdentifier(node.initializer.expression) &&
      node.initializer.expression.text === "backend") aliases.add(node.name.text);
    ts.forEachChild(node, collectAliases);
  };
  collectAliases(tree);
  const backendMethod = (node: ts.Node): string | null => {
    if (!ts.isCallExpression(node)) return null;
    if (ts.isIdentifier(node.expression)) {
      const method = preferenceReaders.get(node.expression.text);
      return method && !shadowsImport(node, node.expression.text) ? method : null;
    }
    if (!ts.isPropertyAccessExpression(node.expression)) return null;
    const receiver = node.expression.expression;
    const direct = ts.isCallExpression(receiver) && ts.isIdentifier(receiver.expression) && receiver.expression.text === "backend";
    if (direct || (ts.isIdentifier(receiver) && aliases.has(receiver.text))) return node.expression.name.text;
    return null;
  };
  const promiseAliases = new Map<string, ts.Expression>();
  const collectPromises = (node: ts.Node): void => {
    if (ts.isVariableDeclaration(node) && ts.isIdentifier(node.name) && node.initializer &&
      backendMethod(node.initializer)) promiseAliases.set(node.name.text, node.initializer);
    ts.forEachChild(node, collectPromises);
  };
  collectPromises(tree);
  const backendCalls = (node: ts.Node): string[] => {
    const found: string[] = [];
    const seen = new Set<string>();
    const walk = (child: ts.Node): void => {
      if (ts.isCallExpression(child) && ts.isIdentifier(child.expression) &&
        BOUNDARIES.has(child.expression.text)) return;
      if (ts.isIdentifier(child) && promiseAliases.has(child.text) && !seen.has(child.text)) {
        seen.add(child.text);
        walk(promiseAliases.get(child.text)!);
      }
      const method = backendMethod(child);
      if (method) found.push(method);
      ts.forEachChild(child, walk);
    };
    walk(node);
    return found;
  };
  function shadowsImport(call: ts.CallExpression, name: string): boolean {
    for (let scope: ts.Node | undefined = call.parent; scope && !ts.isSourceFile(scope); scope = scope.parent) {
      if (ts.isFunctionLike(scope) && scope.parameters.some((param) =>
        ts.isIdentifier(param.name) && param.name.text === name)) return true;
      if (ts.isCatchClause(scope) && scope.variableDeclaration &&
        ts.isIdentifier(scope.variableDeclaration.name) && scope.variableDeclaration.name.text === name) return true;
      if (ts.isBlock(scope)) {
        for (const statement of scope.statements) {
          if (ts.isFunctionDeclaration(statement) && statement.name?.text === name) return true;
          if (ts.isVariableStatement(statement) && statement.declarationList.declarations.some((declaration) =>
            ts.isIdentifier(declaration.name) && declaration.name.text === name)) return true;
        }
      }
    }
    return false;
  }
  const ownerValid = (arg: ts.Expression | undefined): boolean => {
    if (!arg) return false;
    if (ts.isCallExpression(arg) && ts.isIdentifier(arg.expression))
      return ownedConstructors.has(arg.expression.text) && !shadowsImport(arg, arg.expression.text);
    if (ts.isPropertyAccessExpression(arg) && arg.name.text === "owner")
      return file === "src/workspaces.ts" && ts.isIdentifier(arg.expression) && arg.expression.text === "scope";
    if (ts.isIdentifier(arg)) {
      for (let parent: ts.Node | undefined = arg.parent; parent; parent = parent.parent) {
        if (ts.isBlock(parent) || ts.isSourceFile(parent)) {
          for (const statement of parent.statements) {
            if (statement.getStart(tree) >= arg.getStart(tree) || !ts.isVariableStatement(statement)) continue;
            for (const declaration of statement.declarationList.declarations) {
              if (!ts.isIdentifier(declaration.name) || declaration.name.text !== arg.text) continue;
              return ownerValid(declaration.initializer);
            }
          }
        }
        if (ts.isFunctionLike(parent) && parent.parameters.some((param) =>
          ts.isIdentifier(param.name) && param.name.text === arg.text && ["Owner", "WriteOwner"].includes(param.type?.getText(tree) ?? "")))
          return OWNER_PARAM_HELPERS.has(`${file}#${functionName(arg)}`);
      }
      return false;
    }
    return false;
  };
  const guarded = (node: ts.Node): boolean => {
    const boundaryOwner = (call: ts.CallExpression) => call.arguments[
      call.expression.getText(tree).startsWith("serialize") ? 1 : 0
    ];
    if (ts.isAwaitExpression(node) && ts.isCallExpression(node.expression) &&
      ts.isIdentifier(node.expression.expression) &&
      BOUNDARIES.has(node.expression.expression.text) && ownerValid(boundaryOwner(node.expression))) return true;
    for (let parent = node.parent; parent; parent = parent.parent) {
      if (ts.isCallExpression(parent) && ts.isIdentifier(parent.expression) &&
        BOUNDARIES.has(parent.expression.text) && ownerValid(boundaryOwner(parent))) return true;
      if (ts.isStatement(parent)) break;
    }
    return false;
  };
  const violations: string[] = [];
  const visit = (node: ts.Node): void => {
    if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && BOUNDARIES.has(node.expression.text) &&
      !ownerValid(node.arguments[node.expression.text.startsWith("serialize") ? 1 : 0]) && node.arguments.slice(1).some((arg) => backendCalls(arg).length)) {
      const line = tree.getLineAndCharacterOfPosition(node.getStart(tree)).line + 1;
      violations.push(`${file}#${functionName(node)}:${line}:${node.expression.text}: owner must come from owned.ts constructor`);
    }
    const thenReceiver = ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)
      ? node.expression.expression : null;
    const ownedReceiver = thenReceiver && ts.isCallExpression(thenReceiver) &&
      ts.isIdentifier(thenReceiver.expression) && BOUNDARIES.has(thenReceiver.expression.text) && ownerValid(thenReceiver.arguments[thenReceiver.expression.text.startsWith("serialize") ? 1 : 0]);
    const isThen = thenReceiver && !ownedReceiver && !ts.isAwaitExpression(node.parent) &&
      ts.isPropertyAccessExpression((node as ts.CallExpression).expression) &&
      ["then", "catch", "finally"].includes((node as ts.CallExpression & { expression: ts.PropertyAccessExpression }).expression.name.text) &&
      backendCalls(thenReceiver).length > 0;
    if (((ts.isAwaitExpression(node) && backendCalls(node.expression).length > 0) || isThen) && !guarded(node)) {
      const line = tree.getLineAndCharacterOfPosition(node.getStart(tree)).line + 1;
      violations.push(`${file}#${functionName(node)}:${line}:${backendCalls(ts.isAwaitExpression(node) ? node.expression : thenReceiver!).join(",")}: backend completion bypasses owned result`);
    }
    ts.forEachChild(node, visit);
  };
  visit(tree);
  return violations;
}

function durableReadViolations(file: string, source: string): string[] {
  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true,
    file.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const violations: string[] = [];
  const visit = (node: ts.Node): void => {
    if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && ["readOwned", "admitRead"].includes(node.expression.text)) {
      const work = node.arguments[1];
      const walk = (candidate: ts.Node): void => {
        if (ts.isCallExpression(candidate) && ts.isPropertyAccessExpression(candidate.expression) &&
          DURABLE_BACKEND_METHODS.has(candidate.expression.name.text) &&
          ts.isCallExpression(candidate.expression.expression) &&
          ts.isIdentifier(candidate.expression.expression.expression) &&
          candidate.expression.expression.expression.text === "backend") {
          violations.push(`${file}#${functionName(node)}: readOwned swallows stale durable ${candidate.expression.name.text} failure`);
        }
        ts.forEachChild(candidate, walk);
      };
      if (work) walk(work);
    }
    ts.forEachChild(node, visit);
  };
  visit(tree);
  return violations;
}

function assertLateLandings(file: string, source: string): void {
  const violations = lateLandingViolations(file, source);
  if (violations.length) throw new Error(
    `I-20: awaited backend calls and .then/.catch/.finally continuations need an owned.ts boundary or an exact rule exemption; exemplar src/render/Page.tsx runJournalFeedRestart.\n${violations.join("\n")}`
  );
}

describe("I-20 owned backend completion syntax", () => {
  it("keeps production backend completions behind owned results", () => {
    const violations = productionSources("src").flatMap((file) => lateLandingViolations(file, readFileSync(file, "utf8")));
    const observed = new Map<string, string[]>();
    for (const violation of violations) {
      const [key, , method] = violation.split(":");
      observed.set(key, [...(observed.get(key) ?? []), method]);
    }
    const pinned = EXEMPT_CALLS;
    expect(Object.keys(EXEMPT).sort()).toEqual(Object.keys(EXEMPT_CALLS).sort());
    expect(violations.filter((violation) => !pinned[violation.split(":")[0]]),
      "I-20: backend completions require owned results; exemplar Page.tsx runJournalFeedRestart").toEqual([]);
    for (const [key, calls] of Object.entries(pinned)) {
      expect((observed.get(key) ?? []).sort(), `I-20: ${key} permits only its pinned backend methods and counts`).toEqual([...calls].sort());
    }
  });
  it("keeps durable backend writes out of readOwned", () => {
    const { methods } = backendMembers();
    expect([...DURABLE_BACKEND_METHODS, ...NON_DURABLE_BACKEND_METHODS].sort(),
      "I-9: classify every Backend method as durable or non-durable; exemplar renamePage").toEqual([...methods].sort());
    const violations = productionSources("src").flatMap((file) => durableReadViolations(file, readFileSync(file, "utf8")));
    expect(violations, "I-9: durable writes use writeOwned; exemplar Settings BackupsTab.saveKeep").toEqual([]);
    expect(durableReadViolations("src/planted.ts", "readOwned(graphOwner(), backend().setBackupKeep(3))")).toHaveLength(1);
    expect(durableReadViolations("src/planted.ts", "readOwned(graphOwner(), backend().renamePage('A', 'B', 'rename-page'))")).toHaveLength(1);
    expect(durableReadViolations("src/planted.ts", "readOwned(graphOwner(), backend().importAsset('a.png', undefined, 1))")).toHaveLength(1);
    expect(durableReadViolations("src/planted.ts", "readOwned(graphOwner(), backend().writeHighlights('a.pdf', 'A', [], [], 'replace-page', 1))")).toHaveLength(1);
    expect(durableReadViolations("src/planted.ts", "readOwned(graphOwner(), backend().openPdf('a.pdf', 'A', 1))")).toHaveLength(0);
    expect(durableReadViolations("src/planted.ts", "admitRead(graphOwner(), () => backend().renamePage('A', 'B', 'rename-page'), names, install)")).toHaveLength(1);
    expect(durableReadViolations("src/planted.ts", "admitRead(graphOwner(), () => backend().getPage('A', 'page'), names, install)")).toHaveLength(0);
  });
  it("fails a planted old graph completion", () => {
    expect(() => assertLateLandings("src/planted.ts", "async function stale() { const dto = await backend().getPage('P', 'page'); reloadPage(dto); }")).toThrow(/I-20.*exemplar src\/render\/Page\.tsx/s);
  });
  it("finds multiline then, nested await and a backend alias", () => {
    expect(lateLandingViolations("src/planted.ts", "backend().getPage('a', 'page')\n .then((dto) => setPage(dto));")).toHaveLength(1);
    expect(lateLandingViolations("src/planted.ts", "function outer() { return items.map(async () => { const dto = await backend().getPage('a', 'page'); setPage(dto); }); }")).toHaveLength(1);
    expect(lateLandingViolations("src/planted.ts", "async function alias() { const api = backend(); const dto = await api.getPage('a', 'page'); setPage(dto); }")).toHaveLength(1);
    expect(lateLandingViolations("src/planted.ts", "import { graphOwner } from './owned'; async function safe() { const result = await readOwned(graphOwner(), backend().getPage('a', 'page')); if (result.kind === 'stale') return; setPage(result.value); }")).toHaveLength(0);
    expect(lateLandingViolations("src/planted.ts", "import { graphOwner } from './owned'; async function safe() { await admitRead(graphOwner(), () => backend().getPage('a', 'page'), names, install); }")).toHaveLength(0);
    expect(lateLandingViolations("src/planted.ts", "await admitRead(() => true, () => backend().getPage('a', 'page'), names, install);")).not.toHaveLength(0);
    expect(lateLandingViolations("src/planted.ts", "async function alias() { const p = backend().getPage('a', 'page'); const dto = await p; setPage(dto); }")).toHaveLength(1);
    expect(lateLandingViolations("src/planted.ts", "backend().getPage('a', 'page').catch((e) => setError(e));")).toHaveLength(1);
    expect(lateLandingViolations("src/planted.ts", "backend().getPage('a', 'page').finally(() => setDone(true));")).toHaveLength(1);
    expect(lateLandingViolations("src/planted.ts", "await readOwned(() => true, backend().getPage('a', 'page')); ")).not.toHaveLength(0);
    expect(lateLandingViolations("src/planted.ts", "const fake = () => true; await readOwned(fake, backend().getPage('a', 'page')); ")).not.toHaveLength(0);
    expect(lateLandingViolations("src/planted.ts", "function graphOwner() { return () => true; } await readOwned(graphOwner(), backend().getPage('a', 'page')); ")).not.toHaveLength(0);
    expect(lateLandingViolations("src/planted.ts", "import { graphOwner, readOwned } from './owned'; async function f(graphOwner: () => Owner) { const r = await readOwned(graphOwner(), backend().getPage('P', 'page')); setPage((r as any).value); }")).not.toHaveLength(0);
    expect(lateLandingViolations("src/planted.ts", "async function fake(owner: Owner) { await readOwned(owner, backend().getPage('a', 'page')); }")).not.toHaveLength(0);
  });
  it("does not exempt a new backend method inside an exempt function", () => {
    const planted = lateLandingViolations("src/graph.ts",
      "async function loadGraphPath() { await backend().loadGraph('a'); await backend().getPage('P', 'page'); }");
    const methods = planted.map((violation) => violation.split(":")[2]).sort();
    expect(methods).not.toEqual([...EXEMPT_CALLS["src/graph.ts#loadGraphPath"]].sort());
    expect(methods).toContain("getPage");
  });
  it("counts imported file preference reads as their exact backend methods", () => {
    const imports = "import { readFileBool as readFlag, readFileString } from './prefs';";
    const methods = lateLandingViolations("src/planted.ts", imports +
      "await readFlag(backend(), flag); await readFileString(backend(), text);"
    ).map((violation) => violation.split(":")[2]);
    expect(methods).toEqual(["getAppBool", "getAppString"]);
    expect(lateLandingViolations("src/planted.ts", imports +
      "import { ownedWhen } from './owned'; await readOwned(ownedWhen(() => true), readFlag(backend(), flag));"
    )).toEqual([]);
    expect(lateLandingViolations("src/planted.ts", imports +
      "async function f(readFlag: () => boolean) { await readFlag(); }"
    )).toEqual([]);
  });
  it("accepts bindingOwner only when imported from owned", () => {
    expect(lateLandingViolations("src/planted.ts", "import { bindingOwner, readOwned } from './owned'; async function safe() { const r = await readOwned(bindingOwner(), backend().getPage('a', 'page')); if (r.kind === 'stale') return; setPage(r.value); }")).toHaveLength(0);
    expect(lateLandingViolations("src/planted.ts", "function bindingOwner() { return () => true; } async function f() { await readOwned(bindingOwner(), backend().getPage('a', 'page')); }")).not.toHaveLength(0);
  });
  it("accepts focusedSurfaceOwner only because it is built on graphOwner", () => {
    expect(readFileSync("src/navigation/focusedSurface.ts", "utf8")).toMatch(/return graphOwner\(/);
    expect(lateLandingViolations("src/planted.ts", "import { focusedSurfaceOwner } from './navigation/focusedSurface'; import { readOwned } from './owned'; async function safe() { const r = await readOwned(focusedSurfaceOwner(), backend().getPage('a', 'page')); if (r.kind === 'stale') return; setPage(r.value); }")).toHaveLength(0);
    expect(lateLandingViolations("src/planted.ts", "function focusedSurfaceOwner() { return () => true; } async function f() { await readOwned(focusedSurfaceOwner(), backend().getPage('a', 'page')); }")).not.toHaveLength(0);
  });
});
