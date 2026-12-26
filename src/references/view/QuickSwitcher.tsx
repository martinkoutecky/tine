import { Rich } from "../../i18n/Rich";
import { msg, t } from "../../i18n";
import { For, Show, createSignal, createEffect, createMemo, onCleanup, type JSX } from "solid-js";
import { backend, coalescedRead, readOr } from "../../interface";
import { bindingIdentity, captureBinding } from "../../binding";
import { answerRead, createPage } from "../../document";
import { bindingOwner, graphOwner, latestOwner, readOwned, writeOwned, type Owned } from "../../owned";
import { switcherOpen, closeSwitcher, switcherMode, switcherEmbryo, switcherPrefill, switcherPluginBlock, recentPages, isFavorite, openPageContextMenu } from "../../ui";
import {
  current as currentRouter, makeQueryRoute, open, type OpenTarget, closePane, focusPane, layoutPaneIds, paneRouter, routedPage, sameRoute, whereOf,
  type Where,
} from "../../navigation";
import { authored, fromFile as file, fromRow, sameDestination } from "../../names";
import { createLongPress, dismissTopTransient, shouldOpenTextContextMenu } from "../../actions";
import { FloatingBox, type FloatingBoxProps } from "../../actions/FloatingBox";
import { imeOwnsKey, shortcutKey } from "../../base/shortcutKey";
import { graphMeta } from "../../graphSession";
import { pushToast } from "../../toasts";
import { paletteCommands } from "../../actions/keybindings";
import { fuzzyScore } from "../../editor";
import { nextResultIndex, SEARCH_SYNTAX } from "../../query";
import { EmojiText } from "../../render/emoji";
import { SearchResultRow } from "./SearchResultRow";
import type { MatchSpan, PageKind, QueryExecution, Served } from "../../types";
import type { ObjectiveMatchClass } from "../../interface/ipc.gen";
import { rankLauncherItems, recordLauncherActivation, pinyinMatchingEnabled } from "../../prefs/state";
import { createNamedResolution, nameIdentity } from "../../nameIndex";
import { pageIdentityKey } from "../../pageIdentity";
import type { QueryPageScope } from "../../types";
import { ResourceFailure } from "../../components/ResourceFailure";
import { createGraphResource } from "../../graphResource";

// One selectable result row.
type Item =
  | { t: "page"; name: string; pageKind: PageKind; path?: string; spans?: MatchSpan[]; matchedAlias?: string; adaptiveClass: ObjectiveMatchClass; adaptiveIdentity: string; adaptiveFavorite: boolean }
  | { t: "create"; name: string }
  | { t: "command"; label: string; binding: string; run: () => void }
  | { t: "block"; page: string; pageKind: PageKind; path?: string; blockId: string; pageHeader?: boolean; isComment?: boolean; text: string; crumb: string[]; spans: MatchSpan[]; adaptiveClass: ObjectiveMatchClass; adaptiveIdentity: string; adaptiveFavorite: boolean };

interface Section {
  header: string;
  items: Item[];
  // True when there are more matches than we currently show — the count badge
  // reads "N+" (not a wrong exact total) and a "Load more" row is offered.
  more?: boolean;
  // Fetch the next chunk for this section (grows its limit). Set iff `more`.
  loadMore?: () => void;
  // The backend top-k window itself is truncated (distinct from local paging).
  truncated?: "pages" | "blocks";
}

// Match OG's globally-ranked provider pools while keeping Tine's existing
// shorter initial presentation. "Load more" reveals another display chunk from
// the already-ranked pool; it does not widen a traversal-ordered backend scan.
const PAGE_POOL = 100;
const BLOCK_POOL = 100;
const PAGE_CHUNK = 12;
const BLOCK_CHUNK = 50;

// Ctrl-K: grouped search (Pages / Create / Commands / Blocks), command palette
// (⌘⇧P, commands-only), and recents on an empty query — mirroring OG's cmdk.
export function QuickSwitcher(): JSX.Element {
  const [query, setQuery] = createSignal("");
  const [sel, setSel] = createSignal(0);
  const [syntaxOpen, setSyntaxOpen] = createSignal(false);
  // How many page/block results to show right now; "Load more" grows these. They
  // reset to the base size whenever the query text changes (a fresh search).
  const [pageLimit, setPageLimit] = createSignal(PAGE_CHUNK);
  const [blockLimit, setBlockLimit] = createSignal(BLOCK_CHUNK);
  createEffect(() => {
    query();
    setPageLimit(PAGE_CHUNK);
    setBlockLimit(BLOCK_CHUNK);
  });
  let inputRef: HTMLInputElement | undefined;
  let resultsRef: HTMLDivElement | undefined;
  let originPaneId: string | null = null;
  let originPageScope: QueryPageScope | null = null;
  const [currentPageScope, setCurrentPageScope] = createSignal<QueryPageScope | null>(null);
  let wasOpen = false;
  // X11/WebKitGTK pastes the PRIMARY selection into the focused input on ANY
  // middle-click (not cancelable from the row's mousedown). We want that paste
  // only when the user middle-clicks the input itself — so a middle-click on a
  // result row arms this, and the input's onPaste swallows the one that follows.
  let swallowNextPaste = false;
  // Scroll the highlighted row into view as the cursor moves across sections.
  createEffect(() => {
    sel();
    queueMicrotask(() =>
      resultsRef?.querySelector(".switcher-row.active")?.scrollIntoView({ block: "nearest" })
    );
  });

  const commandsOnly = () => switcherMode() === "commands";
  const pagesOnly = () => switcherMode() === "pages";
  const contentOnly = () => switcherMode() === "content";
  const currentPageOnly = () => currentPageScope() !== null;
  // Only block search waits for a pause: page names must arrive while typing,
  // independently of the more expensive block scan (GH #899).
  const [debouncedQuery, setDebouncedQuery] = createSignal("");
  let qTimer: ReturnType<typeof setTimeout> | undefined;
  createEffect(() => {
    const q = query();
    clearTimeout(qTimer);
    qTimer = setTimeout(() => setDebouncedQuery(q), 110);
  });
  onCleanup(() => clearTimeout(qTimer));
  const pagesWanted = () => !currentPageOnly() && !contentOnly();
  const blocksWanted = () => !pagesOnly();
  const searchScope = {};
  let searchLive = true;
  const pageReads = coalescedRead<Owned<Served<QueryExecution>>>();
  onCleanup(() => { searchLive = false; pageReads.cancel(); });
  // Both branches still ask the same QueryPlan for its full ranked pool. A
  // zero limit skips the other branch, so pages never wait for block ranking.
  // Separate cancellation lanes keep the two requests from cancelling each
  // other. Presentation paging below only slices these already-ranked pools.
  // The request owner is `graphOwner`; createGraphResource keys it on the same
  // epoch, so an answer the epoch outran is asked again (UI-SWITCHER-SEARCH-OUTLIVES-EPOCH-1111).
  const searchResource = (target: "pages" | "blocks") => createGraphResource(
    () => (!switcherOpen() || commandsOnly() || !(target === "pages" ? pagesWanted() : blocksWanted()) ? null : {
      q: target === "pages" ? query() : debouncedQuery(),
      scope: currentPageScope(),
      graphRoot: graphMeta()?.root ?? "",
      binding: bindingIdentity(),
      transliteration: pinyinMatchingEnabled(),
    }),
    async s => {
      if (!s.q.trim()) return undefined;
      const requestOwner = latestOwner(searchScope, target, graphOwner(() => searchLive && switcherOpen()
        && s.q === (target === "pages" ? query() : debouncedQuery())));
      const read = () => readOwned(requestOwner, answerRead(() => backend().runGraphSearch(
        s.q, target === "pages" ? PAGE_POOL : 0, target === "blocks" ? BLOCK_POOL : 0,
        `${s.scope ? "quick-switch:current-page" : "quick-switch"}:${target}`,
        false, s.scope ?? undefined, undefined, undefined, s.transliteration,
      )));
      const answer = target === "pages" ? await pageReads.run(requestOwner, read) : await read();
      return answer?.kind === "current" ? answer.value.answer : undefined;
    },
  );
  const [pageResultsResource, { refetch: retryPages }] = searchResource("pages");
  const [blockResultsResource, { refetch: retryBlocks }] = searchResource("blocks");
  const retrySearch = () => { void retryPages(); void retryBlocks(); };
  const searchLoading = () => pageResultsResource.loading || (blocksWanted()
    && (blockResultsResource.loading || debouncedQuery() !== query()));
  // A failed search says so (below) instead of throwing into the switcher's render
  // or claiming "No matched results".
  const graphResults = () => {
    const pages = pagesWanted() ? readOr(pageResultsResource, undefined, "search results") : undefined;
    const blocks = blocksWanted() ? readOr(blockResultsResource, undefined, "search results") : undefined;
    const hits = [...(pages?.hits ?? []).filter(hit => hit.entity === "page"),
      ...(blocks?.hits ?? []).filter(hit => hit.entity === "block")];
    return {
      hits: pinyinMatchingEnabled() ? hits : hits.filter(hit => hit.match_class !== "transliteration"),
      diagnostics: (pages ?? blocks)?.diagnostics ?? [],
      has_more: { pages: pages?.has_more?.pages ?? false, blocks: blocks?.has_more?.blocks ?? false },
    };
  };

  const commandItems = (q: string): Item[] => {
    const ql = q.trim();
    // Rank the command palette with the same fuzzy score as the slash menu
    // (empty query → all, in defined order); a stable sort keeps ties ordered.
    const ranked = !ql
      ? paletteCommands(switcherPluginBlock())
      : paletteCommands(switcherPluginBlock())
          // The English label also matches, so a typed English command name works in any UI language.
          .map((c) => ({ c, s: Math.max(fuzzyScore(ql, c.label), c.english === c.label ? 0 : fuzzyScore(ql, c.english)) }))
          .filter((x) => x.s > 0)
          .sort((a, b) => b.s - a.s)
          .map((x) => x.c);
    return ranked.map((c) => ({ t: "command" as const, label: c.label, binding: c.binding, run: c.run }));
  };

  const createResolution = createNamedResolution(() => {
    const name = query().trim();
    return switcherOpen() && name && !commandsOnly() && pagesWanted() ? { name, pageKind: "page" } : undefined;
  });
  const sections = createMemo<Section[]>(() => {
    const q = query().trim();
    const embryoPane = switcherEmbryo()?.paneId ?? null;
    const out: Section[] = [];

    if (commandsOnly()) {
      out.push({ header: "Commands", items: commandItems(q) });
      return out;
    }

    // Empty query → recents.
    if (!q) {
      if (currentPageOnly() || contentOnly()) return out;
      const recents: Item[] = recentPages().map((r) => ({
        t: "page",
        name: r.name,
        pageKind: r.kind,
        path: r.path,
        adaptiveClass: "exact",
        adaptiveIdentity: `page:${r.kind}:${r.path || pageIdentityKey(r.name)}`,
        adaptiveFavorite: !!isFavorite(r.name),
      }));
      if (recents.length) out.push({ header: "Recent", items: recents });
      return out;
    }

    // Page and block membership, diagnostics, and match evidence now come from
    // one Rust QueryPlan execution. Commands/create remain launcher providers.
    let allPages: Item[] = currentPageOnly() || contentOnly() ? [] : (graphResults()?.hits ?? [])
      .filter((hit) => hit.entity === "page")
      .map((hit) => ({
        t: "page",
        name: hit.page.name,
        pageKind: hit.page.kind,
        path: hit.page.path,
        spans: hit.evidence.flatMap((evidence) => evidence.spans),
        matchedAlias: hit.matched_alias ?? undefined,
        adaptiveClass: hit.match_class ?? "substring",
        adaptiveIdentity: `page:${hit.page.kind}:${hit.page.path || pageIdentityKey(hit.page.name)}`,
        adaptiveFavorite: !!isFavorite(hit.page.name),
      }));
    // The owner's page for what was typed is offered unless search found a file of it; the owner says which rows are that page.
    const named = createResolution();
    const owned = (named.kind === "existing" || (named.kind === "alias" && named.owners.length === 1)) && named.destination;
    const isOwned = (p: Item) => !!owned && p.t === "page" && nameIdentity(p.name) === nameIdentity(owned.title);
    if (owned && !allPages.some((p) => p.t === "page" && p.path && isOwned(p)))
      allPages = [{ t: "page", name: owned.title, pageKind: owned.kind, path: owned.path, matchedAlias: named.kind === "alias" ? q : undefined,
        adaptiveClass: "exact", adaptiveIdentity: `page:${owned.kind}:${owned.path}`, adaptiveFavorite: !!isFavorite(owned.title) }, ...allPages.filter((p) => !isOwned(p))];
    const rankedPages = rankLauncherItems(
      graphMeta()?.session_id ?? "",
      q,
      allPages as Extract<Item, { t: "page" }>[],
    );
    const morePages = rankedPages.length > pageLimit();
    const pageItems = morePages ? rankedPages.slice(0, pageLimit()) : rankedPages;
    if (pageItems.length)
      out.push({
        header: "Pages",
        items: pageItems,
        more: morePages,
        loadMore: morePages ? () => setPageLimit((n) => Math.min(PAGE_POOL, n + PAGE_CHUNK)) : undefined,
        truncated: graphResults()?.has_more?.pages ? "pages" : undefined,
      });

    // Create page, unless the names' owner says a page or an alias has the name.
    if (!currentPageOnly() && !pagesOnly() && !contentOnly() && named.kind !== "existing" && named.kind !== "alias")
      out.push({ header: "Create", items: [{ t: "create", name: q }] });

    // Commands matching the query.
    const cmds = embryoPane || currentPageOnly() || pagesOnly() || contentOnly() ? [] : commandItems(q);
    if (cmds.length) out.push({ header: "Commands", items: cmds });

    // Blocks. Gather every match (backend order), then page the whole set so a
    // user who can't narrow the query can still reach all of it via "Load more".
    const cur = currentPageScope() ?? routedPage();
    const curRoute = cur
      ? ({ kind: "page", name: cur.name, pageKind: cur.pageKind, path: cur.path || undefined } as const)
      : null;
    const all: { item: Item; onCur: boolean }[] = [];
    for (const hit of graphResults()?.hits ?? []) {
      if (pagesOnly() || hit.entity !== "block" || !hit.display_text.trim()) continue;
      const hitRoute = { kind: "page", name: hit.page, pageKind: hit.kind, path: hit.path || undefined } as const;
      all.push({
        item: {
          t: "block",
          page: hit.page,
          pageKind: hit.kind,
          path: hit.path || undefined,
          blockId: authored(hit.block).external,
          pageHeader: !!(hit.block.page_property || hit.block.page_preamble),
          text: hit.display_text,
          isComment: hit.is_comment,
          crumb: hit.block.breadcrumb ?? [],
          spans: hit.evidence.flatMap((evidence) => evidence.spans),
          adaptiveClass: hit.match_class ?? "body_evidence",
          adaptiveIdentity: `block:${hit.kind}:${hit.path || pageIdentityKey(hit.page)}:${hit.block.id}`,
          adaptiveFavorite: !!isFavorite(hit.page),
        },
        onCur: currentPageOnly() || !!(curRoute && sameDestination(curRoute, hitRoute, sameRoute)),
      });
    }
    // Reveal the ranked pool in presentation-sized chunks.
    const rankedBlocks = rankLauncherItems(
      graphMeta()?.session_id ?? "",
      q,
      all.map((entry) => entry.item).filter((item): item is Extract<Item, { t: "block" }> => item.t === "block"),
    );
    const onCurrent = new Map(all.map((entry) => [
      entry.item.t === "block" ? entry.item.adaptiveIdentity : "",
      entry.onCur,
    ]));
    const ranked = rankedBlocks.map((item) => ({
      item,
      onCur: onCurrent.get(item.adaptiveIdentity) ?? false,
    }));
    const moreBlocks = ranked.length > blockLimit();
    const shown = moreBlocks ? ranked.slice(0, blockLimit()) : ranked;
    // Surface current-page hits first (own section), the rest under "Blocks".
    const curItems = shown.filter((x) => x.onCur).map((x) => x.item);
    const otherItems = shown.filter((x) => !x.onCur).map((x) => x.item);
    const blockSecs: Section[] = [];
    if (curItems.length) blockSecs.push({ header: "Current page", items: curItems });
    if (otherItems.length) blockSecs.push({ header: "Blocks", items: otherItems });
    if (blockSecs.length) {
      // Hang the overflow badge + loader on the last block section, so "Load
      // more" sits at the very bottom of the results.
      const last = blockSecs[blockSecs.length - 1];
      last.more = moreBlocks;
      if (moreBlocks) last.loadMore = () => setBlockLimit((n) => Math.min(BLOCK_POOL, n + BLOCK_CHUNK));
      if (graphResults()?.has_more?.blocks) last.truncated = "blocks";
      out.push(...blockSecs);
    }

    return out;
  });

  // Flattened item list for the single highlight cursor. Every rendered row is
  // reachable — the section count badge and what you can scroll/arrow through
  // now agree (the result set is already bounded by the backend search caps).
  const flat = createMemo<Item[]>(() => sections().flatMap((s) => s.items));

  createEffect(() => {
    const open = switcherOpen();
    if (open && !wasOpen) {
      const origin = currentRouter();
      originPaneId = switcherEmbryo()?.paneId ?? origin.paneId;
      const originPage = routedPage(origin.route());
      originPageScope = originPage
        ? { name: originPage.name, pageKind: originPage.pageKind, path: originPage.path }
        : null;
      setQuery(switcherEmbryo()?.prefill ?? switcherPrefill());
      setSel(0);
      setSyntaxOpen(false);
      queueMicrotask(() => inputRef?.focus());
    }
    // A shortcut may change modes while the overlay remains open. Keep its
    // original pane snapshot, but apply page scope only in current-page mode.
    setCurrentPageScope(open && switcherMode() === "current-page" ? originPageScope : null);
    wasOpen = open;
  });
  // Keep the highlight in range as results change.
  createEffect(() => {
    const n = flat().length;
    if (sel() >= n) setSel(0);
  });

  const choose = async (it: Item) => {
    const embryo = switcherEmbryo();
    if (embryo) {
      void chooseEmbryo(it, embryo.paneId);
      return;
    }
    recordChoice(it);
    switch (it.t) {
      case "page":
      case "block":
        open(hitTarget(it), "here", { show: "in-page" });
        break;
      case "create":
        void openCreated(it.name, "here");
        break;
      case "command":
        closeSwitcher();
        it.run();
        return;
    }
    closeSwitcher();
  };

  const pageHitTarget = (it: Extract<Item, { t: "page" }>, emptyPath?: string) =>
    it.path ? file(it.path, it.name, it.pageKind) : fromRow({ name: it.name, pageKind: it.pageKind, path: emptyPath });
  const hitTarget = (it: Extract<Item, { t: "page" | "block" }>): OpenTarget => it.t === "page"
    ? pageHitTarget(it, it.path) : fromRow({ name: it.page, pageKind: it.pageKind, path: it.path, block: it.pageHeader ? undefined : it.blockId });

  const recordChoice = (it: Item) => {
    if (it.t !== "page" && it.t !== "block") return;
    recordLauncherActivation(graphMeta()?.session_id ?? "", query(), it.adaptiveIdentity);
  };

  const chooseEmbryo = async (it: Item, paneId: string) => {
    recordChoice(it);
    const router = paneRouter(paneId);
    switch (it.t) {
      case "page":
      case "block":
        open(hitTarget(it), "here", { router, show: "in-page" });
        break;
      case "create":
        if (!await openCreated(it.name, "here", router)) return;
        break;
      case "command":
        it.run();
        break;
    }
    focusPane(paneId);
    closeSwitcher();
  };

  const chooseOther = async (it: Item) => {
    recordChoice(it);
    switch (it.t) {
      case "page":
      case "block":
        open(hitTarget(it), "pane");
        break;
      case "create":
        if (!await openCreated(it.name, "pane")) return;
        break;
      case "command":
        it.run();
        break;
    }
    closeSwitcher();
  };

  // The embryo pane opens nothing elsewhere but a background tab; Create and command rows have no sidebar or
  // background-tab meaning, so a modified click on them opens here (a middle press on them does nothing).
  const allows = (it: Item): Where[] => {
    const hit = it.t === "page" || it.t === "block";
    if (switcherEmbryo()) return hit ? ["here", "background"] : ["here"];
    return hit ? ["here", "background", "sidebar", "pane"] : ["here", "pane"];
  };

  // A background tab KEEPS the switcher open, so you can fan several results out
  // without re-searching. A block opens zoomed into itself (self-contained and
  // durable — the tab shows exactly what you found). Search results can target a
  // page that is not loaded in the frontend; opening is read-only (OG writes an
  // id:: only when a reference is created).
  const chooseAt = (it: Item, where: Exclude<Where, "tab">) => {
    if (where === "here") void choose(it);
    else if (where === "pane") void chooseOther(it);
    else if (it.t === "page" || it.t === "block") {
      recordChoice(it);
      open(hitTarget(it), where);
      if (where === "sidebar") closeSwitcher();
    }
  };

  const openCreated = async (name: string, where: "here" | "pane", router?: ReturnType<typeof paneRouter>) => {
    const owner = bindingOwner();
    const bindingGeneration = captureBinding().backendGeneration;
    try {
      const created = await writeOwned(owner, backend().createWrittenPage(name));
      if (created.kind === "current") {
        const { id, name, kind, day, proposed, ...body } = created.value;
        const saved = proposed ? await writeOwned(owner,
          createPage(name, { ...body, name, kind }, { bindingGeneration, at: { path: id, day } })) : created;
        if (saved.kind === "current") {
          open(file(id, name, kind), where, { router });
          return true;
        }
      }
    } catch (error) {
      if (owner()) {
        pushToast(msg("quick-switcher-could-not-create", { name, error: String(error) }), "error");
        return true;
      }
    }
    pushToast(msg("quick-switcher-the-graph-changed-before-the-page-was-created"), "warn");
    return false;
  };

  const move = (d: number) => {
    const n = flat().length;
    if (n) setSel(nextResultIndex(sel(), d, n));
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const ctrl = e.ctrlKey;
    if (e.key === "ArrowDown" || (ctrl && shortcutKey(e) === "n")) {
      e.preventDefault();
      move(1);
    } else if (e.key === "ArrowUp" || (ctrl && shortcutKey(e) === "p")) {
      e.preventDefault();
      move(-1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      const it = flat()[sel()];
      // GH #463: Enter's modifiers mean what the row's click means.
      if (it) chooseAt(it, whereOf(e, { allows: allows(it) }));
    } else if (e.key === "Escape") {
      if (imeOwnsKey(e)) return;
      if (dismissTopTransient("escape")) e.preventDefault();
    }
  };

  const cancelSwitcher = () => {
    const embryo = switcherEmbryo();
    closeSwitcher();
    if (embryo) closePane(embryo.paneId);
  };
  // Its own keys change what an open one searches.
  const runs = (command: string, run: () => void) => {
    const own = command.startsWith("go/search") || command === "command-palette/toggle";
    if (own) run();
    return own;
  };
  const dismiss: FloatingBoxProps["dismiss"] = (reason) => {
    if (syntaxOpen() && reason !== "explicit") { setSyntaxOpen(false); queueMicrotask(() => inputRef?.focus()); }
    else cancelSwitcher();
  };

  // Running flat index for a given (section, itemIndex), to match the cursor.
  const flatIndex = (sIdx: number, iIdx: number): number => {
    let n = 0;
    const secs = sections();
    for (let s = 0; s < sIdx; s++) n += secs[s].items.length;
    return n + iIdx;
  };

  return (
    <Show when={switcherOpen()}>
        <FloatingBox id="quick-switcher" at="centre" veilClass="switcher-overlay" class="switcher" role="dialog" label={t("quick-switcher-jump-to-page-search-or-run-a-command")}
          runs={runs} dismiss={dismiss}>
          <input
            ref={inputRef}
            class="switcher-input"
            type="text"
            placeholder={commandsOnly() ? t("quick-switcher-run-a-command") : currentPageOnly() ? t("quick-switcher-search-blocks-in-current-page") : t("quick-switcher-jump-to-page-search-or-run-a-command")}
            value={query()}
            role="combobox"
            aria-autocomplete="list"
            aria-expanded="true"
            aria-controls="switcher-results"
            aria-activedescendant={flat().length ? `switcher-option-${sel()}` : undefined}
            onInput={(e) => {
              setQuery(e.currentTarget.value);
              setSel(0);
            }}
            onKeyDown={onKeyDown}
            onPaste={(e) => {
              // Middle-click-paste into the search bar stays allowed; only the
              // paste triggered by middle-clicking a result row is swallowed.
              if (swallowNextPaste) {
                e.preventDefault();
                swallowNextPaste = false;
              }
            }}
          />
          <div id="switcher-results" class="switcher-results" role="listbox" ref={resultsRef}>
            <For each={sections()}>
              {(section, sIdx) => (
                <div class="switcher-section" role="group" aria-labelledby={`switcher-group-${sIdx()}`}>
                  <div id={`switcher-group-${sIdx()}`} class="switcher-group-header">
                    <span>{section.header}</span>
                    <span class="switcher-count">{section.items.length}{section.more ? "+" : ""}</span>
                  </div>
                  <For each={section.items}>
                    {(it, iIdx) => {
                      const idx = () => flatIndex(sIdx(), iIdx());
                      let rowElement: HTMLDivElement | undefined;
                      const longPress = createLongPress(() => rowElement);
                      onCleanup(longPress.dispose);
                      return (
                        <div
                          ref={rowElement}
                          class="switcher-row"
                          classList={{ active: idx() === sel(), "block-result": it.t === "block" }}
                          id={`switcher-option-${idx()}`}
                          role="option"
                          aria-selected={idx() === sel()}
                          onMouseMove={() => setSel(idx())}
                          onMouseDown={(e) => {
                            if (longPress.consumeClick(e)) {
                              e.preventDefault();
                              e.stopPropagation();
                              return;
                            }
                            // preventDefault keeps input focus (and kills the
                            // middle-click autoscroll). A right press opens nothing.
                            e.preventDefault();
                            if (e.button > 1) return;
                            if (e.button === 1) {
                              // Swallow the PRIMARY-selection paste this click
                              // triggers into the (still-focused) search input.
                              swallowNextPaste = true;
                              setTimeout(() => (swallowNextPaste = false), 200);
                            }
                            chooseAt(it, whereOf(e, { allows: allows(it) }));
                          }}
                          onPointerDown={(e) => { if (it.t === "page") longPress.onPointerDown(e); }}
                          onPointerMove={(e) => { if (it.t === "page") longPress.onPointerMove(e); }}
                          onPointerUp={(e) => { if (it.t === "page") longPress.onPointerUp(e); }}
                          onPointerCancel={(e) => { if (it.t === "page") longPress.onPointerCancel(e); }}
                          onContextMenu={(e) => {
                            if (it.t !== "page" || !shouldOpenTextContextMenu(e)) return;
                            e.preventDefault();
                            e.stopPropagation();
                            openPageContextMenu(e.clientX, e.clientY, pageHitTarget(it));
                          }}
                        >
                          <Row item={it} />
                        </div>
                      );
                    }}
                  </For>
                  <Show when={section.loadMore}>
                    <div
                      class="switcher-more"
                      onMouseDown={(e) => {
                        if (e.button !== 0) return;
                        e.preventDefault(); // keep input focus; don't close
                        section.loadMore!();
                      }}
                    >{t("quick-switcher-load-more-results")}</div>
                  </Show>
                  <Show when={section.truncated}>
                    <div class="switcher-truncated" data-search-truncated={section.truncated}>{t("quick-switcher-more-matches-exist-narrow-your-query-to-see")}</div>
                  </Show>
                </div>
              )}
            </For>
            <Show when={(graphResults()?.diagnostics.length ?? 0) > 0}>
              <div class="switcher-empty switcher-error">
                {graphResults()!.diagnostics.map((diagnostic) => diagnostic.message).join(" · ")}
              </div>
            </Show>
            <ResourceFailure of={pageResultsResource.error ? pageResultsResource : blockResultsResource} what="search results" onRetry={retrySearch} />
            <Show when={query().trim() && searchLoading()}>
              <div class="switcher-empty" role="status">{t("quick-switcher-searching")}</div>
            </Show>
            <Show when={query().trim() && !searchLoading() && flat().length === 0 && pageResultsResource.error === undefined && blockResultsResource.error === undefined && !(graphResults()?.diagnostics.length ?? 0)}>
              <div class="switcher-empty">{t("quick-switcher-no-matched-results")}</div>
            </Show>
          </div>
          <Show when={syntaxOpen() && !commandsOnly()}>
            <div id="switcher-search-syntax" class="switcher-syntax" role="region" aria-label={t("quick-switcher-search-syntax")}>
              <For each={SEARCH_SYNTAX}>
                {(rule) => (
                  <div class="switcher-syntax-row">
                    <code>{rule.example}</code>
                    <span>{rule.description}</span>
                  </div>
                )}
              </For>
            </div>
          </Show>
          <div class="switcher-footer">
            <span><kbd>↑↓</kbd>{t("quick-switcher-navigate")}</span>
            <span><kbd>↵</kbd>{t("quick-switcher-open")}</span>
            <span><kbd>⌘⇧P</kbd>{t("quick-switcher-commands")}</span>
            <Show when={!commandsOnly()}>
              <Show when={!currentPageOnly()}>
              <button
                type="button"
                class="switcher-syntax-toggle"
                aria-expanded={syntaxOpen()}
                aria-controls="switcher-search-syntax"
                onClick={() => setSyntaxOpen((open) => !open)}
              >{t("quick-switcher-search-syntax")}</button>
              <button
                type="button"
                class="switcher-syntax-toggle"
                data-open-search-tab
                onClick={() => {
                  const paneId = originPaneId;
                  if (!paneId || !layoutPaneIds().includes(paneId)) {
                    pushToast(msg("quick-switcher-that-pane-is-no-longer-available-close-this"), "error");
                    return;
                  }
                  focusPane(paneId);
                  open(makeQueryRoute(query().trim()), "tab", { router: paneRouter(paneId) });
                  closeSwitcher();
                }}
              >{t("quick-switcher-open-search-tab")}</button>
              </Show>
            </Show>
          </div>
        </FloatingBox>
    </Show>
  );
}

// A single result row body, with an icon tag, label, and (for blocks) a
// highlighted snippet windowed around the match.
function Row(props: { item: Item }): JSX.Element {
  const it = props.item;
  switch (it.t) {
    case "page":
      return (
        <>
          <span class="switcher-kind">{it.pageKind === "journal" ? t("quick-switcher-journal") : t("quick-switcher-page")}</span>
          <span class="switcher-name"><EmojiText text={it.name} /></span>
          {/* GH #353: why did "Research Hub" match "book"? Keep the matched
              alias as display context; navigation still targets the owner. */}
          <Show when={it.matchedAlias}><span class="switcher-alias">{t("quick-switcher-alias", { alias: it.matchedAlias! })}</span></Show>
        </>
      );
    case "create":
      return (
        <>
          <span class="switcher-kind create">{t("quick-switcher-new")}</span>
          <span class="switcher-name"><Rich message={msg("quick-switcher-create-named-page", { name: it.name })} slots={{ strong: () => <strong><EmojiText text={it.name} /></strong> }} /></span>
        </>
      );
    case "command":
      return (
        <>
          <span class="switcher-kind cmd">{t("quick-switcher-cmd")}</span>
          <span class="switcher-name"><EmojiText text={it.label} /></span>
          <Show when={it.binding}>
            <span class="switcher-shortcut">{it.binding}</span>
          </Show>
        </>
      );
    case "block":
      return (
        <SearchResultRow page={it.page} breadcrumb={it.crumb} text={it.text} spans={it.spans} isComment={it.isComment} />
      );
  }
}
