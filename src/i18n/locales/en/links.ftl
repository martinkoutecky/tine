## Links in graph content: destinations and schemes are never translated.
links-open-custom-scheme-confirm = Open this { $scheme }: link in the app your system uses for it?{ "\u000A\u000A" }{ $url }
links-open-custom-scheme-title = Open { $scheme }: link
links-always-open-scheme = Always open { $scheme } links
links-consent-device-hint = Remembered on this device for all graphs. Forget a scheme in Settings → Editor to ask again before opening its links.
## tine#985: a file: link whose target is outside the graph folder. The path is never translated.
links-open-outside-file-title = Open a file outside this graph
links-open-outside-file-confirm = This link opens a file outside this graph's folder:{ "\u000A\u000A" }{ $path }
links-outside-file-unreadable-name = Some characters in this name can't be shown as they are and appear as � or as a code such as <U+202E>.
links-always-open-outside-files = Open files outside this graph without asking
links-outside-file-graph-hint = Until you close this graph in this window.
links-remembered-schemes = Remembered app links
links-forget = Forget
links-forget-scheme = Forget { $scheme } links
links-no-remembered-schemes = No remembered schemes
links-consent-save-failed = Could not save app link consent. The previous setting has been restored.
links-copy-title = Copy link
references-filter-unlinked = Filter unlinked references
references-search-unlinked = Search unlinked reference text
preview-open-source = Open source
links-opened-in-new-tab = Opened in a new tab
preview-page-actions = Page actions
favorites-block-action = Favourite block
favorites-block-remove-action = Unfavourite block
references-linked = Linked References
journals-upcoming = Upcoming
journal-selection-unavailable = The selected journal day is no longer available.
references-unlinked = Unlinked References
references-loading = Loading…
references-count-stale = Count may be out of date
## The number beside Linked/Unlinked References counts referencing blocks (as in Logseq); GH #755.
references-count-title = { $blocks ->
    [one] 1 block
   *[other] { $blocks } blocks
} on { $pages ->
    [one] 1 page
   *[other] { $pages } pages
}
references-copy-linked = Copy / export linked references
references-copy-unlinked = Copy / export unlinked references
references-copy-linked-title = Copy / export selected linked references
references-copy-unlinked-title = Copy / export selected unlinked references
references-export-source-changed = Couldn’t open the selected references for export. Close the chooser and try again.
references-filter-linked = Filter linked references
references-search-linked = Search linked reference text
references-search-placeholder = Search reference text
references-clear = Clear
references-occurrences = Showing { $shown } of { $total } matching occurrences.
references-summary = { $shown } of { $total } references
references-indexing = indexing…
references-index-pending = Indexing { $total } references… the filter applies when this finishes
references-invalid-search = Invalid search: { $error }
references-index-error = Couldn’t index descendant text; searching visible root text only.
references-index-partial = Some very large reference trees are searched partially.
references-facets = Reference facets
references-facet-cycle = Click: include · again: exclude · again: clear
references-facet-orphan = No match in the current text search · click to cycle or clear
references-groups-linked = Linked reference page groups
references-groups-unlinked = Unlinked reference page groups
references-collapse-all = Collapse all
references-expand-all = Expand all
references-expand-group = Expand references from { $page }
references-collapse-group = Collapse references from { $page }
media-youtube-timestamp-seek = Seek the matching or last played YouTube video
## GH #417: actions on one block reference or embed occurrence in its block
ref-occurrence-actions = Embed actions
ref-occurrence-edit = Edit link
ref-occurrence-edit-title = Edit this link in the block that contains it
ref-occurrence-remove = Remove
ref-occurrence-remove-embed-title = Remove this embed from this block. The embedded page or block is not changed.
ref-occurrence-remove-ref-title = Remove this reference from this block. The referenced block is not changed.
ref-occurrence-remove-ref = Remove reference
ref-occurrence-replace-text = Replace with text
ref-occurrence-replace-embed = Replace with embed
ref-occurrence-target-unreadable = The referenced block could not be read, so nothing was changed.
ref-occurrence-changed = This block changed after it was shown, so nothing was edited. Try again.
written-open-unavailable = This page could not be opened safely. Another page may already use the same file name.
