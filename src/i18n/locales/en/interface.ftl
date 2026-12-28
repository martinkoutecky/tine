# Capture, editing, recovery and other small interface surfaces.
# Key chords (Esc, Ctrl+Z, Space), task markers (TODO) and technical units (px) stay unchanged.
capture-page-title-optional-if-empty-appended-to-today = Page Title (optional, if empty → appended to Today)

capture-file-capture = File capture

annotation-body-open-in-pdf-p = Open in PDF (P{ $pageNumber })

audio-overlay-close-esc = Close (Esc)

audio-overlay-back-15s = Back 15s

audio-overlay-back-5s = Back 5s

audio-overlay-play-pause-space = Play / Pause (Space)

audio-overlay-forward-5s = Forward 5s

audio-overlay-forward-15s = Forward 15s

crossing-notice-put-the-query-back-the-way-it-was = Put the query back the way it was

crossing-notice-something-else-was-changed-since-use-the-ordinary = Something else was changed since; use the ordinary Undo to step back to it

crossing-notice-undo-that-change = Undo that change

crossing-notice-undo-use-ctrl-z = Undo (use Ctrl+Z)

crossing-notice-keep-it = Keep it

crossing-notice-don-t-show-this-again = Don't show this again

deep-link-graph-choice-choose-graph-for-tine-link = Choose graph for Tine link

deep-link-graph-choice-this-link-matches-more-than-one-copy-of = This link matches more than one copy of a graph. Tine will remember your choice on this device.

deep-link-graph-choice-cancel = Cancel

editor-autocomplete-searching = Searching…

editor-autocomplete-couldn-t-load-blocks = Couldn’t load blocks.{ " " }

editor-autocomplete-retry = Retry

editor-autocomplete-no-matched-blocks = No matched blocks

external-change-bar-this-page-changed-on-disk-you-asked-to = This page changed on disk. You asked to be told rather than shown, so Tine is still displaying the version you were reading.

failure-boundary-copy-details = Copy details

failure-boundary-retry = Retry

graph-name-prompt-create-a-new-graph = Create a new graph

graph-name-prompt-graph-name = Graph name

graph-name-prompt-cancel = Cancel

graph-name-prompt-creating = Creating…

graph-name-prompt-create-graph = Create graph

graph-name-prompt-folder = Folder:

graph-name-prompt-in-app-storage = In Tine's app storage. It is erased when Tine is uninstalled.

graph-name-prompt-allow-file-access = Allow file access

graph-name-prompt-use-app-storage = Use app storage

# $setting is storage on Android 10 and older, whose permission is called Storage, otherwise all-files.
graph-name-prompt-access-still-off = { $setting ->
    [storage] File access is still off. You can allow it in Android's settings, under Apps → Tine → Permissions → Storage.
   *[all-files] File access is still off. You can allow it for Tine in Android's settings.
    }

graph-name-prompt-app-storage-intro = Without file access, Tine can create the graph only in its own app storage. That has two downsides:

graph-name-prompt-app-storage-no-sync = Another app, such as Syncthing, cannot sync it.

graph-name-prompt-app-storage-erased = It is erased when Tine is uninstalled.

graph-name-prompt-app-storage-instead = With file access, it goes into a normal folder instead.

graph-publish-graph = Graph

graph-publish-open-another-graph = Open another graph…

graph-publish-publish = Publish

graph-publish-export-name = Export name{ " " }

graph-publish-include-every-page-not-marked-public-false = { " " }Include every page not marked public:: false

graph-publish-export-html-and-read-only-app = Export HTML and read-only app…

graph-publish-choose-a-destination-outside-the-graph-the-export = Choose a destination outside the graph. The export stays on your device until you share it.

in-page-find-find-in-page = Find in page
in-page-find-retired-days = { $count } older days not searched
in-page-find-search-journals = search all journals
in-page-find-references-linked = Linked references not searched
in-page-find-references-unlinked = Unlinked references not searched
in-page-find-references-block = Block references not searched
in-page-find-pending-hosts = { $count ->
    [one] { $count } embed or query not searched yet
   *[other] { $count } embeds or queries not searched yet
    }
in-page-find-search-references-linked = search linked references
in-page-find-search-references-unlinked = search unlinked references

in-page-find-find-and-replace = Find and replace

in-page-find-previous-match-shift-enter = Previous match (Shift+Enter)

in-page-find-next-match-enter = Next match (Enter)

in-page-find-close-esc = Close (Esc)

in-page-find-replace-with = Replace with

in-page-find-replace-this-match-enter = Replace this match (Enter)

in-page-find-replace = Replace

in-page-find-replace-every-match-on-this-page-ctrl-cmd = Replace every match on this page (Ctrl/Cmd+Enter)

in-page-find-replace-all = Replace all

mobile-keyboard-toolbar-outdent = Outdent

mobile-keyboard-toolbar-indent = Indent

mobile-keyboard-toolbar-move-block-up = Move block up

mobile-keyboard-toolbar-move-block-down = Move block down

mobile-keyboard-toolbar-soft-newline = Soft newline

mobile-keyboard-toolbar-todo = TODO

mobile-keyboard-toolbar-camera = Camera

mobile-keyboard-toolbar-voice-memo = Voice memo

mobile-keyboard-toolbar-undo = Undo

mobile-keyboard-toolbar-redo = Redo

mobile-keyboard-toolbar-date-picker = Date picker

mobile-keyboard-toolbar-page-reference = Page reference

mobile-keyboard-toolbar-block-reference = Block reference

mobile-keyboard-toolbar-slash-menu = Slash menu

mobile-keyboard-toolbar-editor-toolbar = Editor toolbar

mobile-keyboard-toolbar-stop-recording = Stop recording

mobile-keyboard-toolbar-hide-keyboard = Hide keyboard

page-props-page-properties = Page properties

page-props-block-properties = Block properties

page-props-done = Done

page-props-remove = Remove { $key }

page-props-remove-action = Remove

page-props-tine-can-remove-this-key-but-not-rewrite = Tine can remove this key but not rewrite it: keys may use letters, numbers, _, ., / or -.

page-props-comma-separated = comma, separated

page-props-add-a-property = Add a property

page-props-key = key

page-props-value = value

page-props-add = Add

page-props-any-key-you-like-written-to-the-file = Any key you like, written to the file as an ordinary property.

property-type-no-observed-values = no observed values

property-type-declared = declared

property-type-observed = observed

property-type-declare-type = declare type…

property-type-list-of = { " " }list of

property-type-remove-declaration = remove declaration

rendered-mark-undone = Mark undone

rendered-mark-done = Mark done

rendered-scheduled-click-to-change = Scheduled — click to change

rendered-deadline-click-to-change = Deadline — click to change

resource-failure-retry = Retry

toasts-close = Close

toasts-close-image-viewer = Close image viewer

toasts-copy-image-to-clipboard = Copy image to clipboard

toasts-copy = Copy

toasts-copy-image = Copy image

unsaved-recovery-copy-draft = Copy draft

unsaved-recovery-copy-complete-recovery-data = Copy complete recovery data

unsaved-recovery-unsaved-changes = Unsaved changes

unsaved-recovery-saving = Saving…

unsaved-recovery-retry-saving = Retry saving

unsaved-recovery-keep-working = Keep working

unsaved-recovery-no-pending-page-drafts-if-closing-still-fails = No pending page drafts. If closing still fails, check pending attachments and storage status.

unsaved-recovery-open-page-to-resolve-the-conflict = Open page to resolve the conflict

unsaved-recovery-open-page = Open page

unsaved-recovery-no-page-draft-is-available-in-this-window = No page draft is available in this window.

unsaved-recovery-throw-away = Throw away

unsaved-recovery-throw-away-confirmation = Throw away the text of “{ $name }”? The page has no file, so this is its only copy.

unsaved-recovery-host-unreachable = Tine couldn't reach the save host to confirm all unsaved pages. Unsent edits and open pages in this window remain available below to copy.

unsaved-recovery-loaded-fallback = Open pages in this window (copyable while the save host is unreachable)

row-chrome-expand-all-descendants = Expand all descendants

row-chrome-collapse-all-descendants = Collapse all descendants

block-parts-type = Type

block-parts-start = Start

block-parts-end = End

block-parts-span = Span

graph-row-menu-open-in-a-new-window-already-open-here = Open in a new window (already open here)

graph-row-menu-open-in-a-new-window = Open in a new window

graph-row-menu-open-here-current-graph = Open here (current graph)

graph-row-menu-open-here = Open here

graph-row-menu-show-in-folder = Show in folder

graph-row-menu-copy-link = Copy link

graph-row-menu-copy-path = Copy path

graph-row-menu-remove-from-this-list = Remove from this list

link-depth-embed-depth-is-too-deep = Embed depth is too deep

debug-diagnostics = Diagnostics

graph-open-failure-retry = Retry

guide-open-guide = Open Guide

media-editors-edit-in-draw-io = Edit in draw.io

media-editors-edit-in-excalidraw = Edit in Excalidraw

move-notice-show = Show

manager-the-installed-manifest-could-not-be-validated = The installed manifest could not be validated.

router-close-pinned-tab = Close pinned tab “{ $title }”?

session-unavailable-pdf = Unavailable PDF

session-retry = Retry

toasts-undo = Undo

failure-boundary-slow-operations =
    { $count ->
        [one] Tine is still waiting on an operation that has been running for over { $seconds }s. This is usually why a region fails to appear, and your notes on disk are not affected.
       *[other] Tine is still waiting on { NUMBER($count, useGrouping: 0) } operations that have been running for over { $seconds }s. This is usually why a region fails to appear, and your notes on disk are not affected.
    }
begin-query-unsupported = Unsupported BEGIN_QUERY: { $reason }.
resource-failure-load = Couldn’t load { $what }.
page-props-read-only =
    { $kind ->
        [page] This page is read-only or no longer loaded, so its properties cannot be changed here.
       *[block] This block is read-only or no longer loaded, so its properties cannot be changed here.
    }

backup-restore-confirmation = Restore the snapshot from { $when }?{ "\u000A\u000A" }This restores the { $files } file(s) in that backup to their original locations. Your current state is snapshotted first, so this is reversible.

unsaved-recovery-state =
    { $state ->
        [Saving] Saving
        [Conflict] Conflict
        [NoFile] Has no file
       *[other] Not saved
    }
unsaved-recovery-summary =
    { $count ->
        [one] { NUMBER($count, useGrouping: 0) } affected page. Review or copy your drafts before closing. Copying does not save the graph.
       *[other] { NUMBER($count, useGrouping: 0) } affected pages. Review or copy your drafts before closing. Copying does not save the graph.
    }
kept-text-capture = { $named ->
    [0] Quick Capture
   *[other] Quick Capture “{ $title }”
    }
kept-text-other = Text from a newer version of Tine
kept-text-list = { $count ->
    [one] { NUMBER($count, useGrouping: 0) } text you have not sent or saved
   *[other] { NUMBER($count, useGrouping: 0) } texts you have not sent or saved
    }
kept-text-place-gone = Tine can't tell where this belongs any more, so it waits only here. Copy it to use it.
kept-text-throw-away-confirmation = Throw away “{ $name }”? This is the only copy of the text.
kept-text-copied = Copied.
kept-text-not-copied = Could not copy. Select the text and copy it yourself.
kept-text-waits = { $count ->
    [one] A text you typed is waiting: { $places }.
   *[other] { NUMBER($count, useGrouping: 0) } texts you typed are waiting: { $places }.
    }
kept-text-unreadable = { $count ->
    [one] A file with text you typed can't be read, and was left in place: { $files }
   *[other] { NUMBER($count, useGrouping: 0) } files with text you typed can't be read, and were left in place: { $files }
    }
unsaved-elsewhere-graph = { $name } — { $folder }
unsaved-elsewhere-unnamed = A graph Tine cannot name
unsaved-elsewhere-unnamed-help = Tine does not know which folder this graph is in. If you still have the folder, open it as a graph instead: its texts are with it then.
unsaved-elsewhere-held = Another Tine window or process may still have this graph open. Close the others, wait until they have finished, then try again. Nothing was removed.
unsaved-elsewhere-help = These unsaved texts are not this graph's. Copy what you need, or throw them away.
unsaved-elsewhere-earlier = An earlier text of the same page.
unsaved-elsewhere-deletion = A deletion that was not finished.
unsaved-elsewhere-unreadable = Tine can't read this file: { $file }
unsaved-elsewhere-confirmation = Throw away the unsaved texts of { $graph }? This removes: { $texts }. This cannot be undone.
unsaved-elsewhere-back = The graph's folder is back, or its texts are gone. Nothing was removed.
unsaved-elsewhere-failed = Could not get at these unsaved texts: { $error }
