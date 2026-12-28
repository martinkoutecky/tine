# Changelog

All notable changes to Tine are documented here. Tine is a fast, local-first
outliner that reads and writes a real Logseq Markdown (and now Org) graph.

The format follows [Keep a Changelog](https://keepachangelog.com/); versions use
[Semantic Versioning](https://semver.org/).

## [Unreleased]

- Unsaved texts of a graph Tine cannot find (folder gone or renamed, drive not connected, another graph in its place) can now be read and copied in **Unsaved work**; All graphs says they exist, the recovery notice can show them before you recover them into the open graph, and a checkbox beside them ends that reminder for good.

- The top block of a zoom or of a right-sidebar card now folds there: its arrow, Mod+Up and Mod+Down, Set depth and the fold commands act in that view only and write nothing to your files (it used to fold the block on its page, unseen) (#1089).
- With `:outliner/block-title-collapse-enabled? true` in `config.edn`, a folded block shows its first line only, as in Logseq (#1135).
- A paste into a block is now an Undo step of its own, and so is text you cut or drop there: Undo takes back the paste and leaves what you typed before it, and what you type after it is another step. Undo also puts the caret back where it stood before the change.
- Folding a section under today's journal now folds its block on the Journal sections page, so it stays folded tomorrow and after a restart, and `config.edn` default queries no longer forget their fold each day (#957).
- A `#+BEGIN_QUERY` block stays a query when the block has rows of its own: a fold, an `id::` or another property, a date or a task word, before or after the query. It used to show the query's source, here and in the published site. Its bullet has a fold arrow, as a `{{query}}` block's has (#957).
- A new **Collapse (one level)** command folds the deepest open level under the block you are in; the command of that name before is now **Collapse children** and keeps its keys (#1022).
- A block whose `id::` starts with an invisible character can now be opened from a reference or a search result.
- Quick Capture now shows its text box only once Tine can read a block, so text typed into it right after a start, `[[` included, no longer meets a half-started window. If the block renderer cannot be loaded, Quick Capture now says so, as the main window does.
- A panel or dialog closed with Enter or Space no longer presses the button that opened it (Enter in a field of a page's properties opened the page menu again); a press right after Escape counts; the box on a bullet lets the mouse through and shows two lines again.
- A switched-on plugin that is not running now shows On and says so beside its switch; the expanded audio player plays at the speed it names; a new formula name its own chip could not read is refused; Help opens the documentation; smooth scrolling works in every pane, also after a PDF.
- Moving a graph now names the folder it will really go to (on Windows the question showed both paths run together). On Windows, showing a file or opening an attachment no longer starts Explorer for it, and a window opens in the part of the screen the taskbar leaves free.
- Closing Find puts you back in the block you were editing, also when it was drawn again meanwhile. If you pressed Ctrl+F in another text field, such as a filter, the keyboard goes back there.

- PDF: with Tine's zoom above or below 100 %, a new highlight now stands on the words or rectangle you chose (marks made before stay as saved). Find marks the right letters after an `İ`; fit to height shows the whole page; the page box and the outline go to a page's top as links do; zoom now runs from 20 % to 400 % in every way of zooming; a tab linked to an impossible page survives a restart; and a highlight has one strength on the page and in your notes.

- Text you typed that is still not in the file after a minute is now named in a strip at the bottom of every Tine window, with the time you typed it (or "earlier" for text kept from before) and a way to review it, whatever kept it from being saved (#1146).

### Changed
- `tine prop set`, `tine prop remove` and `tine edit` refuse a change of `title` that would give the page another name, since its links would not follow. The message gives both names and says that pages are renamed with `tine page rename`.
- The `/` menu offers a **Markdown table**, on an empty Markdown block only, beside **Tine table**, the new name of its "Table" ([#1046](https://github.com/martinkoutecky/tine/issues/1046)).
- Tine's own tests and release checks now use the CodeMirror editor, the default, unless they name the old one.
- Tine's Rust tests remove the temporary folders they made when they end, also after a failing test; a test that aborts its own process on purpose can still leave one.
- Both block editors now ask one place what kind of key was pressed; Tab, Shift+Tab and the reload keys do what they did.
- Several questions that one part of Tine's code asked another in pieces are now answered in one place, such as whether a page's text still waits to be saved. Nothing looks or works differently.
- Settings: the caret starts in the search box (not on a touch screen), Up, Down and Enter work in the results, and "System" in the Mode switch stays on one line. The spelling section says which system does the checking and offers dictionaries only on Linux. Tine now says so when it cannot read its settings file, and the graph menu (on macOS also the File menu) has New window for this graph and Open another graph in a new window. (GH #996, #1007, #1114, #1115, #1042, #1108)

### Fixed
- While another program is still writing a page's file in several pieces, Tine no longer saves over it, so the rest of what that program writes is not lost. Tine waits until the file has stood still for 2 seconds, at most 10, and keeps what you type in a recovery copy meanwhile. If no such copy can be made, what you type is saved without that wait. A page that no other program writes is saved as fast as before.
- Plain text pasted with bullets or headings now makes the blocks Tine reads from the same text in a file: paragraphs, blank lines and tables under a bullet stay in that bullet, and the text under a heading stays with the heading ([#1051](https://github.com/martinkoutecky/tine/issues/1051)). Code under a bullet loses the bullet's indentation, as it does in a file. Pasting in Quick Capture works as before.
- A pasted plain-text list whose lines all start with `•`, `◦`, `▪` or `‣`, as an AI chat writes it, becomes nested blocks, on Org pages too; so does one whose lines all start with `*` or `+`. If any other line stands between them, no block is made from the bullets ([#736](https://github.com/martinkoutecky/tine/issues/736)).
- A notice now always fits in the window: a long path in it is broken across lines, its buttons go below the text when there is no room beside it, and a very long message scrolls. Before, on a phone, the notice shown after moving a graph ran off the screen and its × could not be reached.
- A setting that another program writes to `config.edn` at the very moment Tine opens the graph, looks at that file, saves a setting or restores a backup is now in force after the next look at the file. Before, an older one could stay in force until the file changed again.
- After you rename a page, the workspaces that are not open show its new name too, in tabs, their history, split panes, windows, the sidebar and Recent. Before, such a tab showed an empty page of the old name.
- A command that sets a heading, a state, a priority or a tag now changes the block's title and nothing else, and does the same from the keyboard, the `/` menu, a selection, a table or a board. The title is the first line that is no property, date or drawer; the command puts it first, so `TODO` on a block that opens with `id::` becomes a task instead of a mark above its text. Dates alone on a block's first line are its title, so a mark goes in front of them. A heading stays a heading when it becomes a task (`## TODO Text`). A block that opens with code, and a page's properties, are left alone. A card dropped on a tag column gets the tag also when its block opens with a property or an empty line, and completing a repeating task moves its dates on whichever way you do it, several on one line too; dates that do not repeat stay as they are, and so do dates in a quote, a list or a box such as `#+BEGIN_NOTE`. With time tracking on, a task's clock stops whenever its state goes from DOING or NOW to any other, also when a repeating task opens again in the other workflow's state.
- A command that changes several blocks or pages now happens whole or not at all. If one of its steps cannot be done, for example because a page cannot be edited at the moment, everything is put back and Tine says so; before, the steps already made could stay.
- A block whose first line holds nothing but a `SCHEDULED:` or `DEADLINE:` date is no longer in the agenda or in queries for scheduled blocks, and shows no date chip: the line is the block's title, as in Logseq. Before, a date typed as a block of its own below a task stayed in the agenda when the task was done. Blocks an older Tine dated that way leave the agenda too, and no file is changed: pick the date again and it goes on the line below, where it counts, with the time and repeat it had; Clear in the picker removes it. A date the picker did not write (one without a weekday, or a second one on the line) stays in the title; delete it by hand. Removing a property above a date no longer moves the date to the first line ([#1012](https://github.com/martinkoutecky/tine/issues/1012)).
- When a sync tool or another editor replaces a file just as Tine has written it, Tine no longer says it saved yours. Your custom CSS stays in the editor, a setting is put into the other version, and a pasted or imported attachment gets the next free name. A git sync and a restored backup finish the other files and name the one that holds the other program's version.
- In a Tine query (`{{tine-query …}}`), an apostrophe, an `@`, `--` or something like `-7d` inside a page name, a tag or a comment no longer drops a condition you switched off, or refuses the query. `day between [[2026-01-01]] and [[2026-01-31]]` works, and a switched-off line without `and` or `or` no longer breaks the query. A switched-off line keeps the note you wrote in it.
- A condition of a Tine query (`{{tine-query …}}`) that Tine cannot read, such as `stat = 'x'`, stays in the block as you typed it when you change another condition in the query builder. Before, it was saved as `false`, and `content not like 5` as a condition every block meets. A query that cannot be read as a whole, such as `#a and`, opens as text, and its text is replaced only when you save a query Tine can read. A published page says why such a query could not run without showing any of its text.
- In a Tine query, `#[[a b]]` works, and a tag with something left over behind it (`#foo.`, `#it's`, `#ns:b`) is an error that says how to write it and keeps what you typed; before, it silently meant a page of that whole name. A name no page can have is an error too. In `content regexp 'a' and #b`, the part behind `and` is a condition of its own again.
- On Windows, closing or switching a graph, changing the watch mode in Settings, or replacing the graph folder while files in it were changing could, rarely, leave Tine waiting for ever: saves of that graph, its closing or its reopening would not finish. What was on the disk stayed whole. The file-watching library with the fault is updated.
- Typing on a page you deleted, while Tine could not yet move its file to the trash (a folder that cannot be written, a file another program holds, or the moment after a crash), no longer loses the deleted text. Tine keeps both and asks which to keep.
- What you type in Quick Capture (with its title) or in the custom CSS editor is no longer lost when Tine quits or crashes, when you switch graphs, or when you close it with Escape, Back or a click beside it. It is there when you open Quick Capture or that CSS file again, a Quick Capture with the same blocks, and the command **Unsaved work** lists it with **Copy draft** and **Throw away**. Tine keeps it outside the graph and never puts it on a page or into the CSS file by itself. Only filing or saving it, **Throw away**, or **Cancel** or **Reload** in the CSS editor ends it. Escape in Quick Capture therefore no longer clears it, and leaving the CSS editor without **Save** never writes the CSS file. ([#967](https://github.com/martinkoutecky/tine/issues/967), [#1041](https://github.com/martinkoutecky/tine/issues/1041))
- In a grid, a query shown as a table or board no longer has a second, empty one under its results. A board by tags now has one column for one tag however it is capitalised, and typing another spelling selects that column. In a list-type cell of a property in `:property/separated-by-commas`, the items are the ones a query counts, so a `[[page name]]` with a comma stays one item.
- A `title::` typed into a page's properties can be typed to its end. The page still takes the name at each automatic save, but the editor stays open with its caret, also in a sidebar card and in the block you move on to; before, it closed and the other letters ran as shortcuts. While a new title is on its way to the file, opening the page by its old name no longer loads it a second time. Changing an Org page's title in **Page properties…** no longer replaces the page with "Couldn't open this page".
- A macro is known by its exact name, as in Logseq: `{{Embed …}}` or `{{embed-x …}}` is shown as written instead of half working as an embed, and `{{embed [[]]}}` has no fold arrow. A comma splits an `{{img}}` macro's file from its width and height, so `{{img a b.png, 200}}` is `a b.png`, 200 wide. A wide or no-break space before ``` no longer makes the editor act as if in code, and a code-like line after a four-backtick fence closed by three is not read as a property. A line that begins with a backtick is never a property, and a code span that runs over a line end and holds `::` is shown like any other, with its backticks. In Copy / Export, `{{Embed …}}` no longer takes the place of a real `{{embed …}}` of the same page or block. A PDF highlight is found however its keys are capitalised.
- In a block with two writing directions, such as a Persian, Arabic or Hebrew task, Up on its first line and Down on its last line now go to the next block; before, the caret could stay inside the line. This also holds for lines that wrap.
- A `TINE://` link written in capitals opens instead of showing an error. In Chinese Tine the calendar names its months and days in Chinese, and times are written in Tine's language, not the system's. A conflict copy from Seafile or an older Syncthing is labelled with its date. A file or graph folder with `\` in its name keeps it on Linux and macOS. `**bold**` or a minus at the start of a block stays in the previews of duplicate days and sync copies. Tine's own `tine.*` properties are no longer offered while typing. A theme with a malformed colour, or a plugin version the install would refuse, is now refused when it is read.
- With accents ignored in searches, typing `cafe` after `/` now also offers a template or plugin command named "Café", and in a property value the value "Café". A name whose accent is stored as a separate mark is found by the usual spelling. The name written exactly as you typed it comes first, so Enter does not swap it for another spelling (a property key counts as typed when it is the same key, as `my_café` and `my-café` are; a value already in the line stays when you type it again), and typing only a bracket or an accent sign no longer matches every name.
- With accents ignored in searches, the filters of All pages, Namespaces and the query builder now find "Café" when you type `cafe`, as page completion does. The quick switcher no longer offers to create a page, day or alias that exists but offers that page (typing `2026-12-25` offers that day), and remembers a page that has no file once, however its name is written.
- Restoring a backup on macOS or Windows after a folder was renamed only in letter case keeps the restored pages and PDF highlight files in the graph.
- In a short window, or at a large interface size, the whole list on the left of Settings can be scrolled, its close and maximize buttons stay inside the window, the custom CSS editor's buttons stay inside its box, and a first-run page taller than the window scrolls up to its title and close button ([#1140](https://github.com/martinkoutecky/tine/issues/1140)).
- What Tine keeps for a graph outside its folder (open tabs, unsaved text, backups, the last-seen record, waiting shares, reference filters, folded queries) stays with that graph when the folder is renamed, also from outside Tine, or moved with **Move graph**. (In a Git repository with a remote, a rename outside Tine is followed once Tine has synced the graph, or once you have used **Copy link** there and committed the file it makes.) A copy, or another graph put in a folder one used before, starts with nothing of the other's and is not offered its unsaved text or old backups. A graph that you move to another disk yourself, or rename in a file manager on Android, starts there with new tabs and filters; its unsaved text and old backups are still offered. Old backups of another graph can be deleted only after you remove that graph from the graph list. For this, Tine writes the small file `logseq/tine-graph-id` when it opens a graph that has none.
- Adding a property to an Org block that has text after `:END:` now says so, and says to put `:END:` on its own line.
- Right after a start, a block or cell you open now has its editor at once instead of waiting for the editor setting to be read, so typing over a selected cell of a grid, or on the line between its rows or columns, keeps every letter.
- While a menu, panel or dialog is open, shortcuts that only change how the window looks now work too, such as wide mode, document mode and the two-key theme shortcut. A sheet's menu acts on the sheet as it is when you click, or says nothing was done. On a phone, everything at the bottom of the window stands above the editing bar, and the line you type in stays visible when a notice appears there.
- Closing Find folds again what it opened to show you matches, except around the match you stopped on, an open editor or selected blocks, and a fold you make by hand meanwhile stays. What an embed or a query result keeps folded is not searched or replaced until you open it, and the find bar says so. Saving or reloading a page leaves Find's openings alone, the "changed since you last looked" steps fold again when you leave the page, and a comment reply you have typed is kept until you send or cancel it ([#1026](https://github.com/martinkoutecky/tine/issues/1026), [#935](https://github.com/martinkoutecky/tine/issues/935)).
- On the Journals feed, the Journals shortcut, the Home shortcut without a home page and a click on Journals go back to today at the top; Back, Forward and Reopen closed tab no longer put a second Journals feed beside an open one, and Journals tabs that are not on screen survive a restart ([#1084](https://github.com/martinkoutecky/tine/issues/1084)).
- In a split window, pressing outside the panes (the toolbar, a sidebar, a menu, a notice or a dialog) no longer moves you to the first pane. A page or view picked in the left sidebar now opens in the pane you are in; before, it opened in the first one.
- A link to a file means the same file everywhere: the follow-link key opens what a click opens, for files, pictures and PDFs too, and a PDF outside the graph written as a plain full path opens in Tine's reader after the same question. An exported site shows pictures and PDFs whose names have spaces or `%`, and shows a file it does not include as its label with the reason. A folder setting such as `"pages/"` or `"./pages"` is read as Logseq reads it, a change made outside Tine is noticed also when the file keeps its size and time, a new page whose `title::` another page already has is refused instead of making a second file, and changing a favorite keeps the ones added outside Tine meanwhile and lists each once. When the favorites change while you type a group's name or drag a row, you go on typing, and the drag moves the row you took. Renaming a group in the sidebar changes only its name: the properties and further lines of its bullet stay ([#732](https://github.com/martinkoutecky/tine/issues/732)).
- Exporting a static site, a published app or a query no longer holds the attachments in memory while it writes them, so their size no longer adds to the memory an export needs. An attachment that disappears or can no longer be read during the export stops it and is named, and the previous export stays ([#1098](https://github.com/martinkoutecky/tine/issues/1098)).
- Menus, pickers, hover previews, panels and dialogs stand whole in the window, also a small one or with a phone's keyboard up, and scroll inside when they do not fit; the one opened last lies on top. While one is open it stays where it is: a double-click on **Remove** in the properties panel removes one property, and the row stays, empty, until you close the panel. Keys pressed in a menu, picker or panel no longer change the notes behind it, Escape closes only the topmost one, and the focus then returns to where it was.
- On a tablet, the line beside a sidebar can be dragged with a finger or a pen ([#1092](https://github.com/martinkoutecky/tine/issues/1092)).
- A right sidebar you closed stays closed at the next start, also when it still has items in it; before, it showed at the start and could slide away again ([#1123](https://github.com/martinkoutecky/tine/issues/1123)).
- On a phone, at most three parent rows now stay at the top, the nearest ones ([#1128](https://github.com/martinkoutecky/tine/issues/1128)).
- The zones for dropping a tab at a pane's edge are a fifth of the pane on every screen; they no longer stop at 96 pixels, which was small on large screens ([#499](https://github.com/martinkoutecky/tine/issues/499)).
- A selected block and its children are drawn as one box, as in Logseq, instead of a separate stripe for each row ([#995](https://github.com/martinkoutecky/tine/issues/995)).
- A block looks more the same while you edit it: emoji and symbols are drawn as in the finished text, and selected emoji go to Find and search with the words around them ([#1079](https://github.com/martinkoutecky/tine/issues/1079), [#1113](https://github.com/martinkoutecky/tine/issues/1113)), and each calculator result stays beside its line, with long lines wrapping as they do when shown ([#1067](https://github.com/martinkoutecky/tine/issues/1067)). New commands move the cursor to the beginning or end of a block: Alt+A and Alt+E, no key on macOS until you give one ([#1110](https://github.com/martinkoutecky/tine/issues/1110)).
- When another program or device changes a page that is open, a menu, a zoomed view, a sidebar card, a dropped file, a date, a voice recording and Undo now stay with their own block, wherever it has moved, and never act on the block that came into its place. A zoomed view, a sidebar card and the open editor also stay on a block whose text the other program rewrote in its place. If the block is gone, or the other program rewrote its text while a menu, a picker, a file drop or a query result waited, nothing is changed and Tine says so. The same holds when the block's text stands twice on the page and nothing says which of the two it was. **Delete** in a menu, Delete, Backspace and Cut on selected blocks, **Delete row** and **Delete column** also refuse when something below the block changed after the menu opened or the blocks were selected. So do **Collapse all**, **Expand all** and **Collapse all comments** in a menu, and on selected blocks merging, a heading, the task state, removing the author and copying block references. Indenting, moving, dragging and duplicating selected blocks refuse when one of the selected blocks itself changed. **Delete column** refuses too when a cell from another column came into its place. An `id::` written in capital letters now names the same block as in small ones, also for reference counts and in a published site.
- This now also holds in the first seconds after a start, while Tine is still reading the graph: when another program changes a page between two times Tine reads it then, the open editor, a zoomed view, a sidebar card and a menu stay on their block. Before, every block of that page counted as gone.
- **Collapse all** and **Expand all** in a query's **⋯** menu are now two items, and they fold only what the query shows, as the arrows of its rows do. They no longer fold the blocks on their own pages: no file changes, and Undo has no step. They also reach the results further down that are not drawn yet, and the query keeps its folds until you close Tine, also when you leave the page and come back ([#1003](https://github.com/martinkoutecky/tine/issues/1003)).
- Static and live exports now allow 1 GiB of attachments, as query exports do, instead of 32 MiB. An export over the limit names the file that did not fit and the limit; raise it with **Export attachment size limit** in Settings → Graph, which now applies to every export started in the app, or with `--attachment-limit-mib` on the command line ([#1098](https://github.com/martinkoutecky/tine/issues/1098)).
- On macOS, **Export to PDF** now opens the system's print dialog, where **PDF → Save as PDF** saves the file; before, the options closed and nothing happened. On every desktop system, an export that cannot reach the print dialog now says that printing failed ([discussion #1105](https://github.com/martinkoutecky/tine/discussions/1105)).
- On a board grouped by tags, dragging or keying a card to another column no longer puts the tag into a property, date or drawer line, a code fence or a rule, and no longer turns the words after a removed tag into a property, date or task. Such a card now stays where it is and Tine says so.
- A share, or a Quick Capture without a title, that arrives before today's journal exists now gets your daily template first and the captured text after it. New command **Go to today's journal**, without a key until you give it one. The calendar, today in the sidebar, previous and next day and `tine://today` now open that day even when another page lists its date under `alias::`, and no longer open that page ([#1095](https://github.com/martinkoutecky/tine/issues/1095), [#1061](https://github.com/martinkoutecky/tine/issues/1061)).
- In a link to a page whose name holds a link, such as `[[Lorem [[Impsum]]]]`, clicking the inner name now opens that page and clicking the rest opens `Lorem [[Impsum]]`; neither opens a new page named with the outer brackets. The page's title links the inner name, and the doubled brackets are gone from the text ([#1052](https://github.com/martinkoutecky/tine/issues/1052)).
- While you hold the mouse button on a block, it now stays drawn as it was; the markup at the caret shows when you let go. So a drag or a double click selects the text under the pointer, also over bold text, links, code and formulas, and a click beside a line puts the caret at that end of that line, in a table at that end of the cell's text. A click on what one of your macros draws puts the caret at the macro, and a click on a digit, a space or a comma puts it on the side you clicked, also between words of a right-to-left language. Text that you type, paste or insert before you let go goes in where you pressed and replaces nothing you dragged over; copying takes what is highlighted. Code or a table that you scrolled sideways stays scrolled when you press in it.
- A click to the right of an emoji or inline code now puts the caret where you clicked, also where it used to jump to the end of the block ([#767](https://github.com/martinkoutecky/tine/issues/767)). Maximizing and restoring a pane keeps you editing, with the same selection and any word you are composing ([#1062](https://github.com/martinkoutecky/tine/issues/1062)). Down in a sheet title is no longer caught in the property lines below it.
- Renaming a page to a name that holds a link, such as `Dolor [[Impsum]]`, now writes `[[Dolor [[Impsum]]]]` instead of `[[Dolor \[\[Impsum\]\]]]`, which Logseq reads as another page, and a rename now also follows `#[[Lorem [[Impsum]]]]` ([#1052](https://github.com/martinkoutecky/tine/issues/1052)).
- The slash and completion menu stays between the top bar and the editing toolbar and scrolls inside when space is short ([#1065](https://github.com/martinkoutecky/tine/issues/1065)); the boxes over a bullet and a logbook badge are no longer cut off in the sidebar or at the window's edge ([#1097](https://github.com/martinkoutecky/tine/issues/1097)); the text-selection toolbar stands above where the selection starts, not at the left edge of the block ([#1142](https://github.com/martinkoutecky/tine/issues/1142)).
- Git sync and cloning work when your Git settings rewrite the remote's address (`url.….insteadOf` or `pushInsteadOf`, often used to turn GitHub's HTTPS addresses into SSH ones). Tine talks to the address stored in the repository, over HTTPS, so it still needs a sign-in there; before, it refused to sync ([#1109](https://github.com/martinkoutecky/tine/issues/1109)). A remote stored with an SSH address is still refused, and Settings now says how to change it.
- Android: the release app now lets its certificate check download revocation lists, which it was blocking; that block is the likely reason Git sync refused servers with a Let's Encrypt certificate ([#1126](https://github.com/martinkoutecky/tine/issues/1126)). A failed certificate check is now named in the system log.
- A click on a row in a query, Linked References, an embed or a hover preview, made before the row's page has loaded, now opens the editor as soon as the page arrives. It used to do nothing.
- Quick Capture: a line typed while the window is still opening keeps its caret, so `[[` and a page name no longer turns into `[][name]`.
- When a page changes on disk while you are editing it, the review now follows what you type and later changes to the file. The notice goes away by itself when the file already holds your text and only its indentation, line endings or last newline differ, and otherwise it always offers Keep mine and Use disk version (GH #1090).
- On Windows, a save in a WSL folder no longer fails with "changed before directory sync" because reading the file back changes its creation time there (#1033).
- On Windows, when another program such as a sync client replaces a page just as Tine saves it, with a different file of the same size and time, Tine now notices and keeps your text as a conflict. On some drives it took the other file for its own.
- When another program, such as a sync client or an editor, puts its own version of a page there at the moment Tine has saved it and is still checking the file, Tine no longer counts the page as saved and shows the other version in place of your text. It keeps your text, also after a restart, and shows both versions as a conflict.
- The first word typed in Find is faster on pages with many blocks, most of all where blocks have properties.
- When the text reader in the window stops and is restarted, the debug log now says which kind of reading it was and why, without the text that was read. A block it has refused is no longer given to it again by Find, and Find meeting many such blocks or property values no longer leaves page names, links and favorite stars unanswered.
- A voice recording now keeps a Stop control while it runs, also when the microphone permission prompt has closed the keyboard, and its link goes into the block where it started even if you have left that block. If you have opened that block again meanwhile, Tine tells you that the recording is saved and adds the link when you leave the block; if the link can no longer go there (the block was deleted, for example), Tine names the saved file ([#1127](https://github.com/martinkoutecky/tine/issues/1127)).
- Android: **Create a new graph** now asks for file access and makes the graph in your Documents folder, or in another folder you pick, instead of inside the app, where Android deletes it when you uninstall Tine. Without file access, Tine tells you what app storage means before you can choose it. Notices on the Welcome screen are no longer hidden behind it. A graph made earlier is not moved: the Guide says how to see where yours is.
- A table column named `id`, `collapsed`, `logseq.order-list-type` or `tine.…` shows the value and cannot be edited, because Tine keeps those for itself; until now, typing there replaced the block's own `id`. With several grids, boards or tables under one block, a key or a paste acts on the selected one. A key or paste no longer changes a selected cell whose sheet was folded, closed or removed.
- Undo and Redo no longer lose or double a block that you moved, or cut and pasted, from one page to another when one of the two pages has since changed on disk, been closed, renamed or deleted. The same holds when another step between the cut and the paste, or above them, is lost that way. The move and the steps before it on those pages can then no longer be undone, and Tine says so when Undo reaches them or finds nothing left. With Undo limited to the current page, a cut now also waits for its paste when the block has since been cut from there again, instead of losing a block.
- Android: **Create a new graph** now asks for file access and makes the graph in your Documents folder, or in another folder you pick, instead of inside the app, where Android deletes it when you uninstall Tine. Without file access, Tine tells you what app storage means before you can choose it. Notices on the Welcome screen are no longer hidden behind it. On Android 10 and older the advice after a refused permission names the Storage permission, and if the Documents folder cannot be used you can still pick another one.
- Android: when the open graph is in a folder that Android erases together with an app, Tine now tells you once and keeps saying so in Settings → Graph → Graph folder. **Move graph…** there copies it to a folder you pick, compares the copy with the original and opens it there; the old copy stays until you delete it, and Tine refuses to delete it when something in it was added or changed after the move. If Tine is closed while it deletes the old copy, Settings names what is left, and nothing more goes until you ask again. Backup snapshots made before the move stay in the list. If anything stops the move, Tine says why and the graph stays where it was; if it cannot save its settings either, it accepts no typing until you start it again. Clearing away a copy that was not finished removes only what Tine copied; a file you or another app put in that folder stays.
- A rename or merge that a crash or a forced quit cuts off now goes on at the next start as if nothing had happened, also when a file cannot be written yet: Tine keeps trying, and what you type on its pages meanwhile is kept. If another program made a page under the new name in the meantime, the rename stops, the old page and its links stay, and Tine names it. The same holds for new pages from Git sync ([#1041](https://github.com/martinkoutecky/tine/issues/1041)).
- After a crash or a forced quit, a page with recovered text shows that text as soon as it opens, and what you type goes on from it; before, it could show the old file until you clicked, and a key pressed too early replaced the recovered text. Recovered text whose page has no file, such as the first text of a new page, is named and waits in **Unsaved changes**, with **Keep as page** and **Throw away**. **Use disk version** gives up only the text you have seen: if other text arrived meanwhile, Tine asks again ([#1041](https://github.com/martinkoutecky/tine/issues/1041)).
- After Tine is killed or crashes, text it had already written beside a page, but not yet put in place, is now offered as a copy at the next start; it used to stay in a hidden file. Text you type while a save is stuck on a slow disk also gets a recovery copy. A recovery copy that could not be removed no longer replaces what you saved later, and no longer stops saving and typing. The Conflicts list can keep a copy whose page is gone as a page of its own.

## [0.10.0-beta.3] - 2026-12-23

### Changed
- The box over a bullet now opens after a short pause and no longer says "Unknown" when there is no date.
- Folding, colouring or dating a block that is a table, a quote box or a footnote no longer writes into it: the row goes above the content. In Markdown, a fold on a block with a title and no property lines is written after the title, so a block that ends in a blockquote now folds. On a task or heading whose own line opens a table, a box or a quote (`TODO | a |`), the row goes to the end of the block and the line stays whole, in Org except for properties. Under a `>` quote or a footnote an empty line goes before the row.
- A footnote or a definition list can be typed into a block that other blocks refer to, and **Copy block reference** works on it.
- A date typed below a table, quote or box that opens its block stays where you typed it, and leaving the editor no longer moves a date in front of a definition (`: text`) that would swallow it.
- A date, colour or property added to a task or heading that is a `>` quote and has an `id` is still read in a copy of the block, which has no `id`.
- Editing one part of a `{{query}}` keeps the parts Tine cannot read as you wrote them, as long as the block stays a `{{query}}`.
- Editing the `id` cell of a block that also has a `#+id:` line changes the block's own id, not that line.
- A query table sorts, groups and totals by the `id` its cell shows, the first one that is not blank; editing the cell changes that line, never a blank one above it, and a `#+id:` line is no `id`.
- In the query builder, a condition without its argument, such as `(property)`, is no longer marked as not understood, and a condition that cannot be read says why.
- Copying blocks or inserting a template now drops `custom_id`, `custom-id` and `:CUSTOM_ID:` along with `id`, and inserting a template drops either spelling of `template-including-parent`.
- `tine journal 2026-05-04` is 4 May whatever the graph's date format, and `tine journal yesterday` and `--journal=-7d` work too.
- When a block has a property on several lines, the last line is its value everywhere; for `id` it is the first line that is not blank.
- Renaming a table column to a name some rows already use, also as `due_date` beside `due-date`, now refuses and names where. A rename also follows the field in formulas, filters and grouping that spell it another way.
- A table column named like one of Logseq's own properties, such as `Created At`, no longer adds that property to a row that does not have it.
- Enter inside a closed `#+BEGIN_…` box, such as a note, tip or quote, adds a line to the box instead of splitting the block, as in Logseq. A box directly under a list item's text still splits.
- Joining a block into the one above keeps its recorded clock times.
- Setting a property in an Org block that starts with a quote now works, and no longer moves `SCHEDULED:` or `DEADLINE:` lines out of the text.
- Query tables find a column's width and total when the row and the column spell the property differently.
- Opening a table cell and leaving it unchanged writes nothing.
- A page file that starts with a byte order mark reads its first block or title correctly and keeps the mark.
- A block that follows a definition list stays its own block when the page is read again: saving the edited list puts an empty line between them. If the next block is itself a definition, it can still be swallowed.
- Tine's own properties, a PDF page's `file-path` and page fields in query cards are found in every spelling, such as `file_path::`.
- Text being composed in a code block, for example by a voice keyboard, no longer replaces the whole block when the block changes elsewhere meanwhile, such as when it gets an `id::`. If Tine cannot find that code in the changed block, the text is kept as a draft with a message.
- Text pasted while a word is being composed keeps its full-width brackets, and each refused paste offers its own text to copy.
- Shift with any other modifier now opens a link in the right sidebar wherever plain Shift does, on a click and on Enter in the quick switcher. The middle button still opens a background tab. Before, Shift+Alt opened the other pane and Shift+Ctrl/Cmd acted like a plain click (GH #283, #438).
- Ctrl or Cmd with a click on a day or **Today** in Go to date, on the calendar button, on a Linked or Unlinked References crumb or on a reference count badge now opens a background tab, as it does on every link. Before, these controls ignored Ctrl and Cmd: they opened in place or toggled their picker or panel.
- The sidebar of a published site lists journals newest first by date, whatever the title format.
- A search whose text no query block can hold (for example one containing `}`) is no longer saved as a block that shows its source: Tine says why and saves nothing.
- Printing a page shows the text of a referenced block that lives on another page, not its identifier, and a formula wider than the paper shrinks to fit instead of losing its end (GH #915).
- A property value you typed stays in the properties panel when Tine cannot write it yet, for example during a rename across the graph, a backup restore, or a delete that does not go through, also when you add or remove other properties meanwhile. Enter, **Done**, a click outside and Back write it and close the panel only when nothing is left unwritten. Escape drops it. If the page cannot be edited, leaving the panel or opening another one asks whether to discard the value. If the page itself was reloaded meanwhile, the panel closes with a message that the value was not saved.
- A formula stays in its open window when the page is locked and the formula cannot be saved.
- Quick capture into a page that holds one empty bullet, such as an empty journal day, takes that bullet's place instead of leaving it above the captured text, as in Logseq. A bullet you are composing text in with an input method stays.
- Up from the first line of an embed under a comment goes to the row above the embed instead of doing nothing.
- Opening a page in the right sidebar reuses its card, whichever capitalisation the link used, as in Logseq. A session saved earlier may still hold two.
- A page that cannot be edited no longer offers **Table** beside its title.
- Changing, adding or removing one table column keeps the other columns' `tine.fields` text as written, including parts Tine does not know.
- Removing a tag closes the space before punctuation, except where a task marker, a heading or a web address needs it, and adding one to a line that ends in CR LF puts the tag before the line end.
- A plugin command chosen from the command palette with no block being edited no longer runs on a block you start editing afterwards.
- A graph row in the graph menu opens a new window on Shift only where Tine has more than one window, as in **All graphs**.
- Copying query results reads each source page once.
- Only a code block marked exactly `calc` is a calculator, in the editor as in the page and in Logseq. `Calc` and `CALC` edit as code.
- Find in page and copied text show a macro as you wrote it: `{{query (page "A,B")}}` no longer gains a space after the comma.
- HTML tables typed in a note, and tables written as Hiccup, show as tables in the app, in shared links, on published pages and in print. Before, their cells ran together as plain text. Column and row spans, header scope and alignment are kept; of a table's styles, only colours are.
- An `@@html: …@@` snippet can no longer run scripts on a published page: scripts, event handlers such as `onclick`, and script links are removed. Tables, styles, inline SVG drawings and YouTube or Vimeo frames still come out. Page-wide tags (`<link>`, `<meta>`, `<base>`), plug-ins (`<object>`, `<embed>`) and drop-down lists (`<select>`) are left out too. A tag may still open in one snippet and close in a later one in the same block; one you leave open now ends with its block instead of swallowing the rest of the page.
- Quick Capture uses less memory before first use: it is prepared the first time you open it, and from then on at launch. So the very first time you open it on a device is slower, once: about 0.7 s until it takes your first key, against 0.2 s before, on Linux, and 0.5 to 0.8 s on Windows. The **Keep Quick Capture ready** switch in Settings → Journals → Advanced controls this; to keep it off, switch it on and then off. The switch is not shown on Android and iOS, which have no Quick Capture window.
- In Quick Capture, the **Close tab** key (Ctrl+W; Cmd+W on a Mac) and the Mac menu's **Close Window** now hide the window and keep your draft, and its **Enter key** setting no longer shows on phones.
- Keep Both preserves other ID rows and custom properties on conflict copies. If two blocks would still share an ID, the conflict stays open for another choice.
- Block references use the first nonblank ID, including IDs in Markdown property drawers. Editing a block refuses a replacement that would erase its ID rows.
- Carrying unfinished tasks into a journal day that had no file yet now refuses (leaving tasks untouched) if another writer creates that day's file before the carry admits it.
- A plain click on **Journals** now brings forward an existing background Journals tab in another pane and focuses that pane, matching modified Journals clicks.
- A site made with live export or query export now contains the block parser as a file, `app/assets/parser-….wasm`. The web host has to serve it like the site's other files.
- `{{video}}` now plays `.mov`, `.m4v` and other video and sound files, and addresses with a `#fragment`. A file your system cannot play shows its link.
- Leaving the date picker by a click outside writes nothing when you chose nothing. Before, it wrote the day it showed, also over other text in a date column.
- The comment sheet stays open when the window changes size, for example when the keyboard goes away or the phone is turned.
- The label of audio and video from the web shows `My Talk.mp3` instead of `My%20Talk.mp3`.
- A page whose first bullet holds only a block property written with `_`, such as `background_color:: red`, keeps that bullet when the page is saved.
- Published sites now find favorites and the **Welcome to Tine** home page by page rather than spelling (capitals, Unicode form, boundary slashes, and for a favorite also a page's alias or another spelling of a day). Quick Switcher groups **Current page** block hits by the page's file rather than its spelling alone.
- In the sidebar, a page and a journal of one name are no longer marked together, and a favorite stored under a day's alias is marked while that day is shown.
- When a graph cannot be loaded, the message gives the reason in words instead of an internal value.
- Git sync and **Turn off line-ending conversion for this repository** now refuse a graph that is not its repository's top folder with the same explanation as pulling does.
- Sync conflict union on linkable properties (such as `tags::`) now trims plain members like Logseq, preserves link targets such as `[[x,y]]`, and skips incoming `#tag`/`[[link]]` spellings already present in mine.
- Reopening the open graph or starting with another path spelling of the remembered graph now treats it as the same graph instead of closing windows or clearing the sidebar, recents, and tabs.
- Desktop clipboard image paste now encodes PNG bytes losslessly in Rust within the decoder and asset byte limits.
- A journal Favorite is now keyed by its day across date spellings (`2026_11_02` and `Nov 2nd, 2026`) and by its alias, and after a page merge, Favorites keep the first entry of each page or day opened in the merged graph (including across aliases).
- Quick Switcher's learned ranking starts over once per graph (its stored key now uses the graph's session identifier).
- The query builder's live results no longer briefly show an answer from before your notes changed while the query was being prepared; they wait for the fresh one.
- Pasting HTML links and images now preserves non-web schemes (such as `obsidian://`, `zotero://`, and `file://`) as authored while still dropping `javascript:`, `vbscript:`, and non-image `data:` addresses.
- Advanced queries with a plain `not` now follow DataScript's variable scope: a variable inside `not` that was not bound earlier stays local to it (even when a later clause reuses the name), and Tine refuses a leading `not` whose variable has no prior binding (a limit of Tine's query planner; Logseq answers some of these).
- Static sheet export now applies host query properties written with capitals (such as `Tine.View::` and `Tine.Columns::`), matching the app.
- Opening an external link now hands the operating system the parsed, normalised URL rather than raw text, and refuses web addresses that do not parse as a URL. Web and mail links written in another case or with white space before the scheme (`HTTP://…`, ` https://…`, `http:example.com`, `MAILTO:…`) open, as in Logseq; a `FILE:///…` link opens like `file:///…` (directly inside the graph, after the outside-file prompt outside it); and the prompt for another app's link shows the URL that app receives.
- Renaming a page used as a property key to a key Logseq's parser cannot read back (such as `a(b`, `x,y`, `#x`, or `End` in an Org file) leaves that key unchanged, as adding such a property already refuses it.
- Renaming a page now writes a plain `#tag` whenever Tine reads the new name whole, as picking a tag and Logseq do: renaming to `c++` or `📚Books` gives `#c++` and `#📚Books`, not `#[[c++]]` and `#[[📚Books]]`. A name that starts with `+` or `$` is always written in brackets (`#[[$ABC]]`, so it does not close earlier math on the line), and so is a tag inside a query whenever the query would not read the plain one whole (`{{query #[[c++]]}}`).
- A journal is no longer listed as an alias of itself when Tine cannot read its title as a date.
- `tine export query` now accepts only hyphenated block UUIDs (bare or wrapped as `((UUID))`), matching block links and references, and keeps the typed case.
- Pasting Org outlines now keeps `:PROPERTIES:` drawers, `:LOGBOOK:` / planning lines, and column-0 body lines attached to their headline instead of splitting them into separate blocks.
- Property-key validation in the properties panel and page-property writer now follows Logseq's property-name rule (allowing keys such as `a+b` and `a'b`, refusing `#tag`, `a;b`, `a/b/c`, `a/2`, and refusing `end` or spaces in Org), and prepending a page property or folding a CRLF block preserves CRLF line endings.
- Page rename leaves formatted file-link labels (such as `[**Old**](file:x.md)`) untouched to match backlinks.
- Opening a Markdown page whose first childless bullet is `- title:: …` (with no `id::`) now resolves that title on cold open, matching save-time promotion.
- Saving edits to mixed-line-ending Markdown files now pairs surviving lines by content so untouched lines keep their original line endings and continuation layout.
- Native asset serving recognizes `.flv`, `.avi`, and `.wma` with their media MIME types via the shared Rust media table.
- Bare web `.ico` and `.apng` URLs in blocks render as images instead of links.
- Deleted pages, journals, assets, sync-conflict copies, and case-respell leftovers now move to Logseq's `logseq/.recycle/` folder instead of `logseq/.tine-trash/`. Existing files already in `logseq/.tine-trash/` stay untouched on disk, remain counted in Settings, and **Empty asset trash** reclaims Tine's trashed assets from both folders while keeping pages, journals, conflict recovery files, unknown or extensionless files, folders, and Logseq's own `.recycle` entries. With git autocommit on, Tine adds `logseq/.recycle` to `.gitignore` once per device; Tine never commits a new file there, and a repository that already tracks that folder keeps tracking it.
- Journals opens immediately without waiting for the default daily journal template; the template now waits for the graph's reconciled disk view (so edits made while Tine was closed take effect) and applies once to an empty today even if you navigate away or add the template file after launch. If you type in today's journal before the graph has loaded, your notes stay, a quiet line shows where the template may appear, and the template is added below your notes; **Undo** removes it again.
- Date templates and the query date preview accept full month names, such as `<% date: June 16th, 2026 %>`.
- Deleting a read-only page, a page while `config.edn` cannot be read, or a page in the Tine Guide's namespace is now refused at every delete door (window, CLI, browser) instead of moving it to the trash.
- Clicking a block Favorite on the page that holds the block zooms in place and adds a step to Back history; on a pinned tab it no longer opens a new tab.
- A right-sidebar card opened on a page file whose file was retitled or renamed in case outside Tine now shows the page instead of an empty card, and follows the new title like an open page does.
- A page opened through an alias in a new tab or in the other pane is named by the page once it is shown, as with a plain click. A middle-click on a page link or Favorite makes a background tab that keeps the name you clicked until you switch to it; if the alias has moved to another page by then, it opens the new owner.
- Opening a favorite follows its saved name, including journal dates and aliases. Page embeds show live journal edits, and **Open source** opens the file shown in the embed.
- When a block appears twice, Find highlights and scrolls to the same copy. If the match moves, single Replace asks you to check it and try again (GH #208).
- In a grid cell, Enter inserts a line break inside display math. When Enter splits at an existing line break, the break becomes the boundary between the cell and its new child (GH #361).
- Tables, boards, formulas and the property panel treat `Status` and `status`, or `due_date` and `due-date`, as one field, and a cell edit keeps the spelling in the row's property line. Filling a `Due Date` cell on a row without that property writes `due-date` in Markdown and Org, not a line Logseq reads as text, and the sheet shows the value under `Due Date`. Where a row's format cannot carry a column's name, Tine shows a notice and leaves the row unchanged.
- The standalone HTML sidebar lists Page 2 before Page 10 and ignores case, as the app's page lists do.
- Trash placement recognizes a single trailing slash in a configured pages or journals folder.
- Tagged pages, alias groups, namespace lists and the Linked References filter chips sort names without regard to case and put Page 2 before Page 10, as All pages does.
- Middle-clicking an ancestor in a block's breadcrumb in the right sidebar opens it in a new tab instead of replacing the sidebar item.
- Advanced queries can use join wrappers that share the date with a comparison, exclude matches with `not-join`, and list rows only when a separate condition matches somewhere in the graph (GH #1017).
- Git sync refuses a repository whose `core.autocrlf` is set to anything but `false` at every step, as pulling already did: `no`, `off`, `0` or an empty value no longer let fetch and push run and then stop at the pull. For those values and for an unrecognized one, Settings now offers **Turn off line-ending conversion for this repository** when it is safe.
- Carrying unfinished tasks keeps the journal selected when you start, even across midnight. If that journal becomes unavailable or shares its title with a source journal, Tine explains why the carry stopped.
- The task filter and supplemental state-board columns list task markers in the same order as native queries.
- Tine refuses a journal title format it cannot read back as the original day (no year, a two-digit year, no month or day) and uses the default `MMM do, yyyy` instead, showing titles such as **Nov 9th, 2026** with a notice and an explanation in Journals settings. A saved journal view whose old title matches no file or date closes when opened.
- When a rename is busy, Tine says “the rename did not start. Try again in a moment.” In the app, when unsaved changes stop a rename, Tine says “Save or discard them, then try the rename again.”
- Fold state when loading blocks and applying templates now follows the same property rules as outline import, including fold rows after a final quote and whitespace around a fold value.
- Block results from a query expression in a Search tab show the block body, with continuation lines joined and property and planning lines omitted, as in a query block's Search view.
- Once a graph has a Favorites page, that page alone decides your favorites and their order. Tine no longer copies edits of the page into `config.edn :favorites`, and no longer fits `config.edn`'s list into the page when it opens the graph or when `config.edn` changes. A star toggled in Tine changes only the page. The new command **Write favorites to config.edn** (in the Favorites page's menu and the command palette) writes the page's page links, in order, to `:favorites`, leaving out groups and block favorites. Deleting the Favorites page returns to the `config.edn` list. A page with the Favorites marker that `config.edn` does not name is no longer taken over: Tine makes the next free name.
- `tine page delete NAME` no longer deletes the page an alias names: a name only an alias declares is `not-found`. A name two files claim is refused `ambiguous` with the app's delete message, the files in path order.
- Dragging to select blocks in a query or reference result group starts at the drawn row and selects only the drawn rows between the start and end, rather than intermediate blocks from page order.
- When several files claim the source of `tine page rename`, the refusal names each of them.
- Carrying unfinished tasks with their context keeps a journal day's page properties on the day and carries only the branches under them that hold open tasks.
- A property value that starts or ends with a next-line character (U+0085) now keeps it, as Logseq does: a `public:: false` with a U+0085 before `false` no longer marks the page private (so publishing all pages includes it), a `title::` value led by U+0085 names the page with that character, and a `tine.exports:: true` marker with a U+0085 edge no longer marks the exports page.
- A middle-click in All pages, Namespaces or the search workspace now opens the background tab in the active pane, as everywhere else.
- The journal filename migration no longer refuses to rename a journal because a same-day file that is not a Markdown or Org file (an image, a .txt file) sits beside it; it follows the duplicate journal days list.
- A page link in the HTML export whose text is a date such as `2026-11-04` links that journal day. Under journal title and filename formats that read the same digits differently, a journal's own title opens its own day in the HTML export and through a copied `tine://page/…` address.
- Recolouring a PDF highlight while an earlier change is still being saved handles only the recoloured highlight, as long as no highlight was added, removed or reordered meanwhile.
- Global search does less work on graphs with many page headers: it skips simple property lists with numbers or commas (such as `tags:: tag1,tag2`) that do not contain the searched word, when the search is a word of plain letters.

### Fixed
- A page no longer fails with "This page could not be displayed" after the text reader has restarted, which could also happen, rarely, while Tine started.
- Text a page could not take, such as a second `id::` line typed into a block, an unfinished table cell or a value the properties panel could not write, now counts as unsaved: closing the window, switching graphs, installing an update and reloading ask about it or refuse, and **Unsaved changes** shows the text. Before, the window closed without a word.
- Typing in an empty journal day whose file another device or program has just made now goes on in that file: what each side wrote shows as a conflict, which clears by itself at the next look at the file when both hold the same text. Before, the text could not be saved until the page was opened again. If two files have taken the day, the message names them.
- A shared item whose day got its file in the meantime is added to that file. Before, it stayed in the inbox and Tine asked you to retry without end. If the file it was meant for still holds the day but the day now opens another file, the item waits and the message names both; otherwise it goes to the file the day opens.
- A graph with `:feature/enable-journals? false` no longer gets a journal page with the daily template at launch or after midnight, as in Logseq, and today's page no longer keeps a line for that template.
- When a save splits a block (a line you typed became its own block), the new outline appears when you leave the editor, not while you type, and the other blocks keep their selection, zoom, sidebar card and open properties panel. If a property line the panel shows moved to the new block, the panel says so once you type and writes nothing more, and what you typed stays in it: copy the text, close the panel and open it again.
- A block with an `id::` that is cut right after typing on its page keeps the `id::` when it is pasted on another page.
- Renaming a page changes links to files only when they lead to the page's own file. Before, an Org link to a drawing, an asset or a file in another folder was changed too when that file had the page's name. A Markdown link to the page's file (`[x](../pages/Old.md)`) now follows the rename as well, percent-encoding only characters a bare Markdown link needs (such as spaces or parentheses) while keeping accented letters readable; after a merge it leads to the page that was kept, written from the kept file's folder.
- Renaming a page that is used as a property now follows hyphenated property keys (`old-name::` for page "Old Name") across blocks, page headers and Org drawers, and refuses, naming those pages, when some blocks already have both properties (and the new key would be written). Before, such a block ended up with two lines of one property and showed only one of the values. The refusal does not see bare `#+old:` and `#+new:` lines in a Markdown file. A tag or alias change you chose in the rename dialog may be saved first and is taken back when the rename is refused.
- Renaming a page when a link writes one of its sub-pages in other capitals (`[[Old/kid]]` for `Old/Kid`), or changing only the capitals of such a page, no longer stops with "this is a bug in Tine". Renaming a page used as a property to a built-in property name (`title`, `icon`) goes through and leaves that property as it was.
- Renaming a page keeps `#tag` in a query: `#tag Old` becomes `#tag New`, not `#New`.
- `tine page rename`, and `tine block add` on a page that exists, read the graph's file list once instead of twice, and renaming many journal files at once no longer searches the whole list for each file.
- An invisible byte mark (U+FEFF) at the start or end of a page name is no longer part of the name, as in Logseq: such a link opens the page and follows its rename. Two files whose names differ only by it are now one page, listed under the page name conflicts, and a rename of that page stops until one of them is renamed or merged.
- **Copy image** on a very large photo (its PNG over 16 MB) no longer leaves a clipboard that answers nothing, on Linux under X11 or its fallback. Such a photo is now copied as a file only; smaller ones still copy as a file and as an image.
- After leaving a page right after a scroll and coming back, you are at the place you left, not at the one before the scroll. Coming back also finds the right offset after the page grew and the cards of every column in view on a board.
- A page that changes while your finger is on it no longer jumps when you let go.
- Opening a task that a query or Scheduled & Deadline above also shows and pressing Escape no longer jumps to the other copy (GH #944).
- Newer text that waits for you to finish editing a page is no longer lost when Tine then notes that the page's file changed.
- A page that was loading while the window reconnected to the part of Tine that saves no longer stays at "Loading".
- Making a page again whose file is gone keeps the text Tine recovered for it after a crash, instead of replacing it with an empty page.
- If the part of Tine that saves stops, the page you edit says so instead of staying silent.
- The unsaved changes panel says "Loading…" until it knows, instead of first claiming that nothing is unsaved.
- After an action that wrote nothing, Undo takes back the last real change at once.
- Undoing a move between two pages in "Page only" undo mode no longer leaves the block listed on both pages or loses newer typing on the other page. When a newer step on the other page has to be undone first, Tine keeps the step and names that page; redo does the same.
- The unsaved changes panel says "Not saved", not "Saving", for a page with typing the saving part of Tine has not taken yet.
- A page file that is too large, or that is not UTF-8 text, is now described in plain words.
- When you swap or move blocks and then outdent, indent or undo, Tine no longer sometimes saves a neighbouring block with one indentation too many or too few, or with another line ending.
- Renaming a namespace with thousands of pages and links to their files is faster.
- The properties panel of a block with hundreds of properties opens and takes the first letter faster.
- When a file changes outside Tine while you edit one of its blocks, the editor stays on that block or closes; it no longer ends up in another block. Linked References, embeds and query results now keep it open when another block changed.
- A search result, a block link and Find now show a comment also when comments open in a popup or on a phone, and when it is resolved and hidden.
- Moving a row in a large grid is faster: Tine reads only the lists the move changes, not the whole grid.
- While an input method or voice keyboard is still composing, the text on screen is now saved as you go, like typed text, so letters still being composed can reach the file. Before, it was saved only when the keyboard finished or the editor closed, and could be lost (GH #767). Undo during a composition removes the composed text from the screen and the file, and Redo brings it back. Pasting while a word is still being composed no longer loses the pasted text.
- On Android, text that a keyboard or dictation app copies and pastes in one step is no longer lost.
- On Android, the last word composed just before a pasted image, a pasted link or text pasted as plain text arrives in the block is no longer lost. After "Paste as link" the word stays and no link is made, as when you type meanwhile.
- After a page changes outside Tine, a selection stays on the blocks you chose. If one can no longer be identified, or something arrives between them, nothing is selected, so no key acts on other blocks. After such an arrival, Shift+arrow or Shift+click starts a new range.
- A block menu that was open when its block changed elsewhere does nothing and says so. Moving the selection with the keyboard closes an open block menu.
- A key or paste in another window no longer acts on this window's selection.
- Leaving a sheet's page, closing its sidebar card, or removing the embed that shows it (also in page properties) now clears its cell selection; editing beside the embed keeps it. Before, Delete, paste or typing could change the sheet you had left.
- Releasing a column line after leaving the sheet's page no longer resizes that sheet or selects a place there to insert a column.
- Pages left out of a published site no longer use up its limits on sheets. A graph with many private tables and boards could publish its public ones as plain outlines.
- Published sites and printed pages render `embed` and `namespace` macros written with capitals, such as `{{EMBED [[Page]]}}`, as the app does. They used to appear as raw text.
- Tine no longer reads the title and pages of a share link nested too deeply for the share viewer to open.
- When two page files have titles that differ only in capitals (`low` and `Low`), opening the page from a favorite, tab or sidebar now shows the title of the file that opens, not the other file's.
- In simple query collections (`[…]`, `#{…}`, `(…)`), `;` comments and `#_` discarded items are not read as page names, duplicate set items, `::` keywords, unreadable numbers (such as `2024-01-01` and `2026Plan`), and metadata on numeric-leading items (such as `^:x 1:30`) are refused, and trailing display option maps split cleanly after `#tag` queries.
- Renaming a page referenced in a simple query macro now keeps `#_` discarded operands and non-symbol metadata forms intact (while letting sibling macros follow), preserves distinct numeric spellings such as `01` vs `1`, and quotes or brackets renamed operands that EDN would otherwise misread (such as `#[[_foo]]`, `"a]b"`, `"01"`, `"true"`, `"nil"`, `"a;b"`, and `"2026Plan"`).
- Save-driven refresh rounds no longer wait for a pending named template lookup while still counting the template picker read until it settles.
- Editing or toggling a block from a query or backlink result after the page changed shape under it (a block inserted, swapped or moved above it, then a rescan, a preferred-format change, a save made while the graph loads, a page leaving and returning to the index, a reopen or a restart) now changes the block you clicked, not a neighbour. Ticking a task or editing a field in a query or in Linked References also never changes a different block when the page was changed outside Tine a moment before. An open Scheduled or Deadline date picker follows its block, or refuses and says why.
- Cold-start copied links now wait for the reconciled graph view.
- External changes arriving while a page is closing in the save host now apply (or open the "Always ask" bar) once closing settles, pending reloads follow a page title rekey, and recreating a file while editing supersedes a queued removal.
- The unsaved-changes recovery panel and quit prompt now list host-held unopened drafts and warn when the save host cannot be reached, omitting the page count from the quit title while keeping open pages copyable.
- A case-only page rename refused before any file moves now reports its actual refusal instead of warning that the filename may already have changed.
- Links targeting a Windows drive letter without a slash or backslash after the colon (such as `C:docs/note.txt`, `<C:docs/note.txt>`, `file:///C:` or `/C:docs/note.txt`) are now refused in the editor, HTML export, the raw HTML sanitizer and the desktop file, PDF and image openers: they render as text and open nothing. Rooted drive links (`C:/…`, `C:\…`) still open as before. (A string check before any filesystem call; tested on Linux.)
- Escape from a board selection range returns to the card it started on after the board changes underneath it, unless the range was extended again after that change.
- Keyboard single-cell navigation on a board now clamps to each column's cards and skips empty columns instead of selecting empty slots, leaving the board at a column's bottom on Down and at the left edge on Left, while keeping range selection and moving cards into empty columns unchanged.
- Mobile shares stay in the inbox until Tine confirms its own save included them, including shares saved as page properties (GH #608).
- Quick Capture now confirms a successful retry when the capture consists entirely of page properties.
- Renaming a page now stops if it would rewrite a referring page with unsaved edits after its file changed spelling.
- Markdown links such as `../assets/doc.pdf?x=1#page=2` open the PDF at page 2. Links on annotation pages keep literal `#` and `?` in PDF filenames.
- Asset links now open files such as `Invoice_#12.pdf` and `song#1.mp3` dropped into Logseq. A final `#page=N` opens that PDF page. Elsewhere, `#` and `?` are part of the filename.
- With a PDF focused, Ctrl/Cmd plus, minus and zero zoom or reset the document while keeping the interface at its current size.
- When Enter splits a block, it uses the visible caret even if saving has moved property rows above the body (GH #874).
- Reopening a block in the right sidebar after moving it or renaming its file outside Tine shows the block again.
- **Flatten** keeps the original groups and rows if a row refuses the group label as a field value, and shows an error.
- Quick Share refuses a home page name such as `/2026-11-06/` that reads as a journal date.
- Devices with the same marked exports pages now pick the same page for new folder export and Quick Share definitions, regardless of locale. Existing definitions stay where they were saved.
- When the same query is open in two panes, a relevant change refreshes both panes with one read.
- Moving a journal's notes to a page, or carrying unfinished tasks to today, no longer deletes the word you are still composing with an input method in that page's empty bullet: the bullet stays, the moved notes go below it, and the word lands when you finish it.
- Creating a graph refuses Windows device names padded before an extension, such as `CON .notes`, on every platform.
- Published pages render query macros spelled in mixed case, such as `{{Query …}}` and `{{TINE-QUERY …}}`, as queries.
- Moving a journal's notes through its title opens the receiving page after the move saves.
- Today and daily templates use the selected day's file when journal title and filename formats overlap.
- When the graph window retries the same Quick Capture, it keeps the journal day it already selected. A mobile share keeps its journal day once its inbox record is stored.
- After **Create page** in the Quick Switcher saves a file, the switcher opens that file.
- Confirming Delete on a page or journal with no file keeps a file created for that name while the dialog was open.
- Folding and unfolding a block embed with its arrow keeps an authored `collapsed` value such as `Keep this` on the block holding the embed. A copied block whose `collapsed` value is `TRUE` pastes open.
- In a sheet table, pressing a date chip no longer starts a cell selection, and double-clicking a link in a field cell no longer selects the cell or opens its field editor.
- Ctrl+Backspace and Ctrl+Delete in the classic editor keep adjacent blocks separate.
- Modified Backspace in the classic editor follows the platform's delete behavior between paired brackets and quotes. A shortcut bound to a delimiter takes precedence over selection wrapping in both editors, and Ctrl+P/N in an outline block no longer run a command that is bound only to the Up or Down arrow key. Typing `::` in a sheet cell keeps the caret after the colons. The classic editor keeps punctuation literal when editing the raw text of a pasted calculator block.
- In the CodeMirror editor, a primary mouse press on formatted text whose markup is hidden, such as bold, reveals its source instead of first reaching a pointer handler inside it.
- When Tine is closed by a crash or by the system while it replaces a page whose change it then recovers at the next start (Linux, Android, macOS and iOS), that start no longer adds a spurious conflict copy of the page. With git sync on, a pull interrupted this way no longer stops on diverged changes because of such a copy.
- With the default shortcuts, Delete, Backspace, cut, copy, Tab, Enter and paste inside a modal dialog no longer act on blocks or cells selected behind it. A focused dropdown keeps Delete, the arrow keys and Escape under the same rules as other form controls. The mobile toolbar no longer indents or moves blocks in a table title or board card (GH #1128).
- A dialog open in one window no longer blocks Select All after clicking blank space in another window. Delete and Backspace on selected rendered block text in that other window open the block editor with the text selected.
- Right-clicking in a text editing area marked as plain text or with an empty `contenteditable` attribute opens the system text menu.
- On Linux, middle-clicking outside a focused dropdown no longer triggers a paste from the primary selection.
- With "Always ask before applying an external change" on, opening the page in the editor, navigating to it, or a journal feed or sidebar load no longer replaces the version you were reading (or chose to keep) with the other program's: the page keeps its text and asks again. "Use disk version" no longer replaces text you typed after the bar appeared.
- Printing a page right after opening a graph no longer shows the page as it was before changes made while Tine was closed.
- Right after opening a graph, the `tine` commands `page show`, `block show`, `refs`, `search`, `query`, `pages`, `add`, `edit`, `move`, `delete`, `prop`, `page create`, `ref` and `embed` no longer use the graph as it was before changes made while Tine was closed (a new alias, a page or block id another file now also claims): they wait until those changes are read. `tine journal` is not changed.
- In a block whose text starts with a byte-order mark (U+FEFF) or a next-line character (U+0085), renaming a linked page, finding its links and repairing a query's text now place each link and query where the parser read it, where the old placement was off by the width of that character.
- Renaming a page no longer deletes the whitespace around a property or `#+` key that names it: a `#+ old : value` line below a block's first line becomes `#+ new : value`, in Markdown and Org files, and the same holds for `old:: value` lines with a non-breaking or other Unicode space before the `::`, and for Org drawer entries with a tab or other whitespace inside their colons.
- A `#+key: value` line led by the control character U+001A is now a directive wherever it stands in a Markdown block, as Logseq reads it. A property value in any form (`key::`, an Org `:key:` drawer entry, `#+key:`) that starts with U+001A, a byte-order mark (U+FEFF), a non-breaking space or another Unicode space such as U+3000, or ends with one of the last three, is now read without it, as Logseq reads it: where such a value links a page, it links the page named without it (renaming that page keeps the character), and a `public` or `title` value is read without it, so a `public:: false` led by U+001A keeps the page out of every publication.
- In Org files, removing or changing a page property no longer deletes text that shares its line through a lone carriage return, and changing a `#+` page property keeps it a `#+` line.
- Changing a property's value (in Page Properties, through the commands that set page properties, or in a block's property cells) no longer deletes the other lines with the same key (repeated, or after the block's text): every line that is a property of that key gets the new value (`id` lines apart), and each keeps its key's spelling and the spacing around its value. A value is written without the characters a property cannot keep at the start or end of its value (spaces, byte-order marks, U+001A), as Logseq would read it back; a page property set to only such characters is removed, as an empty value removes it, and a block's property cell is left empty. A page property set to a value that starts or ends with a next-line character (U+0085) keeps that character, and a value of that character alone is written instead of removing the property. A Markdown `key::` line or an Org drawer entry led by the control character U+001A is now read as a property, as Logseq does.
- A page save can now keep, as a conflict copy beside the page, a version another program wrote to it in the instant Tine replaced it, where the file system supports an atomic exchange; not on Windows, and not for every page.
- When a display preference cannot be saved, the change still takes effect and Tine says it was not saved.
- Trashing an asset no longer moves it to the trash when a page that uses it was saved by another program moments before and Tine has not shown that change yet: the asset is kept and you are told a page still uses it. On the command line, deleting a block that such a page references now asks first, and deleting a page by a name such a page also claims is refused as ambiguous, as it is when Tine already shows both pages.
- Renaming a page now takes into account pages another program saved or deleted moments before, even when Tine has not shown that change yet. The rename dialog offers to merge into a page saved under the new name, where it used to offer a plain rename that then failed. A page whose save is stuck now blocks a rename that would change it because of a namespace page saved moments before. `tine page rename` renames a page whose duplicate was just deleted, where it used to refuse the name as ambiguous. After a page's title changes, the home page setting stays on the old name while another page saved under that name still exists, and moves when that page was just deleted. Merging a duplicate journal day refuses, writing nothing, when a file saved moments before now opens that day.
- Query exports (in the window and with `tine export query`) and quick shares now include a page another program saved moments before Tine showed it, with the text on disk, and `tine export query --uuid` or `--page` finds a query block or page saved that way. A query export confirmed after such a save asks you to review it again instead of publishing the reviewed, older text.
- A Tine link that names a graph Tine remembers in two copies no longer leaves a copy out of the choice because that copy's `assets` entry is a file or a broken link. Tine asks which copy you mean, or uses the choice you made before, as it does for any two copies; a closed copy that cannot be opened shows its error when chosen. With that copy alone, the link shows the copy's error instead of "not found in any known graph".
- Find in page searches what a block shows, not its source: tags, attributes, comments and styles of HTML and of Hiccup that is drawn, emphasis marks and addresses hidden behind a link's label are not counted; a word written with an HTML entity or split by marks in a property value is found; a property row is found as drawn (`my-key` for a key written `my_key`, one row per key, also for properties written further down in the block); of a PDF highlight the outline counts only the first line it shows, while a table or a reference, which show every line, counts them all, also when the highlight stands in the outline, of this or another pane; a page with a `#+BEGIN_EXPORT` or `#+BEGIN_COMMENT` region is searched (the region itself, which is not drawn, is not); and typing a longer word reads only the blocks that matched the shorter one (GH #208).
- **Replace** changes the highlighted match or nothing. Where the drawn text cannot be traced to one place in the source (a loaded image, an HTML attribute, a macro or a block reference), it refuses and says so. Text in HTML or Hiccup changes only with single **Replace**, and where Tine draws it only if exactly the highlighted word changes in the redrawn block; **Replace all** skips it. In a property row it changes plain values. In a PDF highlight it changes the text shown, never the same word in a hidden drawer or date line above it. A footnote's name changes only with **Replace all**, a bare file path in an `icon::` property is left alone, and a replacement that would form `DOING` does not start a `:LOGBOOK:` clock (GH #208).

### Security
- Tine no longer offers to approve, and refuses to open, a graph whose `assets` link points to a folder above the graph (its parent, your home folder, the disk). Approving such a folder let asset reads and writes reach the graph's pages and settings. A link to the graph folder itself was already refused at open; both now give one message that names the link and the folder. Point the link at a folder outside the graph that does not contain it, replace it with an ordinary `assets` folder inside the graph, or remove it. The folder is recognized by its path once links are resolved; a second mount of it under another path is not.

## [0.10.0-beta.2] - 2026-11-28

### Added
- Renaming a page to a name that is only another page's alias opens a rename dialog instead of refusing outright: it shows the pages linked by that name's aliases, their `alias::` lines and which page the name opens now, and offers only what Tine would carry out, each with what it changes, including links that will open a different page with their text unchanged. **Merge into** (one per page Tine can merge into) merges the page there; **Use the name for this page** removes the alias from the other page's `alias::` line, then renames, and puts the line back if the rename does not happen, keeping anything typed meanwhile (UI-CM-ALIAS-RENAME-DIALOG).
- Merging two pages that both have a `tags::` line leaves the remaining page with one `tags::` line holding both pages' tags; the merge question shows them. If the merge does not happen, both lines stay as they were (UI-CM-MERGE-UNITED-TAGS). The kept page's tags are saved before the other line goes, so a crash in between never leaves a tag on neither page (REG-CM-HELPER-TAG-ORDER).
- Renaming a journal day (double-click its title and type a name) offers to move the day's notes to the page you typed: a new page, or an existing one after its own blocks. The dialog lists the pages whose links keep opening the day. The day keeps its properties and its `alias::` line and gets one block, `Moved to [[name]]`; the day and the page are saved together, so a move that cannot happen changes neither (UI-CM-DAY-MOVE).
- When a rename stops because several files claim one name, a dialog lists the files and offers to keep one and merge the others into it, then tries the rename again, instead of only refusing (UI-CM-CONTESTED-MERGE).
- A journal day's title tooltip now says "Double-click to rename", as a page's does, since renaming a day (moving its notes to a page) has no menu row.

### Changed
- The parser (lsdoc v0.5.13) reads a property drawer whose delimiters share a line with other text as Logseq does: a drawer opened right after another drawer's `:END:`, or a second drawer whose own `:END:` has text after it, is part of the block's properties; text after an `:END:` ends the properties there, so a `key::` or `#+key:` line below it is no longer one of them; a second drawer holding a line that is not `:key: value` adds none of its entries. Files that keep every `:PROPERTIES:` and `:END:` on a line of its own, as Logseq and Tine write them, read as before.
- Typographic replacements are on by default (arrows and dashes such as `->` and `--` show as → and –; your files keep what you typed), and the editor shows the same glyphs in text, with the typed characters only where the cursor touches them, so clicking into a block no longer changes how they look. While Find in page is open they show as typed, so the match Find highlights is the one Replace changes. Settings → Appearance → **Typographic replacements** → **Off** shows them as typed (reverses the GH #583 default; the classic editor still shows the typed characters while editing).
- The published conceptual model in `docs/conceptual-model/` is now the model Tine's rename and merge follow: its rules, its proved guarantees with the assumptions they rest on, and the Lean proofs that build it.
- Folder publications and the new quick-share format carry selected page sources and reduced reading settings for the browser core. Existing generation-1 links keep their pinned viewer.
- Folder publications and generation-2 quick shares run queries in the reader, using the viewing day for relative dates. Re-sharing a generation-1 link creates a new link and preserves the original share.
- Folder publications and generation-2 quick shares open their graph and run graph reads in a worker so the browser stays responsive. The reader shows an error if the graph engine fails.
- Query export reviews show shared pages and the source graph's row count. Including the query text runs it live on the export's home, where “this page” means the home.
- Generation-2 shares carry custom macros named by the shared sources and their definitions, with built-in names resolved by the viewer. The share opens with up to 200,000 blocks and displays a limit notice from the 257th distinct live query location.
- Publication readers report worker loss during startup. Exports preserve multiline display names, and generated home titles that would claim a journal date use the ordinary-page collision rules.
- Exports and quick shares build their private copy of the exported pages in memory instead of writing it to a temporary folder in the app cache and reading it back, so an export writes nothing but its output. Queries sorted by recency in an export use each page's file time, as in the app. An export made while `config.edn` has a change Tine has not loaded yet names and sorts its pages as the app shows them, instead of by the unloaded settings. A static or live export that runs while Tine reloads `config.edn` hides the same properties, and opens on the same default home page, as the pages it selected, instead of mixing the old and the new settings; building an export no longer holds a second copy of every exported page's text.
- The graph switcher's rows no longer have a ✕ that removes the graph from the list, so a click meant to switch graphs cannot remove one. Remove a graph from the list on All graphs or from the row's right-click menu in the switcher (GH #1015).

### Fixed
- A property named `properties` or `end` (a sheet column, a checkbox, the page properties form) is no longer read from the drawer's own `:PROPERTIES:` or `:END:` line, so setting or clearing it no longer overwrites or deletes that line, and setting a Markdown property listed right after a drawer whose `:END:` has text after it, or after a carriage return, no longer writes over the wrong text. An Org block whose drawer shares a line with other text (`:END: keep`, a second drawer, `#+title:` right after `:END:`) now shows that drawer as text in the editor, so a save keeps every byte, and merging such a block into another is refused instead of dropping the other block's id. In an Org file whose lines end in a bare carriage return, an `#+key:` line that follows another on the same line is no longer a page property, because removing it deleted the whole file; Logseq still reads it (REG-DRAWER-DELIMITER-WRITES).
- Typing in, ticking or clearing a table or board cell for a property column no longer changes a property line spelled differently that Logseq reads as the same property, such as `ready::` under a `Ready` column or `a-b::` under `a_b`. The cell changes nothing and a notice names the other spelling: a checkbox keeps showing the saved value, the date picker closes as after a date is set, and a text or number cell keeps what you typed, so submitting it again is refused the same way. Picking a date or a list value and dragging a board card between property groups refuse the same way. Flatten leaves such rows unfilled, still moves them, and says how many. Cells on rows without another spelling save as before (related: tine#1047, UI-SHEET-CELL-OTHER-SPELLING).
- In a grid cell, Backspace in an empty sub-block (the cell's first), or Delete at the end of the cell's text before one, now removes that empty sub-block, so typing, Enter, then Backspace no longer leaves it behind; non-empty blocks are not merged (GH #874).
- In a table or board (of a query's results, or of a block's children), Delete at the end of a row's title or a card no longer merges into it the next block of its page or message, which the table or board does not show; nor do Ctrl, Alt or Meta with Backspace at its start in the classic editor merge it into the block before it or delete an empty row. These keys now leave every other block as it is, show no message and keep the editor where it was; a command bound to the key (Clear block) and typed text are saved as before (related: tine#874, UI-SHEET-RECORDS-DELETING-KEYS).
- While you edit a block in the CodeMirror editor, links, tags and block references drawn in it show the text cursor instead of the hand, since clicking one there shows its source to edit rather than opening it; outside editing they keep the hand. Text and code drawn inside one of them (a referenced block's code or calculator lines, for instance) shows the text cursor too, since a click there also shows the reference's source; elements with their own cursor (a resize grip, the code language button, an embedded video or web frame) keep it (UI-CM6-LINK-CURSOR).
- Delete or Backspace over text selected without editing no longer deletes text you did not select (in `<b>hello world</b>`, selecting `lo w` used to empty the block). The key now writes nothing to the block's text, except a pending table cell entry, which is saved first as a click saves it: it opens the block's editor with that text selected, as clicking at its two ends would, so you see exactly what the next Delete removes. A selection reaching into content shown from elsewhere (an embed, a block reference, a query result or a macro's output) writes nothing either. A click or this key inside a code block written in the block now opens that code block even when an embed, query result or block reference above it shows code of its own; before, it could open the block's next code block or none. Holding the key does not go on to delete in the editor (UI-RENDERED-DELETE-OPENS-EDITOR).
- With a query block selected, **Collapse (one level)** and **Expand (one level)** now also fold or open the results whose page group is not drawn yet, when the command folds or opens the results themselves: scrolling down shows them as the command left the first ones. Before, only the groups already drawn near the screen changed. Results on read-only pages keep their own fold (GH #1004, UI-GH1004-QUERY-FOLD-LATE-GROUPS).
- Ctrl/Cmd-click, middle-click and Alt-click on **Journals** (left sidebar, toolbar and the toolbar's overflow menu) do what they do on a page link: the feed opens in a background tab or in the other pane, and the main page stays where it is. Before, Ctrl/Cmd and Alt replaced the main page with the feed, and middle-click worked only on the sidebar entry. When some tab of the window already shows the feed, in any pane, these clicks bring it forward instead of opening another one; Alt-click on a layout that cannot split (a phone) opens the feed in place, as a plain click does. Not claimed: a feed tab opened this way can later duplicate through history steps (Back, Forward, Reopen Closed Tab, Undo); restart keeps one (GH #1050, GH #1014).
- With `yyyy/MM/dd` journal titles, Namespaces updates the placement of a journal day when its month page is added or removed. Journal rows in Namespaces open and can be favorited as journals (UI-CM-SLASH-DAY-TREE-PARENT).
- The plugin package checker (`npm run plugin:check`) now validates a manifest with the same parser Tine runs when it installs a package. It used to pass manifests that parser refuses, such as a name over 80 characters, a capability, platform or contribution listed twice, or an over-long title or description. A refusal carries the refused field's error code and Tine's reason, and only the first refusal is reported; an invalid setting default now reports `manifest.settings-default`, and a colour setting on API 0.2 `manifest.settings-type`. The installer's own checks (a supported platform, the stored size) are not part of the checker yet (REG-PLUGIN-CHECKER-HOST-PARSER).
- A FIFO, socket or device node in the assets folder (as a sync tool or another program can leave there) is refused as "not a file" when Tine reads or streams it, without waiting; before, the read could hang until something wrote to the pipe. Asset reads and streams, files you pick from your device and external PDFs now share one checked opener; reading a range of a graph PDF and parsing a page from disk do not use it yet (REG-ASSET-FIFO-READ-BLOCKS).
- If saving the **Sticky parent bullets** setting fails, the toggle goes back to the value it showed before, as the other device settings do, instead of showing a value that was never saved (REG-STICKY-PARENTS-SAVE-ROLLBACK).
- A date picked with the date picker on an empty block, or on one that opens with a logbook, an `id::` or another property, is now written after an empty first line, `-` then `  SCHEDULED: <date>`, instead of as the block's first line, which Logseq reads as its title (GH #1012, UI-PICKER-UNTITLED-PLANNING-1012).
- **Remove author** is listed in the command palette whether or not a block is selected or being edited (GH #918). Run with no block that has a removable author, it changes nothing and says so; before, the palette hid it then, though Settings > Shortcuts listed it.
- A text selection that ends in a query's results, its "No results" line, or a notice shown in place of a query (a part that could not be displayed, "Embed depth is too deep") is no longer taken for the block's own text: Delete or Backspace on such a text selection changes nothing, where it used to remove the query's source from a heading, a quote or a callout. The same holds for a text selection that ends in the title of a callout holding such generated text, which used to delete from an edge of the whole callout. A block selected as a whole is deleted by these keys as before (UI-RENDERED-DELETE-QUERY-OUTPUT, found while fixing tine#1000).
- **Collapse (one level)** on a block whose children are block embeds folds each embed, as its own arrow does, and leaves the block open, instead of folding the block itself (GH #1032). The fold is saved on the block holding the `{{embed}}`, never on the embedded block, and one Undo opens them all again; **Expand (one level)** opens them the same way. Embeds that have children of their own, show a read-only block or show another embed keep their earlier behaviour, and so does an embed a query among those children also shows as a result (UI-GH1032-ONE-LEVEL-EMBED-CHILDREN).
- On Windows, Tine's window no longer opens taller after every restart (GH #1043). Without the native frame (the default), a window restored to its saved size came back one title bar taller (31 px on Windows 10, 30 on Windows 11), and saved that taller size at the next close, so it grew at every start. It now opens at the size it was closed with; the native-frame setting was not affected (UI-GH1043-WINDOW-RESTORE-SIZE).
- Text entered with voice typing or another composing keyboard on Android is no longer lost when you tap another block before the keyboard has ended its composition (GH #767). The tap closed the editor without saving the text still being composed; the editor now saves it as it closes.
- In tests that replay what Android sends, an Enter key pressed right after a composing keyboard (such as a Chinese one) finished a word keeps that word and splits the block once; before, the block could be split without the last composed word. On Android systems whose keyboard input goes through an EditContext, a finished composition is now saved and Enter after it splits the block; before, Enter did nothing and the text was not saved (GH #767; internal: UI-GH767-ENTER-AFTER-COMPOSITION-KEEPS-TEXT).
- While an input method composes in a block (a Chinese one, for example), bold text and other formatted runs after the caret no longer vanish until you leave the block (GH #767).
- Tine Beta's Linux `.deb` and `.rpm` install next to stable Tine's (#1011). Both packages installed the same `tine` command, icons and man pages, so installing the second one stopped with "trying to overwrite … which is also in package tine". The Beta's packages now carry their own names: its command is **`tine-beta`** (the launcher entry is unchanged), so scripts and shortcuts that start a packaged Beta with `tine` need the new name. One time only: updating a packaged 0.10.0-beta.1 from inside the app installs the update but cannot restart it; start Tine Beta again from the launcher. The AppImage and Flatpak are started as before. The hints the command line prints (a usage line, "stop it with …", "use … prop set --page …") now name the command it was started as, as its usage lines always did, so a packaged Beta says `tine-beta` where it said `tine` (and Windows says `tine.exe`).
- In the new CodeMirror editor, the `**` around a bold word (and other asterisks) are drawn at one height; some sat lower than others depending on the neighbouring characters. (tine#1019).
- A default journal query in `config.edn` that lists open tasks scheduled, due or on a journal day before a date, such as "Incoming and overdue" with `(or-join [?h ?d] (and (or [?h :block/page ?p] [?h :block/ref-pages ?p]) [?p :block/journal? true] [?p :block/journal-day ?d]) [?h :block/scheduled ?d] [?h :block/deadline ?d])`, now runs instead of showing "Tine can't run this query from config.edn yet": each task matching any of the alternatives is listed once. The `or` or `or-join` must not be wrapped in another `or-join`, and each alternative must be a scheduled date, a deadline, the day of the block's journal page or the day of a journal it references; anything else is refused. The older `(or [?h :block/scheduled ?d] [?h :block/deadline ?d])` is now refused too when a comparison on `?d` comes before it, when `?h` is bound by `:in`, or when it or its comparison is wrapped in an `or-join`. In the first case DataScript reports an error where Tine listed tasks; in the second Tine ignored the binding and listed every matching task. An `or-join` decides which variables are visible outside it, which Tine does not work out for these groups, so it refuses them all, including the ones it answered correctly before (GH #1017, REG-OG-GH1017-OR-JOIN-DATES).
- With auto-pairing on, typing `"` or a backtick right after a letter or a number no longer adds a second one: adding the closing quote to `"hello` gave `"hello""` (tine#1020).
- With **Author marks** set to **Thread**, the strip a block keeps for the author chip is 68px wide on every device (it was 96px on desktop and 64px on a phone), so on desktop the text gets back about 28px of width and a six-letter name such as "Claude" still fits; a name longer than the strip is cut with an ellipsis, as before, and `--tine-author-gutter` still sets the width (GH #994).
- The Workspace control in the top toolbar is a grey icon button like the buttons beside it, without the blue tile and the drop-down arrow; it opens the same menu. The sidebar's workspace switcher is unchanged (GH #1024).
- On a phone or tablet the buttons beside a page title (Table, Share, the star, **⋯**) are always visible; before, the star and Table appeared only after a tap. A journal that shows the carry buttons on a narrow screen still leaves Share and the star to its **⋯** menu, to make room for them. The buttons move as one group, beside the title or below it, and **⋯** is last (GH #1025).
- On macOS, Cmd+Y redoes, as it does in Logseq, next to Cmd+Shift+Z; before, it did nothing. Ctrl+Y stays the system's yank there, and stays Redo's second key on Windows and Linux (GH #1044, UI-GH1044-MAC-CMD-Y-REDO).
- A plain click inside a query's results (beside or between results, between two pages' results, on "No results", in a table cell) no longer opens the query block in the editor and jumps the page. To edit the query, click its header beside the title, or the block's edge (tine#1000).
- A file dropped from the file manager goes after the block under the pointer, and a drop beside the blocks now writes nothing and says "Drop a file onto a block to insert it.", as in Logseq. Before, such a drop could link the file into an older journal file that was not on screen. On Linux and macOS with a display scale above 100%, the drop point is no longer shifted up and to the left of the pointer (#1039, UI-GH1039-FILE-DROP-TARGET).
- A journal created from the default journal template shows the template's heading blocks as headings (and its task markers and properties) right away, instead of as plain text until Tine restarts; a page the template came from keeps its headings too (GH #1036, UI-GH1036-TEMPLATE-JOURNAL-FACETS).
- Git sync no longer spends minutes at "Syncing…" on a large graph before any network traffic (#1034). Before each fetch and push it checks that Git would not convert line endings or content on checkout; it asked Git about every tracked file, six questions each (25,000 files: 150,042 questions, minutes on Android shared storage). When the repository has no attribute file (no `.gitattributes` in any folder of a tracked file or in the index, no `info/attributes`, no `core.attributesFile`, no global or system attributes file), no file can convert, so the check now looks once in each folder instead (25,000 files in 250 folders: 255 looks). Repositories with an attribute file are checked file by file as before, and every repository sync refused still refuses (REG-GIT-SYNC-ATTRIBUTE-SCAN-PER-FILE).
- The PDF viewer's search box no longer stops taking characters while you type a second search (GH #1037). A found match was selected in the page text, and the keyboard followed that selection out of the box. The match is now highlighted without being selected, so the box keeps the keyboard until you move it. A system web view too old to highlight this way (WebKit before 17.2) keeps the old behaviour (UI-GH1037-PDF-FIND-KEEPS-TYPING).
- On macOS, Option+Left and Option+Right move the caret by a word again while you type in a block or another text field (Quick Capture included), instead of going Back and Forward; anywhere else they still go Back and Forward, and **Cmd+[** and **Cmd+]** work as before. Option+L, K, B, W and D also stay with the editor and type their symbols (such as ¬ or ∑): on macOS Clear block is Ctrl+L, Kill line before Ctrl+U, Backward/Forward word Ctrl+Shift+B/F and Forward kill word Ctrl+W, and Kill line after and Backward kill word have no default key, all as in Logseq, so in a block those Control keys now run these commands. Move block up/down keeps Option+Shift+Up/Down, and other platforms keep their keys. A key you set yourself for Back or Forward still goes Back or Forward, even while you type. If you had set one of these Control keys for another command, check Settings → Keyboard shortcuts: the new default may now take it (GH #1040, UI-GH1040-MAC-OPTION-KEYS).
- An expanded block embed shows its root bullet and the heavier guide under it in the embed accent again, as in 0.9, with **Color indent guides by level** on or off; since 0.10 beta both were the ordinary color (#1002, UI-GH1002-EMBED-ACCENT).
- Block and page embeds no longer leave an empty band below their last row, and neither do query and reference groups or right sidebar items: since 0.10 beta each kept a page's bottom spacing (#992, UI-GH992-EMBED-GAP-BELOW).
- Completing a page link or a tag in Quick Capture no longer shows the red error "Could not load page icons. They will retry when shown again." a dozen times, and a block reference or a pasted image there no longer shows "Couldn't resolve block references" or "Couldn't read a file from this graph's assets". Nothing was lost: the capture window asked the graph for icons, blocks and image files it is not given. There, references show no page icon, a block reference shows its id and an image shows the "preview unavailable" placeholder, as before (UI-CAPTURE-NO-GRAPH-READ-TOASTS).
- A graph switch refused because of pages whose changes cannot be saved now names those pages by their file path (the first three, then a count), instead of a message that named nothing (tine#1041).
- A Quick Capture whose first save did not go through is no longer lost when you file it again after choosing **Use disk version**. Before, if the capture landed in a page whose file had changed outside Tine and you then took the disk version (which drops the captured block), filing the same capture again reported it saved and emptied the capture window, although the text was in no file. Filing again now reports a capture saved only when one of Tine's own saves wrote the captured blocks. Otherwise the capture window keeps the text, says that Tine can't confirm the capture was saved, and offers **Start a new capture**, which files the kept text as a new capture. Tine never inserts the text a second time on its own. Where it cannot tell (for example the captured block was moved to another page before its first save went through), it also keeps the text and asks you to check the page (UI-CAPTURE-UNPROVED-RETRY).
- Unsaved text that Tine recovered for a page whose file changed or disappeared no longer stops you from switching to another graph, as long as no window has worked on that page since. Tine keeps that text in its app data, and recovers and reports it again the next time you open the first graph. A window has worked on such a page once you put the cursor into one of its blocks (a click or a text selection in it is enough, also when you change nothing), once a command changed it or tried to (ticking a task, Copy block ref), or once “Recover into this graph” reloaded it; from then until the conflict is resolved the switch is stopped and names the page, and closing the window or quitting asks as before. Right after a start the switch can still be refused once, until Tine has written its recovery copy (tine#1041, UI-GH1041-SWITCH-PAST-HOST-DRAFT).
- A Quick Capture titled with another spelling of an existing page (`inbox` for `Inbox`, `2026-11-02` for that day's journal, or one of the page's aliases) is now saved into that page, the one a link with that text opens; before, it was not saved and the text stayed in the capture window. The same holds for the default capture page in another spelling, and for the built-in `quick capture` page an untitled capture uses when journals are off (it lands in `Quick Capture.md` if that is the page's file). A shared item whose journal day was replaced by another file of the same day while the share was being recorded now stays in the share inbox and lands in the day's own file next time, instead of going into the other file (UI-CAPTURE-TYPED-SPELLING).
- After a crash while Tine was putting a renamed page's original back, the next launch could release Tine's kept copy of the original as soon as the file's text matched, even if the file or the folder holding it could not be synced to disk; a power cut after that could lose the original. Tine now keeps its copy until that very file is flushed, reread unchanged and every folder above it synced, checks this again at each later launch, and still lets Use Disk finish when the other page of the rename already holds its text. On drives that cannot sync folders at all (network drives, Android shared storage), the file's own sync and matching text are enough, as for every save there (REG-LAUNCH-CUSTODY-SECOND-CUT).
- A `tine-settings.json` saved with a UTF-8 byte-order mark (as some Windows tools do) is read normally instead of as defaults, and Tine Beta no longer moves its settings folder aside and replaces your settings with the released Tine's when it cannot read that file; while the settings file cannot be read, no backup is deleted, since the number to keep is unknown (#1042, REG-GH1042-SETTINGS-BOM).
- Settings → Graph → Git no longer wipes what you type: the sign-in username and the commit interval keep your text while the git status refreshes, and a refused sign-in keeps the username (only the token is cleared). If the repository's remote changes to another server while the sign-in form is open, the form starts fresh for that server instead of keeping the previous server's name and token (#1035, UI-GH1035-GIT-FIELDS-KEEP-TYPING).
- In a graph kept in a folder inside a larger git repository, an automatic commit no longer records the whole graph folder as deleted when git cannot read one of the repository's folder objects (a damaged object store); the commit fails instead, naming the folder (REG-AUTOCOMMIT-GRAPH-SUBTREE-UNREADABLE).
- A picture a note shows through an uppercase `ASSETS/` folder (`![x](../ASSETS/photo.png)`) is no longer listed as unused media or offered for trash (REG-ASSET-LIVENESS-READER-OWNER).
- A file a note uses is no longer listed as unused media or offered for trash when the note spells it differently from the file: in another letter case (`Pic.png` for `pic.png`), with an escape or a `?rev=1` suffix under an uppercase folder, in a `{{video}}` macro, as a bare PDF link (`[g](guide.pdf)`), in a PDF highlight page's `file-path` property (Markdown or Org, any letter case), as an HTML entity, in an `{{img}}` macro whose size follows a zero-width no-break space, or through a link that climbs out of `assets/` and back in to a file without an extension (REG-ASSET-IN-USE-OFFERED-FOR-TRASH).
- Your own files whose names only look like temporary files are no longer ignored. A file under `assets/` whose name starts with `.tine-` (for example `.tine-report.tmp`), or a file in a `.tine-` folder you made there, or in a folder named like a temporary file, now updates in Tine when another program changes it. Automatic git commits now include files such as `.notes.md.1.2new.tmp` or `.notes.md.01.2.tmp`. Automatic git commits now leave out every temporary file this or an earlier Tine version writes; before, they included Tine's tagged temps (`.new`, `.capture`, …) and its `.tine-tx-…tmp` files, and a temporary file an earlier version committed stays as it is while it is on disk, so a pull still fast-forwards; once you delete it, the next commit records the deletion (REG-TEMP-NAME-LOOK-ALIKES).
- On Windows, a graph whose configured pages or journals folder sits under a file (or names a file as `x/` or `x/.`) now reports the problem, as it does on Linux and macOS, instead of opening as if the folder were not there; a configured folder with a `:` in a name (which Windows reads as a drive or a hidden stream) is refused (REG-WINDOWS-LAYOUT-UNDER-FILE).
- Blocks with many Hiccup or raw-HTML elements that set a text colour render faster again: Tine checks all of a block's colour styles in one step, and a colour used many times is checked once (for 10,000 coloured elements, about 4× faster with distinct colours and 60× faster with one repeated colour).
- Published sites, print and PDF show Hiccup the way the app does. A note's Hiccup can no longer position, resize or hide things on a published page or PDF (for example, cover the whole page), and its form fields, ids and event attributes are dropped. Text colours set in Hiccup or raw HTML now appear in the export, as they do in the app. In an export, a link written in Hiccup or raw HTML with an empty destination, one starting with `//`, or one containing a backslash or a control character inside it shows as plain text, as a Markdown link does.
- After a crash during a page rename, choosing Use Disk on the new page (or discarding it) no longer deletes the original page on the next launch, leaving its text only in Tine's trash: the rename's pairing is kept on disk, a relaunch finishes the rename in the same order, and Use Disk keeps the original page (REG-RENAME-CANCEL-RELAUNCH). A rename held because its new page changed, or blocked by a draft store error, stops holding up its pages as soon as Use Disk, a successful Retry or newer text on the original page resolves it, without a relaunch.
- After a crash during a page rename, choosing Use Disk on the original page keeps it across the next launch instead of deleting it again. A rename whose new page another program changed back to matching text only proceeds once Tine has written that text durably itself; after a relaunch, or when you choose Use Disk on that page, such matching text no longer lets Tine drop its recovery copy of the original page. A Tine window that cannot take the graph's owner lock still saves pages, but keeps no crash-recovery copies and pauses a rename's deletion of the original page, saying why.
- A rename that moves several pages at once (a namespace rename) no longer loses what a crash needs to finish it: when the rename stalls with every page saved but one move still waiting (held, or kept for restoring its original page), Tine's recovery copy drops the moves that are done or cancelled and keeps the waiting one, so a relaunch neither replays a finished move nor forgets the unfinished one. A crash while the rename's pages are still being saved recovers the whole rename, as before. Typing newer text into an original page before its move finished keeps the newer page across a relaunch and keeps the original text in recovery when no other copy of it is left (REG-RENAME-VEHICLE-PARTIAL-RECOVERY).
- A page open for editing that another program rewrites with the same outline (other line endings, a final line break added or removed) keeps each block's id, so references and search results still point at the same blocks (REG-RUNTIME-ID-SAME-OUTLINE).
- Tine's window can be made as narrow as 390 pt (was 640), so it can share a screen with another window on any desktop (#1005).
- Enter at the end of an expanded block embed adds a visible first child and moves the caret there, even when the source is folded (#1023).
- Configured Hiccup macros render bare-word arguments like `{{r education}}`, just like their quoted equivalents (#1018).
- Generation-2 share links open at their published address. Folder exports and shares follow the latest page or block link if it changes during startup (REG-QS-PAGES-LOCATOR, UI-PUBLISHED-STARTUP-PERMALINK).
- A saved query with a comment between `:inputs` and its list now uses the current page, as in Logseq. List inputs, discarded forms, nested examples and character literals follow Logseq’s input positions. Current-page templates follow Logseq’s whitespace and delimiter rules, and advanced queries refuse unknown EDN tags (REG-QUERY-CURRENT-PAGE-METADATA).
- Saved queries keep their results when an unused option contains a valid EDN literal such as a direct instant or a string with a UTF-16 surrogate. Advanced filters use decoded inputs and clauses, including hexadecimal numbers and sets with discarded members. Titles with metadata, comments or discards open for editing through the query text action (REG-QUERY-EDN-LITERALS, REG-QUERY-TITLE-METADATA).
- Quick share and folder export keep pages excluded when a namespaced graph config becomes unreadable. Settings save qualified keys in namespaced configs, and radix numbers with leading zeros read as Logseq reads them (REG-PUBLICATION-NAMESPACED-HIDDEN, REG-CONFIG-NAMESPACED-INSERT, REG-EDN-RADIX-LEADING-ZEROS).
- Graph pages stay visible when the only mentions of exclusions in the graph config are in comments or discarded forms (REG-CONFIG-TRIVIA-EXCLUSIONS).
- When Tine can skip a malformed value in a namespaced or metadata-wrapped graph config, it reads the remaining settings. Hidden pages stay out of quick shares and folder exports. Config input over the reader's size limit hides graph text (REG-CONFIG-WRAPPED-ROOT-RECOVERY).
- Quick shares start loading the app and its styles together. A valid link no longer shows “Page not found” while the viewer loads (REG-QS-COLD-OPEN).
- Linked References and query results, including tables and boards, use their source file’s formatting while the source page loads. Rows and breadcrumbs stay visible during an unrelated page rename (UI-ORG-RESULT-ROW-FORMAT).
- Shared scheduling and deadline lines show both date chips after reopening a graph, and print and publication skip building unused regions when hiding planning dates (REG-CM-PLANNING-CHECKPOINT, REG-CM-PLANNING-EXPORT-COST).
- Markdown and Org blocks with many planning timestamps on one line open faster, with the date chips and any trailing text still visible (REG-CM-PLANNING-LINE-COST).
- Property lines after the first blank line at the top of a page, which are the page's opening text rather than its properties, are shown again exactly as written instead of as an empty row, on the page, under Linked References and in query results (task words and priorities at their start included); editing the page properties above them no longer shows them as page properties or moves the editor below them, saving leaves them byte for byte as they were, and copying query results that include such a page no longer reports them as changed (UI-CM-OPENING-PROPERTY-GROUPS).
- On Windows and macOS, renaming a page to a name whose file already belongs to another page under a different letter case (renaming `A` to `B` while `b.md` is page `C`) now says at once that the file belongs to `C` and to rename or merge that page first, instead of failing after several tries with "page changed repeatedly during rename" (REG-CM-RENAME-FOLDED-OCCUPANT).
- Renaming a page that very large pages link to uses less memory: each linking page's rewrite proof and the check's reading of it are now let go as soon as that page has been checked, instead of being held until the whole rename was prepared (a 20,000-block page: 125 MB to 113 MB peak; REG-CM-RENAME-RETAINED-BYTES).
- All Pages showed 0 references for a page reached only through a property key (`done-at:: today` reaching `Done At`) while its Linked References listed the block; the count and the panel now come from one answer (UI-CM-ALLPAGES-COUNT-ZERO-FOR-FOLDED-KEY-PAGE).
- Adding to or typing into a page or journal day while Tine is loading the graph no longer creates a second file for it when the original is held open and still awaiting publication. Tine names the original file when it refuses the save (REG-HELD-UNINDEXED-TWIN).
- When you type in a page while an agent writes to it through the CLI, a resulting conflict review now compares against your last save that reached the disk, instead of falling back to a two-way review when an older save was proven only by the disk (#964; REG-GH964-LIVE-CONFLICT-BASE).
- On Windows, a graph on a file system without file IDs (a WSL share such as `\\wsl.localhost`, a FAT32 or exFAT drive, a Samba share) can be saved again; since 0.9.0 every save failed with "The request is not supported (os error 50)" (reported by redstreet in #973; REG-973-WINDOWS-NO-FILE-ID).
- After you move a block, a line typed with Shift+Enter that starts with `- ` in another block of the same page no longer makes two blocks share one identity. Linked references and query results showed the wrong block, and after the page was reloaded the next edit could write one block twice and delete the other from the file (REG-OWN-SAVE-RUNTIME-ID-COLLISION).
- **Ctrl/Cmd+A** on blank outline space, including row padding and the page gutter, selects the live blocks in the clicked group. Repeating the shortcut keeps the same group selected. Copy preserves child indentation in plain text and HTML. Shift-click, moving focus, and Delete clear the selection (#793).
- **Ctrl/Cmd+A** on a Journals separator, query status row or group with no live blocks uses native select-all. Delete, Backspace and Cut from those hits leave the outline intact (#793).
- Scrolling through an expanded query with nested results stutters less as new source pages load (#1001).
- The Guide's Share pages page no longer says that **Link** is greyed out with "Coming soon" or depends on your build; link sharing is offered in every build. The Flatpak section of Platforms says the same.
- Query results have even spacing when breadcrumbs are turned off, including between results from different source pages (#881).
- Help for the `tine export` subcommands explains which graph path to pass and where static and live publications are written (#588).
- **Level ≤** in Copy / export now limits how many levels of each selected reference are copied, including from source groups you haven’t scrolled to (#793, reported by vinyatu).
- Reference export gives checked descendants below the depth limit their own branch and freezes the selection while reading source pages (#793).
- Typing `[[` in a property value finds existing pages immediately, including in a newly inserted template. Block references and tags also open their search menus in property values. Picking a match keeps later values and markup after the caret. Ordinary property suggestions resume after you leave a closed reference and stay available for literal markers in code, math, URLs, link destinations or escaped text (#853).
- The first Linked References panel you open reads only the pages that reference it again, as before 0.10: on a 10,000-page graph it took about half a second instead of a few milliseconds (REG-PERF-FIRST-LINKED-REFS-OPEN).
- The first edit after All pages has shown its reference counts, made in Tine or in another editor, no longer pays for a scan of the whole graph: on a 10,000-page graph it took about 200 ms instead of 40 ms (REG-PERF-OUTSIDE-EDIT-REFRESH-COUNTS).

- A code block whose text wraps because of a theme or custom.css (not Tine's wrap setting) keeps its line numbers level with their lines: the numbers after a wrapped line sat one row too high and the last line had none (reported by BeyondTheJob in #970; UI-GH970-CODE-GUTTER-WRAP).
- Ctrl+P and Ctrl+N move to the previous and the next block from the edge of a block, as Up and Down do, and likewise move the autocomplete highlight, the date picker by a week and the block selection, as in Logseq; they did nothing (reported by mtravers in #986; UI-GH986-CTRL-NP-NAVIGATION).
- Ticking a task on the Journals page no longer moves the page under you when the Scheduled & Deadline list or a default query above it changes size. Where the web view has no scroll anchoring of its own (Linux), the block under the pointer jumped by the height of the removed rows; Tine now keeps it in place (#944, reported by Jioqls).
- The text you are reading also stays in place when the query that changes runs across the top of the window, when several pinned parent headings stay at the top of the page, when two queries change at once, or when the changing query shows a table or board (#944).
- Hovering a bullet no longer raises the red "Could not read this block's git history" toast in a graph that has no usable git repository (none, a broken or moved `.git`, a bare repository, one that does not hold the graph); the bullet just says Unknown. A history read that really fails inside a repository is shown once per graph, not on every hover (reported by EllisMorrow in #980; UI-GH980-NO-GIT-NO-ERROR).
- Closing Quick Capture with the window manager (Alt+F4, Cmd+W) no longer loses the text you typed or stops Quick Capture from opening until Tine is restarted: it hides like losing focus does, and the next capture shortcut shows the draft again (reported by corefusion in #967; UI-CAPTURE-WM-CLOSE-967).
- When two files claim the same page name (for example `pages/XX1.md` and `pages/笔记集/XX1.md`), you can delete one of them: open it from **Conflicts → Page name conflicts**, and its page menu offers **Delete file “…”**, which deletes exactly that file and leaves the other untouched. Deleting by name used to fail with "Multiple files share this page identity" and offered no way to remove the file (reported by EllisMorrow in #978; UI-GH978-DELETE-TWIN-FILE).
- Mouse Back and Forward buttons work again in Windows graph windows and move one page per press (#948).
- Quick share links are offered in every build of Tine, including the Flatpak
  and builds from source. They used to show "Coming soon" in any build made
  outside Tine's release workflow. A release is now refused instead while
  tine.page cannot open its links (reported by Dieterbe in discussion #968;
  REG-QS-ATTEST-STORES-09).
- An Org page now shows its text before the first heading as its first row, as Markdown pages already did; clicking it turns it into the first heading and edits it there. A page with no heading at all, such as one holding only a table and its `#+TBLFM:` line, no longer opens blank (#1054, UI-CM-ORG-PREAMBLE-ROW, UI-ORG-TABLE-FILE-BLANK).
- Text at the top of an Org page between its `#+` lines (`#+TITLE: A`, then `[[X]]`, then `#+ALIAS: b`) is now shown as the page's opening text, counts as a reference and is renamed, and its title and alias still count; a link in a Markdown `#+key: value` line counts as a reference, as in Logseq; and a Markdown page with no blocks is no longer read as Org because it has a `#+` line. Tine rebuilds its index once (REG-CM-ORG-TEXT-BETWEEN-DIRECTIVES, REG-CM-MD-DIRECTIVE-LINK, REG-CM-MD-PAGE-READ-AS-ORG).
- A Markdown page's properties are the property lines at its very top, as Logseq reads them, up to the first blank or other line (also when indented). A property after a blank line is part of the page's opening text, so it no longer declares a title or an alias, and a first block whose properties are split by a blank line stays a block instead of becoming the page's properties; Org `#+` lines inside a quote are no page properties. Opening text before or among the properties is shown, indexed and renamed as text. Leaving page properties with a blank line between them now says that the blank line is the problem. Merging a page with a blank or whitespace-only line among its opening properties, a leading blank line, or text before them now completes instead of being refused (REG-CM-HEADER-BOUNDARY).
- Renaming a page that is embedded inside a `tags` or `alias` property (`tags:: {{embed [[a]]}}`) now goes through instead of being refused as an internal check failure (REG-CM-EMBED-MEMBER-RENAME).
- Property values whose formatting or link runs past the end of a macro, such as `tags:: {{x **[[a]]}} [[b]]**` or `tags:: {{x [[a}} b]]`, now name the pages Logseq reads there (`b`, and `a}} b`), and a block's page references always agree with its property members (REG-CM-PROPERTY-WHOLE-VALUE-PARSE).
- A property value's page references are exactly the ones Logseq reads: its top-level links and tags, plus a link written as a macro's argument (such as `{{renderer [[x]]}}`). A link inside emphasis or other markup (`alias:: **[[x]]**`) or the inner page of a nested link is no longer a reference or an alias, and renaming that page leaves it as Logseq does. A bare `alias:: {{embed x}}` declares no alias either, so a page merge keeps that line as ordinary header text instead of refusing. The index, aliases, rename, queries and the property form all read values through one reader (REG-CM-PROPERTY-TOP-LEVEL-MEMBERS).
- Property values are read the way Logseq reads them: a value that is a heading, list, quote, table or rule (such as `tags:: # x`) no longer becomes a page reference, while escaped text such as `\# x` still does; a file, search, web or asset link in a property value names no page, and its label is no alias; and a page's aliases come from that same reader everywhere, so `alias:: {{embed [[x]]}}` now declares `x` and `alias:: [[x [[y]]]]` declares `x [[y]]` (REG-CM-PROPERTY-MEMBER-GRAMMAR).
- Page merges read linked aliases through the same reader as the page index, preserve interior header blank lines and continuation prefixes, and explain how to repair opening property lines that are also read as prose (REG-CM-MERGE-HEADER-ALLOCATION).
- Merging into a first-bullet property header after blank lines keeps the properties and their child blocks in place. Header layouts that cannot be preserved receive an explained limitation naming the file (REG-CM-MERGE-HEADER-PLACEMENT).
- Merging a page with spaces or tabs on lines after its opening prose now preserves the prose as Markdown or Org reads it, instead of reporting an internal check failure (REG-CM-MERGE-PROSE-BOUNDARY).
- Merging into an Org page ending in blank lines now keeps its blocks intact and completes the merge, including pages containing only a header (REG-CM-MERGE-ORG-TAIL).
- Merging blocks with different indentation preserves continuation text and fenced code. A layout the writer cannot preserve receives an explained merge limitation naming the file (REG-CM-MERGE-BODY-CONTENT).
- Merging an indented source now preserves its block depths, including continuations and header children. Rename and merge refusals explain incompatible formats, conflict markers, stale selections and unreadable files in the interface's language. Remaining merge limitations explain the affected input file and a next step; the rename question preserves localized refusal data too. Refusals say nothing was renamed or merged, since pending edits may already have been saved. (REG-CM-REFUSAL-RAW-ERRORS, REG-CM-REFUSAL-CONTEXT)
- Merging into a page with a date title recognizes the survivor's day across date spellings. Both merge entry points refuse a source with unresolved conflict markers before changing either file (REG-CM-WITNESS-DATE-MERGE, REG-CM-WITNESS-CONFLICT-MERGE).
- Renaming a page whose title sits in a first-bullet property header updates that title; merging it keeps its child blocks beneath the leftover title, instead of refusing (REG-CM-WITNESS-HEADER-TITLE).
- Rename and merge refusals now explain the affected file. When a file needs its first ordinary save, **Save it and rename** saves it safely and retries the same request once per click; an internal check failure asks for a bug report. The command line includes the failed check and file as JSON fields (UI-CM-REFUSAL-HELP).
- Retrying a page rename immediately after crash recovery no longer reports the recovered page missing; explicit refreshes wait for the page host to publish recovered and external edits (#609).
- A page stays findable after a graph rescan when Tine finishes recovering it during the rescan (REG-REBUILD-RELEASE-KEEPS-PAGE).
- Graph rescans keep page lookup and search results in sync, and a repaired file stays clear of stale read errors (REG-REBUILD-INVENTORY).
- Page renames and merges leave and report references nested in other page names, including tags glued to following text and tags inside macro arguments, instead of repointing the enclosing reference or refusing the rename as a Tine bug. Renaming an enclosing link to a name containing brackets uses a faithful escaped spelling, or leaves and reports it when its format cannot hold the name. Escaped links, tags, labels and property members continue to follow subsequent renames (REG-CM-NESTED-GLUED-TAG, REG-CM-NESTED-REPOINT, REG-CM-ESCAPED-RENAME-AGAIN, REG-CM-MACRO-TAG-NESTING, REG-CM-ENCLOSING-SPELLING).
- Renames through escaped Markdown labels and emphasized Org file-link labels no longer fail the model check when their new names read correctly. Tags, property members and page links also retain the intended name when it needs escaping; sites whose syntax cannot hold it are left and reported (REG-CM-CHECK-LABEL-SPELLING, REG-CM-CHECK-NATIVE-SPELLING).
- **Changed:** before a rename or merge writes anything, it reads back every file it would change or move and checks it against the conceptual model: the file must say what the rename intends and stay exactly as written when Tine saves it next. If a file fails, nothing is written and the refusal names the file: either Tine's next save would rewrite that file's header (open it in Tine, save it once, and repeat the rename), or Tine's rewrite was wrong, which is a bug to report. A page that moves as it is counts too. A merge that keeps the source's text from before its first block no longer adds a trailing empty line to that block (REG-CM-CHECK-B).
- **Changed:** a page file named by a date, such as `pages/2026-11-02.md` or a page whose `title::` is a date, is now that day's journal instead of an ordinary page named `2026-11-02`. It stays where it is: Tine does not move, merge or rewrite it on its own, and your edits of the day are saved into that file. `[[Nov 2nd, 2026]]`, `[[2026-11-02]]`, the Journals feed and opening the day all use it, and its linked references are the day's. When both `journals/2026_11_02.md` and `pages/2026-11-02.md` exist, the journals one is shown, and while both exist the other file's aliases and links count for nothing; Tine merges or rewrites neither on its own. A day with no file still gets a new one in `journals/`. More generally, when a file in `journals/` and a file in `pages/` have the same name, the one in `journals/` now comes first and opens. With a journal title format without a year (such as `MM-dd`), a page named like `11-02` stays an ordinary page, the same date in two years stays two days, and a day is found by its date, not by that shared label (REG-CM-S2-DAY-FILE, REG-CM-S2-DAY-ORDER, REG-CM-S2-YEARLESS-LABEL, REG-CM-S2-YEARLESS-RETITLE, REG-CM-S2-DAY-FILE-CONFLICT-KIND).
- **Changed:** a rename checks every name it touches, not only the page itself: each name under the page (from a file, a link, or any page's alias) and the page's own aliases. If one of them would become a name another page already holds, or several files claim one, the rename is refused and says which name and which page or files, instead of silently folding pages together. After a rename the window, and `tine page rename` (new `report.site_exceptions`), list every place that could not take the new name and every property key rewritten in key spelling. Favorites and the home page follow every name under the renamed page, including names that only a link or the settings hold; after a merge, Favorites list each page once in its first place (favorites `A, X, B` with "merge A into B" give `B, X`), while a plain rename no longer drops a repeated entry; and config.edn is updated all at once or not at all, with the window saying when it was not. A property key under the renamed page (`a/y::` when renaming `A` to `B`) now follows like a link to the same page, even when `A/y` exists only by reference, and the label of a Markdown file link (`[Old](file:x.md)`, `[Old](../pages/x.md)`, and an image link such as `![Old](file:x.md)` that names the page) takes the new name, as an Org file link's label does. A formatted label (`[**Old**](file:x.md)`) keeps its formatting; one whose formatting splits the name (`[**Ol**_d_](…)`) is left and listed. A new name holding Markdown syntax (`a]b`, a backslash as in `New\\Tail`) is written escaped, so the label names exactly the new page; a label that no spelling would make name it is left and listed. A rename that changes no page file (every place naming the page cannot take the new name) still counts as a rename: Favorites and the home page follow it, and `tine page rename` answers `renamed`. A day the rename newly produces that several journal files claim is refused as contested, naming every file (REG-CM-S2-MD-FILE-LABEL, REG-CM-S2-FORMATTED-LABEL, REG-CM-S2-TOUCHED-CAPTURE, REG-CM-S2-TOUCHED-CONTESTED, REG-CM-S2-DAY-IMAGE-CONTESTED, REG-CM-S2-SITE-REPORT, REG-CM-S2-SETTINGS, REG-CM-S2-SETTINGS-NO-BYTES, REG-CM-S2-KEY-PREFIX).
- **Changed:** renaming follows the conceptual model's request rules. A name that is no page and no alias, and a journal day, are refused with a reason. Days are never respelled by a rename: renaming `ns` keeps `[[ns/2026-10-26]]` pointing at its journal, and the old journal-reference refusal is gone. Renaming a page to another page's alias is refused, naming the page that alias opens (no more merge or "make it its own page" choice there); renaming a page to its own alias is one step and keeps the declaration. A moved file with conflict markers that would need changes is refused instead of moving with a stale title. `tine page rename` renames an alias itself, not the page declaring it, renames to a page's own alias, and reports planner refusals as `refused` (`page-exists` or the new `rename-refused`) with `admitted: false` instead of `uncertain`, including a day typed as `2026-10-26` under a title format without a year. The rules hold for a request naming the page's own name too, and property keys and query arguments spelled as a day keep their spelling. With a journal title format without a year (such as `MM-dd`), renaming or merging onto a full date like `2026-10-26`, and opening it by name, now reach only that day's journal instead of every journal sharing its label (clicking a `[[2026-10-26]]` link still goes by the label). (REG-CM-S1-NOT-A-PAGE, REG-CM-S1-DAY-SOURCE, REG-CM-S1-DAY-LABEL, REG-CM-S1-DAY-PINNED, REG-CM-S1-ALIAS-HELD, REG-CM-S1-OWN-ALIAS, REG-CM-S1-MARKED-MOVE, REG-CM-S1-CLI-ALIAS, REG-CM-S1-KEY-DAY, REG-CM-S1-SAME-NAME, REG-CM-S1-CLI-TYPED-DAY).
- **Performance:** finding which pages reference a name (rename, merge) reads only that name's references instead of walking every page (REG-CM-S1-REFERRER-SCAN).
- Rename and merge refuse a title reference rewrite that would silently change a stationary page's identity (REG-CM-B5-TITLE-IDENTITY).
- Page merges retain the first spelling of aliases with the same decoded name, preserve native Org property owners and drawer frames, and keep the selected alias declaration's line ending (REG-CM-B5-FROZEN-MERGE).
- **Changed:** a page merge writes what the conceptual model's merge rule says. The aliases of both pages become one alias property holding each name once, names compared as Tine reads which page they open: `C\#` and `C#`, `ML` and `ml`, or two spellings of one day keep only the first spelling, and the spelling left over is no longer kept in a block. The page that remains keeps its own header; a source property joins it when the remaining page does not have that key (`foo_bar` and `foo-bar` are one key; when a rename merges the pages, keys are compared after the rename, so `old::` meets `new::`, and the source's title left in the merge block names the new page). The block between the two bodies appears only when the source header leaves lines there (a title, a clashing or repeated property, other text), never for blank lines or alias syntax. A merge stops, changing no files, when an Org source drawer entry clashes with one the remaining page has, since inside the quote it would lose its references, when blocks under the source header would have no leftover block to hang under, or when the remaining page's own header would give it another title (REG-CM-MW-ALIAS-READING, REG-CM-MW-LEFTOVER, REG-CM-MW-RENAME-MAP).

### Security

- Published and rendered links check URL schemes before opening. Refused schemes are inert, and links to registered apps require consent for the exact scheme (#984).
- On desktop, a link to a file outside the graph folder (a `file:` link, a path such as `../x.pdf`, or an outside PDF) now asks first, naming the file, before Tine opens or reads it; Cancel opens and reads nothing. Invisible direction-control characters, which could reorder the name on screen, are shown as codes such as `<U+202E>`. A file inside the graph opens as before, including through a symlink that stays inside. **Allow for this graph** lasts until the graph is closed in that window; Quick Capture asks each time. Closing a PDF tab while it asks cancels the question (#985).
- DOMPurify is updated to 3.4.18 and seroval to 1.6.12, which close published
  advisories. Tine used none of the affected DOMPurify modes, so no known
  exploit applied (reported by Dieterbe in #982).
- The updater is configured to install an update only when its signature names the version the update server offers, so a compromised server cannot get an older, genuinely signed Tine installed as a newer one: such an update may still be listed as available, and installing it is refused. The release check refuses a signature whose trusted comment line does not name the release version. The app's own verifier is the authority, and it also refuses signatures this check cannot judge, such as wrapped or malformed ones (#983).

## [0.10.0-beta.1] - 2026-11-16

The first Tine 0.10 Beta, with every fix in stable 0.9.0. CodeMirror becomes the default editor; margin comments gain dated messages, folding and review; notes and the interface support right-to-left writing, with Persian available; and phones gain full-screen Settings and a toolbar you can customize. This release also improves page names, aliases, queries and renames, expands the command line, and reduces work and memory use on large graphs.

### Added

- Author marks use a faint tint behind another author's text by default; same-author siblings share a card and leading chip, and a selection keeps its own colour. **Settings → Appearance → Advanced → Fine-tuning → Author marks** also offers **Thread**, a line and author chip in a reserved strip beside the text. Themes and `custom.css` can style authors, runs and author-chip images with documented classes, `data-author` and CSS tokens (#892, #893).
- `tine export query` publishes a query's result pages from a block UUID, inline `--query` text or the first query on `--page`. Use `--name` for the output and `--force` to replace an export while retaining it in recovery. Large prose and code blocks before the query do not count against its size limit; Sheets use the command line's plain-outline rendering (#588).
- Simple query lists offer **View → Show breadcrumbs** to hide ancestor trails and source page headings, saved with the query (#881).
- CLI writing commands accept `--no-author` for personal scripts: new blocks can be saved without an automatic `tine.author` property. The default remains `agent`, and empty `--author` values remain refused (#930).
- `tine page current` reports the focused page and its Tine URL as text or JSON for scripts such as Hookmark integrations. Links name the graph, so they open the right one when several are open; the first request creates the same graph identity file as Copy Tine link. A block link is included only when the editing block already has its own saved `id::`; the command never adds one ([discussion #925](https://github.com/martinkoutecky/tine/discussions/925)).
- **Remove author** is available from Commands, a shortcut you bind, the author chip and the selection's context menu. It removes attribution from the selected blocks and their folded descendants in one Undo step, skipping read-only blocks (#918).
- Search labels matching margin comments and replies as comments, with their host breadcrumbs (COMMENT-OUT-V2).
- Exports, print and publication include labelled margin comments by default, including embedded comments, replies, query results and comments reached through Linked and Unlinked References. **Include comments** and CLI `--no-comments` can omit whole threads; repeating exports remember the choice. Ordinary page-property and preamble query rows remain when comments are excluded (H9TvA, Iif8k).
- **Open current page in right sidebar** and **Open today's journal in right sidebar** are command-palette commands with no default key; bind them in Settings → Keyboard shortcuts. The first does what the page menu's **Open in sidebar** does (it is offered while a page is shown); the second is Logseq's "open today in the sidebar" and works from any page, even before today's journal has a file (GH #928; UI-GH928-SIDEBAR-COMMANDS).
- **Settings → Appearance → Advanced → Show the help button** hides the "?" button in the corner on this device. Help stays reachable: **Toggle help** in the command palette, **Shift+?**, and a new **Help** list in Settings → Help & diagnostics (#926).
- Settings is never more than two taps away on a phone: the left drawer ends with a fixed **Settings** row; a Settings button moved off the toolbar is in the "…" menu (#926).
- Comment messages can contain editable bullet outlines. Threads and message bodies can be folded, and **Collapse all comments on this block** folds a passage's threads in one undo step. Older undated threads keep their flat display (GH #891).
- `tine add --under` a comment or one of its replies dates each message it inserts (a creation-only UTC minute `tine.date`); lines nested under a message stay undated body text, and ordinary outline insertion gets no date (GH #891).
- Restyle comments with supported CSS classes and tokens for passage highlights and card backgrounds; target comments and attributed blocks by author with `data-author` in `logseq/custom.css` (GH #929).
- **Review open comments on this page** and **Review open comments in the graph** (command palette) open a live list of every unresolved thread in the right sidebar. Filter by author, edit a comment right in the list, and the item comes back after a restart. It reads only the pages that hold comments and writes nothing to your graph (GH #891; UI-MC12-REVIEW-QUERY).
- In a git graph, a comment whose message changed since you last looked shows the same change bar as other changed blocks, and a collapsed block's **N below** chip reads **N below, M changed** (GH #891; UI-MC12-UNREAD).
- **Next comment** and **Previous comment** review a page in margin order, revealing each passage and focusing its live thread. Popovers and phone sheets offer the same page-wide controls; bind shortcuts in Settings (GH #891; UI-MC9-REVIEW).
- Settings → Editor → Advanced has a **Reference previews** switch, Logseq's `:ui/enable-tooltip?` in the graph's `config.edn` (on when absent). Off, page links, tags and block references open no preview on mouse hover, and on a touch screen holding a page link or tag opens its page menu again instead of a preview. **Hover preview delay** sets the delay for both page and block references in seconds (default 1), on this device; touch long-press keeps its own delay (#824).
- **Settings → Appearance → Advanced → Show Workspaces** hides saved-workspace controls on desktop and mobile while keeping existing workspaces for when you turn it on again (#927).
- Hover a block's bullet to see when its text last changed in git. Uncommitted edits, unavailable dates and the history limit are shown explicitly, without storing timestamp properties (GH #831).
- Set and remove page or journal properties with `tine prop set|remove --page` / `--journal`, and `tine add` imports a page-property header when it creates a page (GH #839).
- Commands can have several hotkeys in Settings → Keyboard shortcuts: keep the default and add alternatives, remove individual bindings, and see conflicts. Logseq `config.edn` shortcut vectors use every binding (GH #878).
- Remappable **Quit Tine** command, with **Ctrl+Q** on Linux and Windows, saving pending edits before closing every graph window (GH #805).
- Drag the frameless desktop window from empty space in the left sidebar header; workspace controls stay clickable (GH #815).
- **Settings → Editor → Auto-embed pasted video links** can be turned off to keep YouTube, Vimeo, Loom and Bilibili URLs as plain links in both editors, including Quick Capture. Automatic embedding stays on by default; no video titles are fetched on paste (#861).
- **Toggle embed breadcrumbs** in the command palette switches the saved Block embed breadcrumbs setting. Assign a shortcut under Settings → Keyboard shortcuts; it has no default key (GH #860).
- The prompt before opening another app's link offers **Always open <scheme> links** (#503). The choice applies to that exact scheme on this device, across graphs. **Settings → Editor → Remembered app links** lets you forget each choice and ask again.
- Indent guides take a muted color by nesting level, six colors repeating down the page, so you can follow one level of a long nested outline by its color (#856). Nothing else is drawn. It is on by default; **Settings → Appearance → Advanced → Fine-tuning → Color indent guides by level** returns to the single guide color. Levels count from the outline you are looking at (a zoomed-in block's children are level 1; an embed or Linked References entry starts again at level 1), and a theme's own guide color tints the colors. Restyle them with `--guide-hue-1` to `--guide-hue-6` in `custom.css`.
- Quick Capture honours Logseq's `:quick-capture-options` in `config.edn` (#832): `:default-page "Inbox"` files a capture with no typed page on that page instead of today's journal, `:insert-today? true` keeps it in today's journal ahead of the default page, and `:redirect-page? true` opens the page afterwards. A page typed in the window still wins, and a value of the wrong kind is ignored. With journals turned off, an untitled capture goes to a page named `quick capture`, as in Logseq. Shares from the Android and iOS share sheet still go to today's journal.
- Quick Capture applies Logseq's `:quick-capture-templates {:text "…"}` to the first bullet of a capture (#833), so a timestamp is optional and yours to format: `"[{time}] {text}"` gives `[14:37] Follow up with client`, `{date}` adds the date. Without the key a capture is filed as typed, with no timestamp.
- A full **Namespaces** view opens in the main pane from **Open the full view…** at the top of the sidebar's Namespaces section, which keeps its inline tree (GH #335). It shows the whole tree with room for deep structures and long names, **Expand all** and **Collapse all**, how many pages lie below each namespace, and a filter over full paths that lists each match with the path above its name, so similar names under different parents can be told apart. Only the rows on screen are drawn, so a graph with tens of thousands of namespaced pages stays quick; it works the same from the phone drawer. Deleting pages from a list is not part of it.
- **Set depth 0** to **Set depth 9** commands show a block, or each selected block, down to an exact level in one step (#794). Depth N opens the levels above N and folds the blocks at level N; depth 2 opens the block and its children and folds the grandchildren, depth 0 folds the block. Blocks deeper than that are hidden anyway and are left alone, and blocks already in the right state are not written. Each press is one Undo step, in the same way as Expand (one level). They start unbound: find them in Commands or bind them under Settings → Keyboard shortcuts.
- Logseq's `:ref/default-open-blocks-level` in `config.edn` is honored again (#793). It sets how far linked references, unlinked references, block references and query results open by default: `2` (the default, as before) shows a reference with its first child folded, `3` opens one level further, and a high value such as `9` opens every row so the whole list can be selected and copied. A block with `collapsed:: true` stays folded, and the setting changes the view only: no file is written.
- Notes in Persian, Arabic and Hebrew read right to left: each block takes its direction from its text, in the view and in both editors, and links, tags and code inside it keep their order. Settings offers a **Right-to-left note layout** that mirrors bullets, indentation and guide lines. Nothing is written into notes (#823).
- Persian (فارسی) is available as an interface language, Tine's first right-to-left one: menus, settings and messages mirror, and the note layout defaults to right to left. Choose it under Settings → Appearance → Language. The Guide stays in English (#823).
- **Merge selected blocks** joins two or more selected blocks on one page into the first one, with each selected subtree's text on separate lines in outline order, including folded descendants, in one Undo step. Find it in Commands or bind a key under Settings → Keyboard shortcuts. It follows Backspace's rules for block IDs and properties and refuses a merge that would lose a referenced ID. Selections containing a query, embed, sheet, PDF highlight or blocks from different pages are refused (#764).
- **Alt+Enter** while editing adds a new block at the same level after the current block's whole subtree, and puts the caret in it (#818). It is the rebindable command **New block after this block's children**. Until now Alt+Enter in the classic editor behaved like plain Enter and split the block at the caret; in sheet cells it still adds a child.
- **Zoom in on block** and **Zoom out one level** commands (#799). Both are in the command palette and in Settings → Keyboard shortcuts, and start unbound so you choose the keys (Logseq's own keys are Tine's Back / Forward). Zoom in acts on the selected block or the block you are editing and keeps the caret in it; Zoom out steps from a zoomed block to its parent, then to the page, and does nothing on the page itself, so it can be pressed repeatedly. Each works in the pane you are in, including a split pane.
- A **Reload window** command, unbound, for reloading the app on purpose (#797).
- Page menu: **Copy as ▸ → Copy page embed** copies `{{embed [[Page]]}}`, the page counterpart of a block's **Copy block embed** (GH #418).
- The Guide (Find and revisit → Query text (TQL)) now says you can let an AI assistant write your TQL, with a short prompt to copy: what TQL is, where its reference lives, and what you want to find (#551).

### Changed

- `.author-run-continued` and `.author-run-continues` now follow reading order through depth (a run goes from a parent into its first child and out of the last descendant to the next block) instead of joining siblings only; the tint's shared cards keep joining childless siblings under the internal (undocumented) names `author-card-continued` and `author-card-continues`. A `custom.css` written before these classes were documented may have relied on the old sibling-only meaning (#892).
- Automatic git commits also attempt a recovery point during continuous editing, after an hour or the configured interval if longer (#951).
- Git Settings separates commit timing, sync and ignored-file explanations from this device's status (#952).
- CodeMirror is now the default editor on every platform. To switch back, enable **Settings → Editor → Advanced → Use classic editor** (#767).
- Phone Settings fills the screen with a category list: tap a category to open it, and use Back or the iOS edge swipe to return. Themes has its own category on every screen, and narrow Keyboard Shortcuts rows put descriptions and Unbind together (#926).
- Deleting blocks releases sparse owner-index allocations and reduces its tree height as the graph shrinks (BWvW0).
- Selecting blocks on deeply nested pages is faster (Ifogg).
- The left panel uses consistent heading styles and child indentation, with a close icon beside the graph picker (#926).
- Choose and reorder toolbar buttons in Settings → Appearance → Toolbar. Other buttons stay in the … menu, and Reset restores the default. The choice is saved on this device (#926).
- Starting a block selection skips folded descendants when building its navigation index and releases the old index after an outline change (#941, Iacx8).
- Block selections now include each selected block's whole subtree, folded children included. Shift+Up/Down extend by sibling subtrees, and Shift+click, dragging, select-all and bulk actions use the same selection. Copying a parent always includes its children; the parent-copy setting has been retired (#941).
- CLI query export is faster while Tine is open: it reuses the graph owner and looks up the query UUID through the existing index (perf-cli-export-1111).
- New windows open at the size of the last one you resized, as in Logseq (UI-POPUP-SIZE-1115).
- All Pages stays fast while you type: panes share timestamps and backlink counts, updated from publication deltas (internal: REG-ALLPAGES-METRICS-PUBLICATION-COST).
- Pages open with less work when checking whether a tag table is available (REG-TAG-TABLE-AVAILABILITY).
- Page merges use the selected page's spelling consistently in aliases, links, namespace children and queries, including when selected through an alias or another date spelling (REG-CM-B4-CHOSEN-ALIAS, REG-CM-B4-CHOSEN-NAMESPACE, REG-CM-B4-CHOSEN-DATE).
- Large pages defer author and comment controls until a row needs them, skip comment setup for leaf rows and hidden quote or folded-thread views, and load bullet history only on its first hover (REG-BIGLOAD-ROW-WORK).
- Opening the calendar now reads its content dots without rescanning pages or journal blocks (internal: REG-CALENDAR-CONTENT-DAYS-COST).
- Settings → Appearance → Comments offers **In a popup**: hovering highlighted words opens their live, editable thread with the same delay and close rules as a page link's hover preview, at every width including Wide mode. A click on the words places the caret, touch tablets tap, a reply draft keeps the popover open, and phones keep the bottom sheet. **In the margin** stays the default; the choice uses a new device key, so an earlier On click choice returns to the default once (GH #891; UI-MC010-CLICK-DISPLAY).
- Resolve closes a whole comment thread and removes its highlights and open count. The page's resolved count reveals it with dates and **Reopen**, including in narrow popovers and phone sheets; replying reopens it (UI-MC010-RESOLVE, UI-MC010-COMPACT-RESOLVE; #891, #831).
- New comments and replies show a localized creation date, stored once as a UTC minute; edits keep it and messages retain file order (UI-MC010-DATES; GH #831).
- Narrow panes open live comment threads by hovering highlighted words (tap on touch screens), with no passage rail and no comment counts; only a thread whose quoted words have no highlight (they changed, match more than once, or sit inside inline code or across bold text) gets a small marker that opens it, so every open thread stays reachable. Phones tap a highlight or a count-free comment chip to open a bottom sheet with swipe navigation. The tiers follow pane width on pages, journals, splits, sidebars and embeds, and visible wide-margin threads no longer duplicate a count badge (GH #891; UI-MC010-MEDIUM; UI-MC010-PHONE).
- Comment and reply editors use Enter for line breaks and Ctrl/Cmd+Enter to finish or send; reply drafts also offer Send (UI-MC010-KEYBOARD; GH #891).
- Threads on the same passage share one quote and keep separate replies, with an explicit New thread action; collapsed blocks show an outlined count of open threads below (UI-MC010-GROUPS; UI-MC010-BELOW; GH #891).
- The page actions menu offers Show comments and Hide comments on desktop and mobile (UI-MC010-VISIBILITY; GH #891).
- Show/Hide author marks has its own Settings switch beside Show/Hide comments and a rebindable command with no default shortcut (GH #896).
- Creating, deleting or renaming a page, or changing its `title::`, now refreshes only the views and queries that depend on that page. Before, every open query and reference panel recomputed (REG-PERF-PAGE-LIFECYCLE-PRECISE-SUMMARY, UI-PERF-PAGE-LIFECYCLE-READERS).
- Startup loads the CodeMirror editor only when chosen. An edit started before it finishes loading uses the classic editor for that activation (UI-LAZY-CM6).
- `tine edit` saves a large page faster: it no longer parses the bytes it has just written a second time or reads their page name again, so each edit does one parse and one name read fewer (a 2 MiB page saves about 15 % faster). The written bytes, files, syncs and reply are unchanged (internal: REG-COST-BLOCK-EDIT-REPARSE).
- `tine page rename --json` reports each page the rename moved in `report.renamed`: its old name, its new name and the file it moved from (`null` for a page with no file, such as a namespace child that exists only through links). The app's tabs, Recent and sidebar follow exactly that list ([CLI output contract](docs/contracts/cli-output.md), `page.rename`).
- Changing the text inside an existing `[[link]]` now searches the whole link text, not only the part before the caret, so the link's own page is the first suggestion, in both editors. Typing a new link works as before. This differs from Logseq, which searches only up to the caret (GH #888).
- No suggestion menu (page link, tag, block reference, slash command, `<` section or property) opens while you type inside a fenced code block, in either editor. The CodeMirror editor already behaved this way in a code body; the default editor now matches it, and neither opens one in a code block whose source Escape has revealed. Logseq opens these menus in code too; inline code still offers them (internal: CM6-D9, UI-CM6-D9-NO-MENU-IN-CODE).
- A friendly search with a chosen sort order keeps only its best results while it scans instead of every match, with the same results and order as the full sort (internal: REG-OG-L7S3-02-SORTED-TOPK).
- Opening the journal template picker in Settings reads only template names; it no longer walks every page or sends whole template trees, and Edit loads just the chosen template (REG-TEMPLATE-NAMES).
- Scrolling the Journals feed loads each next set of days from a bounded slice of the day index instead of re-sorting every journal day, with the same days, referenced-only days and order (REG-JOURNAL-STEP-WINDOW).
- Editing a journal no longer makes the Journals feed re-read its first days and referenced days once you stop typing; the feed re-reads only when the edit writes or removes a day reference or a scheduled/deadline date (internal: REG-COST-JOURNAL-EDIT-NO-FEED-RESTART, UI-FEED-FIRST-CHANGE-RESTART).
- Property queries such as `(property tine.export)`, and the Exports page's list of export and share definitions built on them, look only at the pages that hold the property instead of every block in the graph, with the same results (internal: REG-COST-PROPERTY-KEY-NARROWING).
- Printed and published pages list a `{{namespace X}}` macro's pages by page identity, as the live macro and Logseq do, so `project/y` appears under `{{namespace Project}}`; printing such a page no longer copies or sorts the whole graph (REG-PRINT-NAMESPACE-COST).
- An empty page now opens itself instead of jumping to the page that lists it as an alias. Renaming onto it targets that page too (REG-CM-REAL-FILE-FIRST, UI-CM-REAL-FILE-FIRST).
- Phone sidebars slide in and out from their edges with a fading shade and follow touch drags; Reduce Motion makes them open and close instantly (GH #501).
- Editing a link to a namespaced page such as `[[Project/Task]]`, or giving a blank `Project/Task` page its first text, no longer looks through every page under `Project` to update the page list; the time no longer grows with the size of the namespace, and the page list is the same (internal: hehIo).
- When two files claim one page name, Tine opens the ordinary page before a journal, then the file whose graph-relative path sorts first by UTF-8 bytes. Only that file supplies aliases, references and query results; the Journals feed hides a journal masked by an ordinary page. Both files are kept (REG-CM-ACTIVE-TWINS).
- Block deep links still open the physical file holding the block, including a losing twin. External edits to a losing twin leave graph views quiet unless the opening file changes; promotion refreshes the page from its new opening file (REG-CM-ACTIVE-TWINS).
- Settings → Themes shows the first few theme packages with **Show all**, keeping the settings below them within reach (#882).
- Grids edit like an outline: click or arrow into a cell, keep editing across cells, and use Enter and Tab to build its child outline; Esc keeps your text and selects the cell (GH #874).
- Block and page embed toolbars use compact icons for **Edit link** and **Open source**, with translated tooltips and accessible names. **Remove** keeps its text beside an icon, and touch screens keep all labels (#847).
- Renaming a page now also updates bare `alias::` and `aliases::` values naming it, so aliases stay attached after a reload. You can rename a name that exists only as an alias: its declaring lines and references change without renaming the declaring pages or creating a file for the alias. Such a name can merge into an existing page or alias owner, with no “make it its own page” choice. ([discussion #825](https://github.com/martinkoutecky/tine/discussions/825)).
- PDF viewer updated to pdf.js 6.5.438 (#867). Its compatible image decoder also removes the Emscripten SDK requirement for building Tine.
- Ctrl+K finds user property keys and values on blocks and pages, in Markdown and Org, with the matching property highlighted in the result. Hidden built-in properties and `tine.*` metadata stay out (#870).
- Renaming a page to a name that is only another page's alias now asks three ways, in Tine's own dialog: **Merge into** that page, **Make it its own page** (the name stays an alias of the other page, so links to it still show in that page's Linked References), or **Cancel**. Before, a merge was the only choice (UI-CM-ALIAS-RENAME-DIALOG).
- A query for a page reference finds the page by any of its names (discussion #825, rule 7): with `alias:: ML` on Machine Learning, `{{query [[ML]]}}` and `{{query [[Machine Learning]]}}` both list every block that links `[[ML]]` or `[[Machine Learning]]` and the page's own blocks, exactly what its Linked References shows. This holds for `[[A]]`, `#A`, `(page-ref A)` and Tine query `ref('A')` and `direct_ref('A')`, and `(not [[A]])` leaves all of them out. Saved queries that name an aliased page can show more results than before; `(page …)`, `name = …` and `(page-tags …)` still name one page. A live query follows an `alias::` edit at once (internal REG-CM-QUERY-REFS-ALIAS-CLASS).
- A page file whose name holds a malformed percent escape, or (with `:file/name-format :triple-lowbar`) an empty namespace part, now gets the page name Logseq gives it: `%E9.md` is the page `%E9` (was `�`), `___lead.md` is `lead` (was `/lead`), `a______b.md` is `a/b` (was `a//b`), and in the default Legacy format `50%25 of 100%.md` is `50%25 of 100%`. Such a page now has a new name: a link written with the old name (`[[a//b]]`) no longer reaches it, and its linked references follow the new name. `caf%C3%A9.md` stays `café` (REG-CM-NAMES-MALFORMED-ESCAPE, REG-CM-NAMES-EMPTY-NAMESPACE-PART).
- Renaming a page now updates the page names inside queries, as it updates links: `[[Old]]`, `(page "Old")`, `(page-ref Old)` and `#Old` in a `{{query}}`, and `name = 'Old'` in a `{{tine-query}}`, on every page, also where the query is the page's only mention of the renamed page. Plain search text such as `"Old"` stays as written. Logseq leaves query text alone unless the same block also links the page, so this is a deliberate difference (internal REG-CM-RENAME-QUERY-ARG-PAGE-DEPENDENT).
- A rename now changes exactly what Tine reads as a reference to the page, and nothing else. It now also updates a property name that names the page (`Old:: value` becomes `new:: value`, lower-cased and hyphenated as Logseq writes it), `word#Old`, Org links with a label (`[[Old][a label]]`), Org headline tags (`:Old:`) and `:tags:` in an Org properties drawer (internal REG-CM-RENAME-ORG-LABELLED-LINK, REG-CM-RENAME-ORG-TAGS). It no longer changes `[[Old]]` inside math, an HTML comment, inline HTML, after a `\[[` escape, in a `:LOGBOOK:`, or text after an unmatched `[[` that Logseq and Tine read as one other link. Logseq's rename replaces such text too; this is a deliberate difference.
- Merging a page into another now moves the merged page's favorite to the page it was merged into; if that page was already a favorite, it is listed once. This is a deliberate difference from Logseq, which drops the merged page's favorite: a favorite works like a link, and a merge rewrites links. A partial configuration-save failure reports that the page moved while home-page or favorite updates may need repair (REG-RENAME-CONFIG-WRITE-FAILURE-REPORTED).
- Trashing an asset (removing an inline image, or the trash buttons under Settings > unused assets) no longer reads every page while other saves wait: on a 10,000-page graph each trash took about 50 ms with the graph's writer held, now under 2 ms, after a one-time build at the first trash of a session. Every reference that protected an asset before still protects it (REG-COST-ASSET-TRASH-NO-GRAPH-WALK).
- Printing or saving one page as PDF no longer scans the whole graph first: on a 10,000-page graph preparing the page took about 0.6 s and now takes about 1 ms. The printed page is read fresh from disk; embedded pages and blocks come from the graph as last loaded (REG-COST-PRINT-ONE-PAGE).
- **Unlinked References** are computed only when you expand the section, as in Logseq, instead of on every page open while the section sits collapsed: opening a page no longer searches every block of the graph for its name. The header shows the count once the section has been opened, and folding it again keeps the result (UI-COST-6A-UNLINKED-LAZY).
- Scrolling the **Journals** page no longer reads the journals folder from disk for every three days it adds, and each day's Linked References find that day's journal directly instead of checking every journal name. This mostly helps large journals folders on Android (REG-COST-8-JOURNAL-STEP-NO-LISTING).
- `tine edit`, `prop`, `move`, `delete`, `add --under/--after/--before`, `ref` and `embed` with a block UUID find its page through the block-id index instead of reading every block of the graph (twice for `tine ref`). An `id::` that appears on two pages is still refused as ambiguous (REG-COST-9B-BLOCK-HANDLE-INDEX).
- Typing a link, tag or alias costs work in proportion to what changed, not to the size of the graph. An autosave while typing inside `[[…]]`, `#tag` or `alias::`, or linking a page that already exists, no longer reloads the list of every page name: Tine sends only the names that appeared or disappeared, which was about 2.6 MB per save on a 10,000-page graph. `[[` suggestions no longer reread every page on each keystroke, and property-name suggestions after `::` load the property names once when the list opens and the values only for the property you pick, instead of every property and value on each keystroke. Suggestions are unchanged (REG-PERF-LINK-EDIT-INVENTORY-REFETCH, REG-PERF-COMPLETION-GRAPH-WALK).
- Renaming a page checks the graph's files on disk once instead of twice or more, and a rename, a page delete or a stray-file rescue no longer checks the assets folder, so these operations on a large graph spend less time in disk checks, most on Windows and Android. They still notice a page an external editor or a sync client changed just before (REG-PERF-RENAME-DELETE-WALKS).
- `tine edit BLOCK TEXT` (including `TEXT` read from stdin with `-`) now refuses a supplied parser-owned LOGBOOK drawer without the read's `--rev`, preventing stale full buffers from replacing newer clock history. Plain text edits still retain current history without `--rev` (REG-CLI-LOGBOOK-REV-REQUIRED).
- The Quick capture Guide page now says Tine has no built-in system-wide hotkey (the **Quick-capture: file to today's journal** key, Ctrl+Shift+Enter by default, files what you typed inside the capture box) and gives the setup for Linux, Windows and macOS, plus the tray menu as a no-shortcut way in (GH #807).
- The CodeMirror editor keeps focus when a duplicate block mounts, respects newer clicks during journal loading, reveals the caret below sticky notices and after late images, and places desktop formatting over the selection (UI-CM6-SYNC).
- The CodeMirror editor uses the block's own line height and padding, so entering edit mode no longer nudges wrapped lines and the blocks below (UI-CM6-LINEHEIGHT).
- In the CodeMirror editor a SCHEDULED/DEADLINE line shows as the same date chip as the view while the caret is elsewhere, and as its source only while the caret is in that line (UI-CM6-PLANNING).
- In the CodeMirror editor a heading block (`#` headings, `heading:: N`, `heading:: true`) is drawn at the heading size of the view while it is edited, so entering edit no longer shrinks it and moves the blocks below (UI-CM6-HEADING).
- The editor of a single-line block with `heading:: N` or `heading:: true` keeps the heading size while editing, as in Logseq; before, only a `#` heading did (UI-EDITOR-HEADING-PROP).
- In the CodeMirror editor a code or calculator block no longer shows its fence lines, and its line numbers and language label are visible, so it is as tall as in the view and the textarea editor (UI-CM6-CODEJUMP).
- `SCHEDULED:` and `DEADLINE:` written on one line show as two date chips with no stray `<date>` text left in the block, in the view and in the CodeMirror editor (UI-CM6-SAMELINE).
- In the CodeMirror editor a TODO, DOING, NOW, LATER or DONE marker (with or without a `[#A]` priority) is drawn exactly as in the view while the caret is elsewhere: the checkbox keeps its size, border and state colour, the marker chip its place and the gap before it, CANCELED has no box, and the priority reads `[#A]`. A `[[page reference]]` keeps its brackets like the view, so the line no longer narrows when the caret leaves it (UI-CM6-TASKMARKER).
- In the CodeMirror editor, an empty block (a new block, or one you click into) now shows a blinking caret before you type the first character; on Linux the native caret of an empty CodeMirror line was not painted at some positions on the page, so the editor looked unfocused until a character appeared. The caret of an empty block is now drawn by the editor itself, and the native one takes over as soon as there is text (UI-CM6-EMPTYCARET).

### Fixed

- Undo in Quick Capture no longer brings a capture of several blocks that you filed or threw away back into the next one.
- Leaving a block after Undo no longer empties Redo when Tine puts a SCHEDULED or DEADLINE line in its place or takes off empty lines at the end. That tidying is no longer an Undo step.
- On Android, Search and Commands opened while editing accept typing straight away; before, the search field stayed empty (UI-CM6-PALETTE-FOCUS-HANDOFF-1116).
- While you type in the CodeMirror editor, the caret stays visible below the sticky notice and pinned parent blocks, as it does in the classic editor (UI-CM6-CARET-REVEAL-SCROLL-HANDLER-1116).
- A page link with a label, Org `[[Page][label]]` or Markdown `[label](Page)`, now renders as a page reference with the Show brackets setting, and opens the page, like a plain `[[Page]]` link (#966).
- Hierarchy page links follow **Show brackets**, collapsed numbered-list markers stay circular and centered, and bullet threading no longer draws stubs through margin comment messages (#959, #963, #129).
- Moving or reindenting a block carries its children's indentation with it, including multiline bodies and drawers ([discussion #960](https://github.com/martinkoutecky/tine/discussions/960)).
- Typing in a zoomed block no longer rechecks unrelated descendant rows when its text changes (REG-ZOOM-TYPING-COST).
- PDF annotation saves changing unrelated sidecar layout, wrapped text and coordinate digits; new highlights use Logseq's multiline EDN layout (GH #954).
- Clicking code edits just the code; clicking elsewhere in its bullet opens source with the fences visible. Moving the caret keeps that source view, with or without surrounding text, in both editors (#879).
- Adding PDF highlights preserves existing asset-link labels, including alternative spellings of the same PDF, and percent signs in PDF filenames round-trip correctly (#953).
- Our Flatpak bundle enables quick share when the deployed viewer passes the same compatibility check as other builds (IqKXo).
- Bullet threading aligns parent stubs and child connectors and draws clean branch junctions in All nested outlines (#129).
- Journal feeds and page readers recover from repeated changes during loading without reporting a false read failure (IllHs).
- Code block language labels open the fence source for editing by mouse, touch or keyboard, in either editor. Code without a language shows a plain-text label (GH #879).
- Printing and HTML exports cut recursive sibling embeds at one shared block expansion limit, avoiding repeated expansion work (I-22, IhtgY).
- Open windows keep the saved interface language when change broadcasts arrive out of order (CBNyU).
- Code line numbers stay readable with wrapping enabled, and the gutter grows to fit larger numbers in reading and both editors (GH #946).
- In-block numbered lists show their stored numbers after editing (GH #947).
- Find in page says how many embeds and queries are not searched yet, and updates matches as they load without retyping (#935).
- Late page reads preserve newer saved text, and merges and conflict resolutions refresh pages already on screen (Hd-bI).
- Block selections belong to their pane and outline, so selection actions cannot change blocks on another surface; Delete and merge keep the surviving selection on its original surface (Ifods).
- Failed graph and device setting saves name the setting in the active interface language, including **Reference previews** (l10n-labels-1113; #824).
- An unreadable `config.edn` is explained on page banners and in Settings errors. A live arrival raises one notice and makes open pages read-only; repairing it clears the graph restriction without reopening (Hl2_0).
- Conflict review keeps the last known saved ancestor when typed changes could not be saved, instead of looking for an unpublished draft in its history (#964).
- Saving or externally changing one open page no longer makes keyboard navigation revisit every unchanged journal page in the feed; on a 129-page feed the update drops from ~117 ms to ~55 ms (IllLE).
- A page whose properties cannot be parsed is refused consistently while opening, including during startup, and an edit cannot overwrite its unreadable bytes (internal: REG-READABLE-OWNER-COLD; HbcTw).
- The sidebar keeps workspace creation and menu controls within reach instead of clipping them into the editor (IcYyc).
- All Pages keeps timestamps and backlink counts current when updates for different pages arrive out of order (REG-ALLPAGES-METRIC-ORDER).
- Enter after text in a query or linked-reference result creates a child and keeps editing it, even when the child does not match the query (internal: UI-QUERY-REF-ENTER-EDITOR-1113).
- A phone toolbar keeps Calendar, Journals, Share and the theme toggle on the bar down to about a 360-pixel-wide window instead of moving them into "…" on a 390-pixel phone: the small workspace switcher no longer sits on the bar at that width, and workspaces stay one tap away as the first row of the left drawer. On Settings → Keyboard shortcuts on a phone, every command's id now starts at the same place, with Unbind and Reset at the end of the line (#926).
- On iOS, Settings → Graph and the graph lists show a graph as the folder inside Tine's Documents folder (for example `Documents/Graphs/Work notes`) instead of the long app-sandbox path; Copy path still copies the full path (#926).
- Moving a block with Alt+Shift+Up/Down in the CodeMirror editor keeps its selected text selected; depending on timing it could collapse to the start of the block (internal: UI-CM6-MOVE-KEEPS-BROWSER-RANGE-1112).
- Find in page no longer changes its count while Linked References load on scroll: it counts the page's own content, the find bar says "Linked references not searched" (likewise Unlinked and block references), and **search linked references** opens that section's own search with your query, which covers every group (GH #935; internal: UI-GH935-FIND-REFERENCES-SCOPE).
- Ctrl+K typed while the window was still taking in the graph could offer only **Create page** for a page that exists; the switcher now asks again and lists the page without retyping (UI-SWITCHER-SEARCH-OUTLIVES-EPOCH-1111).
- A view that was reading when the window repainted (opening a graph, a rename, a typography or journal-title-format change) could keep an empty answer: a duplicate journal file previewed as empty beside its Trash button, a readable conflict shown as unreadable, the journal template list empty with the chosen template marked missing, an empty visual query builder or query text, a silent audio player. These views now ask again and show what the graph holds (UI-GRAPH-RESOURCE-OUTLIVES-EPOCH-1112).
- Page merges no longer refuse (or, for some Org pages, crash) when moved header bytes such as an outline bullet or alias remainders would have opened an extra block or hidden a protected occurrence, or when a survivor header with children starts with an empty alias line (REG-CM-MERGE-LEFTOVER-LAYOUT, REG-CM-MERGE-TARGET-BULLET, REG-CM-MERGE-ORG-LEFTOVER-PANIC, REG-CM-MERGE-ORG-HIDDEN-OCCURRENCE).
- Org pages whose page properties sit in a head `:PROPERTIES:` drawer can be merged: before, the merge refused when either page had one. A source drawer entry whose key the other page's header already has, or a drawer alias with a duplicate member, still refuses, leaving both files unchanged; so does a merge whose leftover would turn the source's `#+title:` line into a tag, which an empty source drawer used to cause (REG-CM-MERGE-ORG-DRAWER).
- Pages whose lines end in a lone CR (alone or mixed with LF and CRLF) can be merged in Markdown and Org, keeping every line's own ending; before, the merge refused, or kept the alias line out of the header or put the source body first (REG-CM-MERGE-LONE-CR).
- Page merges no longer turn a CRLF survivor's own alias line into LF or add LF-only Markdown lines to a CRLF page, and accept a page with a wholly quoted or empty alias value (REG-CM-MERGE-LINE-ENDINGS, REG-CM-MERGE-MEMBERLESS-ALIAS).
- Page merges accept retained aliases with duplicate wrapped, tag or unusually spaced members, and source property headers with children, preserving protected text and child depth (REG-CM-MERGE-RETAINED-ALIAS-DUPLICATES, REG-CM-MERGE-SOURCE-HEADER-CHILDREN).
- A page merge or rename that would write a page too large for Tine to open again is refused before anything is written, and pages whose aliases use a Markdown backslash escape such as `alias:: C\#` can be merged, keeping the escape (REG-CM-MERGE-UNOPENABLE-SURVIVOR, REG-CM-MERGE-ESCAPED-ALIAS).
- Merging pages keeps equal clashing header properties, blank header lines, original body layout and mixed line endings (REG-CM-MERGE-COMPLETE-TEXT).
- Merging Org pages keeps the survivor's title in Logseq by containing leftover source directives as body text (REG-CM-ORG-MERGE-DIRECTIVE-TITLE).
- Saving an empty merge survivor again keeps the old source title as block text and preserves the survivor's name (REG-CM-MERGE-SAVE-CLOSURE).
- Merges rewrite tag-shaped aliases while keeping their hash and existing link wrappers (REG-CM-TAG-ALIAS-MERGE).
- A relative PDF link such as `![paper](../papers/x.pdf)`, `![paper](file:../x.pdf)` or Org `[[file:../x.pdf][paper]]` now opens in Tine's read-only reader (desktop), like an embedded `file://` PDF, instead of the system viewer. The path is read from the graph folder, as for other file links; `![paper](assets/x.pdf)` still opens the annotated reader (#732).
- Settings diagnostics always includes ready and publication times when the launch status is ready, including after load recovery (internal: REG-LAUNCH-DIAG-READY).
- On phones, including iOS with interface scaling above 100%, Settings controls that do not fit beside their labels move to a separate line and wrap. Long graph paths and spellcheck language controls no longer make the pane scroll sideways. Toolbar actions that do not fit stay reachable in the … menu (#926).
- Typing in a block that shares its parent with comment threads, or in a folded block that shows an "N below" count, no longer slows down as the outline grows: comment membership, highlights, grouping, the margin and the below count follow each edit instead of rescanning every sibling or hidden child (GH #891; UI-MC010-MEDIUM; UI-MC010-BELOW).
- The arrow keys in the comment margin and popover move through threads in the order the cards are shown, so a second thread on the same passage is no longer skipped (GH #891; UI-MC010-KEYBOARD).
- Opening a journal day no longer exposes a journal masked by an ordinary date page, including after a missed sync delivery (GH #863; internal: REG-GH863-MASKED-JOURNAL-PROBE).
- A query or table no longer stays empty or stale until reload when a page it lists starts or stops existing without a file of its own: linking a new `[[Page]]`, giving a blank `Brand/Child` file its first text (which makes `Brand` a page), or removing a page's last reference now refreshes the queries that can list that page, and only those (internal: hHbdR0, REG-QUERY-FILELESS-PAGE-STALE, REG-PERF-PAGE-LIFECYCLE-PRECISE-SUMMARY).
- After merging duplicate files of a journal day in Settings, the day shows the blocks from both files, whether it was already open or is opened afterwards (internal: UI-DUPLICATE-DAY-MERGE-REFRESH).
- Page and block properties now have a tinted, rounded panel, following the active theme and Logseq's `--ls-block-properties-background-color` custom CSS variable (#920).
- Query groups that include prose before the first outline block now keep their ordinary rows editable through typing, saves and structural edits, as groups with page-property rows already do (UI-HCP6JS-QUERY-GROUP-LIVE-WHILE-EDITING).
- A page rename or merge, and the journal file-name migration, refused because `config.edn` could not be read (not valid UTF-8, too large, or an iCloud placeholder) now say so: "Couldn't read config.edn. The graph is open read-only; repair the config and reopen the graph." It used to show the raw read error, such as "invalid utf-8 sequence of 1 bytes from index 35". Writes are refused exactly as before; fixing or replacing `config.edn` lifts it (internal: HVgII; UI-HVGII-READONLY-CONFIG-REFUSAL-TEXT).
- Pressing Enter over selected text in the default editor now deletes the selection and splits the block where it began, as Logseq and the CodeMirror editor do; it used to keep the selected text in the new block. In both editors one Undo now restores the block with its selected text (internal: UI-EDITOR-ENTER-SELECTION-DELETES).
- Choosing a template from the slash menu, or pasting several lines, no longer changes the block when the insert then fails: the `/template` text stays where it was, the block keeps its open editor and nothing is left to save, with one error message instead of two. A template that is inserted now undoes in one step. In the CodeMirror editor, pasting one block with children into an empty block now leaves the caret at the end of its text, as in the default editor (internal: UI-EDITOR-TEMPLATE-TRIGGER-REFUSED, UI-EDITOR-PASTE-OUTLINE-REFUSED).
- Rename navigation now follows names actually rewritten in macro, query and Org link targets, and keeps reference-only children named solely in skipped conflicted files at their old names (REG-RENAME-REPORT-APPLIED-TARGETS).
- Windows: refusing to rename a page whose Org file is read-only names the file as `C:\…\pages\Old.org`, without the internal `\\?\` prefix (REG-WIN-RENAME-REFUSAL-VERBATIM-PATH).
- `tine page rename OLD DATE` when that day already has a journal now refuses with `page-exists` and says nothing changed, as for any taken name. It used to answer `uncertain` ("inspect disk before retrying") although it had written nothing (internal: REG-CLI-RENAME-DATE-JOURNAL-REFUSAL).
- On a published site or a quick share made by an older Tine, a link to an alias of a journal (such as `[[launch day]]` for a journal with `alias:: launch day`) opens that journal instead of a blank page, with the journal's linked references (internal: UI-PUBLISHED-LEGACY-JOURNAL-ALIAS-LINK).
- An IME composition cancelled by losing focus (the window switched away, a picker took focus) no longer leaves the editor, or Quick Capture's File capture, ignoring what you type next (internal: UI-OG-L9-18-IME-BLUR-ABANDONED).
- Copying a large image or text through a Linux clipboard tool no longer pauses 5 ms each time the pipe fills, so a big copy to a tool that reads promptly finishes in a fraction of the time; a tool that stops reading is still given up on after the same stall (internal: REG-OG-RF1-CLIPBOARD-POLL).
- A parser failure during Enter, Tab or another outline edit now leaves the outline and the block's text unchanged and says so; the next edit works. Before, the edit failed silently and the CodeMirror editor also inserted the Enter into the block's text. Errors raised inside a parser call no longer build up over a session until an ordinary edit fails. Pressing Enter over selected text in the CodeMirror editor no longer deletes the selection when the edit then fails, and a failed double Enter out of a code, calc, fence, math or page-properties block (either editor) no longer trims the block's blank last line (internal: REG-WASM-UNWOUND-EXCEPTION-POISON, REG-CM6-STRUCTURAL-KEY-THROW, REG-CM6-ENTER-SELECTION-REFUSED, REG-EDITOR-MULTILINE-EXIT-REFUSED).
- `tine add --page` and `tine page create` resolve a name no page claims yet the way the app does: two spellings of one new page named at once (`Foo` and `foo`) write one page instead of one command being refused with an internal `Twin` message, and a date such as `2026_11_02` or `Nov 2nd, 2026` creates that day's journal instead of a second file under `pages/` (internal: REG-CLI-SPELL-ABSENT-TWINS-PARALLEL, REG-CLI-SPELL-DATE-NAME-IS-JOURNAL).
- Changing code wrapping keeps the visible reading row in place with the CodeMirror editor too, including main, split and sidebar panes (#453).
- CodeMirror page and tag completion uses one search per typed query, showing choices on the first reply without a duplicate read or empty intermediate list (GH #767; internal: UI-CM6-COMPLETION-SINGLE-INPUT).
- Extending page or hashtag suggestions re-ranks the previous matches, preserving their exact order while avoiding a fresh scan of rejected names in both editors (internal: UI-PERF-COMPLETION-INCREMENTAL).
- Advanced query lists honor `:breadcrumb-show? false`, hiding ancestor trails while retaining grouped page headings, including in the sidebar and embeds (GH #881).
- Date aliases recognize every spelling accepted by the graph's journal formats in links, references, counts and queries. Their alias groups keep unrelated ordinary date files separate, and mounted links follow alias edits. Namespace trees, macros and hierarchy attach date-prefixed children to the canonical journal parent (REG-CM-DATE-ALIAS-CONSUMERS, REG-CM-DATE-ALIAS-GROUP-KIND, UI-CM-DATE-ALIAS-REACTIVE, UI-CM-DATE-NAMESPACE-PARENTS).
- Page and hashtag suggestions update while typing, and quick-switcher page matches appear without waiting for block search (GH #899).
- Page embeds keep their bullet pinned while scrolling through embedded rows, with embedded parents stacked below; block embeds keep their single source-root bullet pinned (GH #898).
- Known property values appear after typing or pasting a Markdown property key and when editing an existing value in either editor; pending suggestions appear when they finish loading (UI-PROPERTY-VALUES-TYPED).
- CLI page-property shape refusals explain the cause and point to `tine prop set --page` (GH #839).
- Code blocks keep their Copy code control available while editing: hover the corner on desktop, or keep the caret in the code on touch screens, in both editors (GH #879).
- Wide Markdown and Org tables use free pane space, then wrap cell text to fit; long URLs wrap and unbreakable content scrolls inside the table (GH #802).
- Editing tables and outlines, browsing journals, selecting blocks or cells, folding references and marking pages seen avoids repeated work in unrelated views and idle queries (GH #886).
- Scrolling Linked References avoids repeated work in unrelated grids, icons, reference badges and caches as source pages load and leave view (GH #886).
- Long Linked and Unlinked References sections stay responsive while scrolling: groups far from view are set aside and redrawn when you come back, keeping their folds, edits and selection, and memory no longer grows with every group you scroll past (GH #886).
- Block queries now include matching prose before the first Markdown bullet or Org heading, separate from the page-property header. Clicking its result edits and saves the source prose in place as its first outline block. Existing launch checkpoints rebuild once on the first upgraded open (REG-CM-PREAMBLE-QUERY-ROWS, UI-CM-PREAMBLE-QUERY-ROWS).
- A rename or merge is now refused, naming the journal, when it would break a link that reaches a journal through the old name (for example `[[old/sub]]` where a journal declares `alias:: old/sub`, and `old` is renamed). Journals keep their names. A journal no such link reaches does not block the rename (REG-CM-JOURNAL-REFERENCE-LOSS, UI-CM-JOURNAL-REFERENCE-LOSS).
- Keyboard follow-link on Org pages uses the current graph filename format after a format change, including links whose parsed text is already cached (UI-CM-ORG-FOLLOW-CODEC).
- Dates named only by links or tags now appear once as journals in All Pages and page queries, using the graph's journal formats. Creating the journal no longer leaves an extra ordinary date page. Published sites keep their date spelling rows so existing viewers can still open every linked spelling (UI-CM-FILELESS-DATES).
- Scrolling a long Linked References section no longer gets slower the further you scroll: loading or unloading one source page no longer makes every group already shown recheck its block references (GH #886).
- Advanced Logseq queries recognise `sort-by` with a `juxt` of `get` functions on priority, scheduled, deadline and content, including scheduled-else-deadline. Later keys break ties, missing values follow the supplied defaults, and content sorts by the full raw text. Single-key forms work too; an unsupported key still refuses the whole query (GH #852).
- typing DONE over a bare DOING closes its running clock in the CodeMirror editor (UI-CM6-MARKER-CLOCK-EXIT).
- leaving a block normalizes planning lines and finishes page-header validation and cleanup in the CodeMirror editor (UI-CM6-PLANNING-EXIT, UI-CM6-PAGE-HEADER-EXIT).
- returning from another application restores the same edit and caret in the CodeMirror editor (UI-CM6-WINDOW-FOCUS-CARET).
- Follow link and Open link in sidebar work at the caret in the CodeMirror editor (UI-CM6-FOLLOW-LINK-CARET).
- Renaming onto an empty file whose name is another page's alias now asks whether to merge into the owner or make the name its own page. Merging into the owner retains the empty file; making it its own page fills that file. A source with no file offers only the merge and Cancel. Alias-only names no longer appear in namespace trees, namespace counts, macros or Hierarchy; alias completion and navigation remain available. Published sites keep their existing namespace behavior (UI-CM-R11-ALIAS-DIALOG, UI-CM-R11-ALIAS-NAMESPACE).
- On macOS, **Option+Shift+Cmd+V** and **Edit → Paste and Match Style** now paste plain text in either block editor, alongside Cmd+Shift+V (#857).
- picking a block without an id in the CodeMirror editor's `((` picker wrote a reference to an id the block never got, so the reference showed nothing; it now references the id it stamps, as the classic editor does (internal: UI-CM6-PICKER-DANGLING-REF).
- in the CodeMirror editor, Tab, Shift+Tab, Move up/down and Escape on the text of a whole-block embed now act on the embedding block on this page, as in the default editor; they used to move or select the embedded block in its own page (UI-CM6-EMBED-ROOT-ACTS-ON-SOURCE).
- A page named like a relative path or a web address, such as `./notes/x`, `../x/y` or `https://example.com/a`, is no longer shown as a namespace: the sidebar's Namespaces tree and the Namespaces view no longer list it, and its page shows no Hierarchy section and no namespace path above the title. Renaming a page named `.` (or `https:`) no longer moves `./x` (or `https://example.com/a`) along with it, and renaming `.` onto an existing `./x` is offered as a merge instead of being refused as "its own child". Logseq treats these names the same way. Published sites keep showing such names as before (REG-CM-RENAME-RELATIVE-NAME-SUBTREE, UI-CM-NS-VIEWS-RELATIVE-URL-NAMES).
- Settings search finds appearance themes by name and description and installed plugin settings, and jumps to their exact rows. Settings controls, search and the generated inventory now share descriptors so new settings stay discoverable (#866).
- A namespace page that has no file of its own, such as `Work` for a page titled `Work/Plan` or a link `[[Work/Plan]]`, is now a page everywhere, as in Logseq: it has a row in All pages, page queries find it, and it appears or goes as soon as its first child appears or its last child goes. Before, only the namespace tree showed it, and it was missing from All pages and queries. The Namespaces view now counts it among the pages below a namespace (REG-CM-NAMESPACE-PARENTS-INVENTORY, UI-CM-NAMESPACE-PARENTS).
- Typing `[[` (and the quick switcher) now offers a namespace page that has no file of its own, such as `Work` for a link `[[Work/Plan]]`, as Logseq's page search does. And a link to a relative path or a web address, such as `[[./notes/x]]`, `[[../x]]` or `[[https://example.com/a]]`, is no longer taken for a namespace: before, it made pages named `.`, `..` or `https:` appear in All pages and count as references to them. Logseq treats these names the same way (REG-CM-COMPLETION-OFFERS-NAMESPACE-PARENTS, REG-CM-NAMESPACE-RELATIVE-URL-NAMES, UI-CM-COMPLETION-NAMESPACE-PARENTS).
- Page queries find a journal by any spelling of its date: `(page "2026-10-26")`, `[[2026-10-26]]` and Tine query `@page and name = '2026-10-26'` now find the Oct 26th, 2026 journal and its blocks, as the link `[[2026-10-26]]` opens it; before they found nothing unless written in the journal's title format (internal REG-CM-QUERY-DATE-SPELLING-FOLD).
- Escape in the CodeMirror editor's Markdown or Org code block reveals editable raw source, including the source delimiters; a second Escape leaves editing (#865).
- A published site (static export or quick share) opens a link as Tine does: a link to an empty page named like an alias opens that file, a date spelled another way (`[[2026-10-26]]`) opens that day's journal, a journal's alias opens the journal, an alias two pages declare opens the first of them, a namespace parent is a page, the page header lists the pages that declare its name, an empty journal no longer counts as a day with content, and the graph's own journal title format is used. A permalink opens the page its link opens, on open and on refresh. Before, the published viewer guessed these answers itself and could open a different page or none. The site gets the answers from Tine when it is published, and only from the pages being published: a page left out is never named. Sites and shares published before keep reading as they did (UI-CM-Q13-PUBLISHED-EMPTY-ALIAS, -DATE-LINK, -NAMESPACE-PARENT, -ALIAS-OWNERS, -ALIAS-GROUP, -CONTENT-DAYS, -JOURNAL-FORMATS, -PERMALINK).
- A static export no longer reveals pages it leaves out. Its plain HTML pages ran queries over the whole graph and said how many results on non-public pages were omitted, a number that changed with your private pages; a query export with "Include the query text" named the page the query was written on even when that page was not exported. Both now come only from the exported pages. A share or query export of several pages named like an alias of them no longer takes over that alias's links: the share is refused with the reason, and the query export names its page list "… (export)" (REG-Q13-PUBLISHED-HTML-PRIVATE-COUNT, REG-Q13-QUERY-EXPORT-NAMES-PRIVATE-HOST, REG-Q13-HOME-SHADOWS-ALIAS).
- Renaming a page to a date such as `2026-10-26`, when that day's journal exists, now offers to merge into the journal, whichever way the date is written. Before, it quietly made a second page for the same day (REG-CM-R10-RENAME-ONTO-DAY-MERGES).
- After merging a page through an alias (renaming ML notes to ML, where Machine Learning has `alias:: ML`), a query that named the old page, such as `{{query (page "ML notes")}}`, now names Machine Learning, the page that remains. Before, it named `ML`. Links keep the name you typed (REG-CM-R11-ALIAS-MERGE-QUERY-SURVIVOR).
- Renaming a page onto a used name inside its own namespace, such as `Foo` to `Foo/bar` when `Foo/bar` is a page or an alias, is refused with the reason and changes nothing. Before, Tine merged `Foo` into `Foo/bar`, a page that moves with `Foo` (REG-CM-R12-OWN-CHILD-REFUSED, UI-CM-OWN-CHILD-REFUSAL-REASON).
- A rename that only changes capitalization onto a file another page already uses now says which page holds that file. Before, it failed with "page changed repeatedly during rename", as if trying again could help; nothing was written then or now (REG-CM-R14-CASE-ONLY-FILE-TAKEN).
- A table, board or filter whose formulas use `today()` or `now()` now shows the new day's values when the date changes in a window left open overnight, instead of keeping yesterday's until a row is edited. Sheets whose formulas never read the date are not recalculated, and `now()` moves with the day, not by the minute (internal: UI-CBENA-SHEET-FORMULAS-FOLLOW-THE-DATE).
- Renaming a page also moves a tab, split pane, sidebar item or Recent entry that shows one of its namespace children: after `Old` becomes `New`, a pane on `Old/child` follows to `New/child`, as in Logseq, whether the rename came from the rename dialog or the `tine` command line. Before, it stayed on `Old/child`, which opened an empty page. A child that exists only through links follows as well, because its links are renamed with the page; renaming `Foo` to `Foo/bar` moves every view of `Foo` once, to `Foo/bar` (REG-RENAME-NAMESPACE-CHILD-ROUTES).
- A rename whose page files moved but whose config.edn could not then be written (disk full, a permission change) no longer says "Rename failed" in the app: the pages refresh, and a warning says the page was renamed and that its home page and favorites may still name the old page. Before, the app reported a failure for a rename that had happened. The `tine` command line is unchanged: it reports the rename as uncertain (REG-RENAME-CONFIG-WRITE-FAILURE-REPORTED).
- A static export (`tine publish`, the app's site export) publishes a page that an outside tool rewrote to the same size with its modified time put back as the page reads now. Before, it could publish the older text (REG-EXPORT-SEES-EVERY-BYTE).
- A quick share (and a query export) of a page whose properties hold a `{{query …}}`, for example `tags:: {{query (page-property type note)}}`, now carries that query's answer. Before, only queries written in blocks were saved, so the shared page showed the static-export notice where the query was (REG-QS-PAGE-PROPERTY-QUERY).
- A page nested as deep as Tine opens it (128 levels) can be shared. Before, a page nested deeper than about 120 levels was refused with "the share document is not valid JSON" although the share page reads far deeper ones; a page nested beyond what the share page reads is refused with a reason that says so (REG-QS-DEEP-PAGE).
- Renaming a page leaves a query macro written as code inside a property's value, such as ``q:: `{{tine-query @page and name = 'Old'}}` ``, as it is written, like code in a block's text or a fence; the same macro outside code still follows the new name. Before, the page name inside that code was rewritten (REG-QS-RENAME-CODE-IN-DEFINITION).
- A `[[link]]`, `#tag` or `((block reference))` in a page's text before its first bullet (Markdown) or first heading (Org) now counts as a reference, as in Logseq: it shows in the target's Linked References, counts in All pages, makes a page only it mentions appear in All pages, and is updated when the target page is renamed. Before, it showed as a link but nothing else saw it, and a rename left it naming the old page (internal REG-CM-PREAMBLE-PROSE-REFERENCES).
- All pages no longer lists pages named by a block UUID (from `{{embed ((…))}}`) or drawings under `draws/`, which Logseq's All pages also hides (internal REG-CM-ALL-PAGES-UUID-AND-DRAWINGS).
- Page links you are typing find the page however you spell its name: with page `Foo`, typing `[[Foo/`, `[[/Foo` or `[[ Foo ` now makes Foo the default (Enter) instead of creating a new page, and a reference written `[[ Foo ]]` no longer adds a second, empty "Foo" row to the suggestions (REG-CM-COMPLETION-PAGE-KEY, UI-CM-COMPLETION-CREATE-DEFAULT).
- A published query site no longer holds two pages with the same name. A home page named like an exported page with a slash or different Unicode form (`/Notes`, `Notes/`) now gets the ` (export)` suffix, and two files claiming one non-ASCII page (`Über.md` and `über.md`) are refused like ASCII ones, instead of publishing two pages one link cannot tell apart (REG-CM-PUBLISH-PAGE-KEY).
- A page's "Also called" names are the aliases the graph honours. The right sidebar showed only the first of several `alias::` lines, and a page that has a header listed an `alias::` written in its first bullet too, although links to that name do not open the page (UI-CM-HEADER-ALIAS-LIST).
- Renaming a page no longer changes the text of a Markdown code block whose ``` fence opens on the bullet's own line; before, `[[Old]]` inside such code became `[[New]]` when the page also linked the renamed page (internal REG-CM-RENAME-FENCE-ON-BULLET-LINE).
- Renaming a page no longer rewrites brackets inside a URL, such as the nested arrays of `https://ex.com/q?[[[Old],[2]]]`, as if they were links (internal REG-CM-RENAME-URL-NESTED-ARRAY).
- Renaming a page now updates a `[[link]]` inside other macros (`{{cloze [[Old]]}}`, `{{renderer …}}`, plugin macros) and an Org file link to the page's file (`[[file:./Old.org][any label]]`) on every page. Before, these changed only on a page that also linked the renamed page somewhere else (internal REG-CM-RENAME-QUERY-ARG-PAGE-DEPENDENT, REG-CM-RENAME-ORG-FILE-LINK-PAGE-DEPENDENT).
- Renaming a page whose name starts with a non-ASCII capital, such as `Über`, now also updates a property named after it (`Über:: value`), which Linked References already counted (internal REG-CM-RENAME-NON-ASCII-PROPERTY-KEY).
- When another page holds edits that cannot be saved, a rename now refuses exactly when it would change that page's unsaved text: the window asks the rename itself. Before, `word#Old` refused needlessly, and a `[[Old]]` the rename would rewrite in some property and Org forms was let through (internal REG-CM-RENAME-UNSAVED-CHECK).
- A page's **Backlinks** count in All pages is now the number of blocks its Linked References lists. Before, it counted the page's own blocks and the Favorites page, counted nothing reached through an alias or another spelling of a journal's date, and could differ from the number in the page's own Linked References header (internal UI-CM-ALLPAGES-COUNT-NOT-LINKED-REFS). A page named the same as another page of the same kind (a non-owner twin) shows a dash, because its name opens the other page.
- All pages now lists the pages that exist only because something names them, as in Logseq: a link to a page with no file, a tag, a property name such as `type::`, a task marker or a priority. Logseq's built-in pages (TODO, DOING, the priorities A, B and C and the others) stay hidden, as in Logseq even when they have a file; such a file still opens from search and links. A block embed no longer turns its block's id into a page that link completion could offer. Page queries such as `{{query (all-page-tags)}}` list these pages too, by name with empty columns (internal UI-CM-PAGELIST-MISSING-REFONLY-PAGES, REG-CM-QUERY-MISSES-REFONLY-PAGES, REG-CM-PAGESET-MISSES-MARKER-PRIORITY-KEY). The counts refresh once typing pauses, like graph-wide query results. The first open after updating rebuilds the launch index once.
- On Android the CodeMirror editor now keeps the edited line on screen when the keyboard opens late or the page is scrolled after the first reveal, as the classic editor already did: the line comes back just above the keyboard toolbar instead of staying under it (#783; internal UI-GH783-CM6-KEYBOARD-FOLLOW). Not yet tried on a device.
- Renaming a page from the command line (`tine page rename`) now moves its favorite to the new name, also when no Tine window is open. Before, the sidebar kept the old name, and clicking that favorite opened an empty page of the old name (internal UI-CM-FAVORITES-CLI-RENAME-STALE).
- Renaming a namespace parent such as `proj` to `work` now moves a favorite child, `proj/child` becoming `work/child`, as Logseq does. Before, only the parent's own favorite followed (internal UI-CM-FAVORITES-NAMESPACE-CHILD-STALE).
- A favorite stored under an alias of a renamed page keeps its alias spelling, which still opens the page, as Logseq does. Before, Tine rewrote it to the new page name (internal REG-CM-FAVORITES-ALIAS-SPELLING-REWRITTEN).
- Changing a page's name with `title::` now moves the home page with it when the home page named that page, as it already moved the page's favorite (internal REG-CM-FAVORITES-RETITLE-HOME).
- Quick Capture opens the editor chosen in Settings after a restart, including when the stored choice arrives late (UI-CM6-SETTING-AFTER-RESTART).
- Changing the editor choice in one window reaches every other open window at once, including windows on another graph (UI-CM6-SETTING-AFTER-RESTART).
- The first block opened after a restart uses the editor chosen in Settings even when the stored choice arrives while the graph is loading (UI-CM6-SETTING-AFTER-RESTART).
- With a custom journal file-name format in `config.edn` (for example `dd-MM-yyyy`), a link, home page or favourite spelled the way the journal files are named, such as `[[22-10-2026]]`, now opens that day's journal. It used to open a blank page, and typing there created a second page for the same day (UI-CM-FILE-FORMAT-DATE-LINK-BLANK). Tine counts the file-name format as a date spelling on purpose, which Logseq does not do.
- When one journal day has two files, such as `2026_10_26.md` and `2026-10-26.md`, Settings → **Backups & recovery** → **Duplicate journal days** now marks only the file the day opens as canonical and offers **Merge** for the other. It used to mark both, so neither could be merged, and the **N conflicts** queue kept the file the day does not open (UI-CM-DUPLICATE-DAY-KEEPER).
- A link to a journal's alias now opens the journal instead of a blank page named like it (UI-CM-JOURNAL-ALIAS-LINK-BLANK). An alias spelled like a date opens its own page when that day has no journal.
- A journal's linked references now list every link that opens it, including other spellings of its date such as `[[October 22nd, 2026]]` or `[[2026-10-22]]` (REG-CM-JOURNAL-LINKED-REFS-LENIENT-SPELLING). A page whose aliases include a journal also lists links to that journal's dates (REG-CM-JOURNAL-ALIAS-GROUP-DATE-LINK). With a custom file-name format, query conditions on journal references (`journal`, `day`) count links spelled in that format too (REG-CM-QUERY-JOURNAL-FACT-FILE-FORMAT). A journal file named in the configured format is recognised as a journal when found in old trash folders.
- In a graph with the default file-name format, Ctrl+O (Cmd+O) on an Org link to a file, such as `[[file:./a.b.org][ab]]` or `[[file:./Ten___Child.org][ten]]`, now opens that file's page (`a/b`, `Ten___Child`). It used to open a blank page named as the file would be under the other format (UI-CM-ORG-FILE-LINK-LEGACY-FORMAT).
- The conflict overview now lists a sync copy under its page's name: the copy of `foo.md` with `title:: Bar` is listed as Bar, not foo (UI-CM-CONFLICT-ROW-PAGE-TITLE). A page merged or reverted from the conflict view keeps its `title::` name in the window (REG-CM-MERGED-PAGE-DTO-NAME). A page whose file holds conflict markers is still listed by its file name.
- `pages/contents.md` is named Contents, as in Logseq (REG-CM-CONTENTS-PAGE-NAME). Links to it and its file stay the same.
- **Creating a page, the first save of a day's journal and starring a favourite no longer reread the whole graph.** A page create, delete or rename used to list every folder again and open every page file for its title; it now updates the page list and the journal days with the names it changed (REG-PERF-CREATE-PATCHES-NAMES). A `config.edn` change that leaves the settings the indexes read alone, such as a favourite, the start of the week or a journal template, no longer rebuilds every index, and when it comes from another device it no longer rescans every file; a change to `:hidden`, the journals or pages folder, file name formats and the other build settings still rebuilds as before (REG-PERF-CONFIG-SETTINGS-NO-REBUILD).
- Opening or creating a page while a large graph is still loading (for example today's journal from the daily template) could make loading take nearly twice as long, because the graph was indexed a second time. Tine now keeps the index it just built (REG-LOADING-INSTALL-RACE-SECOND-BUILD).
- One bad file no longer stops a graph at launch, in a Settings rescan or after a config edit: a page that panics an index stage is listed unreadable and every other page works (REG-PANIC-COLD-LOAD-PER-ROW). A good page a one-time panic kept out comes back on the next window focus, with no edit (REG-PANIC-TRANSIENT-RETRY). Finding the bad file is bounded: when many files panic, the graph fails as before after a fixed number of tries instead of holding saves for thousands of them (REG-PANIC-PROBE-BOUNDED), and a page that panics only on its own, while the graph fails without it anyway, is not blamed (REG-PANIC-PROBE-NO-FALSE-BLAME).
- Publishing undecodable or oversized bytes of one page no longer makes Tine reread every other page, and that file is now listed unreadable (REG-PANIC-UNDECODABLE-KEEPS-CACHE). An open page whose saved text cannot be parsed is reported too, instead of dropping out of search and backlinks silently (REG-PANIC-HELD-NO-ROW-LISTED).
- A rename no longer leaves a link dangling when a file too big or too deep to parse spells the page's name in another Unicode normal form; it refuses and names the file (REG-PANIC-RENAME-NFC-LITERAL).
- A file a sync tool delivered with its original modification time, while Tine was saving or rereading that page, no longer leaves search, backlinks and queries on the old text until the page next changes. This could happen while the graph loaded, or after a failed load once its retry succeeded (REG-FAILED-LOAD-RACED-OBSERVATION-KEPT, REG-LOADING-ECHO-KEEPS-RACED).
- After a graph fails to load, opening a page or observing a changed file no longer publishes a partial graph before the retry succeeds (REG-FAILED-LOAD-RETIRED-ROWS-PUBLISH, REG-FAILED-LOAD-WATCH-DIFF-PUBLISHES).
- While a graph loads, a page's change is announced once and with its true kind: an own save is no longer reported as an outside edit, and rereading it no longer reports a change (REG-LOADING-HOST-PUBLICATION-LABEL).
- A journal file that arrives on an open page's path while the graph loads is found under its day at once, instead of after the load (REG-LOADING-JOURNAL-DAY-ON-HELD-PATH).
- Audit follow-ups (2026-10): a Linux image copy no longer hangs on a clipboard helper that stops reading (L7s5-03); copying a huge image refuses before reading its bytes (L7s7-01); a CLI run write while Tine quits is refused with nothing saved (`refused:quitting`, L9-11); one slow graph no longer delays another's warm (L7s4-04); a sign in a query date token is no longer a date (L3-12); `++` repeats on very old dates land in the future (L7s7-02); Org outline paste nests headlines by level and rich copy keeps continuation indentation (L3-08); `{{namespace a/b}}` heads with its own namespace (L7s6-04); a bracketed embed target resolves in view and export (L3-09); Mod+F stays with the focused pane over a PDF (L7s6-03); a closed conflict panel still reconciles its page (L7s6-02); a registry refresh cannot overwrite the saved theme (L7s8-03); mobile Back stays in its pane (L7s8-01); a block resolve no longer reports a block absent while its key moves (L2-10); swipe counts, repeated icon keys, folded query results and published search results follow the documented rule (L3-05, L3-10, L3-11, L7s6-05); board columns cost less (L7s8-04); trash withdrawals are durable and a drafts-only app-data directory survives identifier migration (L9-13, L9-16).
- One page the indexes choke on after the graph has loaded (delivered by a sync client or an external editor, or just saved) now costs only that page: it is listed as unreadable, while saves, the watcher and every other page keep working. It used to stop every later save until a restart. A save that trips a parser panic no longer makes Tine re-read the whole graph either. Renaming a page now refuses, naming the file, while a page Tine could not index may still link to it, instead of leaving that link broken with no word (REG-PANIC-INCREMENTAL-PUBLICATION, REG-PANIC-RENAME-UNINDEXED-REFERRER).
- Large graphs retain less memory through compact block records, immutable projection lists and the block-owner index, compact UUIDs and released parser-buffer slack. Generated graphs of 1,000 to 30,000 files used about 22% less Rust heap for the block-record and owner-index changes (REG-ANDROID-RESIDENT-HEAP).
- Plugin packaging now checks contribution IDs and entry paths with the same rules as the host, catching invalid packages before submission (PLUGIN-GRAMMAR).
- Concord bounds optional ledger work during stalled app-data writes and falls back to two-way review when coverage is degraded (L7-02).
- When another change holds page planning busy, Guide copies, journal migration, PDF and conflict changes, CLI writes and pull now report a consistent retry message instead of an internal planning error (REG-PAGE-PLANNING-BUSY).
- Ordinary text keeps the same line breaks when entering the CodeMirror editor, including nested blocks and sidebar panes (UI-CM6-PLAIN-WRAP-WIDTH).
- Typing in large pages and query results avoids rescanning unrelated block text for the compact Today task count, in-page find, query column choices, and sheet table and board fields (REG-PERF-RESIDUE-KEYSTROKE).
- `tine export static` explains a zero-page public selection and names `public:: true` and `--all-pages` (REG-CLI-STATIC-EMPTY-SELECTION).
- PDF and print exports keep images in nested asset folders distinct, including images with the same filename (REG-ARRIVAL-NESTED-PRINT-ASSETS).
- iPhone Spotlight search updates page titles and excerpts after edits made in Tine (REG-ARRIVAL-SPOTLIGHT-OWN).
- Editor parsing uses Logseq's whitespace rules consistently for planning dates and source offsets, including leading BOM and NEL characters (REG-ARRIVAL-TRIM-PARITY, REG-ARRIVAL-TRIM-CHECKPOINT).
- Formula cells show an error when generated text exceeds 262,144 characters, keeping repeated concatenation and list joins bounded (REG-ARRIVAL-FORMULA-OUTPUT).
- The CodeMirror editor keeps code syntax highlighting while editing, using the rendered view's languages and theme colours (UI-CM6-CODE-HIGHLIGHT).
- In the CodeMirror editor, clicking into the text of a block that also holds a code block with long lines no longer makes the block wider than its column (UI-CM6-WIDE-CODE-WIDENS-BLOCK).
- CLI `page show` keeps the indexed page name when another editor has just changed its title, so a block handle formed from the read cannot accidentally edit a different file (CLI-REVIEW-8).
- CLI requests without block text again enforce their 1 MiB limit before running; block add, edit and property writes keep their larger text allowance (CLI-REVIEW-8).
- Ctrl/Cmd+R and F5 no longer reload the whole app on Windows (#797). The webview's built-in reload ran on a stray Ctrl+R, discarded the screen state, and could not be changed in Settings → Keyboard shortcuts. Tine now consumes these keys; while editing, Ctrl/Cmd+R is **Comment on selected text**, which is listed there and can be rebound or cleared, and **Reload window** reloads on request.
- Settings → Journals: with a Journal sections page, the note under **Agenda window** no longer runs off the right edge of the Settings pane and clips **Open page**. It now wraps inside the pane, on desktop and phone widths (GH #808).
- "Expand children (one level)" and "Collapse children" now work on a query block (#792). They open and fold the query's result rows one level at a time (the hit rows first, then the rows below them), and the query block itself folds and opens as the last step; a query folded only by `{:collapsed? true}` in its text now opens. Result rows fold locally, as their own arrows do, so the page file is not changed. Table and board views and the table of a `#+BEGIN_QUERY` block have no foldable rows, so the commands do nothing there.
- A `#+BEGIN_QUERY` block whose map has `:remove-block-children? false` now lists every matching block, children of matching parents included, also when the map holds a simple query such as `{:query (task TODO DOING) :remove-block-children? false}` (#651). The option was read for a `{{query {:query [...] ...}}}` map only and was dropped for `#+BEGIN_QUERY`, in the page and in published pages. A `{{query (task TODO) {:remove-block-children? false}}}` macro now honours it too.

## [0.9.0] - 2026-11-16

Tine 0.9.0 makes the 0.9 Beta line stable. It is Tine Beta 0.9.0-beta.14 (the
fourteen Beta sections below list everything it changed since 0.8.0; the 0.8.1
to 0.8.4 fixes are included). Your settings, graphs and sessions carry over
from 0.8.x. The highlights: margin comments on selected words, with replies;
git built in, on phones too (automatic commits, sync with a remote, cloning a
graph or making one a repository), with **Changed since you last looked**
marking what others committed; a Share dialog for folder exports and encrypted
quick-share links; a command line that can write blocks and pages, for scripts
and AI agents working beside you, now also on Windows; open tabs in the sidebar
and an **All graphs** switcher; editable hover previews; launch backups as one
zip each; and launches that rebuild their indexes about twice as fast on large
graphs. Properties Tine gives its own meaning are now named `tine.<name>`, so
your own `author::` or `quote::` stay yours.

**Known issues:** Agents writing through the Tine CLI to the page you are typing in can end in a save conflict. Nothing is lost: Tine keeps both versions and you resolve it in the app (#964).

### Changed

- Stable Tine now carries the 0.9 Beta line. Beta keeps its separate app and update channel, and continues with the next development line.

## [0.9.0-beta.14] - 2026-11-15

### Fixed

- Skipping a new code block's language picker keeps the caret after typed or composed text, so typing `123` no longer produces `231` (#879).
- On Windows, **Open in new window** no longer freezes Tine once a page window has been opened in an earlier session. The window-size memory no longer restores page windows from inside window creation, where it deadlocked; Tine's own session restore still places the windows it reopens (GH #809; UI-GH809-POPUP-RESTORE-DEADLOCK).
- Scheduled & Deadline and other journal queries no longer vanish for a moment while you type in a journal or fold them (#944).
- Multiline and quoted PDF highlights keep annotation properties together so block references survive in Logseq (#953).
- Quick share is available again in Beta builds when the deployed viewer reads the build's shares (internal: REG-QS-VIEWER-09).
- iOS TestFlight and Microsoft Store builds now enable quick share when their deployed-viewer check passes (internal: REG-QS-ATTEST-STORES-09).

## [0.9.0-beta.13] - 2026-11-14

### Fixed

- Mouse back and forward buttons no longer drop history steps when pressed repeatedly on Windows (#948).
- After you leave a page, Backspace and Delete no longer remove blocks that were selected on that page (internal: UI-BETA13-HIDDEN-PAGE-DELETE).
- A block moved between pages right after opening a graph now stays in its original page and shows a save error if the move cannot be saved, instead of appearing to move successfully (internal: REG-L2-14-TRANSFER-NO-HOST).

## [0.9.0-beta.12] - 2026-11-13

### Added

- Diagnostics: when a block's editor does not have the caret one frame after Tine asked it to edit (for example after Enter), the diagnostic report now records a content-free `editor.focus-missed` event (whether the window had focus, whether an edit guard held the request, whether the editor was mounted, and the focused element's kind; no note text, titles or paths), at most once every five minutes, so a report can tell the possible causes apart (GH #939).

### Fixed

- Copying a collapsed block, or a block shown as a sheet (table, board or grid), with Ctrl/Cmd+C on a block selection or Copy blocks in the block menu puts the children it hides on the clipboard, nested folds included; before, with the default "Copy a parent block's sub-blocks" off, the copied text silently left them out. An expanded parent selected alone still copies alone; with the setting on, copies remain whole subtrees as in Logseq (GH #943).
- Org pages: Linked References now mark a link inside emphasis (`*[[page]]*`) or inside a `#[[…]]` tag where it stands, also inside quote and other `#+BEGIN_…` blocks, instead of missing it or marking the start of the block (internal: REG-LSDOC-0511-ORG-LINK-SPANS).
- An empty task (a bare `TODO` or `DONE` with no text) stays a task when Tine gives it a block id, folds it or schedules it, in Org and Markdown pages; before, the saved file was read back as the plain word. A bare task Logseq saved with an id drawer now opens as a task too (internal: REG-BARE-TASK-HIDDEN-ROWS).
- Going back after zooming into a block preserves the reading position when a session save runs while the page or Journals feed is loading, and shows the block you were reading even when the long page lays out differently on return, for example after a window resize (internal: UI-ZOOM-BACK-SCROLL).

## [0.9.0-beta.11] - 2026-11-12

### Fixed

- An Org page saved with Windows (CRLF) line endings that contains an empty headline (`*`) is editable again instead of opening read-only, and lines typed or blocks added on a CRLF Org page now get CRLF like the rest of the file (internal: REG-ORG-CRLF-EMPTY-HEADLINE).
- Bullet threading keeps ordinary guides on unrelated branches in Active ancestry only mode, and stops straight guides from extending beneath the final elbow in All nested outlines (GH #129, bullet-threading #2).
- Git: a graph whose `.git` is a file pointing to a separate git folder, as Logseq's own version control sets it up, can now be committed and synced; Tine no longer says the graph is not inside its repository's work tree, and adds its `.gitignore` lines there as in any other graph. The layout is left as it is (GH #872).
- A completed case-only page rename stays visible during the storage handoff, so opening or deleting it immediately afterwards no longer reports that the page is missing (internal: REG-RENAME-READ-AFTER-WRITE).
- Find in a long Journals feed counts loaded matches once as days retire and reload; the total agrees with the loaded days and the omitted-day hint (internal: UI-L10-03-FIND-RETIRED-DAYS).
- With a default journal template, today's journal again shows as a journal day, and clicking its title opens it instead of reporting that the page is no longer available at that path. A tab or link that remembered the wrong kind of page for a file now opens that file (GH #863).
- Opening a journal or page now checks for a sync delivery its watcher missed before answering from held content. Journals delivered under another accepted filename are found without creating a duplicate day; unreadable files show their read error and recover when readable again (GH #863).
- Bullet threading connectors remain continuous where parent rows meet child elbows at fractional display scaling (GH #129, bullet-threading #2).
- CLI writes trim author names and refuse an empty `--author`; blank `TINE_AUTHOR` uses the default `agent` instead of creating an empty author property (GH #930).

## [0.9.0-beta.10] - 2026-11-10

### Changed

- Diagnostic reports identify the read source and identity mismatch flags when a physical page route or its recovery probe is refused, without recording page names or paths (GH #863).
- iOS: Tine is on the App Store, and Betas come through the separate Tine Beta app, with its own [TestFlight link](https://testflight.apple.com/join/f2HQgJGn); the old TestFlight link is retired (GH #890).

### Fixed

- Merging or deleting a block no longer replaces a long page with an error and loses the editor after earlier structural edits (GH #745).
- In a query's results, a page whose properties row is listed beside one of its ordinary blocks no longer swaps that whole group for static copies while you edit: the first click on the block opens its editor, and the editor keeps its caret and text through your own typing and save, and through Enter, Tab or another structural edit on any page. Reloading the page from disk still shows the static copy until the query reruns. Before, the click could open no editor, and once it did the first keystroke closed it and dropped the rest of what you typed (internal: UI-HCP6JS-QUERY-GROUP-LIVE-WHILE-EDITING).
- On a touch screen, holding a sidebar **Favorites** row still opens its menu again, the same one a right-click opens (so **Open in new tab** is back within reach); holding a nested **Open tabs** row opens its **Move out of group** menu. Holding and then dragging still picks the row up to reorder it (the menu closes as you drag), a finger that moves first still scrolls, and a tap still opens it (GH #921).
- Shift-clicking another block while editing selects the whole block range and leaves the editor, including on journal pages and in the sidebar (GH #924).
- On Android the diagnostics folder is now locked while Tine runs, so a second Tine process can no longer overwrite the previous run's crash evidence (internal: REG-AUDIT1109-FLIGHT-LOCK-ANDROID).
- If the page host fails with an internal error while publishing a save, the graph's other writes continue, its open pages go back to file watching, and closing the graph no longer crashes Tine (internal: REG-AUDIT1109-DRIVER-PANIC-WRITER).
- After such a page host failure, closing its window now finishes closing the graph: Tine can quit, the command line can use the graph again, and reopening it starts a working page host that recovers any crash-recovery copies (REG-AUDIT1109-RETIRE-ENDED-HOST).
- Sheet formulas use your own calendar day and clock: `today()`, `now()` and `.relative()` were a day off in the hours between your local midnight and UTC midnight (yesterday just after midnight in Prague, tomorrow from late afternoon in Los Angeles), so a row due today was not due today and `now()` showed the UTC time. Live sheets, boards, filters and the published export agree (internal: REG-FORMULA-LOCAL-DATE).
- Context-menu rows use a consistent font size and family, including the page menu's **Copy as** submenu (GH #916).
- Long inline and display equations remain readable in narrow panes: they wrap where KaTeX permits and otherwise scroll within the formula (GH #915).
- Query sections beneath today's journal keep the table or board, columns, sort and aggregates chosen on the Journal sections page (GH #914).
- Changing code wrapping keeps the visible reading row in place when code cards above it grow or shrink, in main, split and sidebar panes (GH #453).
- Clicking or tapping a command palette or Search row keeps the focused split pane and runs the chosen row; slash and page-reference suggestions also keep their editor's pane focused (internal: UI-PALETTE-POINTER-ACTIVATION, UI-EDITOR-COMPLETION-POINTER-PANE).
- Frozen Search selections detect externally moved results instead of silently copying their refreshed source positions (internal: UI-GH907-SEARCH-POSITION; GH #907).

## [0.9.0-beta.9] - 2026-11-08

### Fixed

- Open pages stay visible during CLI writes, retaining unchanged blocks, scroll position and the editor selection when an external edit updates the page (GH #911).
- Folding blocks inside a page embed saves the source fold state, keeping other views in step and newly inserted blocks visible (GH #868).
- Conflict review no longer suggests removing a block that both versions still contain when one device moved it and the other edited a neighbour; applying the suggestions, or choosing either whole version of its parent, lost that block (GH #901).
- **Apply all suggested** no longer resets your choices on rows Tine has no suggestion for; **Keep both everywhere** shows the active choice on blocks only one side has; a review that knows the common version no longer says none is known (GH #901).
- Journal days and split panes use the same width rule for margin comments as single pages; comment and reply editors hide every `tine.*` property on all platforms while preserving its bytes on save (GH #891).
- Editing an authored block keeps its author mark visible while hiding and preserving `tine.author::`; the chip menu offers Remove author. Author metadata no longer appears inside blockquotes (GH #894, GH #895).
- Margin comments anchor repeated passages using enough context to identify the selected occurrence, including the last word of a block. Tied matches are shown as ambiguous; missing quotes remain visible. Wide margin cards follow passage order and keep the focused thread beside its passage (GH #891).
- On touch screens, Comment is available when selecting rendered text, before entering edit mode (GH #891).
- Body editing skips whole margin-comment threads: Backspace, Delete, Enter, arrows, indentation, drag and paste preserve comments and their replies (GH #891, GH #110).
- iOS Betas install as the separate amber Tine Beta app, with their own settings, graph folders and share inbox, alongside the App Store app (GH #890).
- A sync copy identical to its page no longer sticks as a conflict that says there is nothing to decide: identical copies go to Tine's trash on their own, including the second of two identical copies after the first is resolved, and a copy that only looks identical offers Discard copy (GH #875).
- Renaming a page keeps its file in its current subfolder, including Org files and namespace children (GH #904).
- An externally moved page no longer stays hidden behind a stale path: late page-index updates drop absent files, and an incomplete launch checkpoint rebuilds from disk (GH #905).
- Page embeds keep the source outline's order after structural edits, and preserve folded branches while the source page is loading (GH #868).
- On Android, opening the keyboard leaves about three body lines below the caret so children of short blocks stay visible, while keeping the edited line below pinned parents (GH #783).
- Deleting or merging a horizontal-rule bullet no longer lets its retiring editor replace the page with an error (GH #906).
- Search tabs keep their result rows and scroll position usable while the graph is being written through the CLI; unrelated edits skip the search refresh and matching edits update without replacing unchanged rows (GH #907).
- A journal title or other physical page route refused during a temporary sync gap now retries automatically when its file returns, without requiring a graph switch (GH #863).
- `tine` commands run from the folder that contains a graph (for example your home folder, with the graph in `~/logseq`) no longer treat that folder as the graph, which listed Logseq backup copies as pages and journals as plain pages; they now look for the graph's `logseq/config.edn` (GH #908).
- A wide table in a nested block no longer has the outline guide lines of its parent blocks drawn through its header and rows on narrow windows, split panes and the sidebar (GH #909).

### Changed

- The first-comment name question asks “How should your comments be signed?” without mentioning git or GitHub; when it appears and how the name is saved are unchanged (internal: UI-COMMENT-NAME-WORDING).
- Comment threads read at one level in file order, including hand-nested replies; new replies attach directly to the thread root. Existing nesting stays unchanged on disk. Comment badges count threads, and the visibility command and setting are named Show/Hide comments (GH #110, GH #891).

## [0.9.0-beta.8] - 2026-11-06

### Fixed

- Quick Capture uses the graph's preferred TODO/DOING or LATER/NOW task workflow, including Settings changes without restarting (GH #884).
- Linked References no longer redraws every group, or re-checks every property link's page icon, each time a source page loads (GH #886).
- Linked References no longer rebuilds every page-properties row when a source page is loaded again, which more than doubled memory on pages with many references (GH #886).
- Opening Quick Capture before the main window no longer shows a block reference count error (internal: UI-COLD-CAPTURE-REFCOUNTS).
- Author tags stay aligned when a block has a references button beside its tag (GH #883).
- Loading source pages after a jump in Linked References keeps unchanged groups and breadcrumbs still (follow-up of GH #849).
- Standalone code blocks expose their Markdown fences when entered from a neighboring block. The language and text before or after the code can be edited; Escape or moving out of code editing also reveals the source (GH #879).
- `tine delete` refuses before removing a block with incoming references unless confirmed with `--yes` (or `--force`). Every successful reply includes the removed block and its children for recovery, with an explicit notice if the text exceeds 65,536 bytes (GH #844).
- The `((` block picker no longer offers the block you are editing or a block that contains it; picking one made the block reference itself, as Logseq does not allow (internal: UI-PICKER-OFFERS-SELF).
- On macOS, Cmd+Shift+V pastes plain text without depending on a native paste event (#857).
- References to PDF rectangle highlights show the selected image region, including in embeds and highlight notes, instead of blank content (GH #869).

## [0.9.0-beta.7] - 2026-11-05

### Fixed

- Enter after a completed standalone `$$…$$` formula followed by text now creates the next block (#862).
- Escape in a Markdown or Org source block's code editor now reveals editable raw text, including the source delimiters; a second Escape leaves editing (#865).
- Clicking a virtual journal's title opens the file created since the feed was read, including a file created externally under a different accepted date filename while editing delays the feed refresh. Before, the title could target the proposed filename and report that the physical page was no longer available (GH #863).
- The "changed on disk while you were editing" banner clears automatically when a conflicted draft becomes exactly identical to the disk version, including after a later sync delivery. Differing versions keep the unsaved edits and conflict review (GH #875).
- Ctrl+F highlights matching text in table and grid cells and brings the active cell into view (#876).
- Author indicators on embed blocks preserve the embedded bullets' alignment (#873).
- Merging two pages (or renaming a page onto another) keeps every alias of both pages. Before, an `aliases::` line on both pages (Org: `#+ALIASES:`), or aliases written in a page's first bullet instead of above it, ended up as an ordinary block, so links to those aliases no longer opened the merged page. Nothing was deleted; the alias lines were moved into the page body (REG-CM-MERGE-LOSES-ALIASES).
- `tine` command line: a write (`add`, `edit`, `prop`, `move`, `delete`, `ref`, `embed`) to a page name that two files claim, for example after a sync conflict, a case twin (`Foo.md` and `foo.md`) or a `title::` that repeats another page's name, is refused and names both files. Before, it went silently to one of them and the other was never mentioned. Reading the page still shows the file that owns the name; `page rename` and `page delete` already refused (REG-CLI-DUPNAME-WRITE-ONE-TWIN).

## [0.9.0-beta.6] - 2026-11-03

### Changed

- Every property Tine gives its own meaning is now named `tine.<name>`, so your own properties with the same name stay yours (Discussion #825). A child bullet with your own `quote::` no longer turns into a margin comment, and an `author::` in your book notes stays a property row instead of becoming an author chip. Margin comments now write `tine.quote::`, `tine.quote-prefix::`, `tine.quote-suffix::` and `tine.author::`; the command line's `tine add` / `tine edit --author` write `tine.author::`; folder exports record their folder as `tine.export::`; and the Favorites, Today's sections and Exports pages are marked `tine.favorites::`, `tine.journal-sections::` and `tine.exports::`. Pages marked with the older `tine/favorites::`, `tine/journal-sections::` or `tine/exports::` keep working. **If you made comments or folder exports in a 0.9 Beta**, rename their properties with find/replace: on comment blocks and their replies `quote::` → `tine.quote::`, `quote-prefix::` → `tine.quote-prefix::`, `quote-suffix::` → `tine.quote-suffix::` and `author::` → `tine.author::`; on folder-export query blocks `export::` → `tine.export::` (in Org files the same keys appear as `:quote:`, `:author:`, `:export:` …). Leave `author::` on your other blocks alone (UI-PROPNAMES-USER-QUOTE, UI-PROPNAMES-USER-AUTHOR, REG-PROPNAMES-CLI-AUTHOR, REG-PROPNAMES-STABLE-MARKERS).

### Fixed

- Macros in `config.edn` named with keywords, as Logseq writes them (`:macros {:bar "..."}`), now work like `"bar"` names. Before, `{{bar 5}}` stayed raw text, and every macro listed after the first keyword name was ignored as well (GH #854, REG-GH854-CONFIG-MACRO-KEYWORD-NAMES).
- A journal section shown under today's journal now sorts and groups by the View settings saved on its block on the sections page (GH #855, UI-GH855-SECTIONS-FEED-VIEW-PROPERTIES).
- **Review** on the "changed on disk while you were editing" banner now shows the page's review of your edits against the disk version, also when the page is already open and scrolled down. Before, it did nothing there (GH #858, UI-GH858-CONFLICT-REVIEW-SHOWS-RESOLVER).
- On Windows, images no longer look washed out next to other image viewers: Tine's windows now draw colours in sRGB (GH #804, REG-GH804-WINDOWS-WEBVIEW-SRGB).
- The left sidebar's "All pages" heading is the same size as the other section headings (GH #704, UI-GH704-SIDEBAR-HEADINGS-ONE-SIZE).
- Typing a page link in Quick Capture no longer shows the red error "Couldn't refresh the page list. The last loaded list is kept." in the capture window. Nothing was lost: the capture window asked for a list of pages it is not given, and page completion there never needed it (UI-CAPTURE-NO-PAGE-INVENTORY).

## [0.9.0-beta.5] - 2026-11-02

### Changed

- The first margin comment or reply you write in a graph that is under git, when you have not set **Your name**, now asks for a name once, so comments you share show who wrote them instead of reading "you" to everyone. The name is a Tine setting on this device, used in all graphs. Skipping is remembered for all graphs and is not asked again; the comment is written either way, and the setting stays under Settings > Editor (#841).

### Fixed

- The gear on a query block now closes the query editor when you click it again; the second click used to leave it open (#850).
- Editing a block shown under a query result, such as a child you expanded, no longer re-runs the query while you are still typing there: the results stay as they are until you leave the block, as they already did for the result block itself. Expanded and collapsed result rows keep their state through the rerun (#851).
- A page no longer goes missing from page links, quick switch and All Pages after you close it or Tine finishes saving it while another lookup was running. Until the next edit, a link to it could open a new empty page and a new file could take its name (REG-NAME-LOOKUP-DURING-RELEASE-KEEPS-PAGE).
- A page with many linked references no longer keeps moving while you do nothing. With more than 80 source pages loaded, references kept reloading one another, so their text changed form and the scrollbar crept (#849).
- Coming back to a tab or going back in history now returns to the row you were reading in Linked References, even when the references load slowly, instead of the top, the end of the scrollbar or a nearby reference (#848).
- A block's reference count and margin comment count badges are now the same size and on the same line (#843).
- Beta AppImages now ask GitHub's latest prerelease for updates through `appimageupdatetool`, as stable does with its latest release, instead of a file on tine.page. Whoever controls tine.page's hosting can no longer point that tool at other code. Tine's in-app updater was not affected: it checks signatures.
- `tine add`, `edit`, `prop`, `move`, `delete` and the other write commands running at the same time on one page now all land, in some order, instead of most failing with "the page kept changing" (exit 6) when no `--rev` or handle had gone out of date. Commands take turns; `--rev` and block handles still refuse a page that moved, and text from the app, an editor or Syncthing is still never overwritten (#842).
- On Android and iOS, switching to another app commits pending edits immediately and, with **Commit and sync automatically**, pushes them, even inside the commit interval. Switching apps without edits adds no commit; the timed cadence is unchanged (D-20261101-GB).
- A Search tab that is still searching now says "Searching…" instead of "Pages 0 / Blocks 0 / No matching pages"; a finished empty search still says no results (#838).
- A missing image's placeholder shows its full alt text on the block's text line instead of a clipped sliver (#836).
- Pasting an image or a copied file into Quick Capture now imports it into the capture graph's assets and inserts the link, instead of failing with "no graph loaded for window capture". Drag-and-drop onto the capture window is not supported yet (#835).
- Queries under the journal (Journal sections) no longer disappear and reappear while you type when the sections page is re-read after a full refresh; unchanged sections stay mounted with their answers (#834).
- `tine edit` keeps a block's properties, such as `status::`, `src::` and `author::`, instead of silently removing them. A property named in the new text replaces the old one, `tine prop remove` removes one, and `--author` on `edit` now sets `author::` (#840).
- Scrolling up a long page with block embeds no longer throws the page back down, which could leave it stuck in one place (#810). The earlier fix for this issue in 0.9.0-beta.2 made these jumps more frequent. Tine now prepares outline windows and block bodies before they reach the visible area of their pane and keeps the reading position when they replace a placeholder. Remounted query and reference groups also keep their measured height.
- Android: when a line you tap to edit is moved out of view while the keyboard opens, Tine now brings it back just above the keyboard toolbar, where 0.7.4 put it, instead of at the top of the screen, where the pinned parent blocks could still cover it (#783). With an interface zoom other than 100%, a line just under the pinned parents is no longer taken as visible and left covered. Not yet confirmed on the reporter's phone.

### Added

- The comment margin can be hidden, like Wide mode and Document mode: **Toggle comment margin** in the command palette, the shortcut **t** then **m** (rebindable under Settings → Keyboard shortcuts), or **Comment margin** in Settings → Appearance. Hidden, no comment is drawn anywhere (no margin column, no inline cards, no marked words, no counts) and the arrow keys skip them; the comments stay in the file and nothing is written. The choice is kept on this device. Writing a comment, or opening a link or search result that leads to one, shows the margin again (#845).

## [0.9.0-beta.4] - 2026-11-01

### Fixed

- Updated TLS certificate verification dependencies for the emSign distrust advisories (#828).
- Pressing Enter after Ctrl+Enter cycles a task to DOING keeps its clock drawer on the original task, including when splitting the title (#829; covered by the earlier #741 drawer fix).
- Security: patched an out-of-bounds write in the PDF image decoder that a crafted JPEG 2000 image in a PDF could trigger (#827).
- The build instructions now say where to get the Emscripten SDK and how the build finds it, and the missing-SDK error points to them (#830).
- YouTube timestamps written as `9:03` or `1:02:03` now show and seek to the full time, instead of treating only the first number as seconds. Invalid timestamp arguments are hidden.
- Linux desktop launcher updates now check the launcher's channel identity as well as its managed flag, preserving entries with another channel's identity (#814).
- Shift-clicking **Journals** in the left sidebar or toolbar opens today's journal in the right sidebar and keeps the main page in place, as in Logseq. Plain clicks and **g j** still open the journal feed (#740).
- Adding a margin comment opens it beside or directly below its passage without first jumping to the end of the block's children. Every response now has the same author row above its text, separate from the quoted passage (#110).
- Expanding or collapsing a large bullet no longer reloads embeds and queries above it, which made text flash and rows jump (GH #795, UI-GH795-COLLAPSE-FLASH).
- At interface zoom above 100% on phones, the bottom navigation row stays on screen and the editing toolbar stays usable, with the keyboard open or closed; drawers and bottom sheets fit the screen too (#826).
- Expand children and Collapse children now work one level at a time on query blocks and their result rows (#792). BEGIN_QUERY also honours `:remove-block-children? false` for nested matches (#651).
- The Journal sections note in Settings → Journals wraps within the pane, keeping its Open page link visible (#808).
- Fast PDF scrolling gives page painting priority over first selectable-text builds. Text selection catches up shortly after scrolling stops; page jumps and Find still request it immediately.
- Pasting a copied web URL on macOS inserts the link instead of showing a copied-files error. Real copied files still paste as assets (#813).
- A refused or failed graph clone now removes its downloaded git metadata before checkout, so fixing the remote or signing in and retrying does not leave a hidden `.git` folder blocking the next attempt. Existing empty folders are kept; folders with unexpected contents are retained and named in the error.
- Typing `1. ` inside a code or calculator block now keeps it as literal text instead of removing the fence and turning the block into a numbered list.
- Queries with `query-table:: true` now show their results in published read-only apps. Query exports also keep the table's chosen columns and starting sort.

## [0.9.0-beta.3] - 2026-10-31

### Added

- Clone a graph from an HTTPS git URL from Welcome or the graph menu, with the same device sign-in as git sync. Tine opens the remote's default branch with its upstream set; automatic commits and sync stay off.
- Make the open graph a git repository from Settings → Graph, with Tine's ignore rules and a first commit that preserves page files. Optionally publish that commit to an empty HTTPS remote using the existing sign-in. Git stays optional, and automatic commits and sync stay off.

### Changed

- Block embeds are back to one bullet, as in 0.8 (#417, #748). In 0.9.0-beta.1 a block embed showed two bullets, one for the block holding `{{embed ((…))}}` and one for the embedded block. Now the embedded block's bullet sits where the embed does, and dragging it, **Tab**/**Shift+Tab**, **Move block up/down**, selecting it and its menu act on the block holding the embed on that page; its text and children are still the source's. Moving it up or down therefore no longer moves the source block on its own page or shows the "moved in" notice (GH #641); page embeds, Linked References and query results keep that behaviour. Folding the embedded block is still remembered per page; folding a block further inside the embed now folds that source block on its own page and in every embed of it, as in Logseq. A block with its own text besides the embed keeps its own bullet.
- Margin comments by someone else (an `author::` other than your name in **Settings → Editor → Your name**) now sit on a background of their own, one colour per author matching their name chip, so a reply is no longer mistaken for part of the comment above it (UI-MARGIN-AUTHOR-TINT). The comment column also grows wider when the window has room beside the page, up to about half again its width (UI-MARGIN-WIDTH).
- Microsoft Store package: needs Windows 11, and only Tine's own three data folders (`%APPDATA%\page.tine.Tine`, `%LOCALAPPDATA%\page.tine.Tine`, `%LOCALAPPDATA%\tine-owners`) are shared with other installs and kept after uninstall; all other app data stays private to the Store package. Windows 10 users install from GitHub.

### Fixed

- Where the comment column is not shown (narrow windows, journals, the sidebar, references), a block's comments now appear directly under the block, before its other children, instead of after its whole subtree (#110, UI-MARGIN-INLINE-UNDER-BLOCK). The file keeps them where they were written. A comment in the column also stays beside its passage while the commented block is edited (UI-MARGIN-POS-EDIT-JUMP).
- Block embeds in published read-only apps now show their source block's children and grandchildren. Collapsed sources can be expanded while viewing the export.
- A block that fails to render now shows its raw text in place, so it can be edited while the rest of the page stays usable; opening another page also clears a page-level render failure (#741).
- Typing DONE over a bare DOING task with a LOGBOOK now closes its clock. Marker commands also recognize the bare task before its hidden history, keeping one marker and the existing clocks (#741).
- On Linux, middle-clicking a link while editing another block now only opens the link. The middle-click selection was also pasted at the caret of the block being edited.
- A block inside a grid cell now looks and works as it does on a page (#782). Task markers with their checkbox, priorities, SCHEDULED and DEADLINE chips and properties show in the cell and in every block nested under it, however deep; ticking a checkbox in a cell saves the new marker. Nested blocks have the page's bullet and indent one fixed step per level instead of a step that grew with each level, so deep outlines no longer run off the cell. A sub-grid inside a cell is unchanged.
- The Table view of a query (and of a block's children) draws each block as the page does (#551). A Markdown list, quote, code block or table inside a result used to appear as source text (`* apples * pears`); it is now rendered.
- Linux: the carry buttons and the star, share and page-actions icons on a journal title should no longer flicker (back at full opacity for a moment after fading out) when the pointer leaves the title row. It showed only with GPU rendering (`TINE_GPU=0` avoided it); the fade is kept.
- On Android, saving a page that already exists on shared storage no longer stays unconfirmed ("Couldn't save … yet; Tine keeps trying") on devices whose storage refreshes a file's times when it is read (#811).
- On Android shared storage, a page saved again now gets a new modification time each time, so Syncthing and other sync apps notice edits that keep the file the same size (before, the page kept its first version's time on devices with the newer storage mode). The diagnostics report counts each time-reset that failed (#811).
- When a page save stays unconfirmed ("Couldn't save … yet; Tine keeps trying"), the message now names the check that failed when it is Tine's own check of the saved file after the folder was synced (no file there, or a file that changed), and the diagnostics report counts each kind (#811). Saving itself is unchanged; this is so that a report can show why the save could not be confirmed.

## [0.9.0-beta.2] - 2026-10-30

### Fixed

- Scrolling a long page with an expanded block embed no longer makes the page jump (#810). Scrolling back up past an embed made everything below it jump up by the height of the embed's rows, and jump back when the embed's rows appeared; the embed now keeps the height it had when it scrolled out of view.
- A page with both unsaved edits that could not be saved (it changed on disk) and a sync conflict copy can be resolved again (#800). Its "Two versions of this page arrived" panel used to hide the review of the unsaved edits, and its Apply only said "Resolve this page’s save conflict first". The page now shows the review of the unsaved edits first, noting that the copy comes next, and then the copy's comparison; every version is kept until it is applied. Resolving the unsaved edits also no longer makes the page fail to display ("This page could not be displayed") or show the file as it was before the review, and keeping both versions of a block no longer shows one of the two twice in place of the other (whose next save could have lost it).
- On Android shared storage, renaming a page by capitalization alone now works, on the phone and in a git pull: Tine moves it through a temporary name and finishes the rename at the next open if it is stopped in between. Before, such a pull stopped git sync ("pull incomplete") and such a rename was refused (GS1).
- Choosing a whole side in conflict review now includes its page properties, avoiding an unexplained `io:InvalidInput` failure. A sync copy removed since review leaves the page unchanged and clears the stale conflict; other resolution failures explain what needs attention (CONFLICT-INVALIDINPUT).
- Android: tapping a line of a block taller than the space above the keyboard no longer scrolls that line above the top of the screen when the keyboard opens, and after the keyboard resizes the view the edited line is brought back on screen if anything has moved it off (#783). The jump reported with headings between tall photos and videos could not be reproduced on an emulator, so this is not yet confirmed as the whole fix.
- Fast scrolling through a PDF no longer leaves pages blank for up to a second behind the scroll, a regression in 0.9.0-beta.1 from the pdf.js 5 upgrade. pdf.js 5 gave every glyph of the hidden selectable-text layer its own transformed layer, which the webview repainted on every scroll frame; glyphs that need no stretching or rotation are now drawn untransformed again, as with pdf.js 4, with text selection unchanged (PDF5-SCROLL).
- The Journals feed opens even when today's journal cannot be created from the default journal template (#811). The feed used to fail as a whole ("Could not load journal feed"), as on Android in 0.9.0-beta.1; now an error says the template was not added and the journals are shown without it.
- PDF pages are now set off by a thin edge line instead of a soft drop shadow. On HiDPI screens without GPU compositing the shadow was re-blurred on every scrolled frame, making scrolling sluggish and leaving pages blank for a second or two during fast scrolling (PDF9-5).

## [0.9.0-beta.1] - 2026-10-29

The first Tine 0.9 Beta. Git sync on phones and computers, with sign-in and automatic commits; "Changed since you last looked", which marks what other people or tools committed to a page, with buttons to step through each change; pages shared as encrypted links that open in the browser; margin comments with replies; a command line that can write, now also on Windows, for scripts and AI agents; tabs organized in the sidebar; theme fonts; the PDF viewer on pdf.js 5; and the 0.9 storage checks described below. It includes every fix in stable 0.8.2.

**Storage checks in 0.9.** Tine 0.9 tests its page-saving code against a published storage model. It also checks a list of file-changing code paths and fault-tests selected cases where folders disappear or move, other programs change files, or drafts must be recovered. Directory behaviour is tested against the model, never proven, and full step-by-step model coverage does not extend to every write path. These checks have passed recorded Linux, Windows and macOS runs, each on the platforms the ledger names for it; Beta testers check Android and iOS devices, cloud-synced folders (such as OneDrive or iCloud Drive placeholders) and other network mounts from this release on. For each storage assumption covered here, the ledger names a code check and completed fault tests, and states the remaining race and filesystem limits. The [assumptions and limits page](https://github.com/martinkoutecky/tine/blob/v0.9.0-beta.1/docs/storage-model/ASSUMPTIONS.md) records the tested cases and exclusions.

Outside the model: torn reads while another program writes; other programs' in-place writes; correctness of the reference index; Markdown/Org serialization. Named limits:

- If the single-writer lock fails, the graph stays editable and Tine shows a persistent indicator.
- On Android shared storage, a pulled rename that changes only letter case stops git sync ("pull incomplete") until the rename is undone upstream.
- Settings offers to remove an empty git `index.lock` that has not changed for 10 minutes while Tine runs no git operation. Its age cannot prove the program that took it has exited: one that is frozen or suspended, or a clock that is off, looks the same.
- On Windows, creating and removing the drafts folder, and the fallback rename, are not proven to survive power loss (Windows has no documented folder flush; Tine flushes the app-data folder on a best-effort basis).
- Desktop checks cover local disks (ext4, NTFS, APFS) and a few Windows network-share (UNC) cases.
- If a file a pull changed is edited back to exactly its old text and Tine then crashes or switches graphs before the pull finishes, the resumed pull writes the pulled version again; the old text stays in git history.
- Developer export and test helpers are not containment-guarded; native check-to-call races and weak file identities remain.

### Added

- **Hidden Logseq metadata** (internal card PVTI_lAHOAAbLVc4BhPsyzhDCwFo): built-in and configured hidden properties stay out of the editor and rendered property lists, following Logseq's block/page rules; editing preserves the hidden lines, and Properties still lets you change or remove them.
- **Margin comments** (internal UI-MARGIN-POLISH, UI-MARGIN-R3-CARD, UI-MARGIN-R4-CARD, UI-MARGIN-R3-DRAFT, UI-MARGIN-R3-TOOLBAR): select words and click the rightmost **Comment** speech bubble in the desktop or touch toolbar. Cards and replies have **×** at the top right on their first content line, beside the author chip, without an empty action row (delete with replies, restored together by Undo). Threads offer an expanding **Reply…** draft at the bottom; abandoned empty drafts create no block or save. Blocks with their own `quote` property hide quote context and author metadata while editing and retain their saved bytes; ordinary blocks keep those properties editable. Quoted replies stay readable inside their thread.
- **Reference rows show code blocks and dates before their page loads** (UI-M19-REFERENCE-BODY): while a linked reference or block-reference row waits for its source page, it is now drawn by the same renderer as the page itself, so a code block appears as code instead of raw ``` lines, and SCHEDULED and DEADLINE dates show as on the page. Before, those rows only looked right once the source page had loaded.
- The Hierarchy title folds and expands its section with pointer or keyboard activation and remembers the page's choice for the graph session (GH #738).
- Expand or collapse bullets even in read-only exports, quick-share links and read-only pages. These viewing choices last while browsing; reloading restores the original folds without changing the graph. Static HTML exports keep the original folds too; click a folded block's arrow to open it, which works without JavaScript (UI-VIEW-FOLD, UI-VIEW-FOLD-STATIC).
- Expand or collapse the current page from Commands, or press `t o` to toggle all blocks. Bulk folding uses one page edit and Undo step (#785).
- **Remove the stale lock** (git graphs, all platforms; GS-LOCK): when Tine, or another git program, was stopped in the middle of a commit and left an empty `.git/index.lock`, every later commit used to wait until you deleted the file yourself, which on a phone takes a file manager or a git app. Once that lock has not changed for 10 minutes and Tine itself is not using git, the git notice and Settings → Graph offer **Remove the stale lock**. Tine checks the file again when you press it, removes only that file, and commits right away. It never removes a lock by itself, and never a lock on a branch.
- **Git on Android and iOS** (ADR 0078 slice 3): automatic commits, sync with **Sign in**, the line-ending repair and **Changed since you last looked** now work on phones as on a computer. Switching to another app saves and commits (at most once per interval, like every automatic commit) and, with **Commit and sync automatically**, pushes; coming back syncs at once. Tine never starts bringing in changes while in the background. On Android shared storage, a pull that renames a page by capitalization alone stops without changing anything.
- **Theme packages can set fonts and line height** (GH #760). A theme package written for theme API 0.3 can name its body, monospace and title fonts (fonts already installed on your device; no downloads or CSS) and a block line height (an even number of pixels from 20 to 48). Installed themes get a separate **Use typography** button next to Use colors and Use style, plus a **Typography** selector in Settings → Appearance to go back to Tine's own fonts; a missing first font is reported on the theme's row and the fallback fonts are used. Your `custom.css` still overrides them, and `tine-theme.mjs check` enforces the same rules.
- Git sync offers **Turn off line-ending conversion for this repository** when tracked bytes already match their index blobs. It changes only local `core.autocrlf`, leaves graph files untouched, and otherwise links to safe commit-and-checkout steps in the Guide.
- **Package-manager builds turn the updater off** (tine#187). A distribution package built with the compile-time variable `TINE_PACKAGED_BY=<name>` (for example `Nixpkgs`) never checks for updates, shows no update notification and offers no installer; Settings → About says the copy is packaged by that name and to update it there. Unset or empty keeps today's behaviour. See the README section "Packaging Tine for a distribution".
- Tine Beta has its own amber icon.
- **Changed since you last looked** (git graphs, all platforms): a margin bar marks blocks other people or tools committed since you last left a page, a removed block leaves a marker that unfolds its text, and the page header counts the changes. Leaving the page marks it seen; **Mark page seen** is in the page actions menu and command palette; **Mark whole graph seen** is in the command palette and Settings → Graph; **Forget seen state** is in Settings → Graph. Your own commits never count, uncommitted edits are invisible, and the record stays on this device (ADR 0079). The notice stays at the top while you scroll, keeping Mark page seen reachable (UI-SEEN-STICKY). **Previous change** and **Next change** in that notice step through the changed blocks and removed-block markers in page order, wrapping at the ends ("3 of 12"); each is highlighted and a folded parent opens on the way, without editing the file or entering edit mode. The same two steps are in the command palette, with no key assigned (UI-SEEN-STEPS, discussion 645).
- Desktop: **Open in default app** beside the graph and global CSS editors in Settings, with matching command-palette actions. External global CSS edits now apply live across graph windows (GH #778).
- Tags and page references expose Logseq-compatible `data-ref` names so custom CSS can style individual tags and links, including static exports (GH #773).
- Windows: graph read/write commands and git runs now use a private named pipe to the app or `tine serve`, including automatic startup, app handover and `serve --stop`. Commands wait for a busy pipe, owner locks live in `%LOCALAPPDATA%\tine-owners` outside the install folder, and a stalled reply times out without retrying a write the owner already admitted (REG-CLI-WINDOWS, REG-CLI-WINDOWS-R3, REG-CLI-WINDOWS-R4).
- Guide: a new **Share pages** page covers the Share dialog, folder exports, quick-share links, Re-share, Update all, Delete and Settings → Sharing. The tips page explains margin comments more fully (every way to start one, how replies and authors are stored), and the git autocommit section describes its status lines and the messages for a folder without git or a phone.
- Command line: `page create`, `page rename` with reference rewriting, and confirmed `page delete` through the app's page operations; `ref` and `embed` print reusable syntax after ensuring a durable block id. Page deletion reports broken references.
- **Re-export** reviews a saved folder export in Replace mode. **Update all** on the Exports page reviews folder exports and quick shares together before confirmation, then updates them in order and shows each outcome, including skipped definitions and failures.
- **All graphs** (GH #758): press **g Shift+G** or run **All graphs** from the command palette, then use the arrow keys and Enter to switch graphs. Graph actions, including opening a new window on desktop, are available from the keyboard.
- **YouTube timestamp shortcut** (GH #757): **Ctrl/Cmd+Shift+Y** inserts the current playback time into the block you are editing. Click the timestamp to jump the video there, just as with the slash command.
- **Open another view** of a PDF (⋯ menu, desktop) shows two parts of it side by side, each with its own page and zoom. Views of the same PDF now share their highlights: one made, recolored or removed in either view appears in the other at once, including views opened by splitting a pane, a new window or a restored session, which before kept separate copies.
- **The Linked/Unlinked References count says what it counts** (GH #755): hovering the number shows "N blocks on M pages". The number still counts referencing blocks, as in Logseq, and follows the active filter.
- **Automatic git commits** (queue cards hBpCy4/hBpb2k, ADR 0078 slice 1): a graph in a git repository can commit its changes automatically (Settings → Graph → Commit changes to git; off by default). Tine commits after a minute without edits, at most once per interval, on quit, and around renames, merges, deletes and backup restores; it pushes and pulls only with a sync option (next entry).
- **Git sync** (ADR 0078 slice 2): two more options, **Commit and sync on demand** (a **Sync now** button) and **Commit and sync automatically** (after each commit and once per interval), fetch the branch's upstream, bring the graph up to its newer commits without overwriting unsaved or outside edits, and push this device's commits. Tine never merges, rebases or force-pushes. Settings → Graph → Git shows the remote, the last sync and each problem in plain words with a way to fix it (copy the git command, open the folder, sign in again); a problem that persists also shows above the page. When both sides have new commits Tine stops and changes nothing; you merge in git. HTTPS remotes take a username and personal access token, kept in a private file on this device and never in the graph. Android and iOS support the same sync options.
- **A note for journal date patterns Tine does not support** (internal card g4czVA): when `:journal/file-name-format`, `:journal/page-title-format` or the older `:date-formatter` in `config.edn` uses pattern parts Tine does not interpret as Logseq does (quoted text such as `'w'`, week numbers `ww`, or other letters such as `YYYY`, `D` or `a`), today's journal shows a `config.edn` note above the configured queries naming the setting, the pattern, those parts and what Tine does with them (writes them as literal text, reads them as shorter date fields, or keeps the quote marks). Nothing is renamed or rewritten, and supported patterns, including every built-in format, behave exactly as before. See Journals, tasks, and scheduling in the Guide.
- **Alias groups under the page title** (queue card hB9Zjw, D-20261019-AL1/AL2): a page that shares aliases with others now shows its whole alias group, also when it declares no alias itself. **Also called** lists the group's names that have no page of their own; a link to one opens the page declaring it. **Related pages in this alias group** lists the other names that have their own page; a link to one opens that page. So many names for one page and several pages under linked names no longer look alike. The rows replace the **aka** chips, appear in the right sidebar too, and nothing is shown on pages without aliases. A name that is an alias of several pages now opens the same page from every place (links, search, the sidebar): the one whose file path sorts first as plain text. Before, a page in a sub-folder could sort differently in search than in links.
- **Theme hook for task toggles** (discussion #714): when you press a task's checkbox or marker word, that task's `.block-task-checkbox` and `.block-marker` carry a `just-toggled` class for about 0.7 seconds, so a theme can play a keyframe animation on your own toggle without it replaying on page load, when a row scrolls back into view, or when sync changes the task. Tine ships no animation on it. See Customize Tine's look in the Guide.
- **Replace with text / Replace with embed on a block reference** (D-20261019-QC): right-click (or long-press) an inline `((reference))` for **Replace with text**, which swaps that one reference for the referenced block's text (its `id::`, `collapsed::`, other hidden properties and logbook left out), or **Replace with embed**, which swaps it for `{{embed ((id))}}`, as in Logseq. Only the block that holds the reference changes, as one undo step; a menu left open while that block changed refuses and says so. A labelled reference `[label](((id)))` is replaced whole, label included (Logseq leaves `[label](…)` around the text, which is no longer a link).
- **Navigation buttons in the editing toolbar** (GH #598): with Settings → Appearance → **Navigation buttons at the bottom** on, the phone's editing toolbar now shows Sidebar, Search, Back and Forward at its left end while the keyboard is up, so they are reachable exactly when you are typing. They stay in place when the formatting buttons scroll. Tapping one saves the block and leaves the edit, then does what the bottom row's button does. With the setting off nothing changes. Tested in the component and app suites and headless-browser screenshots; not run on an Android device.
- Command line: an agent can keep its writes in the graph's git repository as a run. `tine run begin` prints a run id; each write with `--run ID` (or `TINE_RUN`) is committed under the agent's name after any uncommitted edits of yours are committed under your own; `tine run end` squashes the run when nothing of it is pushed or interleaved, and `tine run revert` undoes it, keeping blocks you changed since (Tine CLI v0 Spec A7).
- **Quick-share links and Settings → Sharing**: choose **Link** in the Share dialog and connect GitHub through its device sign-in. Settings lists this device's links with **Copy link**, **Check**, **Delete** and **Forget**, and **Find shares on GitHub** finds shares created on another device. The graph records the share on its query or the **Exports** page without the key. Pending uploads keep their definition across a restart; **Check** confirms them and **Remove marker** clears abandoned markers (REG-QS3-SHARE-PENDING-MARKER). Release builds offer links when the compatible generation-1 reader is attested. Encrypted quick-share links open in the generation-1 browser reader on tine.page, with private navigation, readable errors and media loaded only when the reader follows a link. Re-share from a query or the Exports page to update the same link after reviewing added and removed pages; Delete remains available with confirmation (it also removes the definition the share added to the Exports page, and says the link stops working within about 5 minutes), and devices without the key offer a new link.
- **Tabs in the sidebar** (GH #704): when two or more tabs are open, the left sidebar lists them under **Open tabs**, at every window width and on every device. The active tab is highlighted; click a row to switch, use its ✕ (always visible on touch screens) or middle-click to close. The top bar's tab strip now shows whenever the window is 640 px wide or more, on any platform; below that the sidebar list is the way to switch tabs.
- **Organize tabs in the sidebar** (GH #704): drag a row in the sidebar **Open tabs** list up or down to reorder your tabs (the top strip and the tab overview follow), drag it right, under another tab, to nest it there, and drag it left to move it back out; on a touch screen, hold a row still, then drag. A tab with nested tabs gets a triangle that collapses its group in the sidebar list only, and a nested row's right-click menu has **Move out of group**. Closing a tab never closes the tabs nested under it: they move up one level. Pinned tabs stay first and never nest. The arrangement is kept with each workspace's tabs and comes back after a restart; it lives in the device-local session (a few bytes per nested tab), never in your graph, and an older Tine reading it simply shows the tabs flat. Nothing nests unless you nest it.
- **Reorder Favorites by touch** (D-20261019-FT1): on a phone or tablet, hold a row in the sidebar **Favorites** list still for a moment to pick it up, then drag to reorder or nest it, as in the Tabs list. A finger that moves first scrolls the list, and a tap still opens the favorite. The hold takes the place of the long-press page menu on a favorite row; mouse behaviour is unchanged.
- **Blocks that mention an upcoming day**: the query text `{{tine-query any(direct_refs, day > today)}}` lists every block that links or tags a journal day after today, whether or not that day has a journal file. It combines with other conditions (`task = 'TODO' and any(direct_refs, day between today and '+7d')`) and reads only each page's reference list, so pages that mention no such day are skipped. This is the condition Tine already used for Logseq's older NEXT query, now also writable as text.
- **Edit button on query blocks**: a pencil beside the details menu opens the inline query editor. It shows on hover and focus, and is always visible, finger-sized, on touch screens. In the editor, **Done** sits at the bottom right, and the query-text pane ends with **Save query text** with **Cancel** (unsaved text) or **Done** just left of it (GH #619).
- Local static PNG/JPG page icons up to 1 MiB from the graph's `assets/` folder: use an image link in `tine.icon::` (Logseq prints an `icon::` value as raw text, so an image link there looks like markup in Logseq; `icon::` still works as the fallback when a page has no `tine.icon::`, and `tine.icon::` wins when both exist); titles, references and lists share the emoji-sized box and follow file replacement, with no downloads or copied/resized files (GH #346).
- **Toggle code block wrap**: a bindable command switches the device-wide code wrapping preference and keeps your reading position in main, split and sidebar panes (GH #453).
- **Share dialog**: a share icon in the top bar, beside a page title, in a page's menus and on every query block opens **Share**. Choose **This page** or a query built with the query builder, review the pages that will be shared (and the ones left out: `public:: false` pages and the Exports page), optionally include the query text, and export to a folder. The export is saved as a definition (a query block with `export:: <folder>`) on an **Exports** page that Tine creates on first use, or on the query block you started from, so it can be repeated. Choose **Link** for an encrypted quick share through GitHub; **This page and its neighbours** is shown as coming next.
- **Export definitions follow page renames**: a query block carrying `export::` or `tine.share::` that selects a page with `{{tine-query @page and name = 'Project'}}` keeps selecting it after the page is renamed (namespace pages included), so a new page with the old name is never exported in its place. The selector also exports a page with no blocks. Other query blocks keep Logseq's rename behaviour (`docs/contracts/export-definitions.md`).
- **Queries can follow links between pages** (Tine query text only): `any(links, …)` and `any(linked_by, …)` find pages that link to, or are linked from, pages matching a condition, exactly as the Linked References panel counts links; `near(name = 'Project', 2)` finds a page's neighbourhood within N link steps, forwards (`'out'`), backwards (`'in'`) or both (the default: N steps forward plus N steps backward, each path keeping its direction, so not every page within N steps in any direction). A fourth argument to `near` is reserved and is an error, and no Tine query function accepts SQL modifiers such as `FILTER (WHERE …)` or `OVER (…)` (they used to be silently ignored). Logseq's `{{query}}` is unchanged (D-20261018-T1, `docs/contracts/tql-links-near.md`).
- A query stops early when its graph is switched or its window closes, instead of finishing against a graph nobody shows (`docs/contracts/tql-links-near.md`, Cancellation).
- **The command line can write**: `tine add`, `tine edit`, `tine prop set|remove`, `tine move` and `tine delete` change blocks through the graph's owner and the same guarded save the app uses, for scripts and AI agents working beside you. Blocks are named by the handle a read prints (`Page/2.1~k7f2ab`) or by `id::`; a block that changed since the read is refused as `stale`, never guessed. Every block `tine add` creates carries `author::`. With the app open, your typed text is saved first and the window shows the change at once. `--json` replies and exit codes are in `docs/contracts/cli-output.md`; the Guide's **Command line** page explains the commands.
- Comment on a passage: select words while editing and press **Ctrl/Cmd+R** (or **Comment on selection** in the command palette or the right-click menu of selected text) to add a child comment that quotes them. Comments are ordinary bullets with a `quote::` property (plus `quote-prefix::`/`quote-suffix::`, a few surrounding words that keep the comment on the right occurrence if the words appear again); they render as a tinted card with the quote above and the passage marked in the block, and a quote whose text was later edited away stays shown, struck through. Bullets with an `author::` property show their author in a chip. **Settings > Editor > Your name** makes the comments and replies you write carry `author:: <name>` (handy in a graph shared with others; they still read "you" to you, and with no name nothing is written; stored on the device, not in the graph). On a wide window the comments move to a column beside the text, each next to the words it quotes, and are edited there; Enter in a comment adds a reply. Comments and replies draw no bullet: a thin line and a small indent show depth, and the author chip is the handle for dragging and for the block menu.
- **Actions on one reference or embed**: hover an embed for **Edit link**, **Open source** and **Remove** above its top-right corner (with the keyboard, **Tab** reaches them; on touch screens, they appear while you edit inside the embed); a block reference's preview and its right-click or long-press menu offer **Edit link** and **Remove reference**. **Edit link** opens the block that holds the reference or embed with it selected; **Remove** deletes only that occurrence from its block, never the referenced block or page, and **Undo** restores it; if the block changed after the menu or preview opened, nothing is changed and a notice says so. Works in the main pane, the split pane and the right sidebar (GH #417; GH #418).
- Settings → Editor → **Search results open in** chooses where a plain click or Enter on a Search-tab result opens: **New tab** (the default, as before) or **This tab**, which navigates the Search tab itself and leaves Back to return to the results. Shift, Ctrl/Cmd, Alt and middle-click choose the sidebar, a background tab or the other pane either way (#796).

### Changed

- **Long journal feeds retain fewer documents** (L10-03, development): offscreen days retire behind measured-height placeholders and reload when approached. Editing, unsaved and selected content stays loaded. Find searches loaded days and offers “search all journals” with the same query for older retired days.
- Long sessions release unloaded block facets and obsolete block-reference answers, bound historical parse and inactive answer memory by bytes, and clear retained graph text on reset (audit L10-01, L10-02, L10-04 / L7-01).
- **Soft Settings hierarchy** (GH #649, thanks @EllisMorrow): labels, descriptions and author/version/build details have distinct emphasis in light and dark mode, with quieter dividers and hover/selection borders; every text role keeps at least 4.5:1 contrast.
- Block and page embeds keep their own bullet; Copy, Cut, Delete and drag on it act on the embed block, while every bullet inside acts on its source block. Cutting and pasting a source really moves it, and Undo restores it. This retires GH #514's source-root drag redirection to the host (GH #726).
- **PDF reader: smoother scrolling and zooming** (internal UI-PDF-RENDER-QUEUE, UI-PDF-ZOOM-KEEPS-RASTER, UI-PDF-WHEEL-ZOOM): the page you stop on now paints first. Pages you scrolled past pause instead of holding it up, and the next one or two pages in the direction you are scrolling are prepared ahead. Zooming no longer flashes the page blank: the old image stays, stretched, until the sharp one is ready. Ctrl+wheel and touchpad pinch zoom smoothly around the pointer instead of jumping in 10% steps per event and sliding the page.
- The PDF reader uses pdf.js 5.7.284, with image decoders and fonts bundled for offline reading. JPEG 2000 scans use a source-built decoder compatible with WebKit, and large decoded images retain the previous cleanup policy (D-20261028-PDF9 item 7; UI-PDFJS5-JPX, UI-PDFJS5-IMAGE-RETENTION). Building Tine requires Node.js 22.13 or newer and Emscripten 4.0.20.
- `:feature/enable-journals? false` in `logseq/config.edn` shows the configured home page in the sidebar in place of Journals, as in Logseq. Each comma item of a property listed in `:property/separated-by-commas` is now a page link in page and block properties.
- Property keys link to their pages consistently in page headers, references, previews and query property lists, including after editing; Shift-click opens the key's page in the sidebar, and `:property-pages/enabled? false` keeps keys plain (GH #753).
- **Hover previews are editable** (D-20261023-VQ, follow-up to GH #748): the blocks in a page or block-reference preview are now the page's own blocks, as in Logseq. Click a block's text to edit it in the preview; the change is saved to its page like any other edit. While you edit, the preview stays open when the pointer leaves it or the page scrolls, and the first Esc ends the edit (the next one closes the preview). A plain bullet click still opens that block in a new tab. Queries inside a preview still show as text and embeds stay read-only. Tested in the component suite; the app journey covers opening and folding previews.
- **Deleting pages does less disk work** (internal, fsync investigation GH3, D-20261021-GQ3): after the first deletion in a session, a deletion syncs only the trash folder instead of it and every folder above it (three fewer directory syncs per deleted or moved page on Linux, macOS, Android and iOS), and on Windows a deletion no longer writes and removes a custody marker file, which protected nothing there (about a third of a deletion's time on hosted Windows runners).
- `tine serve` skips its launch snapshot when the graph's newest backup zip is less than six hours old, so scripted edit/restart loops preserve the backup slots. A future-dated zip does not suppress backups; the app's launch snapshots are unchanged (D-20261020-CF4).
- **Chinese IME: typing through `】`** (GH #53): after `【【` gives `[[]]`, typing `】` before the `]` it left steps over that `]` instead of leaving `[[name】]]`, so `【【name】】` ends as `[[name]]` with the caret after it. `）` steps over a `)` the same way when Settings → **Auto-pair brackets & quotes** is on (the ASCII `)` behaves so too). Both input paths of an IME character are covered.
- **Touch screens: format selected text without opening the block** (GH #375): text you long-press in a block you are not editing stays selected where it is, with the system's own handles and menu, and a formatting row (Bold, Italic, page link, inline code, Strikethrough, Highlight) docked at the bottom of the screen changes it in place, through the normal edit and undo path. The block no longer opens its editor for this, so the handles no longer disappear and the page no longer jumps while the keyboard restarts. Selecting in another block ends the edit in progress (its text is saved). With the keyboard open, the editor is now also scrolled clear of its own formatting row, not just of the keyboard toolbar.
- Settings search: the setting a result jumps to is highlighted for about two seconds, so it is easy to spot on a long tab (GH #706).
- Diagnostics: a launch that tries the launch checkpoint prints one line saying whether it was served or why it was declined (`--debug` log and the diagnostics report), and the report now names the exact launch race (`published`, `deferred`, `cache_built`, `page_held`, `not_loading`) instead of one `raced` (queue card hB0p3s).
- **A query's disclosure arrow is the block's fold** (GH #619): the arrow in a query's header and the block's bullet now show and change one state, saved as the block's ordinary `collapsed::` property, so it means the same in Logseq. Before, the arrow kept a separate flag on this device and could disagree with the bullet. A query written with `{:collapsed? true}` starts folded on both, and unfolding it is saved as `collapsed:: false`. Folds you made with the arrow before this update were remembered only on this device and are not carried over: those queries open unfolded.
- **Action buttons sit in the same place everywhere**: in every dialog and editor the confirming action is at the trailing end, Cancel just left of it, and helper actions (Reload, Clear, Undo) at the leading end; unlike actions are no longer paired side by side. The anchor-switch prompt now reads [Keep anyway][Cancel][Remove them], the unsaved-changes panel [Keep working][Retry saving], and the date picker's **Today** button is gone (today's cell stays marked; click it to pick today). One shared row component (`DialogActions`) now owns the order, and a guard test fails a dialog that rolls its own.
- **Disk or mine reads the same everywhere**: the save-conflict bar, the "always ask" external-change bar and the PDF highlight conflict all offer **Keep mine** then **Use disk version**, with neither styled as the default (the old "Keep mine (overwrite)" red button and the blue "Reload from disk" are gone).
- **CSS editor**: buttons are now [Reload][Save] ... [Cancel][Save & close]. Cancel closes without saving and asks first when there are unsaved edits (and drops the recovery draft); clicking outside the editor closes it only when nothing is unsaved, instead of saving. Esc behaves like Cancel.
- **System confirmation prompts name their action** instead of Yes/No: closing with unsaved pages asks "Quit without saving N pages?" with **Go back** and **Discard and quit**, and every other prompt (trash, uninstall, restore backup, merge pages, open link, ...) labels its button with what it does.
- **Layout follows room and input, not the device's name** (D-20261018-W1): the tab strip, the bottom navigation option, the mobile editing dock, the selection toolbar, Settings' touch-only options and the single-pane layout now depend on the window's width and on whether the primary pointer is a finger, so a small desktop window, a tablet with a keyboard or a touch laptop gets the layout that fits it. Window frame, native file and shell access, memory caps and OS shortcuts still follow the platform; every such use is listed, with its reason, in `src/PLATFORM_IDENTITY.txt` and pinned by a test.
- **Open in Search** keeps the query's view: a List, Table or Board with its display choices, and **Pages and blocks** (Pages above Blocks) reach the Search tab as they were in the block, and saving from there writes the choice back (GH #619).
- Nested groups in the query builder stand out by a heavier rail and a divider, not deeper indentation, and a query whose top level is **Any of** shows that connective (GH #619).
- **Pages tagged with** on a page now also lists pages tagged with any of its aliases, the same names Linked References treat as that page. The alias you wrote stays as written, and `{{query (page-tags …)}}` still matches names literally, as in Logseq (GH #715).
- Launch backups are now one `.zip` per snapshot instead of a folder of about a thousand files, and a launch where nothing changed writes nothing (on a 1,075-page graph: 1 file and 4 syncs instead of 1,076 files and 1,083 syncs). Any archive tool opens a snapshot without Tine; Settings → **Backups & recovery** marks a damaged snapshot, or one from a newer Tine, and offers no restore for it. Older snapshot folders stay listed and restorable.
- A launch that has to build the reference indexes from scratch (no launch checkpoint) is about twice as fast on large graphs, with no extra memory: on a generated 10,000-page graph 2.2 s → 1.0 s, and on a 1-million-block graph 5.2 s → 2.0 s (busy machine). Launching right after many files were written, such as after a sync or a bulk import, no longer does a check whose cost grew with the square of the number of files (GJ5).
- **A task priority `[#A]` / `[#B]` / `[#C]` is a reference to the page A / B / C**, as in Logseq: the block appears in that page's Linked References, and queries on `[[A]]` or `[[TODO]]` find blocks by their priority or task marker. Only a priority in the block's header counts. Derived reference data rebuilds once on first launch.
- **Editing an alias, or renaming or deleting an aliased page, no longer re-reads every page**: once the alias index exists, it is patched for the pages the edit changed instead of being rebuilt by a walk over the whole graph. On a generated 10,000-page graph the first alias lookup after such an edit examines 1 page instead of 10,000 (D-20261018-M2c).

### Fixed

- A restore that clears an earlier read failure refreshes page names and icons even when the restored bytes are unchanged (GH #543).
- Removing a duplicate journal's winning file keeps other pages usable when the promoted file cannot be parsed, reporting that file as unreadable (GH #644).
- A duplicate journal file delivered or edited by sync contributes the same references and query results while Tine runs as after a restart; the existing duplicate-day resolver still lists both files (internal card PVTI_lAHOAAbLVc4BhPsyzhCJePk).
- A name claimed by two page files keeps the winning file's icon after a configuration reload, including while that page is open (internal card PVTI_lAHOAAbLVc4BhPsyzhCJePk).
- Deleting a conflicted page preserves the latest typing in its recovery copy. Quick Capture keeps a title with an empty body, offers a plain retry when saving takes too long, and reports previous-graph uncertainty only after a graph window accepted the capture (GH #254 capture family; L9 review FU1/FU2/H4).
- Quick Capture removes the saved portion before filing later additions, preserves an unconfirmed capture on Escape, and prevents retries from inserting it again after a graph-window reload (GH #254 capture family; L9 review F1–F3).
- A block move that rolls back because of unfinished page-header input now explains why and keeps that input and the blocks (L9 review F4, card PVTI_lAHOAAbLVc4BhPsyzhC1syQ).
- Files still arriving from another editor or sync service retry quietly; settled read failures avoid repeating full-graph checks, permission repairs recover without a content change, and unreadable files keep their last readable page. Saves racing an external append still report a conflict (GH #543).
- Typing a property after body text keeps the editor text and caret in place while saving one property group; CLI identity checks accept the same UUID in either letter case and ignore body lookalikes (GH #684; GH #721).
- Appending or pasting property text keeps hidden metadata in the group Logseq reads, and editing repairs earlier split groups; CLI edits refuse a supplied id that differs from the block's existing id (GH #684, GH #721).
- Hidden properties keep their order during text edits, stay on a cleared first block, and avoid duplicate keys during sheet transfers and CLI read-then-edit; in-page replace handles these blocks again (GH #208; GH #338; internal card PVTI_lAHOAAbLVc4BhPsyzhDKQyY).
- Hover previews stay clear of the page link or block reference that opened them, scrolling within the available space above or below it (GH #750).
- The title and Open source actions stay visible while scrolling a hover preview (GH #752).
- GH #741: accept case-equivalent properties when restoring clock history; keep a refused edit open with its typed text and a persistent error offering Copy recovery.
- GH #741: keep LOGBOOK drawers out of the task editor, preserve clocks when pressing Enter or merging blocks, and retain clock history during CLI edits (Tine 0.9 development).
- GH #741: retain opaque clocks during rich copy/cut and sheet transfers, protect clock-only paste targets, keep restored Org identities parser-owned, and let handwritten drawers finish in the active editor.
- **Hover previews share the source's fold** (GH #748): folding or unfolding a block in a page-link or block-reference preview now saves the source block's `collapsed::` property, with Undo. An open page and its preview follow each other's folds, and expanded blocks' arrows work too. A source that cannot be written keeps a local preview fold.
- Editing a sheet row reuses other rows' formula results and table/board filter answers, reducing pauses in large sheets (audit L10-05; development only).
- Saving a page with many reference targets avoids quadratic candidate-index diff work while preserving the same reference owners (audit L10-07; development only).
- Cycling selected task blocks with Ctrl/Cmd+Enter now opens clocks on DOING/NOW and closes them on DONE when time tracking is enabled, in one Undo step (internal UI-TASK-CYCLE-TIMETRACKING).
- A page file replaced by something larger than 64 MiB while open is now refused like every other read instead of being loaded whole into memory; unsaved typing stays (audit L6-02).
- CLI run edits refuse pages with Git content filters or encoding conversion before saving or creating raw Git objects, including in nested graph roots (L7s5-01). A concurrent branch checkout now leaves both branches and the checked-out index untouched by the commit, with an explicit saved-but-uncommitted warning (L7s5-02).
- **Logseq query answers and export notices** (audits L7s1-02, L7s1-03, L7s2-03): advanced property-map queries and self-page joins now visibly refuse instead of answering a guessed page relationship; quoted operands decode EDN escapes as Logseq does. Printed and published queries retain refusal explanations, including legacy scheduled/deadline conversion guidance, rather than claiming there are no matches.
- **EDN characters in graph settings** (audit L7s1-01): character literals such as `\}` and `\]` no longer hide later `:hidden` exclusions or corrupt config.edn when Favorites are saved. Unrelated settings and comments keep their bytes.
- Retrying Quick Capture after a save delay or acknowledgement timeout saves the same insertion instead of appending it twice (audit L9-08).
- Moving blocks between pages refuses invalid page-header drafts and retains the blocks at their source instead of saving only one endpoint (audit L9-07).
- Live conflict resolutions retain the reviewed external file in conflict trash before publication. Omitted merge choices keep both sides, and an unsuccessful conflicted-page delete retains local input (audits L9-04, L9-03, L2-04).
- Slow asset, local-image, CSV, journal and conflict-diff reads now run off the UI thread (audit L7s4-03). Oversized iOS and Android share envelopes are refused before publication instead of reporting a share that cannot be ingested (L7s4-02). Macro rendering and Copy/Export check cumulative substitution size before allocating output (L7s8-02, macro half). Closing a PDF during loading now retires its loading worker, also on owner cancellation or failure (L7s6-01).
- Org body text such as `Note:: see [[Foo]]` remains visible in references, breadcrumbs and export (audit L3-04, RN-C). Renaming pages recognizes `.ORG` and `.Org` referrers as Org, preserving inline code and updating Org file links (audit L7s4-01).
- CLI edits of an already running bare task use the editor's previous-marker rule, avoiding duplicate open clocks and closing the existing clock on completion when the replacement buffer retains its logbook (audit L3-07, RN-F).
- Refuse page-host I/O through a folder moved outside the graph and replaced by
  a symlink, retaining queued and recovered text (audit L8-01).
- Refuse a creating save when a new title claimant or possible unreadable owner
  arrives while the absent page is open; retain the text and name the claimant
  (audit L8-02).
- Changing favorites, the journal template or display settings no longer re-reads and re-parses every graph page (audit L1-04).
- In-page find stays responsive when a large block contains thousands of matches, using constant-time span deduplication per hit (audit L2-13).
- Reference sections, tagged pages and block referrers refresh after related edits without refetching on unrelated saves, including while collapsed (GH #746; development 0.9).
- References, embeds, favorite blocks, journal sections and page icons stay live after target edits without fetching unrelated targets again on every save (GH #746).
- **Touchscreen pinch zooms the PDF around the midpoint between your fingers**, keeping the drawn pages visible while you pinch and sharpening them after release. One-finger scrolling and text selection remain available (GH #742).
- Diagnostic reports now include bounded, memory-only renderer stalls while typing, with bundled script attribution where the WebView supports it (GH #746).
- **Page changes refuse while the graph is not open, instead of writing unguarded** (internal REG-HOST-OFF-PAGE-WRITERS-REFUSE, card g_-lnA): if Tine could not start, or restart after a backup restore, the part that guards a graph's pages (for example on a disk error), merging or rescuing pages, moving a journal to trash, renaming journal files, saving PDF highlights, resolving a sync conflict, duplicate journal day or merge conflict, and copying the Guide used to write the files anyway, beside any unsaved edits. They now say "The graph isn't open right now. Reopen it, then try again." and change nothing.
- A PDF in the dark reader theme no longer turns light when zoomed past 300% (internal UI-PDF-DARK-TILES): the sharper tiles drawn at high zoom are now darkened like the rest of the page.
- **Property value suggestions and popup position** (GH #737): typing a property value no longer offers whole multi-value strings such as `[[a]], [[b]]`; a value holding several page references or tags is offered as its individual `[[a]]` and `[[b]]`, as in Logseq, while plain text (commas included), a single reference and a quoted value stay whole. The suggestion list now opens against the line you are typing on, instead of below the last row of a long property block (often past the bottom of the window), flips above that line near the bottom of the window, and stays inside its right edge. It applies to page properties and block properties, in the main pane and the sidebar.
- **Dragging a block selection or a block to the top or bottom edge now scrolls the page** (GH #731): while you drag-select blocks with the mouse (also with Shift), or move a block by its bullet, holding the pointer near the top or bottom edge of the pane, or beyond the window edge, scrolls it, faster the closer you get, so you can select or move across more than one screen. It works in the main pane, split panes and the right sidebar, and stops when you release the button, press Escape or leave the window. A plain click that wobbles a little near the edge does not scroll.
- Hover previews of page links, tags and block references no longer grow as tall as the window (GH #735): a preview stops at 600 pixels (Logseq's cap) or half the window, whichever is taller, never more than the window, and scrolls inside. It also opens after Logseq's one-second pause and closes a tenth of a second after the pointer leaves, instead of opening almost at once. Code blocks, callouts, quotes and a page's existing folds now show in the preview as they do on the page (a folded block can be opened in the preview without changing the page). A setting for the delay is a feature request and is not part of this fix.
- Chinese command input keeps the `/` and `<` pickers open and finds their localized labels (GH #107). Settings search now shows the matching text for hidden keywords, aliases and English labels too, including `父` for block embed breadcrumbs (GH #706).
- Settings → Journals now shows the same unsupported journal date-pattern notes as today's journal, beside Journal date format, and updates them when the setting changes (GH #317).
- Page headers hide the linked-reference `filters` property while keeping it available for raw editing (GH #730).
- Clicking into a block as soon as a large graph appears, then leaving it, no longer makes the launch slower than one without the launch checkpoint: closing the block re-read its page and then indexed the whole graph at once, ahead of the checkpoint, which was then thrown away after being read. The re-read now waits for the loaded graph like an early save, and the checkpoint stops being read as soon as such an action arrives. On a generated 10,000-page graph, Ready after a click at first paint went from about 2.2 s to about 1.6 s (a launch without the checkpoint takes about 1.1 s) (queue card hB0p3s, REG-HB0P3S-EARLY-EDIT-CHECKPOINT-RACE).
- Changing **Pinyin matching** in one window while another window changes it at the same moment no longer leaves the first window on the value it tried to save: once its own save finishes or fails, it reads the setting again, so every window ends on what is stored. Closing a page-name completion also releases its Pinyin keys from views taken before a config change or Rescan (GH #151, queue card hApslk).
- A command-line `tine serve` now takes the same launch snapshot as the app (Settings → **Backups & recovery**) when it opens a graph; before, a graph edited only through the command line was never backed up. A failure is reported on serve's stderr (REG-OG-SERVE-LAUNCH-BACKUP).
- **The published Guide and HTML exports on a phone**: below 720 px wide, the page list now folds behind a **Pages** button, so a page opens with its content at the top instead of below a screen-long list of pages. Search and **All pages** stay where they were; wide screens are unchanged (UI-PUBLISH-NARROW-SIDEBAR-FOLDS-PAGE-LIST).
- **Queries follow the date** (hB3Lv8): a query whose dates count from today (`{{tine-query any(direct_refs, day > today)}}`, `scheduled between today and '+7d'`, `(between -7d today)`, an advanced query's `:today` or `:+7d` input, the Scheduled and deadline list on today's journal) used to keep yesterday's results in a window left open past midnight until something was edited. It now runs again when the local date changes, or, after the computer slept through midnight, when you return to the window. Queries with no relative date are not run again. Logseq keeps such a query's old dates until the page re-renders; Tine differs on purpose.
- One page Tine's parser chokes on no longer stops the whole graph from loading. The graph opens, every other page works, and that one file is listed as unreadable. Opening such a page, changing it in another app, or renaming it now affects only that page; before, it could leave every later save failing until Tine restarted. A rename of such a page is refused with the file left as it was.
- Adding a property or a schedule to a Markdown block that starts with a `:LOGBOOK:` drawer (no text before it) now writes it above the drawer instead of inside the logbook, where neither app read it. For properties this is what Logseq does; for SCHEDULED and DEADLINE, Logseq still writes inside the logbook, and Tine deliberately puts them above it so the date is read. Leaving the editor also moves a SCHEDULED line found below such a logbook to above it.
- An advanced query with `:remove-block-children? false` now lists every matching block, including children of matching parents, as Logseq does (OG `components/query/result.cljs` `get-query-result`); without the option, or with `true`, a match directly under another match still shows only inside its parent. The simple `{{query}}` text keeps that rule. Saved query answers from earlier builds are rebuilt once.
- Editing a Markdown page no longer rewrites lines you did not touch in two rare layouts (GH #110): a file with mixed line endings (some CRLF, some LF, as a Windows editor can leave it) keeps each untouched line's own ending, and a page indented with a form feed keeps it instead of having every line re-indented.
- Moving a block above a page's properties (Alt+Shift+Up on the first block, a drag-and-drop above them, or a block inserted above them) or pressing Tab on the block right under them used to do nothing without saying why. The move is still refused, because Tine could not save such a page, and now shows a short notice, "Page properties stay at the top of the page"; nothing in the page changes (GH #210, D-20261019-H210F2).
- **Block context menu** (GH #725): a block that is already a favorite now offers **Unfavourite block** instead of adding it again, removing its row from Favorites like any other edit of the list; and **Copy block ref**, **Copy block embed** and **Copy link** are top-level rows again, as in Logseq, instead of living behind **Copy as ▸**. The page menu keeps its **Copy as ▸** submenu.
- On a touch laptop or convertible that gains or loses its touch input while Tine is open, block swipes, touch text selection in a PDF and the touch styling of block rows now switch on and off with it, instead of keeping the state they had when the page or PDF was opened (follow-up to D-20261018-W1).
- Creating a page while a large graph is still loading (for example today's journal filled from the daily template) saves at once instead of waiting seconds for the whole graph to be indexed, and the loaded graph shows the page once with what was saved. Opening a page during loading no longer makes the launch index the graph a second time. A daily template name in `config.edn` with surrounding spaces now matches the template, as in Logseq (BqbeQ, REG-BQBEQ-LOADING-OWN-SAVE).
- A multi-page save that was refused because another program changed one of the pages at the same moment could leave the running app showing that page's old aliases, links and references until the next restart; every published view now reflects every page the save touched or found changed (D-20261018-M2c review).
- **Enter on the PDF export dialog's Cancel button cancels** instead of exporting; Enter elsewhere in the dialog still exports. On a narrow phone window, Cancel and the confirming button stay together on one row (the helper buttons wrap above them) instead of splitting across two rows.
- Starting on a phone or in a narrow touch window shows one pane but no longer discards the other saved panes, their tabs and the workspace windows: they are kept in the session file and come back on a wider screen (D-20261018-W1). A PDF opens in place, not in a 195 px companion pane, in any window under 640 px.
- Page results in Search and List show each page's properties as text under its title again, in query blocks and in the Search tab (they had been dropped by a declutter pass) (GH #619).
- Namespace page icons now follow property edits, and image icons refresh after symlink-target or filename-case asset events; files larger than 1 MiB show no icon (GH #346).
- On iOS, a back swipe now slides the page fully off to the right before the previous page appears, like the native back gesture, instead of stopping partway (GH #501).
- Journals shows today's body and nearby saved days while the graph loads, then merges referenced days without losing an open editor or your place (GF4).
- The `((` block picker matches like Logseq: a block is listed when each space-separated piece of what you typed occurs in its text, in that order, ignoring case and accents. Before, any block containing your letters in order matched, however far apart (`fdr` found "foo draft"), which made results feel scattered. Search (Ctrl+K), the page switcher and `[[` are unchanged (UI-BLOCK-PICKER-OG-FRAGMENTS).
- The `((` block picker also finds a block that holds every word you typed as a whole word in any order, as Logseq does (`draft foo` finds "foo draft"); those blocks are listed first, then the ones where your pieces occur in order. A word must be a whole word here (`dra foo` does not find "foo draft" out of order), and punctuation in what you typed (`foo-bar`, `don't`) turns it into one phrase that must appear in that order, as in Logseq. Search (Ctrl+K), the page switcher and `[[` are unchanged (UI-BLOCK-PICKER-OG-FULLTEXT).
- Typing on large pages no longer rebuilds outline windows or scans their descendants, including large sections and folded archives.
- Opening a large page no longer sets up one height observer per block; each outline window keeps one, so large pages open faster (development-only regression; REG-BIGLOAD-090B-WINDOW-RAW-FUNNEL).
- Opening a large page no longer makes the comment margin watch every block to decide whether the page has comments (development-only regression; REG-BIGLOAD-090B-MARGIN-SCAN-UNTRACKED).
- Settings opens with its full tab list: the Sharing tab no longer appears a moment later and pushes Plugins and the tabs below it down under the pointer, so a quick click no longer opens the tab above the one aimed at (UI-SETTINGS-SHARING-TAB-SHIFT).
- Picking a block in the `((` or `{{embed ((` block search no longer writes a short temporary id such as `((bmvsgco1s-11))` when the block had no `id::` yet: Tine now gives the block a proper UUID, as Logseq does, so the reference keeps working in Logseq and after restarting Tine. A block that already has an id keeps it (GH #798).
- The desktop formatting toolbar displays over the selection, including near the bottom of a long block, and moves below it when there is no room above (UI-SEL-TOOLBAR).
- Mouse back/forward buttons also navigate on macOS; dragging with a side button does not navigate. macOS also accepts Cmd+[ and Cmd+] for history (#780).
- Query and Markdown tables: a table in a query box or a sidebar item stays inside its box and scrolls there; long text cells wrap instead of cramming every column to a few letters, and numbers never split; a visible scrollbar strip shows when a table still overflows. Board column counts no longer touch their labels, table and board page links read as links, and the "Grouped by" breakdown above a board is folded behind its summary. Collapse all sits in the Linked/Unlinked References header row, the gap above Linked References is smaller, a stale count shows a small refresh icon instead of a stray "·", and an image in a reference breadcrumb renders at breadcrumb height (UI-LP-QUERY-TABLE-BOX, UI-LP-BOARD-CARDS, UI-LP-REFERENCES-HEADER, UI-LP-BREADCRUMB-IMAGE).
- Scrolling the Journals feed keeps loading older days while you are editing a journal day. After some graph-wide changes (for example a sync bringing in many files) the feed could stop at its first three days until you clicked outside the journals (UI-JOURNAL-FEED-PAGING-WHILE-EDITING).
- A first launch with a default journal template no longer sometimes opens Journals as "Couldn't open this page: Journal feed read failed" while today's template page is still being saved; Journals shows as soon as that save ends (GH #671, E2E-BASE-4).
- The horizontal scrollbar under a long-line code block is easy to grab (GH #787). It is now a 14px strip with a visible thumb in every theme (it was a few-pixel overlay bar hidden in the card's padding), and pressing it scrolls the card instead of opening the block's editor; presses on the code text still edit. Cards that scroll sideways are 14px taller. Touch devices keep their own scrollbar.
- Every ancestor crumb in a block embed's breadcrumb opens that block, not just the page: click to go there, Shift-click for the sidebar, Ctrl/Cmd-click for a new tab, Alt-click for the other pane (GH #779).
- On long pages with images, Enter, Backspace, Tab, Shift+Tab, moves and drags no longer remount the blocks around the edit: the touched window keeps its other blocks, windows after it keep their boundaries, an outdent that leaves the list long keeps it windowed, so no image flashes back to its placeholder and the view does not jump (GH #745). An image that finishes loading after the edit no longer leaves the caret off screen.
- While you scroll a PDF, Tine remembers the reading position once scrolling stops instead of at every page passed; the page indicator still follows live, and zoom, page jumps and closing are remembered at once (D-20261028-PDF9 item 4).
- Large graph PDFs load requested byte ranges through the read-only asset IPC, so opening one no longer copies the entire file into the webview first (D-20261028-PDF9 item 3).

- PDF page eviction releases decoded images and drawing data once no split view retains the page, reducing retained memory while reading scanned books (D-20261028-PDF9, item 1).
- Opening the right sidebar by a remapped shortcut keeps the main editor and caret when the sidebar shows the same block (UI-EDITOR-LATE-MOUNT).
- Windows: automatic git cleanup no longer fails while flushing completed packs. Failed cleanup preserves loose objects, keeps commits running, and shows a quiet retry status in Settings → Git (REG-AUTOCOMMIT-WINDOWS-REPACK).
- Clicking another block while journal days load keeps its editor and focus when the earlier Down navigation finishes (UI-EDITOR-C2).
- Logseq-style query tables now let you toggle columns through View and save the choice as Logseq-compatible `query-properties::` (GH #749).
- Date-shaped links open an existing ordinary page when no journal file exists for the day, avoiding an empty duplicate journal (UI-DATE-PAGE-LINK).
- Backspace and Delete merges drop the absorbed block's hidden heading, flashcard state and clocks; referenced IDs transfer when possible, and merges that would lose a referenced ID leave both blocks in place (REG-F2-MERGE-HIDDEN-ROWS, hDI40A).
- Links inside query-result ancestor breadcrumbs are clickable again (GH #743).
- The “Pages tagged with” section stays folded when you return to a tab (GH #739).
- Shift-click a calendar day, **Today**, or the calendar button to open that journal in the right sidebar, as in Logseq (GH #740).
- A page embed's icon aligns with the first line of a title that wraps (GH #770).
- Backspace removes an empty bullet inside a block embed when its source ancestor is folded (GH #766).
- Refused renames of pages with duplicate identities now name the conflicting graph-relative files and explain that they must be merged or removed (GH #774).
- Automatic git commits leave out Syncthing temporary files, add `.syncthing.*` to the graph's `.gitignore` once, and say so once in a toast and in Settings → Git. Removing the rule is respected; conflict copies remain committed (REG-AUTOCOMMIT-SYNCTHING-TEMP, D-20261026-GI).
- Two devices syncing one git repository no longer stop at the first deleted page (diverged, or pull-refused when the other device pushed its trash). Automatic git commits leave out Tine's own files for this device (`logseq/.tine-*`, such as its trash), add `logseq/.tine-*` to the graph's `.gitignore` once with the same toast and Settings → Git line as `.syncthing.*` (one combined notice when both are added), and remove copies an earlier Tine committed from git, not from disk, in a separate commit; a pull neither writes nor refuses over those paths (REG-SB1-GIT-TINE-OWN-TRASH, D-20261029-GT).
- Automatic git commits and `--run` commits write the repository's index to disk durably before moving the branch, so a crash or power cut can no longer leave the old index under the new commit, where your next plain `git commit` would have undone Tine's (REG-GIT-INDEX-DURABLE-BEFORE-REF).
- macOS: command-line commands that talk to the running app or `tine serve` (`tine status`, page and query reads) no longer fail with "the owner's endpoint failed: Invalid argument" (GH #771).
- Quick share initializes Android's device certificate verifier before connecting to GitHub, and packages its matching Kotlin component (D-20261025-QV).
- Journal feeds, Upcoming, calendar dots and slash templates now refresh from their relevant changes, avoiding unrelated reads while typing. Queries skip unrelated saves and graph-wide queries wait for a 1.5-second typing pause; collapsed reference sections keep their last count with a stale indicator until opened. Clock queries invalidate when an edit follows an expired instant, and Pages and blocks queries keep the typing pause even when subscription renewal finishes late (GH #746).
- Sidebar disclosure arrows now use the shared SVG triangle, including nested Favorites, Tabs and namespaces; graph and workspace switchers inherit the app font (GH #761).
- Cmd+, on macOS and Ctrl+, elsewhere open Settings, including while editing a block; the existing `t s` shortcut remains available and both defaults appear in Keyboard shortcuts (GH #762).
- Linux: input methods can show composing text inside the editor. Verified with IBus Hangul; this may fix Fcitx5 input not appearing (GH #575), but Fcitx5/Hyprland remains unverified.
- Mobile: the help "?" button no longer covers the last buttons of the bottom-docked formatting toolbar while text is selected, with or without the keyboard (internal UI-HELP-FAB-ABOVE-DOCKED-TOOLBAR).
- Block references keep resolving after a block moves between pages and after reopening the graph; dangling references no longer scan unrelated pages (GH #746, GH #623).
- The exact block-owner index builds in bulk at cold launch and writes compact checkpoint rows without temporary page copies; it keeps UUID keys in 16 bytes and shares one allocation per tree node, reducing its memory use on large graphs (GH #623).
- Quick Capture keeps refused text on Escape, so reopening the box files it into the current graph; a claim retired before insertion no longer reports previous-graph uncertainty (GH #254). Deleting a conflicted page now refuses an unanswered input drain after five seconds and restores editable text.
- Reference and embed rows validate their source page before becoming editable, so a copied block identity cannot expose another page's live block or selection (follow-up to GH #748).
- Moving a graph preserves access to device-local unsaved edits through **Recover into this graph** and stops saves when an open folder moves or disconnects. Recovery excludes hosts still saving; open graphs permit drive eject, and recovery/backup notices explain that a graph may be moved or unavailable, including on a disconnected drive (L9-01, L9-02).
- Windows now holds the same account-wide graph owner lock as Linux and macOS, so concurrent Tine apps cannot host one graph or adopt its live drafts (L9-01, L9-02).
- An asset stays in place if sync replaces a set-aside duplicate journal while Tine checks whether the asset is unused; the check refuses stale bytes even when the replacement keeps the same length and modification time (GH #623).

- A page file that a sync tool is replacing while Tine lists the folder is no longer reported as "couldn't be read" (REG-SCAN-VANISHED-ENTRY).
- Tine no longer warns "Some page files couldn't be read" about a file that was deleted or replaced while the graph was loading (REG-JOURNAL-HARDEN-GONE-BUILD; also affected stable 0.8.1).

Development-only fixes (not shipped in a release):

- Queries and boards in a published export show their results again instead of “Query couldn't be loaded: This is a read-only published export.” (development-only regression; UI-PUBLISHED-QUERY-SUBSCRIPTION).
- **Opening and scrolling a large page right after typing is fast again** (development only, internal card hDSCuw): the typing-stall diagnostics added for GH #746 ran work on every frame for two seconds after each key, which made a page opened from search or the page switcher, and its first scroll, about a frame slower. They now do no per-frame work.
- Opening a large page no longer asks each of its blocks whether the page is read-only; window sizing asks once per page (development-only regression; REG-BIGLOAD-090-READONLY-PER-PAGE).

## [0.8.2] - 2026-10-29

Bug fixes for Tine 0.8.1: block references picked from the `((` search, Journals on a first launch and while editing, and a page file a sync tool is replacing.

### Fixed

- Picking a block in the `((` or `{{embed ((` block search no longer writes a short temporary id such as `((bmvsgco1s-11))` when the block had no `id::` yet: Tine now gives the block a proper UUID, as Logseq does, so the reference keeps working in Logseq and after restarting Tine. A block that already has an id keeps it (GH #798).
- A first launch with a default journal template no longer sometimes opens Journals as "Couldn't open this page: Journal feed read failed" while today's template page is still being saved; Journals shows as soon as that save ends (GH #671, E2E-BASE-4).
- Scrolling the Journals feed keeps loading older days while you are editing a journal day. After some graph-wide changes (for example a sync bringing in many files) the feed could stop at its first three days until you clicked outside the journals (UI-JOURNAL-FEED-PAGING-WHILE-EDITING).
- A page file that a sync tool is replacing while Tine lists the folder is no longer reported as "couldn't be read" (REG-SCAN-VANISHED-ENTRY).

## [0.8.1] - 2026-10-27

Bug fixes for Tine 0.8.0: a blank window on Linux with older NVIDIA drivers, a new page in the right sidebar, cloze reveal, Expand and Collapse in embeds, and a Windows save race.

### Fixed

- Linux: automatically apply the WebKitGTK DMABUF workaround when an NVIDIA driver older than 610 is loaded, avoiding the blank window reported with the 0.8.0 AppImage on legacy drivers; newer NVIDIA drivers keep GPU rendering. Explicit `TINE_GPU` and `WEBKIT_DISABLE_DMABUF_RENDERER` settings keep precedence (GH #777).

- Windows: a save made while the previous save of the same page was still replacing the file is no longer refused as "write target escapes graph root" when Windows reports the replaced file's location for the page (internal REG-WIN-WRITE-TARGET-DISPLACED; completes the 0.8.0-beta.4 fix).

- A brand-new page with no file yet now shows an editable first bullet when opened in the right sidebar, so you can type or drag blocks into it without first editing it in the main pane (GH #524).

- Clicking a hidden `{{cloze}}` reveals the answer in place again (and hides it on a second click), instead of opening the block editor (GH #763).

- Expand and Collapse (one level) now follow a block embed's own folds and open or close child page embeds, while keeping embedded source folds separate (GH #768, GH #769).

## [0.8.0] - 2026-10-26

Tine 0.8.0 makes the Tine Beta line stable. It is Tine Beta 0.8.0-beta.12
(the twelve Beta sections below list everything it changed since 0.7.0; the
0.7.1 to 0.7.4 fixes are included) plus the macOS command-line fix in this
section. Your settings, graphs and sessions carry over from 0.7.x. The
highlights: a command line on Linux and macOS for reading pages, journals,
search and queries; the interface in Simplified Chinese; the Android share
sheet, launcher shortcuts and a Quick capture tile, and an iOS share
extension; a Journal sections page for choosing what today's journal shows;
page icons; and saving moved into one background page host per graph, so
every edit is saved as you type, from any window.

### Changed
- Stable Tine now carries the 0.8 Beta line. Beta keeps its separate app and update channel, and continues with the next development line.

### Fixed

- macOS: command-line commands that talk to the running app or `tine serve` (`tine status`, page and query reads) no longer fail with "the owner's endpoint failed: Invalid argument" (GH #771).

## [0.8.0-beta.12] - 2026-10-24

Fixes for the 0.8.0 stable candidate: pasting a copied link keeps its URL (GH #759), opening a PDF no longer pulls the reader back to the top of the page (GH #672), a backlink to a highlight of a PDF that was not open scrolls to it, multiline Org blocks no longer add blank lines at the end of the file (GH #741), and hidden id:: and collapsed:: lines stay in the block's property group. Fixes described elsewhere as "fixed for Tine 0.9 (development)" are not in this Beta; they arrive with the first 0.9 Beta.

### Fixed

- Pasting a copied link keeps its URL and inserts it at the caret, preserving surrounding text. Inline HTML formatting is retained, with links in the page's Markdown or Org format (GH #759).
- Following a backlink or block reference to a highlight of a PDF that was not open yet now scrolls to that highlight, as Logseq does, instead of opening the PDF with the highlight marked but off-screen. The scroll waits for the page to finish drawing, happens once, and is dropped if you scroll yourself first (card hCAoxs).
- Opening a PDF no longer pulls the reader back to the top of the page about a tenth of a second later: following a backlink to a highlight of a PDF that was not open yet, or scrolling right after opening one, could be undone by a leftover zoom adjustment from opening (GH #672).
- Editing a multiline Org block no longer adds permanent blank lines at the end of the file when autosave runs just after Shift+Enter (GH #741).
- Editing a Markdown block that has its own properties keeps the hidden `id::` and `collapsed::` lines in the same property group, as Logseq writes them. Before, they moved below the body text, where Logseq ignores them, so references to the block could break in Logseq (internal: REG-HIDDEN-PROPS-STAY-IN-THE-GROUP).

## [0.8.0-beta.11] - 2026-10-24

Fixes for the 0.8.0 stable candidate: restoring a session keeps every tab on its last page, changing outline levels on long pages with images no longer makes the view jump (GH #745), the mobile editing toolbar works above the sidebar drawers (GH #751), page-property rows in Linked References keep their look after an edit (GH #753), switching table cells saves the previous edit (GH #754), and board cards drag even when another editor had focus (GH #756). Fixes described elsewhere as "fixed for Tine 0.9 (development)" are not in this Beta; they arrive with the first 0.9 Beta.

### Fixed

- Restoring a saved session keeps every tab on its last page, with its order, pins and active tab, instead of replacing the active page with the graph's configured home (internal card PVTI_lAHOAAbLVc4BhPsyzhDC3x4).
- A stopped graph owner releases its lock at once, even while a process spawned at that moment still holds an inherited copy of the lock file's handle; before, the next owner could briefly find the graph still locked (internal: REG-OWNER-LOCK-INHERITED-DESCRIPTOR).
- Switching table cells by double-click saves the previous edit; invalid numbers keep their editor open (GH #754).
- Board cards drag between columns even when an editor outside the board has focus, without selecting text during the drag (GH #756).
- Changing a block between outline levels one and two on long pages with images above no longer makes the view jump; structural edits preserve loaded image and measured window geometry (GH #745).
- Page-property rows in Linked References keep the same appearance after editing, including other groups showing the same page (GH #753).
- On mobile, the bottom editing toolbar stays usable above either sidebar drawer, acts on its focused editor, and reveals the editor above the keyboard while popups remain accessible (GH #751).
- After a restore from backup, a page that was being edited when the restore began closes normally once editing ends, instead of staying open for the rest of the session. A component draft open across the restore (for example a table cell) no longer keeps holding back newer file content from that page after it closes (internal: REG-HOST-REBIND-ACQUISITION-RELEASE).

## [0.8.0-beta.10] - 2026-10-23

Fixes for the 0.8.0 stable candidate: wide query result tables sit inside the page again (GH #749, a regression since 0.8.0-beta.6), the macOS app icon matches other apps' size (GH #747), and data-safety fixes from the 0.8 audit. Fixes described elsewhere as "fixed for Tine 0.9 (development)" are not in this Beta; they arrive with the first 0.9 Beta.

### Fixed

- Wide tables in query results sit inside the page again instead of being shifted to the right and cut off (GH #749).
- The macOS app icon keeps Apple's icon-grid margin, so the Dock no longer shows Tine larger than other apps (GH #747).
- A save no longer stalls, and renames or moves no longer report Busy, when another writer releases a page at the moment Tine's page host goes to sleep: the host's path-lock retry could be dropped, leaving it waiting for an unrelated wake (internal: page-host driver lost wakeup).
- Settings → unused assets now keeps images referenced only by a duplicate journal file for the same day, including references in its page properties. Moving an asset to trash checks those files too, and refuses if one cannot be read or analyzed (audit L8-03).
- A page being deleted stops accepting typing, paste, property and sheet edits until the delete answers. If deletion fails or is not confirmed, the page becomes editable again with its text intact; input can no longer slip past unsaved-text tracking during deletion (audit L9-06).
- A draft whose name is an alias is added to its owner only once even when the owner's save is not confirmed. A later edit replaces the landed copy instead of appending a second copy, and a refused landing keeps the draft recoverable (audit L9-05).
- Renaming a page preserves longer tags such as `#foo+bar`, `#c++`, `#R&D` and `#foo🎉` when only their prefix matches, and updates complete tags before trailing punctuation such as `#foo.`. Renaming `c++` also updates `#c++` (audit L3-02).

## [0.8.0-beta.9] - 2026-10-22

One fix for the 0.8.0 stable candidate: typing no longer freezes on pages with many references (GH #746), a regression since 0.8.0-beta.1. Fixes described elsewhere as "fixed for Tine 0.9 (development)" are not in this Beta; they arrive with the first 0.9 Beta.

### Fixed

- **Holding a key on a large graph no longer makes typing stall more and more.** While you type, Tine saves the page about once a second, and after each save it refreshes the linked and unlinked references, page icons, block references and queries. When one refresh took longer than a second, the next one started before it finished, the refreshes piled up and competed with your typing. Now a refresh waits for the previous one to finish, and the saves made meanwhile are covered by one refresh afterwards, so the views still end up showing your latest text. Related to GH #746 (UI-GH746-REFRESH-ROUNDS-DO-NOT-PILE-UP).
- **Typing no longer freezes for a moment every second or two on a page with many unlinked or linked references.** After each save, the references at the bottom of the page reload. With every reload, Tine also rebuilt the index behind the references filter, over every reference and all of its child blocks. It did that even with the section collapsed and the filter closed, which could take most of a second. Now the index is built only while you use the filter or its search. A reload also keeps the references on screen instead of showing "Loading…", and leaves unchanged rows alone instead of drawing them again. GH #746 (UI-GH746-REFERENCE-REFRESH-COST).

## [0.8.0-beta.8] - 2026-10-22

Two fixes for the 0.8.0 stable candidate. Fixes described elsewhere as "fixed for Tine 0.9 (development)" are not in this Beta; they arrive with the first 0.9 Beta.

### Fixed

- **Typing `DOING` no longer sends the rest of your text to the end of the block, and a stray `CLOCK:` line no longer blanks the page.** The clock-in that Tine writes under a task (the `:LOGBOOK:` lines) moved the caret to the end of the block, so the next characters you typed landed after `:END:`; the caret now stays on the task line. Typing on after `DOING` also no longer adds a second clock-in line. A `CLOCK:` line that is not inside a complete `:LOGBOOK:` drawer (for example `:END:  test`) used to make the page show "This page could not be displayed" (`TypeError: Cannot read properties of undefined (reading 'year')`); it now renders as a time stamp, and any other time stamp shape Tine does not know renders as nothing instead of failing (GH #741, UI-GH741-DOING-CLOCK-IN). This happened on stable 0.7.x too.
- **On a long page with images, pressing Enter, Backspace or another structural key no longer throws the view back down or loses the block you were editing (most visible on Windows)**: the edit briefly re-lays out the blocks around it, and the editor no longer lets the webview scroll to that interim position; the view now moves only as far as showing the caret needs, and not at all while it is already visible, below any pinned parent rows. Not new in 0.8 (GH #745).

## [0.8.0-beta.7] - 2026-10-21

### Fixed

- **A query export no longer publishes pages marked `public:: false`**, as every other export already did: when the query matches such a page, the page, its results and its share of the result count stay out of the export, and the review lists only the pages that are exported. A query that matches only such pages is refused (REG-QUERY-EXPORT-PRIVATE-PAGES).
- A Markdown file with a quote whose first line is a `#+NAME: VALUE` line followed by a `key::` line no longer crashes Tine when the graph loads (the parser recursed until the stack overflowed; lsdoc v0.5.10, REG-OG-GH644-F2-QUOTE-PROPERTY-GROUP).
- A page marked `template::` in its own property header (the lines at the top of the page, before the first bullet, or an Org page's `#+TEMPLATE:` line or head drawer) is now listed as a template, as in Logseq: `/` shows it as **Template: Name** and typing `/template` lists it with the others, and choosing it inserts the page's property lines as one block, without the `template::` line and with `<% today %>` and the like filled in. Before, only a `template::` on a block counted, so a page that Logseq listed as a template was missing from Tine (discussion #729, UI-GH729-PAGE-PROPERTY-TEMPLATE). The template is the property header only, not the page's blocks below it; `template-including-parent:: false` on a header therefore inserts nothing. Ctrl+K never listed templates in Logseq either.

## [0.8.0-beta.6] - 2026-10-19

### Changed

- Settings search: the setting a result jumps to is highlighted for about two seconds, so it is easy to spot on a long tab (GH #706).

### Fixed

- The "Some page files couldn't be read" notice now names the files (the first five, then "and N more") instead of pointing to a debug log that is off by default, so you can find the broken file; Copy on the notice copies the full list (GitHub discussion #727).
- Right-clicking a block in a query's results and choosing Cut or Delete now removes that block from its own page, as in Logseq, instead of removing the query block itself. The same holds for blocks inside a block embed (the embed's first row still acts on the embed). A right click in a query table no longer offers the query block's Cut or Delete (GH #726).
- Pressing Enter at the very start of a page's properties (click the page properties, move the caret to the start, press Enter) no longer stops the page saving with "Couldn't save … Tine keeps trying" and leaves every later edit on that page unsaved. As in Logseq, Enter there adds a line inside the properties, which is dropped when you leave them; the properties stay the page header. Moving a block above the page properties (Alt+Shift+Up on the first block, or dropping a block above them) is now refused for the same reason. A page left in that state by an earlier build saves again once you delete the empty block above its properties (GH #210 F1).
- **Typing in the Search tab (and the `((` block picker) can no longer end on "Search superseded by a newer request" with no results**: when the search for an earlier keystroke reached the search engine after the search for the latest one, it cancelled the latest. Each search now carries the order it was issued in, and the engine ignores one that was overtaken (REG-OG-SEARCH-LANE-ORDER).
- Sticky parent bullets stay inside their own subtree: a pinned `1a` no longer covers the next row at its own level or above (its sibling `1b`, or `2`). That row now pushes the pin up and out, as a section header in a list, and a pin covers only its own descendants (GH #717).
- Settings search: a one-character query such as "发" matches setting descriptions again, as it did before 0.8.0-beta.5. A result found only through its description now shows that description, with the match highlighted, so it no longer looks unrelated. In a non-English interface a single letter such as "S" matches only text shown in that language, not the hidden English names; words of two or more characters still match the English names too (GH #706).
- Windows portable: the portable ZIP now keeps Tine's settings, sessions, backups, plugins, diagnostics and WebView2 data in a `tine-data` folder next to `Tine.exe` instead of in `%APPDATA%` and `%LOCALAPPDATA%`, so Tine runs from a USB drive without leaving app data on the computer (GH #719). It is the `tine-data` folder in the ZIP that makes Tine portable; the installer and the Microsoft Store app are unchanged. A portable Tine offers new versions as a download instead of running the installer, which would have added an installed copy. Earlier portable runs left their settings in AppData; Tine does not move or delete them, and `tine-data\README.txt` says how to copy them over. If the `tine-data` folder cannot be written, Tine does not start and says which folder to move; it never falls back to AppData. A `tine-data` folder inside an installed Tine's folder, or a link named `tine-data`, does not make it portable.
- A block whose `collapsed:: true` line follows a quote (as Logseq on Android writes it) now keeps its first collapse after a restart: Tine moves that line above the quote, where it is read as the block's collapse state (Logseq itself opens such a block expanded). Publish, print and search no longer show the line as quote text, and the command line's property and text edits put metadata above a final quote instead of inside it (GH #721).
- A quote now ends at an `ID::` or `Id::` line as it does at `id::`, as in Logseq; before, the uppercase line was shown as part of the quote (lsdoc v0.5.9, GH #721).

## [0.8.0-beta.5] - 2026-10-18

### Fixed

- A table, grid or board block that is the first block of a page and has its view set but no title yet is no longer rewritten as page properties when the page saves, so typing its title or adding rows no longer raises "Page-header properties must contain only valid key:: value lines" (often twice) or leaves the page unsaved. When that message is shown for a real page-properties block it now names the first line that is not a `key:: value` property (or says the block has child blocks), appears once however often you leave the editor, and is no longer shown for a block that is not the page's first block (GH #210). Choosing "Show children as: Outline" on such a block (which leaves its column-width settings behind) keeps it a block too, and setting an alias, icon or filter on that page no longer writes into the table block.
- Repeatedly collapsing a block whose `collapsed:: true` line follows a quote (as Logseq on Android writes it) no longer stacks extra `collapsed:: true` lines or shows them as text; existing stacked lines are removed on the next collapse toggle (GH #721).
- Linux: middle-click pasting text selected in a block into a rich-text app (Tuta, Anki, ...) now pastes only the selection. Before, selecting the last line of a block (a one-line block, or Select All) also pasted the editor's own markup (`<div contenteditable="plaintext-only">`), the selection toolbar's button labels and the text of the blocks below (GH #530).
- Queries: folding a query block's bullet now folds its results too, as in Logseq, also when the block has no children (GH #619).
- Queries on Windows: one click on a query's title starts the rename with the caret in the field; before, every rename after the first needed a second click. The same fix applies to the other fields that open focused (query builder values, table and board cells, context menu search) (GH #619).
- Queries: the options in **Find blocks ▾** and the other builder menus stay on one line instead of wrapping word by word, and a menu opened in one query is no longer drawn under the query below it (GH #619).
- Queries: a page condition reads *Page is X* / *Page is not X* / *Page is in namespace X* instead of *On page is X* (GH #619).
- Queries: with **Pages and blocks**, a condition on the block's page (such as *Page is X*) now finds that page in the Pages section instead of saying "`page.name` is not a field of this query" (GH #619).
- A query block with children no longer shows a second, clipped copy of the live query in the sticky parent row while you scroll its children (GH #619).
- Phones and tablets: Sidebar, Search, Back and Forward are in the top bar again by default, in the same place whether or not you are editing, as in stable and on desktop. The bottom row from Beta 4 is now a setting, **Navigation buttons at the bottom** (Settings → Appearance, off by default, this device only), for thumb reach (GH #716, GH #598).
- Phones with **Navigation buttons at the bottom** on: closing the keyboard with Back or the keyboard's own hide key brings back the bottom row (sidebar, Search, Back, Forward). Before, the block stayed in editing, so the editing toolbar stayed in the row's place without a keyboard, and the help button could jump off screen. Tap the block to bring the keyboard and the editing toolbar back (GH #716).
- A query that lists a block you just edited no longer sometimes stays at "Loading query results…" with a count of 0 after you leave the editor, until some later change re-ran it (UI-QUERY-STUCK-LOADING-AFTER-EDIT). Leaving the editor briefly marked the page busy without telling the query blocks, so a result that arrived in that moment was dropped and never asked for again.
- Sticky parent bullets appear as their row reaches its place in the sticky stack, so they no longer pop up over the next child while scrolling (GH #717; GH #718).
- On phones and tablets, which have no tab strip, **Open in new tab** is no longer offered in page, block and preview menus, and Ctrl/Cmd-click, middle-click and Ctrl/Cmd+Enter in Search open the link in place instead of in a background tab you cannot reach; use **Open in sidebar** there. Desktop is unchanged (GH #705).
- All pages: the header no longer shows a lone "JOURNAL DATE" line under PAGE, and a "—" no longer strikes through the first letter of the next row (the journal-date cell had no grid column). The journal-date column now appears only while "Show journals" is on, and its checkbox is drawn from the theme instead of a white native box on dark surfaces (UI-ALL-PAGES-GRID-001).
- Settings search no longer lists unrelated settings for a one-character query such as "发" (a single character now matches only a setting's name, keywords and aliases, not its description), puts settings whose name matches before those matching only their description, and scrolls to a result whose control appears a moment after the tab opens, such as Developer tools (GH #706).
- Org graphs: a page you create from Search (Ctrl+K), with **Customize** for Today's sections, or by opening a page or journal that has no file yet is now edited as Org from the start. Before, until Tine next read the file, a property added to it (a block id from **Copy block ref**, a page property, a collapsed or heading flag) was written Markdown-style (`id:: …`) into the `.org` file, where Logseq and Tine show it as text instead of reading it as a property (ORG-CREATED-FORMAT).
- Unlinked References show every mention that fits the excerpt as a highlight again, and the numbered circles come back only for mentions past the excerpt, as before 0.8.0-beta.1 (GH #200; GH #556's one-highlight-at-a-time change is reverted, its bullet that opens the source block stays).

## [0.8.0-beta.4] - 2026-10-17

### Changed

- **Collapse (one level)** and **Expand (one level)** (formerly "… children (one level)") now include the block itself: collapsing folds the block once its children are all folded, and expanding a folded block first opens only the block (GH #696).

### Fixed

- Typing and deleting in a zoomed block no longer scans every block on its page, including journal and sidebar views (GH #248).
- Sticky parent bullets show the parent's rendered text (bold, links, block references) instead of raw markup, and each pinned bullet lines up with its block's own bullet instead of sitting one level to the left. They no longer cover Settings, menus or toolbars (GH #643).
- A block opened in the right sidebar is titled with its page and its parent blocks (the nearest three, after "⋯"), as in Logseq; clicking a parent shows that block in the card instead (GH #640).
- The optional block embed breadcrumb shows the embedded block's parent blocks after its page, not just the page, in the same smaller, muted style as Linked References, starting at the embedded bullet (GH #440).
- The parent-block trail above query results and Linked References shows bold, links and other formatting rendered, instead of raw text such as `**Queue**` (GH #643).
- Windows: a save made while the previous save of the same page was still replacing the file could be refused with "write target escapes graph root"; Tine now checks the page again, and only if it still cannot inspect it reports a save error, keeping the text unsaved in the window rather than calling it outside the graph (REG-WIN-WRITE-TARGET-TRANSIENT).
- A block link that starts Tine now opens its block the first time, even when the block was linked after Tine last closed; before, the first click reported the target missing and only a second click worked (GH #181).
- Search tab: ArrowUp on the first result now returns to the search box instead of jumping to the last result, and the results no longer wrap around at either end (GH #697).

## [0.8.0-beta.3] - 2026-10-17

### Added

- The Journal sections page explains what it controls and links to its Guide in the right sidebar (GH #710).
- Custom CSS can set `--tine-danger-color` to override error and destructive-action colors (UI-DANGER-THEME-CONTRAST).

### Changed

- Appearance starts with Themes and keeps fine-tuning, Custom CSS and content widths in searchable Advanced settings; numbered tab/pane and resize commands stay in Shortcuts, task carry uses the configured day count, empty Namespaces stays hidden, and Commands offers New workspace… (UI census 2026-10).
- Page and block menus group reference, embed and link copying under **Copy as ▸**; page menus omit duplicate Markdown copying and show Find in page only on mobile, sidebar item menus keep contextual actions, and references and query results use one fold toggle (UI census 2026-10).
- Upcoming is now off by default; add `{{upcoming}}` to the Journal sections page to show future journal references in that position (GH #710).
- Build: consolidate Rust integration tests into one executable per crate and omit third-party debug data to reduce linking time and disk writes.
- An Android share now opens the journal where it landed and reveals the last shared item in the batch, while keeping the Captured notice (GH #608).
- Desktop image copy offers the original graph asset file even when its preview exceeds the limit, plus a bitmap for image-only apps after validating the decoded size, including PNG headers (GH #700).
- Soft now uses EllisMorrow's refined middle-range palette, with darker light surfaces, brighter dark surfaces, warm highlights and quieter active navigation and scrollbars (GH #649).
- Tine Beta checks for updates at a fixed address on tine.page, and each Beta is published as its own release (`vX.Y.Z-beta.N`) instead of replacing the files of a moving `beta` release; older Betas still find this one (discussion #682).

### Fixed

- Chinese IME `（（` now becomes `(())` and opens block search, through ordinary input or composition; full-width selection wrapping and `《〈` block commands also match their ASCII equivalents (GH #53).
- Inline checklist and task checkboxes have larger touch targets on phones without changing their appearance or indentation (GH #691).
- Preview source clicks switch to the opened tab, preview actions keep the preview open, and **Open in new tab** confirms its background tab on desktop and mobile (GH #363, GH #705).
- Page icon saving and recovery, diagnostics, workspace and query actions use themed buttons instead of native browser bevels (UI-SW-BUTTONS).
- Settings search highlights matching Latin and Chinese text in result labels (GH #706).
- Chinese slash-menu rows show English keywords followed by Chinese glosses; English matching and inserted syntax stay unchanged (GH #107).
- Journal carry buttons appear on title-row hover or keyboard focus, and stay visible on devices without hover (UI-CENSUS-7).
- Removed the parser comparison runner from Help & diagnostics; diagnostic reports, rescan and graph verification remain available (UI-CENSUS-18).
- Alt-dragging one block from a query result or an ordinary outline bullet now inserts a saved block reference while keeping the source in place (GH #494).
- Image macros retain Copy image when previews are unavailable, and an open image viewer keeps file copy after an asset refresh (GH #700).
- Plain navigation now switches to an already-open page tab even when one route uses the page name and the other its file path, preserving the source tab (GH #711).
- Query table column choices now come from the current results instead of offering unrelated graph properties; saved choices survive changes to the results (GH #680).
- Shortcuts and shortcut recording recognize the physical Latin letter or digit on non-Latin keyboard layouts, including Cyrillic, while text input and Latin layouts keep their behavior (GH #709).
- Settings search shows only matching results instead of appending unrelated tab controls, and finds more settings and tools (GH #706).
- With "Click a block reference to zoom in" turned on, clicking a reference to a block on another page now zooms into that block; before, nothing happened (GH #708).
- Removing the last query condition restores the empty-state prompt (GH #551); Search tab selection toggles off, keeps actions above results and preserves page and block labels (GH #387).
- Tab split drop zones grow with each pane on all four sides; dropping just below its tab strip now splits above it, matching the preview (GH #499).
- All pages matches the typography of neighboring sidebar headings in English and Chinese (GH #335).
- Search view labels, validation messages and deeper query options follow the interface language, including Simplified Chinese (GH #107).
- Error and destructive-action text and error borders stay readable in every bundled light and dark color scheme (UI-DANGER-THEME-CONTRAST).
- Today's journal waits for agenda and default-query results before showing their sections, avoiding a loading flash when switching graphs (discussion #617).
- iOS: launching Tine no longer shows a red "Could not apply interface zoom." error; the interface zoom setting now applies on iOS (UI-IOS-ZOOM-TOAST-ON-LAUNCH).
- A block link can no longer fail with "Tine link target not found in any known graph" when the quick check of closed graphs misses its block: Tine fully opens the graphs it ruled out before reporting the link as not found (GH #181).

## [0.7.4] - 2026-10-16

### Fixed

- iOS: launching Tine no longer shows a red "Could not apply interface zoom." error; the interface zoom setting now applies on iOS (UI-IOS-ZOOM-TOAST-ON-LAUNCH).

## [0.7.3] - 2026-10-15

### Fixed

- Phones: query headers keep their title and view buttons readable, wrapping the buttons onto a second line instead of breaking words letter by letter (UI-MOBILE-QUERY-HEADER-WRAP).
- Android: granting All files access while opening a graph now continues straight to the folder picker; it no longer needs a second tap (UI-ANDROID-ALL-FILES-ONE-TAP).
- Phones: the left sidebar starts closed, so it no longer covers the journal after the first graph opens (UI-MOBILE-LEFT-DRAWER-STARTS-CLOSED).

## [0.8.0-beta.2] - 2026-10-15

### Added

- Plugin API 0.3 adds the `color` setting type. Tine Beta runs both 0.2 and 0.3 plugins; the plugin registry offers each Tine only the versions its plugin API runs, so an older Tine keeps the last version it accepts instead of refusing an update.
- **Today's sections page**: Customize today's sections… (hover today's journal) creates a *Journal sections* page holding today's queries and the agenda; its query blocks then decide what shows under today's journal, editable in Tine itself instead of `config.edn` (which Tine never writes and Logseq keeps using). Delete the page to return to `config.edn` (GH #605).
- Set an emoji or short text page icon from the page menu, and remove it there (GH #346).
- Optional Mandarin Pinyin and syllable-initial matching for Han page titles and aliases, preserving native-name relevance (GH #151).
- An unbound Duplicate block above (with children) command beside Duplicate below, with fresh identities, cursor following and one Undo (GH #379).
- Unbound commands for page-name-only and block-content-only search (GH #663).
- An unbound Edit selected block command, remappable to Escape, while preserving the default selection ladder (GH #428).
- Bindable commands to activate tabs 1–8 and the last tab in the focused pane; unbound by default because Ctrl/Cmd+1–9 already focus panes (GH #587).

### Changed

- Existing `{{query}}` blocks with scheduled/deadline date windows now ask to be converted to `{{tine-query}}`, preserving their date-window meaning with Undo (GH #422).
- The Linux Flatpak is built on the GNOME 49 runtime (was 48), which Tine's updated Tauri needs.

### Fixed

- Adding a block on today's journal no longer makes the results under it (Scheduled & Deadline and other queries) briefly lose their children, dates and breadcrumbs until the query reruns (UI-QUERY-RESULT-EPOCH-FLICKER).
- On Linux and macOS, shutting down, logging out, closing Tine's terminal or pressing Ctrl+C now ends Tine through its normal Quit within a few seconds, so the next launch no longer says Tine did not close cleanly (GH #701).
- Switching a query's view, grouping, columns or totals no longer rewrites the query text you wrote, such as `(todo …)` becoming `(task …)` (UI-QUERY-DISPLAY-KEEPS-AUTHORED-TEXT).
- Image copy avoids redundant PNG encoding and base64 transport and immediately shows progress (GH #700).
- Space-separated tags and page references in property values now render as separate links and agree with page tag facets and alias resolution (GH #699).
- Repeated **Expand children (one level)** presses now open the next collapsed level, until the whole subtree is expanded (GH #696).
- Search tabs support Up/Down to highlight results and Enter to open them, including sidebar, background-tab and other-pane modifiers (GH #697).
- Page embeds can fold to their page-name line with the host block's mouse or keyboard fold; the choice is saved on the host without changing the embedded page (GH #694).
- Find in page now prefills a single-line text selection and activates its first match; absent or multiline selections keep the previous query (GH #695).
- Android status and navigation bar backgrounds follow the active theme and custom CSS live, with icons chosen for contrast (GH #693).
- Query renames keep results visible, and inline query saves keep keyboard focus so Escape and Done return to the query (GH #502, GH #619).
- Android: granting All files access while opening a graph now continues straight to the folder picker; it no longer needs a second tap (UI-ANDROID-ALL-FILES-ONE-TAP).
- Phones: the left sidebar starts closed, so it no longer covers the journal after the first graph opens (UI-MOBILE-LEFT-DRAWER-STARTS-CLOSED).
- Nested inline checkboxes now indent by the same clear step as child blocks (GH #691).
- Query blocks keep their bounded box at rest, and an advanced query no longer shows the "Advanced query — ran" line until you open its View panel (GH #502).
- Pages and journals whose file has no body (emptied in Tine, 0 bytes on disk, or page properties only) can be edited again: clicking the empty bullet no longer drops the caret at once (GH #689).
- Conflict headings and choices, resting query sentences, and helper-produced interface text now follow Chinese and live language changes; the literal ratchet also follows UI helper results and displayed arguments (GH #107).
- Simplified Chinese now covers the complete interface catalog, including settings, queries, context menus and recovery dialogs (GH #107, GH #123).
- Query, sheet and date controls and document notices use the localization catalog while preserving authored query syntax (GH #107).
- Remaining Settings, page actions and page notices use the localization catalog and follow live interface language changes (GH #107).
- Cold Tine block links skip loading known graphs that cannot contain the target, while preserving graph-copy choices and missing-target errors (GH #181).
- Localized rich-text sentences share one renderer that preserves literal graph text, with clearer tags and variables for translators (GH #107).
- Interface text across the app (shell, settings, help, plugins, editor, PDF, rendering, notices) now comes from the localization catalog, so it can be translated; English wording, graph syntax and English command matching are unchanged (GH #107).
- Customize today's sections stays bound to the graph where it was clicked, and its Settings note loads without crashing or resetting the dialog (GH #605).
- Page icons in Favorites, Recent, All pages and the right sidebar follow live header edits and external file changes without reopening the graph (GH #346).
- Linked References filter chips merge each page's aliases under its canonical name, count each reference block once, and save canonical filters in Logseq's `filters::` property (GH #433). Several included chips now narrow to references carrying all of them, as in Logseq (previously any of them).
- Bullet threading highlights a continuous active ancestry in both display modes, with configurable thickness, theme-aware or custom color, and optional hierarchy colors (GH #129, [bullet-threading plugin #2](https://github.com/martinkoutecky/tine-plugin-bullet-threading/issues/2)).
- **Page previews keep page actions reachable:** use the preview header's … button after holding a mobile page link or tag (GH #655).
- **All pages in the sidebar opens the full view directly**, including from the mobile navigation drawer (GH #335).
- Scheduled/deadline query windows now save as `{{tine-query …}}` instead of Logseq syntax that silently drops the date condition (GH #422).
- Referenced journal days appear in the Journals feed without creating a file; future mentions are grouped in collapsed Upcoming above today (GH #481).
- Authored parent-relative and absolute file links can open outside the graph folder through the existing desktop file opener, with the resolved path on hover and no strike-through (GH #457).
- NEXT journal queries saved in Logseq configs now support direct journal references and exclusive date bounds; unsupported config queries show their title and a plain explanation with expandable technical details (GH #690).
- Open query date and enum controls recheck their source before saving; refused Table edits keep the typed draft, authored IDs resolve within their page, and clean host settlement avoids duplicate query reads (GH #585, GH #551).
- Query and Search actions skip changed or stale positional results after external or structural changes and refresh once changes settle; task clicks retain their graph binding, saved date comparisons reopen intact with correctly labelled operators, exports honor empty columns regardless of property case, and All pages coalesces backlink refreshes (GH #387, GH #551, GH #585, GH #653, GH #680, GH #681).
- Query blocks now rest with title, count and results, with inline editing and one accessible menu; task actions, result copy with page/date titles and hierarchy, visible column choices, relative date comparisons, bulk List folding and sortable All pages backlinks are available (GH #502, GH #585, GH #387, GH #619, GH #606, GH #680, GH #653, GH #551, GH #681).
- **Crash recovery no longer switches off on Android** ("Crash recovery is off for this graph … Permission denied"). Tine tried to sync system folders above its own app data, which Android does not allow. GH #685
- Tab drops at all four pane edges split the hovered pane, matching the drop preview even at the layout's outer edges (GH #499).
- Raw HTML iframe dimensions honor numeric HTML attributes as pixels, percentages and inline sizing without the default embed width cap (GH #54).
- Page `icon::` remains visible and editable in the page-properties block while still decorating the title (GH #346).
- Page-delete failure toasts include the known refusal or storage error through localized messages (GH #687).
- Journals startup with a daily template keeps pending work owned by the replacement view after session restoration, avoiding a spurious feed-read error; diagnostic reports also record withheld stages and typed read failures without graph content (GH #671).
- Pinyin page completion preserves native-match priority, survives autosave, follows preference changes across windows, and updates cached keys only for changed names (GH #151).
- Bullet threading's "Active ancestry only" mode now emphasizes the edited block's connectors in the accent color, as the original Logseq plugin does (GH #614).
- In-app graph and global CSS share guarded saves and safe mode; saves reconcile newer disk styles and background flushing retains recoverable conflicting drafts (GH #372).
- HTML export remembers its destination, offers Show in folder on desktop and is discoverable in the command palette (GH #616).
- macOS updates download, verify and install in place, then offer a restart; failed installations explain how to recover the previous app and offer a manual download, using Tauri 2.12.3 and updater 2.13.3 (GH #405).
- Dragging a block into an empty page in the right sidebar has regression coverage; Beta already supported the move (GH #524).
- Splitting the lower pane beneath an existing top row has regression coverage; Beta already preserved the layout (GH #499).
- Workspace and tab overflow menus open stably on hover and no longer close while crossing the gap to the menu (GH #593).
- Alt-clicking a bullet keeps its block zoom when creating a destination pane (GH #639).
- Reopening a right-sidebar page or block brings its existing card to the top, expands it and focuses it (GH #677).
- config.edn reader discards (`#_`) are accepted as legal EDN; the GH #332 `:graph-view {:layout : grid}` shape has a graph-open regression keeping pages and journals readable (GH #332).
- Journals navigation uses the same notebook icon in the sidebar and topbar (GH #673).
- Markdown horizontal rules align with the centre of their outline bullets (GH #678).
- Markdown quote and callout collapse metadata stays outside quoted content (GH #684).
- Clicking an in-block Markdown task list checkbox toggles its item without entering edit mode (GH #683).
- Android image paste can read content-URI clipboard bytes when the WebView exposes an empty file, while retaining the 64 MiB limit (GH #654); selecting text in another block on mobile opens its editor with the selection and docked formatting toolbar (GH #375).
- Mobile Search, sidebar and page-history actions are reachable from a bottom navigation row (GH #598, GH #160); holding a page reference or tag opens the shared page preview without navigating (GH #655).
- Scrolling nested outlines keeps offscreen ancestors pinned through the root, with a desktop/mobile setting (GH #643).
- The unbound **Select embedding block** command selects an embed's macro host for ordinary block shortcuts (GH #641).
- Date pickers omit the redundant apply/cancel help line (GH #667).
- Editing a code region after a soft break preserves the surrounding layout; bare references render its code cards (GH #510).
- Task-marker pages include their tasks in editable Linked References (GH #487).
- Reference headers place copy beside filter; Unlinked References has independent text and facet filters (GH #398).
- Read-only hover previews show the source title and page properties and offer source-page and block navigation (GH #363, GH #417, GH #674).
- Fine-tuning offers optional block embed breadcrumbs, off by default (GH #440).
- Favorites page block-reference rows appear in the sidebar and can be added from the block menu after saving their source ID (GH #570).
- Journal feed backlinks refresh on published feed-source edits while keeping editors inside reference results stable (GH #481).
- A page merge, rename or deletion that waited the full 10 seconds for another rename to finish could report "Couldn't confirm the merge yet; Tine keeps trying to finish it" for an operation that would never run; it now reports that another rename is still finishing and nothing changed (REG-PAGEHOST-ADMISSION-DEADLINE-RACE).

## [0.7.2] - 2026-10-13

### Added

- Windows MSIX installs show that updates come from the Microsoft Store and disable Tine's self-updater (GH #307).
- Android: Tine appears in the share sheet. Shared text, links and images become a new block at the bottom of today's journal, the same place quick capture files to, with the same "Captured to today's journal" notice. If an item can't be added yet, for example because no graph is open or saving fails, Tine keeps it and retries the next time it opens. A retry never loses the item; it can add it twice only if Tine is closed or crashes right after the journal was saved, or when an old share is reopened from Android's recent apps after Tine was closed. A share Tine can't save whole (more than 32 images, a file over 64 MiB, a non-image file, a file from Tine itself) is refused with a message instead of being saved in part (GH #608, REG-GH608-SHARE-INBOX-EXACTLY-ONCE).
- Android: long-press the launcher icon for **Today**, **Quick capture** and **Search**. A **Quick capture** Quick Settings tile (with the Tine mark) opens today's journal with an empty block ready for typing (REG-GH608-ANDROID-SHARE-TARGET). Search and quick capture open with the keyboard already up (UI-ANDROID-ROUTE-KEYBOARD).
- iOS: a **Tine** share extension saves text, web pages, links and up to five images ("Saved to Tine"), and they land at the bottom of today's journal the next time you open Tine. Pages of the open graph appear in Spotlight search; hidden pages never do. The Shortcuts app and Siri offer **Add to Tine journal**, **Search Tine** and **Open page**, and the Home Screen icon has **Today's journal**, **Quick capture** and **Search** quick actions (REG-IOS-NATIVE-INTEGRATIONS).
- Shared items are shaped like Logseq's mobile share on each platform, using Logseq's `:quick-capture-templates` from `config.edn`. On Android links become titled links, video links become `{{video}}` embeds and posts on X become `{{twitter}}` embeds; on iOS the shared text and link are kept as they are (REG-GH608-SHARE-SHAPE-OG).
- `tine://today`, `tine://capture`, `tine://search?q=…` and `tine://page/<name>` open those places in the current graph. They only navigate and never write (REG-NATIVE-APP-ROUTES).

### Fixed

- Android: the native library is aligned for 16 KB memory pages, which Google Play requires and newer Android devices can use; release builds also produce the app bundle Google Play takes.
- Representable Windows graph paths display without verbatim prefixes; stored canonical paths retain existing graph identity (REG-WIN-GRAPH-PATH).
- Cold launches from a Tine link restore the last graph before handling the link (UI-WIN-LINK-COLD-START).
- New graphs refuse Windows access to WSL1 backing rootfs folders; existing graphs warn and remain openable, with advice to use `\\wsl.localhost\<distro>\…` (UI-WIN-WSL-ROOTFS).
- Opening another graph replaces the previous graph's undismissed Guide announcement (UI-WIN-GUIDE-TOAST-ONCE).

- A page that changed on disk while you were editing one of its blocks (a Syncthing delivery, another editor) now keeps the new text and your editor stays open on that block. Before, on Windows and Android an open code block, or a block whose SCHEDULED/DEADLINE line was not yet in its usual place, could write its old text back over the change and save it, and the editor closed (UI-CARRY-RELOAD-STALE-BLUR).
- iOS (discussion #421): the folder-choice message now names both places a graph can live, On My iPhone → TineOutline and iCloud Drive → TineOutline. It said "inside On My iPhone", which read as if another app's folder there (such as Logseq's) would work.

## [0.8.0-beta.1] - 2026-10-13

### Added

- Command line on Linux and macOS: read pages (including open unsaved edits), journals, blocks and linked references, search, run queries, list pages and check the graph's owner, with text or `--json` output. Read commands use the app when it has the graph open; otherwise they start `tine serve`, which hands over when the app opens it. These commands do not edit notes. On Windows the owner endpoint is unavailable: reads and `serve` report `unsupported` and exit 5; the app still opens graphs normally. The Guide's **Command line** page explains usage and scripting output.
- Windows MSIX installs show that updates come from the Microsoft Store and disable Tine's self-updater (GH #307).
- Interface language: Settings → Appearance → **Language** offers English and Simplified Chinese (简体中文), or the system's language. It applies live in every window and the tray menu, the startup screen follows from the next launch, and the choice is remembered per device; notes are never translated. In this first step the command palette, keyboard-shortcut list and notifications' own controls are translated; the rest of the interface follows (GH #107).
- Settings → Appearance has a **Fine-tuning** section for small visual details, so they do not each become a setting of their own: how embedded blocks look (shaded box, or accent line and dot only), the underline on links to the web or a file (solid, dotted, none) and how strongly links to pages that do not exist yet stand out. Each starts at Tine's default look and has a Reset; choices are saved on this device, `logseq/custom.css` still outranks them, and **Disable custom CSS** switches them off with it. Later visual preferences are added as rows of one table (GH #610, UI-GH610-STYLE-KNOBS).
- Colored text from Logseq notes shows its color: `[:span {:style "color: red"} "x"]` (and `background-color`, `text-decoration-color`) render as written. Only those three color properties are read from `style`; layout, positioning and anything that fetches stay stripped. `==x==` and `^^x^^` highlight as before. The static-HTML export still drops `style` (GH #243, UI-GH243-COLORED-HICCUP-SPANS).
- Common Logseq advanced queries translate automatically: tagged-page name lookups with string inputs, numeric and relative scheduled/deadline windows, direct page references, and scheduled-or-deadline alternatives. Strict date bounds and page results are preserved; unsupported queries refuse whole and translatable rows beneath a result transform get a TQL suggestion. Graph-supplied code never runs (GH #628).
- Logseq journal configuration: `:default-queries {:journals [...]}` renders beneath today's blocks with independent query errors; `:feature/disable-scheduled-and-deadline-query?` hides the agenda and `:scheduled/future-days` controls its horizon. Config edits apply live (GH #223, GH #629).
- Deleting referenced blocks shows how many references are now broken, with **Undo** to restore the blocks and their ids (GH #635).
- Merging blocks with Backspace/Delete shows how many references now point to the surviving block, or broke when both blocks had ids, with **Undo** (GH #652).
- Tick a task's checkbox inside a `((block reference))`, a reference row or a hover preview to complete or reopen the referenced task on its own page, with the same undo and save as its own checkbox. A task changed elsewhere since the reference was drawn is left alone and the reference catches up (GH #518).
- Linked References: click a page's properties row (a page that links here from `tags::` or another page property) to fix its property names and values in place, with the same editor, undo and save as on that page; an Org page opens its properties panel (GH #486).
- **Move block up/down** inside an embed, Linked References or a query result moves the source block as before; when the panel cannot show where it went, a short notice says which page it moved in, with **Show** to open it (GH #641).
- Linked and Unlinked References: click a breadcrumb ancestor to show its subtree inline while keeping your place; Shift+click opens it in the right sidebar. Inline context resets when the reference group closes (GH #526).
- Android: Tine appears in the share sheet. Shared text, links and images become a new block at the bottom of today's journal, the same place quick capture files to, with the same "Captured to today's journal" notice. If an item can't be added yet, for example because no graph is open or saving fails, Tine keeps it and retries the next time it opens. A retry never loses the item; it can add it twice only if Tine is closed or crashes right after the journal was saved, or when an old share is reopened from Android's recent apps after Tine was closed. A share Tine can't save whole (more than 32 images, a file over 64 MiB, a non-image file, a file from Tine itself) is refused with a message instead of being saved in part (GH #608, REG-GH608-SHARE-INBOX-EXACTLY-ONCE).
- Android: long-press the launcher icon for **Today**, **Quick capture** and **Search**. A **Quick capture** Quick Settings tile (with the Tine mark) opens today's journal with an empty block ready for typing (REG-GH608-ANDROID-SHARE-TARGET). Search and quick capture open with the keyboard already up (UI-ANDROID-ROUTE-KEYBOARD).
- iOS: a **Tine** share extension saves text, web pages, links and up to five images ("Saved to Tine"), and they land at the bottom of today's journal the next time you open Tine. Pages of the open graph appear in Spotlight search; hidden pages never do. The Shortcuts app and Siri offer **Add to Tine journal**, **Search Tine** and **Open page**, and the Home Screen icon has **Today's journal**, **Quick capture** and **Search** quick actions (REG-IOS-NATIVE-INTEGRATIONS).
- Shared items are shaped like Logseq's mobile share on each platform, using Logseq's `:quick-capture-templates` from `config.edn`. On Android links become titled links, video links become `{{video}}` embeds and posts on X become `{{twitter}}` embeds; on iOS the shared text and link are kept as they are (REG-GH608-SHARE-SHAPE-OG).
- `tine://today`, `tine://capture`, `tine://search?q=…` and `tine://page/<name>` open those places in the current graph. They only navigate and never write (REG-NATIVE-APP-ROUTES).
- Keyboard block commands, assignable in Settings > Keyboard shortcuts and listed in the command palette, with no default key (Logseq binds none): **Copy block refs of the selected blocks** (GH #576), **Paste as link** (GH #448), **Duplicate block below (with children)** (GH #379), **Insert child block** (GH #634), **Collapse children (one level)** and **Expand children (one level)** (GH #525), and **Search for the selected text** (GH #633).
- The Ctrl/Cmd+Shift+V "paste as plain text" key is now listed in the shortcut reference and the Guide (GH #513).
- Right sidebar: each item has a ⋯ menu with **Close**, **Close others**, **Close all**, **Collapse**/**Expand**, **Collapse others**, **Collapse all**, **Expand all**, and **Open as page** for a page item, as in Logseq (GH #462).
- Settings → **Graph** shows the open graph's folder, with **Show in folder** on desktop to open it in Finder, File Explorer or your file manager. The graph menu's right-click **Show in folder** does the same for any remembered graph (GH #447).
- A link to a file by its path in the graph, such as `[report](files/report.pdf)`, `[report](../files/report.pdf)` or Org `[[file:../files/a.txt][a]]`, opens that file on desktop, read from the graph folder as Logseq does. A link whose path points outside the graph folder, including an absolute path, is shown struck through and is never opened (GH #457).
- Find in page can replace: the arrow at the left of the find bar opens **Replace with**, with **Replace** (the highlighted match) and **Replace all** (every match on the page you opened Find in, as one Undo step). It edits the text you see, as typing would, so link addresses and hidden properties are never changed (GH #208). Find in page is also in each page's **⋯** menu, so phones can open it (GH #338).
- **All pages** view: the sidebar's All pages section now ends in **Open the full list…**, which opens every page of the graph in the main pane as a scrolling table (a graph of tens of thousands of pages stays quick: only the visible rows are drawn). It opens with the most recently changed pages first and shows each page file's **Updated** time (one read when the view opens; nothing is stored). Sort by name, by updated time, or journals by day; filter by name; tick **Show journals** to include daily pages. Rows open with the usual click, Shift-click, Ctrl/Cmd- or middle-click and Alt-click gestures. Created and backlink-count columns, multi-select and delete are not part of this view yet (GH #335).

### Changed

- YouTube timestamps seek the matching video across panes and the right sidebar, or the last played video when no preceding embed identifies one; with no playback history they keep Logseq's preceding-player fallback.

- Links to the web or a file are underlined (as in Logseq) while links to pages are not, so the two kinds read differently at a glance. The line is the new `--tine-external-link-underline` token (GH #430, UI-GH430-EXTERNAL-LINK-UNDERLINE).
- Links to pages that do not exist yet are easier to read: a dimmed link tint instead of pale grey, still dotted, now at least 4.5:1 contrast on the built-in light and dark palettes. Restyle it with the new `--tine-missing-page-color` token (GH #432, UI-GH432-MISSING-PAGE-LINK-READABLE).
- Arrows and dashes (`->`, `<-`, `=>`, `--`, `---`) now show as you typed them, as in Logseq. **Typographic replacements** in Settings is off by default; a device that never chose keeps the typed characters, and one that had relied on the old default (nothing was stored) needs to pick **On (while reading)** again (GH #583, UI-GH583-ARROWS-RENDER-AS-TYPED).
- Saving moved into one background page host per graph: every edit is saved as you type, from any window, and keeps saving after the page closes. If a file changes on disk while you have unsaved text on that page, the page shows a comparison where you keep your edits or take the disk version, block by block. Unsaved text survives a crash: the next start puts it back on its page, saves it, and names each recovered page; it is never written over a file that changed meanwhile. Closing the last window while a page still cannot be saved reopens the graph and names those pages instead of quitting. Switching graphs waits until a running rename finishes.
- A conflict over a page whose file was deleted on disk offers **Use disk version** (accept the deletion) and **Keep mine** (recreate the file) directly in the conflict bar (GH #541).

- **Create a new graph** asks for its name, suggesting `notes`, then `notes-2`, and so on when taken. The graph is always created in a named child folder; invalid names and nonempty existing folders show an inline refusal so you can choose another name (GH #621).

- Security: updated HTML sanitizers and desktop updater TLS dependencies, plus compatible dependency fixes from the review in discussion #564.

- Queries: a bare `(task)` or `(priority)` in a `{{query}}` now adds no condition, as in Logseq, instead of meaning TODO/DOING/NOW/LATER or A/B/C; `(task)` alone, like an empty `{{query}}`, shows nothing. A note on such a query explains this and offers **Open tasks** (every unfinished marker, including WAITING, WAIT, STARTED and IN-PROGRESS), **Any task** or **A, B or C**, which rewrite the query with explicit markers. Queries with explicit markers are unchanged (GH #422).
- Tabs are wider by default: they stretch to fill the strip up to 260px and share it evenly down to 144px before the strip scrolls (GH #529).
- A zoomed tab whose block is not loaded yet (a background tab after a restart) reads "Page › …" instead of repeating the page's own tab name (GH #528).
- Dropping a dragged tab anywhere on a pane's tab bar, not just beside a tab, puts it last in that pane (GH #527).
- The right sidebar can be dragged up to 70% of the window (it was fixed at 800px), keeping at least 360px for the main pane; keyboard resizing follows the same limit (GH #521).

### Fixed

- Android: the native library is aligned for 16 KB memory pages, which Google Play requires and newer Android devices can use; release builds also produce the app bundle Google Play takes.
- Linkable page-property values, including Org aliases and graph-configured comma-separated properties, appear in page-reference queries and Linked References (Kalem parity).

- Org headline tags now appear in page-reference queries and Linked References (Kalem parity).
- Advanced `page-property` queries return the bound pages; queries for blocks on those pages keep returning blocks (Kalem parity).
- Backlinks and queries now include references through namespace children, matching Logseq.
- Template insertion and new-journal templates preserve each block's saved collapsed state (GH #670).
- Following a PDF backlink navigates once and leaves scrolling free; following the same target again still navigates to it (GH #672).
- Page and tag autocomplete preserve authored alias casing and offer matching aliases alongside their page (GH #675, GH #676).

- Representable Windows graph paths display without verbatim prefixes; stored canonical paths retain existing graph identity (REG-WIN-GRAPH-PATH).
- Cold launches from a Tine link restore the last graph before handling the link (UI-WIN-LINK-COLD-START).
- New graphs refuse Windows access to WSL1 backing rootfs folders; existing graphs warn and remain openable, with advice to use `\\wsl.localhost\<distro>\…` (UI-WIN-WSL-ROOTFS).
- Opening another graph replaces the previous graph's undismissed Guide announcement (UI-WIN-GUIDE-TOAST-ONCE).

- Links to other apps' URL schemes, such as `zotero://`, `obsidian://` or `shortcuts://` on iOS, open in that app after a prompt that shows the whole link, instead of failing with "unsupported url scheme". Web, mail and `file:` links open as before, and `javascript:`/`data:` links never open (GH #503).
- A page's `icon::` now also shows in the left sidebar's Favorites (in place of the star), Recent and All pages lists and on the right sidebar's page items, as in Logseq; before it showed only on the page title and in links to the page (GH #346, UI-GH346-PAGE-ICON-SURFACES). Image icons are not part of this change.
- Linked References filter chips are listed alphabetically instead of by count (GH #433).
- Page embeds show the embedded page's name above its blocks, and the blocks line up with the surrounding outline on desktop and phone (GH #439).
- Unlinked References highlight one mention at a time. The numbered circles move the highlight within the block without leaving the page, the highlighted mention opens the page at that spot, and the bullet opens the block (GH #556).
- A page that changed on disk while you were editing one of its blocks (a Syncthing delivery, another editor) now keeps the new text and your editor stays open on that block. Before, on Windows and Android an open code block, or a block whose SCHEDULED/DEADLINE line was not yet in its usual place, could write its old text back over the change and save it, and the editor closed (UI-CARRY-RELOAD-STALE-BLUR).
- Graph settings: when `logseq/config.edn` disappears while a graph is open (iCloud offloading it, a sync tool replacing it), Tine keeps the settings it read, as Logseq does, instead of switching to the defaults. Before, namespace pages could show as `xxx___yyy` and new ones were written under Logseq's old file names. A graph whose `config.edn` is still in iCloud and not downloaded opens read-only rather than with guessed settings (REG-OG-CONFIG-VANISH-KEEPS-FORMAT).
- Journals: Logseq's default NOW query from `config.edn` runs, ordered by priority with unprioritised tasks last, instead of showing a "query not run" notice; its `:result-transform` is the one Tine recognises. Default journal queries with no results now show nothing, as in Logseq (REG-OG-DEFAULT-NOW-QUERY).
- Block text stays visible immediately after applying a deadline or scheduled date; open editors resize after programmatic content changes (GH #668).
- Query results keep an edited block in place until editing finishes, so replacing TODO with CANCELED can complete and save normally (GH #659).
- Linked and Unlinked References, block reference panels, embeds and routed query results refresh membership after settled edits through one shared lifecycle (GH #660).
- Linked and Unlinked References, their page groups, and query headers use the same collapse triangle size and alignment (GH #658).
- Calendar keyboard focus uses a visible accent-colored outline in light and dark themes, including Soft (GH #596).
- Page and tag completion closes when you click or move the caret out of the link you were typing. Before, the popup stayed open, Arrow keys went to it, and Enter rewrote the earlier link (UI-OG-AUTOCOMPLETE-CLOSE-OUTSIDE).
- Internal: asset reads require an explicit byte limit at the IPC and backend boundaries, preventing an omitted limit from buffering an entire file (L-1).
- Children nested under a page-properties block stay reachable for deletion or moving into the outline; repaired pages save normally, and Tab no longer nests the first body block under a transient page header (GH #638).
- New graph messages describe whether the graph opened, was already open, or was created but could not be opened; the last case names the folder and offers Open graph to try again (GH #621).
- Android: choosing a cloud provider folder now explains that Tine needs a folder on the device's own storage and suggests syncing to a local folder, then opening it (GH #630).
- A block opened in the right sidebar now shows its source page name in the header (GH #640).
- Outline editing (GH #632): Tab and Shift+Tab indent and outdent blocks starting with a Markdown list marker when the caret is on the first body line. List items on later lines keep their in-block indentation.
- Embeds (GH #642): Enter at the end of a collapsed embed creates a sibling after its host, including at the end of a page, without changing the embedded source. Undo removes the new sibling.
- iOS (discussion #421): the folder-choice message now names both places a graph can live, On My iPhone → TineOutline and iCloud Drive → TineOutline. It said "inside On My iPhone", which read as if another app's folder there (such as Logseq's) would work.

## [0.7.1] - 2026-10-08

### Changed

- Security: updated HTML sanitizers and desktop updater TLS dependencies, plus compatible dependency fixes from the review in discussion #564.

## [0.7.0-beta.3] - 2026-10-08

### Added
- Linux: each Beta release now includes an installable **Flatpak** bundle, `Tine-Beta_<version>_x86_64.flatpak` (`flatpak install --user` the downloaded file). It uses the Beta identity (`page.tine.TineBeta`), so it installs beside a stable Tine Flatpak with its own data, includes the library the system tray needs, and is updated by installing the next bundle by hand (its update notice offers the download instead of trying to install in place). The release workflow builds it with the other platforms and a failed Flatpak build blocks the release.
- Desktop: optional system-tray icon. Settings → Appearance adds **Show Tine in the system tray** (menu: Open Tine, Quick Capture, Quit), **Minimize to tray** (minimizing the main window hides it instead of leaving it in the taskbar) and **Start minimized to tray** (launch with the main window hidden, graph already loaded). All three are off by default; closing the main window still quits; a desktop without a tray host keeps the window shown and says so in Settings, and a tray host that disappears while Tine runs brings the hidden window back (GH #625, UI-OG-GH625).
- Desktop: **Open in new window** opens a page in a separate OS window (page right-click menu, the page title's ⋯ menu, or the command palette's **Open current page in new window**). Each window has its own tabs, splits and back/forward history, and no sidebars; edits save and undo exactly as in the main window, closing a window from its title bar keeps text typed just before, and open windows (up to 8) come back at the next launch. Switching graphs closes them. Documented in Workflows > Keep context visible (UI-OG-MULTIWINDOW).
- Theming (GH #610): a documented set of **`--tine-*` tokens** for `logseq/custom.css`: `--tine-embed-bg`, `--tine-embed-accent`, `--tine-bullet-color`, `--tine-bullet-size`, `--tine-tag-color`, `--tine-highlight-bg`, `--tine-content-width`, `--tine-content-width-wide`, `--tine-page-title-size`, `--tine-font-size`, `--tine-content-font`, `--tine-mono-font` and `--tine-editable-font`. Each starts unset (declared under `:where(:root)`, so a plain `html { --tine-...: ... }` or `:root { ... }` rule in custom.css wins), nothing looks different until you set one, and Logseq's `--ls-*` colors keep working unchanged. The font tokens also apply under the editorial page Style preset, and `--tine-mono-font` reaches every monospace surface (code blocks, org timestamps, inline code, editors, diagnostics). The contract (`docs/contracts/theme-tokens.md`) promises that removing or renaming a token gets a **Changed** entry here, and a guard test fails when a documented token is missing from the CSS or a `--tine-*` name ships undocumented.
- Guide (GH #610): a new page, **Customize Tine's look**, covers where `logseq/custom.css` lives, theme versus custom.css precedence, the token table, ten copy-paste recipes (remove the embed shade, change bullet color, wider content, a different font, and more) and how to find what styles an element.
- Settings → Appearance → **Custom CSS** (GH #610): **Edit custom.css** (desktop) creates the file with a commented starter if the graph has none and opens it in your editor; saving it re-applies it live in the open window, with no restart and no reopening the graph (every platform with a file watcher, no new polling); **Disable custom CSS** is a session-only safe mode so a broken stylesheet can always be recovered from; **Developer tools** (desktop, also Ctrl+Shift+J, Cmd+Shift+J on macOS) opens the inspector to see what styles an element (opened and closed again on a release build under Linux; **Disable custom CSS** is also in the command palette, so it stays reachable if a stylesheet hides Settings). **Edit custom.css** opens the file with your system's default app for `.css` files, which may not be a text editor; choose one there. If a live re-read fails, the previous stylesheet stays applied and Tine retries once before it says so; a failure at graph open applies none.
- Theme gallery (GH #649): **Soft**, a medium-brightness palette. Light mode is a warm medium-light neutral and dark mode a neutral medium-dark; the whole surface system moves together (page, sidebars, tabs, menus, code blocks, borders, hover and selection, text) and every text color stays at or above 4.5:1 contrast, including text on accent-filled labels and buttons, links on the selection overlay, muted text on tertiary surfaces and the bullet and checkbox markers (3:1), checked by a test computed from the palette. Accent-filled labels read their text color from a new `--on-accent` token that only Soft defines, so the stock themes look the same.

### Changed

- Queries (GH #651): the Guide now says why a task nested under another matching task has no row of its own in the Table, Board or result count. Tine follows Logseq's rule, a match is dropped from the top level only when its immediate parent also matches (the List shows it inside that parent), and a match under a block that does not match, such as after narrowing the query so the parent stops matching, is its own row. Pinned for every presentation by a store test and a real-app journey; no behaviour change.

### Fixed

- Android (GH #654): the copy button on an image (on the picture itself and in the full-screen view) always answered "Couldn't copy the image", because the system clipboard plugin Tine used cannot put an image on the Android clipboard. Tine now stages the picture in its cache and puts it on the Android clipboard through the app's own file provider, which is how Android apps share images. What could not be checked without a device is whether pasting that clipboard image into a block adds it as a picture on every Android version (UI-OG-GH654).
- Opening pages: a single page whose properties were followed by a blank line and then a `#+` directive (for example `title:: X`, a blank line, `#+description: y`, or an Org file-level property drawer before `#+title:`) made every link and tag fail with "Couldn't open this page: task N panicked with message \"byte range starts at N+1 but ends at N\"" and left `[[` completion with no pages. Such pages now open and keep their title, and a page whose title cannot be read no longer stops the rest of the graph from loading (GH #644, REG-OG-GH644).
- External edits: a page changed on disk (by Syncthing, Dropbox or another editor) stayed stale while one of its blocks was open in the editor, which includes leaving Tine for another app with the caret still in a block; it updated only after you pressed Escape or navigated away and back, and typing into the stale block then raised a conflict. The page now updates in place and the editor stays on the same block (found by its `id::`, else by its place in the outline), with the caret kept; if the change deleted that block the editor closes. A change still waits while text is being composed with an input method, and a different file taking the page's name is still refused while you edit (REG-OG-RELOAD-WHILE-EDITING).
- macOS (GH #650): Beta builds are now Developer ID signed and notarized, so macOS no longer refuses to open them with "Apple could not verify…". The Beta release workflow's macOS lane now signs the universal app and DMG, notarizes it, and independently checks the signature, the stapled notarization ticket and Gatekeeper acceptance before the build can be assembled; it fails if a signing secret is missing. Stable builds were already signed.
- Saving: a page whose unsaved text already matched the file on disk (for example because a sync tool delivered the same text) counted as saved without making that file durable, and its crash-safe copy was dropped; a power cut right after could lose the text. Such a save now flushes the file to disk before counting as saved (REG-OG-G26-EQUAL-BYTES-DURABLE).
- Crash-safe copies: when the store of crash-safe copies for a graph could not be read, Tine moved it aside (keeping its bytes) and started an empty one without saying so. It now shows a sticky error naming where the old file went (REG-OG-G37-DRAFT-STORE-SET-ASIDE-REPORTED).
- Desktop: quitting while several windows are open no longer exits before every window has saved. Previously, a window that finished closing first (for example a main window with no graph open) could end the app while another graph window was still writing its last edit (UI-OG-GH625).
- Linux release checks: the multi-window change had made the main window the second window the app creates (after Quick Capture), so WebDriver-driven journeys drove the hidden capture window and 35 of 45 catalog journeys failed; main is created first again. The tray journey's own D-Bus session bus now listens on a filesystem socket so it can connect on Ubuntu runners (REG-OG-CATFIX-MAIN-FIRST, REG-OG-CATFIX-TRAY-BUS).
## [0.7.0] - 2026-10-08

Tine 0.7.0 makes the Tine Beta line stable. It is Tine Beta 0.7.0-beta.2 (the
two Beta sections below list everything it changed) plus the three fixes in
this section. Your settings, graphs and sessions carry over from 0.6.x. The
new Beta features since beta.2 (Flatpak, tray icon, Open in new window, custom
CSS theming) stay in Beta for now.

### Changed
- Stable Tine is now built from the Beta line: plain Markdown/Org files are the only storage, with no on-disk search index to build or repair. Beta keeps its separate app and update channel and continues with 0.7.x betas.

### Fixed
- Opening pages: a single page whose properties were followed by a blank line and then a `#+` directive (for example `title:: X`, a blank line, `#+description: y`, or an Org file-level property drawer before `#+title:`) made every link and tag fail with "Couldn't open this page: task N panicked with message \"byte range starts at N+1 but ends at N\"" and left `[[` completion with no pages. Such pages now open and keep their title, and a page whose title cannot be read no longer stops the rest of the graph from loading (GH #644, REG-OG-GH644).
- External edits: a page changed on disk (by Syncthing, Dropbox or another editor) stayed stale while one of its blocks was open in the editor, which includes leaving Tine for another app with the caret still in a block; it updated only after you pressed Escape or navigated away and back, and typing into the stale block then raised a conflict. The page now updates in place and the editor stays on the same block (found by its `id::`, else by its place in the outline), with the caret kept; if the change deleted that block the editor closes. A change still waits while text is being composed with an input method, and a different file taking the page's name is still refused while you edit (REG-OG-RELOAD-WHILE-EDITING).
- Android (GH #654): the copy button on an image (on the picture itself and in the full-screen view) always answered "Couldn't copy the image", because the system clipboard plugin Tine used cannot put an image on the Android clipboard. Tine now stages the picture in its cache and puts it on the Android clipboard through the app's own file provider, which is how Android apps share images. What could not be checked without a device is whether pasting that clipboard image into a block adds it as a picture on every Android version (UI-OG-GH654).

## [0.7.0-beta.2] - 2026-10-05

### Added
- Added open-only `tine://` graph, page and block links, with Copy link actions and lazy stable graph identity (GH #181).
- Code blocks show line numbers and a language label; Settings → Appearance offers one device-wide wrap preference shared by reading and editing (GH #474).
- Beta releases now include the experimental Windows 32-bit installer and portable ZIP, with manual updates as on stable (GH #275).
- Guide page **Reference/Tine query model**: every way a query's answer can differ from Logseq's, and why — the "find more, never less; browsing never writes" rule, the one exception, what Tine refuses, and how Tine 0.6 differs (GH #422).
- Added TQL `parent`, `ancestors`, and unbounded `descendants` relations with `any`, `none`, and `every` quantifiers (GH #551).
- `/Date picker`, `/Tomorrow`, and `/Yesterday` insert journal date links in the graph's configured title format (GH #485).
- Wide Markdown, Org, query and sheet tables now use free space on both sides of the text column before scrolling at the pane boundary (UI-OG-QBG-TABLE-BLEED).
- Added remappable, initially unbound commands to grow/shrink either sidebar width (GH #425) and open a persistent search tab directly (GH #437).
- Truncated left-sidebar page titles now show their full title on hover; fitting titles stay quiet (GH #563).
- Touch gestures on a phone (GH #492, GH #501): swipe a block right to indent it, a short way left to outdent it, or a long way left to select it and open its action menu; swipe in from the left edge to open the left drawer (a mostly-vertical swipe is ordinary scrolling and does nothing); on iOS the same edge swipe goes Back when there is something to go back to, following your finger and snapping back if you let go early; and the image viewer takes pinch-to-zoom, double-tap zoom, drag-to-pan, a sideways swipe between the page's images and a drag up or down to close (modelled on Logseq's PhotoSwipe viewer: a tap shows or hides the buttons instead of closing, a new × button closes, and dragging a zoomed image past its edge turns to the next image). Swiping is off while typing, in tables, code, queries, drawings and media, and with more than one finger. Logseq's `:mobile {:gestures/disabled-in-block-with-tags [...]}` setting in `config.edn` also turns the block swipe off in any block that references a listed page, and in the blocks nested under it. Documented in Reference > Platforms and mobile.
- Windows: the diagnostic report now records whether Windows Defender real-time protection is on (`windowsDefenderRealtime`: on, off, unknown or not-applicable; a flag only, never a path). When a graph's first open is slow and real-time protection is on, a one-time notice per graph says so and offers **Add an exclusion for this graph folder**, which asks for administrator approval and only then runs `Add-MpPreference -ExclusionPath`; nothing changes without that click, and a declined or refused attempt is reported (GH #623).
- Settings → Help & diagnostics: the diagnostic report now carries launch timings (listing, file dates, reading vs parsing, index build, ready), recent full rescans and saves, and statistics-only graph-shape numbers (sizes and quantiles, never names or text), so a slow graph can be diagnosed without sharing it; **Rescan graph** forces a full rebuild: it ignores every remembered file date, size and checksum, re-reads and re-parses every file, and rebuilds the page, link and search state without blocking the app or touching what you are editing, then shows when it finished; the quick check on returning to the window is unchanged (GH #623).
- Query sheet, from hestratos's design list (GH #619, UI-OG-GH619-*): the Task field has **Any status** (writes every task marker OG knows) and a new **In a journal page** condition (writes `(between -2000y +2000y)`, which Logseq reads as journal-only); a condition can be dragged into another group and a group left with one condition dissolves; the query text is hidden behind an **Edit as text** toggle that is remembered across restarts (stored in the app settings, not localStorage); results show and follow your edits inside the open sheet before you save (debounced, latest answer only); page results show the page's own properties and a pencil that edits them through the page's property panel; and the Find menu has **Pages and blocks**, showing both answers with Pages above Blocks (the sentence reads *Pages and blocks where …*, the Blocks section follows your List/Table/Board choice, a sample that cuts a section short says so, and the open sheet previews both), stored as `tine.result-kinds:: pages-and-blocks` which Logseq ignores.
- Settings → About: **Check for updates automatically** can disable startup update checks and notifications on this device; manual checks remain available (GH #618).

### Changed
- Large outlines window offscreen block shells, speeding page open, revisit and cleanup while retaining editing and navigation (GH #623).
- Android Back follows the one Back ladder used everywhere (GH #492): it dismisses an open dialog, menu or image first, then closes an open drawer, then steps back through page history, and exits only at the root; a failed exit keeps the screen shield up and the next Back retries only the exit.
- Launch: Tine reopens a graph from a checkpoint of its last state in app data, then checks every file's date and size and rereads only what changed before the graph is ready; the checkpoint includes remembered query and backlinks answers, and is written about a minute after editing pauses (at most every 5 minutes), or 5 seconds after a launch that had none (GH #623).
- Query sheet rows no longer say *advanced* for anything the builder wrote, and Scheduled/Deadline/journal date ranges read as Scheduled, Deadline or journal date instead of *Between dates* (GH #619, UI-OG-GH619-NO-ADVANCED).
- REG-OG-P12B-PAGE-HEADER: A Markdown page header is now exactly the leading properties the parser accepts, so a no-space `key::value` line is page text rather than a property, in the editor, page promotion on save and alias lookup alike.
- REG-OG-P12B-FENCES: Fence-aware editing (property and language autocomplete, code-body editing, calc blocks, hidden metadata) follows Logseq's parser instead of CommonMark: any fence run closes a fence, whatever its length.

### Fixed
- Text you type while Tine is still writing an earlier version of the same page now keeps its crash-safe copy when that earlier write lands, until the text itself is saved; before, a crash in that moment could lose it (REG-OG-DRAFTRISK-MS).
- When a page file that briefly disappeared (an editor's save-by-rename, a sync gap) comes back unchanged, the edit Tine held for it keeps its crash-safe copy until it is saved again (REG-OG-DRAFTRISK-LIFT).
- A sync client delivering back exactly the text you are editing (often Tine's own earlier write) no longer raises a conflict; Tine adopts the file and still saves your text (REG-OG-DRAFTRISK-EQUAL-BYTES).
- An edit typed while another graph is opening is no longer lost if Tine cannot store its crash-safe copy: the switch waits for that copy, and if the store refuses it the text stays in this window under Review unsaved with an error that says so (REG-OG-DRAFTRISK-SWITCH).
- When Tine cannot store a crash-safe copy of a page, every such page is now named in its own error; before, only the first one was (REG-OG-DRAFTRISK-REFUSED).
- Opening a graph that is already open in another window can no longer freeze the app when another window opens or closes at the same moment (REG-OG-C5-FLOW3-DEADLOCK).
- Toggling typography, changing the journal title format or renaming another page while a save is in flight no longer loses track of that save: a successful save no longer makes your next edit conflict with Tine's own write, and a failed save stays unsaved and is reported (REG-OG-C5-FLOW3-SAVE-EPOCH).
- Saving a page, changing a setting, storing a draft, importing an asset or resolving a sync conflict no longer freezes the window while the write waits for the disk; repeated writes still land in the order you made them (REG-OG-C5-FLOW3-SYNC-WRITES).
- A damaged or replaced settings, session or workspaces file, or a plugin manifest or module that is a pipe or device, is read with a size limit and never waits on a writer; an opener or external editor that was launched is always reaped (REG-OG-C5-C2-APPDATA-READ). A page whose property header the parser cannot read now says so instead of silently showing ordinary text (REG-OG-C5-C2-HEADER-READ).
- The Guide now matches the query sheet and the conflicts list: `/query` opens the condition list (press **+ Add condition** for the field chooser), the query text is behind **Edit as text**, a condition can be dragged into another group, scheduled and deadline ranges are written as Logseq `(between scheduled …)`, and the conflicts list is described with its launch cache; the repeated Code blocks tip is one paragraph (REG-OG-C5-G-GUIDE-TRUTH).
- A tine:// block link keeps the block id exactly as written and opens the page that actually holds the block, also when two files share a page name (REG-OG-C5-O-DEEPLINK).
- Late results no longer land on the wrong surface: the first-load flag, the About tab, Make a template, graph verification, Guide navigation, follow link, reference evidence and the home page each ignore a completion that arrives after their view was retired (UI-OG-C5-O-OWNERS). Journal-template and native-frame preference writes are applied in order and a failure is always shown (UI-OG-C5-O-PREFS); dragging or overtyping in a sheet no longer leaks listeners or writes into another editor (UI-OG-C5-O-SHEET).
- A failing clipboard or opener helper is no longer reported as a successful copy and is always reaped (REG-OG-C5-O-CLIPBOARD). An unreadable graph asset, a failed crash-safe draft write or removal, a failed PDF-notes refresh, an export preview or sheet export read, a logbook entry and a task marker that cannot be parsed now show a sticky error instead of failing silently (REG-OG-C5-O-ASSET-READ, UI-OG-C5-O-FAILURES).
- A fenced `public:: true` example no longer publishes a page and a fenced `public:: false` example no longer vetoes a real public page; the static export hides the same property chips as the app (including `:block-hidden-properties`); page embeds and published links find their page by the same Unicode identity the store uses (REG-OG-C5-R-PUBLIC-FENCE, REG-OG-C5-R-HIDDEN-PROPS, REG-OG-C5-R-IDENTITY).
- An Org page now prints and publishes as Org instead of being rendered as Markdown, and printing one page no longer rescans the whole graph directory (REG-OG-C5-R-ORG-RENDER, REG-OG-C5-R-PRINT-COST); the app's task checkbox, ordered-list key and property facets now share one definition with the export (REG-OG-C5-R-FACET-TWINS).
- Sidebar, breadcrumb and reference labels hide exactly the property, planning and drawer lines the parser recognised (UI-OG-C5-R-VISIBLE-BODY); a published site lists only real block-reference referrers, reports a missing asset as an error, and refuses an oversized snapshot or asset instead of loading it (UI-OG-C5-R-PUBLISHED-READS).
- A tag written with spaces (`[[big idea]]`) is one tag in sheet formulas, table cells and board cards instead of being split into one tag per word (REG-OG-C5-Q-MULTIWORD-TAG).
- Copy and Export now expand a `{{tine-query …}}` macro into its result blocks like a `{{query}}` macro, instead of leaving the macro text (REG-OG-C5-Q-EXPORT-TINE-QUERY).
- A `#+BEGIN_QUERY` block whose raw text ends with a line ending, or uses CRLF delimiters, is now recognised as a query in the editor exactly as the native renderer already did (REG-OG-C5-Q-BEGIN-QUERY-TWIN).
- A `tine.col-aggregates` value with spaces after the equals sign (`cost = sum`) is now recognised by the Display editor as the engine already reads it, instead of being treated as foreign text and duplicated on the next edit (REG-OG-C5-Q-COL-AGG-TWIN).
- Saving a page no longer re-walks every alias in the graph for each remembered backlinks answer, and an authored alias still appears in the quick switcher under its own spelling on its owning page (REG-OG-C5-Q-ALIAS-EDGES).
- A query with a now bound (for example created_at between -1d and now) is recomputed on each run instead of repeating a stale answer for the rest of the day (REG-OG-C5-Q-MEMO-NOW).
- Copying or exporting a block query result now includes the page-properties row when the query matched it, instead of reporting it as omitted (REG-OG-C5-Q-EXPORT-HEADER).
- Editing a page so it gains a property that many pages already have no longer copies the whole list of those pages in the query index (REG-OG-C5-Q-POSTINGS-COST).
- A used_as_tag query's remembered answer now counts its tag-key set toward the memory budget (REG-OG-C5-Q-MEMO-TAGSET).
- Quick-switcher page search with more candidates than slots no longer evicts a better name match in favour of a content match (REG-OG-C5-Q-PAGE-HEAP-ORDER).
- Asking why a query with thousands of conditions returned nothing no longer builds a quadratic explanation plan; queries over 64 conditions are explained as one whole condition (REG-OG-C5-Q-EXPLAIN-COST).
- A property condition written with two keys, or with a nested group around its key, is no longer evaluated as if the extra key or condition were not there; the query builder reads property conditions with the same rule as the engine (REG-OG-C5-Q-PROPS-READER-TWIN).
- A property column named in a legacy query table's `query-properties::` now finds the engine's key when the name has a space or a non-ASCII capital, matching how Tine stores property keys (REG-OG-C5-Q-KEY-NORM-TWIN).
- The 128-level nesting limit on opened pages now follows the parser's own rule for where a code fence closes, so a very deep outline placed after a short fence closer can no longer slip past the limit (REG-OG-C5-Q-FENCE-DEPTH).
- A query for scheduled or deadline blocks no longer matches a block that only shows the `SCHEDULED: <date>` / `DEADLINE: <date>` syntax inside a code fence or after a longer word such as `UNSCHEDULED:` (REG-OG-C5-Q-PLANNING-TEXT).
- A query's `like ... escape 'c'` clause is now applied instead of silently ignored (a pattern such as `'100!%' escape '!'` matches a literal percent sign); an escape that is not one character is reported (REG-OG-C5-Q-TQL-ESCAPE).
- The query builder's date-range preview now resolves a typed bound exactly as the query engine does: `-7D` is no longer previewed as a date, `2026_01_05` and `2026-1-5` now are, and offsets past 10,000 years or a month clamp in year 0 no longer disagree (REG-OG-C5-Q-DATE-TWIN).
- Clicking a query table column header now sorts only the view you are looking at. It no longer rewrites the query block and its display properties; a saved sort is still set from the query's sort control (UI-OG-C5-Q-HEADER-SORT).
- A query row switched off with `-- ` no longer invalidates the whole query when it holds an unquoted relative date, a stray `@page`/`@block` or another refused shape (REG-OG-C5-Q-TQL-DISABLED).
- Searching for a page alias (Ctrl+K and the page autocomplete) lists the page that owns the alias once, with an "aka" hint, and no longer also lists a separate page named after the alias when that text is referenced elsewhere; ASCII and fullwidth comma alias lists both work (GH #623, GH #353; REG-OG-GH623-ALIAS-353).
- Trashing an image from its hover action no longer fails with "asset is referenced; refresh the orphan inventory": the block is saved without the image first, then the file moves to the trash. A file other pages still use is kept and you are told so instead of getting an error (GH #623; UI-OG-GH623-TRASH-ASSET, REG-OG-GH623-TRASH-REFERENCED).
- An advanced query is refused for a `:result-transform` only when it declares one (a title, string, comment or discarded form that mentions the word no longer blocks it), and a BEGIN_QUERY block that declares a transform now shows the "clauses Tine cannot run" refusal instead of silently running without it (REG-OG-C5-Q-RESULT-TRANSFORM).
- Saving a page no longer fails with "refusing to move page-header property into outline content" when a code block shows `key:: value` syntax; the guard asks the parser which lines are properties (REG-OG-C5-Q-REFUSAL1).
- A PDF link into a nested assets folder (`../assets/nested/report.pdf`) opens that PDF, not a same-named one in the assets root, and highlights made in it are saved under the nested PDF's own page and sidecar; opening the PDF from a highlight's page does the same (UI-OG-C5-P6-PDFLINK).
- Image `{:width ...}` / `{:height ...}` metadata is read as EDN, so a quoted title that contains `:width 999` no longer sets the image width (UI-OG-C5-P6-IMAGEMETA).
- PDF Find shows an error and clears stale results when a page cannot be read, and closing Find or changing the query stops a pending search from moving the reader (UI-OG-C5-P6-FIND); a PDF text layer that finishes after its page was re-rendered or the reader closed no longer installs, and a failed text render shows the PDF error (UI-OG-C5-P6-TEXTLAYER).
- A rejected native window request (minimize, maximize, close, resize drag) now shows an error instead of failing silently, and a resize listener registered after the window chrome was removed is released (UI-OG-C5-P6-WINDOW).
- A Favorites (or other) settings edit no longer deletes an unrelated `config.edn` setting when an earlier entry's value is the same keyword; config keys are found only at key positions (REG-OG-C5-L01-S1).
- Saving a PDF highlight keeps `file::`/`file-path::` example lines inside a code fence at the top of the annotation page; a failed cleanup of a leftover legacy sidecar, page or area image is now logged instead of silent (REG-OG-C5-L01-S2).
- The Favorites page now recognises a favorite the way the parser reads it: links with `]` in the name, links with a block property, and Org links are kept, and asset links are no longer mistaken for pages (REG-OG-C5-L12-FAV-LINK).
- Switching graphs right after Tine recovered an interrupted Favorites save no longer rewrites the new graph's Favorites page and config (REG-OG-C5-L12-FAV-TIMER).
- Opening a favorite page through a different capitalization (a link, a restored tab, or a saved path) no longer rewrites the graph's favorites config; only an explicit rename changes it (REG-OG-C5-L14-FAV-CASE).
- Opening Journals no longer replaces today's journal with the default template when it already holds text: Org heading prose such as `memo:: …`, a block id, or text nested under an empty bullet is kept; Org journals with such prose now count as written days for the calendar and carry (REG-OG-C5-L12-S1).
- Renaming a namespace parent whose title and a child's title use different Unicode forms of the same letters moves the child to `New/child`, not `Newchild` (REG-OG-C5-L03-S1).
- Merging pages keeps a fenced `key:: value` example in the merged page's preamble inside its fence instead of dropping it or turning it into a page property (REG-OG-C5-L03-S2).
- Merging a page into one that already ends with the same blocks keeps the merged-in copies instead of silently dropping them (REG-OG-C5-L03-S3).
- One unreadable journal or page (undecodable text, an oversized file, a filename that is not UTF-8) no longer blanks the journal feed, the duplicate-journal list, the conflict review or the parser comparison: the readable files are shown and the skipped ones are named (REG-OG-C5-P2-BAD-FILE).
- Editing code no longer rewrites it: Backspace after `+ ` inside a code body or fence deletes one character instead of the list prefix, on-type typography (`->`, `--`) leaves inline code (including double-backtick and Org `~code~`) alone, and a task-list checkbox click toggles that checkbox rather than a lookalike `[ ]` in its label. Pasting text keeps a fenced block whole across blank lines, and heading, `$$` display-math Enter, block-reference and tab labels now read literal source and markup from the parser instead of regexes.
- A failed template listing now reports a sticky error toast and is retried on the next slash menu instead of being silently treated as having no templates.
- Restore makes its recovery copies durable before writing backup files, and trash/move into a new folder syncs that folder, so a power cut cannot lose the original (REG-OG-C5-L06-S1).
- Importing or saving an asset whose name is taken by a large file no longer reads that file into memory (REG-OG-C5-L06-S2).
- A backup that cannot read the graph, and a focus or Settings rescan that fails, now report the real error instead of a generic failure or a silent success (REG-OG-C5-L07-B1, REG-OG-C5-L08-B1).
- Page rename publication skips reparsing the old document and repeated transaction-record searches; loaded-page refresh uses one path lookup per touched page (GH #623).
- Page renames open each rewritten referrer four times instead of eight and plan without building the whole-graph name list, with every revision and pre-rename guard kept (GH #623).
- Ordinary focus refreshes enumerate graph metadata outside the page/save writer and sort only changed paths, reducing waits while preserving freshness; config changes and failed-load recovery retain their full writer-ordered scans (GH #623).
- Graph search measures text rank only for matches, avoiding a full Unicode-length pass over rejected blocks (GH #623).
- Page-search results read properties only for their selected pages, avoiding unrelated graph-query initialization (GH #623).
- Page-scoped simple and TQL queries select owners through the existing name map and derive facts only for those pages (GH #623).
- Closing or switching PDFs no longer shows an annotation-loading error from a retired reader (GH #557).
- Image picker, camera and Upload keep the initiating editor through asset import, so neither a delayed native blur nor the app being hidden behind the full-screen picker discards the saved image link; the background save still runs (GH #622, GH #493).
- Journal date-format parity: honor legacy `:date-formatter` after the modern key, offer all Logseq formats, and render `E`/`EE` as abbreviated weekdays while keeping old titles readable (GH #332 follow-ups).
- Plain-text search skips Unicode normalization for ASCII text while preserving search results and highlight spans (GH #623).
- Query property commas now follow Logseq's configured keys; query text matches raw content with exact case and accents, while Search keeps folding (GH #624). Imported `query-table::` and trailing `table` choices are honored without writing Logseq view properties.
- GH #510: edit a code region inside a mixed text block without exposing its fences; boundary navigation returns to source editing and preserves surrounding text.
- Find searches main and split panes plus expanded right-sidebar items, with next/previous traversing them in order (GH #559).
- Search-tab results open in new tabs while keeping Search; middle-click and modifiers choose background tabs, sidebar or another pane, and page results share the Quick Switcher context menu (GH #416).
- Opening and reading graph PDFs leaves annotation files untouched; create the highlight sidecar and notes page on the first annotation (GH #577).
- Date pickers keep a selected day open for time/repeat edits; Done or clicking outside applies the complete choice, while Escape cancels (GH #30).
- GH #407: Markdown/Org copy export preserves formatting while resolving block refs and expanding embeds; HTML/OPML share resolution, hidden IDs are omitted, and plain text retains user property separators.
- Changing only page-name capitalization updates filename spelling, title and references in one guarded rename (GH #609).
- PDF `file://` links now open in the desktop's default viewer with their full path, without redirecting to graph assets or creating annotation pages (GH #577).
- Android and iOS startup no longer shows “Couldn’t read the window state” from an unsupported desktop maximize query (GH #621).
- Journals feed days now show Linked References with counts and the shared collapse/filter controls, loading as you scroll and hiding empty sections (GH #481).
- Code cards keep their surrounding layout on entering/leaving edit, including empty code and long lines (GH #474, layout only). Empty code wrappers can be removed with Backspace, and right-click at a desktop code caret offers the existing block deletion action (GH #488).
- Android's keyboard toolbar shows distinct return arrows for Undo and Redo (GH #599).
- Linux deb/rpm installations no longer gain a second visible launcher on startup; the app-ID entry remains available for Wayland icon lookup (stable and Beta, GH #626).
- Deleting a page or journal now succeeds if its file was deleted externally while the confirmation was open; a changed title or replacement file still cannot be deleted through a stale page target (GH #620).
- First opens of large pages skip unnecessary offscreen body parses for property-free blocks, using the properties already computed by the backend (GH #623).
- Mobile block swipes reveal distinct indent, outdent and more icons before release; left swipes now have a wider outdent band (40–139 px), with actions at 140 px, so a natural swipe is less likely to open the menu (UI-OG-QBF-SWIPE).
- Render block properties as linked keys on separate rows with OG duplicate/group precedence, shade block embeds in both themes, and show pages tagged with the current page before references (GH #612, GH #610, GH #214).
- An unexpected rendering failure in a PDF pane, sidebar item, query result, plugin settings view or dialog now reports its error within that surface with **Retry** and **Copy details**, while sibling surfaces remain usable (GH #490, GH #332; UI-OG-GH490-QBE).
- Contributor instructions, harness scripts and historical records use portable paths, with a tracked-file guard against personal checkout paths (GH #579).
- Multi-block context-menu copy, cut, references, embeds and delete now act on the whole selection and use plural labels (GH #591).
- Scheduled and Deadline slash calendars take keyboard focus for date navigation and return to the editor after picking or cancelling (GH #596).
- Fixed query grouping summaries to name their field and offer Clear, hide a sole missing-value group table, and keep Search/List page results uncluttered with properties one click away (UI-OG-QBV-QUERY-DISPLAY).
- External asset replacements, creations and deletions made while the graph watch is being installed now refresh the open graph (REG-OG-QBW-ASSET-WATCH-STARTUP).
- Linux YouTube embeds now provide native client identification and initialize without configuration error 153 (GH #600); video playback still requires supported system codecs.
- Query blocks with title options no longer leave a stray `}` below their results. A damaged macro now reports that its source could not be parsed and stays editable, instead of showing All pages or failing a builder edit with “The block changed while saving” (UI-OG-QUERY-MACRO-BRACE).
- A page containing a lone carriage return (a CR not followed by LF, for example `key::` ended by CR) no longer shows "This page could not be displayed. Unreachable code should not be executed" and no longer breaks every later page: the lsdoc parser (v0.5.8) now handles bare CRs as Logseq's parser does, and any future parser panic is confined to the one call that caused it.
- Saving on a network or FUSE filesystem that cannot sync directories (some NFS mounts, Android shared storage) no longer fails: as on master, the errors such filesystems give for a directory sync (EBADF, EACCES, EISDIR, EINVAL) are tolerated, while a real I/O failure or a full disk still fails the save.
- A save that fails for a passing reason (a disk hiccup, a file briefly locked by another program) is retried automatically after 100 ms and 300 ms before Tine reports it; the page stays marked unsaved until it is saved (REG-OG-XPORT-SAVE-TRANSIENT-RETRY).
- Creating a page is refused, naming the file, when a file Tine cannot read (for example one with broken text encoding delivered by sync or an editor) may already be that page, instead of creating a second file for the same page; your edits stay in the editor (REG-OG-XPORT-CREATE-UNREADABLE-OWNER).
- A graph that fails to open now shows a red notice that stays until dismissed, with a **Retry** button that reopens the same graph (from the folder picker, the graph list or its right-click menu) (REG-OG-XPORT-GRAPH-OPEN-RETRY).
- Opening or switching graphs no longer freezes the window: the graph now opens in the background, and closing the previous graph (about 0.2 s) no longer holds up other requests (REG-OG-XPORT-LOAD-GRAPH-OFF-UI).
- The linked and unlinked references error banner says what actually went wrong instead of a generic message (REG-OG-XPORT-REFS-BACKEND-ERROR-TEXT); a reference filter whose page-header tags were cut short now says the list is incomplete (REG-OG-XPORT-PAGEPROP-FILTER-TRUNCATED).
- Browsing no longer writes to your graph (GH #623): zooming into a block, jumping to one from Ctrl-K, and opening a block in the sidebar, a tab or a pane used to stamp an `id::` property into the block's page file just to remember where you were. Those places are now remembered by their position in the page (kept in the session file, not the graph), and a block gets an `id::` only when something actually references it. A saved session with an older block reference still restores.
- Opening a page on a large graph no longer stalls (GH #623): the first page open after launch or after a page was created, deleted or delivered by sync read every page file's header under the store's lock (about 2.8 s on an 11,000-page graph on Windows); it now reads only that page, and a page whose file is named for it opens while the graph is still loading. Folding or unfolding a block saves the file without rebuilding graph-wide state or rewriting the launch checkpoint (a save went from about 20 ms to about 3 ms on a 13,000-page graph). Launching no longer freezes while Tine lists the installed spell-check dictionaries: that ran a helper program on the window's main thread and held every other request behind it (seconds on a slow disk or network drive); it, and opening links, assets and folders in other programs, now run in the background.
- Launch and focus return on large graphs (GH #623): the conflicts list no longer reads every page file (the store remembers which pages carry merge-conflict marker lines, kept in the launch checkpoint), the asset scan no longer opens every asset file while holding the store's writer lock, and the "Refreshing changes from disk…" notice moved beside the help button, dimmed and shown only after half a second; the diagnostic report now also carries per-command latency histograms and the focus-return phase split (numbers only).
- Query builder usable again (GH #619, UI-OG-GH619-*): presses and keys inside the open query sheet no longer reach the block behind it (before, a press entered edit mode and tore the sheet down, so the Find pages/blocks control and the other buttons never acted); every floating panel now shares one portal that keeps events inside it, guarded against a bare portal; field-chooser rows no longer shrink to slivers and the list scrolls, with dropdowns that flip or clamp to the viewport; the sheet opens beside its query instead of at the top-left and stays inside the window (it flips above a query near the bottom); typing `/query` opens the sheet on its condition list without also opening the field chooser; and the drag-reorder bar is no longer drawn at slots where a drop changes nothing.
- Queries answer like Logseq, round two (Discussion #617 query audit): an advanced query with any clause Tine cannot read is refused whole, with a notice naming the clauses, instead of running part of it and showing a wrong answer (REG-OG-Q617-QFIX-WHOLE-REFUSAL); printing a query back to Logseq text keeps `page-property` as page-level (REG-OG-Q617-QFIX-ROUNDTRIP, with a permanent 760-form round-trip test); `(all-page-tags)` lists the pages some page uses as a tag; `(task [TODO DOING])`, `(priority #{A B})` and `(page-tags (x y))` accept set and list forms; `not` takes several operands; `sort-by` is descending unless `asc`, `sample` picks a random subset before sorting, and a query made only of those directives shows nothing; `(between created-at -7d now)` and `last-modified-at` filter by timestamp properties; the page-property header block counts as a referrer and in block-reference counts, and its properties appear in the property picker; `(namespace X)` matches only the pages directly under `X` (advanced queries stay recursive); journal result groups run newest day first; and a legacy `{:table-view? true}` table honours the block's `query-properties`, `query-sort-by` and `query-sort-desc` (REG-OG-Q617-QFIX-*).
- Queries answer like Logseq (Discussions #617/#619, issue #624): `(priority [A])`, `(task [TODO])` and `(page-tags [x])` accept Logseq's vector form; a plain text search also finds text that sits in a property line; sibling matches under one parent show that parent's breadcrumb once and sit together; the query builder's pages/blocks choice now sticks (REG-OG-Q617B-VECTOR-FORMS, -PROPERTY-LINE-TEXT, -GROUP-BY-PARENT, -BUILDER-ANCHOR).
- Simple queries such as `(property type [[Person]])` now find pages whose properties are in the page header, as Logseq does: the page-property block takes part in `property`, `page`, `between`, page-reference and boolean queries and appears as a read-only page-property row (REG-OG-Q617-PREBLOCK-QUERY, Discussion #617).
- **Raw HTML resources (UI-OG-DUPBL2-D29):** local images and sandboxed iframes use actual DOM attributes, so image text in comments and `data-src` lookalikes cannot select the wrong resource.
- Uppercase `.ORG` files retain Org format in conflict diffs, PDF annotations and page rename/merge (REG-OG-DUPAL2-F12).
- Keep code examples in a user’s Favorites page from being adopted as favorites arrangement metadata (UI-OG-DUPBL1-FAVORITES-LITERAL-MARKER).
- Preserve code literals during text, HTML and OPML export cleanup; recognize standalone embeds from parsed content; preserve early journal years and advance timed repeaters (REG-OG-DUPD2-D15–D19).
- Typing in an expanded parent block no longer recomputes the visible order of every loaded journal page on each keystroke (REG-OG-C5-C-TYPING-ORDER).
- Backspace or Delete at a block edge no longer merges a block whose children would land deeper than the 128-level outline limit, which left the page unsavable; the merge is refused with an error (UI-OG-C5-C-MERGE-DEPTH).
- A session or workspace whose saved pane layout is nested thousands of splits deep no longer loses the whole restore; the panes within the depth and pane bounds are restored (UI-OG-C5-C-LAYOUT-DEPTH).
- Convert to pipe table on a grid with more than 200 rows shows its size refusal instead of failing with an internal error (UI-OG-C5-C-GRID-PIPE-BOUND).
- The formula editor opens and saves a valid formula with a very long sum or transform chain instead of failing with an internal error (UI-OG-C5-C-FORMULA-CHAIN).
- Importing a dropped or picked file that is a named pipe is refused at once instead of hanging the app (REG-OG-C5-C-ASSET-FIFO).
- A draft store file past its 64-record bound (for example delivered by a sync tool from another build) is set aside with its bytes kept, instead of being loaded into a store that then refused every draft write (REG-OG-C5-C-DRAFT-RECORDS).
- Sheet date footers skip impossible calendar dates, and typed cells and formulas preserve years below 100 (UI-OG-DUPD3-DATE-FOOTER, REG-OG-DUPD3-CALENDAR).
- REG-OG-DUPF05-UNICODE-IDENTITY: Page-name lookup and query grouping use the native Unicode whitespace policy in the frontend too, so U+0085 and BOM no longer produce different identities or accepted grouping fields.
- Annotation editing and PDF targets respect parsed properties, including empty results, and ignore metadata inside code (UI-OG-DUPD1-D08).
- Outline insertion no longer treats literal `id::` examples as live block identities; merge identity recovery also uses accepted properties (REG-OG-DUPD1-D09).
- Caret link navigation ignores code and follows parser-accepted tag boundaries, including punctuation (UI-OG-DUPD1-D10).
- REG-OG-P12B-CONFLICT-PREAMBLE: Merging a conflict copy's page preamble no longer treats property-looking lines inside code blocks as page properties, and keeps differing code blocks whole instead of merging them line by line.
- REG-OG-P12B-MARKERS: Task markers and priorities share one parser-derived span for reading and writing, and the demo graph reads them once the parser is ready.
- Published block previews copy only the requested nodes, avoiding full-subtree allocation while keeping snapshot metadata independent (REG-OG-DUPF03-PREVIEW).
- Property readers and sheet field rename now use accepted parser properties and source spans, including Unicode keys and literal-code protection (REG-OG-P12-PROPERTY-SPANS).
- Page aliases and titles ignore metadata-looking source-block contents (REG-OG-P12-PREAMBLE-LITERALS).
- Page-reference candidates share native target classification, exclude unlabeled local assets, and include nested links; Org filename candidates retain their existing selection policy (REG-OG-P12-REFERENCE-TARGETS).
- REG-OG-P11B-BEGIN-QUERY: Static BEGIN_QUERY export uses the live EDN inspector, preserving escaped titles, discarded forms and typed positional inputs.
- REG-OG-P11B-OUTLINE-LITERALS: Outline paste keeps parser-owned literal blocks and bullet continuations intact while preserving ordered list recognition.

### Tests
- Added native coverage for Ctrl+K alias navigation with ASCII/fullwidth commas and LF/CRLF headers (GH #623); the reported Windows failure was not reproduced on current og under Linux.
- Added native Shift+click coverage across journals, main, sidebar and split panes, plus rendered modifier checks for page refs, tags, property values and block refs (GH #623); current og passes without a production change.

## [0.7.0-beta.1] - 2026-09-30

### Changed
- UI-OG-BETA-VERSION: About and copied reports identify **Tine Beta**; Copy version includes the full version, and update notifications retain the Beta sequence. The updater refuses a stable payload before offering or installing it.
- REG-OG-BETA-CHANNEL: The separate preview app is now **Tine Beta**, with the `beta` update/release channel and `-beta.N` prerelease versions. Stable Tine and Beta keep separate app data and update channels; the local deploy filename remains `tine-og`.
- REG-OG-R6-PREVIEW: Preview candidates and AppImage update metadata stay on `og-preview`; manual candidate builds do not publish, and preview publication cannot become the stable latest release.

### Fixed
- UI-OG-E2EB-WORKSPACE-LIFETIME: Editing a query workspace's source, presentation or Display keeps its live answers; replacing the route object no longer closes the active workspace's search.
- REG-OG-P11-ASSET-LIVENESS: Unused-media discovery and trash protect linked filenames containing parentheses and percent escapes, using parser-owned targets.
- REG-OG-P11-PROPERTIES: Cross-format paste preserves parser-accepted Unicode and custom property keys, duplicate entries, and their order.
- Title rename avoids reading temporary navigation destinations while refreshing the graph (UI-OG-P10C-RENAME-READS).
- REG-OG-P10B-IDENTITY-COST: Loaded blocks reuse parser-owned identity absence through the shared answerer for editor and reference badges, avoiding offscreen identity parses on large pages.
- REG-OG-P10-QUERY-PRIORITY: Background List mounting yields while the search picker covers it, retains existing rows, and resumes on a later frame when the picker closes.
- REG-OG-P10-QUERY-FRAMES: Broad List queries mount at most 32 new keyed groups per frame, reserve pending scroll height, and cancel queued rendering when their owner retires.
- REG-OG-P10-QUERY-VIEWPORT / REG-OG-P10-DATE-PARSE: Large List queries defer group headers and live subtrees until viewport approach; compiled journal date patterns parse without allocating temporary token strings.
- REG-OG-P10-LAZY-GROUPS / REG-OG-P10-JOURNAL-SCAN: Offscreen query and reference groups defer row state until they approach the viewport; journal inventories validate relative paths without repeatedly allocating configured directory prefixes.
- REG-OG-P10-BLOCK-MEMORY / REG-OG-P10-QUERY-PRESENTATION / REG-OG-P10-JOURNAL-FORMAT: Large graphs share sparse parser edit regions and compiled journal formats; List queries avoid building excerpts for inactive presentations.
- REG-OG-P10-HOSTED-PERF: Hosted OG performance checks retain the fixed v0.6.5 campaign anchor after stable releases, with unchanged performance budgets.
- REG-OG-R6B-PREFLIGHT: Preview preflight uses the OG v0.6.5 performance baseline with unchanged budgets.
- UI-OG-R6B-GRAPH-NOTICES / UI-OG-R6B-MIGRATION-TOAST: Query notice dismissals follow the current graph, and startup explains completed legacy app-data migration once.
- REG-OG-R6-IDENTITY: Read released Tine’s graph notice dismissals, restore legacy desktop app data before startup, and seed desktop preview browser preferences without changing the released source.


### Fixed

- Windows validation uses portable structural-ratchet keys and exercises page-merge races across alternate path spellings (og-W1; test harness only).

- **Page saves reuse their checked parse when publishing, and renames use the known page-name index** (og-R5; REG-OG-R5-SAVE-PARSE, REG-OG-R5-RENAME-COST). Saves retain their existing byte-preservation checks; a rename no longer rereads unrelated page headers for its same-name check.
- **Browser and native query rewrites use the same macro extent reader**, preserving authored arguments and rejecting malformed closing braces consistently (og-R4C; REG-OG-R4C-MACRO-EXTENTS).

- **Org typing keeps hidden IDs in the parser-accepted drawer after CLOSED planning and leaves source blocks intact** (og-R4C; UI-OG-R4C-ORG-REATTACH).

- Query table footers show complete backend totals and save Count, Sum, Average, or None through Display without reordering repeated entries. Static export totals summarize exported rows (UI-OG-R3A3-QUERY-FOOTER).

- **Splitting an Org block keeps its own ID on the original block after CLOSED planning** (og-R4B; UI-OG-R4B-OWN-PROPERTIES). The editor hides properties from the parser's own property region and keeps body drawers visible.

- **Nested queries in a query export no longer report how many matches were left out on other pages** (og-R3C; REG-OG-R3C-NESTED-COUNTS). This applies to the static fallback as well as the read-only app.

### Added

- **Query export writes a movable site inside the graph** at `published-queries/<folder>/` (og-R3C2; UI-OG-R3C2-QUERY-DESTINATION, REG-OG-R3C2-QUERY-PORTABILITY). A collision offers Replace or a separate folder; replacement preserves and reports the previous export in recovery. Referenced assets travel with the folder, missing assets warn, and Settings → Graph → Query export size limit sets a device-local copied-asset budget (default 1 GiB), with a direct Settings action when it is exceeded. Live and command-line exports keep their external destinations.

- **An old system web engine shows an update card before startup** (GH #572; og-R2). On macOS it explains the macOS 12.3 requirement and why updating Safari alone does not update the embedded engine.

- **Missing page links are muted with a dotted underline** (tags are not) (og-R2; UI-OG-R2-MISSING-LINKS). They still open their destination, and become live when a page or alias is created; deletion dims them again without reloading. This deliberately differs from Logseq, which dims only untitled pages.

- **Parser-owned structural edits** (og-D1): metadata edits and template/conflict copies share native/wasm block regions, preserving parser-recognized literal contents. Empty code cards retain their body/wrapper separator after typing, code-body typing preserves literal typography, and calendar edits retain glued body text. Published block identities, logbook and repeaters use the block's format.
- **An image replaced outside Tine refreshes where it is shown** (master d017d1afc, 2f54a8d5e, og-J2).
  A picture changed by an editor, Syncthing, Dropbox or another Tine window updates in place without reloading the page,
  and one deleted outside shows its missing-image placeholder. This includes an `assets` link to an approved folder outside the
  graph, even when it is reached through symlinked folders. An open PDF, audio or video is not swapped while you use it;
  it shows the new file the next time you open it. Tine's own asset writes never echo back as outside changes, and the extra
  watch is released when the graph closes.
- **A query shown as a table or board exports as that table or board** (og E, 22c open item).
  A block whose whole body is one `{{query …}}` with `tine.view:: table` or `board` (a query `as table`/`as board` may override it)
  now publishes with the query's own columns and rows, on the page each row came from, computed by the
  app's own sheet code; a result on a page the export does not publish is left out (and never counted), and if the results changed while the
  export was prepared it stays the usual result list. The command-line export still writes the outline.
- **A TQL query with a page reference after a comma saves as a macro** (og E).
  A form such as `any(children, [[a]])` used to be refused when Tine wrote it into a
  `{{tine-query …}}` block, because the document parser read the comma-separated `[[a]])` as a
  page reference; the saved macro now spells that operand in parentheses, and it reads back as the same query.
- **Verify a synchronized graph** (master 749bfb2b1, og-D). Settings → Help &
  diagnostics can now fingerprint the exact bytes of your Markdown and Org files
  and compare them with the report from another device, naming every file that
  exists on only one side or differs. It reads files only, reports paths and
  checksums (never contents), can be cancelled, and never confirms a match from
  a scan that was disturbed while it ran.
- **Recent error messages in Diagnostics** (og-D). Settings → Help & diagnostics
  lists the last 20 red error messages of this session, newest first, with the
  time, a ×N count for repeats and a Copy button, so a message can still be
  reported after you closed it. It lives in memory only: never written to disk,
  and not part of the diagnostic report, because messages can name pages.
- **A command line you can rely on** (master e7af4db9c, og-D). `tine --help`,
  `tine --version`, `tine open GRAPH`, `tine capture`, `tine doctor GRAPH` and
  `tine export static|live GRAPH --output PARENT` share one documented schema,
  and Linux `.deb` and `.rpm` packages install a generated `man tine`. On Windows
  the terminal commands now print into the console that launched them. See the
  new Guide page Reference/Command line.
- **A conflict can no longer scroll out of sight** (master 61ea6600c, og A).
  Once the in-page review scrolls above the window, a slim bar pins to the top
  of the pane; tapping it unrolls the same review in place, with your choices
  kept. Tap again, press Escape, or scroll back up to fold it away.
- **A duplicate journal day resolves on the day itself** (master 9dc54e4a7, og A).
  A day with two files (a date-named one and a title-named one) joins the
  conflict badge and the Conflicts page, and its page compares the two files
  block by block: the pre-selected choice keeps everything, and applying folds
  the other file in and moves it to the recoverable trash. Each file keeps its
  Open, Rename and Trash actions; the startup toast is gone, and Settings keeps
  the list as a fallback.
- **Right-sidebar items can be reordered by dragging their header** (GH #211, og 22b); a short press still opens the item.
- **External changes stay fresh without interrupting you.** Returning to Tine
  asks the watcher for a fresh pass before you type; a large checkout or sync
  burst arrives as one change; `.git/` and `.stfolder/` are ignored; and if the
  system refuses live file notifications, Tine says so and checks every 3
  seconds instead. An optional "always ask" policy (Settings → Backups &
  recovery) holds even clean external changes for **Reload from disk** /
  **Keep mine**.
- **A live-draft conflict offers Review, not a blind overwrite.** Its banner opens
  the in-page comparison, and the Conflicts page lists such pages under
  **Unsaved drafts**.
- **Sheets come out of Export as the tables, boards and grids you see in the app.**
  Export HTML and read-only app, a query's Export and Export to PDF write each
  `tine.view` table, board or grid with its rows, groups, formula columns and
  aggregate footers. Tine computes them with the app's own sheet code and hands
  the publisher plain data, so the export cannot disagree with the screen. The
  command-line export has no app to compute them and keeps the plain outline; a
  sheet that cannot be computed is written as the outline with a visible note
  instead of failing the export.
- **A "changed on disk" conflict can be merged block by block at the page.** The
  panel at the top of the page compares your unsaved edits with the file as it is
  now, pre-selecting each side's own change when Tine still has the version you
  started from. Apply writes only if the file is still the version shown; a newer
  change refreshes the comparison. If Tine closes first, the draft is kept and the
  same comparison appears after the next start, even when the page cannot be
  opened (GH #541).
- **Alt+click opens an internal link in the other pane** (GH #438), and **Ctrl/Cmd+click opens a background tab** (GH #283), on page links, block references, reference headers, namespaces, the sidebars, zoom breadcrumbs and query results, next to Shift+click (right sidebar) and middle-click (background tab). Middle-button autoscroll and Shift range-selection are suppressed on every one of those surfaces (GH #207). Ctrl/Cmd+click no longer opens the other pane; that is now Alt+click.
- **Ctrl+Y also redoes** on Windows and Linux (GH #491). It is a second default for the same Redo command, shown beside the binding in the shortcuts list; remapping or unbinding Redo replaces both chords.
- **Dropping a block on the right of another block's text nests it** as that block's last child (GH #326), with a drop marker showing where it will land.
- **The Guide grows thirteen task pages.** Start (Where things are, Bring an
  existing graph), Workflows (Keep context visible, Structure repeated
  information, Capture and plan your day, Find and revisit, Research a document,
  Extend Tine) and Reference (Files, external edits and backups; Troubleshooting
  and recovery; Journals, tasks and scheduling; Pages, links, references and
  search; Platforms and mobile). Each describes only what this build does.
- **A part of Tine that fails now says so, where it failed, with a Retry — instead
  of leaving the window blank.** The page, the sidebar, Linked and Unlinked
  References and the conflict panel each fail on their own; the message says how
  many backend operations are still outstanding and for how long when that is the
  likely cause (GH #490, GH #332).
- **When the graph you last used will not open, the Welcome screen says which one
  and why**, with Try again, Copy details and Open another graph.
- **Page width is configurable per device** (Settings → Appearance → Advanced):
  a standard reading width, and a fill-pane or custom maximum for Wide mode
  (GH #382).

### Fixed

- **PDF highlight reads run on a blocking worker** (og-R4A; REG-OG-R4A-HIGHLIGHT-READ-WORKER), returning worker panics as errors instead of aborting the app.
- **Query title edits preserve unrelated authored EDN** (og-R4A; UI-OG-R4A-QUERY-TITLE-SPANS). Nested titles and discarded forms stay intact; unreadable options refuse the edit visibly. Option reads and edits share one Rust span reader across native and wasm.

- Sheet field rename preserves ordered query aggregates, including repeated keys, average, whole-result count and unrelated configuration (UI-OG-R3A2-AGGREGATE-RENAME).
- Starting another PDF export supersedes pending preparation; graph changes and window teardown discard stale output (UI-OG-R3A2-PRINT-SUPERSESSION).
- Guide explains table-only sort clearing, search Retry and block-picker states, aggregate rename preservation, and Print query-limit refusal.
- **Cold Quick Capture waits for its graph before showing the editor** (UI-OG-CAPTURE-COLD-R3B): graph-backed suggestions and the first captured entry work on `tine --capture` startup; superseded shows cannot focus or retarget the window.
- **Launch backups wait until startup is idle** (REG-OG-LAUNCH-BACKUP-IDLE-R3B): warm completion signals the background snapshot after a quiet period, with a safety deadline and immediate graph-switch cancellation.

- **Custom journal titles apply before graph activation and live settings refresh** (REG-OG-CUSTOM-JOURNAL-TITLE-R3B): journal-template lookup reads a sync-delivered journal under its configured title. Missing-baseline saves remain guarded.
- **Unicode regex search agrees across native queries and browser filters** (REG-OG-R1-REGEX-001): matching and highlights use the same bounded Rust engine. `\d`, `\w`, and `\b` recognize Unicode text; inline flags such as `(?i)` work in friendly search, while backreferences, look-around, and programs above 1 MiB are refused.
- **Caret selection follows code editors with wrapping disabled** (og-R3A, master 587bdc431).
  The shared caret mirror copies shaping and wrapping styles instead of inventing wrapped rows.
- **Search failures can be retried in place** (og-R3A, master 371241774).
  The quick switcher offers Retry, and the block-reference picker distinguishes Searching, a failed
  read with Retry, and an empty answer while preserving the editor text.
- **PDF export stops at the Print query limit** (og-R3A, master e04b0e7f).
  A renderer-declared source, nesting or match limit now stops preparation with its reason instead
  of opening the print dialog over a placeholder.
- **A local query-table sort identifies itself as Table-only sort** (og-R3A, master a9c8b2596).
  Its label clears that local order without changing the saved query sort.

- **Percent-escaped Org file links resolve to their page names** (REG-OG-PAGE-FILENAME-001, og-B-TAIL). Reference extraction now uses the native filename codec through wasm, including escaped punctuation and namespace separators.
- **Saves keep reference counts and names live without full refetches** (og-B-SIG2): native save and watcher signals update changed count targets and refresh names only when their sources change; ordinary text edits avoid both graph-wide reads.
- **Published queries use their owning page** (og-B-SIG2): current-page queries, template substitutions, and query sheets share the baked publication context; identical queries on different pages keep separate static cache answers.
- **Saves reuse parser-owned formatting** (og-B-SIG2): old page content and serialization layout come from one parse, removing two redundant parses from ordinary saves.

- **Code examples do not set a page's saved indentation** (REG-OG-SIG-LAYOUT-001).
  Formatting detection now uses the parser's actual outline headers, so a
  bullet inside a literal code block cannot supply a false indentation unit.

- Failed journal scans report incomplete reads, and a page file whose name cannot be read is reported while the rest of the graph stays usable; unreadable graph config opens read-only, unreadable custom CSS reports its safe fallback, failed conflict refreshes keep their last inventory, and verification cancellation stays silent through a typed outcome.

- **Graph read failures preserve user data** (REG-OG-B-FAIL2-CONFIG-WRITE, REG-OG-B-FAIL2-ASSET-TRASH, REG-OG-B-FAIL2-VERIFICATION-REPLACE): an unreadable config blocks writes into guessed directories, asset trash rechecks published references under the writer, and graph verification detects a source replaced while its old descriptor is being hashed.
- Long flat TQL boolean queries no longer exhaust the stack; genuine nesting is bounded (REG-OG-B-DOOR2-TQL-FLAT-DEPTH).
- Org drawer and directive properties retain backlinks; page icons ignore prose and literal examples (REG-OG-B-DOOR2-ORG-PAGE-PROPERTIES, REG-OG-B-DOOR2-PAGE-ICON-OWNERSHIP).
- Org blocks documenting VCS conflict markers remain editable, and plain references keep decomposed Unicode accents with their letters (REG-OG-B-DOOR2-ORG-MARKER-LITERALS, REG-OG-B-DOOR2-NFD-REFERENCE-BOUNDARY).
- Fullwidth commas separate tag references consistently with Logseq (REG-OG-B-DOOR2-FRONT-TAG-SEPARATOR).
- **Saving with retained graph views avoids graph-wide copies** (REG-OG-B-COST-SNAPSHOT, REG-OG-B-COST-NAMES): page slots, timestamps, reference counts and name/signature/icon indexes share untouched tree branches. Save preservation checks also reuse the old parsed document (REG-OG-B-COST-PARSE).
- Published query snapshots retain reviewed source documents across external edits; draft loading and CSV/TSV imports bound their reads before decoding (REG-OG-B-W3-PUBLICATION-SNAPSHOT, REG-OG-B-W3-BOUNDED-DRAFT-READ, REG-OG-B-W3-BOUNDED-CSV-READ).
- Sheet row virtualization clears its visited-row state on graph reset (UI-OG-B-W3-SHEET-BINDING-RESET).

- Sheet formulas memoize shared references, reject inherited member names, and refuse excessive field-rename depth without crashing (UI-OG-B-W3-FORMULA-DAG, UI-OG-B-W3-FORMULA-OWN-MEMBERS, UI-OG-B-W3-FORMULA-RENAME-DEPTH).


- **Published permalinks share page and block identity** (UI-OG-PERMALINK-IDENTITY-001, UI-OG-PERMALINK-BLOCK-ID-001): equivalent Unicode page/alias names resolve, and Markdown/Org block links ignore code examples of IDs.
- **Expanded audio shares inline asset decoding** (UI-OG-AUDIO-ASSET-PATH-001), including normalized asset-directory case and separators. Native streams, cached images and media fallbacks use one Rust MIME answer through the existing wasm module.
- **Export retains literal metadata and Org body drawers** (UI-OG-EXPORT-LITERAL-METADATA-001): HTML, OPML and source Text strip canonical properties through the parser-owned region door.
- Fixed namespace and published-backend identity drift, published search highlights and block-ID lookup, and deeply nested namespace/snapshot handling (OG-B-FRONT).
- Fixed recursive embed exports, oversized scientific-zero output, rejected registry response cleanup, broad table rendering, and media labels containing a literal percent. Search excerpts and query-macro scans avoid repeated input work (OG-B-FRONT).

- **Exported grids show the same bounded rows their footer totals**, and count their full area against export limits (og B-SHEET).

- **Sheet cell operations preserve their own configuration**, query sheets keep the physical page already open, and field rename accepts Unicode property siblings (og B-SHEET).
- Kept-draft conflict resolution and publication remain with their original graph; saving retires a pending first-write crash-safe draft in order, and uninstall stops a plugin still starting.
- Asset versions, rendered block and board markers, readiness listeners, audio scrub gestures and updater handles retire with their owner. Query builder edits compose while print/parse work is pending, completed workspace searches release their cancellation lanes, parser comparisons stop on retirement, and visible PDF pages share a bounded tile budget.
- **Failed native reads keep their errors and recovery details** (OG-B-FAIL): plugin and asset inventories
  propagate disk failures, unreadable sessions cannot create blank workspaces, and incomplete transaction recovery
  remains visible through conflict resolution. Launch-backup failures appear in the graph window.

- **Failed reads stay visible** (OG-B-FAIL): page and reference refreshes keep their last successful data,
  journal-feed and session reads report failures, template creation refuses a failed name check or a read-only block,
  and the journal-template picker offers Retry. Quick Capture now shows block-action feedback with copyable errors.

- Org pages with long directive preambles open without reparsing every growing prefix (REG-OG-ORG-DIRECTIVE-OPEN-001). Page moves sync each affected directory once, and both journal navigation doors share the absent-path rule (og-B-STORE).

- Graph settings read their top-level EDN entries and decode authored string escapes consistently (REG-OG-CONFIG-ROOT-READ-001, REG-OG-CONFIG-EDN-ESCAPES-001).

- **Query memo limits include statistics and compiled patterns** (REG-OG-QUERY-MEMO-001): oversized entries are returned without caching, and program reservations count toward both entry and total memory budgets.

- **Large query property lists and macro blocks stay responsive** (REG-OG-QUERY-ATOMS-001, REG-OG-QUERY-MACROS-001): atom uniqueness uses one ordered set, and raw query macros are scanned once. TQL LIKE prefix shortcuts now share the matcher’s escaping rules, including `\a` (REG-OG-QUERY-LIKE-001); query printers share literal escaping and numeric spelling.

- **Faster graph startup and first search** (og-P1). Journal-first reads avoid ordinary-page title discovery,
  completed claimant discovery is reused by direct reads, and a search without page results skips page-property hydration.
  Startup graph loading begins in the background while the frontend starts; open failures still reach the Welcome error card.

- **Delayed actions retain their original targets and newer input** (OG-K3).
  Quick Capture refuses delivery after its destination graph changes and keeps
  scratch/title edits made while saving. Page-menu deletion retains its file
  target through confirmation, alias saves preserve active editor/IME drafts,
  and cancelled or unmounted image/video resizes cannot edit another graph.
- **Content survives disabled-query edits, Unicode Org conflict resolution, and raced page merges** (OG-K1).
  Editing another query operand preserves rejected conditions inside `off(...)` byte for byte.
  Keeping both Org block versions and renaming an Org reference tolerate non-ASCII prefixes.
  An unchanged transaction step checks its revision before a merge can retire the source page.
- **Edits preserve unrelated authored content** (OG-K2). HTML paste keeps blank code lines; query-builder edits keep untouched empty boolean groups; sidebar arrangement edits keep the Favorites page preamble; sheet Flatten keeps group notes and properties as rows.
- **A second file holding a page's name is never shown or written as that page** (master 7bd793bd0, og J1).
  When a duplicate journal day (left by sync or a date-format change) or a same-named page opened by path
  was open with unsaved input, the journals feed showed it as the requested day, so what was typed there
  saved to the wrong file; quick capture and "add to today" could append into it and report success; a
  sidebar item pinned to the other file stayed blank; and a PDF-notes refresh declined during an edit was
  dropped, leaving the notes stale. The feed now keeps its previous days (or, on first open, says why in place) and fills in once
  that input is finished; capture and carry go into today's real file, or, when the other file has unsaved
  input, refuse and name both files (capture keeps its text in the capture window); the sidebar says why and retries;
  the notes refresh applies once the edit ends.
- **The preview build never offers the released Tine as an update** (og J3). The updater and the
  Check for updates button ask the Tauri updater plugin what the `og-preview` release offers (its
  `releases/download/og-preview/latest.json`, the same manifest the installer uses), never `releases/latest`,
  whose higher version number would have offered to replace the preview with the shipped app. With no
  `og-preview` release, an unreachable or invalid manifest, or nothing newer, there is no toast and About says it
  could not check or that you are current. The manual releases link opens the `og-preview` page.
- **Plugin settings: an operation finishing no longer re-enables controls under a later one.** The Plugins
  tab's busy state is held per operation (also while the uninstall confirmation is open) and released only by
  its owner (master cdd0eda4b).
- **A `file:` link opens the file** (GH #444, master c817fb150, og I3). A link written
  `[Test](file://D:\test.txt)` (Logseq) or `[Test](<file:///D:\test.txt>)` (Obsidian) rendered
  as a link and did nothing; it now opens that file or folder in the application your system uses
  for it, on desktop. A file that is gone, a link that names no local file, and any other refused
  link now show an error message instead of doing nothing. Other schemes stay refused.
- **Clicking or dragging a code block's own scrollbar no longer starts editing it** (master
  8d404e9c1, og I3). Scrolling a wide code block by its native horizontal scrollbar entered edit
  mode on press.
- **Published exports ask for no refused writes; the workspace name field survives typing**
  (GH #549 siblings and GH #498, master 4aadb1407, og I3). A read-only published export no longer
  attempts the tag-table toggle query or the PDF view-position save it must refuse, and the
  workspace name field is no longer rebuilt on every keystroke, so an input-method composition
  is not dropped.
- **Unlinked References: the highlighted mention is the jump control** (GH #200, master
  552d988c9 and 54c00e2d6, og I3). Clicking the highlighted mention opens its page with that
  mention selected; the numbered jump row appears only for mentions beyond the excerpt, and Show
  full block marks every mention.
- **Faster large pages and lists** (master a2789cc0f, 0350c00b6, 023c986b0, ce9a796fb, b3fc9c813,
  8c495c1ce, og I3). The All Pages list labels its rows in one pass; each block derives its
  heading, task and macro state once and only enters the marker/priority chip groups when it has
  one; leaf blocks skip plugin thread-line subscriptions; indenting or outdenting a selection, and
  redoing or pasting cut blocks that keep their ids, do one pass of work instead of one per block.

- **Plugin calls survive a rename or a format change** (master cdd0eda4, og-I2).
  A plugin's ownership of the open graph followed the render epoch, which a page rename, a typography
  change or a journal-title-format change bumps, so a call in flight across one of those was dropped as
  if the graph had changed. It now follows the graph binding only; switching graph still retires it.
- **Creating a page from the Quick Switcher after a graph switch says so** (og-I2). Alt+Enter and the
  new-pane paths used to open nothing, or the wrong graph's page, when the graph changed under a
  create in flight; they now show "The graph changed before the page was created. Try again."
- **Restore can no longer be clicked twice while its confirmation is open** (og-I2).
- **Arrow-key pane selection steps across the seam between panes correctly** (master 91d102fb, og-I2):
  the candidate's near edge, not its centre, is tested against the current pane's boundary.
- **Search regular expressions accept `\d \w \s \b`** (master f02af3ef, og-I2). Only back-references
  `\1`–`\9` are refused. Note: the native search reads `\d \w \b` as Unicode classes and the frontend
  as ASCII, so a non-ASCII digit or letter can match on one and not the other.
- **The HTML export no longer prints a sheet's `tine.*` view settings as property chips** (og-I2).
- **The reference filter summary says filtering is pending while the descendant index loads** (og-I2):
  "Indexing N references… the filter applies when this finishes" instead of a count over an unfiltered list.
- **The graph switcher says when it could not load the other graphs, and offers Retry** (og-I2).
- **Diagnostics report watcher-batch timings, and `__tineWatcherLatency()` prints them in the devtools console** (og-I2).
- **The Guide names the left and right sidebar link areas, the embed root-bullet drag versus click, and the
  search-fold examples** (`か`/`が`, `и`/`й`, `क`/`कु`, `елка`/`ёлка`) (og-I2).

- **`tine doctor` reports unreadable pages and duplicate page names** (og I1f, GH #35, master e7af4db9c).
  It used to print OK and exit 0 while a page could not be read, or while two files claimed the same page name.
  It now lists each, prints the configured home page, and exits 1 when it finds a problem.
- **A live export opens on the graph's home page** (og I1f, GH #35). The published app, from the command line
  or the app, now starts on the configured home page when that page is exported, then Welcome to Tine, then the
  first page; `tine export live --home "Page name"` chooses one explicitly and refuses a page that is not exported.
- **Tine starts when its usual application-data folder cannot be written** (og I1a, master 8e1ea0bfd).
  On Linux, a root-owned or read-only `~/.local/share` made every launch crash before a window appeared.
  Tine now keeps settings and the web view's data in `~/.tine-data` (or another private writable
  folder) for that session and says so; if nothing is writable it prints one sentence explaining why.
- **A conflict banner goes away by itself once the file is back to what you loaded** (og I1c, master c68c0b6e7).
  Some editors and sync clients briefly remove a file while replacing it; Tine treated the gap as a
  conflict that only a click could clear, and held the edit unsaved behind it. If the file comes back
  matching what your editor started from, the banner clears and your edit saves normally; a file that
  comes back changed still raises the conflict.
- **A page with an unresolved save conflict can be opened on disk again** (og I1d, master 6f8531344, GH #490).
  "Open with default app" and "Show in folder" refused while a conflict was pending. Both now open the
  file as it stands on disk and say so; your unsaved changes stay in Tine until you resolve the conflict.
- **Carrying tasks no longer moves them into a second file for today** (og I1e).
  When two files existed for today (a duplicate day from sync or a changed journal date format) and the
  other one was open under today's name, carry moved the tasks into it and said "Carried", while
  today's journal in the feed never got them. Carry now stops and names both files.
- **Closing no longer offers to throw away a save that is still running** (og I1b, master fea3c314b).
  If writing your changes took more than four seconds — a slow or network drive is enough — the close
  asked whether to lose them. It now says it is still saving and waits up to another 26 seconds; it
  only asks once the save has failed or stalled, in words that say which.
- **Ctrl+F scrolls to the exact occurrence, not just its block** (GH #253, master
  46a5290a2, og H). In a block taller than the window, in-page find used to center
  only the block, leaving the match off-screen; it now centers the active occurrence
  in the pane, falling back to the block while it is being edited.
- **An HTML export of 0 pages says why** (GH #560, master 350efef1f, og H). With no
  `public:: true` page (and "Include every page" unticked), Settings → Graph →
  **Export HTML and read-only app…** now reports "only pages with `public:: true` are
  exported" instead of a bare "Exported 0 pages".
- **A phone toolbar keeps calendar, journals and theme on the bar** (GH #205,
  master a006f1308, og H). On a 390px phone they had moved into the "…" menu; they
  now collapse only below a 345px toolbar. A narrow desktop window, whose tab strip
  needs room, still collapses them at 460px and below a 440px window also moves
  Back/Forward into "…", so the tab title stays readable instead of shrinking to a
  couple of letters, and the "Show all tabs" button never covers the next button.
- **The parser comparison no longer offers known intentional differences as bugs**
  (master c0c2ff11b, og H). Dollar math inside Markdown emphasis (`**…$x$…**`),
  which Tine keeps on purpose, is re-verified in isolation and listed under a
  "known intentional parser difference(s) suppressed" count instead of a reportable
  divergence.
- **The "new sync conflicts need review" notice goes away once they are resolved**
  (master 042054c1b, og H). It used to stay beside the green "Merged" confirmation
  until dismissed by hand; it now closes when none of the conflicts it announced is
  left, whether resolved in Tine or cleared on disk.
- **A voice memo stopped from another block is kept** (master b3d64add, og H). On
  mobile, starting a recording in one block and tapping Stop while editing another
  used to discard the recording silently; it is now saved to `assets/` and Tine says
  it was not inserted. A failed stop or import is always reported. A recording or
  photo that finishes after you switched graphs is saved to the `assets/` of the graph
  it was started in, never the new one, and Tine names that graph and the file.
- **An edit typed while another graph is opening is kept** (og-T). It is saved
  as a draft of the graph you left and offered for review when you reopen it,
  instead of being dropped by the switch.
- **Editing a block keeps its blank and under-indented lines byte for byte**
  (og-T). A whitespace-only line inside the edited block was written empty, and
  a continuation line indented less than usual was re-indented.
- **A broken `:hidden` setting fails safe** (master, og-T). If `:hidden` in
  `config.edn` cannot be read, Tine shows no graph pages until it is fixed,
  rather than showing pages you meant to hide; entries with Unicode spaces at
  either edge are ignored.
- **A page's `title::` is read from the page's own preamble only** (og-T).
  Properties after a leading `# heading` belong to that heading block, so
  opening, renaming and linking agree on the page's name.
- **Android follows external file changes with native events by default**
  (master, og-T), like every other platform; polling stays a setting.
- **The conflict badge is always reachable, and closes the phone drawer** (og-F).
  The sidebar's footer (the conflict badge and New page) sat one header-height below
  the bottom of a short window, so a pending conflict could be invisible until you
  scrolled the sidebar. It now fits, and on a phone tapping the badge closes the
  navigation drawer so the Conflicts page opens in view instead of behind it.
- **A failing tag table or conflict comparison no longer blanks the page** (og-F).
  If reading them fails, the page shows a retryable error in that panel instead of
  throwing while it renders.
- **Query board and table settings survive and apply** (master P5A/P5B, og E).
  A board now groups by the query's own Display grouping (it ignored it before), and its Group by
  control changes that setting. A `tine.fields` list of column names on a query block is no longer
  mistaken for a typed schema: its columns are not marked stray, and declaring a schema moves the
  list to `tine.columns` in the same undo step. A saved query tab or window state with one malformed
  display setting keeps the tab and drops only that setting. "No grouping" on a query board now shows one column of every result
  instead of falling back to the task-state columns.

- **Red error messages stay until you close them, and offer Copy.** Every error
  is also noted in the privacy-safe diagnostic report (not its text) and, with
  `TINE_DEBUG=1`, written in full to the debug log (og OG-TOAST).
- **No false "couldn't finish checking for external changes" at launch.**
  Returning to the window before the graph finished opening (or on the Welcome
  screen) no longer reports the not-yet-open graph as a failure; the same holds
  for the session save and inline page icons (og OG-TOAST).
- **A panel whose data fails to load no longer blanks itself** (master c5279d186,
  og-D). When a background fetch fails, backlinks, the Quick Switcher, the
  calendar, Settings, the sidebar and the other panels that read one now keep
  what they had or show "Couldn’t load …" instead of throwing; the block
  references panel and Search add a Retry. Details go to the debug log only.
- `tine open GRAPH` while Tine is already running now opens that graph in a new
  window; the second launch used to be read as a page called "open" and opened the
  wrong folder (master e7af4db9c, og-D).
- **An edit made while a graph switch was already under way is no longer
  dropped** (og A). Tine saves once more right before it opens the other graph,
  and stays on the current graph if that edit cannot be saved.
- **Files with very long names can be imported, deleted and resolved.** An asset
  or page whose name is close to the 255-byte limit (an 84-character CJK title)
  could not be imported, re-imported under a numbered name, moved to trash,
  resolved after a VCS merge, or created: the helper files and trash copies Tine
  names after it were too long. Trash copies now shorten the name and keep its
  extension. Merging a page also no longer repeats an alias written after a
  full-width comma, and a drag that would nest the outline too deep now says so.
- **A page marked `public:: false` stays out of every export.** With
  `:publishing/all-pages-public? true` in `config.edn`, or **Include every page**
  ticked, Tine published such pages anyway; like Logseq it now leaves them out,
  and their blocks no longer reach another page's embeds, queries or references.
  A query's own **Export…** is unchanged.
- **An outside edit to `logseq/config.edn` now applies while the graph is open**
  (og 22b). A change made in Logseq, a text editor or delivered by a sync
  provider was taken in only after a rename or a reopen; the store watcher now
  reloads it in both notify and poll modes, only when its bytes changed.
- **A settings change edits only its own top-level entry of `config.edn`** and is
  refused, leaving the file untouched, when the file is half-written or not a map;
  a key nested inside another setting is never overwritten (og 22b).
- **Renaming the home page keeps it the home page**, as in Logseq; merging it
  into another page does not (og 22b).
- **Choosing "Keep mine" after a conflicted alias save no longer duplicates the
  alias's content on its owner page.** The retry replaces what already landed,
  and refuses rather than guessing if the owner changed meanwhile (og L13).

- **Hostile content cannot crash a table formula or navigate the app away** (I-22): formulas that nest past 128 levels, counting references, show an error in the cell instead of overflowing the stack, video and tweet macro links open in the system browser, and on Android and iOS a link with any other scheme (for example `intent:` or `javascript:`) no longer navigates the app.
- **A save that fails on the disk now says which step failed** (GH #538, #590): the message names the platform call (for example the no-replace rename, or syncing the temporary file) and its OS error number, so a report can be acted on. Diagnosis only; it does not make such a save succeed.
- **The vendored parser WASM matches a clean source rebuild again** (GH #392), so F-Droid's from-source build reproduces the shipped parser; CI now rebuilds it and fails on any difference.
- A page rename no longer rewrites links inside a file that still carries
  unresolved git or Fossil merge markers; the file keeps its bytes and a message
  lists it.
- Tine's Concord ledger now lives in its own app-data folder, so it no longer
  deletes, or is deleted by, the ledger of a mainline Tine build on the same machine.
- **Middle-clicking a link opens a background tab without switching panes** (GH #87): the click no longer makes the pane under it the active one, so the tab opens where you are working.
- **Ctrl/Cmd+click and Alt+click on an outline bullet** go where the same modifier on a link goes (GH #456): a background tab and the other pane. Bullets in linked references do the same.
- **A split pane's only tab keeps its close button** (GH #207), unless that tab shows the journals; closing it closes the pane.
- **A file change that arrives while you are editing that page is applied when you finish** (GH #337), instead of being dropped until the next change.
- **Block embeds follow their source's fold state live** (GH #360). Folding the embedded block inside one embed is remembered by that embed alone, and folding rows inside an embed yields to the next fold of the source.
- **Filter chips and groups in linked and unlinked references** treat differently-normalized spellings of one page name as the same page.
- **Saving a search or query as a page in an Org graph writes its view properties where Org reads them** (a `:PROPERTIES:` drawer, not a body line that was never read back), and a save the workspace has since moved on from is refused instead of publishing an obsolete search: if the write had already begun, the page is kept and the workspace stays put with a note.
- **Dragging a block embed by its bullet moves the embed itself** (GH #514), not the source block it shows. Rows nested inside the embed still drag as the source's own outline.
- **Arrow keys move between bullets inside linked references, block references, query results and embeds** (GH #341). Up/Down and Left/Right at a block edge now step through the blocks as rendered in that view instead of jumping the caret to the source page's outline, where the editor is usually not on screen; merges and indents there still act on the real page outline.
- **Code blocks**: the caret no longer jumps when you click into a code block or leave it with the arrow keys, the language line and fence markers are editable as text, and clicking a code card places the caret where you clicked (GH #489).
- **Property autocomplete** follows Logseq's keyboard flow (GH #306): typing `::` at the start of a line puts the caret before the delimiter so you type the name, "Create" is offered first, values already on the line are not suggested again in a comma-separated list, and a failed facet lookup no longer raises an error toast.
- **Context-menu submenus** open on the side that stays on screen near the window's right edge (GH #471).
- **Block text and bullet share one first line**, so the bullet, the reference-count badge and the first text line line up in the default and serif themes (GH #459, GH #454).
- **Default task styling**: done tasks are struck through and dimmed, and the checkbox colours follow the theme (GH #394).
- **Typing into a page in the right sidebar** no longer reseeds an empty trailing block over your text (GH #483).
- **Clicking into a block** starts editing on mouse-down, so the caret lands under the pointer even when a re-render follows (GH #368).
- **IME composition** keeps a block in its edit transaction when the composing input arrives without a `compositionstart`, so a composed character is not lost.
- **Android**: the on-screen keyboard no longer covers the block being edited (the app's bottom inset accounts for the IME).
- **The static HTML export shows a block's clocked time and the numbering of
  numbered blocks.** A block with LOGBOOK clock rows keeps its elapsed-time badge
  (the drawer itself stays hidden), and blocks marked as own-numbered lists show
  their `1.` / `a.` / `i.` markers as the app does.
- **Journal days and "Today" follow the calendar zone the backend uses**
  (GH #607). The frontend no longer trusts a WebView clock that can disagree
  with the system zone; it applies the measured backend offset, refreshed
  periodically and on focus.
- **Opening a page by a differently cased name lands on the spelling that
  exists on disk** (GH #597), and renaming an Org page keeps `file:` links to
  it valid under the graph's filename format.
- **Switching Settings sections no longer makes the whole dialog vanish and
  reappear**, and the maximized size is remembered across restarts (GH #409,
  GH #427).
- **The right sidebar's spare header width is no longer a link** and the left
  sidebar's whole row opens its page (GH #464, GH #468).
- **The fold arrow on a block is no longer partly covered by the fold-all guide**
  (GH #423), and **the left sidebar's scrollbar can be grabbed** with the resize
  strip beside it instead of over it (GH #435).
- **Application chrome no longer starts a text selection** while page content
  and editors stay selectable.

## [0.6.987] - 2026-09-28

### Fixed

- The search index could not be built at all, on every launch, when any page contained a reference whose name is blank or only a slash, such as `[[ ]]`, `[[/]]`, `#/`, `tags:: /` or `[[　]]` (an ideographic space); Linked/Unlinked References and queries then showed "couldn't be built (code: other)". Such references are now ignored, as they name no page, and a page whose own name is blank or `/` is indexed normally (GH #594).
- Linked and Unlinked References answer again while the search index is building or has failed, by reading the pages as v0.6.982 did. Before, a graph whose index could not be built showed no references for the whole session. Query blocks still wait for the index (GH #594, #543).
- The search tab ("Open search tab" in Ctrl+K) shows results again while the search index is building or has failed, as it did in v0.6.982. Until the index is ready they come from a scan of your pages, in page order, and the tab says so; they are replaced by the index's results once it answers. Before, the tab showed "Rebuilding the query index…" for as long as the index was not ready, while Ctrl+K worked (GH #543).
- Journals stopped loading for an hour every night where the Linux AppImage's built-in time-zone data is out of date, for example in Mexico City, which no longer observes daylight saving time: the window and the app disagreed about which day it was. The app's calendar now follows the system's time-zone rules everywhere (GH #607).
- A query table's column picker offers Page, so a hand-picked column selection can keep it (GH #606).

### Changed

- In a narrow window the indexing indicator in the toolbar says "Indexing" beside its bar; before, it showed a bare bar (suggested by EllisMorrow, GH #594).
- Diagnostics: an index failure in the diagnostic report now names the step that failed as well as its class, and with `--debug` the underlying error text reaches the debug log file on every platform; before, the Windows app dropped it, so repeated `other` failures could not be diagnosed (GH #594).
- Diagnostics: the experimental 32-bit Windows build no longer records its manual-update policy as an updater failure on every launch, and each session's start in the report names the build version and architecture, so a report can tell which build a previous session ran (GH #594).

## [0.6.986] - 2026-09-25

### Fixed

- On Android 11 to 14 shared storage, creating, saving and renaming pages
  failed with "Invalid argument (os error 22)", because the storage refuses
  the rename that is guaranteed never to overwrite a file. Tine now checks
  that the name is free and renames without the guarantee on storage that
  refuses it. The same applies to network drives (NFS) that refuse it
  (GH #538).
- Renaming a page that many pages link to, or a sync tool changing many
  files at once, no longer holds up searches and references while Tine updates
  its index. The update is written as one transaction instead of one per 32
  pages, and copying the index's log into the index file moved off the update
  onto a background thread. On a 10,000-page graph a rename now writes about
  a third as much (603 to 200 MB) and finishes in half the time; on Windows,
  where each of those copies flushed the disk, a rename took about a minute
  (GH #543). Once copied, the log is emptied, so the next launch does not
  copy it again. Internal: tine-storage v0.28.2.
- Typing in a block no longer resends the list of every linked page name to
  the editor after each save when no link changed: a precision loss in the
  check made it resend all of it, 307 KB on a 10,000-page graph (GH #543).
- A save refused to protect data in the file, such as a page with unresolved
  merge markers or a page-header property moved into the outline, is now
  reported once and not retried. v0.6.985 said this was fixed, but the app
  still received the refusal as `unknown` and retried it (GH #535, GH #546).
- When a save fails because the device refuses a file operation, the message
  now names the operation and the system's error number, so a report or
  screenshot tells which step failed (GH #538, GH #590).

- Search no longer treats letters that differ by a mark as the same letter
  where the mark makes a different letter or syllable: `か` no longer finds
  `が`, `и` no longer finds `й`, and in Hindi, Thai or Tibetan a vowel sign
  or virama is no longer dropped, so `क` no longer finds `कु`. Accents still
  fold as before (`cafe` finds `café`, `γεια` finds `γειά`), `елка` finds
  `ёлка`, and `lodz` now finds `Łódź` (likewise ø, đ, ħ, ŧ). The first launch
  after this update re-indexes the graph once.
- A Ctrl+K search of one or two Chinese, Japanese or Korean characters, such
  as `会议` or `東京`, now reads an index of those short words and visits only
  the matching blocks. Before, it scanned every block, which for a rare word
  took about 1.5 s per keystroke on a 10,000-page graph. Unlinked References
  of a one- or two-character page name and `content match` queries use the
  same index. It is built during the same one-time re-index as the change
  above (GH #543). Internal: tine-storage v0.28.0, projection schema 31.
- Reopening a graph no longer makes Ctrl+K, Linked and Unlinked References,
  query blocks, the page list and block reference counts wait while Tine
  compares the graph on disk with its search index. Until that comparison
  finishes they answer from the index as you left it, and they update by
  themselves when it finishes, so a page edited in another app while Tine was
  closed shows up then. Edits you make meanwhile show up at once. Actions
  that depend on the answer, such as creating, renaming or deleting a page,
  inserting a template or exporting, still wait for the comparison (GH #550).
- Reopening a graph no longer waits for a full check of the search index
  before Ctrl+K, references and queries answer: that check took over a second
  on a 10,000-page graph at every launch. The index is now checked in the
  background, and only after the computer or phone restarted or once a week;
  a phone closing Tine in the background never causes a check or a rebuild.
  Damage the check finds still rebuilds the index (GH #550).
- A block reference whose target cannot be found now shows its full
  `((…))` text, as Logseq does, instead of the first eight characters of its
  id. This includes `(((uuid)))`, which Logseq and Tine both read as a
  reference to the id `(uuid`; write `( ((uuid)))` or `[label](((uuid)))` to
  show a reference in parentheses (GH #589).
- Linked and Unlinked References no longer lose blocks from pages you edited
  before restarting Tine. A block you added or moved on a page in one session
  went missing from other pages' reference panels after a relaunch, and stayed
  missing until that page was edited again. Looking such a block up by its
  id after a relaunch works again too. The first launch after this update
  re-indexes the graph once (GH #594).
- When the search index cannot be built, Linked and Unlinked References and
  query blocks now say so instead of staying empty or "indexing" for the rest
  of the session. Tine tries a failing build at most three times; after that
  those panels show "couldn't be built" with a short code, a **Retry** button
  and **Create diagnostic report**, and a relaunch tries again. Each failed
  attempt is recorded in the diagnostic report as a fixed code with no graph
  content. While the index is still building, Linked References shows
  "indexing…" instead of hiding, and reads that can fall back to the pages
  themselves, such as the page list, wait at most a minute for the index.
  A page Tine cannot read, or one deleted while Tine was not watching, no
  longer makes Linked or Unlinked References read every page in the graph
  (GH #594).
- **Ctrl+K** answers a one- or two-character search in a large graph in a
  fraction of the time: such a search now reads only the most recent blocks
  and says **More matches exist** when older ones may match too, where it
  could take over a second on a 10,000-page graph. A search in Chinese,
  Japanese or Korean, where one or two characters are a whole word, still
  searches every block. While the index is first being built, Ctrl+K answers
  from the pages up to several times faster, and it switches to the index
  sooner once the index is ready. While you type, the
  previous results stay on screen until the new ones arrive instead of
  blanking on every key, and **Enter** waits for the new results. With
  `--debug`, the log says whether each search was answered by the index or
  by scanning pages, and how long it took (GH #543).
- On a Mac, Tine now declares macOS 12.3 (Monterey) as its minimum, and the
  startup message for a too-old web engine no longer says to update Safari: on
  older macOS, updating the Safari app does not update the engine other apps
  use, so the advice could not work (GH #572).
- On Windows and macOS, a page whose name differs from its file name only in
  case (for example **Contents** stored as `contents.md`) opens and can be
  edited again. It failed with "could not be activated for editing" when
  opened as the home page, from search or from the sidebar, and it could
  appear twice in search. A file renamed by case only outside Tine, for
  example by another device, is now listed once under its new name, and a
  tab or Recent entry saved under the old spelling opens again (GH #597).

## [0.6.985] - 2026-09-24

### Changed

- The search index now keeps every page current by one rule: each change
  carries the moment it was made, and an older change never overwrites a newer
  one. At launch Tine compares each file with the index without parsing
  unchanged pages, so after pages change elsewhere or while Tine was closed,
  only the changed, added or deleted pages are re-indexed; a larger change
  still rebuilds it once. A cold, stale, damaged or configuration-changed
  index is rebuilt in an unpublished file and appears only when complete. An
  index holding inconsistent entries is rebuilt once instead of retrying
  forever. Query results now list pages in file-path order, so a page created
  this session takes its place instead of appearing last. The fixes below
  marked GH #543 condense 118 individual entries; the full list is in
  `docs/releases/v0.6.985-gh543-details.md` (GH #543).
- The Guide's platform pages now describe the iOS TestFlight beta (themes
  work, plugins do not run yet) and F-Droid updates for Android.
- Spell-check language names in Settings now use the standard
  "Language (Region)" form, e.g. "English (United States)" and "Spanish
  (Mexico)" instead of "American English" and "Mexican Spanish", so regional
  variants of one language sort together. Contributed by mikob (GH #580).
- Diagnostic reports now record when Tine was closed through the
  unsaved-changes warning with the user choosing to discard, with the reason
  (a failed save or one still running) and the number of affected pages, but
  no page names. Before, such a session read as an ordinary clean exit
  (GH #540).
- Internal: compact-projection P1 moved tine-storage through v0.25.0 and
  v0.26.0. v0.25.0 deletes the Managed
  Storage half of the crate (durable batches, local journals, sealed digests,
  the oplog frontier and the managed layout — 32,640 → 11,863 source lines).
  The crate became the Direct Files durability and SQLite projection crate;
  nothing Tine used moved. At that stage, the projection schema was unchanged
  at version 29, so no rebuild was triggered. v0.26.0 then trims the crate's
  public surface to the methods Tine's Direct Files path calls (no user-visible
  change).
- Internal: Tine now pins tine-storage v0.27.0 and projection schema 30. The
  compact schema removes redundant cache data and uses one integer coordinate
  space for pages and blocks; an existing schema-29 projection is rebuilt once
  from the Markdown/Org graph, without changing graph files.
- Ctrl+K, the `((` picker and unlinked-reference search use a bounded recent-
  result window. Inline Friendly search shares their index, canonical folding
  and exact matcher, but remains exhaustive up to its 5,000-result limit and
  preserves display order.
- A cold, stale, damaged or configuration-changed search index is built and
  checked in an unpublished file, then atomically becomes ready only as a
  complete image. Before the first ready image, Ctrl+K and the `((` picker use
  the loaded graph snapshot while structured queries keep waiting; failure or
  cancellation preserves the previous coherent committed image.
- Internal: `scripts/measure-projection.mjs` runs `graph_scale_bench --root <graph>` on a real corpus and reports the compact-projection budget rows (S1 file/Markdown, S2 build write amplification, T1 build time, M1 peak RSS, U1 bytes per single-block edit, T2 Ctrl+K p95, T3 `{{query}}` p95) against `scripts/projection-budget-policy.json`; `src/projectionBudget.test.ts` runs it only when `TINE_PROJECTION_CORPUS` names a corpus. Anon baseline recorded 2026-09-19 (compact-projection P0a).
- Internal: every SQL statement tine-core sends to the search/query projection
  now passes through one door (`query/projection_sql.rs`), a blessed statement
  census exercises every shape against the pinned projection schema, and the
  storage contract lists the projection's tables as its schema of record
  (compact-projection campaign P0; no user-visible change).

### Added

- The online Guide now includes three sample journal days, so the Journals
  view shows tasks, scheduled items, a live query and quick-capture notes
  instead of an empty page.
- Clicking **N conflicts** opens a **Conflicts** page listing every page that needs a decision, grouped by source, with how many blocks are left on each. Click a page to resolve it, or shift-click to keep the list in view beside it; rows disappear as pages are resolved. The conflict lists in Settings → Backups & recovery moved there, including **Discard copy** for a sync copy whose page no longer exists. Suggested by EllisMorrow (GH #536).
- Live exports now have shareable page and block links. With one pane and one
  tab, the browser address follows navigation; the page and block menus provide
  explicit copy actions, and opening a link restores its page or block in the
  read-only exported app (GH #182).
- Tine's desktop binary now has a documented command-line interface: `--help`
  and `--version`; explicit `open` and `capture` commands; create-only static
  and live graph exports with graph-relative output and an explicit `--replace`;
  and a read-only `doctor` check. Existing `tine GRAPH` and `--capture`
  invocations remain compatible. Linux packages install a generated `man tine`
  page (GH #567).
- Running with `TINE_DEBUG=1` (or `--debug`) now records the search index's
  lifecycle: when a validation starts reading the graph, how long that read
  took, how many pages it queued, each worker turn's duration and rows, and when
  a staged build becomes ready. Without the flag nothing is recorded (GH #543).

### Fixed

- Ctrl+K and the `((` picker remain useful while the query index is
  unavailable: they search one already-loaded parsed snapshot in document
  order and rerun against ranked results when the complete index becomes
  ready. Structured and inline queries still wait for it. Building a large
  graph's index the first time is about 45% faster (10,000 synthetic pages:
  47.5 s to 26.2 s on Linux; performance-only, same schema, nothing is
  rebuilt), and opening a large graph no longer spends most of its time
  re-reading the index it is building. Search and page autocomplete answer
  within seconds of launch instead of after a half-minute read storm, and a
  search typed during launch validation reports "indexing" and retries instead
  of starting a second build (GH #543).
- Opening a large graph no longer parses every page beside the search-index
  check. Page lists, aliases, reference counts, block references, embeds,
  templates and the calendar answer from the index or wait for its check, and
  opening today's journal or editing, saving or deleting a page meanwhile no
  longer throws the check away. A named page such as a restored tab or a
  favourite opens straight from its file during launch indexing: 4 s to 1 ms
  on a 10,000-page graph. When two files claim the same page name, the file
  named for the page is now the one opened. A journal named by a date
  `title::` under a journal title format without a year now lists as a journal
  with its calendar day (GH #543).
- Common actions on a large graph no longer make Tine re-read, re-parse or
  re-check the whole graph: renaming, merging or deleting a page, a
  journal-format migration, switching graphs or reloading settings during
  indexing, an edit landing as the index check finishes, and opening or saving
  while another edit is being indexed. Creating the first page or journal day
  after reopening checks the name against the index (416 ms to 23 ms on a
  10,000-page graph). Saving during indexing no longer queues extra lookups,
  reference counts or alias reads per save. Indexing runs from one background
  owner, so a page that always fails to index costs a few spaced-out retries
  instead of a whole-graph pass after every edit (GH #543).
- Search, queries and page lists no longer get stuck waiting for the index, in
  some cases for the rest of a session with nothing left running to do the
  work. This could follow a failed index update or indexing step, renaming a
  page whose content could not be read, creating or renaming a page while the
  index still listed a deleted page, two parts of the app reading the graph at
  once, or a rename or delete during a rebuild. Launch indexing now always
  reports that it ended, even when it fails; before, page aliases,
  block-reference counts and reference-only page names never appeared for that
  session. A search during a rebuild says the index is not ready instead of
  returning nothing (GH #543).
- Search now describes the files on disk. A rename, merge or rescue no longer
  leaves search answering from the page it used to be, and a merged-away page
  can no longer come back. Duplicate journal days, journal filename migration
  and migrated PDF highlight pages no longer leave duplicate or trashed text
  findable, and edits to either file of a duplicate day reach search. A merge,
  rescue, delete, move or save that fails part-way leaves search matching what
  is really there. A late parsed copy of the graph can no longer undo a save
  in search (the file on disk was never affected), and pages that change,
  open, fail or recover during the index check reach it (GH #543).
- One page file Tine cannot read (invalid UTF-8, unparseable, locked, or still
  arriving from a sync service) no longer blocks creating every new page,
  keeps the index "not ready", or makes page listings parse every page. Tine
  says once which file it could not read; only a new page whose name that file
  could hold is refused, and that refusal, like a rename the file blocks,
  names the file. Fixing, restoring or deleting it clears the record. The page
  keeps what was indexed for it until it can be read again. Exporting,
  printing, renaming or deleting on a graph whose files cannot be read now
  reports that instead of exporting an empty site (GH #543).
- Settings now apply in place. Changing the home page, the format for new
  pages, a display-only setting, dismissing the Guide notice, or editing a
  setting in `config.edn` outside Tine no longer reloads the graph, restarts
  indexing, cancels a print or closes an unsaved-edit recovery. Every outside
  change to `config.edn` is now picked up, and `:hidden` updates All Pages and
  page links without a restart. A setting changed while the graph reopens is
  no longer lost (a favorite added then could vanish from `config.edn`).
  Aliases, links and reference counts follow a reopened graph at once, and a
  link no longer opens a page that merely declares its name as an alias. (GH
  #543).
- Tine now reports when the system refuses to watch a graph folder (for
  example at Linux's inotify watch limit) and checks it for outside changes,
  including `config.edn`, every few seconds by polling instead of missing them
  silently, catching up once watching works; graph-wide settings such as the
  journal title format take effect there too. Deleting or renaming a page
  outside Tine, or changing a setting, no longer rescans the whole graph
  folder; only a removed folder that held pages still does. Restoring a backup
  no longer processes restored pages twice, a sync tool redelivering a
  duplicate journal day's file unchanged no longer counts as an edit, and an
  outside edit the watcher first missed no longer stays out of search (GH
  #543).
- Windows and graph switches keep to their own graph. A graph change or
  finished launch in one window no longer makes another window reload, rebind
  or stop waiting, and after switching graphs the previous graph's conflict
  banners and favourites order no longer show on the new one. Closing a window
  releases its index at once; switching back to a graph Tine is still
  releasing, or opening one another Tine instance is still indexing, now waits
  and then indexes instead of leaving search without an index. An HTML export
  stops if its window switched graphs, and failing to update the recent-graphs
  list (for example on a full disk) no longer fails the open or skips indexing
  (GH #543).
- The indexing progress bar now shows while search waits for the index to be
  repaired, during a later rebuild in the same session, during whole-graph
  page reads (also when the index is ready, for example while finding unused
  assets), and for the whole build, including the first pass that reads every
  page, where Ctrl+K's progress line vanished for minutes and re-ran the
  search repeatedly; it now says it is indexing until it knows how many pages
  there are. It no longer reports a refreshed graph finished before it starts
  indexing, hides for a second on a repaint, freezes behind a page listing, or
  goes blank while the index is being written (GH #543).
- The app no longer freezes while Quick Capture suggests pages during
  indexing, while the journal title format changes, or during graph-wide
  listings (journal conflicts, filename migrations, asset trash, installed
  plugins, spell-check dictionaries) and large asset reads, imports or backup
  pruning; that work now runs off the main thread. Exporting query results or
  the graph to HTML during indexing waits for the index and then exports,
  instead of showing the wait as a failure. Linked and unlinked references in
  the right sidebar refresh after a rename, backup restore or journal-format
  change, moving between pages during indexing no longer shows linked
  references as failed, and a pinned block is removed at launch only when it
  no longer exists (GH #543).
- A search index file damaged badly enough that SQLite will not open it is now
  deleted and rebuilt from your Markdown (nothing in the index is a source of
  truth); several searches failing at once no longer rebuild it twice; and a
  damaged index no longer keeps answering or keeps a CPU core busy. A query
  with a very long `(or …)` or `(and …)` list (about a thousand terms) now
  answers instead of failing and rebuilding the whole index over and over. The
  debug report records why a query was refused instead of "other", still as a
  short fixed code, never anything from your graph. Performance: the record of
  pages changed during indexing no longer grows without bound (GH #543).
- Exports used the favorites and workflow the graph had when it opened,
  ignoring changes made since.
- When the graph's pages could not be read, the unused-assets list offered
  every asset for trashing, including media still in use. It now reports the
  error instead.
- Advanced queries written the way Logseq's documentation and many
  `config.edn` files write them now run: `[?b :block/marker "TODO"]`, a marker
  or date variable narrowed by `contains?`, `=`, `not=`, `<`, `<=`, `>` or
  `>=`, the block's journal page and journal day, and
  `(not [?b :block/scheduled ?d])`. Before, these were refused as
  unsupported, and a `not` or `or` Tine only partly understood ran as the part
  it understood, so an "overdue" query could list scheduled tasks. Such a
  `not`/`or` is now left out whole, so a partial answer can only be wider than
  the query, and says so (GH #542).
- Opening a graph no longer rebuilds its search index from scratch on every
  launch. The Journals view reads its first days before the index has been
  checked, and those reads were given index positions that collided with the
  ones already stored, so the index was thrown away and rebuilt each time,
  a large, repeated write on every open (a ~40-second open was reported on an
  Android phone). Pages read at launch now keep
  their stored place, and unchanged ones are not re-indexed at all (GH #550).
- Two more pieces of whole-graph work are off the path to the first journal
  on every open. Today's journal is found from its date instead of by listing
  every file in the graph first, and the automatic launch backup now waits
  until startup has finished (the background indexing is done and the app has
  been quiet for a few seconds) instead of copying the whole graph one second
  after open, where it competed with the first page for the disk (GH #550).
- The online Guide at tine.page showed emoji in a monochrome outline font.
  Published pages now use the browser's color emoji font; the desktop editor
  on Linux keeps the monochrome font that avoids the WebKitGTK emoji
  crash (issue #76, unchanged).
- On a Mac whose web engine is older than Safari 15.4 (for example Big Sur
  with Safari never updated), Tine now says so at startup and explains that
  updating Safari fixes it, instead of opening with every page failing to
  display. The iOS build now requires iOS 15.4 (GH #572).
- On Android storage that refuses Tine's atomic "rename without overwriting",
  a settings write could leave `logseq/config.edn` hidden under a `.retired`
  name, after which the graph failed to open with "Invalid argument". Tine now
  checks the rename works before touching `config.edn`, and a graph already
  affected opens again with its settings restored (GH #538).
- The Journals view no longer shows "No journal entries found" when the graph
  folder holds something that is not a page, such as a symlink, an editor lock
  file, or a file the system cannot read (for example an iCloud file that is
  not downloaded). Such an entry also no longer stops today's journal from
  being created or pages from being renamed, and a day that cannot be opened
  no longer hides all the others (GH #385).
- A graph no longer opens with every page blank because one item in its folder
  cannot be read (for example a locked file, an unreadable folder, or a file
  with an unusual name). Tine now skips that item and shows the rest. Opening a
  large graph also no longer freezes the app for several seconds while it
  checks for conflict copies (GH #332).
- The default journal template could be applied again over text typed into a
  nested block of today's journal, replacing it. Text anywhere in the journal
  now counts, so the template never overwrites it (GH #550).
- With a custom journal title format, opening a graph no longer tries to write
  the journal template over today's journal delivered by a sync app, which
  caused a hidden save conflict on every launch (GH #550).
- A save conflict no longer ends up with a comparison that can never load. If
  Tine lost track of the conflict in the split second after it happened (for
  example because another page was deleted or renamed at that moment on
  Windows), the comparison failed, and after a restart it failed every time.
  Tine now compares your draft with the file as it is on disk instead, as it
  already does for any conflict it restores after a restart (GH #490).
- A page whose first bullet is a numbered-list item keeps saving. Making the
  first bullet of a new page a numbered item and then typing its text could
  leave the file holding only `logseq.order-list-type:: number`, with every
  later save of that page failing (`reason code: unknown`) until Tine was
  restarted. Tine had taken the empty numbered item for page properties; it now
  stays a list item (GH #540).
- A save Tine refuses in order to protect what is already in a file (a page
  header, merge-conflict markers, an Org file it cannot reproduce) is no longer
  retried and reported as `reason code: unknown` "after 3 tries" while the page
  silently stops saving. One message stays up until the page saves again, says
  the edits are kept in this window, and **Review unsaved** opens the draft to
  copy it or open the page (GH #535, GH #546).
- Typing a page's alias after `[[` or `#` now offers it, and the row says
  which page it is an alias of. Choosing it inserts the alias as you wrote it,
  and the link opens the real page (GH #558, GH #482).
- One page that cannot be saved no longer blocks every rename in the graph.
  A rename used to need every open page saved first, so a single page whose
  save kept being refused made every rename fail until you deleted and
  recreated that page. Now such a page stops a rename only if the rename would
  change it, or its unsaved text mentions the old name, and the message names
  it. After a rename Tine reloads only the pages the rename changed, so
  unsaved edits on every other page are kept (GH #535).
- Renaming a page that many other pages link to is much faster in a large
  graph. Every file the rename rewrote re-listed the whole pages folder to
  check for names that differ only in case or accents, so the cost grew with
  the number of linking pages times the size of the folder; the folder is now
  listed once per rename. On an 8,000-page graph, a rename touching 800 pages
  went from about 2.6 s to 0.8 s of file work, and time now grows in step with
  the graph. The rename still reads every file once, and the app still reloads
  the graph afterwards (GH #406).
- Editing a page's properties no longer raises a save-failure toast while you
  are still typing them. Page properties written as the first bullet of a page
  are saved into the file's own header, but Tine kept treating them as an
  ordinary bullet afterwards, so a half-written `key:: value` line proposed a
  change the save path is required to refuse — surfacing mid-edit as
  "Couldn't save … after 3 tries — (reason code: unknown)". Tine now follows
  those properties into the file, and an invalid page header is reported when
  you finish editing it instead of on every autosave; the page saves by itself
  as soon as the properties are valid again (GH #546).
- "Export to PDF…" is no longer offered on Android and iOS, where it could not work: a mobile WebView cannot print, so the option silently did nothing. Choosing it from the command palette or a shortcut now says PDF export needs the desktop app instead of opening a dialog that leads nowhere (GH #560).
- "Export graph to HTML" now says why it exported nothing when a graph has no public pages, instead of reporting "Exported 0 pages" with no explanation. Only pages marked `public:: true` are exported, as in Logseq (GH #560).
- Saving a page no longer fails when the file is also hard-linked somewhere else. Graphs managed by git-annex (`annex.thin` mode links every page into `.git/annex/objects/`) or by a deduplicating tool refused every save with a physical-resource alias error, so the graph could be read but never edited. Tine now refuses only the case it can actually name - two pages inside the graph sharing one file - and only where it already knows the whole graph, which is page creation (GH #571, GH #555).
- A page that is also hard-linked elsewhere (git-annex, a deduplicating tool) can now be renamed; before, such a graph could be saved but every rename failed with a physical-resource alias error. Opening a graph no longer fails when a crash-recovery copy of a page has picked up a second link, and edits made outside Tine to such pages no longer force a full re-index. Two pages inside the graph sharing one file are still refused, with both named (GH #571, GH #555).
- A graph inside a Cryptomator or VeraCrypt vault (and any other user-space
  volume) can be created and opened again. Windows asks the volume driver to
  resolve a path to its final name, and these drivers are allowed to answer
  "this volume has no recognized file system" — which Tine treated as a broken
  path and refused, after it had already created the graph folders. Tine now
  falls back to the plain absolute path when the driver cannot answer; the
  no-follow open that actually protects the graph tree is unchanged. Saving on
  such a volume was affected by the same call and is fixed with it (GH #561).
- A query whose results are pages — `{{query (page-property tags x)}}` and any
  other page query — now shows those pages in every display view. Table and
  Board said "No results" and Search reported a count of 0, because those three
  views read the block results a page query never produces, while List read the
  pages. The page results were always there: the summary panel went on counting
  them correctly beside the header's 0. Changing the view now changes only how
  the same matches are drawn, and the count is the count of what is on screen
  (GH #547).
- Typing a `[[` page link on a large graph no longer re-reads the whole
  reference index on every lookup. Offering page suggestions needs the set of
  page names the graph links to, and the index answered that by handing back
  one row per link — 110,000 rows to name 10,010 pages on a 10,000-page
  graph — which took about 1.4 seconds every time it was asked, whatever was
  typed. That set is now remembered until the graph changes, so a lookup takes
  about 10 milliseconds. Page autocomplete, the quick capture picker, the query
  sheet's page field and the settings page picker all share the one answer,
  and a newly linked page still appears immediately
  (REG-QUICKSWITCH-REFERENCE-NAMES-MEMO-001).
- The first `[[` page lookup after an edit is no longer slow either. Remembering
  the set of linked page names fixed every repeat lookup, but the first one
  after each edit still had to read the whole reference index. The index now
  keeps those names in an order it can read straight through, without consulting
  the pages themselves, so collecting every linked name on a 10,000-page graph
  takes about 20 milliseconds instead of 1.3 seconds. Two consequences worth
  knowing: the first launch after this update rebuilds the graph's search index
  once, which takes longer than a normal start, and the finished index uses
  about 5% more disk. Saving is unaffected
  (REG-QUICKSWITCH-REFERENCE-NAMES-INDEX-001).
- Searching a large graph no longer reads every block for every keystroke.
  Ctrl+K asked SQLite to materialise and rank every block in the graph and
  then keep the matches, and it did that twice per keystroke: once for the
  block results, and again to work out which pages had matching content. On a
  10,000-page graph each keystroke cost about 4.5 seconds whether it matched a
  hundred blocks or none at all. Both reads now start from the substring index
  and visit only the blocks that can possibly match, bringing a selective
  search down to about 1.7 seconds. A needle common enough to match more than
  twenty thousand blocks still uses the old plan, which is genuinely the
  faster one at that point. The answer is unchanged: the exact text predicate
  still decides every row (REG-FRIENDLY-BLOCK-CANDIDATE-BOUND-001).

## [0.6.984] - 2026-09-16

### Added

- While a large graph is being indexed, the toolbar shows how far it has
  got — checking, reading or building the search index, with a page count —
  so a long first open no longer looks stuck. Tine stays usable meanwhile
  (GH #543).
- **A part of Tine that fails now says so, where it failed, with a Retry — instead
  of leaving the window blank.** Until now a single unreadable value anywhere in
  the interface tore down the whole render and showed nothing at all, with no
  message and no way back except restarting; at least one report of an "empty
  app" was this, not lost notes. The page, the sidebar, Linked and Unlinked
  References and the conflict panel now each fail on their own: the region that
  broke shows what went wrong and a **Retry** that re-renders just that region,
  and everything else keeps working. If the failure happened while Tine was
  still waiting on a slow backend operation, the message says how many
  operations are outstanding and how long they have been running, since that is
  usually the real explanation and retrying is usually the fix
  (UI-REGION-FAILURE-BOUNDARY-001, GH #490, GH #332).
- **A background load that fails now costs only the thing it was loading, and a
  panel that cannot fetch its contents says so rather than drawing itself
  empty.** Every value Tine fetches in the background — syntax highlighting, a
  typeset formula, a page preview, the references to a block, the results of a
  query, the list of pages — used to throw when its fetch failed, which took
  down the region around it. Each of those places already had a written answer
  for "no value yet", and none of those answers could ever run. They run now: a
  code block that could not be highlighted shows as plain text, a formula shows
  its LaTeX, a preview shows nothing in its place, and the page carries on. For
  panels where being empty would instead assert something false — "no references
  to this block" when Tine merely could not look — the panel keeps its heading
  and controls and shows **Couldn't load …**, with a **Retry** where refetching
  is possible (UI-RESOURCE-READ-FALLBACK-002, GH #490, GH #332).
- **Any property can be edited from the UI, on a page or on a block.** The
  properties form offered five fixed page keys and nothing at all for blocks, so
  every other `key:: value` line had to be typed by hand. Use **Page actions**
  beside a page title, or right-click the title, for **Page properties…** (or
  type `/page properties`), and right-click a block for **Properties…**: the
  form lists the properties that are really
  there, **Add a property** takes any key you like, and any non-preset key can be
  removed outright. A key is accepted exactly when the property reader can match
  it back, so anything that can be added can also be changed and removed —
  including keys that are not plain ASCII. A read-only page offers no property
  editing at all (UI-PROPS-ARBITRARY-EDIT-164, GH #164).
- **Export…** on any query publishes the pages its results live on as a
  standalone HTML site under `published-queries/<name>/`, regardless of
  `public::`. The dialog reviews the page list first; a block query exports
  whole pages and says so. Links to pages outside the export stay inert,
  nested queries show only in-export results, and referenced images and files
  are copied into the folder so it can be moved anywhere. An export that
  would copy more than the new **Query export size limit** (Settings → Graph)
  stops and offers the setting; a taken name can be replaced (the previous
  export is kept in recovery) or given a separate folder. `published-queries/`
  is never read back as pages. Queries inside the exported pages are run the
  way the app runs them (`<% current page %>` resolves to the page, `#+BEGIN_QUERY`
  blocks keep their table view).
- A query export also ships an **app version**: served over HTTP, the folder
  opens as a read-only copy of Tine over a snapshot baked at export time — the
  query's results on the export's own home page, Ctrl+K page navigation,
  Linked References and block previews, with every answer computed by Tine at
  export time and nothing editable. Queries show the results they had when
  exported, under the view they had; view changes and new queries are refused with a typed
  reason. `index.html` opened from disk, or with `?static`, keeps the plain
  static site.

### Changed

- Settings now has one **Help & diagnostics** tab containing the flight-recorder
  report, synchronized-graph verification, and the parser comparison. The parser
  comparison no longer offers known intentional lsdoc differences, such as
  dollar math preserved inside Markdown emphasis, as reportable bugs.

- **In Unlinked References, the highlighted mention is now the control.** Click a
  highlighted word to open its source page with that exact mention selected. The
  numbered jump circles now appear only when the excerpt cannot show every
  mention — on a short block they repeated what the highlighting already said —
  and **Show full block** marks every mention instead of dropping the
  highlighting. Every jump, in both reference panels, now lands on the mention
  *selected* rather than leaving an invisible caret on it, which is what made the
  circles look inert on iPhone and iPad. Unlinked-reference highlighting also now
  uses the same colour as search and the quick switcher; it had been a much
  fainter tint. (GH #200)

- **Managed Storage, the experimental Testing-only sync mode, is removed.**
  Direct Files is Tine's only storage mode. A graph that used Managed Storage
  opens as an ordinary Markdown/Org graph, and sync between devices stays with
  your own tool, such as Syncthing or Dropbox. Any future built-in sync will be
  designed afresh.

### Fixed

- Expanding a large outline no longer mounts every off-screen block embed or
  query before visible Linked References can render (GH #408).
- Renaming a namespaced page now updates an own `title::` property that carried
  its old identity, so the renamed page opens at its new route and remains there
  after restart (GH #451).
- Windows session shutdown now terminates Tine after its bounded durability
  drain instead of leaving the process alive until Windows force-closes it
  (GH #455).
- Wide query tables and sheets inside a block keep their left edge aligned with
  the owning bullet and scroll internally (GH #473).
- Linked References on a journal now include references written with another
  accepted spelling of the same date, such as `[[2026-09-20]]` for
  `Sep 20th, 2026` (GH #481).
- Returning from Android's photo/file picker no longer discards the editor that
  initiated the capture before the saved asset link can be inserted (GH #493).
- A bare block reference now renders every line after a soft line break instead
  of showing only its first line (GH #506).
- Cold graph opening no longer runs an independent whole-graph parse for page
  inventory alongside the shared startup parse, reducing first-open contention
  on slower devices (GH #550).

- **Page properties on an Org page are written in Org's own form.** Setting a
  page property such as `tags` on an `.org` page put a Markdown
  `tags:: reference` line into the file's header, which Org does not define as a
  property — so neither Tine nor Logseq read it back and the property silently
  did not exist, while the app showed it as saved. Tine now writes a
  `#+tags: reference` file directive, the same form Logseq writes
  (UI-ORG-PAGE-PROP-BYTES-164).
- **A property whose key is not plain ASCII can be changed and removed again.**
  A key such as `klíč::` could be created once and then never matched, so
  editing its value added a second line with the same key instead of replacing
  the first, and deleting it did nothing — while the page went on listing the
  property (UI-PROP-KEY-GRAMMAR-164).
- Search no longer stays on “Indexing — waiting for search to be ready…”, and
  the search index is no longer rebuilt from scratch on every launch. Opening a
  graph threw its saved index away and re-indexed every page, so on a large
  graph (roughly 10,000 pages and up) Ctrl+K and the search tab could stay
  unusable for many minutes and the app kept working the disk while nothing was
  happening. An unchanged graph now reuses the index it already built, and only
  pages that actually changed are re-indexed (GH #543).
- **Each search on a large graph is also roughly twice as fast.** Every search
  used to re-fold each block's text while ranking it; it now reads the folded
  text the graph index already stores, which is the same comparison done once at
  indexing time instead of once per block on every keystroke. Results and their
  order are unchanged. Indexing a graph for the first time still takes time
  proportional to its size, and search on a very large graph is still slower
  than it should be. (GH #543)
- While search waits for the index, a rebuild now says it is rebuilding instead
  of showing the general indexing message, so a long wait is distinguishable
  from a brief catch-up.
- **Undoing a move between pages can no longer lose the moved blocks.** Undo and
  redo of a cross-page move (a drag, a journal-day move, or a carry) now write
  the page that regains the blocks first and hold the other page's save until it
  lands, inside the same crash-recovery record the original move used. Before,
  both pages were saved at once, so if the regaining page's save was refused —
  for example because another program had changed that file — the other page's
  removal could still be written and the blocks were left in neither file.
- **Two quick nudges of a selection across a journal-day boundary no longer
  duplicate a block.** Repeating the move shortcut while the first move was still
  saving could add the same blocks to the target day twice, which then appeared
  twice and was written to the file twice.
- A move between pages that cannot start because a page has unsaved changes now
  always says so. Keyboard moves across a journal-day boundary failed silently.
- Typing ``` to start a code block lets you set its language again. The three backticks used to drop the cursor straight inside the block, which hides the line the language goes on, so there was no way to choose one except the `/Code block` command. The language list now opens on that line; pressing Escape puts the cursor inside the block as before. (GH #507)
- Typing a workspace name with Chinese or another input method (IME) now works. The name field used to be rebuilt on every keystroke, which cancelled the character being composed. (GH #498)
- Returning to the browser tab of a published export no longer shows a "couldn't finish checking for external changes" error. The read-only export has nothing to re-check, so it no longer tries. An export also no longer shows a stray “⊞ Table” button on every page, or an error after zooming or scrolling a PDF. (GH #549)
- Carrying unfinished tasks to today while today's journal had a sync conflict no longer lets a later edit to one of the earlier days delete those tasks from that day's file. Tine now keeps the earlier days unchanged on disk until today is saved, as it already did for other block moves. Moving blocks into the same page twice before it saved also no longer leaves the first move's source page unable to save.
- Queries answer every comparison they accept. `like` on `task`, `priority`
  and `page.namespace` (for example `task like 'DO%'`), `page.journal != …`,
  `page.name not in (…)` and `content in (…)` / `not in (…)` used to return
  nothing. `like` on a date or checkbox (`scheduled`, `deadline`, `page.day`,
  `page.journal`) is now reported as an error instead of silently matching
  nothing.

- Quitting Tine right after saving no longer throws away the copy of that
  page Tine keeps for merging sync conflicts. Tine now waits up to 0.2 s at
  quit for those updates, so a later conflict on the page still gets
  three-way merge suggestions instead of more lines to review by hand.

- While the query index is still building, property autocomplete now offers
  an Org page's own properties (its `:PROPERTIES:` drawer) and no longer
  offers a `key::` line that sits inside a code block, the same suggestions
  it shows once the index is ready.

## [0.6.983] - 2026-09-14

### Added

- **Commands can have no keyboard shortcut** without becoming unavailable in
  the command palette. Shortcut recording can be cancelled, and help reflects
  cleared bindings (GH #523).

- **Reset interface zoom** is available in the command palette (GH #522).

- **Changes from a long-absent device now merge automatically.** If an older
  incoming change falls behind this device's compact local history, Tine
  rebuilds that history, waits for any still-arriving prerequisite, and resumes
  editing by itself without asking you to reopen the app or merge manually.

- **All of a query's display settings, in one place.** A query block carries six
  presentation facts — the view, what the results are grouped by, the sort order,
  which columns show, what the footer totals, and a row limit — and until now the
  controls beside a query could state one and a half of them: `+ sort` held one
  sort, `+ summarize` held one total and one grouping, and the column list, the
  view and the limit had no inline control at all. A **Display** button in the
  open sheet now holds all six. The sort, column and total lists are real lists:
  add to them, move an entry up or down, remove one. A second sort or a second
  total is editable rather than invisible, and a setting Tine's controls do not
  cover is left exactly as your file spells it. Every change is one undo step and
  one ordinary property line.

  A **query table** now saves what you do to it, too. Clicking a header sorts the
  results and keeps that sort in the note — ascending, descending, then off.
  Where the engine cannot sort by a column (the title, the task marker, tags, a
  computed column) the table still sorts what is on screen and says **Table-only
  sort**, so the difference between *sorted* and *saved as sorted* is visible
  rather than found after a reload. Dragging a header saves the column order, and
  a column's footer cycles count / sum / average.

- **Picking a field now shows you your own graph.** Adding a condition used to
  ask which KIND of thing you wanted first, and then — for a property — offer an
  alphabetical list of every key in the graph, with no counts and no types, in
  which a key you use four hundred times sat below one you used once. Changing an
  existing row's field asked the same question again through a different control.
  Both are one list now, and it is your graph: the built-in fields first, then
  every property key you actually use, commonest first, each row saying what type
  Tine has observed for it (and what you declared, when you have), how many
  blocks or pages carry it, and a few of the values it holds. Type to narrow it.
  A key the list does not already offer where you need it is offered by name —
  **Use "…" as a block property**, and on a block query **Use "…" as a page
  property** for the same key read off the block's own page — each with its
  honest `0 blocks today`. That is how a key your graph has not got yet, and a
  key it has only on pages, both stay writable. A graph with thousands of keys
  opens as quickly as a small one — the list draws a screenful at a time — and
  the arrow keys reach any of them, including on a phone-width window, where the
  sheet scrolls to bring your own properties into view.

  While Tine is still reading your graph's properties, the list says so and
  keeps the built-in fields usable; it does not show an empty graph. A property
  condition waits for that answer rather than guessing that the key holds text —
  which matters most right after you declare a type, when the old answer is the
  wrong one. Your chosen key and anything you have typed are kept while it waits.

  Built-in fields — *Task marker*, *Scheduled*, *Page / tag reference* — show no
  count. Tine keeps no statistics for those, and showing a borrowed number would
  be telling you something it never measured.

- **The query text is always there, and it answers back.** The box holding the
  query's text used to be a collapsed *Query text* twisty at the foot of the
  sheet — the one control that can say everything the rows cannot was the one
  control you had to know to look for. It is now simply part of an open sheet,
  and Tine reads what you type as you type it. When it cannot read something it
  says which word, offers **Show me** to select that word in the text, lists the
  spellings it does know and the property keys your graph has that look like it,
  and points at the Guide's query-language reference. Your results stay on
  screen, greyed, while the text is broken — a typo is not an empty graph — and
  **Save query text** only ever saves the text that is in front of you. The
  `⟨advanced⟩` row is a button now: press it and the cursor lands in the text at
  the part the rows could not draw.

- **A query Tine understood only part of says so plainly.** It used to list what
  it could not read under a bare *No results*, which read as "here are your
  results". It now says: *Tine didn't understand part of this query, so it
  returned no results* — which is what actually happened.

- **A query block now reads as a sentence, and edits as a sheet.** The row of
  chips over every `{{query}}` is gone. At rest a query is one line of plain
  English — *Blocks where task: TODO and page: Project/Roadmap* — with the number
  of results beside it and a ⚙ to open it. Click either and a sheet opens over
  the blocks below: **Find blocks ▾ where …** on top, then one row per condition,
  each of them `field ▾ | operator ▾ | value` with a ⋮ for the rest and an × to
  remove it. **+ Add condition** adds one. Conditions can be grouped as *all of*,
  *any of*, *none of* or *not all of* when a query needs a branch. Escape, Back,
  or a click anywhere else closes the sheet and leaves the sentence. On a
  phone-width screen the sheet docks to the bottom of the window instead of
  hanging off the side of the block.

  A condition Tine cannot draw as a row is still shown — in red, with the reason,
  and removable — rather than hidden behind raw text, and a query nested far
  deeper than anyone means to read folds into one `⟨advanced⟩` row that is still
  saved, still run, and still removable. Nothing about the file changes: the
  block stays an ordinary `{{query}}` bullet, and the query text is still there
  under the sheet to read or edit directly.

- **Changing what a query selects tells you what it will cost.** Switching a
  query between *blocks* and *pages* used to silently drop the conditions that
  stopped applying — `task` means nothing for a page — so a click could delete
  half a query without saying so. Tine now re-reads the whole query first and
  says exactly what happened: *Switching to pages — 1 of your 3 conditions don't
  apply to pages (`task = 'TODO'`)*, with **Remove them**, **Keep anyway** and
  **Cancel**. Kept conditions stay visible as red rows with their reason, so
  nothing disappears behind your back.

- **A typed condition reopens as the comparison that wrote it.** `cost > 100`,
  `due before 2026-01-01` and `name starts with proj` could be built but not read
  back: reopening one showed a bare equality, and editing it destroyed the
  comparison. Every comparison the builder offers now survives the round trip, so
  a query you built last month opens with the operator you chose.

- **One `/query` command.** The slash menu had **Query** and **Query (visual
  builder)** as separate commands that made the same block. There is one now, and
  it opens the new sheet with the field chooser already up.

- **`{{query (all-page-tags)}}` works.** Logseq has this filter — every page
  that carries at least one `tags::` value — and Tine did not know it, so a
  graph written in Logseq that used it showed nothing. It now selects the same
  pages Logseq selects.

- **A query that finds nothing can say which condition emptied it.** Under an
  empty result there is now a **why empty?** disclosure: for each condition it
  shows how many blocks that condition matches on its own, and how many the
  query would match without it. A query with several conditions used to say only
  "No results", which is the one moment you most need to know which one to
  loosen. Nothing extra is asked of the engine until you open it.

- **Ctrl+Y also redoes, on Windows and Linux.** Ctrl+Z undid and Ctrl+Y did
  nothing, because Logseq binds redo to Ctrl/Cmd+Shift+Z and leaves Ctrl+Y
  unbound — so the key most editors on those platforms use for redo reached no
  command at all. Ctrl+Shift+Z is still the binding the shortcuts list shows and
  remaps; Ctrl+Y rides along as a second default, keeps one Redo row, and is
  dropped if you bind Redo to something of your own. Not on macOS, where Ctrl+Y
  is the system's yank inside every text field (GH #491).

- **You can tell Tine what a property is, and then compare by it.** Open a
  property in the visual query builder and it now names the property's type —
  `text`, `number`, `date`, `checkbox` or a page link — and whether that type was
  observed from your own values or declared. Choose **declare type…** to state it
  yourself, with a **list of** box for keys that hold several values; Tine writes
  an ordinary `tine.type::` line on the page named after the key, and
  **remove declaration** takes it away again. Declaring one is what makes real
  comparisons available: `before` / `after` / `between` for dates, `<` `≤` `>` `≥`
  for numbers, `contains` and `starts with` for text. Once a type is declared,
  Tine also tells you how many blocks disagree with it, which is usually a
  typo you wanted to find.

- **Search and the page switcher tell you when they are still catching up.**
  Whole-graph search, the Ctrl-K page switcher and the `((` block picker now read
  their answers from the same index the rest of Tine queries, instead of
  re-reading and re-parsing your pages for every keystroke. On a large graph that
  is the difference between a search that stalls and one that returns. Two things
  change on screen. While the index is still being built — right after opening a
  graph, or in the moment after a save — the switcher says it is searching rather
  than showing an empty list, and if it genuinely cannot answer it says so and
  offers to retry, instead of silently reporting that nothing matched. An empty
  result now means "nothing matches", and only that.

- **A search that returns both pages and blocks is now two results, each with
  its own controls.** A mixed query used to render one undifferentiated run of
  hits and offer one set of display settings for all of them, so choosing a
  table because the pages suited one meant the blocks got a table too, and a row
  limit meant to trim a long block list also trimmed the pages. **Pages** and
  **Blocks** are now separate sections, pages first, each with its own Display
  button, its own view, its own columns and sort, and its own row limit. Setting
  one says nothing about the other: emptying the Blocks section leaves every
  page in place, and neither section can borrow the room the other did not use.
  A section that matches nothing says so and keeps its controls, so you can
  change the setting that emptied it.

  A section that leaves its display unset still follows the query's own
  settings, exactly as before. Saying *nothing* and saying *nothing, on purpose*
  are different states and Tine keeps them apart: clearing a section's settings
  is recorded, survives a save and reopen in both Markdown and Org, and does not
  quietly revert to the inherited ones the next time the file is read.

- **Choose what makes a page a match.** A search that returns pages matched them
  on their name and aliases only. A query can now ask for pages matched on their
  **content** — a page whose own blocks satisfy the search — or on **both**.
  A page admitted by its content is returned once, showing its best-matching
  block as the evidence, and the Blocks section is unaffected by the choice.
  Leaving it unset keeps the existing name-and-alias behaviour byte for byte.

### Changed

- **Page rename scans less text in Direct Files graphs.** A controlled
  10,005-file graph completed the reference scan about 34.5% faster; the later
  whole-graph cache refresh remains a separate cost (GH #406).

- **Blocked rename/save messages identify the actual pending work**, conflicts
  or reopen requirement. This improves diagnosis of GH #535; the underlying
  reported false-conflict state is not yet resolved.

- **Default task styling** uses consistent checkbox colors, strikes through
  completed task text without its label, and applies the approved hover,
  opacity, title-spacing and primary-text theme adjustments (GH #394).

- **A query with two conditions no longer reads the whole graph to answer about
  three blocks.** Every condition in a query was asked of the index as its own
  complete list — "all the DONE tasks", "all the blocks tagged x" — and SQLite
  builds each list in full before it compares them. So a query scoped to one
  page, answering three rows, still enumerated every DONE task you have, and got
  slower as the graph grew even though its answer did not. Tine now picks the
  one condition that names a single thing (a page, a reference, a tag, a property
  value), asks the index for that, and checks the remaining conditions against
  each candidate directly — including when your query groups its conditions,
  which used to hide the useful one a level down. On a 1,045-file graph the
  three slowest queries in it went from 1.0 ms to 0.07 ms; on a thirty-times-
  larger copy of the same graph one of them went from 53 ms to 0.4 ms. Results, their order and their
  grouping are unchanged, and both spellings are checked against the old
  whole-graph walk on every test shape.

- **Linked References looks only at the blocks that link to the page.** The
  index has always known which blocks refer to a page, but the panel asked it
  only which PAGES did, and then re-examined every block on each of them. On a
  1,045-page graph the busiest page narrowed to 184 pages holding 3,434 blocks,
  of which 412 actually referred to it. The panel now asks for the blocks, so it
  examines about one block for every ten it examined before. The rows, their
  order, their breadcrumbs and their highlighted matches are unchanged, and a
  page the index cannot narrow is still read the old way rather than answered
  wrongly. Unlinked References is unaffected: its index narrows to pages.

- **Opening a page no longer reads the whole graph while the index is catching
  up.** Linked and Unlinked References used to answer a question the index was
  still preparing by parsing every page in the graph instead. Right after a
  graph opens, that is every file you have, once for each of the two panels, to
  produce rows the index serves a moment later anyway. The panels now wait the
  same fraction of a second a query block already waits, and the Unlinked
  References header says what it is waiting for. Printing, publishing and the
  reference diagnostics are unchanged: they have nothing to wait on, so they
  still read the pages directly.

- **The query sheet's `+ sort` and `+ summarize` buttons are gone.** Everything
  they did — and the three settings they never reached — is in the **Display**
  panel that now sits beside every query, on the sheet and inline alike. Notes
  written with the old controls are read and rendered unchanged; only the place
  you go to edit them has moved.

- **Queries order all matches before sampling and display limits.** Without an
  explicit sort, a sample is taken from the complete default page/document
  order, so an existing sampled query may show different rows than it did
  before. Query statistics describe that complete sample even when a display
  limit hides rows.

- **Export to PDF answers a page's queries from the same index the rest of Tine
  reads.** A `{{query …}}` or `{{tine-query …}}` inside a page you export is
  answered from the current search index on both Direct Files and Managed
  graphs, instead of walking the graph a second time just for the export. Two
  differences you will notice. While the index is still being built — the first
  open, or the moment after a save — preparation now waits and retries rather
  than exporting a page with a gap where the results belong. And when a query
  exceeds a Print limit, whether in matches, source length or nesting depth,
  Tine tells you which limit it hit and prepares nothing: no print dialog opens
  on a page whose results are incomplete, where before the PDF was produced with
  a "narrow it before publishing" note printed in place of the results. Starting
  a second export, or switching graphs mid-preparation, cancels the first
  cleanly. Page-anchored queries remain unsupported in a printed page.

- **A `{{query (property …)}}` on a Direct Files graph no longer re-reads every
  page to work out what its values mean.** Deciding whether `rank:: 007` is a
  number or a word is a whole-graph question, and Tine answered it by walking
  every loaded document each time it needed an answer, even though the same
  facts already sit in the projection it keeps beside the graph. Once that
  projection is ready the answer is read straight out of it; while it is still
  being built — the first open, or the moment after a save — the old walk still
  answers, so nothing waits on it. The values a query matches are unchanged, and
  proved so: all three sources now build a byte-identical table on the same
  graph.

- **Tine now says when a query stops being readable by Logseq.** Some things
  you can build — grouping, column totals, typed comparisons like `cost > 100` —
  have no `{{query}}` spelling at all, and saving one has always rewritten the
  block into Tine's own `{{tine-query}}` form, which Logseq shows as plain text.
  It did that silently. A notice now appears under the query the moment it
  happens, with **Undo that change** — the ordinary undo, so Ctrl+Z does the same
  thing — and **Keep it**. **Don't show this again** is remembered per graph on
  that device only; the choice is never written into your graph and never syncs.

- **A view directive you remove now stays removed.** Column totals and grouping
  were written both into the query text and into the block's `tine.*` properties,
  and the properties win — so deleting a total or a grouping in the builder left
  the old copy in the text, and the next time the block was read it came back.
  Those two directives now live in the block's properties alone; `sort-by` and
  `sample` keep their place in the query text, because Logseq reads those too. A
  block you open and close without editing is still not written at all.

- **Reopening an unchanged Direct Files graph no longer re-parses it.** Tine
  now checks the graph's files against the query projection it keeps beside
  the graph, page by page from the file bytes, and parses only the pages that
  actually changed since the last session; an unchanged graph is ready with
  nothing parsed and nothing retained in memory. A missing or damaged
  projection is rebuilt by streaming pages through a bounded queue instead of
  holding the whole parsed graph. Saves and deletions reach the projection
  whether or not a parsed copy of the graph exists.

- **A query about pages now answers with pages.** `{{query (page-property …)}}`,
  `(page-tags …)` and `(namespace …)` ask a question about pages, but Tine
  answered them by listing every block on each matching page — so one matching
  page could fill the result with its whole outline. They now list the pages
  themselves. A query about blocks is unaffected.

- **The query block's `⚙ advanced` / `← Simple` switch is gone.** It converted
  between the chip builder and a datalog query, in both directions, and neither
  direction was safe: going out dropped any sort, grouping or summary the query
  carried, and coming back could only read the exact shape it had itself
  written, so an advanced query written by hand came back wrong or not at all.
  An advanced query now stays advanced — editable as text, with its own note
  saying which parts Tine ran and which it ignored — and is no longer offered a
  chip builder that would rewrite it.

- **`{{query (property …)}}` now matches the way you read the page, not the way
  the bytes happen to be written.** A property value matches whatever its
  letter case — `status:: Done` answers `(property status done)`; a value
  written as a list matches any of its items, so `topics:: rust, queries`
  answers `(property topics rust)`; and a key whose values are all numbers or
  all dates is compared as a number or a date instead of as text, so
  `rank:: 007` answers `(property rank 7)` and a date property compares in
  calendar order. Logseq compares the raw text, case-sensitively, and splits
  only a handful of built-in keys — so a property query that found nothing in
  Logseq may well find what you meant here. Page names (`[[…]]`, `tags::`,
  `alias::`) were already matched case-insensitively and still are.

- **The Concord base ledger now reclaims entries whose stored text has been
  removed from underneath it.** Its prune already dropped unreferenced blobs and
  unreadable records; an index or conflict pin naming a blob that an antivirus
  quarantine, a disk cleaner or a partial restore had deleted was kept forever
  as dead metadata. Conflict diffs were never affected — a missing blob has
  always degraded to the ordinary two-column diff — and the ledger still never
  warns about one.

### Fixed

- Privacy-safe diagnostic reports now include the bounded reason code for
  failed Tine-managed storage page saves, making prolonged unsaved-draft
  failures diagnosable without debug mode or a special build. A large report's
  selectable preview is shortened so Settings remains responsive; Copy and
  Save still export the complete report (GH #540).

- Closing with failed saves identifies the affected pages. Choosing not to
  discard opens a recovery panel with page navigation, save retry, and draft
  copying, including a complete recovery copy (GH #540).

- A conflict whose original physical page is unavailable exposes its retained
  draft and guarded resolution instead of hiding recovery behind the page-load
  error (GH #541).

- **Recovered drafts can be resolved after files change while Tine is closed.** Concord now applies choices to the same current file version shown in its review. A further change after review still stops the write and asks for a fresh review.

- **Externally replaced images refresh reliably in linked asset folders.** File notifications through an approved assets symlink now reach every graph window sharing that folder, including after files are deleted.

- **Quick Capture works on a cold launch.** Starting Tine with `--capture` waits for the selected graph to open before showing the capture window, so page suggestions and the saved completion policy are ready for the first input.

- **Compact PDF toolbars keep More and Close reachable.** The document title
  uses its own row in narrow panes, and settings and outline panels stay below
  the controls (UI-PDF-COMPACT-TOOLBAR-CLIPPED-INTERNAL).

- **Dragging down through multiline text keeps selection under the pointer.**
  Starting a drag in rendered text no longer accumulates a character offset on
  each wrapped line; code blocks and Unicode text follow the same native caret.

- **Windows network graphs open correctly through UNC paths and mapped SMB
  drives.** Directory enumeration preserves the network root while retaining
  filesystem path-confinement checks (GH #533).

- **Android formatting-toolbar taps perform each command once.** The toolbar
  retains its horizontal position and editing focus, stays above the keyboard,
  and keeps the keyboard open during sibling moves (GH #495, #496).

- **Touch long-press page menus stay open.** Touch does not arm desktop hover
  previews, and duplicate native context-menu or compatibility-click events no
  longer dismiss the menu just opened (GH #207).

- **Initial native Android text selection updates the formatting toolbar**
  without requiring a later selection-handle movement (GH #375).

- **Indent and outdent preserve the caret and selection** instead of moving
  them to the end of the block (GH #519).

- **Code-block horizontal scrollbars can be dragged** without the click
  entering edit mode (GH #520).

- **Embed gestures keep the intended host or source.** Clicking a gap does not
  edit the host block; dragging an embedded root moves that occurrence, while
  nested source controls retain their own actions (GH #514, #516).

- **Editing below an expanded embed preserves the viewport**, including Undo
  and Redo when the source text changes the embed's height (GH #515).

- **Journals adds the new day after midnight without replacing the active
  editor**, preserving its draft, focus and selection (GH #532).

- **Block references render live task states** while preserving literal task
  words and aliases (GH #518).

- **Editor emoji font selection follows the platform display font**, reducing
  the font switch between reading and editing (GH #458).

- **Quitting while a change arrives from another device now shuts down cleanly.**
  If a synced change landed in the moment you closed Tine, the shutdown reported
  an error instead of finishing normally. Nothing was lost either way — the
  change was already saved — but the error was wrong and alarming. Ordinary
  progress during shutdown is now treated as ordinary progress.

- **Concurrent page titles after a checkpoint are reported as an editing conflict.** If two offline devices gave one page different titles and compacted their history, reopening could incorrectly report a damaged page-name index. Tine now identifies the conflicting titles correctly; synchronization may remain blocked until that conflict is resolved.

- **Queries survive a settings change.** On a Direct Files graph, dismissing
  the Guide toast — or changing the default home, time tracking, bracket
  display, doc-mode Enter, logical outdenting, preferred format or journal
  title format, restoring a backup, or having `config.edn` rewritten outside
  Tine — turned every query block into "Query results unavailable" until the
  graph was reopened. The refresh that follows a configuration write rebuilt
  the graph without the query index the ordinary open attaches. Both paths now
  attach it through one function, and the refresh retires the previous index
  worker before starting its replacement.

- **Creating a block no longer freezes every query on "Rebuilding the query
  index…".** A block created in the editor is saved under the editor's own id,
  which is not a UUID; the index refused the whole page for it, and every
  automatic rebuild refused the same page again, so after one such save no
  query in the app answered until restart. Such a block now gets a stable index
  key and answers still name it by the id the editor knows.

- **"why empty?" describes an answer, not the absence of one.** While the query
  index was still rebuilding, a query block said "No results" and offered
  "why empty?", which opened onto an empty panel. The block now shows
  "Rebuilding the query index…" until its query has actually run, and the
  affordance appears only for a query that ran and matched nothing.

- **A query and a board no longer disagree about what `group by state` means.**
  One line, `tine.group-by:: state`, meant two different things depending on
  which face was reading it: the task marker to a board, and an ordinary property
  named `state` to a list — so changing a query from a list to a board could
  change what it grouped by, and a board asked to group by a property called
  `status` silently grouped by the task marker instead. A query now names its
  grouping field outright, in a line of its own: `tine.group-field:: prop:status`
  for the property, `tine.group-field:: state` for the task marker. There is one
  reading of that line, and one piece of code produces it — the app, the saved
  file and a published page cannot drift apart, which they could before.

  Notes written the old way keep working with no migration and are not rewritten
  until you change the grouping yourself; when you do, the old line is replaced
  rather than left beside the new one. Turning grouping off on a board now stays
  off: switching the view used to bring the task marker back, because "you said
  no" and "nobody said anything" looked the same in the file. Tables and boards
  built from a block's own children are unchanged.

- **A query summary shows every total you asked for.** A query can ask for more
  than one — `count; cost=sum` — and only the first was ever shown, whichever the
  line happened to spell first; asking for a second one looked like it did
  nothing. Every requested total now renders, in order, repeats included, both
  overall and per group. The grouped breakdown, the board's columns and the
  table's footer are now computed by one piece of code over one set of rows, so
  they cannot disagree about which group a row belongs to. Grouping by tags puts
  a row in every one of its tags' groups, exactly as the board does, and the
  summary says so instead of presenting counts that do not add up to the result
  as though they did.

- **Which columns a query table shows, and what its columns ARE, are two
  different lines now — and neither erases the other.** A query block used to
  keep both in `tine.fields::`, so the two halves of Tine that write it took
  turns destroying each other's work: editing the query's conditions replaced a
  table's declared column types with a bare list of names, and declaring a column
  type deleted the list of columns you had chosen to see. `tine.fields::` is now
  only the column *types*; a new `tine.columns::` line holds the columns a query
  table shows, and their order. Editing a query leaves your types, widths,
  filter, formulas and any other property on the block exactly as they were, and
  declaring a type on a query table carries your existing column choice across
  in one step you can undo in one go.

  Notes written before this keep working with no migration and without being
  rewritten: a `tine.fields::` line holding only plain names is still read as a
  column list until something replaces it. Published pages now show the same
  columns, in the same order, with the same types as the app — they used to
  ignore the choice entirely. A column you asked for that no result carries
  still gets its place, empty, instead of shifting the rest.

- **Editing a query's conditions no longer costs it its grouping or its
  totals.** Saving a change to what a query selects rewrites the query's text,
  and that text has no room for grouping or aggregates — so a `(group-by …)` or
  `(aggregate …)` written in the query itself simply vanished on the next save,
  along with everything else the rewritten text could not carry. Tine now writes
  down whatever the block does not already record before rewriting it, so a
  filter edit keeps the view you had. Column totals a query does not recognize
  — the sheet's own `median`, `stddev` and the rest — survive the save untouched
  instead of being dropped, and renaming a field carries a query's totals across
  intact, repeated columns and all.

- Managed Storage page deletion retains original block state for Restore, and moving a subtree within its page preserves concurrent edits to its children.

- Managed Storage accepts independent page-path and content edits from offline
  devices without requiring their whole path indexes to match at delivery time.
  Exact path ownership, release ancestry, and local journal checks remain in place.

- Managed Storage reuses durable writer identities across edits and restarts.
  If its writer record is lost or damaged, new edits use a fresh causal identity
  so an older offline branch can still arrive with its original edits intact.

- Managed Storage validates the exact peer-counter ranges in incoming CRDT
  updates, rejecting replayed ranges even when their starting frontier matches.

- **A query written in the middle of a line now shows its title.** A
  `{{query …}}` with a title or other display options — anything in the trailing
  `{…}` — was read back from a truncated copy of your text whenever it sat
  inside a sentence rather than alone on its own line: the closing brace was
  missing, so the title was ignored and a stray `}` appeared after the results.
  A query with a comma inside a quoted condition was cut at the comma the same
  way. Tine now reads the query out of the file exactly as you wrote it, so what
  it shows is what is there.

- **A published page no longer prints a stray `}` after a query.** Publishing
  read query macros from the same truncated copy, so a query carrying a title
  emitted its options' closing brace as visible text next to the results, and
  the results themselves were computed from a query missing its last character.

- **Renaming a query can no longer rewrite the query.** Editing a query's title
  used to re-assemble the whole macro from Tine's own reading of it. Now the
  title is the only thing that changes: your conditions go back to the file
  exactly as you typed them, even for a query Tine only partly understands. If
  the new title would produce something Tine could not read back, nothing is
  written at all and the query says why.

- **A saved query can no longer be written as text Tine will not read back.**
  A query whose conditions produced a comma next to a `[[page]]`, or that
  started with a page reference and carried a title or a sort order, was written
  to the file as bytes the document reader does not see as a query at all: the
  block turned into literal text and the query was gone, with no way to get it
  back by reopening. Saving now proves the result is readable — with the same
  parser that renders your page, in both Markdown and Org. A query that starts
  with a page reference is written in an equivalent spelling Logseq reads
  identically; anything still unreadable is refused with a message instead of
  being written, so the query you had stays exactly as it was.

- **Turning a row off no longer changes what the rest of the query answers.**
  Disabling one condition in a group could make a query that matched nothing
  suddenly match everything, because a disabled row and a leftover `true`
  cancelled each other out in a way the query never asked for. A disabled row
  now removes exactly itself.

- **A `<% current page %>` query no longer runs twice when you navigate.**
  Moving to another page re-ran such a query immediately against the page you
  had just left, then ran it again once the substituted text caught up — so one
  navigation cost two whole-graph passes and could briefly show the previous
  page's answer. It now runs once, for the page you are actually on.

- **A broken or unusual condition survives editing another row.** A commented
  out condition with an unfinished quote used to be replaced with `false` — the
  text you wrote was gone after one save, and the unfinished quote could swallow
  the working row underneath it. Old `content-regex` conditions had no way to be
  written down at all, so editing any other row in the same query erased them.
  Both are now preserved exactly, shown with their original text and error, and
  left alone when you edit a neighbour.

- **A query with a filter Tine does not understand now says so instead of
  quietly answering a shorter question.** `{{query (and (task TODO)
  (frobnicate x))}}` used to drop everything from the unknown filter onwards
  and run as `(task TODO)` — a list that looked right and was not. The unknown
  filter is now reported, the rest of the query is still shown, and no results
  are returned until it is fixed.

- **A property line with no value no longer crashes the reference reader.** A
  block whose last line is a bare `size::` — a property you have written the
  name of but not the value — could panic while Tine gathered the evidence
  behind a linked reference.

- **Two pages whose names differ only by punctuation or case no longer wedge a
  Managed Storage graph.** Creating a page and then, before the background
  save-settling caught up, creating a second page whose name folds to the same
  key (`Alpha` and `/Alpha`, or `Foo` and `foo` at a different file path)
  reported both saves as successful — and then left the graph unopenable, with
  every later open refusing. The second save is now refused up front, while
  nothing has been written, the same way it already is once the first save has
  settled.

- **A Managed Storage sync operation no longer gets stuck behind its own
  leftover crash evidence.** If Tine lost power midway through tidying up after
  publishing a file to the shared sync folder, it left behind a small record
  named for that exact operation — and the next time the same operation ran, it
  refused to start because that name was taken. The refusal could only clear
  when an unrelated periodic sweep happened to run, which on a quiet graph might
  be never. An operation now clears its own leftover record and carries on.

- **Managed Storage keeps cleaning up sync conflict copies for the life of the
  graph.** When a file-sync service delivered a conflict copy of a shared
  provider file, Tine cleaned it up and kept one small record of what it had
  removed — and never retired those records. After 512 of them, the cleanup
  itself started refusing, so a busy multi-device graph accumulated conflict
  copies it could no longer clear from inside the app. Those records are now
  retired as soon as the operation they belong to is finished and forgotten, so
  the directory tracks the graph rather than its history. Checking there is
  room for one more also no longer opens and inspects every record already
  there, which took up to 511 file opens on a path a save waits on.

- **On Android, dark mode no longer blanks the notification bar.** Since 0.6.981
  the strip behind the status bar has been painted by the app window rather than
  the page, and it followed the phone's light/dark setting while the clock and
  icons followed Tine's own — so running Tine in dark mode on a phone still in
  light mode put white icons on a white strip. One setting now decides both
  (GH #467).

- **A conflict Tine cannot read no longer freezes the page.** When the
  comparison failed, the panel stayed on "Reading both versions…" forever and
  the page body went blank, so the page could not be used at all. The failure is
  now shown, with the reason, and the rest of the page keeps working (GH #490).

- **A page with an unresolved save conflict can be opened on disk again.**
  "Open with default app" and "Show in folder" both refused while a conflict was
  pending, which left a page whose conflict view would not load with no way to
  read it at all. Both now open the file as it stands on disk and say so; your
  unsaved changes stay in Tine until you resolve the conflict (GH #490).

- **Clicking inside a code block now puts the cursor where you clicked.** In a
  code block of any size, clicking anywhere in it opened an editor that looked
  blank: the cursor jumped to the very end of the block, and the editor was
  scrolled to the far right of its longest line, so none of the code you clicked
  was on screen. Both halves are fixed — a click maps to the character under it,
  and the editor opens showing that character (GH #489).

- **Clicking a link to the PDF you are already reading keeps your place.**
  Opening a PDF link with no page or highlight attached — a plain `![](…​.pdf)`
  asset link to the document already open in that pane — jumped the reader back
  to page 1 and cleared the highlight you were looking at. Reopening the
  resource you are already on is now a no-op; a link that does name a page or a
  highlight still navigates.

- **Zooming a PDF no longer throws you back to page 1, and your place in a PDF
  survives quitting and reopening.** A zoom briefly collapses the reader's
  scroll position, and the reader was recording that momentary position as
  "where you are" — so zooming jumped to page 1, and a reopened PDF often
  started at the beginning instead of where you left off.

- **The PDF reader's Fit width, Fit height, Area highlight, Notes and Outline
  are reachable again in a narrow reader pane.** Below 520px — a split pane, a
  companion pane, a phone — the toolbar correctly moved those five tools into
  the More-settings menu, but a CSS ordering mistake left the menu copies hidden
  as well, so there was nowhere left to click them. They now appear in the menu
  exactly when the toolbar is too narrow to show them inline.

- **The whole left-sidebar row opens its page again, and the right sidebar's
  spare width is now the drag handle it was meant to be.** v0.6.981 narrowed the
  wrong pane: it made only the page title clickable in the left sidebar, which
  turned a page named `test` into a target a few characters wide, and it left
  untouched the right sidebar, where the reported problem actually was. Both are
  corrected. In the left sidebar every pixel of a row navigates, including the
  blank space beside a short name — a deliberate divergence from Logseq, since
  reordering a favourite is protected by the drag threshold, not by keeping part
  of the row inert. In the right sidebar the title anchor no longer stretches
  across the row, so the empty space beside it belongs to the reorder drag and
  the hand cursor stops following the pointer out over nothing (GH #468,
  GH #464).

## [0.6.982] - 2026-09-04

### Added

- **"Insert block above" in a bullet's right-click menu.** The keyboard route to
  a bullet above an existing one is Enter with the caret at its very start,
  which splits the bullet — but a code block keeps Enter for adding a line of
  code, so a page whose first block was a code block had no way to get anything
  above it. The menu item works on any bullet, at any depth (GH #480).

### Changed

- **Managed and Direct reference and query reads now share one evaluator per
  question, and a Managed navigation request loads its pending overlay at most
  once.** Backlinks, unlinked references, block referrers, simple and advanced
  queries and query export each ran through a separate Managed copy of the
  Direct evaluator; they now run the same code over the same projected page
  forest, and the Managed reference reads reuse the projection the query path
  already retains instead of rebuilding one per read. Results, ordering and
  bounds are unchanged.

- **Sorting a sheet now derives each row's sort key once.** The key was
  previously recomputed inside the comparator, so a 200-row sheet parsed,
  looked up or read one about 12.7 times per row per sort. Sort order and
  displayed values are unchanged.

- **Several query builders on one page now share a single facets request.**
  Every mounted builder previously asked the same whole-graph question
  independently on each data revision; they now share one request per graph and
  data revision, and all of them still show the current answer.

- **Direct and Managed reads now share template, backlink, and block-UUID
  ownership rules.** Duplicate UUIDs consistently resolve to Logseq's
  parser-order owner across projection, fallback, pending, and drained states,
  while Managed adapters reuse the shared template and backlink producers.

- **Phase-A native commands now keep typed errors to the Tauri boundary without
  changing rejection bytes.** `CommandError` retains tagged, coded, I/O,
  worker, Tauri, and core sources behind one legacy-string serializer; the
  remaining native command files are explicitly assigned to W4-E2b.

- **Every remaining native command and helper now uses `CommandError`.** The
  phase-B conversion drives command/helper `Result<_, String>` and temporary
  stringify bridges to zero, retains JSON, durability, worker, plugin,
  clipboard, platform, and graph-verification source families, keeps every
  legacy rejection string byte-identical, and makes the cross-target guard
  absolute.

- **Backend refusal handling now branches on typed error kinds instead of
  English wording.** Native control-flow failures use bounded JSON tags, one
  frontend funnel constructs the existing error family, panic records retain
  only fixed-shape metadata, and scenario I/O errors preserve `ErrorKind`.
  Plugin-visible errors keep their previous string shape.

- **Diagnostics now keep graph content out of automatic output.** Native
  detailed diagnostics are actually debug-gated, remaining core print sites and
  frontend console calls have equality censuses, save refusals report only a
  count, and lsdoc-diff failures cross worker/report boundaries only as fixed
  offsets, lengths, and hashes rather than raw parser text.

- **Managed shared joins now commit through one generation-bearing marker.**
  Verified baseline and operation directories are published under the next
  generation, and cold open follows the marker to one complete pair while
  reclaiming interrupted candidates.

- **Core duplicate paths now share their canonical converters.** Static query
  lists and query-backed sheets hydrate from one source-graph boundary, hot and
  borrowed-state page materialization share one allocation-neutral block
  collector, and graph-keyed conflict capsules use the session key helper.

- **Sheets, serialized writes, and local screenshot harnesses now share their
  canonical implementations.** Board and table field rendering use the same
  facet readers, query DTO facets are memoized by DTO identity, shared-key
  frontend writes use one promise-tail shape, and local preview scripts retain
  their individual retry budgets behind one readiness helper.

- **The pinned `tine-storage` release now certifies every shipped platform.**
  Version 0.12.2 preserves complete plugin packages that contain harmless extra
  files, strengthens interrupted-install recovery checks, and gives Linux and
  Windows directory publication one audited implementation each. Its immutable
  receipt names Linux, Windows, Android, macOS, iOS, and API-semver jobs.

- **Direct Files property facets and PageRef queries now use the same SQLite
  read families as Managed Storage.** One shared plan-to-SQL lowering narrows
  PageRef candidates before the existing parser evaluator runs, while stale or
  unavailable projections keep the exact full-walk fallback. No schema, index,
  or query-result cache was added.

- Added internal release-only benchmark drivers for query, facet, invalidation,
  and managed save-versus-drain attribution; production behavior is unchanged.

- **Repeated performance work is cut from four storage and query paths.**
  Terminal SQLite bootstrap no longer encodes every replay intermediate into a
  dead map; managed projection completion carries its already-authorized plan
  instead of parsing and planning again; routed page tag queries share one
  request per graph revision across the toggle, table, and split panes; and one
  Query Builder instance shares a graph-revision-keyed facets fetch across its
  controls. Product behavior and persisted formats are unchanged.

- **Conflict resolution now scales with unresolved races rather than retained
  history.** A disposable accepted-sequence index tracks concurrent block
  pairs, exact pure-create projection candidates, and descendant settlement;
  it rebuilds from immutable accepted batches on reopen and leaves conflict
  semantics and persisted formats unchanged.

- **Managed-storage startup diagnostics now say which stage did the work, and
  how much.** `TINE_DEBUG=1` already printed a per-stage timing line for a
  managed cold open, but a slow stage could not be attributed to a mechanism.
  The open now also emits one content-free work-counter record — batches
  replayed, receipt evidence names and content reads, full-catalog passes,
  summary and own-completion chain reads, archive inspections — and splits the
  old journal-drain boundary into own-endpoint retirement scan and
  absence-decision-map open. Diagnostics only: nothing in the open path reads a
  counter, and no user-visible behavior changes.

- **Direct Files indexed queries now avoid the whole-graph parser walk when
  their generation-bound projection is ready.** Candidate selection uses the
  shared Managed/Direct lowering, so a `{{query}}` block on a page property,
  block property, page, namespace, or boolean composition no longer re-reads
  every page after every keystroke. A query whose candidate set is not
  selective — more than one thirty-second of the graph — keeps the parser walk,
  which is faster for those shapes; stale or unavailable projections keep it
  too. Both routes return the same answer.

### Fixed

- **`:ref/linked-references-collapsed-threshold` in `config.edn` is honored.**
  Tine already collapsed a page's Linked References once the backlink count got
  large, matching Logseq's rule, but the number was hard-wired to Logseq's
  default of 100 and your setting was ignored. Setting it to `0` now means what
  it means in Logseq: every page opens with the panel folded (GH #479).

- **A query no longer returns the block it is written in.** `{{query "xyz"}}`
  matched its own text, so the results listed the page the query lives on —
  which renders the query again, which lists the page again. Matching Logseq,
  the query's own block is left out of its results; blocks under it are not
  (GH #469).

- **Tab inside a block embed no longer throws the caret out of the embed.**
  Indenting, outdenting or moving a bullet inside a `{{embed}}` did the right
  thing to the outline but reopened the editor on the block's other rendering
  further down the page, so the following keystrokes landed out of sight. These
  three operations now keep the caret on the surface you were typing on, as
  splitting and merging already did (GH #477).

- **Query Builder dropdowns close when you click somewhere else.** Its clause
  menu and add-filter picker stayed open while you clicked away and started
  editing a different block, even though the sort and summarize popovers beside
  them closed correctly. Closing on an outside press now has one implementation
  that every popover in Tine shares, so this cannot differ per menu again; the
  `+ sort` button also toggles shut when you press it a second time (GH #472).

- **A context submenu stays on screen.** Opened near the right edge of the
  window — over a wide table, say — the `Show children as →` submenu was drawn
  past the edge and its items could not be reached. It now mirrors to the left,
  or overlays its own menu when the window is too narrow for either side
  (GH #471).

- **A page opened only in the right sidebar can be typed into.** An empty page,
  or one whose only content is its `key:: value` header, offered nothing to
  click and no place for the caret unless you first opened it in the main pane
  (GH #483).

- **Both copy buttons in the references sections sit on the same edge.** The one
  in Linked References floated in the middle of its row because it and the
  filter button each claimed the row's free space (GH #475).

- **A `[[link]]` stops looking dead the moment its name becomes an alias.** After
  you added `alias:: page1` to another page, every existing `[[page1]]` kept the
  faded missing-page styling until you restarted Tine — even though clicking it
  went to the right page. Tine now notices that the set of names which resolve to
  a page has changed, not just the set of files on disk (GH #484).

- **Journal-day queries such as `(between …)` work in Managed Storage on a graph
  with a custom journal page-title format.** Tine's Managed reader worked out
  which day a journal page was from the DEFAULT title format rather than the one
  your graph configures, so on any graph that sets `:journal/page-title-format`
  every journal page looked like it had no date and every journal-day query came
  back empty — while the same query over the same files answered normally in
  Direct Files. Both now read the day from your configured format.

- **Failure messages no longer reach the logs with your notes inside them.**
  Twelve always-on diagnostic lines used to print whatever a failed operation
  said — and a failed save, print, or conflict capture says it about the page it
  was working on, by name or by path. Each failure is still reported, and still
  just as visible; what it prints is now the failure's kind and a content-free
  identity for it. Two of the twelve, in the Direct Files projection, keep their
  full text behind `TINE_DEBUG`/`--debug`, so you can still ask for it; the ten
  in the app itself do not print the text anywhere, which also means a debug log
  you send us will no longer contain it.

- **A Tine that cannot find anywhere to store its application data now says
  why.** The fatal startup message names the reason (for example
  `PermissionDenied`) rather than only that something went wrong — you cannot
  relaunch past that message to go looking for the cause.

- **The diagnostics flight recorder releases its single-writer lock when it
  shuts down**, instead of leaving release to whenever the last copy of the
  file descriptor happens to close. A process spawn duplicates that descriptor
  into the child until it execs, so the lock could outlive the recorder that
  held it.

- **Managed clean-open failures no longer collapse source types into prose.**
  Core maps the 16 reachable error classes to stable, content-free reason codes
  and carries them through the existing open-refusal boundary as tagged JSON, so
  a refusal you can read and copy no longer carries a note name or a path. The
  reason itself still reaches Settings and the startup recovery pane: the
  diagnostic sanitizer renders the typed envelope instead of discarding it.

- **Direct save errors can no longer become discard-capable conflicts because
  of a page title or block text.** The save producer carries a closed reason
  code and conflict epoch through tagged JSON, and the frontend no longer
  reconstructs either value from error wording.

- **Managed activation now recovers after a process abort before its authority
  marker is published.** The marker remains the sole commit point; the next
  activation retires a wholly recognized unmarked generation and disposable
  SQLite projection, then rebuilds from unchanged Direct Files.

- **Internal guards and Managed diagnostics now fail on the regressions they
  name.** Source ratchets detect helper-hidden error parsing and grouped
  filesystem imports, platform coverage is enumerated, projection/conflict
  counters cover their real drain/rebuild boundaries, generation refusals are
  scenario-pinned, and skipped checkpoint captures retain a bounded cause
  without being mislabeled as recovery.

- **Closing or switching graphs no longer leaves a conflicted page's
  crash-recovery draft up to half a second stale.** The close barrier now
  lands every pending conflict-capsule refresh before it resolves.
- **A refused sync join names the affected notes again.** The typed
  `shared-frontier-mismatch` refusal carries the bounded list of differing
  relative paths (at most 32, never note content) that the join panel shows
  and the storage/sync contract promises; the previous typed-error change had
  dropped it.

- **Managed recovery moves and Windows backup restore close their publication
  crash windows.** Private-root archive moves now synchronize both renamed
  parents, and Windows recovery publication cannot replace a same-named entry
  delivered concurrently by a sync service.

- **Static publishing no longer exposes a private page whose malformed
  `public::true` line is rejected by Logseq.** Publication now uses the shared
  lsdoc-transcribed property recognizer, including its exact whitespace rules.

- Managed inventory now determines Page-versus-Journal identity from the
  decoded filename exactly like Logseq, rather than from the containing
  configured directory.

- **Bulk insertions now keep one storage authority from admission through
  publication.** Clipboard, quick-capture, template, HTML, and dropped-file
  insertions route through the shared storage front door; managed limit tokens
  retain their binding-generation re-check so a late result cannot land after a
  backend switch.

- **Android: saving a page in Direct Files works again** (GH #466). 0.6.981
  failed every Direct Files save on Android with "unknown: Permission denied
  (os error 13)", because page publication had been moved onto a
  hard-link-based no-clobber move that Android's shared storage refuses. Direct
  Files pages are published again with the same no-clobber rename 0.6.98 used
  on every platform, keeping the exact-byte checks around it; a refused
  filesystem call now names itself in the error instead of showing a bare
  errno.

- **Conflicted pages no longer rewrite their restart-recovery capsule for every
  save attempt.** Identical retained drafts skip the atomic envelope write, and
  changed drafts use a capsule-specific debounce so continued editing preserves
  the latest recovery copy without coupling it to the ordinary page-save timer.

- **Concord now uses the full pane width while you review a conflict.** The
  ordinary reading-width limit left both versions and their decision controls
  cramped and wrapping in a spacious window unless you happened to discover
  wide mode. A mounted resolver now uses that pane's wide content width
  automatically, then restores the usual reading width when the conflict is
  resolved; narrow and split panes keep their responsive layout.

- **A failed PDF area-highlight save no longer leaves an invisible nested crop
  behind.** If the PNG lands but the highlight sidecar transaction is refused,
  Tine now moves that exact crop into recoverable asset trash before reverting
  the optimistic highlight.

- **Unrelated backend errors containing the word “conflict” no longer trigger
  the stale-file recovery path.** Direct save conflicts are classified once at
  the native call boundary from their exact wire tag; UI code consumes the
  typed result instead of searching arbitrary error prose.

- Retired plugin-registry settings-cache keys are no longer parsed or migrated.
  They are disposable cache data: Tine ignores that old shape and fetches a
  currently signed registry, while preserving all unrelated app settings.

- **Harvest D — asynchronous results stay with the graph and editor that
  started them.** Quick Switcher creation/search, pinned-tab confirmation,
  asset imports and recordings, plugin calls, focus rescans, and Settings
  operations now revalidate graph-binding or operation ownership after waits;
  display-only repaint changes no longer invalidate plugin work, and desktop
  media-editor settings remain hidden on mobile.

- Managed Storage clean reopen no longer semantically reapplies every accepted
  operation since activation. A crash-durable disposable engine checkpoint now
  restores the accepted frontier and replays only its unpublished archive tail;
  damaged checkpoint bytes always fall back to full replay, while missing
  authoritative manifests or required objects remain visible as archive damage.
  Per-save checkpoint capture now extends that cache from its durable frontier
  instead of recapturing accepted history. Pre-0.7 sharing descriptors no longer
  have a production decoder, and a failure after activation authority is retained
  resumes from the preserved marker, baseline, and archive on the next open.

- **Harvest F — hostile graph and clipboard content now reaches its existing
  consumption boundaries instead of bypassing them.** Macro links can no longer
  navigate the privileged WebView directly, mobile blocks unknown schemes,
  formula/query/peek/backlink recursion has explicit bounds, and pasted HTML
  links open only through the native scheme allowlist. (Packet F's
  re-enabled paste-time Markdown escaping was undone on review: literal
  brackets in pasted text stay literal, per `UI-PASTE-BRACKET-LITERAL-001`.)

- **Harvest H — pre-release Managed private formats have one decoder, and
  concurrent theme changes no longer overwrite one another.** Schema-4 lazy
  genesis and schema-1 forensic records now invalidate their containing store
  so the existing preserve-and-rebuild lifecycle handles them atomically;
  theme package installs and removals serialize their shared settings array.

- **A crash during plugin installation or removal no longer wedges that plugin
  version until its files are deleted by hand.** Plugin packages now publish as
  one durably staged, no-clobber directory on every shipped platform; removal
  retires the complete directory before reclaim, and the next plugin-store open
  cleans interrupted staging, retirement, or incomplete package residue
  (internal B5p, Harvest sweep).

- Media (audio/video) assets returned 403 and never loaded when a graph runs under Managed Storage; the native media protocol now serves assets under both storage authorities with unchanged path containment and binding checks (internal B026).

- Managed Storage stopped accepting work at 4,096 lifetime-distinct page
  names, and at 4,096 lifetime blocks a save could report success and then
  leave the store permanently unable to open. Four internal fixed-capacity
  limits on run-local identity indexes were removed; the indexes now simply
  grow with the graph's lifetime history (internal A4, Harvest sweep).

- **Open tabs and pane state now survive a crash immediately after an autosave.**
  Session and workspace files now use the same durable atomic replacement
  protocol as other app-private settings, including file and directory
  barriers; bursts of tab actions are serialized, and the one-time legacy
  session move receives the same directory durability check.

- **A draft that met an external edit no longer disappears when Tine is
  restarted.** Direct Files and Tine-managed storage now retain unresolved live
  drafts in one graph-keyed, app-private atomic capsule. Reopening restores the
  exact draft before the graph becomes interactive; Managed storage observes
  its current owner again instead of reviving stale overwrite authority, and a
  completed resolution durably retires the capsule before Tine reports success.

## [0.6.981] - 2026-09-01

### Added

- **The graph menu now has a right-click menu on every graph row.** Opening a
  graph in a second window was reachable only by Shift-clicking a row, which
  nothing announced. Right-clicking a row now offers **Open in a new window**
  and **Open here**, plus **Show in folder**, **Copy path**, and **Remove from
  this list**. The row for the graph this window already has open keeps both
  open actions visible but inert and says why, so the menu does not change
  shape from row to row; mobile, which has neither peer windows nor a file
  manager, shows the actions that apply to it.

- **PDFs are now ordinary pane tabs instead of a separate global side pane.**
  Opening a graph PDF on desktop preserves the source and uses one reusable
  companion pane; the PDF tab can be moved into any existing pane, split, or
  quadrant, and its Notes action opens the `hls__` page in the structural
  companion. Workspaces restore the layout and each PDF tab's page/zoom, while
  legacy dedicated-pane sessions migrate without losing their existing panes.
  Android keeps one route surface and Back returns through Notes, PDF, and the
  source page in order.

- **Alt+click opens an internal page or block link in the other pane.**
  After the unified click contract moved Ctrl/Cmd+click to background tabs,
  ordinary links had no mouse+modifier route to a pane; Alt+click is that
  route again, matching the long-standing Alt+click / Alt+Enter gesture on
  Search and Quick Switcher results. It splits right when there is only one
  pane, and Shift+click (right sidebar), Ctrl/Cmd+click and middle-click
  (background tab) keep their existing meanings everywhere. (GH #438)

- **Declarative themes can now shape reading presentation without running code.**
  Theme API 0.2 adds bounded Tine-owned presets for editorial serif typography,
  journal headers, and a Today task summary, while existing color-only 0.1
  themes remain compatible and `logseq/custom.css` still wins the cascade.

- **Managed-storage group deletions now have an explicit recovery surface.**
  Tier 2 and Tier 3 absence sweeps raise a warning and remain available in a
  Deleted pages dock with their member pages and durable action status. Restore,
  Re-apply, and Keep deletion map directly to the recorded backend actions;
  failed restores retain their cause and can be re-run, while dismissing the
  warning or closing the panel never records a deletion decision.

### Changed

- **Settings remembers whether you maximized it.** The maximize control added in v0.6.95 reset on every open, so anyone who prefers the wide dialog had to press it again each time. Settings now opens at the size you last left it, on this device, across restarts. If you have never pressed the control, nothing changes ([GH #427](https://github.com/martinkoutecky/tine/issues/427)).

- **PDF rendering now uses PDF.js's maintained page-view lifecycle under one
  window-wide admission and canvas-memory budget.** Visible/focused pages win
  scheduling, stale work is cancelled, evicted views synchronously release
  their backing stores, and zoom above 300% sharpens only visible clipped tiles
  while retaining an aligned lower-resolution fallback. Area highlights use a
  dedicated clipped capture, and a tab cannot multiply the old per-view
  resource ceilings. (GH #393)

### Fixed

- **LaTeX math now renders inside italic and other emphasized Markdown.** A
  whole agent response can be italic without turning valid `$…$` or `$$…$$`
  fragments back into literal dollar text. The shared parser now preserves
  top-level-valid math through ordinary italic, bold, strike, and highlight
  containers while leaving invalid math, code spans, Org, and unrelated link
  labels unchanged. ([GH #460](https://github.com/martinkoutecky/tine/issues/460))

- **Typing a PDF page number and pressing Enter now stays on that page.** The
  input could jump the reader and then immediately restore the old page number
  when it lost focus, so the requested position was not retained or restored
  with the PDF tab.

- **Annotating a PDF while its notes page was being saved could freeze Tine
  completely.** The two writers of an `hls__` page took the same two internal
  locks in opposite orders, so each could end up waiting for the other. Because
  one of those locks is shared by the whole graph, the freeze was not confined
  to that page: once it happened, no further edit anywhere in the graph could be
  saved until Tine was restarted. Six write paths took the locks in the wrong
  order — PDF opening and annotation, the three conflict-resolution paths, and
  one projection-recovery path — and all of them now take them in the order the
  ordinary page save has always used. A check that walks the source now fails the
  build if any future write path reintroduces the inversion. Only debug builds
  ever reported this as an error; release builds, which is what everyone runs,
  froze silently, which is why it survived so long.
- **Clicking in the empty space after a block that ends in formatting now puts the caret at the very end.** On a block like `*some text in italics.*`, clicking past the last letter landed the caret between the letter and the closing marker you cannot see, so pressing Enter split the italics instead of starting the next block. The click is now read as "the end of this block" wherever it lands past the final glyph, for emphasis, bold, inline code and their Org equivalents alike; a deliberate click inside formatted text still lands exactly where you aimed ([GH #465](https://github.com/martinkoutecky/tine/issues/465)).
- **Modifier-clicking a bullet now sends the block where the same modifier sends a link.** Ctrl/Cmd-click (or middle-click) opens the block zoomed in a background tab, Alt-click opens it in the other pane, and Shift-click still opens it in the right sidebar; before this, only Shift did anything and every other modifier just zoomed in place. Reference bullets in linked references, query results and embeds answer the same four gestures ([GH #456](https://github.com/martinkoutecky/tine/issues/456)).
- **Shortcuts whose only modifier is Alt now work while you are editing a block.** A binding such as Alt+S for the next tab fired everywhere in the app except inside a block, where you had to add a second modifier; it now fires there too. Alt combinations you have not bound to anything still reach the text, so accented characters typed with Alt/Option are unaffected ([GH #461](https://github.com/martinkoutecky/tine/issues/461)).
- **Ctrl/Cmd+Enter in search opens the highlighted result in a new tab**, matching what Ctrl/Cmd-click on the same result already did, and leaves the search open so you can fan several results out in a row ([GH #463](https://github.com/martinkoutecky/tine/issues/463)).
- Sidebar: only the page title in a sidebar row is a link now, not the whole width of the row. The blank space to the right of a short name showed the hand cursor and opened the page, which made reordering favourites a coin toss — grab a row to move it, and it navigated instead. That space belongs to the drag now, and favourites show a grab cursor to say so. Right-clicking anywhere on a row still opens that page's menu ([GH #464](https://github.com/martinkoutecky/tine/issues/464)).
- Block references: the small reference-count badge now sits on a block's **first** line instead of dropping to the bottom-right corner once the block wraps onto several lines. It is a right-floating chip, and a float rides whichever line the browser is on when it meets it — emitted after the text, that was the last line. It is now emitted before the text, so it looks the same on a long block as on a short one ([GH #454](https://github.com/martinkoutecky/tine/issues/454)).
- Outline: a block's bullet now sits on the middle of that block's first line of text instead of 2px above it. The bullet's column was sized to the line height but not to the small padding above the text, so every bullet in the graph was slightly high — and twice as high under the editorial-serif typography preset, which makes the line taller. The line's height is now defined in one place and the bullet column follows it, so a typography theme moves both together ([GH #459](https://github.com/martinkoutecky/tine/issues/459)).
- Settings: choosing **Graph**, **Journals** or **Backups & recovery** no longer makes the whole Settings window flash away and come back. Those three sections fetch something as they open, and that was enough to tear down the dialog around them; the section list, the search box and the window now stay put while a section loads ([GH #409](https://github.com/martinkoutecky/tine/issues/409)).
- Diagnostics: Tine no longer claims it "did not close cleanly last time" every launch on iOS, iPadOS and Android. A phone or tablet reclaims a backgrounded app as a matter of course, and Tine counted that as a crash because it had no other way to tell that a mobile session had ended; it now treats going to the background as the end of the session and coming back as the start of a new one, so a crash you actually see is still reported ([GH #426](https://github.com/martinkoutecky/tine/issues/426)). The desktop half of the same report, the warning after an ordinary quit on Linux and Windows, is fixed separately in this release (below). One last warning is expected the first time you open this version, from the marker the previous one left behind.
- Sidebar: the left sidebar's scrollbar can be grabbed with the mouse again. The drag-to-resize strip along the sidebar's edge was drawn on top of it, so on Windows the sidebar could be resized but never scrolled by dragging; the strip now sits beside the scrollbar rather than over it ([GH #435](https://github.com/martinkoutecky/tine/issues/435)).
- Outline: clicking a block's fold arrow no longer folds the entire subtree. The guide line beside the children (which folds every descendant) was drawn on top of the fold arrow's leftmost pixels, so an aim that landed slightly left of centre hit the wrong control. The guide now stops at the arrow's edge ([GH #423](https://github.com/martinkoutecky/tine/issues/423)).
- Theme packaging: `tine-theme.mjs check` no longer certifies a ported theme that Tine then refuses to install. It checked only the upstream source, revision and author list, so an unsupported `portedFrom.ecosystem`, a missing `relationship`, `name` or `license`, or an unknown provenance field passed the registry check and failed on install. The checker now holds `portedFrom` to the same vocabulary the app installs against ([GH #410](https://github.com/martinkoutecky/tine/issues/410)).

- **Links to local files and folders now open.** A link written the Logseq way
  (`[Test](file://D:\test.txt)`) or the Obsidian way
  (`[Test](<file:///D:\test.txt>)`) rendered as a live link but did nothing at
  all when clicked: the backend refused every scheme but http/https/mailto, and
  the renderer discarded the refusal so nothing was reported either. `file:`
  links now go to the OS default application for that file or folder, matching
  Logseq, and any link that cannot be opened — a bad URL, a path that is no
  longer there — says so instead of failing silently. Every other scheme stays
  refused. (GH #444)

- **Editing-toolbar buttons on mobile no longer depend on a WebView emitting a
  click.** On iOS 27 the toolbar appeared but nothing responded to taps, while
  the same build worked on iOS 18.5: the buttons acted only on the click a
  browser synthesizes after a pointer press, and that press is deliberately
  cancelled so the editor keeps focus. The tap itself now performs the action,
  with click kept as the keyboard and assistive-technology path. (GH #434)

- **Long-pressing a page link on iOS or Android no longer raises the system
  text-selection bar over Tine's menu.** The same hold that opens Tine's context
  menu is also the platform's own selection gesture, which no amount of event
  handling on our side can call off — so page links and tags simply decline to
  be selected on touch. Menus themselves are now unselectable everywhere. On
  desktop you can still drag a selection across a link's text. (GH #452)

- **Dragging a block by its bullet no longer paints a blue trail behind it.**
  On macOS the drag doubled as a text selection and highlighted every block it
  passed over, which made the landing spot hard to read. The same guard the
  sidebar already used now covers the outline. (GH #424)

- **A wide table no longer drags its "Add row" label across the screen.** The
  control spans the whole table, so its centred label sat at the midpoint of the
  full table width — off to one side and travelling as you scrolled sideways.
  The row keeps its full-width click target; only the label is now pinned to the
  visible edge, the way the first column already is. (GH #449)

- **iPad now behaves like a tablet instead of a Mac.** The on-screen editing
  toolbar (indent, move, insert) never appeared while editing on iPad, and
  long-press, text selection and window chrome all took their desktop branch.
  iPadOS 13+ serves a desktop-class `Macintosh; Intel Mac OS X` user agent from
  a stock WebView, and Tine was reading the platform out of that string; it now
  comes from the build itself. Split panes stay available on iPad — they follow
  the size of the screen, not the name of the operating system. (GH #446)

- **A reported switch between Direct Files and Managed Storage now survives a
  crash at the selector boundary.** App-private storage-mode bindings use the
  same certified durable create/replace/retire primitive as other authority
  names, including Windows write-through retirement and Android parent-entry
  flushing. Once activation reports Managed active, a stale Direct selector can
  no longer reappear after power loss and take precedence at the next startup.

- **Rapid Managed Storage moves no longer reuse a stale source page and then
  flood “missing or foreign root” errors.** Repeated cross-day commands now
  resolve one at a time against the preceding accepted move, while the actor's
  temporary response-replay files are retired after the committed page pair is
  installed. A native journey drives 120 uninterrupted move commands across
  four journal-day boundaries and compares that pressure with a durable
  20-block cross-page cut/paste.

- **Direct Files saves now use durable write-through name publication on
  Windows.** Creating, replacing, restoring, and retiring the sole-authority
  Markdown/Org name all cross the certified typed storage boundary, so a power
  loss cannot be acknowledged merely because a non-write-through rename was
  briefly visible.

- **A second device can join a synchronized graph that contains an honest
  duplicate-name backup file.** A fresh scan may choose the earlier-sorting
  backup even though the shared history already owns the canonical page path.
  Join now accepts that shape only when the provider-owned exact file is still
  present with exactly the shared semantics and both physical files decode to
  the same page identity; the extra file remains untouched. The Android
  app-UID journey now covers activation, share, a distinct-device join and
  reopen, and the real graceful Return-to-Direct-Files composition.

- **Managed Storage has one production actor and enrollment path.** Dead
  pre-clean-runtime mutation, provider, cursor-join, and handoff state has been
  removed from the retained actor, and a source guard prevents those fields or
  types from returning to the production prefix of `sync_runtime.rs`.

- **Managed Storage pages remain editable after heavy use evicts them from the
  in-memory document cache.** A cold point load now reconstructs the page from
  its accepted history instead of mistaking the cache miss for an untouched
  page. Retained-runtime recovery also reports content-free native sub-stages
  and has a tighter real-corpus performance gate.

- **A remote `http:`/`https:` link whose URL ends in `.pdf` now opens in the
  browser like every other external link, instead of being captured by Tine's
  PDF viewer.** Only graph/local asset PDF references and their highlight
  pages enter the viewer; an image-syntax remote PDF renders as an ordinary
  external link as well rather than a broken image frame. (GH #442)

- **The PDF reader's Close control is now the terminal toolbar action.** It
  stays at the conventional far-right edge with an explicit accessible label,
  instead of reading like another tool in the middle of the control cluster
  (GH #443).

- **Bounded managed block-referrer panels now show the same document-order
  prefix and exact result count as Direct Files.** The SQLite-backed route
  finishes generation-bound candidate discovery before applying the shared row
  and byte budget, instead of truncating an internal-ID-ordered subset.

- **Diagnostic and graph-verification report exports can no longer be left
  partially written by a crash.** User-selected JSON destinations now use the
  same temp-file, file-flush, atomic-replace, and directory-flush publication
  family as other small durable outputs.

- **Returning to Direct Files and restoring a backup now fail closed on real
  directory durability errors.** Graph-local managed state set-aside and
  rollback flush both changed parents in recovery-first order; the separate
  capability-bound backup stack now durably reserves recovery directories,
  retires live names, and publishes restored names before acknowledging them.

- **Managed storage no longer reparses every baseline page when rebuilding its
  disposable SQLite projection.** New baseline capsules carry a bounded,
  versioned semantic receipt that is verified and reused during a healthy
  rebuild. Existing receiptless baselines, oversized pages, parser upgrades,
  and invalid receipts retain the prior exact-source reparse-and-compare path.
  Foreground one-block saves also reuse exact bounded whole-document outline
  parses, keeping both the first and steady post-drain save within two such
  parser invocations; drains perform none.

- **Managed storage now opens before its search indexes finish building.**
  Both Unicode and CJK substring indexes are built in bounded background turns;
  searches remain complete through an explicit slower fallback and show
  “Search index building…” until readiness. Live edits are caught up before the
  marker flips, and later one-block saves update only that block's search rows
  instead of rewriting its whole page.

- **Managed storage no longer forces a durable SQLite cache sync for every
  accepted event or schema statement.** The disposable WAL projection now uses
  `synchronous=NORMAL`, creates its schema in one atomic transaction, and keeps
  durability at the existing explicit checkpoint and atomic file-set
  publication boundary. A lost or corrupt cache still rebuilds from the
  immutable baseline and accepted operation history.

- **A crash during managed archive publication can no longer strand an edit
  whose exact bytes are still durable in the local journal.** Cold open repairs
  only torn object names covered unambiguously by an undrained local record,
  under the workspace's sole-writer lease, and then performs the ordinary full
  archive validation. Uncovered corruption and torn manifests still refuse
  activation. Public archive publishers remain strict; the local drain installs
  recoverable object names before its batch-wide flush, then installs the
  already-durable manifest and only afterward may checkpoint the journal. The
  enforced 10/13 save and cross-page-move barrier totals do not change.
- **Android keeps the right-sidebar control one tap away at ordinary phone
  widths and keeps Tine outside the system bars.** Lower-priority topbar actions
  still move into `...` when space is constrained, while the right-sidebar
  button remains direct until the last-resort tier; native status, navigation,
  and display-cutout insets now bound the WebView itself. Android also treats
  that native viewport as the sole inset owner, so OEM WebViews that expose CSS
  safe-area values do not add a second wasteful band above the topbar (GH #205).

- **Android no longer treats a refused directory durability barrier as success
  for promoted managed-storage projection receipts.** Only the receipt store's
  pre-enrollment initialization remains reconstructible; bases, intents,
  attempts, mutation authority, completions, cleanup, and forensic records now
  keep strict private-authority barriers on every platform. Each process now
  verifies a promoted parent once before accepting an existing receipt name or
  operational namespace, so a crash cannot erase knowledge of a refused
  barrier; later same-process names and ordinary reads add no barrier. Android
  devices that cannot provide app-private directory durability may initialize
  the reconstructible empty store, but managed operations now refuse rather
  than claiming unsafe success.

- **Images changed by Syncthing, Dropbox, an external editor, or another Tine
  window now refresh in place without reopening the graph.** Tine observes the
  approved `assets/` directory separately from page reconciliation in Direct
  Files and managed storage, including an approved external-assets target.
  Asset bytes remain ordinary filesystem-synchronized files and never enter the
  managed oplog or `.tine-sync`; open PDF/audio/video sessions are not replaced
  mid-use and see new bytes when reopened.

- Windows updater failures now leave a privacy-safe stage and cause in
  Diagnostics, with a sanitized detailed chain available in debug mode. A
  32-bit Windows build also links to the manual package instead of offering an
  automatic install that its signed updater manifest does not publish (GH
  #241). The reporter's underlying native network failure remains under
  investigation.

- Block background colors no longer crowd their bullets. Regular dots and
  numbered-list ordinals now occupy the same 22px control track, while the
  rounded highlight keeps text aligned with an unhighlighted or edited block.

- **Same-structure external Markdown content edits no longer leave a managed
  page stale or raise `hot_source_join` merely because Tine reached it through
  a page-name route** (GH #397). Application-page routes now
  agree on current source content while managed reconciliation is still in
  progress. Structural edits such as adding, deleting, or moving bullets still
  wait for the managed watcher to reconcile them safely.

- Restoring deleted pages from the recovery panel no longer closes the panel
  by itself the moment the restore completes: the disposed sweep stays visible
  as actionless history until you close it.
- Quitting Tine normally no longer shows a false "Tine did not close cleanly
  last time" warning on the next launch. The clean-shutdown marker was cleared
  in code placed after the app's event loop, which never runs, so every quit
  since the flight recorder shipped was reported as a crash. This is the
  desktop half of [GH #426](https://github.com/martinkoutecky/tine/issues/426).

## [0.6.98] - 2026-08-27

### Changed

- **Managed-storage projection recovery is prepared for cheaper durable
  publication.** Every projection-only producer now records one durable,
  description-only turn before graph mutation, while foreground saves replay
  through the same turn-level executor. Existing projection receipts remain as
  redundant recovery evidence, startup drains semantic edits before projection
  turns, and a disposable per-page SQLite digest avoids rendering an unchanged
  page merely to prove it needs no terminal repair. Durability-barrier budgets
  remain 25 for a save and 74 for a cross-page move.

- **The shared parser is updated to lsdoc v0.5.6.** Raw HTML recognition now
  indexes every supported tag in one source pass, static HTML export renders
  safe Hiccup vectors as markup, and deeply nested projections serialize
  iteratively instead of consuming the native stack. Native and browser-WASM
  consumers use the same released parser and serialization contract.

- **Startup no longer loads the complete Settings implementation before the
  first page appears.** Settings and its plugin, theme, backup, and diagnostics
  controls now load only when opened; the small journal-conflict row shared with
  Concord remains available independently. Native startup is back within the
  immutable v0.4.7 performance budget.

- **Managed storage's private receipt-store format has been bumped**
  (development only). Projection records now carry an explicit target-kind
  discriminant, so a private store created by an earlier build is refused with a
  named notice telling you to re-activate managed storage for that graph. Your
  Markdown files are untouched by the refusal — the check runs before anything
  can modify the graph. Managed storage has not shipped, so no released build
  can have created such a store; this affects development machines only.

- **Saving a page performs fewer disk-durability round trips** (28 → 25
  core-initiated barriers per accepted single-block save; 77 → 74 for a
  cross-page move). Three barriers defended no failure Tine's threat model
  covers: a re-flush of a file that was already flushed before publication, a
  durable queue-state write on an empty cleanup queue, and a flush of a file
  about to be moved aside whose exact bytes are already recorded. Edits feel the
  difference most on slow, networked, or synced filesystems.

### Added

- **Keyboard Shortcuts can now be searched in place** (GH #380). The existing
  Settings search field filters command names, IDs, and bindings while that
  section is open, including built-in shortcuts and a clear no-results state.

### Fixed

- **Built-in themes now recolor the main page in dark mode** (GH #401). The
  no-flash startup frame now yields its high-specificity viewport colors to the
  active theme tokens after startup, so Nord, Solarized, and Gruvbox apply
  consistently to the page and sidebar while `custom.css` remains the final
  user override.

- **An exact `#` or `[[` page match no longer hides other matching pages**
  (GH #186). The exact page remains the first/default result and suppresses the
  redundant Create row, while prefix, substring, and fuzzy matches remain
  available in the existing bounded literal autocomplete pool.

- **A journal-feed read failure is no longer misreported as an empty graph**
  (GH #385). The initial Journals view now shows the actual bounded backend
  error, while a transient refresh failure still keeps an already visible feed
  intact and retries later. This makes cloud-filesystem and access failures
  diagnosable without mistaking present journal files for no journals.

- **Unlinked References no longer falls back to a whole-graph scan while an
  ordinary edit's one-page SQLite update is already in flight** (GH #400).
  Reference reads wait for that bounded background delta, then use the exact
  current candidate set; an unavailable or failed disposable projection still
  falls back to the parser. Exact Direct Files byte conflicts remain unchanged
  and continue to preserve both the disk version and the unsaved draft.

- **Long pages no longer grow and shrink when a block enters or leaves edit
  mode** (GH #390). Pane-relative end-of-page breathing room is now derived
  from whether the page content naturally overflows, rather than from the
  transient presence of a textarea, so its scroll geometry stays stable.

- **A held mouse click now shows the block caret on mouse-down, matching
  Logseq** (GH #368). Exact rendered-text caret placement still applies, and a
  drag can still select text in the editor or escalate across blocks.

- **Android and system-decorated windows keep frequent top-bar actions directly
  visible whenever they fit** (GH #205). The overflow threshold now accounts
  for whether Tine's three custom window controls actually occupy the row, so a
  390px phone no longer hides calendar, journals, theme, and right sidebar in
  the `...` menu while leaving usable space.

- **Copying the in-app Guide no longer stops after its first page** (GH #391).
  Guide pages now carry the same completed-write receipt as ordinary Direct
  Files edits, so Tine's native watcher recognizes its own multi-page copy
  instead of treating page one as an external change that blocks page two.

- **Creating pages on Windows no longer lets a filesystem callback interrupt
  the very Tine write that caused it** (GH #374). The earlier v0.6.97 repair
  proved exact file-event echoes, but an ambiguous Windows callback could still
  raise the graph-wide external-change frontier before waiting for the active
  writer. Callback admission now serializes behind graph-text publication;
  genuine ambiguous or external changes still go through the normal debounced
  reconciliation before later creations are admitted.

- **Rapid scrolling and zooming no longer make PDF pages compete for the UI
  thread or flash blank while sharpening.** The reader now has one
  viewport-prioritized full-page render scheduler, drops obsolete prefetch work,
  pauses speculative rendering during fast wheel bursts, and defers selectable
  text-layer construction until scrolling settles. A page's previous bitmap
  remains visible until its sharper zoom replacement is complete. The longer-term
  tile-aware viewer architecture is tracked in GH #393.

- **Long PDFs no longer skip pages or overload the viewer during ordinary
  scrolling.** Evicting an offscreen page's canvas could collapse its flex
  wrapper, shrinking the document while it was being scrolled and making many
  distant pages appear visible and render at once. Page placeholders now keep
  stable geometry, so scrolling stays sequential and rendering remains local to
  the viewport.

- **F-Droid can rebuild Tine's browser parser from source again** (GH #392).
  The logbook code shared with the small WASM wrapper had started reaching into
  a tine-core-only module, while Tine's own release path kept using the already
  generated WASM bundle. The property recognizer is now one dependency-free
  source module shared by both crates. Pull requests and full release CI now
  rebuild the WASM bundle from clean source. A daily monitor also files or
  updates an Inbox issue when F-Droid's public auto-update pipeline reports a
  new failure.

- **Unlinked References now opens when a matching source page contains 10,000
  or more blocks** (GH #388). Managed storage was applying the whole-page
  editor payload limit before constructing the already-bounded reference
  result. Large source pages now take one linear authenticated read while the
  panel keeps its existing row and byte limits.

- **PDFs no longer flash and disappear when two render triggers reach the same
  page together** (GH #275). Visibility and navigation could both begin before
  the first PDF page lookup finished, causing PDF.js to reject two simultaneous
  renders into one canvas. Each page now has one render owner from before its
  first asynchronous lookup through completion, zoom, eviction, or teardown.

- **The block you are typing in stays above the Android keyboard toolbar**
  (GH #384). Tine now accounts for its own toolbar when focus moves, the block
  grows, or the keyboard viewport changes, instead of letting the active text
  remain hidden behind the fixed controls.

- **Pressing Back beyond the first Android page now closes Tine instead of
  leaving a gray, unusable screen** (GH #386). Storage was already stopped
  safely, but the final handoff called a Tauri command that does not exist.
  Android now uses the installed process-exit API after the same guarded save
  and shutdown checks.

- **Enter at either side of an in-block line break now creates a clean new
  block** (GH #361). The first fix handled the caret at the start of line two,
  but pressing Enter at the end of line one still copied the newline into the
  new block as an empty first line. Both caret positions now consume the same
  structural boundary on desktop and mobile while preserving intentional blank
  lines.

- **Android page links now open their page menu consistently on long-press**
  (GH #207). Body wiki links, links and page headers in Linked References, and
  page results in search now distinguish Tine's deliberate hold from the
  browser's native text-selection gesture. Quick taps, scrolling, and desktop
  click gestures are unchanged.

- **The keyboard-shortcut recorder now captures Control on macOS** (GH #378).
  Physical Control is recorded as `ctrl`, while portable `mod` remains Command
  on macOS and Control on Windows/Linux.
- **Pages no longer become narrow or jump sideways when you start editing or
  expand references** (GH #382). The pane-relative end-of-page space added in
  v0.6.96 accidentally let the centered page column shrink to the width of its
  current contents. Standard pages now hold a stable reading width, and Wide
  mode fills the pane as intended. Settings → Appearance → Advanced also lets
  you tune the standard width or give Wide mode a custom maximum on this device.

- **Saving a page in a subfolder no longer costs extra waits for the disk.**
  Every time Tine wrote or renamed a file in your graph, it asked the operating
  system to confirm not just the folder it had actually changed, but every
  folder above it up to the graph root. A page in `pages/Work/Notes.md` therefore
  waited three times where a page in `pages/Notes.md` waited once, on roughly six
  file operations per save. Only the folder that actually changed is confirmed
  now; a folder Tine has just created is still confirmed at the moment it is
  created, so a crash cannot lose the path your page was written into. On
  Managed Storage an ordinary edit now waits on 28 disk flushes instead of 37,
  and a cross-page move on 77 instead of 93 -- measured both on a test fixture
  and on a 1,045-file copy of a real graph.

- **Managed Storage saves wait on fewer disk flushes.** Each accepted edit used
  to write four small bookkeeping files whose only job was to notice if
  something had swapped out a folder inside Tine's own private data directory --
  which nothing but a program already running as you could do, and which Tine
  does not defend against by design. Each of those files cost two waits for the
  disk to confirm, on every page an edit touches. They are gone, and Tine now
  simply recreates the folder if it is missing instead of refusing to save the
  page forever. An ordinary edit now waits on 37 disk flushes instead of 45, and
  a cross-page move on 93 instead of 109. On a slow or network-backed disk that
  wait is the bulk of the delay between finishing a keystroke and the file being
  safely on disk.

- **Opening and scrolling the Journals feed no longer walks the whole graph on
  Managed Storage.** The feed was assembled by enumerating every page in the
  graph and then loading the handful of days it actually shows -- on every
  open, and again for each three-day step as you scroll back. The runtime now
  keeps the graph's journal days indexed and rebuilds that index only when
  something is actually accepted, so a feed page costs a lookup plus its own
  page loads. Going back to Journals with nothing changed in between does no
  graph-sized work at all, and the whole request is now answered in one
  runtime turn instead of one per page.

- **Managed Storage saves stop paying a disk round trip per internal file.**
  Every accepted edit fanned its history out into several separately-flushed
  private files, and each flush is a real device round trip: one single-block
  save performed 55 of them and a cross-page move 130. On a local SSD that is
  tens of milliseconds; on a slow, network, or phone filesystem it is what makes
  an edit feel heavy. An accepted edit's history is now written and made durable
  as ONE unit -- 45 and 109 -- and three flushes that ran before *reading* a
  file, which could not affect what was read, are gone. Crash safety is
  unchanged and is now stated and tested: a save interrupted by a crash or power
  loss is either fully recorded or not recorded at all, never half-written, and
  the graph still reopens and completes the same edit.

## [0.6.97] - 2026-08-26

### Added

- Added a read-only synchronized-graph verifier that compares the actual Markdown and Org file bytes across devices, including nested and nonstandard layouts, without requiring shell or ADB access.

### Changed

- **A fault one core test injects can no longer fail an unrelated test beside
  it.** The shared-provider "this filesystem has no `renameat2` flags" fault was
  armed process-wide, so under a threaded `cargo test` the injected errno was
  visible to every other test renaming a provider file at that moment; the
  whole-suite failure set differed on every run. The fault is now scoped to the
  thread under test and handed explicitly to the sync actor for the one request
  that needs it, so the corpus reports the same result twice in a row (GH #350).

- **Queries and search are much faster on Managed Storage.** Every managed
  query used to re-read, re-parse, and structurally cross-check every candidate
  page, every time -- so a page full of `{{query}}` re-parsed the graph on each
  open, and search re-parsed it on each keystroke. Unchanged pages now reuse
  their complete parsed application view after their exact file bytes and
  stored page state are checked; an external edit or accepted actor change is
  re-read immediately. Searching for a literal phrase also consults the stored
  text index first instead of reading every page, and a result-limited search
  now does its work only for the results it keeps.

### Fixed

- **Task markers mean the same thing everywhere.** The editor, carry-forward,
  the sheet state/priority writers, and the rendered checkbox now share one
  leading-marker recognizer that is byte-faithful to the parser: a task written
  as `TODO<tab>x` no longer counts as open for carry-forward while rendering
  without a checkbox, cycling or setting state on an indented task replaces its
  marker instead of prepending a second one, and a bare `TODO` followed by
  continuation lines is no longer treated as a task the renderer cannot see.
- **`key:: value` property lines are recognized the same way by every tool.**
  Logbook insertion, managed template/content checks, rename, conflict handling
  and the read index now share the parser's exact property-line rule, so a
  dotted key like `logseq.order-list-type:: number` is treated as a block
  property everywhere (a logbook entry could previously be inserted above it),
  leading whitespace and Unicode keys behave identically, and `key::value`
  without a space is (as the parser already said) not a property.
- **Page-link gestures are the same everywhere.** Middle-click now opens a
  background tab from every page reference and page title — unlinked-reference
  page headers, namespace macro and hierarchy links, the zoom breadcrumb,
  right-sidebar item titles, query search-result rows, and the page title's
  Ctrl/Cmd+click all behaved differently (plain-click only, or autoscroll on
  Windows). Shift+click still opens the sidebar and plain click still navigates
  (GH #207).
- **A split pane's only tab keeps its close button.** The tab strip hid the ✕
  whenever a pane held a single tab, so after one split neither pane could be
  closed without first dragging a tab across. The ✕ now shows whenever closing
  actually works: any multi-tab strip, or a lone non-feed tab whose pane can
  close (GH #207).
- **Search and conflict handling now use one contract across runtimes.** Page
  and block search agree on Unicode whitespace, bare Unicode tags, and the
  common linear-time regex subset; query-workspace saves and Direct conflict
  resolution classify bounded failure codes instead of matching error prose.
  The browser mock now also announces the graph rebind caused by changing the
  default home page.
- **Managed Storage and Direct Files answer the same query the same way.** The
  two storage modes evaluated block queries through separate copies of the same
  logic, and the copies had drifted: a byte-budgeted block-referrers panel
  admitted a different number of rows, and kept a different set of them, on the
  two modes for identical content. Both now use one evaluator and one
  result-budget rule.
- **Journal recency respects the configured title format.** On graphs with a
  custom `:journal/page-title-format`, `(sort-by modified)` ranked every
  journal last on three of the four query paths (they parsed titles with the
  default format only). All producers now share one recency axis that honours
  the graph's configured formats.
- **Backlink filter truncation is reported consistently.** A page-property
  root entry that hit its text/facet budget marked the context truncated on
  Managed Storage but not on Direct Files; the two now agree.
- **Managed rename works for every page name.** The managed rename planner
  keyed its index lookups with a different Unicode fold than the index itself
  (the two disagree on Greek final sigma), so renaming such a page reported
  success while doing nothing. Rename lookups now use the index's own fold.
- **config.edn settings can no longer clobber a nested map.** Every setting
  writer now edits only the root map's direct entries; a same-named keyword
  nested inside another map (e.g. under `:default-templates`) survives
  byte-for-byte instead of being spliced over.
- **Write-durability errors are reported, not swallowed.** The workspaces
  registry, backup restore, and Linux window-identity writers follow the save
  path's directory-fsync policy (tolerate "unsupported here", report real
  errors), the window-identity writer uses unique create-only temp files, and
  the file watcher recognizes backup-restore temp files directly.

- **One spelling of a page is one favorite.** Starring a page under one
  spelling (different case, an alias, NFC/NFD accents, boundary slashes) now
  fills the star and toggles off under every other spelling instead of
  appending a duplicate; the sidebar arrangement, membership, page delete, and
  rename all use the same kind-scoped identity, so deleting a page no longer
  silently drops a journal favorite that merely shares its name. Backlink
  filter chips key by the same identity, so two spellings of one co-referenced
  page no longer produce two chips that miss each other's filters.

### Added

- **Batch copy/export for references** (GH #348). Linked References and
  Unlinked References each have an explicit export affordance: every entry is
  pre-selected for copy-all, uncheck for a subset, and the familiar Copy /
  export modal (Text, OPML, HTML, with the usual content/indent/depth/cleanup
  options) produces the selected blocks grouped by their source page. The two
  sections act independently, Linked honors its active filters, and normal page
  export is unchanged — references are never included unless you ask.
- **Favorites nest to any depth** (GH #102). A group can hold groups, and a
  favorite can hold favorites; drag a row to the right to nest it, to the left
  to lift it out. Depth is measured from where the drag started, so a plain
  vertical drag never nests by accident, and the insertion line is drawn at the
  depth the drop will land. Deleting a group still keeps everything it held —
  now one level up rather than at the top. The arrangement page round-trips
  every bullet at every depth, so hand-written nesting survives.

- **Editing the Favorites page updates the sidebar** (GH #102). The arrangement
  lives in an ordinary page, so editing it — in Tine or outside — is now
  reflected immediately instead of at the next graph open. A page edit is a
  membership statement: removing a `[[link]]` bullet unfavorites that page and
  adding one favorites it. This also gives favorites reordering a keyboard
  route, since the arrangement is a page like any other.

- **`logseq/config.edn` is re-read while Tine runs.** A settings change made in
  Logseq, in a text editor, or delivered by Syncthing is now picked up during
  the session rather than being ignored until the next graph open — and
  therefore no longer computed against a stale copy. Favorites, shortcuts,
  macros, the home page, journal formats, hidden properties and the rest all
  follow. Tine only pays for the reload when the file's bytes actually differ
  from those it is serving, so its own settings writes and repeated identical
  deliveries cost nothing.

- **Privacy-safe diagnostic reports** (GH #343). Every production build now
  retains a bounded current-and-previous-run flight recorder of fixed operation
  names, outcomes, timings and counts. Settings → Diagnostics previews the JSON
  before the user chooses to copy or save it; nothing is uploaded automatically,
  and graph content, paths, page titles, queries, URLs and credentials are
  excluded by the recorder API. Release CI also retains exact-commit native
  symbols and hidden frontend source maps outside the shipped packages.

- **Experimental 32-bit Windows packages** (GH #275). Releases now produce an
  `i686-pc-windows-msvc` installer and portable ZIP for older Windows 10 tablets.
  The pilot is deliberately excluded from automatic updates until it has been
  exercised on a reporter's real 32-bit device.

- **Favorites can be arranged into named groups.** One level, plain-text group
  names, collapsible, with drag between groups as well as within one. Deleting a
  group never unfavorites anything — its pages move back to the ungrouped list.
  The arrangement lives in an ordinary page in your graph, so it syncs and
  merges like everything else rather than as an opaque settings blob, and
  because its entries are real links a page rename follows them automatically.
  `config.edn :favorites` stays exactly what it was — the flat list Logseq
  reads — so Logseq keeps working. Nothing is created until you actually make a
  group: if you never group anything, nothing about Favorites changes (GH #102).

### Changed

- **Typing in the Linked References search box now also narrows the reference
  chips below it.** The reference list already shrank as you typed; the chips —
  the pages and tags you pick from — were computed over every backlink, so they
  and their counts never moved. They now follow what you type, which is what
  Logseq's equivalent field does and what the list is for. A chip you have
  already selected stays visible even when your text filters its last backlink
  away, at count zero, so a filter can never become unreachable (GH #173).

- **A journal day with more than one file is now resolved on the day itself.**
  These days — usually a leftover of changing the journal date format, which
  never overwrites the old file — used to reach you only as a sticky notice at
  startup pointing at Settings. They now join the conflict badge, the dock and
  the walk like every other conflict, and the day page offers the same
  side-by-side review: keep a line from either file, or keep both. Keeping both
  is what "Merge" did in Settings, so nothing was lost by moving it here; the
  other file goes to the recoverable trash once you apply. Opening, renaming and
  trashing an individual file are still offered, on the day and in Settings.
  Two files in different formats (a `.md` and an `.org` for one day) can't be
  folded together and say so instead of offering a choice that could not be
  applied. The startup notice is gone.


- **Copy / export names its two content choices after what you actually get.**
  The explicit *Content* option in "Copy / export as…" now reads **Plain text**
  (cleaned, as displayed) and **Markdown** — or **Org** on an Org page —
  (preserved source syntax: bold, highlighting, links, properties and
  structure). The preserve choice was always implemented but shipped under
  the internal label "Source"; users looking for the Markdown-preserving
  option could not find it (GH #352).

### Fixed

- **Future iOS/TestFlight builds now use Tine's application icon.** The generated
  Xcode project previously retained Tauri's template icon even though Tine's
  complete iOS icon set was tracked in the repository. Project preparation now
  installs that set before Xcode compiles the asset catalog, and the signed-IPA
  contract compares the packaged primary icon's pixels with Tine's source. The
  already-submitted `0.6.95.8` beta is unchanged.
- **Dragging a favourite in the sidebar no longer selects its title.** The
  reorder drag is a pointer gesture, not a text gesture, but nothing suppressed
  selection, so the label smeared under the cursor. Applies to both reorderable
  sidebar lists.
- **The Linked References filter no longer claims to have filtered a list it has
  not.** While the descendant index is still loading the panel deliberately
  shows every reference — the local text it has is only a subset, so hiding a
  reference could hide a real match — but the summary still read "N of N
  references". It now says indexing is in progress and that the filter applies
  when it finishes (GH #173).
- **Deleting an open page on Android no longer passes through an unexplained
  black frame.** Tine still waits for pending edits and the native trash
  operation to become durable before navigating anywhere, but it now retires
  the deleted page's pane routes in that same durable continuation, before the
  loaded page is purged. Debug mode also times confirmation, saving, native
  deletion, fallback loading and first paint separately so remaining
  device/storage latency can be diagnosed without logging note names or paths
  (GH #376).

- **Creating a journal no longer makes the next Direct Files page fail to save
  on Windows.** Windows may report several `Create`, `Modify`, and rename events
  for Tine's own atomic page publication. Those exact self echoes now validate
  the published path, bytes, and physical file identity under the same write
  lock instead of raising the external-change frontier while the watcher waits
  to reconcile them. A changed external file, an identical-byte replacement
  inode from a sync service or second Tine, ambiguous events, and portable
  case/NFC collisions remain fail-closed (GH #374, follow-up to GH #366).

- **Block zoom keeps pointing at the intended block after siblings are inserted
  or reordered.** Tine now keeps its deterministic, UUID-shaped runtime
  locators separate from authored `id::` / Org `:id:` identity, resolves the
  unique authored claimant first, and refuses ambiguous duplicate authored IDs
  instead of guessing. Existing graphs are not rewritten (GH #373).

- **Windows self-update now follows the system proxy route and shows one update
  offer at a time.** The native updater already used the Windows trust store,
  but its reduced feature set omitted Reqwest's separate Windows system-proxy
  integration, so it could fail to fetch `latest.json` even while WebView2 and
  the browser reached GitHub. Startup and manual checks also now replace the
  same release offer instead of stacking duplicate install prompts (GH #241).

- **Selecting text on Android no longer stacks Tine's formatting controls under
  the system Cut/Copy/Paste menu.** Tine's Bold, link, code, highlight and other
  formatting actions now dock above the existing mobile keyboard toolbar, while
  Android keeps the selection-adjacent region for its native actions and handles.
  The compact formatting overflow opens upward, away from the keyboard (GH #375).

- **Fitting split panes no longer keep a scrollbar merely for blank editing
  space.** The first GH #369 correction fixed short panes but still made an
  otherwise fitting page scroll whenever it occupied 60–100% of its pane. An
  idle pane now has zero blank scroll range at every fitting height; the 40%
  pane-relative breathing room returns while a block is actively edited, so a
  long page's tail remains comfortably reachable.

- **The full Rust core corpus now finishes and the release gate no longer hides
  passing tests.** Five obsolete shared-join test barriers now pause at current,
  finite clean-runtime concurrency cuts. An honest unfiltered run completed all
  2,116 selected-or-ignored tests without a hang or timeout, and 47 stale or
  passing names were removed from the release exclusion. The remaining 45
  known-red legacy-oracle tests are listed exactly and classified by behavior
  family, so a newly passing, renamed, or omitted test fails the contract
  instead of silently drifting outside the gate (GH #350).

- **Managed Storage can reopen retained edits and moves of blocks carrying a
  Logseq `id::` UUID.** Projection recovery now consults the same bounded
  baseline identity candidates as planning and commit validation, instead of
  refusing the accepted block as unauthorized when the UUID originated in the
  activation baseline (GH #370).

- **Android startup and page navigation no longer look like an unexplained black
  or blank screen while work is pending.** The native window now has light and
  night Tine backing colors before the WebView paints, startup immediately shows
  a matching readiness surface, and an in-app page load has a small visible
  indicator. Actual load failures still replace it with their error, and plugin
  revocation checks still finish before community code can activate (GH #299).

- **Clicking a block bullet no longer reports a false same-name file conflict.**
  A block zoom now keeps using the exact page already open in Direct Files
  instead of racing the durable block-ID save with a second read of the page's
  older bytes. Restored zoom tabs still load missing owners from disk, and
  genuinely different same-name physical files remain fail-closed (GH #354).

- **Page action control labels no longer join dragged text selections.** The
  journal carry-over buttons ("Carry unfinished tasks → today" and friends),
  the tag-table toggle, the guide copy button, and the ⋯ page-actions trigger
  are page chrome, not content: selecting across the page no longer copies
  their label text, while the buttons stay fully clickable and keyboard-
  focusable.

- **Joining a synced graph no longer gets stuck on an older local managed-storage
  marker.** If Direct Files is active but a previous activation left private
  managed state behind, Tine now archives that complete predecessor unchanged
  before bootstrapping the other device's shared identity, instead of trying to
  open the old marker as the new graph and reporting that it names a different
  catalog document.

- **A provider deletion can no longer erase a local edit that arrived in the
  same sync pass.** Managed sync now captures a pending Markdown or Org watcher
  epoch before applying provider projection, then drains the complete visible
  provider cut before classifying the resulting race. The local edit therefore
  enters immutable history and the normal edit-versus-delete rule settles it,
  even when the filesystem and oplog notifications arrive together.

- **Direct Files delete, rename, trash, and conflict-copy moves no longer read
  every document in the graph.** These exact no-clobber moves now validate the
  source and destination through retained metadata and portable path checks;
  document contents remain untouched and unrelated files are never opened.

- **A crash inside a Direct Files save can no longer leave a page invisible
  under hidden recovery names.** On the next checked open, one unambiguous
  stranded copy is restored without clobbering a live file. Ambiguous or
  superseded copies are retained or moved intact to recoverable conflict trash;
  lookalikes and files whose physical identity cannot be proved are untouched.

- **Changed Direct Files saves perform one fewer full-file read.** The atomic
  retirement already detaches and byte-checks the exact expected inode before
  publishing, so Tine no longer rereads the same live name immediately before
  that stronger proof. External edits still win or become an explicit conflict,
  and managed-storage projection behavior is unchanged.

- **Page lists stay fast after Direct Files file lifecycle changes.** With a
  warm graph, creates, deletes, watcher additions/removals, and renames now
  update the exact in-memory page inventory instead of making the next page
  lookup reopen and reparse the whole graph. Rename transactions reparse only
  documents whose retained final bytes they already changed; explicit titles,
  parse failures, physical paths, and watcher invalidation remain authoritative.

## [0.6.96] - 2026-08-24

### Added

- **Conflict review can now suggest a combined "Merged" version of a block both
  sides edited.** When two devices changed provably different parts of the same
  block's text (against the last version both sides agreed on), the in-page
  conflict review offers the combination as a fourth, pre-selected choice next
  to keep-mine/keep-theirs/keep-both — for sync-conflict copies and for
  `diff3`/Fossil-style merge markers alike. Where the edits overlap but the
  merge tool wrote its own `####### SUGGESTED CONFLICT RESOLUTION` sections
  (Fossil), that suggestion is offered in the same place instead, clearly
  labeled as the tool's proposal. Like every suggestion it is only
  pre-selected: nothing is applied until you confirm, the applied text is
  re-derived from the same three versions (never trusted from the UI), and
  edits that overlap — or whose combination would not survive as a single
  block — simply get no offer.

- **Conflict rows now preview the first line that actually differs**, not
  blindly the first line, with an `…` marker when earlier lines agree — and
  multi-line blocks gain a per-row expander showing the full text of each
  version with the differing lines highlighted.

- **A conflict can no longer scroll out of sight.** The in-page conflict
  review lives at the top of the page; once it scrolls out of view a slim
  one-line notice stays pinned to the top of the pane — especially on a
  phone, where the review was previously invisible until you scrolled up.
  Tapping the notice unrolls the same review in place (your reading position
  and any choices you already made are kept); tapping again, pressing
  Escape, or scrolling back to the top folds it away.

### Changed

- **The conflict review is now usable on a phone (and in a skinny split
  pane).** When the panel is narrow, the two versions stack full-width instead
  of being squeezed into unreadable columns, and the per-row choices become a
  compact strip — a color dot plus a short word, with the legend mapping each
  color to the real side name. Sync-copy names like
  `sync-conflict-20260705-141233-A2B2C3D` now read "Sync copy · Jul 5"
  everywhere (the exact file tag stays as a tooltip).

- **The startup conflict notices are gone.** The two toasts that appeared on
  every graph open while conflict copies or merge-marker files existed
  duplicated what the conflicts badge, the in-page review, and its pinned
  notice already say — and pointed at Settings instead of the in-page
  resolver. A toast still appears when a *new* conflict arrives mid-session,
  and for duplicate journal days (which have no other surface).

- **"Apply all suggested" no longer sweeps up a merge tool's own proposed
  text.** A Fossil `SUGGESTED CONFLICT RESOLUTION` body (labeled *Merged
  (tool)*) keeps whatever you set on that row; only your per-row choice (or
  the initial pre-selection you confirm) accepts text Tine did not compute
  itself.

### Fixed

- **A settings change can no longer overwrite a `config.edn` that arrived while
  it was being written.** Tine re-read the file before saving, but an external
  writer — Syncthing delivering a peer's copy, Logseq, an editor — could still
  land in the moment between that check and the write, and its changes vanished
  with no warning. Tine now publishes the file only if it still holds what it
  read, and otherwise re-applies your change on top of theirs. If a crash
  interrupts a write, the file is restored on next open rather than left
  missing.

- **Renaming a page no longer edits pages that are mid-merge.** A page whose
  file still contains unresolved merge-conflict markers is left exactly as it
  is instead of having its links rewritten inside both sides of the conflict.
  The rename still completes everywhere else, and a notice tells you how many
  conflicted pages still point at the old name.


- **Split panes whose content fits no longer show a useless vertical
  scrollbar** (GH #369 — the reporter's dashboard of short panes like "Lines"
  and "GRID" each carried a permanent bar). The end-of-page editing slack now
  measures against each pane's own height (flex spacer in the pane scroller)
  instead of the window (`40vh`): a pane up to ~60% full shows no bar at all,
  a near-full pane keeps at most 40%-of-pane of breathing-room range, and a
  long pane still scrolls independently and its tail can scroll ~40% of the
  pane up off the bottom edge while editing.

- **Advanced queries using `:inputs [:current-page]` now follow the focused
  pane** (GH #301). Tine binds Logseq's standard current-page page/ref
  relationship, reruns it on focused-page navigation, and keeps ordinary date
  inputs typed and unchanged.

- **A graph's Home page setting now follows the graph between devices** (GH
  #269). Tine reads and writes Logseq's `:default-home {:page "..."}` entry in
  `logseq/config.edn`, preserves other keys in that map, and safely migrates an
  older device-local setting after the graph opens.
- **Resolving merge markers inside Tine now stages the pre-resolution file in
  the recoverable trash** (Settings → Backups & recovery), so the sides you
  did not choose stay recoverable — the same guarantee resolving a sync
  conflict copy already had.
- **Adding a highlight no longer rewrites a PDF notes page that carries
  unresolved VCS merge markers.** The write is refused like any other save to
  a quarantined page; previously it silently lifted the quarantine while the
  merge was still unresolved in git/Fossil.
- **Conflict review no longer freezes on blocks with extremely long single
  lines.** Comparing candidate rows now caps at the first 512 characters per
  line (a 64 KB one-line block previously stalled the conflict panel for
  seconds to minutes), oversized flat pages avoid a slow exact-alignment
  cliff, and all conflict-review reads moved off the UI's request thread.

- **Managed-storage startup failures now keep their real recovery cause and stop looking active** (GH #370). A core reopen can return a typed retryable/refused result without a serving actor; startup previously wrapped that non-serving result in a managed graph slot and then replaced its useful cause with the generic “managed storage is not ready” page-readiness error. It now refuses before publication with the original redacted diagnostic, keeps the Direct Files escape available, and freezes the elapsed time when the operation reaches its terminal failure instead of counting upward indefinitely.

## [0.6.95] - 2026-08-23

### Added

- **The iOS beta can use a TineOutline-owned graph in iCloud Drive.** The native folder picker recommends `iCloud Drive → TineOutline` when iCloud is available and also accepts `On My iPhone/iPad → TineOutline`, while clearly refusing arbitrary third-party Files providers. Before Rust opens the selected graph, the iOS bridge requests any ubiquitous files that are not yet local. Signed TestFlight builds install and verify the exact iCloud Documents entitlements in both the provisioning profile and app signature.

- **macOS release builds are now signed and notarized.** The universal direct-download app and DMG use Tine's Developer ID identity, authenticate notarization with a short-lived App Store Connect token, and must pass independent signature, team, stapled-ticket, Gatekeeper, and DMG-integrity checks before the release lane can be staged. Windows signing remains separate future work.

- **Tine can now build a signed iOS beta for TestFlight.** A manual-only workflow creates and verifies a `TineOutline` IPA for the existing `page.tine.Tine` bundle ID, retains it as an immutable artifact by default, and only validates or uploads to TestFlight when that action is explicitly selected. It cannot submit or release a production App Store version. The iOS bundle includes its privacy manifest, export-compliance declaration, App Store provisioning proof, and a unique build number for each run.

- **Tine now publishes a plain-language privacy policy and support contact.** The in-app About tab links to both, the website links to the policy, and the policy distinguishes local graph data from the limited update, plugin-catalogue, documentation, and voluntary-support traffic Tine can make.

- **New editor command: Copy block embed** (GH #279) — `Mod+Shift+C` copies `{{embed ((block-id))}}` for the current block using its durable `id::`, the embed counterpart of the existing `Mod+C` block-reference copy. Remappable in Settings → Keybindings; with text selected it gets out of the way so normal copy works.

- **Logseq navigation hotstrings `gh`, `gn`, `gp`** (GH #276). `g h` opens the graph's configured home page (falling back to the journals landing when none is set — Logseq's default home), `g n` / `g p` open the next and previous journal day relative to the journal you're in (or relative to today anywhere else), in the graph's configured journal title format. All three are remappable.

- **Sheets now render in the HTML export and print output for any graph.** Until now, publishing a page holding a Tine Sheet emitted only the sheet's plain-bullet twin plus the visible `tine.*` view configuration, so the presentation — columns, grouping, computed cells — disappeared. Block-powered sheets now publish as meaningful read-only views: tables with their title/declared/formula/observed columns, typed checkbox cells, aggregate footers, and arithmetic formula columns; boards grouped by state, priority, tags, or fields, including query-backed boards; and grids with their positional cells, header rows, and nested grids. Numbered list blocks (`logseq.order-list-type:: number`) keep their ordinal markers, and blocks with LOGBOOK clock rows keep an elapsed-time badge while the drawer stays hidden. This applies to both whole-graph publishing and single-page print/PDF export.

### Changed

- **The managed-storage opt-in now says plainly that it is known to be buggy.** Settings and the built-in Guide no longer describe it merely as experimental or not mature: they state that it does not yet fully work in Tine's own testing and that work is ongoing, while retaining Direct Files as a fully supported peer rather than a migration step.

- **The first iOS beta keeps Wasm plugins disabled, as required by ADR 0052.** Installed guests are not loaded, the package/catalogue surface is absent from Settings, and plugin commands cannot register. Built-in and inert token themes remain available. Enabling iOS plugins later remains a separate product and App Review decision.

- **The iOS About tab omits the external Ko-fi support link.** Website, desktop, and Android support links are unchanged; iOS keeps only non-purchase project, privacy, and email-support links while the initial App Store review surface is deliberately minimal.

- **The public website "Demo" is now the Guide**, at `https://tine.page/guide/`: the read-only tour of workflows, reference pages, and rendered examples published by Tine's own HTML export, no longer described as a live or editable demo. Old `https://tine.page/demo/` links redirect there; the in-app Guide and the onboarding demo graph are unchanged.
### Fixed

- **Renaming a page no longer exhausts the Direct Files safety budget on very large graphs** (GH #364). A rename already makes one bounded, no-follow inventory and rechecks every file it will touch; its inner publication helpers nevertheless attempted a second whole-graph identity build, which could refuse the operation around 13,000 pages with `initial shadow peak build memory bound exceeded`. Rename now keeps the transaction's existing evidence and repeats only target-local collision and no-clobber checks while preserving external-edit detection, rollback, hard-link refusal, namespace cascades, and graph-wide reference rewriting.

- **Ctrl/Cmd+click on an internal link now opens a background tab everywhere** (GH #283). One standard pointer contract now covers page links, block refs, references, search results, Favorites, Recent, namespace crumbs and query group headers alike: plain click navigates, Shift+click opens the right sidebar, Ctrl(Win/Linux)/Cmd(macOS)+click opens a background tab — as does middle-click — and right-click keeps the explicit destination menu. (Behavior change note: Ctrl+click on a rendered `[[page]]` or `((block))` link previously opened the other pane; pane opening remains available through context menus and the window/pane gestures.)

- **Block embeds now track their source block's collapse state live and keep each occurrence's own fold** (GH #360). Before you change an embed locally it follows source folding immediately. Folding or unfolding that embedded root then stores an explicit `collapsed:: true` or `collapsed:: false` on the block containing the embed, so the choice survives reload independently of the source and other occurrences; the referenced source block is never changed.

- **PDF annotations are usable on mobile** (GH #191). Finishing a native touch text selection now opens the highlight color chooser, and long-pressing an existing text or area highlight opens the same recolor, remove, Copy ref, and Linked references actions as desktop. Touch-sized controls stay inside the phone viewport; desktop mouse and context-menu behavior is unchanged. The earlier mobile Close/Back escape fix remains intact.

- **Queries with `<% current page %>` rerun when you navigate** (GH #301). A query that explicitly carries the `<% current page %>` dyvar now binds it to the page in the focused pane — so a sidebar (or any open) query like "everything on #current page tagged #pin" updates as you move between pages. The authored query text is untouched, queries without the dyvar don't rerun on navigation, and a delayed result from the previous page can never leak into the new page's view. (`:query-page` remains bound to the block owning the query; the EDN `:inputs [:current-page]` advanced form is still outside the engine's entity binding and is documented in the issue thread.)

- **Mobile: long-pressing a page link now shows its context menu** (GH #231). Holding a `[[page link]]` (or anywhere on its angle bracket region) for ~½ second opens the same context menu desktop right-click gives, instead of silently selecting the link text. Quick taps still navigate, moving your finger cancels the hold (so scrolling is unaffected), and desktop + mouse behavior is unchanged.

- **Typing `(`, `{`, `[`, `"` or backtick now inserts its counterpart by default** (GH #291). Logseq has always paired these; Tine's pairing existed but was opt-in, so on a default install the two reporters naturally disagreed. It is now on by default — Settings stays available to turn it off (an explicit opt-out is remembered). Brackets doubling (`[[`, `((`, `{{`), selection wrapping, type-through, Backspace-on-empty-pair, IME composition, and the always-on `[[ ]]` page-ref pairing behave exactly as before.

- **Code blocks no longer jump layout when clicked** (GH #357). Clicking a fenced code block used to swap the mono, unwrapped, padded code card for a proportional 16px-textarea view that soft-wrapped long lines, visibly re-laying out every line. While a block is a code fence (Markdown ` ``` `/`~~~` or Org `#+BEGIN_SRC`/`#+BEGIN_EXAMPLE` — not `calc`, not mixed paragraph+fence content), the editor now presents as the same card: identical font, size, leading and padding, zero soft wrapping, horizontal scroll for long lines instead. The text stays the honest raw source, fences included, and it flips in and out live as you type.

- **Searching for a page alias opens the real page, not a phantom alias page** (GH #353). When an alias's text was also referenced anywhere (`[[Book]]`), search (Ctrl+K) and the `[[` / `#` autocomplete listed both the owning page and a separate alias-named virtual page — selecting it opened a standalone "Book" page instead of the original. The shared page-candidate search now treats an alias like the page name itself, so it can never be its own result; case variants and multiple aliases are covered, ordinary pages that merely overlap an alias still rank normally, and the owning row shows an "aka Book" hint so the match is understandable.

- **Files and folders linked inside `assets/` open in the system viewer / file manager** (GH #367). A labeled link such as `[image](./assets/quick-capture.png)` or `[path](./assets/)` (Markdown or Org) was handed to the external-URL opener, which rejected the relative path, so nothing opened. Such links now resolve extension-agnostically through the graph's asset opener: a file opens in the OS default app, a directory or the assets root opens in the file manager, and percent-encoded nested paths are decoded first.

- **Enter at an in-block line break no longer leaves an empty first line** (GH #361). Pressing Enter with the caret right after an in-block newline now turns that newline into the block boundary, matching Logseq: the previous block ends with its last text line and the new block starts with the next line's actual text — on desktop and mobile. Shift+Enter's in-block newline, mid-line splits, and Enter at the very start of a block are unchanged.

- **Blocks opened in the right sidebar always show their children** (GH #358). Shift-clicking the bullet of a collapsed block parked it in the sidebar but hid its child content until you first expanded it in the main page. The sidebar now treats the opened block as the root of its own view, exactly like zooming in the main page — children always render, and deeper collapsed blocks stay collapsed as expected.

- **Page-reference styling updates as soon as a referenced page gains content** (GH #355). A `[[Page]]` link could stay in the "missing page" style after its target was created later in the same session, refreshing only on restart. The existence answers now invalidate whenever the graph's page inventory changes, so links restyle immediately — both when a page appears and when one is deleted.

- **Block reference locations can be collapsed to a compact overview** (GH #344). The expanded view you get from a block's reference-count badge now offers Collapse all / Expand all: collapsed groups show only their source page title and disclosure button, which re-expands the breadcrumb and referenced block while the title itself keeps its normal navigation behavior. The state is local to that view — the page-level Linked References section keeps its own.

- **Arrow keys now move between bullets inside linked references, block references, query results, and embeds** (GH #341). Previously, pressing Up/Down while editing a block in one of those views moved the caret into the block's owning page outline — an editor that usually isn't visible there — so the cursor simply vanished. Navigation now steps through the blocks exactly as rendered in that view, while structural edits (merges, indent) keep operating on the real page outline.

- **Linked References: include filter chips now combine with OR** (GH #273). Selecting two pages/tags in the filter panel previously required every backlink to reference both, so the union you meant to keep collapsed to nothing. A backlink now survives when it carries any included facet; exclude chips still subtract cumulatively, and typed search still narrows the result further.

- **Search and Quick Switcher results support modified clicks** (GH #288). Middle-click and Ctrl/Cmd+click open a result in a background tab of the current pane while the switcher stays open, so you can fan several hits out at once; Alt+click opens in the other pane; Shift+click opens pages and blocks in the right sidebar. Ordinary clicks, Enter, and the existing Shift/Alt+Enter shortcuts are unchanged. This is the same action set the Enter-key modifiers already offered, now reachable by mouse.

- **New actions: keyboard pane resizing** (GH #286). Four remappable commands — Grow/Shrink active pane width and Grow/Shrink active pane height — nudge the nearest split of the matching axis by five points per step (the existing 15–85% limits apply). They ship unbound so you can assign your own chords in Settings → Keybindings, and are also available from the command palette.

- **New action: Toggle maximize active pane** (GH #285). One pane can temporarily borrow the whole pane area (sidebars untouched) — useful when limited space wraps long lines in a multi-pane split. Toggling again restores the exact split arrangement and sizes; the state never survives into sessions or workspaces. Default shortcut `Ctrl/Cmd+Alt+M`, remappable and available from the command palette.

- **Move Tab to pane {left,right,up,down} now creates the pane when none exists** (GH #282). Previously the command did nothing unless a pane already lay in that direction — so from a one-pane window (the most common starting point) it never did anything at all. With several tabs in the source pane, the active tab moves into a new pane on the requested side; with only one tab, the new pane opens as a mirror of the current tab and history and the original stays, since Tine panes are never empty. Moving into an already-existing pane behaves exactly as before.

- **Android: hiding the keyboard no longer taps the note behind the toolbar** (GH #336). The editor toolbar's hide-keyboard button blurred the editor on touch-down, which closed the keyboard and removed the toolbar mid-gesture, so the tap's release landed on whatever block happened to be underneath. The button now consumes the whole touch gesture.

- **Calculator blocks no longer render a phantom empty line** (GH #339). After exiting edit mode, a ```calc block showed one extra blank row below the last expression (the fenced block's trailing newline was rendered as a row). Blank lines between expressions still keep their positions.

- **The Settings dialog can be enlarged on desktop** (GH #287). A new maximize/restore button in the Settings header grows the dialog to nearly fill the window with a comfortable margin, preserving the selected page and scroll position; closing Settings always restores the default size. Narrow/mobile screens are unchanged — the sheet already fills the viewport there.

- **Tab close buttons always sit at the tab's right edge** (GH #340). With short titles the ✕ no longer drifts to just after the text — it stays pinned rightmost at any tab width — and it is now a real keyboard-focusable button with its own "Close tab" tooltip instead of showing the tab's "Double-click to pin" hint.

- **No more white frame around the page after clicking empty space and pressing a key** (GH #345). Clicking an empty spot of the main content focused the page scroller, and the next keypress flipped the browser's focus heuristic, painting its default white frame around the whole content area. Only that default frame is suppressed — the pane-select ring and the usual focus cues on buttons and other controls are unchanged.

- **Managed-storage block moves across journal-day boundaries now stay immediate and keep keyboard focus.** The source and destination publish as one durable foreground transaction, so archive/SQLite derivatives no longer dim or stall the interface before the block appears on the adjacent day. The foreground path is graph-size invariant at 100 and 10,000 pages, and rapid queued edits use exact pending-projection indexes instead of repeatedly scanning the journal prefix. Response-replay cleanup now runs on its own bounded retry lane, so a slow acknowledgement cannot stall the next move; actor cleanup remains crash-safe, bounded, and explicitly runnable. Multi-page foreground prefixes now also drain from accepted state instead of letting later queued catalog heads block an earlier projection, and a peer move no longer stalls merely because this device concurrently advanced an unrelated page in its catalog. Page and namespace renames likewise use exact SQLite name/range lookups instead of enumerating every unrelated graph page before the indexed reference rewrite. Accepted saves advance authenticated roots by path-copying only changed documents and the new batch, provider-head publication reads an incremental frontier-tip set, and clean projection attach decodes only current path heads; none of these routine boundaries now clone or replay the graph/session history.

## [0.6.94] - 2026-08-22

### Added

- **Live Direct Files save conflicts now use Concord's in-page, block-level
  resolver.** If another device changes a file underneath a retained Tine draft,
  both versions appear above that page with three-way suggestions and per-block
  keep-this / keep-that / keep-both choices. The draft is kept in app-private
  recovery state, survives a Tine restart, and is removed only after a
  revision-guarded resolution commits. The old global *Keep mine / Use current*
  bar is no longer used for Direct Files conflicts.

- **Conflicts are now one calm queue you resolve inside the page.** Everything
  that needs your judgement — a Syncthing/Dropbox/Seafile conflict copy, or a
  page carrying unresolved git/Fossil merge markers — appears in a single
  `N conflicts` badge at the bottom of the sidebar, and clicking it walks you to
  the next conflicted page. Nothing about a conflict is written into your graph:
  the queue is recomputed from what is on disk, so it costs no storage, cannot go
  stale, and survives restarts by construction. Opening a conflicted page shows
  the two (or three) versions block by block, above the outline, named by
  whatever produced them (a git ref, a device tag), with per-block keep-this /
  keep-that / **keep both**, `N conflicts ↑↓` to walk between them, and a
  suggested resolution pre-selected wherever a common ancestor answers the
  question. Keep-both writes the two versions as adjacent sibling blocks —
  ordinary outline Markdown. Nothing applies until you click *Apply resolution*,
  and leaving a page with work outstanding gets a one-line note, never a blocking
  dialog. (ADR 0057; Concord P4, part of GH #337; see docs/concord.md →
  "Resolving conflicts".)

- **git and Fossil merge conflicts can now be finished in Tine.** A page whose
  file carries `<<<<<<<` / `|||||||` / `=======` / `>>>>>>>` markers is still
  quarantined from ordinary saves — Tine never mangles a conflicted file — but
  its marker sections are now parsed into complete page versions and reviewed
  with the same block-level machinery as a sync conflict copy. `diff3`-style and
  Fossil markers carry their own common ancestor, so most blocks arrive already
  decided; applying writes the merged page with no markers at all, which lifts
  the save quarantine by itself. It is the one circumstance in which Tine writes
  a marker-bearing file, and only as the direct result of the resolution you
  just confirmed. (Concord L5 completion.)

- **Bulk external revisions — a `git checkout`, `fossil update`, branch switch, or big sync — are now handled as one calm epoch.** When one burst of external file changes touches more than 32 pages, the watcher reconciles it in a single pass against a consistent snapshot and tells the interface once (`graph-changed-bulk`) instead of once per page: one derived-view invalidation, visible pages refreshed through the existing safety checks (a page being edited defers its reload exactly like a single change), everything else reloaded lazily on navigation, and a single summary toast — "N pages updated externally", with a conflict count if any changed pages had genuinely diverged unsaved edits. Previously every page cost its own event, dataRev bump, and page fetch, and nothing summarized the revision. Small changes are untouched: at or below 32 pages, per-file behavior is byte-identical to before. (Concord P2, part of GH #337; see docs/concord.md → "External revisions".)

- **Sync-conflict merges now come with per-block suggestions.** Tine keeps a
  private per-page record of the last version it agreed on with the disk (the
  Concord base ledger — stored in app data, never inside your graph, always
  safe to delete). When you review a Syncthing/Dropbox/Seafile conflict copy,
  Tine compares both sides against that remembered version: blocks only one
  side changed arrive with the right choice pre-selected and labeled
  *suggested*, and only blocks both sides changed still need a real decision.
  Nothing is merged without your confirm, exactly as before; with no
  remembered version the diff simply looks the way it always did.
  (ADR 0056; part of Concord P3, GH #337.)

- **A path-free block-diff command pair (`text_block_diff` /
  `text_block_diff3`)** diffs two or three raw page texts with the same
  block-tree engine the conflict merge uses — the seam the upcoming in-page
  conflict review builds on.

- **Tine now refreshes when you return to its window.** Some setups deliver no filesystem event at all — a network mount, a sync client writing through a path the kernel doesn't report, an app the OS suspended while you were away — and a page could sit stale indefinitely with nothing apparently wrong. Coming back to the Tine window now replays any reload that was deferred while you were editing and asks the watcher for one full pass over the graph. Anything that changed is handled exactly as a live change: a page you are editing is still deferred, never yanked. Throttled, so alt-tabbing costs nothing. (Concord P5, part of GH #337.)

- **A new "Always ask before applying an external change" setting** (Settings → Backups & recovery, off by default). By default a page you have open with nothing unsaved updates silently when another editor or a sync tool changes its file, the same as a code editor. Turn this on and Tine holds the change instead: the page keeps showing what you were reading and offers *Reload from disk* / *Keep mine* in a small bar above the content — never a dialog, never blocking. Everything that already asked keeps asking; only the silent case changes. (Concord P5, part of GH #337.)

- **The file watcher now keeps always-on latency receipts for external-change batches.** Each batch that surfaces a change (or an error scheduling a retry) records how long it spent between the OS callback, the post-debounce reconcile, and the `graph-changed` events reaching the UI, logs one structured line, and lands in a small in-memory ring the new `watcher_latency_recent` debug command returns — so slow-external-change reports (GH #337's 5–20 s) can be diagnosed from the reporter's machine instead of guessed at. Works in both inotify and poll watch modes.

- **Managed-storage activation no longer rejects a complete graph because Direct Files or the startup path catalog retained a different one-page inventory.** Readiness is now proved inside the candidate managed generation by opening its transactionally complete, exact-frontier-stamped SQLite inventory and a real page; the candidate remains unpublished until that proof succeeds.

- **Files with unresolved git/Fossil merge-conflict markers are now quarantined instead of mangled.** A page whose file contains column-0 conflict markers (`<<<<<<<`, `|||||||`, `=======`, `>>>>>>>`, and Fossil's verbose variants) stays fully readable, but every save to it is refused with a message naming the markers — previously an edit re-indented or dropped the markers on re-save, which broke git's own conflict detection and could silently lose one side of the merge. Markers quoted inside code fences don't trigger the quarantine. Affected files are listed in Settings → Backups & recovery, and the page shows a banner explaining how to resolve.

### Changed

- **Conflicts are now resolved in one place: the page.** The block-by-block merge dialog inside Settings is gone. Settings → Backups & recovery keeps the *inventory* — which conflict copies and marker-bearing files exist, **Review in page…** to go to one, **Discard copy**, and the case of a copy whose original page no longer exists — while the review itself happens next to the blocks. The two surfaces had drifted into opening with different pre-selections for the same conflict, which is exactly what Concord exists to prevent; the in-page resolver gained the dialog's one exclusive capability (choosing what happens to the page's own properties when the two sides disagree) so nothing was lost. The VCS-merge-markers panel, which previously offered no action at all, now also links to the page. (Concord P5, part of GH #337.)

- **Opening a graph no longer renames journal files.** A journal file whose name is not its date (`Jun 18th, 2026.md` rather than `2026_06_18.md`) can't be matched to its day, so that day looks empty — and Tine used to fix this silently at every graph open, and after any settings change. It is a repair you didn't ask for, applied to files you own: in a graph kept in git it appeared as a batch of renames the moment Tine started. The files are now listed under Settings → Backups & recovery → **Journal files named by title** with one button to rename them, which takes a snapshot first and never overwrites a name that is already taken. (Concord P5, part of GH #337.)

- **Experimental managed-storage activation now reuses the parser facts it already produced during source capture.** Search text, tasks, properties, tags, headings, and collapse state travel through one bounded activation-only handoff and are accepted only when every terminal page and block still matches the authenticated engine state exactly; oversized or mismatched inputs fall back to the independent parser path. The 13,000-page fixture reused all 13,000 pages with no misses and cut SQLite lowering from about 8.1 s to 6.7 s, although total activation remained within run-to-run noise at 69.1 s. The same pass now reuses one authenticated catalog window while resolving block identities, avoiding a graph-sized catalog proof per UUID on pages that contain several `id::` values.

- **Experimental managed-storage activation no longer explodes a dense reference catalog into hundreds of thousands of tiny immutable files.** `tine-storage` 0.6.2 constructs oversized Patricia ranges in bounded canonical chunks and admits the representative 130,000-block catalog in seven packs with no capacity fallback. Tine also sizes that bounded construction from real available memory on Windows. On the 13,000-page release fixture this cuts activation from 86.1 s to 67.5 s and makes SQLite, rather than immutable-catalog fallback, the clear remaining bottleneck.

- **Experimental managed-storage activation now lowers each terminal page once for both SQLite and its exact-byte shadow proof.** SQLite consumes bounded terminal-page chunks while an activation-only sink derives compact, unpublished shadow evidence from the same parser-owned pages; only after SQLite has completed is that evidence bound into the atomic shadow proof. Cold recovery retains the independent builder, and differential plus crash-cut tests require both routes to publish identical durable bytes.

- **Experimental managed-storage activation no longer writes and rereads a graph-sized operation spool for ordinary graphs.** Canonical semantic operations stay in a measured, byte-bounded memory builder through partitioning and detached authoring; oversized imports retain the exact spill path, and both routes are differentially required to publish the same aggregate and commit. SQLite's uninterrupted-build shortcut now retains only the authenticated accepted events it actually consumes.

- **Direct Files task queries now use the same disposable SQLite fact layer as managed storage without making SQLite part of saving.** The already-parsed page cache feeds one background, coalescing worker; clean reopens reuse unchanged page facts, and task candidates are admitted only at the exact current cache generation before Tine's existing query parser evaluates them. A sidecar lease prevents concurrent graph instances from replacing one another's ready facts. Missing, stale, corrupt, incompatible, leased, or unwritable SQLite state falls back to the established Direct Files evaluator. The switched task family no longer uses its old whole-graph candidate scan as the ordinary route, while retaining the bounded final-result memo that keeps reactive re-renders cheap.

- **Block search, the `((` picker, and referenced-page autocomplete now share the same disposable SQLite fact layer in Direct Files and managed storage.** SQLite supplies only generation-coherent candidates and original-case reference spellings; Tine's existing parser still owns exact fuzzy matching, ordering, property-reference rules, and presentation. The ordinary ready path no longer scans every parsed block or maintains a second referenced-name semantic cache. Missing, stale, leased, or incompatible SQLite state still falls back to the already-parsed graph without blocking open, edit, save, or external-file observation.

- **Aliases, backlinks, unlinked references, and block-reference lookup/counting now use that same disposable SQLite projection in Direct Files.** SQLite narrows only an exact current cache generation and Tine still verifies every semantic result with the parser; unsafe tokenless names and non-UUID `id::` values use the parser fallback. The former in-memory alias, reference-candidate, block-identity, and block-reference-count indices and their foreground maintenance have been removed rather than retained beside SQLite.

- **Managed-storage path names now come from `tine-storage`'s certified format manifest.** Tine core retains only a definition-free compatibility import, so releases pin one complete, machine-readable layout vocabulary without changing any persisted path.

- **Ordinary saves under experimental managed storage do substantially less repeated work.** The hot path now reuses parser-owned commit evidence, the exact accepted editor post-state, and the preceding projection when their identities still match; ordinary projection edits are patched instead of rebuilding the page. The proofs fail closed to the complete path whenever any prerequisite is stale or absent.

- **Managed-storage saves now return from one bounded foreground commit instead of rebuilding or publishing graph-wide derived state.** The exact Markdown/Org update and one private journal append establish the accepted edit; the hot overlay serves it immediately while immutable archive, SQLite, provider, checkpoint, and journal-compaction work drain afterwards. Consecutive saves use the SQLite baseline plus the exact journal suffix to prove their predecessor without reconstructing the whole page. The release gate measures a 511-block page at under 50 ms p95, and fails if the old full-page predecessor reconstruction returns. Crash replay marks pending task-query facts incomplete and safely uses the complete evaluator until rebuilt; an append whose outcome is genuinely unknowable stops further edits until restart replay, rather than risking a duplicate operation.

### Fixed

- **Managed storage now activates and saves on Android shared storage without
  requiring hard-link or flagged-rename support.** Private segment, frontier,
  and selector publication use the app-private sole-writer atomic-rename
  fallback. The reconstructible Markdown/Org projection also falls back from
  Android shared storage's `EACCES` answer for flagged `renameat2` to the
  existing reserve-and-ordinary-rename protocol; a real permission denial still
  fails that ordinary rename, and shared/provider authority remains strict. The
  real app-UID activation, edit, crash-reopen, share-setup, shutdown, and reopen
  journey therefore no longer stalls after a durable edit with `Permission
  denied (os error 13)`.

- **A pending managed-storage edit no longer makes unrelated pages disappear
  until the derived projection drains.** Exact-path loads now combine the
  exact-frontier SQLite baseline with only that path's journal-durable overlay,
  instead of globally abandoning the baseline whenever any page has pending
  derived work. Untouched pages therefore remain readable after a crash reopen
  while another page's Markdown/SQLite publication catches up.

- **Direct Files no longer repeats whole-graph work on ordinary foreground
  paths.** Opening Journals before background warm now inventories filenames
  without reading and parsing every ordinary page. Creating one page uses the
  warm semantic-identity generation plus target-local no-replace publication,
  instead of hashing the graph twice, and advances the cached page inventory
  incrementally. Raw filesystem callbacks now publish an O(1) creation barrier;
  the debounced watcher owns the single final read/parse, so event bursts do not
  parse intermediate versions before coalescing.

- **Applying a sync conflict no longer leaves the pre-merge editor behind.**
  Concord now drains the page's pending save, blocks mutations for the guarded
  merge, installs the exact page returned by the native commit, and only then
  releases editing. This prevents the old open copy from immediately creating a
  second conflict or appearing to undo the chosen merge. Newly delivered copies
  also raise one actionable notice which retires with the resolved conflict;
  resolving today's journal updates it in place without dropping it from the
  live Journals feed. Deferred winner-file events are replayed as soon as the
  guarded mutation releases, and an older inventory scan cannot resurrect the
  resolved conflict when ordinary editing resumes. Same-content resolutions now
  keep the returned disk revision, an in-flight Journals refresh cannot publish
  a partial feed without today, and Apply refuses to discard edits made after a
  live-conflict comparison was shown. After restart, a recovered unsaved draft
  remains the reviewed side instead of being overwritten by the disk-loaded
  editor. Android now defaults to its native
  inotify-backed watcher; polling remains available and uses the same
  reconciliation semantics. (GH #337.)

- **Returning to Tine can no longer open an editor over a stale page.** A
  focus-driven disk scan now has an explicit native completion receipt, waits
  for frontend page application, and finally verifies only the visible/edited
  working set against the current backend cache before admitting input. Clean
  external changes appear first; dirty pages become Concord conflicts instead
  of being replaced. The check stays bounded by active pages, not graph size.

- Opening a long-lived managed graph got slower the more edit history it had,
  independent of graph size: the startup replay re-validated every remaining
  batch's projection objects once per admission round. Each batch's
  dependencies are now computed exactly once, which roughly halves a
  multi-hundred-save reopen; the remaining history-proportional cost is
  tracked for a deeper fix.

- The one-time app-data migration at startup no longer trusts a momentarily
  unreadable `backups/` folder: any read error now means "assume there is user
  data and leave everything alone", the existing folder is set aside instead of
  deleted until the migrated data is actually in place, and an interrupted
  fallback copy can no longer leave a half-populated app-data folder behind.

- **A formatting-only external rewrite no longer wedges every later managed-storage save of that page.** A Windows peer or external editor may legitimately change CRLF/LF line endings or trailing-newline spelling without changing the outline. Tine used to recognize that reconciliation was a semantic no-op but kept comparing later saves with the old activation bytes, so every save was refused forever. Local-save capture now proves the endpoint's exact live bytes against accepted semantics and uses those bytes as the guarded predecessor. Formatting remains local to that device and out of shared history; a real semantic change still reconciles normally, and a second external write is still protected by the exact-base guard. (GH #362.)

- **On Android, the Back gesture works again once you have navigated.** Tauri's own back handler was registering itself after Tine's — Android gives the gesture to whichever handler registered last — and it answered Back by stepping the WebView's history. With the mobile router pushing one history entry per page you open, that meant every Back after your first navigation quietly moved the page *behind* whatever was on screen: an open Settings modal never closed, and the drawer and the safe-close path never saw the gesture either. Tine now claims the gesture from its own Android plugin, which starts strictly later than Tauri's, so Back peels an in-progress shortcut recording, then a settings search, then the modal, then a drawer, exactly as it always intended to.

- **Saving PDF highlights no longer reformats the annotation page.** The `hls__…` page was written with default formatting rather than its own, so every highlight save re-indented the whole file — including notes you had typed under an annotation — and re-terminated it, even when the highlight set was unchanged. It now reproduces the file's own indentation, line endings and blank lines, and an unchanged highlight set writes nothing at all. (Concord P5 write-shyness, part of GH #337.)

- **A repository inside your graph folder no longer wakes the file watcher.** Events under `.git`, `.hg`, `.svn`, `.jj`, `.bzr`, Syncthing's `.stfolder`/`.stversions`, and `node_modules` are now discarded before they cost anything — a `git gc` or a rebase used to push thousands of events through the watcher's per-event work before each was discarded further down. Nothing that can contain notes is affected. (Concord P5, part of GH #337.)

- **Managed storage on Android turned itself on and then flooded the screen with the same red error, forever.** The graph had one page name written to disk twice — an ordinary thing to end up with: a backup copy, a graph synced between a Mac and a Linux box (which spell accented letters differently), or a title containing a `#` that one editor writes literally and Tine writes escaped. Turning managed storage on already handles that correctly: it keeps the first file as the page and leaves the other one exactly where it is. The trouble came immediately afterwards, because the part of Tine that watches for outside edits did not follow the same rule. It met the second file, decided it was a brand-new page, found its name already taken, and refused — not just that file, but the *entire* reconciliation, so no outside edit to any page in the graph could be imported ever again. And because that refusal repeated on every retry, and each retry passed through a step the app read as "recovered", the same message was raised as a new toast every few seconds with no way to dismiss it. Both halves are fixed. Reconciliation now makes exactly the same choice activation does: the established page keeps the name, the duplicate file is left untouched and simply carries no page, and everything else in the graph reconciles normally. Nothing is ever moved, rewritten or deleted to achieve that, and a page that already exists is never taken away from you. Separately, a condition like this now says its piece once and leaves the live detail to Storage & sync, instead of repeating itself until you close the app.

- **Managed storage on Android saved a page for the first time, and then could not set up sharing.** With the save fixed, the next step of the journey failed instead: turning the graph into a shared one refused immediately with a bare `Invalid argument`. The cause was the same missing rename: Tine's sharing area lives inside the graph, on Android's shared storage, and every file Tine publishes there ends by moving its own leftover temporary entry aside with the rename flag that storage does not implement — so not a single shared file could be written. Those leftovers are throwaway diagnostic copies, so they now move through the same claim-the-name-first publication the graph files use, and sharing completes. One of the sites needed a different answer: it swaps two names at once, and there is no non-atomic stand-in for a swap. Rather than fake it with a three-step shuffle, Tine uses the fact that the destination is already occupied by a zero-length marker it created itself, and does a single ordinary rename onto that marker — atomic everywhere, with no moment where the file being retired exists under neither name. What that gives up is stated plainly and handled: the old name is left free afterwards, so anything that reappears there is preserved as evidence and the operation refuses rather than guessing. Real disk errors still fail, as before, and every refusal in this area now names the exact operation and both filenames instead of a bare error number.

- **Managed storage on Android still could not save a page — the rename that publishes the file is unsupported there.** With the directory-flush refusal handled, the very next operation failed instead: to publish a page Tine moves the live file aside under a hidden name and then moves the new bytes into place, using a rename that the operating system guarantees will never overwrite an existing file. Android's shared storage does not implement that rename flag at all, so every save stalled again — the edit was durable inside Tine but never reached the graph. Tine now recognises exactly the three "this filesystem does not implement that" answers and publishes another way: it first claims the destination name with an exclusive create, which fails if anything is already there, and only then moves the file onto it. The guarantee that matters — never silently destroy a file that already exists at the destination — is unchanged, and a failed publication no longer leaves an empty file behind at a page name. Anything else the filesystem reports (a disk error, a full disk) still fails the write, and files Tine is the sole authority for keep the atomic rename on every platform. The same limitation exists on FAT/exFAT removable media and some network mounts, so the fix is not Android-only.

- **Managed storage on Android could still never save a page — this time the graph write itself.** With the previous refusal fixed, every save on Android reached the point where the Markdown/Org file is written into the graph and then failed there forever: 64 retries per save, all with the same `Invalid argument` from the operating system, so the edit was durable inside Tine but never reached the user's file. Android's shared storage does not always let an app force a directory's contents to disk, which is a barrier Tine uses to make a crash safe. Tine now distinguishes the two kinds of thing it writes: state Tine is the sole authority for keeps that barrier on every platform, while the Markdown/Org file — which Tine can always rebuild from its own already-durable record — accepts that Android cannot provide it, exactly as the app-private setup path already did. A barrier the platform refuses is not a crash-safety problem there; retrying it forever was. Two related improvements: a save that genuinely cannot be finished now gives up after it sees the same failure twice instead of burning the whole retry budget, and every filesystem operation on the graph-write path now reports *which* operation and *which* page failed instead of a bare error number.

- **Managed storage on Android could never save a page.** Activation worked, the page loaded, and then every single save was refused. The cause was one wrong branch: when a save's manifest commit succeeded but its disposable derived state (the SQLite cache and the Markdown projection) had to be retried, the retry was handed to the *retired* storage engine's publication machinery, which the current engine never populates — so it refused instead of retrying. Android takes that path on every save; desktop Linux never did, which is why it stayed invisible. The current engine now finishes its own retained work and reports the save, or defers it for a later retry, and never refuses. Should a retry not settle, the save now also reports *why* the retry was needed, so the underlying platform cause stays visible instead of hiding behind a successful-looking save.

- **Quitting managed storage after an external rescan is no longer slow on a real-sized graph.** Reading one page from the immutable managed baseline used to re-verify the *entire* sealed pack it lives in, so any pass over the graph — including the clean shutdown drain after a rescan — cost time proportional to pages × pack size. A 1,000-page graph spent about 18 seconds draining, and on a slower machine the drain hit its 30-second ceiling and gave up. Each sealed pack is now verified once per open instead of once per page: the same drain finishes in about 2 seconds. Every page's own bytes are still checked against their sealed digest on every single read, so damaged data is still refused.

- **A managed page save that fails for an internal reason now says which internal reason.** Refusals raised by the editor layer against a request the application layer built itself used to arrive as an unattributed "sync actor refused application page intent", so a failure reachable only on a device we cannot attach a debugger to (Android, or a user's machine) carried no evidence at all. Every such refusal on the managed load/save path now names its stage, and an error crossing between the editor and application surfaces keeps that stage instead of dropping it. No refusal decision changed; only what the refusal is able to tell you.

- **Managed-storage recovery and sharing no longer stall or refuse clean shutdown while reconciling an unchanged large graph.** The handoff scan now compares exact accepted bytes without rebuilding semantic mutation authority for every unchanged page; only paths whose bytes actually differ enter the full parser-owned reconciliation proof. The scan still yields between bounded slices, remains visibly pending, and cannot declare a safe shutdown until its exact epoch settles, while a clean drain is no longer capped by a retry count smaller than an ordinary graph.

- **Enabling or joining managed storage no longer takes the graph away while setup is still running.** Tine keeps the exact Direct Files generation serving while it builds and proves the private managed candidate, rejects the handoff if the source changed, and then publishes the ready candidate exactly once. A failure or cancellation therefore leaves Direct Files usable; a crash restarts in either Direct Files or the already-proven managed generation, never a half-switched mode. Settings trusts the native readiness receipt instead of racing it with a second page probe.

- **An external change to a page you are editing is no longer silently dropped.** The watcher correctly declines to yank the caret mid-edit, but the declined reload used to be forgotten: the page stayed stale until some unrelated event touched it again. Tine now records the skipped reload and replays it the moment the blocking state clears — editing ends, a block move settles, or a title rename/IME composition finishes — re-checking at that moment whether the page has meanwhile gained unsaved edits, in which case the normal conflict protocol takes over instead of a reload. (Part of GH #337.)

- **Conflict-copy detection now matches the real formats sync tools generate.** A page whose name merely contains `.sync-conflict-` (say `Foo.sync-conflict-notes`) is no longer silently hidden from the page list as a false-positive Syncthing conflict copy; Syncthing detection now requires the generated `.sync-conflict-YYYYMMDD-HHMMSS-DEVICEID` shape. Seafile conflict copies (`name (SFConflict … ).md`) are now recognized and surfaced in Settings → Backups & recovery instead of appearing as duplicate pages that could hijack page identity via `title::`.

- **The first cross-page subtree move after managed-storage activation no longer stalls forever in projection recovery.** Clean managed storage now reconstructs each accepted CRDT tail on its immutable activation baseline, rather than trying to import a baseline-dependent update into an empty document. The durable move therefore reaches SQLite and Markdown exactly once and remains recoverable after an immediate stop.

- **An external edit no longer becomes unrecoverable merely because an unrelated page was created after the last managed save.** Managed storage retains the latest accepted page projection when its local journal collapses, and validates that page's exact dependencies and current semantic rendering without treating an unrelated catalog advance as a change to the page itself.

- **Managed storage no longer reports a successful authority switch before the graph is usable.** Activation proves the candidate's complete page inventory and deterministic representative pages before its one native publication, then the frontend retires caches leased to the old generation as a reaction to that terminal receipt. The startup recovery button invokes the emergency Direct Files selector immediately—without a native confirmation dialog that can be delayed behind a stuck managed open—and stale managed workers remain unable to publish after that choice.

- **A failed or killed managed-storage recovery can no longer trap Tine's whole window, including unrelated Direct Files graphs.** One native supervisor now owns each graph transition, stale managed workers cannot publish after a newer graph selection, and the recovery screen's emergency return selects and opens the current Markdown tree without waiting for managed recovery. The frontend no longer invents a terminal `native.unavailable` failure from elapsed time. A healthy Settings return remains stricter: it drains managed storage and confirms its projection, while a failed drain offers the explicit emergency escape instead of silently force-stopping authority.

- **Experimental managed storage now preserves baseline `id::` block identity through editing, crash replay, and disposable-SQLite reconstruction.** Exact-frontier SQLite supplies bounded baseline UUID candidates while current CRDT documents remain semantic authority; committed-tail claims are combined with that baseline, and a missing or corrupt projection uses only a rebuild-scoped snapshot rather than restoring a resident Patricia or handwritten identity index. Ambiguous baseline UUID claims remain unresolved.

- Android managed-storage activation now uses the ordinary app-private
  `mkdirat`/`openat`/`renameat` boundary throughout reconstructible projection
  receipt initialization, rather than re-entering capability preflights after
  opening the receipt root. This fixes physical devices that allow normal
  private storage access but reject those Linux-oriented preflights with
  `Permission denied (os error 13)`.

- **Android managed-storage setup no longer requires hostile-replacement directory primitives inside Tine's private receipt store.** The app-private, single-writer tree is created and opened through Android's ordinary verified file API, including its root, while shared or externally writable namespaces retain strict no-follow capability opens. If an older or interrupted candidate left a receipt tree before managed authority was promoted, retry preserves one diagnostic copy and rebuilds that disposable state from the still-authoritative Markdown graph. A setup failure also keeps its exact inner operation when storage rediscovery runs, so a device-specific error can no longer be replaced by a generic retry message.

- **Enabling experimental managed storage no longer requires Android app-private storage to support Linux hostile-path or filesystem-wide primitives.** Tine uses ordinary app-private opens and validates the resulting file and directory handles, while permission or capability refusals from filesystem-wide flushes fall back to flushing each exact bootstrap tree. The same audit removed mandatory directory-fsync assumptions from graph-local shared-provider setup and publication while preserving file flushes, type and size checks, and strict durability for private authority. Ordinary graph and app-private access is sufficient; stronger platform-specific operations can no longer turn it into a misleading `Permission denied` setup failure.

- **Experimental managed-storage startup failures now say what safety condition actually stopped the open.** Durable refusals carry a stable contract scenario separately from their bounded reason/stage code all the way through the native API and Settings diagnostics; temporary I/O failures remain retryable instead of being mislabeled as corrupt data. The source guard requires every public refusal class and every durable blocked reason to stay mapped to the documented vocabulary.

- **Managed-storage activation failures now retain the exact activation and source-capture stage in logs and the visible diagnostic.** A platform filesystem error can no longer collapse to an unactionable raw `Permission denied`; Android device reports identify the operation that needs a compatibility repair.

- **A corrupt experimental managed-storage reconciliation cache no longer makes the graph permanently unopenable.** Tine preserves the exact disposable SQLite baseline files as diagnostics, rebuilds a fresh baseline, resumes safely if either the preservation or replacement was interrupted by a crash, and leaves authoritative oplog history and graph bytes unchanged. Unsupported filesystem entries are still refused without following them.

- **A paste can no longer delete text you typed while it was still in flight.** Pasting into an empty block on a page under experimental managed storage decided *before* its background work whether that block was empty enough to be replaced. If you kept typing while the paste ran, that decision was already stale and the block — with everything you had just typed in it — was removed. The decision is now made from the live block at the moment of insertion, on both storage paths. The same paste also re-checks the page's size limit against the page it is actually about to change, so an insertion the page has since outgrown is refused instead of stranded (GH #322).

- **Experimental managed storage now stops accepting large edits as soon as its writer starts failing.** If the background writer failed repeatedly, Tine kept reporting that the graph was writable — the failure notice is only sent once, and nothing else was sent afterwards — so pastes, drops and captures were accepted onto pages nothing could save, and were lost on reload. A writer failure now withdraws that permission immediately, and only a fresh confirmation from storage itself restores it (GH #324).

- **Pasting a large table into a Sheet under experimental managed storage no longer changes the page before the size is checked.** Sheet paste had its own clipboard path that skipped the size check entirely, so a big CSV or TSV filled in the cells first and the refusal only arrived at save time, leaving an edit that could not be written. Sheet paste now goes through the same prepare-then-apply route as the other Sheet commands: the cells are built off to the side, storage validates the whole resulting page, and the Sheet you are looking at changes only if that succeeds (GH #320).

- **Dropping files while you are switching a graph to experimental managed storage no longer inserts them behind the switch.** A drop decided which storage path to use the instant it started, then read the files — and enabling managed storage takes long enough (it asks you to confirm) that the drop could finish afterwards and insert under the old decision, skipping every size check the new storage requires. Both the drop and the clipboard paste now re-prove the storage route, alongside the graph and the target block, immediately before they change anything (GH #325).

- **Large pastes and captures under experimental managed storage are now measured against the whole page, not just the new text.** The size check that is supposed to refuse an insertion *before* the page changes only weighed the incoming text, so adding a little to an almost-full page was accepted and then could not be saved. It also let through text that landed exactly on the limit, which the writer counts as over. Both are fixed, and the estimate is deliberately conservative in the safe direction (GH #323).

- **Sheet structure commands now stay atomic when experimental managed storage must validate them first.** Row and column changes, rectangular clear/cut/paste/fill/move, edge growth, and field renaming are prepared as one detached page candidate. Direct Files still applies them synchronously; managed storage now refuses stale, oversized, unavailable, or overlapping commands before the live page, undo history, selection, or dirty state changes.

- **Experimental managed-storage cross-page move recovery now resumes the exact durable move after an immediate process loss.** The actor reconstructs only an episode-authenticated immutable local manifest, completes accepted SQLite/projection/provider work exactly once, and transfers a real external-edit conflict to the existing exact feed without overwriting the external bytes or reporting deleted affected pages as successful.

- **A managed-storage writer that has entered a terminal failure can no longer report a clean shutdown.** Tine keeps the graph protected and reports the unsaved state instead of letting close imply that durability was proven.

- **Parseable Markdown and Org that cannot be reproduced byte-for-byte can now be opened safely under experimental managed storage.** Tine preserves the original bytes and exposes the page read-only rather than rejecting activation or rewriting syntax it does not own.

- **Repeated moves under experimental managed storage keep the same live-resolution semantics as the editor.** The durable transaction follows the accepted current position instead of replaying an obsolete positional assumption.

- **Direct Files now rechecks page-creation authority at the final publication boundary.** A page or portable-equivalent path created externally after the initial check is detected before Tine publishes, closing the remaining race documented with GH #321 without overwriting external bytes.

- **Multiline paste inside `$$ … $$` display math stays in the same block**, matching Enter inside the same construct instead of splitting the expression into outline blocks (GH #278).

- **Task-marker clicks, full-screen images, and native text selection now target only what they should.** Clicking a task label uses Logseq's open-state toggle without removing `DONE`; generic `custom.css` image rules no longer constrain the lightbox; and selecting page text excludes Add block and reference-section interface labels (GH #259, GH #319, GH #328).

- **Large graphs finish their useful startup work sooner.** Optional home-page and related scans no longer delay opening the graph and are guarded against a late result replacing newer state (GH #266).

- **Experimental managed storage admits very large individual pages without false memory failures or thousands of tiny recovery resumptions.** A 20,000-block page is covered by the bounded import and recovery path (GH #311).

- **Moving blocks across structural boundaries now matches Logseq on Android and desktop.** Up and Down cross child-list edges correctly instead of getting stuck or landing at the wrong hierarchy level (GH #312).

- **Renaming a page onto an existing page now offers a complete Logseq-compatible merge.** Content, links, aliases, open panes, and storage transactions move together instead of leaving the collision unresolved (GH #327).

- **Property autocomplete can be completed entirely from the keyboard.** Suggestions open, filter, select, and accept consistently without requiring a pointer click (GH #306).

- **Dragging into a deeply nested target zone now makes the block a child of that target**, matching Logseq rather than flattening it beside the target (GH #326).

- **Middle-click opens a background tab in the pane that was already active.** Clicking a link rendered in another pane no longer steals pane ownership before opening the tab (GH #87).

- **Windows update checks now use the native trust store and ask separately before installing.** A successful check no longer turns immediately into an install, and certificate environments accepted by Windows no longer fail solely because the bundled TLS roots differ (GH #241).

- **Editable emoji use native color faces on healthy platforms again**, while the WebKitGTK COLRv1 crash-prone path remains avoided (GH #293).

- **Bundled Inter exposes its OpenType stylistic sets and character variants to `custom.css` again** (GH #298).

- **Concurrent block embeds from the same source page all hydrate.** One embed finishing no longer causes its sibling to miss the source group and remain empty (GH #315).

- **A fresh second device can join an experimental managed-sync graph, including from Android shared storage, or leave it for Direct Files before it has a local binding.** Provider bookkeeping files no longer obscure the canonical shared descriptor; Android no longer applies a desktop Unix owner-ID rule that its shared-storage layer does not promise; and local filesystem failures are no longer mislabeled as sync data that is still arriving. The two-device release journey proves setup, join, edits in both directions, convergence, restart, and the escape path, while the signed Android candidate compiles the platform-specific storage path.

## [0.6.93] - 2026-08-12

### Added

- **The built-in Guide is now a real manual rather than a feature tour.** Thirteen new pages cover the journeys people actually arrive with — bringing an existing Logseq graph in, where things are, capturing and planning a day, finding and revisiting, researching a document, keeping context visible, structuring repeated information, extending Tine, and what platforms exist — alongside precise reference pages for journals/tasks/scheduling, pages/links/references/search, files/external edits/backups, troubleshooting and recovery, and platforms and mobile. The index is grouped into Start, Workflows, Feature reference and Feature showcase, and every page is a read-only page in your own graph that you can copy into it. Every claim was reread against the shipped UI at the end, which is where several long-standing wrong labels and one round-trip overclaim were found and corrected.
- **Sheet table columns can now be resized and reset from their header edges.** Widths persist on the table's real block or tag/schema page by field identity, so they survive reloads and column reordering without moving to another field; wide columns scroll horizontally instead of crushing their text (GH #316).
- **Journal Settings now includes the `E, dd.MM.yyyy`, `EEE, dd.MM.yyyy`, and `EEEE, dd.MM.yyyy` title formats** already supported by Tine's date engine (GH #317).
- **Opening a graph now tells you what Tine is doing, and offers a way out when it cannot finish.** A progress card names the current phase and elapsed time once startup takes longer than a moment. If the open genuinely cannot complete, it becomes a recovery dialog with Retry lookup, Open another graph, Copy details, and — for a graph enrolled in experimental managed storage — Return this graph to Direct Files. It states plainly that no managed-storage data has been discarded. Previously a startup that stalled showed nothing and offered nothing.

### Changed

- **The retired v1 managed-storage prototype has been removed.** v1 was a pre-release format that never shipped enabled; its recovery paths, activation fence, lifecycle API and model path were already inert. Leftover v1 bytes in a graph directory are now simply ignored and can no longer cause a Direct Files open to be refused. Direct files, the default, is unaffected.

### Fixed

- **Direct Files can create a page or journal immediately after opening a graph.** A cold parsed-page cache was treated as evidence that the requested name already existed, so ordinary creation could be refused until background warming happened to finish. Creation now joins one bounded, generation-coherent identity build and proceeds only from its published evidence; malformed owners, generation drift, aliases, links, symlinks, and an external creator of the same file still fail closed without overwriting bytes (GH #318).
- **Experimental managed storage now refuses oversized bulk insertions before changing the page.** Multiline and structured paste, file drop, template expansion and quick capture are planned against the exact active runtime's page limits before anything is inserted; a stale, unavailable, or mismatched storage binding fails closed instead of allowing a partial edit that the native writer cannot save. Pasting a large CSV or structural selection directly into a Sheet's cells is not admitted this way yet (GH #320).
- **Heading commands and bullet dragging now act on the active block selection even when the pointer is on another block.** Multi-block heading changes and drags are atomic, undo together, preserve subtree order, and keep cross-page moves destination-first on disk (GH #240).
- **Indenting, outdenting and moving a multi-block selection no longer floods the undo history or the store.** Indent and outdent now apply as one shared-store command instead of one per block, and a run of Up/Down moves collapses into a single undo unit that closes on an idle pause, a three-second maximum, a change of selection, any other edit, or a reload — so one Undo reverses the move you just made rather than one block of it. A feed-spanning selection that includes a read-only day is still refused without dirtying either page.
- **Pasting a large selection that carries preserved block IDs is no longer quadratic.** Each pasted candidate used to scan the whole loaded document for an ID collision; 200+ candidates now share one pass, and the cost of the incoming check stops growing with the size of the page you paste into.
- **A managed-storage graph whose cold start failed can no longer trap you in it.** Malformed retained scratch left over from an interrupted run refused the open permanently instead of being recovered; the exact cold-start slot is now recovered, the recovered runtime is proven to accept saves again, and an escape back to Direct Files stays available and actionable throughout. Managed storage remains experimental and off by default.
- **Creating a page in Direct Files no longer stalls and then refuses the save on a large graph** (part of GH #249, GH #266 and GH #267). The creation path ran the managed-storage shadow-import capture twice, retaining and parsing every graph file before it could answer whether one filename was safe. On affected graphs that ended in `precheck.limit`, stranded the new edit, and made graph transitions or close wait behind repeated failed flushes. Creation now checks one non-retaining streaming census—without applying the retained-shadow cumulative-byte ceiling—against the already parsed, generation-current Direct Files index and passes that single proof to the no-replace publisher. Creation still refuses an existing target, portable case/NFC aliases of that target (including ancestor directories), semantic owners, hard links, symlinks, and an external creator of the same file without overwriting their bytes; existing exact-target saves retain their prior path-local traversal behavior. A conflicting *different* path created by another process inside the final publication window is still not detected, which is long-standing behaviour rather than new here (GH #321).

## [0.6.92] - 2026-08-11

### Added

- **Ctrl+O opens the page under the caret**, and Ctrl+Shift+O opens it in the sidebar — matching Logseq, so you can navigate `[[links]]` and `#tags` without the mouse (GH #274).
- **A link to a page that doesn't exist yet is now dimmed**, with a dotted underline, so you can see before clicking that it will open a blank page. The link still works and still creates the page. `#tags` are deliberately left alone, since a tag with no page file is perfectly normal. Logseq does not make this distinction; it was added after a graph whose links all pointed at names no page had, with nothing on screen to say so.

### Changed

- **Documenting a change that shipped undocumented in 0.6.90:** a page's name comes from its `title::` property when it has one, and only otherwise from its filename — which is what Logseq does (`title::` → filename → first block). Before 0.6.90 Tine used the filename and ignored `title::`. If a graph was built against the old behaviour, files carrying a `title::` that differs from their filename are now reachable under the *title*, and `[[filename]]` links to them will open blank pages. The new dimming above makes those visible; either drop the `title::` or link to its value.
- **Experimental Tine-managed storage moved a great deal this cycle** — journal
  format and rollover, enrollment-integrity migration, task and block queries
  served from the sparse index, crash-recovery and save/query latency ceilings.
  None of it changes anything for Direct files, which remains the default and
  what this release is really about. Managed storage is still marked testing
  only, still off unless you turn it on, and GH #292 (setup failing on some
  graphs) is still open.
- **Managed storage imports roughly twice as fast, and read about eight times
  fewer bytes.** Bringing a graph into managed storage was re-reading, re-hashing
  and re-decoding the *entire* batch of pending objects in order to fetch a
  single one — once per document, and again once per coordinator tick. On a real
  1,000-page graph that meant gigabytes of redundant work: importing 300 pages
  read 3.59 GB to move about 1.3 MB of notes. Objects are now fetched
  individually by the content digest the caller already holds, and the
  per-tick check reads only the batch manifest, which already records everything
  it was asking for. Measured on a real graph: 100/200/300/400/600 pages now take
  5.6/14.5/26.0/42.2/84.9 s, down from 10.8/29.1/50.2/80.0/157.0 s. No safety
  guarantee changes: objects remain content-addressed and are still verified
  individually when read.

### Fixed

- **Background page loads and conflict actions can no longer cross editor instances.** Every editable page now receives a core-issued identity when it is installed, and replacements use an exact two-phase handoff. A late sidebar, query, journal-feed, PDF-notes, watcher, save, or “Use disk version” response is refused if the graph or editor changed while it was in flight, so it cannot replace unsaved work, inherit another editor's conflict authority, or update the replacement's save baseline. “Use disk version” remains a read-only action in every outcome. (GH #254)
- **Android Back now stays under Tine's safety owner from startup through close.** Before the app interface is ready, Back no longer falls through to browser history or a raw activity exit. At the route root, Tine verifies every managed graph can stop before requesting activity exit: a zero-progress refusal leaves the graph editable and retries the complete close, while a partial or interrupted native check keeps the graph protected and retries only that native check. Only a verified safe result may request the final activity exit.
- **Managed-storage page and journal deletes now preserve the exact accepted file in typed trash before they accept the tombstone.** A failed trash write, a changed projection, or a concurrently accepted update leaves both the file and the open draft in place; successful deletes keep the source bytes under `logseq/.tine-trash/pages` or `journals`.
- **Your typing is now written to disk while you're still typing.** Tine waited for a pause before saving, and every keystroke restarted the wait — so during a long fluent passage nothing reached the file at all. Measured: twelve seconds of continuous typing, at a pace slower than most people type, produced no write. A save now happens at least every three seconds while you keep going. Found by the 2026-08-09 Direct Files data-safety audit.
- **"Use disk version" now reloads the file you were actually editing.** When two files share one page name — a duplicate day, or same-titled pages in different folders — Tine pins the page to its own file so saves go back to the right place. The conflict banner didn't honour that pin: it looked the name up instead and loaded the *other* file over your tab, discarding your unsaved work along the way. Found by the same audit.
- **Deleting a page with unsaved edits now warns that they are not recoverable.** The prompt said the file moves to `.tine-trash`, which is true — but the trash gets the *file*, so anything you typed since the last save (and everything on a page with an unresolved conflict, which by definition was never written) went with it and was not in the trash. The prompt now says so while you can still cancel.
- **Closing no longer offers to throw away a save that is still running.** If writing your changes took more than four seconds — a slow or network drive is enough — Tine reported it in the same words it uses for a save that can never succeed, and offered to close and lose the work. It now says it is still saving, waits, and only asks once the save has genuinely failed or stalled. Found by the 2026-08-09 Direct Files data-safety audit.
- **A conflict banner now goes away by itself once the file is back to what you loaded.** Some editors and sync clients briefly remove a file while replacing it; Tine treated the gap as a conflict and then had no way to un-conflict a page, so it stayed stuck behind a banner whose two buttons both destroy something. Tine now re-checks: if the file is back and matches what your editor started from, the banner clears and your edit saves normally. A file that comes back genuinely changed still raises the conflict. Found by the 2026-08-09 Direct Files data-safety audit.
- **The All Pages sidebar list renders faster on a large graph.** Every visible row was re-scanning the entire page list to work out whether its name needed disambiguating — about 21 ms at 5,000 pages and 39 ms at 20,000, repeated on every render. The same information is now worked out once per list. Names are labelled exactly as before. Found by the 2026-08-09 Direct Files performance audit.
- Deleting a page no longer freezes the app while it works. On a large graph the delete could block for the better part of a second (longer on very large graphs) because it ran on the same thread that dispatches every other command.
- Text typed while a synced file change was being loaded is no longer silently discarded. Tine decided it was safe to reload the page *before* fetching it, and never re-checked — so anything typed during the fetch was replaced by the disk version, along with its undo history.
- Fixed a state where Tine would insist it had unsaved changes forever — blocking every graph switch and offering to discard your work on every window close — for edits that were in fact already written to disk.
- **Edits are now saved when the app is backgrounded**, not only when a window is closed cleanly. On Android and iOS the system can reclaim a backgrounded app without warning, so anything typed since the last pause could be lost; desktop had narrower versions of the same hole (GH #255).
- **Editing one block no longer rewrites blocks you never touched.** On a real-shaped 1,045-file graph, editing a block and undoing it failed to restore 96 of 983 files: an unbulleted `## Heading` gained a `- ` prefix, and in the worst case the file's indentation was pushed *into* the note text and the block gained a nesting level. Found by the 2026-08-09 Direct Files data-safety audit; the same measurement now reports zero damaged files.
- **Typing no longer makes the next click slow.** Every save threw away Tine's index of which pages exist, and the only way to rebuild it was to re-read and re-parse the whole graph. So the first navigation or `[[` autocomplete after each typing pause stalled for about a quarter of a second on a 5,000-file graph, and longer on bigger ones. Found by the 2026-08-09 Direct Files performance audit.
- **Each save costs less on a big graph, and a pause in typing no longer ships the whole graph's link list across.** Two things ran on every save: a scan that rebuilt a normalized key for *every* filename in each directory along the path (4.87 ms per save with 4,000 pages in one folder, against 0.70 ms with the same pages spread over subfolders — unbounded growth in the one directory that only ever grows, inside the lock that guards the write), and a refresh of the full referenced-page-name set (15–23 ms and ~5,000 names at 5,225 files, parsed on the UI thread) that fired about 700 ms after every lull even though typing inside a block almost never changes which pages are linked. The scan now folds each path component once — which also fixes it being ~1.8× *slower* than before for any graph whose names carry diacritics — and the name set is only shipped when its digest actually changed. Found by the 2026-08-09 Direct Files performance audit.
- **A file changed outside Tine is noticed promptly again when you have more than one graph open.** If watching one graph's folder failed while another succeeded, the watcher could sit blocked on the healthy graph instead of retrying the failed one, so external edits to the failed graph went unseen for as long as the other stayed quiet. The wait is now bounded whenever any root is still unwatched.
- Linked and Unlinked References no longer collapse themselves while you scroll or expand a group on a large graph; the section now keeps the state you put it in (GH #272).
- **Unlinked References now finds mentions inside code blocks, inline code, math and other literal text**, as Logseq does — previously a page name written inside a fenced block, `$$…$$`, raw HTML, an example block or a hiccup vector was invisible to the panel (GH #270). Mentions inside `[[…]]` or after `#` still don't count, including inside code where there is no parsed link to recognise. The scan also got considerably faster: on a real 1,045-file graph an unlinked-reference lookup went from about 285 ms to 36 ms, despite now searching more of each file.
- Jumping to a block from the Quick Switcher (or any "go to block" action) now expands its collapsed parents, so the block is actually scrolled to and highlighted instead of the jump silently doing nothing (GH #258).
- Pressing Enter inside a multi-line `$$ … $$` math environment now inserts a new line and keeps the block together, instead of splitting it and breaking the environment (GH #278).
- **Undo can no longer silently overwrite a file that changed while you were away.** Tine keeps about eighty pages in memory and drops the oldest ones as you browse past that, deliberately keeping their undo history. But the kept history described the copy that was dropped: re-opening the page read the file fresh, and pressing undo then restored the *old* content and saved it — against the new file's revision, which the save guard accepts, because that baseline genuinely matched what was on disk. Nothing looked like a conflict. Undo entries now name the exact loaded copy they were recorded against; when that copy is gone, the entry is discarded and Tine says so instead of replaying it. Found during review of GH #254 (GH #305).
- **Tine no longer dies at launch when its data directory cannot be written.** On a machine where `~/.local/share` is owned by root — or `XDG_DATA_HOME` otherwise points somewhere unwritable — the app printed a Rust backtrace and quit, because Tauri creates the WebView's data directory during its own startup and panics on the error. Tine now checks that directory before anything resolves paths against it, moves the whole launch to the first writable fallback (`~/.tine-data`, then the runtime directory, then a temp directory), and says so in a sticky notice naming where it went. If nothing is writable it prints one actionable line instead of a backtrace (GH #303).
- **Images and other embedded media stored in a subfolder of `assets/` now display.** Every native read path applied the top-level-only rule that belongs to asset *creation*, so a file under, say, `assets/screenshots/` stayed blank even though the link was correct. Nested paths are now read, while absolute paths, `..` traversal and symlink escapes are still refused, and newly imported assets still land directly in `assets/` (GH #300).
- **A page changed by another program no longer becomes permanently unsaveable.** Most editors and sync clients (Syncthing, Dropbox) write a file by creating a new one and renaming it into place. Tine treated the result as a different file and refused every subsequent save with an internal message it then retried forever — even when the new content was byte-for-byte what Tine already had, and even when it was a genuine change you could have resolved. Tine now compares the content: identical content just saves, and a real difference raises the normal conflict banner. "Keep mine" is now bound to the exact disk version shown by that banner (including a deletion), so it cannot overwrite a newer unseen sync or editor change; a newer change is shown as a new conflict instead. (GH #254)

## [0.6.91] - 2026-08-07

### Added

- **Hierarchical Ctrl/Cmd+A and symmetric Shift+Up block selection.** In the
  editor, Ctrl/Cmd+A still selects the block's text first; a further press
  selects the block's subtree, then each ancestor's subtree, then the whole
  visible outline, where it stays. Shift+ArrowUp extended onto a parent no
  longer leaves the parent's later children behind: a selection that includes
  an ancestor of its anchor covers that ancestor's whole visible subtree,
  mirroring Shift+ArrowDown.
- **Block-boundary keyboard navigation and forward merge.** At the exact end
  of a block, Delete now merges the next visible block's text and children in
  (mirroring Backspace's merge into the previous block at offset 0), and
  ArrowRight moves into the start of the next block; ArrowLeft at the very
  start moves into the end of the previous block. Annotation and calc blocks
  are never merged in either direction, and a single undo restores both
  blocks after a forward merge.
- **Drag-reorder for sidebar lists.** Right-sidebar open items and
  left-sidebar favorites can be reordered by dragging the row (right sidebar:
  the header area). Sub-threshold presses stay ordinary clicks and the click
  that ends a drag is swallowed, so navigation, middle-click, context menus,
  close buttons and scrolling are unaffected. Order persists through the
  existing owners (right-sidebar session state; favorites in the graph's
  `config.edn`).
- **Configurable graph home page.** The Graph settings tab can now pick an
  existing page as the graph's home page; it opens in-place in the primary
  tab whenever that graph is opened. A deleted or renamed page is skipped
  silently at startup and surfaced in Settings with a Clear option. The
  setting is stored per graph via the existing app-settings owner.
- **"System" appearance option.** The Appearance settings now offer Light /
  System / Dark. System follows the OS/WebView `prefers-color-scheme` signal,
  applying it immediately and tracking live changes while the app runs; manual
  Light/Dark selections ignore system changes as before. Existing saved
  Light/Dark preferences are untouched.
- **"Open in new tab" in the block context menu.** Right-clicking a block now
  offers "Open in new tab", mirroring the existing page context-menu item and
  block-bullet middle-click. Works on both editable and read-only blocks.
- **One-click copy on calculator results.** Hovering a successful ```calc
  result shows a copy button that copies the displayed value to the clipboard
  via Tine's existing clipboard facade. Error and blank result lines do not
  offer the button. The button is available in both the rendered calculator
  and the live editor's result column; clicking it does not mutate the block
  or create an empty row.
- **`/That day` slash command.** Inserts a `[[date]]` reference to the
  containing journal page's date (not today's clock date), using the
  configured journal title format. On a non-journal page it does nothing and
  shows a toast.

### Fixed

- **Linked References, search, quick switch, queries and most of the rest of the
  app now work while Tine-managed storage is active.** Every page showed
  "Couldn't load references because the backend request failed", and the same
  refusal silently disabled search, quick switch, `{{query}}`, aliases,
  templates, page icons, block references, asset browsing and more: only page
  loading, saving and the journal feed had been given a managed path, and
  everything else was refused for not holding the older storage mode's
  authority. Reading and writing are now separate permissions, so whole-graph
  *reads* are answered from the managed graph's own files while writes stay with
  managed storage. Actions that change many pages at once — renaming, deleting
  and merging pages, and resolving sync conflicts — are still unavailable under
  managed storage and now say so plainly instead of reporting a failed request.
- **Settings changes save again while Tine-managed storage is active.** Every
  toggle in Settings was dead: favourites, task workflow, file format for new
  pages, journal title format, first day of the week, showing brackets, logical
  outdenting, Enter behaviour in document mode, time tracking and the default
  journal template all appeared to work and were forgotten on the next launch.
  Settings live in the graph's own `logseq/config.edn`, which managed storage
  does not own, so writing them never needed the permission that was being
  asked for. One exception remains: changing the journal title format no longer
  renames existing journal files under managed storage.
- **Cleaning up orphaned assets works again while Tine-managed storage is
  active.** Moving an unused image to the recoverable trash, and emptying that
  trash, were both refused — not because either touches your pages, but because
  the trash folder was covered by the same permission as page text. Deleting a
  page, journal or conflict copy is still unavailable.
- **Error messages from the references panels no longer hide what went wrong.**
  Both panels replaced every backend message with a generic "the backend request
  failed", including messages that explained the cause exactly. They now show
  what the backend actually reported.
- **Fewer false "changed on disk" warnings while editing a managed graph.** The
  background sync loop announced a change after every completed pass, including
  passes that committed nothing. Arriving while a page had unsaved edits, that
  contentless signal could be read as a conflict — which then blocked the very
  save that would have resolved it. Only a pass that actually committed
  something now reports a change.
- **A managed graph that was closed cleanly now reopens even if its internal
  cache database was deleted or damaged.** That cache is rebuildable from the
  graph's own history, and a graph closed by a crash already rebuilt it — but a
  graph closed *properly* refused to open at all, and the error offered a retry
  that could never succeed. Clearing a cache directory, a backup that skipped
  the file, or on-disk corruption could therefore make a graph permanently
  unopenable. Both cases now rebuild. A cache that is present and current still
  opens directly, so ordinary startup is unchanged.

- **"Keep mine" now works.** When Tine found that a page had changed on disk
  behind your back, it offered you two ways out — keep your edits, or take the
  disk version. Keeping your edits could never succeed for any page opened from
  a file: it failed every time with an internal message about a "captured exact
  owner", leaving discarding your own work as the only exit that did anything.
  It now writes your version, including after a genuine external change, which
  is the whole situation the prompt exists for.
- **Errors that are not conflicts no longer pretend to be.** Any unrecognised
  save failure was reported as a conflict, which put up that same two-button
  prompt — and neither button could resolve, say, a filename collision or an
  internal storage failure. It also replaced the real error text, so in the one
  case where Tine had safely set your unsaved bytes aside under a recovery file,
  the message telling you where they were is what got thrown away. Unrecognised
  failures now report what actually happened.
- **A "keep mine" during a cross-page move can no longer lose the moved block.**
  While a block moved between pages is being written to its destination, Tine
  holds back the source page so the block is never briefly in neither place.
  Resolving a conflict used to walk straight through that hold; it now waits and
  is applied the moment the destination is safely written.
- **The "couldn't save" message no longer promises a retry it wasn't making.**
  After three failed attempts Tine said it would retry and then scheduled
  nothing. The page was still saved on your next edit — which is what it now
  says.
- **External edits reach Tine-managed storage again.** Every reconcile of a
  change made outside Tine was refused with an internal mismatch and retried to
  the limit, so edits made by another program to a managed graph never came in.
  Two internal descriptions of the same unchanged bytes disagreed about a
  detail neither of them needed to agree on.
- **A refused save in Tine-managed storage now tells you.** A managed save that
  could not proceed retried quietly forever without ever surfacing; you could
  close the app believing the page had been written. It now reports the refusal
  and what resolves it.
- **Windows: a managed page rename no longer overwrites a file that appears
  underneath it.** The rename was documented and implemented as
  never-replace everywhere except Windows, where it would overwrite a file that
  arrived in the moment between the check and the rename.
- **A sync client working in the background no longer fails your save.** Before
  writing, Tine looks over the graph twice and requires the two looks to agree.
  Any file changing anywhere in the graph in between makes them disagree — which
  on a Syncthing, Dropbox or OneDrive folder is simply what a normal minute looks
  like — and a single disagreement failed the save outright. Disagreeing means
  something moved while Tine was looking, not that anything is wrong, so it now
  simply looks again.
- **A save that cannot succeed says so once, instead of trying twice more
  first.** When a save failed for a reason no retry could change, Tine retried it
  anyway, twice, each time redoing the whole (potentially slow) pre-save check
  before finally showing the error. That multiplier is a large part of why
  #267 reported "about a minute, then a red toast". Genuinely temporary failures
  still retry.
- **A page whose file was replaced behind Tine's back is no longer stranded.**
  Some tools replace a file wholesale even when its contents don't change —
  OneDrive filling in a file it had only been holding a placeholder for, a sync
  client landing the same bytes, a plain copy over the top. Tine checks both that
  the contents are what you started from *and* that it is the same file it read,
  so these left a page it refused to save: "existing page identity changed since
  load". Worse, the conflict prompt that followed had no working way out —
  "Keep mine" hit the same check and failed, and the only button that did
  anything threw your edit away. When the contents on disk are still exactly what
  you started from, Tine now accepts the replacement quietly. A file whose
  contents really did change is still a genuine conflict and still asks you.
- **One symlink no longer makes your whole graph read-only.** A symbolic link
  anywhere Tine looks — at the top of the graph, in `pages/`, in a folder of your
  own — made *every* save fail, including saves of completely unrelated pages.
  Tine never followed symlinks anyway; the pre-save check was the only place that
  treated finding one as fatal rather than as something to step over. It now
  steps over it. (Importing a graph into managed storage still stops, because
  quietly leaving a file out of an import is worse than refusing it.)
- **Errors that a conflict prompt can't fix no longer pretend to be conflicts.**
  Several unrelated save failures — two files whose names collide on
  case-insensitive filesystems, two paths pointing at the same physical file,
  another page already holding the title — all surfaced as "this page changed on
  disk", offering you a choice between two options that could not resolve any of
  them. Whichever you picked, the page was then marked as conflicted and silently
  stopped saving. Each now reports what actually happened.
- **Saving a page no longer re-reads and re-analyses your whole graph
  (GH #267).** Before writing, Tine checks that no other file in the graph is
  about to collide with the one you are saving. Whenever it had lost track of
  what was on disk — which, on Windows or a graph on a network drive, was
  essentially all the time — that check re-analysed every single document you
  own, on every save. On a large graph that is the difference between a save you
  don't notice and a save that takes long enough to give up and show an error.
  Losing track means Tine doesn't know what changed, not that everything did, so
  it now re-reads only the documents whose contents actually differ from what it
  last saw, and reuses what it already knew about the rest. Measured on a
  1,000-page graph: the documents examined per save dropped from all of them to
  three. Nothing about the safety check itself was relaxed.
- **Edits made outside Tine to pages that are not in `journals/` or `pages/`
  now show up while Tine is open (GH #268).** If you keep pages at the top level
  of your graph or in your own folders, Tine listed them correctly when it
  opened the graph, but then never noticed another editor or a sync client
  changing them — the page you were looking at simply stayed stale until you
  reopened the graph. Tine watched the whole graph folder all along; the part
  that decides which of those changes to act on had been left looking only at
  `journals/` and `pages/`. It now uses the same rule the rest of Tine uses to
  decide what counts as a page, so external edits, creations and deletions
  anywhere in your graph arrive the same way they already did under `pages/`.
  Folders Tine deliberately ignores (`assets/`, hidden folders, `logseq/bak/`)
  stay ignored, so dropping in an image still costs nothing.
- **Graphs on a network share no longer re-examine the whole graph on every
  save.** When Tine cannot use the operating system's file-change notifications
  — typically a graph on a network drive — it checks the folder every few
  seconds instead. Each of those checks was throwing away everything Tine knew
  about the graph's files, so the very next save had to walk and read the entire
  graph again before it could write. Saving got slower the bigger your graph
  was, permanently. The periodic check now records what it actually found, so an
  ordinary save no longer pays for it. If a check cannot read part of the graph,
  Tine still starts over from scratch rather than trusting an incomplete
  picture.
- **A folder Tine cannot watch is no longer a silent failure.** If the operating
  system refuses to install the folder watch — too many watches, a permission
  problem, an unavailable network share — Tine kept retrying quietly while every
  outside change went unnoticed. It now tells you once per distinct problem, and
  keeps retrying.
- **App now starts on macOS 12 with an older Safari/WebKit (GH #256).** A JS
  regex lookbehind shipped in the eagerly loaded bundle; pre-16.4 WebKit can't
  parse it and the app died with "SyntaxError: invalid group specifier name"
  and a white screen. The regex was rewritten lookbehind-free (byte-identical
  behavior) and a source guard test now rejects any lookbehind in `src/`.
- **Ctrl+F now scrolls to the exact occurrence, not just its block (GH #253).**
  In a block taller than the viewport, in-page find previously only centered
  the block, leaving off-screen matches invisible; the reveal now centers the
  active occurrence inside the pane (falling back to block-centering while the
  block is being edited).
- **Update failures are no longer silent (GH #241).** When the desktop
  self-update fails (signature, download, or install), the error is now written
  to the debug log and shown in a toast instead of indistinguishably opening
  the releases page; the releases page still opens as the safe fallback. The
  underlying Windows update failure reported in #241 is not yet diagnosed —
  the now-visible error message is exactly what a Windows repro needs.

- **Reopening a lived-in graph after a crash no longer rebuilds it.** Opening a
  managed graph that had been edited over many sessions could stall for over a
  minute after an unclean shutdown while it rebuilt its search/index database
  from scratch — and the delay grew faster than the graph did. It turned out the
  database had nothing wrong with it: it was already exactly up to date, but its
  identity included a note of where the previous run happened to keep some
  in-memory data, and reopening a graph moves that. Tine compared the two, saw a
  difference that meant nothing, and concluded the database was corrupt. That
  bookkeeping detail is no longer part of what identifies a graph's state, so an
  up-to-date database is now recognised and simply opened. Measured on a
  1,046-file graph: 72 s to 2 s, with the database step itself down to a few
  milliseconds and no longer growing with the size of the graph at all.
- **A page you are editing is no longer falsely reported as “changed on disk.”**
  Editing a block and immediately moving it could raise the “changed on disk
  (edited elsewhere or synced in)” banner with no external editor or sync
  involved — and because a page with an open conflict refuses to save, the
  banner's own warning that your unsaved changes weren't written became true
  only because the banner appeared. Tine now requires proof that the page
  actually diverged — its stored revision no longer matches the one the editor
  holds — before declaring a conflict, instead of treating any change
  notification arriving during an unsaved edit as one. A save already in flight
  is left to its own base-revision guard. Genuine external edits, and a file
  deleted out from under an unsaved edit, still raise the banner exactly as
  before.
- **Journal carry-over buttons now switch correctly at midnight.** The buttons
  under a journal title were chosen once at mount from a bare wall-clock
  comparison, so after the calendar rolled over, yesterday's journal kept
  today's pull-in buttons ("Carry from previous day", "Carry last N days")
  instead of switching to "Carry unfinished tasks → today". The choice now
  follows a reactive day tick (DST-safe, re-synced on focus/wake), so an
  already-open app swaps the button sets the moment the day changes.
- **Delete/Backspace over text selected in a rendered (not-editing) block now
  deletes that text.** Selecting a block's text with the mouse and pressing
  Delete or Backspace did nothing — the keypress reached no editor, the
  highlight stayed, and nothing changed (OG deletes it, since its rendered
  view is the editor). The key now maps the rendered selection back to source
  and deletes it through the normal store path (one undo step), then opens the
  block in the editor at the deletion point. Conservative no-ops remain for
  cross-block selections, selections wholly inside atomic constructs (links,
  chips), annotation/calc blocks, and read-only pages.
- **Managed Markdown saves now retain their authenticated projection predecessor
  across drain, compaction, and unsafe reopen.** The next save and delayed
  filesystem callback re-prove the exact completed-path receipt instead of
  regenerating its historical base through the canonical serializer, so
  empty-bullet and non-leading-heading layouts no longer strand the graph in a
  global “updating” state. Exact live bytes, path, page, frontier, claim,
  endpoint, and receipt bindings remain required; divergent external edits and
  Org layout differences still fail closed.

### Changed

- **Rebuilding a managed graph's internal cache is much faster, and now scales
  with the graph instead of against it.** On a 1,045-file graph the rebuild went
  from about 15 seconds to about 2.6 seconds, and the cost is now roughly
  proportional to graph size rather than growing faster than it — so the saving
  gets larger, not smaller, as a graph grows. This is the recovery a graph
  reaches after corruption or an internal format change, so it is rare, but when
  it happens it is the whole wait before the app is usable.
- **Managed graphs rebuild their internal cache once on first launch after this
  update.** A field that was recorded but never used has been removed from the
  cache's page-alias table, which changes its internal format. Nothing in your
  graph changes; the rebuild is the faster one described above, and it happens
  only once.

- **Managed-storage save refusals now report a bounded internal reason code.**
  This keeps graph content and filesystem details private while distinguishing
  preparation, commit, queue, decode, and authority failures that previously
  collapsed into one generic semantic-transaction message. Crash-reopen
  coverage now also exercises accepted undrained history both with and without
  the disposable resume accelerator.

## [0.6.90] - 2026-08-04

### Fixed

- **Post-activation managed-storage reads and writes no longer freeze the app
  while the required first reconciliation finishes.** Ordinary page, journal,
  query, editor, status, transition, tick, and shutdown commands run actor waits
  on the blocking pool and revalidate their exact graph generation before work,
  so queued commands cannot gain authority over a replacement graph.
- **Restarting after interrupted managed-storage activation no longer leaves the
  desktop window hidden behind synchronous native setup.** The themed window now
  paints before the unchanged fail-closed recovery path runs, while ordered
  recovery phases and periodic wait diagnostics make legitimate long recovery
  observable without admitting unvalidated state.
- **Sparse-v2 now detects sampled interior corruption in its disposable SQLite
  projection during reopen.** Versioned, bounded fingerprints cover up to 1 MiB
  across the interior of each database and WAL file in addition to their edges;
  a mismatch preserves forensic evidence and rebuilds from oplog authority.
- **Sparse-v2 activation now uses lsdoc as the single Markdown and Org outline
  authority.** Parser-owned source spans and topology replace Tine's duplicate
  structural scanners, so Logseq-compatible headings, multiline blocks, mixed
  indentation, and other unusual but parseable layouts import without changing
  their meaning. Admission remains fail-closed when a layout cannot be
  represented safely.
- **Reverse-delivered experimental shared-provider histories now schedule inbound
  batches by causal dependency instead of repeatedly scanning the pending
  queue.** Each ready manifest is registered once, already-active parents are
  satisfied immediately, and accepting a parent wakes only its deterministically
  indexed children while blocked work remains visible to status and Safe
  shutdown.
- **Experimental shared-provider sync no longer loses oversized or overlapping
  delivery callbacks or preempts an already-observed local file edit.** Rejected
  callbacks retain a bounded rescan before `Safe`, observations arriving during
  an active cursor force a subsequent scan, and watcher-captured bytes take
  priority over remote ingestion. Safe reopen also republishes a completely
  missing provider namespace, and exact deletion of an accepted manifest repairs
  from authenticated local archive bytes.
- **Managed-storage handoff reconciliation no longer monopolizes page reads or
  sync setup on a large graph.** The mandatory post-publication full scan now
  retains one exact cursor and compares a bounded path/time slice per actor
  turn. It remains pending for shutdown safety, but ordinary application and
  enrollment work runs between slices; the former 750 ms arrival-order delay is
  gone.
- **Eligible Markdown and Org files outside configured page roots stay
  discoverable and exact-path load/save never exposes a blank writable substitute**
  (GH #246). Lowercase `.markdown` files and external add/delete updates follow
  the same graph-wide text scope without overwriting the original bytes.
- **Page titles now map injectively to reversible, Windows-safe filenames**
  (GH #249). Existing graph filenames remain readable as stored, while unsafe
  create/rename/rescue identities and collisions are refused without overwriting
  another page's bytes.
- **A missing remembered graph no longer prevents Tine from starting** (GH #250).
  Startup reaches the visible graph chooser instead of panicking during native
  setup, without creating or changing the missing path.
- **Configured default journal templates materialize once across local midnight**
  (GH #260). Timer, focus, and visibility refreshes use one graph/day guard, so
  a new day is initialized without duplicate template blocks or stale-graph writes.

### Changed

- **Experimental sparse-v2 storage can explicitly enroll two honest devices
  through a shared filesystem provider.** A Safe, idle initiator publishes
  immutable archive objects and manifests before one descriptor; a second
  device joins only the exact shared lineage and projection base. Both roles
  reconcile exact paths or retained incremental cursors through the one actor,
  without whole-provider archive caps or historical-manifest replay. Durable
  pending-publication markers resume accepted local and external-import batches
  after a crash, poll mode observes provider delivery independently of graph
  polling, and `SharePrepared` resumes before descriptor publication. Exact
  byte-identical generated conflict copies are retired with no-follow proof;
  differing or ambiguous evidence remains visible and blocks without graph
  writes. The Settings actions remain explicit and experimental.
- **Experimental sparse-v2 storage now has an explicit per-graph application
  boundary.** Opt-in retires and drains the legacy graph authority before
  publishing the durable binding, then routes bounded queries, editor intents,
  whole-root external-file observations, recovery status, and clean shutdown
  through one actor. Startup never enables it implicitly or falls back to a
  legacy writer after opt-in.
- **The disconnected experimental v2 oplog engine now uses one leased,
  authenticated run-local scratch store.** Exact causal clocks, compact
  store-backed batch status/waits, shallow document checkpoints with
  content-addressed chunks, and paged conflict evidence replace archive-history
  scans and unbounded hot maps. Scratch performs no durability sync and cannot
  delete or rewrite authoritative archive bytes. This engine remains disconnected
  from graph startup, migration, and user-visible writes.

### Added

- **Experimental managed sync can make an existing Syncthing/Dropbox graph
  operation-backed without moving it.** Tine stores immutable per-session Loro
  updates in `.tine-sync/`, keeps Markdown/Org as an editable projection for Logseq
  and other tools, imports external file edits conservatively, and automatically
  removes only conflict copies proven to be generated projections. Activation adds
  durable Logseq-compatible block IDs after a complete local safety snapshot;
  ordinary backup restore is operation-first and crash-resumable. This first version
  manages page and journal text; assets, PDF sidecars, and configuration remain
  ordinary provider-synchronized files. (Experimental, opt-in.)
- **Sparse-oplog crash takeover can recover to a clean handoff.** A restarted
  experimental runtime that takes over an `Unsafe` predecessor now performs an
  authenticated full external-file reconciliation before admitting automatic imports
  or publishing `Safe`, preserving unimported projection bytes.

## [0.6.5] - 2026-07-22

### Added

- **AppImage builds now carry update information** (GH #222), so
  `appimageupdatetool` (and AppImageUpdate) can update Tine in place. Each
  release also publishes the matching `.zsync` file. Delta updates work from
  one release that has this metadata to the next, so the first usable update
  is the one after this release.

### Fixed

- **Large graphs no longer do reference and rename work on the UI thread**
  (GH #233, #235, #236). Page-title blur now commits the same conflict-safe
  rename as Enter, repeated commits are suppressed, and reference lookups use a
  reconstructible in-memory candidate index with exact verification and a safe
  full-scan fallback. Linked References use Logseq-compatible disclosure
  defaults; Unlinked References precompute in the background while remaining
  collapsed.
- **Opening Backups no longer hashes every saved snapshot** (GH #234). The list
  reads cheap manifest metadata in a blocking worker, while restoring still
  verifies the selected snapshot before changing graph files. The panel now
  exposes loading and retryable error states.
- **File-backed block rows now keep stable runtime identity** (GH #232) across cold loads, cache rebuilds, references, merges, and publish snapshots without adding synthetic `id::` properties.
- **IME composition now commits finalized block text once** (GH #237), avoiding
  intermediate graph writes and duplicate trailing-input commits.
- **Template date expressions now understand natural language** (GH #226), so
  `<% next monday %>`, `in 5 days`, and similar English expressions expand to
  journal links using the graph's configured journal-title format. Unknown
  placeholders remain intact.
- **Reference-only page names now contribute namespace descendants** (GH #229),
  so the namespace sidebar, `{{namespace}}`, and a page's Hierarchy section show
  linked child paths even when no child file exists. All Pages remains file-only.
- **Android 9 can load Tine's native library** (GH #192). The earlier fix
  covered the backup path but missed a second `renameat2` call in the trash
  path, so v0.6.4 could still fail before launch. Both paths now use the
  API-compatible syscall entry point, and release CI checks the final APK for
  this class of loader regression.
- **Ctrl+F no longer reselects the query after every typed character**
  (GH #224). The field still selects its contents when Ctrl+F is invoked again,
  but ordinary debounced search updates leave the caret and selection alone.
- **Task slash commands replace the block's task marker** (GH #225), rather
  than appending literal text such as `DONE` after an existing `TODO`. The
  shared marker operation preserves priority and block properties.

## [0.6.4] - 2026-07-21

### Added

- **Drag table columns into the order you want** (GH #217): grab a property
  column's header in a table view and drop it where it belongs. The order is
  stored with the sheet, so it survives a restart. Computed formula columns
  stay pinned at the end.
- **Cut & paste keeps block identity, and copy & paste is block-exact**, like
  Logseq: cutting blocks (Ctrl/Cmd+X or the context menu) and pasting them
  back now preserves their `id::`, so `((...))` block references and embeds
  pointing at them keep working. Pasting your own copied blocks inside Tine
  is now a true block-level paste — exact text, hidden properties like
  `collapsed::`, and the full subtree survive — while plain-text pastes into
  other apps are unchanged. Copy-paste never duplicates block ids, nothing
  about block identity is written to the OS clipboard, and pasting can never
  create two blocks with the same id.
- **Full calculator language in ` ```calc ` blocks**, like Logseq: hex/octal/
  binary numbers in and out (`:hex`, `:oct`, `:bin`, `:decimal`), scientific
  and mixed-number literals (`3 1/2`), inverse trig and factorial, output
  format directives (`:format fix/sci/normal/fractions/improper`), exact
  decimal arithmetic (`0.1 + 0.2 = 0.3`), and Logseq's error-to-`last`
  behavior. Tine's `floor`/`ceil`/`round` keep working as an extension.
- **Org image links render as images**, like Logseq: in Org pages, a page
  reference pointing at a local image asset (e.g. `[[../assets/pic.png]]`)
  now shows the image instead of a page link.
- **Direct Hiccup and raw media render**, like Logseq: a Hiccup form typed
  directly in a block (e.g. `[:span.highlight "text"]`) now renders as real
  (sanitized) HTML instead of literal source, and raw HTML `<audio controls>`
  / `<video controls>` play natively. Scripts, iframes, event handlers, and
  autoplay remain stripped; base64 `data:` images keep working, matching
  Logseq's sanitizer exactly.
- **Admonition icons and custom-block styling**, like Logseq: NOTE, TIP,
  IMPORTANT, CAUTION, WARNING, and PINNED admonitions now show a per-type
  icon, and other `#+BEGIN_X` blocks (like VERSE) keep a wrapper with their
  name as a CSS class so themes can style them.
- **Table v2**, like Logseq: a table in a block with
  `logseq.table.version:: 2` renders Logseq's grid presentation with compact
  mode and header transforms, and the `logseq.table.*` configuration
  properties no longer show as visible text.
- **YouTube timestamps**, like Logseq: `{{youtube-timestamp}}` stamps are now
  clickable and seek the embedded YouTube video, and a new "Embed Youtube
  timestamp" slash command inserts the current playback time. Works offline
  too — without a player the stamp stays a plain label.
- **`<` advanced commands**, like Logseq: typing `<` at the start of a line
  opens the advanced-section menu (Quote, Src, Query, Note, Tip, Warning,
  Example, Verse, Center, Export variants, Comment…); picking one inserts the
  paired `#+BEGIN_…/#+END_…` section with the caret ready to type — and on
  Markdown pages, Src inserts a ``` code fence, exactly as Logseq does.

### Fixed

- **On phones, a PDF can always be closed again.** The reader took over the
  screen with a toolbar that pushed its own Close button off the edge, and the
  Android back gesture ignored it — leaving no way out. The reader now fills
  the screen deliberately, Close sits at the front of the toolbar, the
  secondary tools move into the "⋯" menu when space is tight, and both the
  back gesture and Escape close the reader (any open find bar, settings or
  outline panel closes first).
- **Splitting a pane from the journals feed no longer opens a random other
  day's bullet.** Because a second journals pane isn't allowed, the new pane
  was filled with the last page you had visited in that tab — reusing its
  zoom and its pinned state, which is why an unrelated day's bullet could
  appear zoomed and pinned. It now opens the day page of the bullet you had
  selected, plainly.
- Editors re-measure their height when a pane split changes their width, so a
  multiline block clicked in a freshly created pane is no longer clipped.
- **Typing at the end of a block that ends with a `SCHEDULED:`/`DEADLINE:`
  line no longer breaks the date.** Clicking at the visual end of such a block
  puts the caret after the planning line, and the text you typed there used to
  turn the deadline into ordinary text. The date now keeps working as long as
  the timestamp starts its line — matching Logseq, which accepts the same
  shape — and your text stays exactly where you typed it; nothing rewrites the
  block. Re-picking a date from the calendar also keeps that trailing text
  instead of deleting it.
- A page containing a malformed HTML fragment (for example `- <div </div><`)
  no longer breaks the parser or disappears from search — it loads and stays
  searchable (GH #221, via the lsdoc 0.5.4 update).
- The `/Today` command now inserts the date in the journal date format your
  graph is configured with (`:journal/page-title-format`) instead of always
  `MMM do, yyyy`, so the link points at the actual journal page (GH #220).
- PDF annotation files written by Tine now match Logseq's exact field shape
  (text highlights omit the empty `:image` key; area highlights write
  Logseq's `"[:span]"` text sentinel), so a graph annotated in Tine looks
  byte-familiar to Logseq and vice versa. Deleting an area highlight now
  also moves its cropped image to the graph's recoverable trash (Logseq
  deletes it outright; Tine previously left it orphaned) — only after the
  annotation save fully commits, and never when another highlight still
  references the image.
- **Automatic headings**, like Logseq: a new "Auto" option (context menu and
  `/Heading (Auto)`) sizes the heading by the block's nesting depth and updates
  live on indent/outdent; explicit H1–H6 still win, and switching between the
  two cleans up the other representation in both Markdown and Org.
- **Paste parity with Logseq**: Ctrl/Cmd+Shift+V now pastes the literal
  clipboard text for every payload (not just multiline) — rich HTML and URLs
  included, with no formatting applied; formatted paste keeps HTML images
  (`![alt](src)`, org equivalent, unsafe `data:` URLs declined safely); and
  pasting a bare YouTube/Loom/Vimeo/Bilibili link inserts a playable
  `{{video}}` embed.
- **Numbered lists work like Logseq's**: typing `1. ` in an empty block turns
  it into a numbered-list block; Enter continues the numbering into the new
  sibling and Enter on an empty item stops the list; Backspace at the start
  removes just the numbering; and blocks dragged or pasted into a numbered
  list pick up the numbering automatically (already-numbered blocks keep
  theirs).
- **Document-mode Enter**, like Logseq: with Document mode on, plain Enter now
  inserts a line break and Shift+Enter creates a new block (the reverse of
  outline mode), with a config switch
  (`:shortcut/doc-mode-enter-for-new-block?`) to keep the outline mapping.
- **Logical outdenting**, like Logseq: a new Editor setting; when on, Shift+Tab
  moves a block out one level and leaves its following siblings where they are
  (Roam-style) instead of nesting them under it. Both settings live in the
  graph's `config.edn`, so they travel with the graph.
- **Undo/redo modes and context restore**, like Logseq: a new palette command
  "Toggle undo/redo mode" switches between the default Global history and
  Page-only history (undo/redo affects only the current page's latest change).
  Undo/redo now also restores where you were — the route/pane, right-sidebar
  state, and the editing cursor position — instead of just the text.
- **Property autocomplete**, like Logseq: typing `::` at the start of a line
  (or a typed key ending in `::`) opens a picker of the property names already
  used in your graph; picking one inserts the canonical `key:: ` and
  immediately offers that property's known values. `::` inside ordinary prose,
  references, or code fences never triggers it.
- The Copy/export modal gained Logseq's **maximum-depth control** (`Level ≤`
  all/1..9): descendants deeper than the selected level are omitted from the
  exported text, in both Rendered and Source modes.
- **OPML and HTML export**, like Logseq: the Copy/export modal now offers
  Text/OPML/HTML for a block selection, and the **page menu gained
  "Copy / export as…"** opening the same dialog for the whole page. Each format
  shows Logseq's option set (cleanup + max depth for OPML/HTML; the full set
  for Text); OPML/HTML always omit property lines.

### Changed

- **The back and forward buttons now stay on the top bar on phones.** The bar
  used to move them into the "…" menu at the same width as the calendar,
  journals, theme and right-sidebar buttons; navigation now keeps its place and
  only collapses on extremely narrow windows (GH #205).
- **Multiline plain-text paste now matches Logseq**: pasted text only becomes
  multiple blocks when it looks like an outline (`-`/`+`/`*`/`#` lines, org
  stars) or contains blank-line-separated paragraphs; ordinary prose —
  addresses, log excerpts, indented text — stays in one block, replacing the
  selection literally. (Previously every multiline paste was split into
  blocks.)
- Parser updated to **lsdoc v0.5.4**: correctness, panic, and performance
  fixes from the GH #209 audit (split-title math chains, latex-env tails,
  raw-HTML scanning, 32-bit cookie/timestamp bounds, refs-indexing parity).

### Fixed

- **Property keys now create backlinks**, like Logseq: a page or block with
  `author:: something` shows up in the `author` page's Linked References even
  when the value contains no `[[reference]]`. Built-in/hidden properties and
  the `:property-pages/excludelist` are exempt, and
  `:property-pages/enabled? false` turns it off — matching Logseq's rules.
- **Exported HTML sites now run `#+BEGIN_QUERY` blocks** the same way they
  already run `{{query}}` — showing the authored title and results, restricted
  to public pages; when matches on non-public pages were filtered out, the
  query notes how many were omitted instead of silently under-reporting.
- **Custom macros with rich output now render it**, like Logseq: a `:macros`
  entry whose body is a Hiccup form (e.g. `[:span {:class "x"} "text"]`) shows
  the styled result instead of the literal bracket source — on the page, in
  linked references, and in reference previews. Output goes through the same
  HTML sanitizer as pasted raw HTML; Hiccup typed directly in a note (outside a
  macro) still renders literally.
- **`#+BEGIN_QUERY` advanced query blocks now render** their authored title and
  a bounded result table — on the page, in Linked References, and in reference
  previews — instead of showing the raw `#+BEGIN_QUERY … #+END_QUERY` source,
  like Logseq. The common page-property Datalog form
  (`[?p :block/properties ?props]` + `[(get ?props :key)]`) is understood;
  malformed or unsupported queries show a clear "Unsupported BEGIN_QUERY"
  notice rather than a guessed partial result.
- **YouTube (and Vimeo) embeds now play** instead of failing with the player's
  "error 153". A `{{youtube …}}`/`{{video …}}` embed — and a pasted raw
  `<iframe>` pointing at a video host — now sends the app origin as its referrer
  (`referrerpolicy="strict-origin-when-cross-origin"`) and the standard media
  `allow` permissions, matching Logseq; YouTube rejects an embed that arrives
  with no referrer. Raw `<iframe>`s to any other host keep `no-referrer`, so an
  arbitrary embed still can't see where it was opened from.
- A bare remote media URL now **renders inline**, like Logseq: a plain
  `https://…/photo.jpg` (or `.png`/`.gif`/`.webp`/…) shows the image, and a bare
  `.mp4`/`.webm`/`.mp3`/… URL shows a video/audio player, instead of a raw link.
  Labeled links (`[text](…)`) and non-media links are unchanged.
- `[[`, `#`, and `((` autocomplete now match what you type **literally**, like
  Logseq. Previously the in-progress text was run through the Ctrl+K search query
  language, so typing a bare `OR`, a leading `-`, a quote, or a `/…/` was read as
  a boolean/negation/regex operator and made valid pages or blocks silently
  disappear (the "works at 1 char, vanishes at 2, returns at 3" effect). Ctrl+K
  keeps its full query language (GH #186).
- Made equal-ranked page autocomplete results **deterministic**: ties now break
  on a stable key (file path / canonical name) instead of filesystem/enumeration
  order, so the same query on the same graph always returns the same set and
  order (GH #186).
- On Windows, clicking an external `http(s)`/`mailto` link now opens your default
  browser/mail client instead of a File Explorer window. The opener no longer
  hands the URL to `explorer.exe` (which treats it as a shell item); it uses the
  system URL handler, the same path already used on mobile (GH #215).
- The top bar no longer collapses its calendar/journals/theme/right-sidebar and
  history actions into the "…" overflow menu while there is plenty of room for
  them; the collapse threshold now reflects the actual space the buttons need
  (GH #205 follow-up).
- The top bar "…" overflow menu now closes when you click anywhere outside it
  (GH #205 follow-up).
- Editing a cell in a field table (`/table`) no longer reorders the columns.
  Updating a block property now keeps the property on its original line instead
  of moving it to the end, so the edited column stays put and the saved file
  keeps a stable property order (GH #216).

## [0.6.3] - 2026-07-20

### Fixed

- Ctrl+K search now tells you when more matches exist beyond its bounded result
  window and prompts you to narrow the query, instead of presenting a truncated
  list as if it were complete (GH #209).
- Page aliases are now scoped to the physical file that declares them, so an
  exact alias search cannot return a same-named sibling file (GH #209).
- One page containing unsupported search-index syntax can no longer make its
  whole cache worker shard disappear silently; other pages remain searchable and
  the skipped page is reported as an indexing failure (GH #209).
- The mobile/narrow top bar no longer pushes action buttons off-screen: the
  workspace switcher now lives in the left-sidebar header (with a compact one-tap
  fallback in the toolbar when the sidebar is closed), and lower-priority toolbar
  actions collapse into a "…" overflow menu when the bar is narrow — driven by the
  toolbar's real width (zoom/DPI-aware), so narrow desktop windows adapt too
  (GH #205).
- Page-property backlinks (e.g. `tags:: blah`) now render their linkified value in
  Linked References through the same renderer used in-page, instead of showing raw
  `key:: value` markdown (GH #212).
- Recursive and deeply nested block/page embeds and queries now stop with an
  "Embed depth is too deep" notice (OG's depth-5 guard) instead of expanding
  forever; a page can no longer embed itself (GH #206).
- Pressing Enter while typing page-header properties no longer shows a validation
  error or jams later saves for that page; the transient trailing newline remains
  in the editor while the persisted header stays canonical (GH #210).

## [0.6.2] - 2026-07-19

### Added

- Named workspaces can save and switch the complete window context in place,
  persist per graph across restarts, and leave graph files untouched (GH #104).
- Show brackets around page references can now be toggled in Appearance settings
  or with `mod+c mod+b`, with the OG-compatible value saved to the graph's
  `logseq/config.edn`.

### Changed

- Linked/Unlinked/query reference groups prune their per-group collapse state
  only when the result set actually changes, instead of re-walking the entire
  reference subtree on every structural edit anywhere inside it. Collapse
  behavior is unchanged; large reference sections do less bookkeeping work while
  you edit (GH #185).

### Fixed

- Property names now fold to lowercase with spaces and underscores shown and
  matched as `-`, matching Logseq while preserving the file's original bytes.
- `#+BEGIN_QUOTE`/`#+BEGIN_EXAMPLE` (and other org container) blocks whose body contains a `- ` list were split into separate blocks — corrupting the block structure on save and leaking the raw delimiters in rendering; they now stay one block.
- Pages whose page-header properties came from an older version (e.g. a page that
  is only `title::`/`tags::` metadata) no longer get stuck with a repeating
  "Couldn't save … — will retry. (refusing to drop an existing page preamble
  while authoring page-header properties)" error. The data-preservation firewall
  was misfiring on the legitimate save of such a page once its properties had been
  canonicalized to disk; the page now saves normally with no change to the file on
  disk. Restarting is no longer needed to clear the error (GH #198).
- The page-bottom "+ Add block" target now always adds a new writable block, even
  when the page already ends in an empty bullet. Previously it re-focused the
  existing trailing empty block, so if that block was indented you could never get
  a fresh unindented block below it and clicking appeared to do nothing. Stacking
  empty last blocks is now allowed (GH #158).
- Editing inside an existing `[[page]]` or `((block))` reference — for example
  inserting a word in front of the current text — and accepting a completion now
  rewrites the whole reference instead of leaving a stray `]]`/`))`, matching
  Logseq (GH #199).
- Linked References no longer show a redundant "1 mention" label and jump button
  on a block that mentions the page only once; the occurrence count and
  jump-to-occurrence controls now appear only when a block mentions the page more
  than once, matching Logseq (GH #200).
- Clicking a Markdown external link on Linux now opens the browser with a
  browser-appropriate environment instead of failing with a KIOExec file error;
  only bundle/loader environment variables are scrubbed, desktop/session state is
  preserved (GH #195).
- Android versions below 11 (API < 30) no longer crash on launch with an
  `UnsatisfiedLinkError` for `renameat2` (GH #192).
- Linked and Unlinked References now match Logseq: Unicode-canonical (NFC) page
  and alias identity, plain (unbracketed) property text counted as an unlinked
  mention, same-named pages from different folders merged into one reference
  group, and a real page title no longer shadowed by another page's alias
  (GH #137).
- Reference panels now show result truncation ("showing N of M") and a bounded
  error state instead of an empty panel when limits are exceeded (GH #137).
- Linked and Unlinked References now use the complete transitive, bidirectional
  alias component, including every owner of a duplicate alias (GH #137).
- Per-block reference labels now report the true mention total while keeping
  the occurrence jump-target list bounded (GH #137).
- Autocomplete and Ctrl+K search now rank all matching blocks globally before
  applying result caps, so a strong block match is no longer omitted because of
  where the block sits in the graph; inline and Ctrl+K pools match Logseq's
  sizes, and autocomplete ordering uses the same Unicode (NFC) identity as the
  rest of search (GH #186).
- Settings now scroll on narrow and mobile viewports, so lower settings are
  reachable instead of being clipped by the modal.
- The mobile sidebar drawer can now be closed by swiping it toward its edge, in
  addition to the existing back gesture/button and close button.

## [0.6.1] - 2026-07-18

### Fixed

- Mouse side buttons (back/forward, also called buttons 4/5) now navigate page
  history.
- Copy-pasting block text that contains square brackets no longer backslash-
  escapes them (`[ref]` stays `[ref]` instead of becoming `\[ref\]`).
- Deleting a block selection, and returning to a pane from pane-selection, now
  keep a block selected (and keyboard-navigable) instead of clearing it.

## [0.6.0] - 2026-07-17

### Added

- Begin an experimental Tine-native plugin platform: capability-limited WebAssembly
  guests, host-owned contribution points, explicit desktop/mobile declarations, and
  a public-registry safety model. This is not Logseq or Obsidian API compatibility.
- Add disabled-by-default local and signed-community installation, explicit
  capability review and enable/disable controls, registry revocations, immutable
  manifest/WASM/report digests, expandable safety findings, automatic-versus-manual
  publication labels, and desktop/mobile plugin catalogue layouts.
- Publish the first AI-primary examples (bullet threading, query-filter shortcuts,
  and a Logseq heading-shortcut behavioral port), a Rust guest SDK/template,
  deterministic package checker, and developer/security documentation.
- Add a credential-separated local registry auditor: rootless hostile builds,
  no-tools Codex source review, quarantine/manual approval, signed catalogue
  publishing, and symlink/path/digest fail-closed checks.
- Add per-version plugin uninstall controls that remove only app-local packages
  and clear plugin settings after the last installed version.
- Add plugin API 0.2 declarative settings: bounded host-rendered controls,
  device-local validated persistence, live settings-change events, reset behavior,
  nested plugin detail pages, and immutable behavioral-port provenance.
- Add a separate theme API 0.1 with inert token-only packages, strict literal-color
  validation, local and signed-catalogue installation, immutable provenance, and
  Appearance-owned selection that remains subordinate to graph `custom.css`.
- Add a machine-checkable port-gap report and a current popular-plugin compatibility
  matrix so AI-assisted ports must distinguish faithful subsets, reusable host API
  requests, core features, and inherently privileged integrations.
- Let host-rendered decoration plugins respond live to their declarative settings,
  and let command plugins declare ordinary remappable default shortcuts without
  receiving keyboard, DOM, or global-input authority.
- **Search can now stay on the current page or send a result to the sidebar.**
  Ctrl/Cmd-Shift-K searches only blocks owned by the focused routed page,
  including collapsed descendants, while Shift-Enter in Ctrl-K opens a page or
  block result in the right sidebar without navigating away.
- **Page titles now expose a discoverable, accessible actions menu.** The
  ellipsis opens the same file, navigation, copy, export, properties, rename,
  carry, and delete actions as title right-click; keyboard navigation, touch
  geometry, and focus restoration are built in. This is the bounded first page
  menu phase of GH #182.
- **Children-backed Sheet fields can now be renamed in place.** Right-click a
  column header or double-click its name to update the local schema and its
  dependent filter, grouping, aggregate, and formula configuration as one
  undoable, persistence-safe edit. Ambiguous or colliding renames are rejected.
  (GH #175)
- **Linked References can now be filtered without loading complete subtrees.**
  The panel combines bounded content search with page, tag, property, and task
  facets while preserving reference counts and lazy result expansion. (GH #173)

### Changed

- **Broad CI now runs once for a frozen release candidate instead of after each
  merge.** Pull requests retain a lightweight Linux validation path, while
  Windows, Android, performance, UI E2E, and Flatpak proofs remain manually
  dispatchable between releases. Release packaging fails closed unless all full
  CI jobs succeeded on the exact candidate commit.
- **F-Droid builds now meet the store's no-runtime-code-download policy.** They
  omit the network-backed community plugin and theme catalogue. The
  capability-limited plugin host, local plugin/theme package installation,
  already-installed plugins, and built-in themes remain available; other Tine
  distribution builds retain the signed community catalogue.

### Fixed

- **Explicitly selected pages and blocks now keep their exact physical file
  owner through follow-on actions.** Ctrl-K, page titles, block zoom, sidebar,
  tabs, Recent, friendly query results, menus, and session restore preserve the
  selected graph-relative path. Stale or ambiguous rename/delete targets fail
  closed instead of touching a same-name sibling, while older logical/pathless
  links, Favorites, and sessions remain compatible.
- **Signed plugin registry cache updates are now failure-atomic and revocations
  remain durable.** The verified index and signature share one native envelope,
  legacy split keys migrate through a guarded transaction, torn or unreadable
  cache state holds guest activation, and cached/live revocations clear the
  installed enable bit before any guest bytes or runtime can be used.
- **Delayed plugin results now stay with the graph and editor that invoked them.**
  Switching or refreshing a graph while a command or slash completion is pending
  drops the stale result, even when the new graph contains the same block UUID
  and text, without disabling the healthy plugin worker.
- **Plugin launch verification now works from a standalone Tine checkout.**
  Documentation launchers use the checkout's own Vite and bundled community
  plugins instead of depending on an untracked sibling development repository.
- **Cached signed plugin and theme revocations now take effect before startup
  activation.** A stalled catalogue refresh is abort-bounded, one broken plugin
  no longer blocks the rest, and a newer verified revocation immediately stops
  an affected active plugin without restoring older cached state afterward.
- **Pending PDF work now stays with the graph that owns it during graph changes.**
  In-place graph switches and safe close drain the old graph's PDF work first,
  stale callbacks cannot write into the new graph, and drain failures abort the
  transition with the old graph still open.
- **PDF area selection now follows Logseq's platform gesture and confirmation
  flow.** Shift-drag on Linux and Windows, or Command-drag on macOS, must exceed
  10 pixels in both dimensions and opens the color chooser before anything is
  written; dismissing the chooser leaves the graph unchanged.
- **The PDF reader now has persistent Light, Warm, and Dark themes plus document
  outlines.** Nested outline entries expand independently and navigate through
  both named and explicit PDF destinations, while theme preference remains
  application-local rather than entering graph or annotation files.
- **Search now treats canonically equivalent Unicode spellings as identical.**
  Composed and decomposed page names, aliases, and block text share membership,
  exact-page detection, ranking identity, and source-accurate highlights without
  adding accent folding or transliteration.
- **Markdown page-header properties are now directly editable and stay
  unbulleted on disk.** Clicking an existing header, or crossing into it with
  the arrow keys, uses the ordinary block editor; newly authored custom and
  Unicode properties reopen as canonical Logseq page metadata without changing
  body blocks or unsafe preambles. (GH #163)
- **Linked References and list-query results now keep deep matches concise and
  understandable.** Each hit shows its final ancestor context, while deeper
  descendant branches start folded in a view-local copy that never changes the
  source block's collapse state.
- **Mixed-case page links now open the existing canonical page.** Wiki links,
  tags, aliases, tabs, and sidebar navigation share the same case-insensitive
  page identity instead of opening a blank, non-editable case variant. (GH #179)
- **Bare `tags`, `alias`, and `aliases` property values now create Linked
  References.** Page and block properties use the same canonical reference
  evidence as wrapped page links and hashtags, including after an in-place edit.
  (GH #180)
- **Selection formatting no longer wraps selected outer spaces.** Bold, italic,
  strike, and highlight actions keep leading and trailing selected whitespace
  outside their Markdown or Org delimiters, whether invoked from the keyboard
  or toolbar. (GH #178)
- **Nested WebView scroll regions no longer overscroll the Tine window.** Scroll
  gestures stop at the viewport boundary while panes, sidebars, and drawers
  retain their own scrolling. (GH #177)
- **Every foreground page activation now updates graph-global Recent pages.**
  Opening or focusing a page through the main pane, split panes, sidebar, or
  history uses the same RECENT ordering instead of tracking only some routes.
  (GH #170)
- **Simple queries now match Logseq's membership and journal-date semantics.**
  Bare page references include inherited page membership, date bounds are
  inclusive and order-independent, and Search preserves the same result
  identities as List, Table, and Board for supported simple queries.
- **Line-leading inline code containing `::` remains visible code.** It is no
  longer misclassified as a property drawer, while actual properties and
  references outside the code span keep their existing behavior.
- **Escape and Android Back now close every visible popup before the surface
  beneath it.** Calendar Jump, selection formatting overflow, PDF Find and
  highlight actions, QueryBuilder menus, and formula value pickers all join the
  shared one-gesture/one-layer dismissal order without losing selections,
  drafts, or reader state. (post-GH #161 follow-up)
- **Tab close buttons work on Windows again.** The visible X keeps its native
  pointer action instead of handing the pointer to the parent tab-drag capture
  session, while ordinary tab activation and drag-to-reorder stay unchanged.
  (GH #174)
- **Table cell values now commit before Tab advances to the next cell.** Typing
  the next value no longer overtypes the cell that was just saved, and formula
  columns react to the preserved inputs as expected. (GH #176)

## [0.5.10] - 2026-07-16

### Added

- **At viewport widths below 640 px, sidebars now behave as modal drawers.**
  They overlay instead of squeezing the page, isolate background controls, and
  dismiss safely via the scrim, Escape, or Android Back while restoring focus.
  At 640 px and wider, including tablets, persistent sidebar and split-pane
  behavior is unchanged. (GH #161)

### Fixed

- **Split-pane Back and Forward stay with the pane you focused.** Clicking the
  global navigation toolbar no longer retargets history to the main pane before
  the action runs; pane-targeted Search and Journals controls preserve the same
  focused-router contract. (GH #170)
- **Existing PDF highlights now expose their reference workflow.** On desktop,
  text and area highlights offer **Copy ref** and **Linked references** from the
  same click or right-click menu; both actions safely ensure the annotation
  block before copying or opening it with its ordinary referrers visible.
  (GH #168)
- **Search tabs can now be opened before entering a search.** Empty virtual
  search tabs focus their own input and remain independent until a valid search
  is explicitly named and saved. (GH #172)

- **Future-dated journals no longer displace today from the Journals feed.** They
  remain intact and directly reachable through search, links, the calendar, and
  All pages. (GH #171)

- **Mobile disclosure controls stay separate from bullets without stealing text
  taps.** Foldable blocks keep a wide trailing touch target on narrow Android
  layouts, while leaf blocks no longer retain an invisible right-edge disclosure
  hit area. Nested outlines, headings, live embeds, and sidebar rows share the
  same touch-geometry regression. (GH #159)
- **Bare `/` now defaults to Page reference.** `/` then Enter, Tab, or pointer
  selection inserts `[[]]`, leaves the caret inside it, and continues directly
  into page completion without changing typed slash-command ranking. (GH #155)
- **Page and tag completion now use OG's adaptive default.** Exact pages remain
  exact; strict-prefix candidates lead deterministically with Create immediately
  after the leading match, while fuzzy-only matches leave Create first. Advanced
  Settings also offer explicit existing-first and typed-first policies. Rapidly
  accepting a visible result now replaces the complete current trigger, and a
  slower older lookup cannot overwrite results for newer input.
- **Mod-L now inserts a format-aware external link.** Markdown and Org handle
  empty text, selected labels, and selected parser-recognized links/references
  through the same command, toolbar, and simple slash-Link boundary.
- **Native form fields now retain Tab and Shift+Tab focus traversal, including
  their blur commits, while outline and Sheet-cell editors keep their
  application-owned indentation, autocomplete, and cell-navigation behavior.**
  (GH #157)
- **The page-bottom Add block target now opens one focused, writable editor in
  the originating pane.** It reuses only a rendered empty structural leaf;
  collapsed and opaque Sheet storage tails create at the normal page or zoom
  boundary instead of selecting an unmounted descendant. (GH #158)
- **Bare hashtag autocomplete stays open for Unicode IME input.** CJK, Kana,
  Hangul, Thai, accented, emoji, and namespaced tag prefixes now use the same
  hard-stop contract as the parser instead of JavaScript's ASCII-only word
  class, while punctuation and embedded-hash boundaries still close the picker.
  (GH #167)
- **Static publication is now a closed capability boundary.** Ambiguous
  public/private source identities fail closed, generated anchors are escaped
  separately for HTML attributes and URL fragments, ordinary links and media
  macros share a safe-scheme policy, and the site CSP no longer permits inline
  script handlers.
- **PDF resources, highlight navigation, and Find have the right lifetimes.**
  Changing assets tears down the old viewer before mounting the new identity,
  including delayed state writes and late pdf.js loads; references into the
  already-open asset keep it mounted and scroll to the exact highlight rather
  than only its page, while a targetless direct reopen preserves the current
  reading location, with both Markdown and Org annotation-page metadata.
  Find retains a bounded text LRU, caps page text and occurrences, and drops
  cancelled work. (GH #169)
- **Graph-open background work and result construction have hard ceilings.** A
  replaced graph binding cancels warm-cache and backup work between files,
  process-wide permits prevent I/O amplification, failed `.partial-*` backups
  are removed, and queries, references, facets, block resolution, publishing,
  and query export enforce row/byte limits while constructing—not after cloning
  a complete result. Reference occurrence evidence is capped while scanning,
  all live bounded result families retain warm caches across unrelated edits
  (including pages with unchanged aliases), semantic alias transitions still
  invalidate them, and overflow metadata is never retained across an unknowable
  negative transition. Persisted simple and advanced query sources fail closed
  at shared byte and nesting ceilings before parser recursion or cache-key
  construction, including static publication's now-bounded query memo.
  Unlinked-reference edges follow Logseq's ASCII boundary rule.
- **Clipboard image paste validates dimensions before decoding RGBA.** Pixel,
  raw-buffer, PNG, frontend IPC, and native base64 limits now form one bounded
  ingress path, avoiding several simultaneous unbounded image copies.
- **PDF export now bounds image bytes before crossing the native/WebView
  boundary.** Each image has a 12 MiB ceiling and one export shares a 32 MiB
  source-byte budget; missing, remote, oversized, and over-budget images become
  inert omission markers instead of being read, base64-expanded, copied through
  IPC, and materialized in the print DOM without a limit.
- **Long high-zoom PDF sessions have a real memory ceiling.** Canvas admission
  now uses aggregate backing-store pixels (with a lower mobile budget) instead
  of retaining up to 24 maximum-size pages, evicts before allocating, and zeroes
  each canvas before removal so WebKit releases its bitmap promptly.
- **Help improve Tine now fails closed when a parser reproduction cannot be
  irreversibly anonymized.** The reversible fallback was removed, non-ASCII
  content and custom Org identifiers are always scrubbed, only fixed public
  grammar tokens may survive, and the UI no longer makes an absolute sharing
  guarantee.
- **PDF export documents no longer inherit Tine's native privileges.** Math and
  code highlighting are rendered from bundled libraries before printing; the
  resulting document is script-free, carries a restrictive content-security
  policy, and runs in a sandbox without script permission instead of loading
  executable code from a CDN inside the app origin.
- **Nested query, reference, and block-resolution results no longer amplify
  overlapping subtrees quadratically or omit valid nested occurrences.** Query
  shaping now transcribes Logseq's actual rule—suppress a match only when its
  immediate parent also matched—while reference panels retain every independently
  countable occurrence. All native result rows stay shallow; hover previews are
  bounded by nodes and bytes before transport, and all query macros in one
  Copy/Export session are hydrated natively under one shared root/node/byte
  budget without transferring their complete source pages to the WebView.
- **The release performance gate now rejects noisy measurements instead of
  changing its verdict on retry.** Candidate, v0.4.7, and the previous release
  run in three order-rotated rounds; decisions use the median round result, keep
  every sample as evidence, and fail reliability when an individual metric's
  cross-round spread exceeds its declared limit.
- **Backup restore stays inside the selected graph under symlink and directory
  races.** Recovery areas and live-file publication are now bound to opened
  directory capabilities, use create-without-replace semantics, and refuse a
  replaced ancestor instead of following it outside the graph or approved
  assets root.
- **Android photo capture and picking are memory-bounded.** Camera and picker
  results are checked for byte and pixel limits, streamed through a native cache
  token, and then streamed into the graph without whole-file or base64 copies
  across the Kotlin/WebView/Rust bridge.
- **Static publishing now treats the public page set as a hard privacy
  boundary.** Queries, page/block embeds, and namespace macros cannot expand
  private content; each export is assembled in a guarded staging tree and then
  swapped as one unit through bound directory capabilities, so formerly public
  pages disappear and concurrent staging, recovery, or `publish/` symlink and
  junction swaps cannot redirect generated writes outside the graph. The
  previous output remains in Tine's recoverable conflict trash.
- **Voice memos have one bounded, reachable recorder.** Desktop recording is
  process-owned, cancels when its editor disappears, rejects concurrent starts,
  and stops at 30 minutes or 32 MiB; Android applies the same duration/size
  ceilings and streams the native temp directly into the graph instead of
  multiplying a valid recording through Kotlin, JavaScript, and Rust base64
  buffers. Failed native setup also releases its recorder and temp file.
- **Android long-press text selection keeps the native selection UI.** Tine no
  longer intercepts textual `contextmenu` gestures with desktop menus, including
  page links, block references, reference panels, namespaces, embeds, and query
  results; the bullet remains the explicit mobile block-action target.
  (GH #162)
- **Fresh block references use their durable identity immediately.** Copy block
  ref now gives a new target one UUID shared by counts, referrer panels, routes,
  and the sidebar before reload, with Markdown and Org persistence. (GH #154)
- **Inline block-reference text follows every landed source transaction.** Loaded
  targets update immediately through their reactive editor node; visible UUIDs
  whose source was never loaded are batch-refreshed after external edits and
  become missing after deletion, without graph-wide work on each keystroke.
  Block embeds, previews, referrer panels, and count badges share the revision
  invalidation contract. (GH #166)
- **Page-property settings preserve the literal page-header structure.** New
  properties follow Logseq's prepend behavior, updates stay in place, and the
  real UI-to-disk round trip preserves CRLF, blank separators, and all unrelated
  lines. The guarded native writer rejects even a forced save if an existing
  header property has been reclassified as outline content. (GH #163)
- **Large Search result sets remain inside persistent and inline query panes.**
  The full workspace/grid/item chain can shrink around long unbroken content,
  including the Filters/Advanced path with hundreds of page hits. (GH #140)
- **Help-with-Tine anonymization now preserves the structural identity of a
  parser divergence.** A safe scrub tier is accepted only when it retains the
  original mismatch paths and classes; a different surviving mismatch is not
  treated as the same report. (GH #82)
- **Ctrl+K now includes favorites in its bounded adaptive tie-breaking.** A
  favorite can rank first only within the same objective relevance class, just
  like local selection history; neither signal can promote a weaker match over
  an exact or prefix result. (GH #143)
- **Graph writes are safer under sync and filesystem races.** New pages, PDF
  artifacts, and demo files use no-replace publication when no baseline exists;
  PDF highlight sidecars are restored or quarantined if their paired annotation
  page fails; config creation merges rather than overwrites a concurrent creator;
  rename rollback and Copy Guide withdrawal preserve files replaced during their
  final syscall race; and Copy Guide rechecks page and asset containment at write
  time.
- **Settled edits avoid two graph-sized background costs.** Tine's own atomic-save
  temp events stay on the incremental watcher path and are scoped to their owning
  graph, while edits that do not alter block references reuse the existing badge
  count index; any necessary rebuild now runs off the command thread.
- **Broken audio and MKV fallback is memory-bounded.** Inline and expanded-player
  fallbacks share one process-wide budget, cancel and release work when closed,
  use lower size ceilings, and avoid a redundant JavaScript copy. Expanded audio
  now keeps a streaming scrubber instead of fetching and decoding the entire
  track into potentially gigabytes of PCM; normal media remains range-streamed
  and larger files retain the external-player escape hatch.
- **Plasma Wayland task switchers now resolve Tine's icon for standalone
  binaries.** Tine replaces GTK's executable-name fallback only after the
  Wayland top-level exists, while retaining the compatible post-map update for
  older GTK 3.24 runtimes; the advertised ID now matches the installed desktop
  entry before the first visible buffer.
- **Linux Quick Capture secondary launches no longer risk an Xlib/XCB abort.**
  Xlib's process-wide thread mode is initialized before GTK or Tauri, so the
  short-lived global-shortcut forwarder can hand off safely while the primary
  app is active.

## [0.5.9] - 2026-07-14

### Added

- **Linked and unlinked references now share exact source evidence.** Each
  matching block carries parser-owned explicit or plain occurrences, so a block
  with both kinds appears correctly in both panels, code and syntax boundaries
  stay consistent, and target-scoped diagnostics explain the same engine rather
  than running a second matcher. (GH #137)
- **Large reference panels now show bounded, highlighted excerpts.** Several
  mentions remain one block row with a count and exact jump actions; each source
  page can be collapsed independently, with bulk controls when several groups
  are present. Excerpt windows preserve Unicode graphemes and full blocks remain
  available on demand. (GH #144, GH #145)
- **Ctrl+K can learn repeated deliberate choices without changing search
  truth.** Page results expose exact, prefix, substring, and fuzzy objective
  classes (including aliases); device-local, graph-scoped frecency may reorder
  only ties inside one class after repeated activation. The bounded history can
  be disabled or reset, and saved searches and queries remain deterministic.
  (GH #143)

- **Opening fenced code blocks now offer language completion.** Typing at least
  one language character after backtick or tilde fences searches only the
  languages bundled for highlighting, accepts common aliases while writing the
  canonical identifier, and never activates on closing fences. `/Code block`
  opens the same bounded picker immediately; bare and unsupported fences keep
  their previous Enter behavior. (GH #94)
- **Ctrl/Cmd+Enter now cycles every selected block's task state in one step.**
  Mixed selections advance independently through the configured workflow,
  repeaters keep their existing rollover behavior, blank blocks stay blank, and
  the complete change is one atomic Undo while the selection remains active.
  The command remains remappable. (GH #136)
- **Tabs can now be reordered directly in the overflow menu.** A visible drag
  handle and Alt+Up/Down keyboard actions update the pane's canonical tab order
  while preserving active, pinned, split-pane, close, and persistence behavior.
  (GH #141)
- **The selection toolbar can now toggle page links and inline code.** The
  actions preserve the inner selection, unwrap existing syntax, participate in
  Undo, and keep the toolbar compact through a narrow-layout overflow. (GH #142)
- **Page-valued properties now provide direct navigation.** Bare values in
  `tags`, `alias`, and `aliases` are rendered as page links (including
  comma-separated values), while custom and wholly quoted properties stay
  literal unless they contain an explicit page reference. (GH #139)

### Changed

- **PDF uploads and annotations now follow Logseq OG's file-graph contract.**
  Upload links retain the original source name while Tine's configurable
  filename template controls the stored asset, resolve from the actual page
  path, and use the correct Markdown or Org syntax. The viewer restores and
  persists page/scale state, creates `hls__` pages in the graph's preferred
  format, copies a new highlight's block reference, and writes OG-shaped area
  metadata while retaining Tine's guarded merge and foreign-data protections.
- **Search now has one visible home beside the primary navigation controls.**
  The duplicate read-only sidebar field is gone; the labelled toolbar button,
  Ctrl+K shortcut, complete switcher, and “Open search tab” flow are unchanged.
  (GH #100)

### Fixed

- **Block reference-count badges now refresh after a reference is saved.**
  Creating or removing a `((block reference))` updates the source block's badge
  without requiring the graph to be reopened. (GH #154)
- **Linux windows now advertise Tine's stable desktop identity.** Main, graph,
  and Quick Capture windows use the packaged application ID, and standalone
  binaries provide the matching desktop entry and icon without interfering with
  single-instance shortcut forwarding. A remaining Plasma task-switcher lookup
  problem is tracked separately rather than being treated as covered here.
- **Linux system titlebar controls work when native window decorations are
  enabled.** GTK now propagates pointer events to the window-manager frame, so
  its minimize, maximize, and close buttons are interactive; close still runs
  through Tine's guarded save-and-session flush path.
- **Quick Capture accepts typing on its first show and has a visible frame.**
  Its scratch bullet now has a real block identity, allowing the existing
  activation path to enter edit mode immediately instead of waiting for a first
  click. Plasma users can invoke the shortcut and type directly into the bullet,
  and the frameless window now draws a subtle theme-aware border.
- **Page property settings preserve the surrounding Markdown layout.** Editing
  one field now updates it in place without moving it below other properties or
  deleting blank separators, so unrelated page-header metadata remains intact.
  (GH #163)
- **Logseq PDF highlights open safely and round-trip between both apps.** The
  bounded EDN reader now consumes Logseq's UUID tags and list-shaped rectangles
  without runaway allocation, preserves creation-zoom coordinates for correct
  placement, and writes Logseq's current sidecar shape back without erasing
  foreign metadata. Newly inserted PDFs also use Logseq's compatible embed form.
  (GH #61)
- **Linux Developer Tools now detach reliably where the native backend supports
  it.** On X11/XWayland, the old implementation asked an asynchronously-created
  inspector to detach too early, so the request was normally a no-op. A one-shot,
  timer-free lifecycle hook now detaches after WebKit's actual attach event and
  leaves later manual reattachment alone. Native Wayland remains docked because
  current Fedora/WebKitGTK renders the detached inspector black; its docked
  inspector is correctly scaled. AppImage mixed-DPI rendering remains a separate
  packaging diagnostic rather than an unverified scaling change. (GH #31)
- **Help with Tine now canonicalizes optional parser fields before classifying
  known oracle artifacts.** A harmless `undefined`-versus-omitted field can no
  longer make a backtick-state-only mismatch look like a new divergence.
  (GH #82)
- **Deep outlines keep a useful text column on Android.** Coarse-pointer phone
  layouts use a tighter nesting step, keep guide lines under their parent
  bullets, and expose folding as a visible trailing touch action; desktop
  geometry is unchanged. (GH #150)
- **Android status and navigation icons now follow Tine's selected theme.** The
  native edge-to-edge bars restore the persisted appearance during launch and
  resume, then stay synchronized across repeated light/dark switches. (GH #149)
- **Persistent Search results now fit their pane and retain their evidence.**
  Search, List, Table, and Board keep the matched terms highlighted; result
  rows wrap instead of widening a narrow pane; and Ctrl+F searches the visible
  query results as well as linked and unlinked reference rows. (GH #140)
- **Enter now adds another page property when editing the first properties-only
  bullet.** A second Enter on the trailing empty line exits cleanly to a normal
  body bullet, matching Logseq without splitting the property list. (GH #138)
- **Android's Interface size setting now scales the complete application.** It
  uses the document-level Chromium path on Android, where Wry's native zoom API
  is a no-op, while desktop and iOS retain native webview scaling. (GH #133)
- **Desktop startup no longer exposes intermediate unthemed layout frames.**
  The main window is revealed only after the themed app has painted, with a
  bounded native fallback so a frontend failure cannot leave Tine invisible.
  (GH #132)
- **Arrow navigation and empty-block deletion inside a block embed keep the
  caret in the visible embed.** The underlying source outline is still edited,
  but structural focus no longer jumps to the source block. (GH #134)

## [0.5.8] - 2026-07-13

### Added

- **Search and queries now share a persistent result workspace.** Ctrl+K can
  open its complete page-and-block result set in a graph-scoped tab, switch
  between search, list, table, and board presentations, survive an app restart,
  and become one ordinary query page when named—without writing temporary graph
  files. (GH #99)
- **Query creation has a friendly primary surface and an optional deeper one.**
  Plain search syntax remains editable as plain text; a Gmail-style filter
  dialog can build richer searches or hand off losslessly to the visual query
  builder and raw DSL, while on-demand explanations and diagnostics show what
  the engine interpreted. (GH #69)
- **Search results now show bounded, useful evidence.** Block results separate
  page/breadcrumb context from a two-line excerpt and highlight every positive
  term that actually caused the Rust engine to match; negated terms are never
  presented as evidence, and the combobox exposes its active result to
  assistive technology. (GH #98)
- **Primary panes now share quiet, theme-aware scrollbar styling.** The left
  sidebar, page/split scrollers, and right sidebar use the same semantic thumb
  colors without forcing overlay scrollbars into layout-consuming geometry;
  forced-colors and coarse-pointer environments retain native controls. (GH
  #103)
- **Clicking an outline guide now expands or collapses the complete descendant
  subtree.** If any collapsible descendant is folded, the guide expands them
  all; otherwise it folds them all while leaving the guide's parent open. The
  forgiving hit target is keyboard-accessible, normal pages persist the change
  as one Undo step, and embeds/references keep it local to that surface. (GH
  #128)
- **Overflowing tab strips now keep titles readable and provide a complete tab
  overview.** A pane-local button appears only when its tabs no longer fit,
  lists every full title with active, pinned, and close controls, and supports
  keyboard navigation. Activating a tab reveals it in the horizontal strip;
  ordinary tab closing, pinning, and drag-and-drop behavior remains intact. (GH
  #105)
- **Right-sidebar items can now be collapsed independently.** Each page or block
  has an accessible disclosure that parks its body without mounting its outline
  or references; a compact menu provides Collapse all, Expand all, and Close
  all. State is local to this installation and graph, survives restarts and
  renames, and active edits commit before a body is removed. (GH #106)
- **Block embeds have a restrained, theme-aware identity cue.** The embedded
  root bullet and its heavier descendant guide share a muted accent derived
  from the active theme; ordinary bullets, guides, text, and backgrounds remain
  unchanged, and custom CSS can override the semantic token. (GH #125)
- **Favorites and Recent can now be collapsed independently in the left
  sidebar.** Both sections default open, retain their item counts while folded,
  work as keyboard-accessible disclosures, and remember their state separately
  for each graph across restarts. (GH #101)

### Fixed

- **The `/Calculator` slash command now activates the live calculator on first
  insertion.** The new block immediately shows its fence-stripped editor,
  line-number gutter, and live results instead of requiring a blur and second
  click. (GH #57)
- **Typing a page alias into the first bullet no longer interrupts the editor at
  `alias::`.** The property block stays mounted until editing ends, then adopts
  the compact page-property presentation; the completed alias persists and
  resolves links and backlinks normally. (GH #62)
- **Android backup restore no longer fails when app data and the selected graph
  live on different filesystems.** Pre-restore recovery files now stay beside
  the live graph or external assets they protect, preserving the atomic safety
  move without hitting a cross-device error. (GH #130)
- **Switching an ordinary query to Search view no longer hides its results.**
  Search, List, Table, and Board now preserve the query engine's membership;
  DSL results use the same bounded search rows without inventing text-match
  highlights that the query did not produce.
- **Graphs with an external `assets` symlink or Windows junction can be opened
  safely.** Tine shows the resolved directory for explicit, device-local
  approval, then confines every asset read and write to that exact canonical
  target. Declining leaves the graph closed with a useful explanation, while a
  stale or retargeted link fails closed without widening access to pages,
  journals, configuration, or other managed files. (GH #127)
- **Linked and unlinked references now use the complete page identity.** Plain
  text mentions of a page alias appear under the canonical page's unlinked
  references, while explicit links in page-level properties appear as exact,
  read-only backlink rows. Scoped cache invalidation follows the same rules, so
  edited references update immediately. (GH #126)
- **Block embeds now behave as live editing surfaces.** Real disclosure clicks
  fold same-page and cross-page embedded branches locally without editing the
  macro host or changing the source block's collapse state, and Enter keeps the
  new block and caret inside the visible embed while persisting one source edit.
  (GH #124)
- **Help with Tine no longer exports a scrubbed reproduction that has lost the
  original actionable parser delta and retained only mldoc's known backtick
  state artifact.** The anonymizer now tries its remaining privacy tiers and
  omits the case if none preserves a non-artifact divergence. (GH #82)

## [0.5.7] - 2026-07-12

### Fixed

- **Alt-modified literal delimiters now retain Logseq selection-wrapping
  behavior.** On layouts where `Alt + [` still produces a literal `[`, two
  presses wrap selected text as `[[text]]` and open page completion. Layouts
  where Alt/Option produces another character keep native text input, and an
  explicitly configured editor shortcut takes precedence. (GH #83)
- **The shared parser is updated to lsdoc 0.5.3.** Native and browser-WASM
  parsing now include the final issue #82 state-parity corrections, while the
  Help with Tine oracle remains pinned to the exact released sources. (GH #82,
  GH #111)
- **Help improve Tine now version-locks the complete lsdoc comparison oracle.**
  The mldoc parser, AST normalizer, comparator, and reference extractor are
  pinned and checked as one bundle, preventing stale helper files from being
  reported as real graph divergences. Context-dependent differences that reduce
  to mldoc's known failed-double-backtick state leak are rechecked in fresh
  parser realms and shown separately instead of counted as lsdoc bugs. (GH #82)
- **Double Enter now exits a trailing fenced code or calculator block.** The
  first Enter adds a blank code line; the second removes that sentinel and opens
  a normal sibling block below. One Undo restores the entire pre-exit state. (GH
  #93)
- **Imported preamble text, first-block page properties, and split middle-click
  navigation now match the page that owns them.** Ordinary Markdown before the
  first bullet is visible without rewriting the file and becomes a block only
  when edited; a properties-only first block uses the same page-property UI and
  gear editor as an unbulleted pre-block; and middle-clicked page links open in
  their source pane rather than whichever pane was focused earlier. (GH #85,
  GH #86, GH #87)
- **Returning to a previously loaded large page no longer mounts it twice.** A
  pane now renders only the route whose asynchronous load actually completed;
  obsolete load failures cannot replace a newer page, and the performance gate
  compares every candidate on one machine with both an immutable long-term
  anchor and the previous release.
- **Clicks inside inline code now put the caret on the clicked character.**
  Literal delimiters are mapped separately from their content instead of
  snapping clicks to the start or end of the formatted span. (GH #114)
- **Quick Capture now requests native activation only after its editor is ready,
  with bounded retries for newly mapped Linux windows.** A missed initial show
  event is reconciled without creating a focus feedback loop. (GH #117)
- **Table arrow-key navigation is now covered through the real global keyboard
  path.** The deployed app already had the Grid-equivalent behavior reported in
  GH #113; component and Linux real-app regressions now guard it.
- **MKV videos play inline again on Linux.** When WebKitGTK rejects Matroska from
  Tauri's range protocol, Tine retries supported files through a graph-scoped,
  size-bounded Blob; oversized or unsupported files retain the external-player
  fallback. (GH #119)
- **System media players are launched outside Tine's runtime session.** Linux
  openers now inherit the KDE/Plasma session identity needed by `xdg-open`,
  exclude AppImage loader paths, and start in a new session so VLC cannot load
  Tine's bundled libraries or die with its parent process group. (GH #118)
- **MP3 and other graph audio play inline again on Linux.** WebKitGTK protocol
  failures retry through the same graph-scoped, size-bounded Blob path as MKV,
  while expanded playback and external-player actions remain available. (GH
  #121)
- **Page titles can reveal or open their exact source file on desktop.** The
  right-click menu flushes edits first, refuses save conflicts, preserves nested
  and path-pinned Markdown/Org identity, and never exposes the actions for the
  bundled Guide. (GH #84)
- **Published Guides now open on Welcome to Tine and preserve block-reference
  navigation.** Home links target the Welcome page, the alphabetical list remains
  at All pages, and public reference targets expose keyboard-accessible counts
  with links to public same-page and cross-page referrers. (GH #115, GH #116)
- **Published outline guides line up with their bullets.** Inline block embeds
  now use a single root marker instead of stacking host, list, and embedded
  connector lines. (GH #122)
- **Mobile outlines use substantially more of the available screen width.** At
  phone widths, page gutters shrink from 48px per side to 12px per side while
  retaining the device safe-area insets.
- **Writable pages have a quiet continuation target below their content.** It
  focuses an existing empty trailing leaf or creates exactly one root (one Undo);
  zoomed outlines append within the zoom root, while Guide and read-only pages
  remain immutable. (GH #96)
- **Ctrl+K now explains its search grammar in place.** A keyboard-accessible
  Search syntax button documents AND, OR, exclusion, phrases, and regex; Escape
  closes the help before closing search, and every displayed example is executed
  against both frontend and Rust matchers in tests. (GH #97)
- **Settings now has progressive disclosure and cross-tab search.** Niche and
  experimental controls live in persisted, accessible Advanced sections; search
  covers labels, descriptions, and aliases, identifies the tab/section, and
  temporarily reveals matching hidden controls without changing the saved
  disclosure state. (GH #112)
- **Pasting selected structured content preserves its explicit outline.** Safe
  clipboard HTML is deterministically converted into nested lists, headings,
  paragraphs, quotes, fenced code, links, emphasis, and one-block GFM tables;
  malformed, semantic-free, or bounded-out payloads use the existing plain-text
  path. The import is one normal persistence transaction and one Undo, while
  Ctrl/Cmd+Shift+V remains literal plain-text paste. (GH #58)

### Changed

- **The frontend build and test toolchain has been security-updated.** Vite 6
  and Vitest 3 replace vulnerable development-only versions, with deterministic
  SolidJS test resolution and zero known npm audit findings.
- **Block embeds now begin with one interactive root bullet instead of two.**
  The referenced root keeps its collapse, zoom, sidebar, navigation, and editing
  behavior, while a slightly heavier descendant guide marks the embedded outline
  without adding a surrounding box. (GH #88)
- **Bug reports now feed a durable regression and follow-up workflow.** The issue
  form asks for exact steps and an anonymized minimal graph, UI and non-UI bugs
  share one indexed catalog, and a reporter's comment on a closed issue reopens
  it automatically for triage.
- **Release publication now fails closed on an incomplete platform set.** Tagged
  releases require Android signing, a successful real offline Flatpak build,
  lockstep version/changelog metadata, cross-platform-stable vendored oracle
  bytes, all 21 expected artifacts, and all 12 updater platform entries before
  the draft can become public. All expensive platform builds now run in parallel
  into immutable workflow artifacts; one short publisher assembles the updater
  manifest and performs the only GitHub Release mutation.

## [0.5.6] - 2026-07-11

Parser-integration and release-recovery patch: lsdoc 0.5.2, private and
reproducible Help-panel reports, and complete cross-platform release guards.

### Changed

- **The shared parser is updated to lsdoc 0.5.2.** Both the native core and the
  vendored browser WASM parser use the same released parser build.

### Fixed

- **Help improve Tine uses the same OG-faithful reference oracle as lsdoc.**
  Property, nested, file-label, Org, embed, and block-reference semantics no
  longer drift between the two sides of the comparison, eliminating false
  divergences such as Markdown links in property values. CI now binds the
  vendored oracle to the pinned lsdoc release and its exact source hash.
- **Help improve Tine reports no longer expose page names or private URLs.**
  Source files use neutral labels, URL schemes remain parseable while hosts and
  paths are scrubbed, URL-sensitive divergences survive anonymization more
  reliably, and copied reports record the Tine version used for the comparison.
- **Release CI catches platform-only compilation and stale Flatpak sources before
  tagging.** Windows and Android compile guards now run on ordinary CI, the
  Flatpak offline npm and Cargo manifests are checked against their lockfiles,
  and a release remains draft unless every required artifact job succeeds.

## [0.5.5] - 2026-07-11

Correctness and interaction release for Sheets, caret navigation, edit-mode
rendering, Windows graph and clipboard behavior, and read-only Org safety.

### Added

- **Ctrl/Cmd+Shift+V pastes multiline plain text into the current block.** Normal
  multiline paste keeps Logseq's outline-building behavior, while the modified
  shortcut preserves embedded newlines at the caret. (GH #81)

### Fixed

- **Arrow Down leaves a wrapped block at the caret's visual column.** Crossing
  into the next block no longer measures from the beginning of the wrapped
  source line and clamps the caret to that block's end.
- **Sheets remain identity-safe across split panes, sorting, pagination, and
  asynchronous query hydration.** Selection and mutation targets are scoped to
  their grid surface and source block, stale query results cannot overwrite a
  newer view, formula/aggregate dependencies invalidate correctly, and large
  Grid/Table/Board views keep bounded lookup and rendering work.
- **Board card drags stay bound to one pointer and one rendered Board.** Starting
  another drag cancels the previous document-wide session, unrelated pointer
  events are ignored, and a column in a duplicate split-pane Board cannot be
  accepted as the drop target.
- **Raw block punctuation and numbers use normal text metrics in edit mode.**
  Inter or the configured monospace face now handles `#`, `*`, brackets, and
  digits before the bundled emoji fallback, while actual emoji remain protected
  from WebKitGTK's unsafe system COLRv1 path.
- **Arrow Up enters a wrapped previous block on its bottom visual row.** The
  caret keeps its horizontal source column instead of jumping to the matching
  position on that block's top row.
- **Windows graph windows are created off synchronous Tauri event handlers.**
  Shift-opening a second graph no longer takes the WebView2 deadlock path that
  could leave the new window blank and the original window uneditable. (GH #70)
- **Windows screenshot paste reaches the image-byte path again.** WebView2 image
  clipboard payloads no longer fall into native file-list import and report a
  spurious skipped item; byte-only images retain the 64 MiB safety bound and
  mixed copied files still use path-based import. (GH #78)
- **Page rename and alias navigation keep sidebar state live.** Successful
  renames re-key and deduplicate Favorites and Recents, while alias favorites
  resolve to their canonical page for ordinary, sidebar, new-tab, and context
  actions. (GH #79, GH #80)
- **Read-only Org pages now reject every frontend mutation path.** Collapse,
  context-menu, selection, drag/move, sheet, property, durable-ID, dirty-state,
  and persistence entry points enforce the round-trip safety boundary rather
  than relying only on the hidden textarea.
- **Zoom navigation and editing stay inside the rendered subtree.** Arrow and
  shift-selection order includes children revealed by the zoom-only collapse
  override, excludes invisible page siblings, and keeps Enter-created blocks and
  their caret mounted without changing durable collapse metadata.
- **Variable-length code fences no longer close on a shorter delimiter run.** A
  shared backtick/tilde scanner now drives property hiding, planning
  normalization, Enter, and multiline-paste decisions.
- **Org editing mutations remain in Org syntax.** Collapse and ordered-block
  splits use property drawers, Org subtree copy strips durable IDs while retaining
  OG's Markdown clipboard outline, and multiline paste replaces visibly-empty
  metadata-only blocks without leaving a ghost bullet.
- **Query collapse state no longer leaks between identical queries on different
  pages or graphs.** Overrides are keyed by graph and block identity, and an
  explicit expanded choice now survives a source `:collapsed? true` default.
- **Zooming into a collapsed block reveals its children without expanding the
  block on its parent page.** The zoom root temporarily ignores only its own
  stored collapse state; descendant blocks retain their individual folds. (GH #77)
- **Emoji in editable fields no longer trigger WebKitGTK's COLRv1 crash.** Native
  inputs and textareas use a bundled monochrome Noto Emoji font, covering page
  properties, page-title rename, block editing, and other raw-text controls while
  display surfaces continue to use Twemoji SVGs. (GH #76)
- **Default Windows draw.io installations now autodetect and launch correctly.**
  External-editor command templates accept double-quoted executable paths such as
  `"C:\Program Files\draw.io\draw.io.exe" {}`, and autodetection checks both
  `%ProgramFiles%` locations in addition to the per-user install directory. The
  command is still spawned directly without a shell. (GH #71; follow-up to #38)

## [0.5.4] - 2026-07-10

Focused bug-fix release for journal templates, linked-reference filters,
imported collapsed headings, planning-date rendering, and mobile update UI.

### Fixed

- **Default journal templates appear on the initial Journals view without a
  manual refresh.** Template content is persisted before graph resources reload,
  including when an empty journal file already exists. (GH #73)
- **Linked References filters include task states, tags, and page references
  from descendant blocks.** Facet counts and include/exclude filtering now match
  each complete displayed backlink tree. (GH #59)
- **Collapsed heading blocks produced by importers no longer lose their parent
  heading.** A heading immediately before the first list is narrowly recovered
  as the collapsed parent when it carries `collapsed:: true`; ordinary Markdown
  introductions and page properties remain unchanged. (GH #67)
- **Scheduled and deadline dates remain rendered as clickable date chips when
  body text follows the planning line.** The trailing body stays visible, while
  mid-text and code lookalikes remain ordinary content. (GH #75)
- **Android and iOS no longer expose the desktop self-updater.** Mobile builds
  skip the startup update toast, hide the About tab's manual update action, and
  direct users to their app distribution channel instead. (GH #48)

## [0.5.3] - 2026-07-10

Multi-window graph management, direct file-manager asset paste, PDF and query
fixes, Android/Flatpak release repair, and comprehensive graph data-safety
hardening.

### Added

- **Multiple graphs can stay open in independent desktop windows.** The graph
  switcher now keeps a durable removable MRU list; click switches the current
  window and Shift-click opens another OS window. Each window owns its graph,
  watcher events, warm cache, backups, and persisted tab/pane session, while
  quick capture safely targets only the last-focused graph. A second
  `tine <graph>` launch opens or focuses that graph in the existing process.

- **Files copied in the OS file manager can be pasted directly into a block.**
  Tine imports regular files into `assets/` and inserts Logseq-compatible links;
  multiple files are supported, directories are skipped, native file paths avoid
  loading large files into the webview, and byte-only clipboard payloads are capped
  at 64 MiB per file.

### Fixed

- **Graph and recovery operations now stay inside the selected graph.** Unsafe
  configured page/journal paths and escaping journal filenames are rejected,
  overlapping graph windows are refused, and every graph-scoped IPC is pinned to
  the window binding that issued it.
- **Backups are root-bound and complete before they become restorable.** Snapshot
  namespaces use a canonical-root digest, complete snapshots carry a hash-verified
  v2 manifest, partial/legacy-unverified directories are hidden from normal restore,
  and restore rebuilds the live graph using the snapshot's recorded directories.
- **Exact duplicate-journal navigation cannot edit the canonical file by mistake.**
  Loading a path-pinned file replaces a same-name working-set slot and preserves
  that exact path through save and undo.
- **Captured media is durable before its Markdown link is inserted.** A crash can
  leave a recoverable orphan, but not a saved note pointing to bytes that only
  existed in WebView memory.
- **Configuration updates and rename rollback preserve concurrent/failing work.**
  Config read-modify-write retries external changes, and rename rollback now
  includes the move whose source removal failed.
- **Android release builds use the stable `page.tine.app` application ID.** The
  desktop-only app-ID rename no longer makes Tauri search for a nonexistent Java
  package, which had prevented the signed APK from being produced for v0.5.1 and
  v0.5.2.
- **Flatpak's offline dependency bundle is current and checked before releases.**
  Dependency-lock changes now trigger the Flatpak build-test on `master`, while
  release tags no longer start that separate non-release workflow.
- **PDF highlight block references now open the source PDF at the highlighted
  page.** Plain-clicking an annotation `((block-ref))` follows OG Logseq behavior,
  including PDF filenames containing spaces; modifier-click navigation remains
  available. (GH #61)
- **PDF viewing is bounded against malformed or extreme files.** Tine rejects PDFs
  over 256 MiB before reading them into memory, caps page/layout and canvas
  allocations, validates page dimensions, downsamples unusually large valid pages,
  and releases pdf.js resources on failure instead of risking a blank runaway
  viewer. (GH #61)
- **Area highlights now round-trip OG Logseq's `hl-stamp::` metadata.** Newly
  created area annotations copy the EDN image timestamp exactly, while text
  highlights correctly omit the property and existing foreign properties remain
  untouched. (GH #61)
- **Deleting a page now refreshes live queries.** After deleting a page, open
  `{{query}}` panels re-run immediately and drop the deleted page's rows, instead of
  lingering with a stale result until the next edit.

## [0.5.2] - 2026-07-10

In-app Guide link/reference fixes, context menus that stay on-screen, faster
sheet mounting, and a parser refresh (lsdoc 0.5.1). No new features.

### Fixed

- **Context menus no longer open off-screen.** A right-click menu near the bottom of the
  window (e.g. deleting a namespace low in the sidebar) now opens *upward* when there isn't
  room below, and is clamped horizontally, so all of its items stay reachable.
- **Links and block references now work on the in-app Guide.** Guide pages linked to
  `[[Welcome to Tine]]` and `[[Project/Roadmap]]`, which weren't part of the bundled
  guide set, so those links opened a blank page; and block references / embeds
  (`((…))`, `{{embed …}}`) never resolved because the Guide is virtual (never written
  to disk) while resolution only scanned the on-disk graph. The guide set is now closed
  under its own links (a test enforces it), and refs/embeds fall back to the loaded
  guide pages. Everything resolves consistently in the in-app Guide, in the
  copied-into-graph copy, and in the published website demo.
- **Page aliases typed as the first bullet now work.** Writing `alias:: book` as the
  first bullet on a page (the natural outliner action, matching Logseq) now registers
  the page alias, so `#book`/`[[book]]` references resolve to that page and appear in
  its backlinks — previously the alias only took effect when set via the page
  properties panel. (GH #62)
- **Shift-click in the left sidebar opens the page in the right sidebar.** Shift-clicking
  a favorite, recent, all-pages, or namespace-tree entry now opens it in the side panel
  (as inline links already did) instead of navigating in the center pane and selecting
  text. (GH #63)
- **Query-builder dropdowns no longer render behind the backlinks section.** (GH #64)
- **Enter inside a fenced code block inserts a newline** instead of splitting off a new
  bullet and breaking the fence. (GH #66)

### Performance

- **Large sheet tables and boards mount much faster.** A row's / card's heavy content
  (title parsing, value chips, formula results) is now rendered lazily as it scrolls
  near the viewport instead of all at once, mirroring the existing block-body
  virtualization. Selection, keyboard navigation and drag still work over the whole
  sheet. On a synthetic 2000-row table this cut initial mount cost by ~2.6×. (The grid
  view gets the same treatment in a follow-up.)

### Changed

- **Parser updated to lsdoc 0.5.1.** Page-reference and backlink extraction now follow
  Logseq/mldoc semantics more closely, alongside lexer performance improvements. Purely
  a parser refresh — your files are unchanged.

## [0.5.1] - 2026-07-10

Data-safety hardening, an application-ID correction, and PDF fixes. No feature changes.

### Changed

- **Application identifier corrected to `page.tine.Tine`** (was `page.tine.app`).
  Flathub forbids IDs ending in `.app`, so the desktop/Flatpak identifier was
  renamed. Your data directory (settings, session, backups) migrates automatically
  on first launch and remains reversible via backups. The Android application ID is
  unchanged.
- **"Empty trash" for orphaned media now deletes only asset files.** Deleted pages,
  duplicate journals, and sync-conflict copies are kept in typed trash subfolders and
  are never swept by the asset cleanup; the Settings action is relabeled and shows the
  protected recovery counts.

### Fixed

- **Pasted/captured media durability.** The app now waits for asset bytes to be
  written before it can close, and rolls back the inserted link if the write fails —
  a note can no longer end up referencing an asset that never reached disk.
- **Journals are snapshotted before launch-time filename migration.** The safety
  backup now captures the original filenames first; if the snapshot cannot be taken,
  the rename is skipped rather than mutating journals without a recoverable copy.
- **HTML export no longer overwrites pages on slug collisions.** Titles that differ
  only in punctuation (`Foo!` vs `Foo?`) or use non-ASCII scripts now get unique,
  non-empty filenames, and all internal links point at the file actually written.
- **PDF links.** Image-syntax PDF references (`![](…file.pdf)`) render as a PDF link
  instead of a broken image; backslash paths are normalized; an unloadable PDF shows
  an error instead of a blank viewer with runaway memory. (GH #61 — the highlight
  block-reference click-to-open behavior is still being finished.)

## [0.5.0] - 2026-07-09

### Added

- **Sheets: grids, databases, and boards over plain bullets.** Blocks can now
  render as recursive grids, field tables, or boards with spreadsheet navigation,
  typed `tine.fields::` schemas, editable task/property cells, tag boards with
  write-back, aggregates, markdown pipe-table conversion, and CSV/TSV file-drop
  import — all stored as ordinary Logseq markdown/org outlines plus `tine.*`
  properties. Phase 7 adds typed `tine.formula.<name>::` computed columns and
  formula group-by axes, `tine.filter::` table/board filters that fail open with a
  visible chip, and a right-click formula/filter editor.

- **Sheets: grids grow from their edges, and boards have a group-by picker.** A
  grid is never a dead end — an empty grid shows a clickable placeholder cell
  instead of inert "empty grid" text, and hovering a top-level grid reveals **+**
  affordances on its right and bottom edges that add a column or row (one undo,
  cursor lands in the new cell). Boards now expose their grouping: a **Group by**
  dropdown above the columns and a matching **Group by →** submenu in the board
  right-click menu let you regroup by State, Priority, Tags, or any field —
  previously the axis was fixed to `state` at creation and only changeable by
  hand-editing `tine.group-by::`.

- **Sheets: paste nests or splats depending on mode.** Pasting a copied grid
  region while cells are **selected** now **splats** it into the surrounding grid
  (anchored at the selection's top-left, growing/padding/overwriting the footprint
  in one undo, with a toast to undo if it replaced non-empty cells) instead of
  burying it as a nested grid. Pasting while **editing** a cell still **nests** the
  copy as a subgrid at the caret. This fixes the accidental double-nested grid and
  needs no modifier — the paste mode is the signal (ADR 0037).

- **Turn an outline into a grid/table from its bullet.** Right-clicking a plain
  outline bullet that has children now offers **Show children as → Outline / Grid /
  Table** — the convert-in-place gesture the Guide describes, which previously existed
  only inside a sheet's own row menu. (Shared with that menu so both stay in sync.)

- **Add formula… from a column header.** Right-clicking a table column header now
  offers **Add formula…** (it previously lived only on the table's ⋮/body menu, so
  the Guide's "right-click a column header" instruction pointed at a command that
  wasn't there). Works whether the header is a plain field or an existing formula
  column.

- **In-app Guide.** Help → Guide and the *Open Guide* command now open bundled,
  read-only how-to pages for Sheets, quick capture, PDF annotation, tips, and the
  feature showcase. Guide pages live only in memory under `Tine-guide/` until you
  explicitly use **Copy the guide into your graph**, which creates the complete
  editable `tine-guide/...` namespace, rewrites inter-guide links to the copied
  pages, includes referenced guide assets, and skips existing copied pages without
  overwriting user edits. A from-zero **Features/Formulas** page covers what a
  formula column is, right-click a column → Add/Edit formula, the IF/THEN/ELSE and
  value-picker faces, the `</> raw` toggle, and honest limits (single-level `if`,
  nested arithmetic needs raw); the Sheets guide's "Create one yourself" sections
  teach `/Grid`, `/Table`, `/Board`, **Show children as →** conversion, edge-grow,
  ghost Add-row/column buttons, and the board **Group by** picker rather than
  telling you to hand-type `tine.header::` / `tine.fields::`.

- **Split view.** Panes now have their own tabs and history, TreeSheets-style
  pane/seam keyboard navigation with type-at-a-seam-to-split, `Ctrl+click` opens
  links in another pane, tabs can be dragged to another pane or seam, and the
  layout persists across launches. Pane-select mode (Esc from block-select, or
  the palette) shows a hint pill and tints its target; arrows step strictly
  directionally across panes, seams, per-pane edge segments (split just that
  pane) and whole-window edges (split everything); selecting a pane focuses it,
  `Delete` closes it, and `Ctrl+K` opens a page right there.

### Changed

- **New parser (lsdoc v2).** Tine's block and inline parser was rebuilt from scratch
  as a two-phase, linear-time parser transcribed directly from Logseq's mldoc,
  replacing the previous optimistic scanner. It is more faithful to Logseq on
  real-world graphs and parses in guaranteed linear time; on any construct it has not
  yet transcribed it is designed to fail safely rather than silently mis-parse.

- **Richer link hover previews.** Hovering a `[[page]]`, `#tag`, or block reference
  now shows the target's real, read-only block tree — bullets, nesting, task markers,
  priority, full multi-line bodies, and inline formatting — in a floating popup you can
  move into and scroll, matching Logseq's page preview. (Previously it showed only the
  first line of each block as plain text.) Block-reference previews now open after the
  same short hover delay as page previews instead of instantly. Hovering never modifies
  the graph.

- **Desktop app identifier is now `page.tine.Tine`** (was `dev.tine.app`, then
  briefly `page.tine.app`). This lets Tine prove domain ownership (`tine.page`)
  for Flathub. On desktop the change is
  invisible: on first launch Tine moves your existing settings, backups, open-tab
  session **and your last-opened graph** from the old location to the new one, then
  shows a one-time note that a few app-level preferences (e.g. window size) may need
  setting again. (Android stays `page.tine.app` and keeps its existing APK data.)

### Fixed

- **Backups now include nested pages.** Graph backup and restore copied only the
  top level of `journals/` and `pages/`, so pages inside sub-namespace folders were
  silently omitted — and the backup still reported success. Both now recurse the
  whole tree (skipping hidden and symlinked directories), and the completeness
  check counts every Markdown/Org file.

- **PDF highlight migration can no longer clobber another PDF's data.** When two
  PDFs had asset filenames differing only by case or space-vs-underscore, migrating
  one PDF's highlights to the new storage key could read and then delete the *other*
  live PDF's `.edn` and highlight files. Migration now skips the legacy key whenever
  it belongs to a different PDF still in the graph.

- **`##` headings render on every line of a multi-line block.** In a block spanning
  several lines, only the first line's heading was styled; `##`/`###` on later lines
  rendered as plain text. Each heading line now renders at its level.

- **Typing in a very long block no longer jumps the caret to the bottom.** In a
  block taller than the window, each keystroke scrolled the view so the caret sat at
  the bottom edge. The editor now holds the scroll position steady as the block
  resizes.

- **Sheets: removing a just-added table column takes effect immediately.** A column
  added via *Add column* lived only in an in-memory signal, so removing it from the
  schema left it on screen until an app restart. It's now cleared on removal, and an
  added-but-undeclared column gets its own **Remove column** in the header menu.

- **Sheets: long cell text wraps instead of stretching the whole table.** Sheet
  columns are capped with `fit-content()` and cells wrap, so one long note grows its
  row taller rather than blowing the table out horizontally. The in-cell value editor
  no longer overflows a narrow column (e.g. a numeric cell) past its right edge.

- **An empty day (or page) shows a bullet to type into again.** Deleting the last
  block via *Delete block* / a multi-block selection (which bypass the Backspace
  last-block guard) left the page with nothing to click. It now re-seeds the same
  phantom empty bullet a brand-new day gets — present to type into, but only written
  to disk once you actually type.

- **A conflicted page can be deleted again.** When a page's on-disk copy changes
  underneath an open edit (e.g. a Syncthing-delivered update), its save is refused
  until the conflict is resolved — but deleting it also flushed-first and aborted on
  that impossible save, so the page could be *neither* saved *nor* deleted. Delete is
  itself a resolution now: the on-disk version still moves to `.tine-trash`
  (recoverable) and the page is removed.

- **Query builder: a way back from "advanced".** The visual query builder's
  "⚙ advanced" switch to raw Datalog was one-way — advanced query blocks now show a
  **← Simple** control that returns to the visual builder. Within a session it
  restores the exact pre-conversion query (including the sort/aggregate/group-by
  clauses the Datalog form drops); for a query authored directly as raw Datalog it
  reverse-parses the recognized clause set, disabling the toggle with an explanation
  when the query can't be represented visually.

- **The identifier migration now actually runs.** The first cut migrated too late —
  after WebKitGTK had already created the new (empty) data directory — so it backed
  off and left you on the Welcome screen with your graph "forgotten". Migration now
  runs before the webview starts, backfills over an empty new directory, and also
  recognises the older `dev.logseqclaude.app` layout.

- **Android: external links now open.** Links on the About page (Changelog, Report
  an issue, Website, Ko-fi, …) and the Help/Releases links did nothing on Android —
  they tried to spawn a desktop opener that doesn't exist there. They now open via
  the platform (an `ACTION_VIEW` intent). (GH #49)

## [0.4.7] - 2026-07-08

### Fixed

- **Enter nests when you're zoomed into a leaf block** ([#46](https://github.com/martinkoutecky/tine/issues/46)).
  When zoomed into a block that has no children, pressing Enter created a new
  block as a *sibling* — outside the zoomed view — instead of a child. It now
  creates a child, matching Logseq. Applies to both Markdown and Org graphs.

- **The Command key no longer resizes the interface after scrolling on macOS**
  ([#27](https://github.com/martinkoutecky/tine/issues/27)). A trackpad scroll
  leaves a brief momentum "tail"; pressing Command during it was misread as a
  Command-scroll zoom, shrinking or growing the whole UI. Tine now zooms only when
  Command/Ctrl is held *before* the scroll gesture begins.

- **"Edit in draw.io" reliably appears and opens your editor** ([#38](https://github.com/martinkoutecky/tine/issues/38),
  reported by @nataloko). A second `/drawio` diagram could be saved under a mangled
  name that lost the edit affordance, and an unconfigured editor fell back to the
  system image viewer instead of draw.io. Diagrams now use the unique-name asset
  convention (so double extensions like `.drawio.svg` survive name collisions) and
  Tine auto-detects an installed draw.io the first time you edit.

- **Journal feed scrolls on first open** ([#39](https://github.com/martinkoutecky/tine/issues/39)).
  On macOS the journals view could open unscrollable until a window resize; Tine
  now forces the relayout itself once the feed loads.

## [0.4.6] - 2026-07-08

### Added

- **Search operators in Ctrl-K** ([#44](https://github.com/martinkoutecky/tine/issues/44)).
  The quick-search box now understands the mainstream full-text dialect: multiple
  words are an order-independent **AND** (all must match), `OR` (uppercase) is an
  alternation, `-word` **excludes**, `"a phrase"` matches contiguously, and
  `/regex/` runs a (case-sensitive) regular expression with an inline "invalid
  pattern" hint. A single bare word still ranks pages fuzzily as before; any
  second term or operator switches both the page list and block results to the
  operator grammar. Search is case-insensitive except inside `/regex/`.

- **Diagrams via your own drawio / Excalidraw** ([#38](https://github.com/martinkoutecky/tine/issues/38),
  proposed by @nataloko). Keep diagrams next to your notes as ordinary image
  assets and edit them in the diagram app you already have — Tine bundles no
  editor. A `/drawio` command creates a new editable `assets/…​.drawio.svg`,
  inserts it as an image, and opens it in drawio; hovering any `*.drawio.svg` (or
  `*.excalidraw.svg` / `.png`) shows an **Edit in …** button. When you switch back
  to Tine the rendered image refreshes. Because the file is a normal image
  reference, the same graph still renders in Logseq (round-trip intact). Configure
  the editor commands (with autodetect for drawio) under **Settings → Files →
  Diagram editors**; empty uses your system default opener. Desktop only.

- **Desktop voice memos** (`/record`). On desktop, `/record` starts a microphone
  recording in the app (via the WebView's recorder) and a second `/record` stops
  it and inserts the audio as an asset — no phone required. Previously mic capture
  existed only on Android.

- **Journals button in the toolbar.** A one-click "go to Journals" button now sits
  next to the date-jump control in the top bar, so you no longer need the sidebar
  to get back to today's journal.

- **Hover peek for page links** ([#40](https://github.com/martinkoutecky/tine/issues/40)).
  Dwelling on a `[[page]]` or `#tag` opens a small read-only preview card of that
  page's blocks — a quick look without navigating away, like Logseq. The fetch is
  lazy (only on hover, cached per open graph) and the preview is bounded, so it
  costs nothing until used.

- **Space after a completed reference** ([#35](https://github.com/martinkoutecky/tine/issues/35),
  contributed by @nataloko). Accepting a `[[page]]` or `((block))` autocompletion
  now inserts a trailing space after the closing brackets so you can keep typing
  without manually moving past them. On by default; toggle under Settings → Editor.

### Changed

- **Foldable blocks are now discoverable in the right sidebar**
  ([#41](https://github.com/martinkoutecky/tine/issues/41)). Blocks opened in the
  sidebar were already foldable (they're the same live blocks as the main pane),
  but the fold arrow only appeared on a pixel-precise hover and was easy to miss
  in the narrow pane. It now stays softly visible while the sidebar item is
  hovered, going full-strength on the block itself.

### Fixed

- **`{{query (property …)}}` with `:colon` keys and `[[page]]`/`#tag` values now
  matches.** A simple query like `(and (property :fach [[Course]]) (property :type
  "#assignment"))` returned "No results": the parser kept the leading `:` on the
  key (so `:fach` never matched the property `fach`) and dropped a `[[page]]` or
  `#tag` used as a property value. Both are now handled the way Logseq does (drop
  the `:`, map `_`→`-`, extract the page name / strip the `#`), for `property` and
  `page-property`, in both the query engine and the visual query builder.

- **Camera / voice-memo captures no longer overwrite each other's names.** Photos
  and voice memos were being named `photo.jpg` / `voice-memo.m4a` (colliding to
  `photo_1.jpg` / `voice-memo_1.m4a`), losing the timestamp naming that pasted
  images get. Captures now get the same unique `yyyymmdd-hhmmss-…` name as a paste,
  with their real extension.

- **Pasting a screenshot now works on Windows** ([#43](https://github.com/martinkoutecky/tine/issues/43),
  reported by @msjsc001). `Ctrl+V` of an image copied by a Windows screenshot
  tool (e.g. PixPin) did nothing; Tine now reads the image straight from the
  paste event on Windows and macOS (falling back to the OS clipboard on Linux),
  so the screenshot lands in `assets/` and inserts into the block directly.

- **The query builder's "⚙ advanced" pill no longer destroys the query.**
  Clicking it used to replace the simple query with a multi-line Datalog
  template that a `{{query}}` macro cannot even hold (macros are single-line
  and brace-free), so the block stopped rendering as a query and the original
  filters were lost. It now *converts* the current query clause-by-clause to
  an equivalent single-line `[:find …]` form, refuses (with a toast) when a
  clause has no Datalog equivalent, and undo restores the simple form.

- **Shift-clicking a link no longer selects text** ([#42](https://github.com/martinkoutecky/tine/issues/42)).
  Shift-clicking a `[[page]]`, `#tag`, or block reference opens it in the sidebar;
  the browser's native shift-range-selection is now suppressed so no stray text in
  the main editor gets selected as a side effect.
- **Org property drawers no longer show in the editor** ([#37](https://github.com/martinkoutecky/tine/issues/37)).
  In `.org` files a block's built-in `id` lives in a `:PROPERTIES:`/`:END:` drawer;
  when a block was zoomed/opened (which stamps an id for durable references) that
  drawer appeared as raw text on edit. It's now hidden from the editor — and the
  empty drawer wrapper removed — exactly like markdown `id::`, matching Logseq's
  `remove-built-in-properties`. The drawer is reattached at its canonical spot on
  save; a user property in the same drawer keeps it visible (only the built-in
  line is hidden).

- **Welcome screen can be closed on Linux** ([#36](https://github.com/martinkoutecky/tine/issues/36),
  contributed by @nataloko). Tine's frameless Linux window left the first-run
  Welcome overlay with no window controls, so it couldn't be dismissed. The
  overlay now draws its own close/window controls.

## [0.4.5] - 2026-07-07

### Changed

- **Reproducible Android builds.** The APK is now byte-for-byte reproducible from
  source (deterministic build timestamp, single codegen unit, canonicalized build
  paths), so F-Droid can verify its rebuild matches the signed release and ship the
  developer's own APK.
- **Developer tools now open as their own window** instead of docked into the app
  ([#31](https://github.com/martinkoutecky/tine/issues/31)). Docked, WebKitGTK put
  the window's resize grip at the top of the inspector pane and rendered the
  inspector at the wrong scale on HiDPI/fractional displays. A separate top-level
  window avoids both; WebKitGTK's inspector still has an attach button to dock it
  back. Linux only.

### Fixed

- **Crash (`SIGABRT`) when the sidebar, tabs, or switcher show a page whose name
  contains a color emoji** ([#29](https://github.com/martinkoutecky/tine/issues/29)).
  On Linux distros that harden libstdc++ (e.g. Fedora), WebKitGTK's Skia
  color-font (COLRv1) glyph path aborts while painting a raw emoji. Tine already
  renders emoji in block content as Twemoji SVG images to sidestep WebKitGTK's
  emoji handling; the sidebar (favorites, recent, all-pages), tab titles, quick
  switcher, and right-sidebar titles now go through that same path, so no color
  glyph is ever handed to the font renderer.

## [0.4.4] - 2026-07-07

### Added

- **About tab in Settings** ([#32](https://github.com/martinkoutecky/tine/issues/32)).
  Settings → About shows the version and build, links to the website, source, and
  support (Ko-fi), and credits the people and AI collaborators behind Tine.
- **Developer tools (WebKit Web Inspector), openable in release builds**
  ([#31](https://github.com/martinkoutecky/tine/issues/31)). Press **Ctrl+Shift+J**,
  run *Toggle developer tools* from the command palette, or right-click → *Inspect
  Element* to open the inspector for theme/CSS debugging — the shortcut toggles it
  closed too. Previously the inspector was only compiled into debug builds; it now
  ships in releases. (The usual Ctrl+Shift+I / F12 are reserved by WebKitGTK itself
  and never reach the app, so Tine uses Ctrl+Shift+J — Chrome's other devtools key —
  which is remappable under Settings → Keyboard shortcuts.)
- **Time entry in the SCHEDULED/DEADLINE date picker**
  ([#30](https://github.com/martinkoutecky/tine/issues/30)). The `/scheduled` and
  `/deadline` picker now has an **"Add time"** control: set an `HH:mm` clock time and
  it's written the way Logseq does — `SCHEDULED: <2026-07-07 Tue 14:30>` (time after
  the weekday, before any repeater). Tine already *rendered* a time on planning
  timestamps; now you can enter one. Re-picking the date (or changing the repeater)
  keeps an existing time instead of dropping it, and an `×` clears the time. Ranges
  aren't supported (neither is in Logseq's planning timestamps).

### Fixed

- **Clicking right of a bullet that ends in a link now puts the caret after the
  link, not before it** ([#34](https://github.com/martinkoutecky/tine/issues/34)).
  Clicking past the end of a line whose last element is a `[[page]]`/`#tag`/link
  used to drop the caret at the start of that element; it now lands at the end of
  the line as expected.
- **No more "Tine crashed" coredump when closing the app on Linux**
  ([#28](https://github.com/martinkoutecky/tine/issues/28)). The app already closed
  cleanly, but WebKitGTK's renderer subprocess ran the GPU driver's exit-time
  teardown on the way out, which double-frees on many Mesa/driver combos (SIGABRT →
  coredump notification), even on plain Intel graphics. Tine now terminates those
  WebKit helper processes directly at quit — after saving — so the buggy teardown
  never runs. GPU-accelerated rendering stays on for the whole session (the
  `TINE_GPU=0` software-rendering fallback remains available but is no longer needed
  for this). Linux only.

## [0.4.3] — 2026-07-07

### Fixed

- **Org files: block ids are written as a hidden `:PROPERTIES:` drawer, not a
  visible `id::` line** ([#25](https://github.com/martinkoutecky/tine/issues/25)).
  On an `.org` page, parking a block (zoom / open in sidebar / new tab) or making
  a block reference used to append a Markdown `id:: <uuid>` line, which org renders
  as visible body text *and* which Logseq doesn't read back as the block's id.
  Tine now writes the id the way Logseq does in org — a `:PROPERTIES:` / `:id:` /
  `:END:` drawer at the canonical spot (after the title and any
  SCHEDULED/DEADLINE lines), extending an existing drawer in place. It's hidden
  from the rendered view and read back correctly, so it also makes zoom/sidebar/tab
  spots actually survive a restart on org pages (they previously couldn't). Markdown
  pages are unchanged.

## [0.4.2] — 2026-07-06

### Fixed

- **Restore the macOS and Windows-arm64 release builds.** 0.4.1 shipped without them: a
  repo-wide `rust-toolchain.toml` (added while setting up F-Droid) pinned a Rust channel that
  didn't carry the cross-compile targets the release CI installs, so those two cross-builds
  failed (every other platform, including the Android APK, was unaffected). Removed the pin;
  the Android/F-Droid build installs its targets explicitly instead. No app-behavior change.

## [0.4.1] — 2026-07-06

### Added

- **Summarize query results — count, sum, average, group-by.** The visual query
  builder gains a **∑ summarize** control: with no code, count the matched blocks,
  sum or average a numeric property across them, and/or break the results down by
  page or by a property. Sum/average parse the property as a number and report how
  many rows were skipped (blank or non-numeric). The full result list still renders
  below the summary. (This goes beyond Logseq, which does aggregation only through
  Datalog `:result-transform`.)
- **Switch a query to advanced (Datalog).** The visual query builder gains a
  **⚙ advanced** button that drops a ready-to-edit `[:find … :where …]` template
  with a commented cheat-sheet of every supported clause. Writing Datalog flips the
  query to the advanced engine automatically, and the "ran / ignored" note keeps
  mistakes visible. (EDN `;` comments are now honored, so the cheat-sheet lines
  aren't parsed as filters.)
- **Wider coverage for advanced (Datalog) queries.** The `[:find … :where …]`
  mapper now also understands `(page …)`, `(namespace …)`, `(page-tags …)`,
  `(scheduled)`, `(deadline)`, `(journal)`, and a field-aware `(between …)` —
  matching what the everyday `{{query}}` DSL already supports. Clauses outside the
  supported set are still listed as *ignored* rather than guessed.

- **Camera and voice memo on Android.** The mobile editor toolbar gains a camera
  button (take a photo or pick an existing image — it goes straight into the
  graph's `assets/` and inserts the image) and a mic button that records a voice
  memo (`.m4a`) into `assets/` and drops in an audio player. The mic asks for
  microphone permission on first use and shows a red pulsing stop button while
  recording.

- **Paste a URL over selected text to link it** ([#23](https://github.com/martinkoutecky/tine/issues/23)).
  Select some text, paste a URL, and Tine wraps the selection as a link instead of
  replacing it — `[text](url)` on a Markdown page, `[[url][text]]` on an Org page.
  It's skipped inside code and when the selection is itself a URL (a normal paste
  happens then).
- **One-click copy for code and links** ([#24](https://github.com/martinkoutecky/tine/issues/24)).
  Hovering a fenced code block, an inline `` `code` `` span, or a link now shows a
  small copy button that puts the raw source on the clipboard — the ease-of-life
  the `logseq-copy-code`/`logseq-copy-url` plugins add to Logseq, built in.

## [0.4.0] — 2026-07-06

The headline of 0.4.0 is that **Tine now runs on Android** — a native build that
reads and writes your real Logseq graph on the phone, sharing the same Markdown
files with Logseq over Syncthing. This release also folds in the whole 0.3.x
series (PDF export, task checkboxes, in-page find, time tracking, the theme
gallery, and more).

> **Installing on Android:** the APK is sideloaded and signed with Tine's own key
> (not a Play Store key), so Google Play Protect will warn that it "doesn't
> recognize this developer" — expand the dialog and choose to install anyway
> (some devices ask you to confirm with your fingerprint). That's expected for
> any app from outside the Play Store. Also, if your graph doesn't open on the
> very first attempt, **restart the app and try again** — a known first-launch
> hiccup we're still chasing.

### Added

- **Tine runs on Android.** A native Android build (Tauri v2) opens and edits
  your real Logseq graph. On first run, grant Tine "All files access", then pick
  your graph folder (e.g. your Syncthing-synced notes) — Tine reads and writes
  the same Markdown files as Logseq, so the two coexist on one graph. The file
  watcher runs in poll mode, so external edits (Logseq mobile, Syncthing) appear
  live.
- **Above-keyboard editing toolbar (Android).** While a block is focused, a
  toolbar docks above the keyboard with the keyboard-only actions — outdent /
  indent, move block up / down, soft line break, TODO, date, `[[ ]]` / `(( ))`,
  the slash menu, and hide-keyboard.
- **Android quality-of-life.** A real Tine app icon, an edge-to-edge layout that
  keeps the toolbar clear of the status/navigation bars, a hardware Back button
  that navigates within Tine (exiting only at the root), and mobile-tuned journal
  headers and settings.
- **Signed Android releases, built in CI.** Each tagged release builds a
  release-signed `Tine_<version>_android-arm64.apk` on GitHub Actions (arm64
  devices); the signing key lives only in encrypted CI secrets.
- **Built-in theme gallery.** Settings → Appearance now has one-click Default,
  Nord, Solarized, and Gruvbox cards, each covering both light and dark mode. The
  selected gallery theme is saved through Tine's backend app settings
  (`theme.gallery`), not WebKit localStorage, and applies as a managed
  `#tine-theme` layer before the user's `logseq/custom.css`, so hand-written graph
  CSS still wins.
- **In-page find on normal pages.** `Mod+F` opens a browser-style find bar with
  next/previous navigation, match counts, and non-destructive highlights. Matches
  come from the loaded block model rather than the mounted DOM, so text under
  lazy-rendered or collapsed branches is counted and the target branch is expanded
  before the active hit is scrolled into view.
- **Logseq-compatible time tracking.** Moving tasks into `DOING`/`NOW` clocks in,
  and moving them back to `TODO`/`LATER` or into `DONE` clocks out by writing OG
  `:LOGBOOK:` `CLOCK:` rows. The writer uses Logseq's local timestamp shape,
  English weekday abbreviations, default seconds mode, and the exact `=>  ` span
  spacing; elapsed badges on `DONE`/`TODO`/`LATER` blocks show recent CLOCK rows in
  a tooltip. The feature is gated by `:feature/enable-timetracking?` (default on).
- **Rendered copy is more faithful.** Copy / export → **Rendered** now preserves
  `$…$` / `$$…$$` math delimiters, pre-warms off-screen block refs before copying,
  resolves `{{embed}}`, `{{query}}`, and media/widget macros to sensible text forms,
  and adds a **Resolve refs fully** toggle for multi-line block refs. Query exports
  are capped and visibly marked when truncated; full math-typeset-to-plain-text is
  still tracked separately.
- **Sub-directory scan Phase 2 polish** ([#21](https://github.com/martinkoutecky/tine/issues/21)).
  Sync-conflict and duplicate-day journal scanners now recurse under `pages/` and
  `journals/` through the same page-file walker as the main scan, so nested
  conflict copies are surfaced. The Pages list also disambiguates basename
  collisions only when needed (`foo — client-a/`) and opens file-backed entries by
  graph-relative path, so colliding nested pages save back to their own files
  without creating a flat twin.
- **Logseq `--ls-*` theme CSS mostly works in `custom.css`.** Tine now seeds the
  common OG color variables and routes its own theme tokens back through them, so
  Awesome-Styler-style themes can recolor backgrounds, text, links, borders, bullets,
  selection, marks, and inline code while Tine's default light/dark themes stay
  visually unchanged. This is CSS theme compatibility only, not Logseq plugin support.
- **Pages in sub-directories are now scanned** ([#21](https://github.com/martinkoutecky/tine/issues/21)).
  Like Logseq, Tine walks `pages/` (and `journals/`) **recursively**, so pages filed
  into real sub-folders — e.g. archiving `pages/client-a/…` — appear in the page list
  and are searchable and linkable instead of being invisible. A nested page is keyed by
  its **file name** (`pages/client-a/foo.md` → page `foo`), matching Logseq, and edits
  save back to that file in place. Namespaces (`parent/child`) remain the flat
  `parent___child.md` filename encoding, not real folders — also matching Logseq.
  The file watcher also descends sub-directories now, so a page added in a sub-folder
  (or delivered there by Syncthing) while Tine is open appears live, without a reopen.

## [0.3.5] — 2026-07-05

### Added

- **Export a page to PDF.** Right-click a page title → **Export to PDF…** (or run
  **Export current page to PDF…** from the command palette). A pre-export dialog offers
  **collapsed blocks: expand / keep folded**, **font size**, and **margins**. Tine
  renders the whole page — not just the blocks currently on screen — to a
  self-contained document (the same lsdoc renderer as the HTML export, with images
  inlined as data URIs) and opens your OS print dialog, so you can **Save as PDF**. The
  PDF always prints on a **light** background (whatever your theme), embeds the Inter
  font it uses (so italic/bold render correctly — no garbled synthesized glyphs) and
  turns off `->`/`--` ligatures. No new dependency: it reuses the HTML export plus the
  webview's own print engine. See ADR 0021.
- **Sync-conflict merge.** Syncthing/Dropbox `*.sync-conflict-*` (and Dropbox
  `(conflicted copy)`) files are now kept out of your page list and surfaced under
  Settings → *Backups & recovery* → **Sync conflict copies**. **Review & merge** shows a
  block-by-block diff against the current page — matched by `id::`, then content,
  then first-line similarity — with per-block **keep-current / keep-copy / keep-both**
  and a page-property merge; **Discard copy** trashes it. Merges write through the
  normal (base-revision-guarded, atomic) save path and move the copy to the
  recoverable trash — never auto-merged, never unlinked. See ADR 0020.
- **Page icons on inline references.** A page's `icon::` (emoji/character) now shows
  as a prefix on inline `[[references]]` and `#tags` to it — matching Logseq (Tine
  already showed it on the page title and in the namespace listing). Emoji render as
  Twemoji SVG for WebKitGTK. Icons are fetched batched + cached, so an icon-less graph
  costs one lookup and no re-render.
- **Raw HTML now renders (sanitized).** Inline and block HTML embedded in a note —
  `<ins>`, `<del>`, `<sup>`/`<sub>`, `<kbd>`, `<mark>`, `<abbr>`, `<a>`, a self-closed
  `<img/>`, and small containers — renders live the way Logseq shows it, in both the
  app and the HTML export. It's sanitized to a shared, contract-tested allowlist:
  scripts, event handlers (`onerror=`) and `style` are stripped. (A *bare* `<img>` is
  literal in Logseq too — only a self-closed `<img/>` is raw HTML; and the Markdown
  carets `^x^`/`~x~` aren't sub/superscript in either app.) See ADR 0019,
  [#16](https://github.com/martinkoutecky/tine/issues/16).
- **Load local-file images (opt-in).** A new **Settings → Editing → "Load local-file
  images"** toggle (off by default) lets a raw-HTML `<img>` load an image from an
  absolute path outside the graph — for imported notes that reference local files.
  Read over a gated, image-only IPC; the HTML export never serves local files.
- **HTML export now renders task facets, queries, and embeds.** The static export
  (`public:: true` pages) previously dropped task markers/checkboxes, priorities,
  `SCHEDULED`/`DEADLINE`, and block properties, and left `{{query}}`/`{{embed}}`/
  `{{namespace}}`/`{{video}}` blank. It now renders all of them — queries and embeds
  are resolved against your graph **at publish time** — so a published page matches
  what you see in the app. A new **Feature showcase** page in the demo site exercises
  every page-level feature.
- **Graph switcher in the sidebar.** The active graph's name now shows in the
  sidebar header (under "Tine") as a clickable control → **Open graph…** (native
  folder picker) / **New graph…**. Switching graphs was previously buried in
  Settings; this surfaces it. (You can also start Tine on a specific graph from
  the command line: `tine /path/to/graph`, or `TINE_GRAPH=/path`.) A saved
  recent-graphs list is still to come.
- **Windows ARM64 and Linux ARM64 builds.** Releases now include `aarch64`
  installers for Windows (Surface Pro X, Snapdragon X laptops) and Linux (Asahi,
  Raspberry Pi / SBC) alongside the existing x64 builds — pick the one matching
  your CPU. Linux ARM is built natively; Windows ARM is cross-compiled. (These
  build starting with the next tagged release.)
- **Task checkboxes.** A `TODO`/`DOING`/`NOW`/`LATER`/`WAITING`/… block now shows
  a clickable checkbox in front of it (like Logseq): click it to mark the task
  `DONE` (checked), click again to reopen it (`TODO`, or `LATER` under the "now"
  workflow). A repeating task (`SCHEDULED`/`DEADLINE` with a `+1w`-style repeater)
  rolls forward to its next occurrence instead of closing, matching OG. The marker
  word stays next to the box and still cycles on click. `DONE` shows a checked box;
  `CANCELED`/`CANCELLED` show none (OG parity). Checkboxes also render on tasks in
  Linked References, query results, and embeds.

### Fixed

- **Sidebar "+ New page" button now works.** It was wired to nothing (a dead
  button on every platform) — it now opens the quick switcher, where typing a name
  that doesn't exist offers "Create…". (GH #20.)
- **Deleting an auto-inserted `[[]]` no longer strands `]]`.** With general
  auto-pairing off, typing `[[` still auto-closed to `[[]]` (always-on page-ref
  pairing) but Backspace didn't clean the closer, leaving `]]`. Backspacing between
  the brackets now removes both, matching the always-on insertion. (GH #19.)

## [0.3.4] — 2026-07-04

### Added

- **Settings → Help improve Tine.** A panel that runs Tine's parser (lsdoc)
  against Logseq's own parser (mldoc) on your graph, entirely on your machine, and
  reports where they disagree plus a parse-speed comparison. Divergence snippets are
  **anonymized** (your words replaced, markup structure kept) and **re-verified** to
  still reproduce the divergence before they're shown — so they're safe to paste into
  a bug report. mldoc is loaded only when you press Run (no startup cost); nothing is
  ever uploaded.

### Fixed

- **Priority `[#A]` chip now shows on query and reference results.** A task
  surfaced by a query (or in Linked References / an embed) that was rendered in
  the read-only path dropped its `[#A]`/`[#B]`/`[#C]` priority marker — so a
  `(priority A)` query could list a block without visibly showing its priority,
  while the same block elsewhere showed it. The read-only renderer now draws the
  priority chip, matching the live editor.
- **Scheduled/deadline date picker no longer jumps when paging months.** The
  picker's header (`September 2026 · Scheduled`) was too wide for the popup and
  wrapped to a second line on the longest months, shoving the day grid down a row
  (and back up on shorter months). The popup is a little wider now and the header
  is kept to one line, so paging through months is stable.

## [0.3.3] — 2026-07-04

### Changed

- **Consecutive same-page query results share one heading.** When a query is
  sorted, several results from the same page that land next to each other in the
  order now render under a single page heading, instead of repeating the heading
  once per result. A page whose results fall at different positions in the sort
  (e.g. an A and a C task under a priority sort) still appears at each of those
  positions, and a page's blocks keep their document order under the heading.
- **A block that fails to parse no longer breaks rendering.** The parser is now
  guarded per block: if the WebAssembly parser ever traps on some block, Tine rebuilds
  a fresh parser instance and retries; if that block still traps, it's shown as raw
  text with a subtle marker while every other block renders normally — instead of the
  whole view going blank until restart. (Defense-in-depth: lsdoc v0.4.1 has no known
  trapping input; this guards the unknown.)
- **Parser updated to lsdoc v0.4.1.** Two threads since v0.3.0: (1) a batch of
  edge-case byte-exactness fixes that bring parsing closer to Logseq's own on
  uncommon constructs — Markdown table-separator rules, LaTeX-environment tails,
  definition lists, front matter, footnote definitions, `>>`/nested blockquotes,
  Markdown comments, and inline backslash/backtick residue (so a handful of unusual
  blocks now render exactly as Logseq renders them, where before they differed); and
  (2) more `O(n²)→O(n)` parse-path fixes (raw-HTML tag index, `>`-quote fallback
  reparse, and the Markdown link-label scan), so pathological blocks parse fast.

### Added

- **Sort query results with one click.** The visual query builder's **Sort**
  control now leads with preset buttons — *Newest first / Oldest first*,
  *Priority A→C*, *Page A→Z*, *Deadline*, *Scheduled* — so the common orderings
  need no typing (a free-text field remains for sorting by any other property).
  *Newest first* places results on one timeline: journal pages by the day they
  represent (stable — not the file's modified time), other pages by when the file
  was last modified, so journal-page and ordinary-page todos interleave
  chronologically. These extend Logseq's property-only `(sort-by …)`.
- **Copy/export "Rendered" mode resolves block refs and macros.** Copying or
  exporting in *Rendered* mode now flattens a `((block ref))` to the referenced
  block's text and a user `{{macro}}` to its expansion, instead of the bare uuid or
  the literal `{{…}}` — so the copied text matches what you see. Math stays as TeX
  (which is what selecting rendered KaTeX copies anyway).
- **User `:macros` can expand to real blocks (OG parity).** A `config.edn` macro
  whose template is block-level Markdown — a heading, a list, multiple paragraphs —
  now renders as real nested blocks instead of a flattened inline line. Single-
  paragraph/inline macros still render inline. Unfilled placeholders (`$5` with only
  two args) stay literal, and arguments now come straight from the parser, so a
  quoted argument containing a comma is no longer split in two — all matching Logseq.
- **Headings stay heading-sized while you edit them (OG parity).** Clicking into a
  single-line `#`/`##`/`###…` heading now keeps the editor text at its heading size
  and weight (the `#` markers stay visible at the same size), instead of shrinking to
  body size on focus and jumping back on blur. Multi-line heading blocks edit at body
  size (only the heading's own line is enlarged), matching Logseq's uniline rule.
- **Select text, then wrap it (OG parity).** With text selected in the editor,
  typing `[` twice wraps it as `[[selection]]` and opens the page search seeded
  with those words — so Enter links it to an existing page or creates it (#18);
  `(` twice does the same for a block ref `((selection))`. Emphasis marks wrap a
  selection too: `*`/`~`/`=`/`_` (and the Org markers `/`/`+`/`^`), so a second
  press gives `**bold**`, `~~strike~~`, `==highlight==`. This is always on and
  independent of the opt-in auto-pairing (which only affects the empty-caret case).

### Fixed

- **Clicking a query's collapse arrow toggles it, instead of editing the block.**
  The ▸/▾ arrow — and the other query controls (the title, result-page links,
  table headers) — now run their own action on click and no longer fall through
  into raw-text edit mode of the query block.
- **Collapsed query builders no longer flicker.** On WebKitGTK, moving the pointer
  off the page and back could flash a varying subset of collapsed `{{query}}`
  boxes; each now sits on a stable compositing layer, so the compositor reuses its
  texture instead of re-rasterizing it.
- **Deleting today's journal leaves an empty today.** Right-clicking today in the
  Journals feed and choosing *Delete journal* used to blank the top of the feed;
  it now restores the empty, writable today placeholder — the same one you get on
  reopening the journal — so you can start writing again straight away (#17).

## [0.3.2] — 2026-07-02

### Added

- **Portable Windows build.** Releases now include a `Tine_*_x64-portable.zip` alongside the
  installer — unzip and run `Tine.exe`, no install needed (requires the WebView2 runtime,
  preinstalled on Windows 10/11).

### Changed

- **Parser upgraded to lsdoc v0.3.0.** The parser's `O(n)` single-pass rewrite is
  now vendored in the frontend, with crash fixes for adversarial input,
  parser-owned table alignment in the app, and support for `data:` image links.
- **Click edits, drag selects.** A click on rendered block content opens the
  editor at the clicked character (the position is captured at mouse-down, so
  it stays correct even when the layout shifts as the previously-edited block
  collapses back to its rendered height). A drag selects instead of editing:
  within one block it is a normal text selection of the *rendered* text (copy
  gives the glyphs you see — `→`, `–`); the moment it crosses into another
  block it becomes Tine's block selection. Deterministic by design — the
  behavior depends only on where the pointer went, never on timing (unlike
  Logseq's mousedown-instant-edit). Links, chips, media, and checkboxes keep
  their click behavior.

- **Copy/Export modal: Rendered / Source content toggle** (Rendered is the
  default — plain select-mode copy stays source). Rendered emits the text as
  displayed — typographic glyphs, entity unicode, no markup markers — from the
  parser's AST, honoring the link/tag/property remove options; Source is the
  previous raw-text behavior.

### Fixed

- **Click-to-caret in marked-up blocks.** Clicking rendered Markdown/Org markup
  now maps through lsdoc inline byte spans, so the editor opens at the clicked
  source position instead of falling back to the end of the block. This includes
  text with rendered arrows/dashes (`->` → `→`, `--` → `–`).
- Clicking a block below a focused taller-in-edit block (e.g. one with a
  `DEADLINE:` line) no longer loses the caret entirely.

## [0.3.1] — 2026-07-01

### Added

- **Automatic updates (Windows & Linux).** Tine now checks for a newer version on launch
  and can download and install it in place (Tauri's signed updater); a one-time *“a newer
  Tine is available”* toast appears when an update is found. macOS stays a manual download
  for now (unsigned builds). This is the first release with the updater built in — update
  to 0.3.1 once by hand, and future versions can update themselves.

- **Tab conveniences.** **Reopen the last closed tab** with `Ctrl+Shift+T`, and **cycle
  tabs** with `Ctrl+PgUp` / `Ctrl+PgDn` (all remappable in Settings → Keymap). Reopening a
  page — or relaunching Tine — now **restores each tab's scroll position**.

- **Editor typing polish (opt-in).** Optional **auto-pairing** of brackets and quotes, and
  **“on-type” typographic replacement** (`->`→→, `--`→–, `---`→—) with an Off / on-render /
  on-type switch (Settings → Editor). Inter's `calt` ligatures are turned off so asterisks
  and arrows keep a consistent height while you edit.

### Fixed

- **Up/Down caret navigation.** Arrowing into a `SCHEDULED`/`DEADLINE` bullet that also
  shows up in the journal **agenda** no longer loses the caret: the agenda copy stays
  *rendered* (it no longer steals focus or flips into an editor) while you edit the real
  bullet. Up/Down now also **preserve the caret's column** across blocks, matching Logseq,
  instead of snapping to the start or end of the line.

- **Journal feed navigation.** Pressing Down past the last loaded day pulls in the next
  journal day, and returning to a page loads enough of the feed to **restore your saved
  scroll position**.

- **Clicking into an empty block** no longer nudges it down a couple of pixels.

## [0.3.0] — 2026-06-30

### Added

- **Hover an image → copy / trash** (matches Logseq). Hovering an embedded asset now shows
  a small action bar (top-right): **copy** the image to the clipboard, or **trash** it —
  which removes the `![](…)` reference from the block and moves the file to the recoverable
  trash (`logseq/.tine-trash`), after a confirm. Graph assets only.

- **Native window controls** — Tine's window now fits in on each OS. On **macOS** the
  window gets real rounded corners and traffic-light buttons (a transparent overlay title
  bar) while keeping Tine's compact, single-row layout — no wasted title-bar row. On
  **Linux/Windows** a new Settings → Appearance toggle, *“System title bar & window
  controls”*, switches between Tine's built-in compact controls (default) and your OS's
  native window frame.

- **Spell checking in the editor** (WebKitGTK's native checker). On by default, like
  Logseq: red squiggles while editing, with right-click suggestions and “add to
  dictionary”, using the system `hunspell` dictionaries. **Beyond Logseq:** check
  **multiple languages at once** — Settings → Editor *discovers the dictionaries installed
  on your machine* and offers them as a tick-list (with human-readable names; no locale
  codes to memorize), and every ticked dictionary is checked simultaneously, so a word
  valid in any of them isn’t flagged (bilingual editing). None ticked follows your OS
  locale. The toggle and selection apply **live, without a restart** (Logseq needs a
  relaunch). Install more dictionaries with your package manager (`hunspell-cs`, …) and hit
  Rescan.

- **Richer static HTML export — sidebar + fuzzy full-text search** (closer to Logseq's
  published graphs). Every exported page now carries a persistent **left sidebar** with
  **Favorites** (from `config.edn :favorites`), **Journals**, and **Pages** sections and
  an active-page highlight, plus a **search box** that does **fuzzy full-text** matching
  over block content (vendored Fuse.js, tuned to Logseq's published-search params). Results
  show a page title + snippet and **deep-link to the matching block** (`page.html#anchor`) —
  every exported block now gets a stable anchor for this. The search index and page list are
  embedded as `<script>` globals and read locally (never fetched), so the exported site —
  including search — works **offline / opened straight off disk** (`file://`). Not yet
  included: Logseq's interactive graph view (a separate follow-up).

- **Org-style callouts on Markdown pages.** `#+BEGIN_NOTE / TIP / WARNING / …`
  admonitions now render as colored callouts on `.md` pages, not only `.org` ones
  (on Markdown they were previously mis-read as a stray `#tag`). Both the
  Obsidian-style `> [!NOTE] …` and the org `#+BEGIN_… … #+END_…` forms now render
  as callouts in either file format.

### Changed

- **Block rendering now parses Markdown/Org in-browser via WebAssembly** (the same
  `lsdoc` parser the backend uses, compiled to wasm). Rendering is synchronous, so
  there's **no more first-paint flicker** on opening a page, and the hand-rolled
  TypeScript inline/markdown renderer (~1,300 lines) is gone — one parser now drives
  both the on-disk index and the on-screen render, so they can't drift. No change to
  how anything looks or round-trips.

- **The HTML export renders through the same parser, too.** The static-export
  renderer now consumes lsdoc's canonical HTML skeleton instead of a second,
  hand-rolled Markdown renderer in the exporter — so exported pages match the app:
  code blocks, tables (with column alignment), callouts, and in-block lists all
  render faithfully, kept in lock-step with the live renderer by an anti-drift test.

### Fixed

- **Headings render more like Logseq.** A `# heading` block's larger font now applies to
  the heading's *own* line only — a `> quote` (or table, list, …) continuation in the same
  block renders at normal size again. And the bullet no longer **jumps** when you start a
  heading: while editing, the bullet stays put (the editor is plain-height); it only shifts
  to align with the larger text once rendered.

- **Parser rebuilt and upgraded (now lsdoc v0.2.5).** The Markdown/Org parser was
  re-architected into a proper single-pass parser — an explicit container stack, no
  phase worse than `O(n log n)`, gated byte-exact against Logseq's mldoc — replacing
  the earlier "optimistic" scanner that was quadratic on some inputs. Along the way,
  closer Logseq parity and hardened against
  pathological input. Corrected: lone-`\r`/CRLF left in content (Windows or pasted
  text), blockquote-with-marker text loss, a stray leading `|` being mis-read as a
  table (and inventing phantom block-refs), an org tag backslash-unescape, and an org
  property value mistaken for a page reference. Also fixes multi-second hangs and a
  couple of crashes on adversarial block content (e.g. long `[`/`>` runs). New
  Clojure-hiccup `[:tag …]` nodes render as literal text for now (an edge construct,
  absent from real graphs).

## [0.2.3] — 2026-06-28

### Changed

- **Settings reorganized into clearer categories** (modeled on Logseq's own
  General / Editor / … grouping). New **Editor** tab (file format, link-autocomplete
  default, copy-sub-blocks, strip-collapsed, click-ref-to-zoom) and **Files** tab
  (asset-name format, watch-for-external-edits, orphaned-media cleanup); "Journals
  & tasks" → **Journals** (now also holds first-day-of-week and the duplicate-day
  reconciler); **Backups** is now just snapshots/restore. The asset-name format
  field moved out of "Backups" and its preset/preview layout is tidied.

### Added

- **Expanded audio player.** An ⤢ Expand button on an inline audio embed opens a
  wide, dimmed overlay player: a **waveform scrubber** (click/drag to seek) with
  ±5s / ±15s skip, play/pause, playback speed, and a time read-out. Esc or
  click-away closes. (Replaces the old inline “⇔ Widen” seek-bar toggle.)
- **Configurable asset filenames** (Settings → Backups → *Asset names*). A
  `%`-token template controls how pasted/dragged/imported media is named in
  `assets/`: `%assetname %ext %yyyymmdd %hhmmss` (plus granular `%yyyy %MM %dd
  %HH %mm %ss`). The default is now the **plain original filename** (closest to
  Logseq for dragged files; collisions still get a `_N` suffix); a one-click
  *Date + name* preset reproduces the previous timestamp-prefixed scheme. A
  clipboard paste (no filename) falls back to a timestamp.
- **Selection follows the viewport.** Holding Arrow / Shift+Arrow in multi-block
  selection now scrolls the active end into view as it crosses the top/bottom
  edge (it never recenters while the block is already visible).

### Fixed

- **External media player no longer “opens then closes immediately.”** When Tine
  hands a video/audio file to the OS default player (e.g. VLC) it now scrubs a
  broader set of its own render env vars (`LD_LIBRARY_PATH`, `GST_*`, `GTK_*`,
  `GIO_*`, …) and detaches the child into its own process group with null stdio —
  so the player no longer inherits a broken GL/video context from Tine.
- **Dim-inactive-blocks (`t b`) now actually dims.** The fade previously only
  applied while a block was being edited, so toggling dim — or entering focus
  mode (`t f`), which turns dim on — looked like it did nothing. Dim now applies
  whenever it's on (the surface sits in a calm wash; the line you're editing pops
  to full opacity), and it now also fades the page/journal titles and the
  Scheduled & Deadline agenda, not just block content lines.
- **Accented & non-Latin tags render correctly.** `#café`, `#škola/úkol`, `#中文`
  and the like now render and link with their full name, matching how they're
  indexed — previously the renderer truncated at the first non-ASCII character, so
  `#café` linked to `caf`.
- **Empty `[[]]` is no longer a page reference.** `[[]]` / `#[[]]` stay literal
  text (as in Logseq) instead of creating a blank-named page, so the brackets from
  `[[`-autocomplete don't momentarily add an empty page to the index.

## [0.2.2] — 2026-06-28

### Added

- **Scroll position restored on back/forward.** Navigating away from a long page
  and pressing back (Alt+←) now returns you to where you were scrolled, like a
  browser — and switching tabs restores each tab's scroll too. A new page still
  opens at the top.
- **First-run onboarding + "create a new graph".** Starting Tine with no graph
  configured now shows a **Welcome** screen instead of a blank window: *open an
  existing Logseq graph*, or *create a new graph* scaffolded with a small narrated
  demo — a "Welcome to Tine" tour plus `Features/…` and `Project/…` pages that
  exercise block references, embeds, namespaces and tasks, and walk a newcomer
  through quick-capture (with how to bind the hotkey), slash commands, the command
  palette, the sidebar, PDF annotation and tabs. The new graph is ordinary Logseq
  Markdown (triple-lowbar namespace filenames) — it opens in Logseq too.
- **Block-reference parity round 2.** Right-click an inline `((block ref))` for a
  context menu (open in sidebar / go to block / copy ref / copy embed). The
  per-block references panel now shows each referrer's **ancestor breadcrumb** (like
  OG). In the editor, **`Mod+C` with no text selected copies a reference** to the
  current block. Copying blocks now also puts a **`text/html`** flavor on the
  clipboard (best-effort) so a paste into a rich editor keeps the outline nesting. A
  block embedded via `{{embed ((self))}}` no longer shows its own ref-count badge,
  and a `((non-uuid))` in prose is no longer counted as a reference (both match OG).
  New option (Settings → Journals & tasks): *click a block reference to zoom in*
  (Logseq) vs scroll-to-it-in-place (Tine default).
- **More OG macros.** `{{twitter}}` (alias of `{{tweet}}`), `{{vimeo}}` and
  `{{bilibili}}` (iframe embeds, accept a bare id or a URL), `{{img url [w h]
  [left|right|center]}}` (sized/aligned image), and **user-defined `:macros`** from
  `config.edn` — `{{name a, b}}` substitutes the comma-separated args into the
  template's `$1..$N` placeholders and renders the result as markdown (so a macro can
  expand to `[[links]]`, **bold**, other macros…). `{{youtube-timestamp}}`,
  `{{cloze}}` (degrades to click-to-reveal) and `{{zotero-*}}` render in a degraded
  form and say so (no on-page-player seek / SRS engine / Zotero connector).
- **Video drag-resize + audio "⇔ Widen" toggle.** Video now has the same corner
  resize grip as images (persisted as a `{:width N%}` brace). Audio — which has no
  fullscreen — gets a toggle that stretches the seek bar to the full column for
  precise scrubbing.
- **Image lightbox closes on Esc** (previously click-away only).
- **Linked/Unlinked references in the right sidebar.** Opening a page in the sidebar
  now shows its Linked & Unlinked References sections too, like OG (not just the page
  body).
- **Configurable copy behavior** (Settings → Journals & tasks), with a new
  "Differs from Logseq" row style — an amber badge + a one-line "Logseq behavior"
  note + a "↩ Match Logseq" button — for options whose Tine default intentionally
  diverges from Logseq:
  - *Copy a parent block's sub-blocks* — **default OFF** (Tine copies only the
    blocks you actually selected; selecting just a parent no longer drags its whole
    tree into the clipboard). Turn ON for Logseq's "always copy the sub-tree".
  - *Strip `collapsed::` when copying* — **default ON** (Tine drops this view-state
    property from copied text; `id::` is always stripped too). Turn OFF to match
    Logseq, which keeps `collapsed::`.

### Changed

- **Asset filenames are now `yyyymmdd-hhmmss-name`** (timestamp first, human-readable),
  so a plain name-sort in `assets/` is also chronological. (Was `name_yyyymmddhhmmss`.)
- **Inline block refs are link-styled, not a grey chip.** They keep the full-strength
  text colour with a thin accent-coloured underline and a link-coloured hover (OG's
  `.block-ref`), instead of the previous grey-text-on-grey-fill that was easy to miss.

### Fixed

- **Copy/cut no longer leaks `id::` into pasted text.** A referenced block carries an
  `id::` property; OG strips it when copying to the clipboard and now Tine does too.
  (The `id::` stays in the file — opening a block in the sidebar/new tab/zoom still
  stamps one so those spots survive a restart — it's just removed from the clipboard
  copy, exactly like Logseq.) Quick-capture keeps `id::` (it writes to a file).
- **Left sidebar "All pages" works on large graphs.** The page-count and the
  expandable list keyed off a one-shot fetch that raced a slow-loading graph and never
  retried; it now refetches when the graph finishes loading.

- **Namespace pages match OG.** The `{{namespace}}` macro now renders the bold
  **"Namespace"** label + root link header (then the bulleted descendant tree), and
  every non-journal page that's part of a namespace gets OG's automatic
  **"Hierarchy"** section below its blocks — a bulleted list with **one breadcrumb
  row per namespace level** (`[[Formula1]] / [[2026]] / …`), each segment a link to
  its cumulative path. Intermediate levels are synthesized, so a namespace with no
  file of its own (e.g. `Formula1/2025` when only `Formula1/2025/…` exists) still
  gets its own row — like OG's recursive listing. Replaces the earlier non-OG
  "Namespace (direct children)" list.
- **Page `icon::` is hidden from the property list** (it's shown as the title icon),
  matching OG.

- **Per-block reference count + referrers panel.** A block that's referenced
  elsewhere now shows a small count badge to its right (matching Logseq): click it
  to expand the list of blocks that reference it (grouped by page, same-page
  referrers included), or shift-click to open the block in the right sidebar. The
  count covers bare `((id))`, labeled `[text](((id)))`, and `{{embed ((id))}}`
  references. (Like the page-level linked references, it refreshes when the graph
  changes, not on every keystroke.)

### Fixed

- **“Copy image” from the image viewer works now.** Click an image to open it,
  then right-click → **Copy image** (or the **Copy** button) to put it on the OS
  clipboard. WebKitGTK's *native* right-click "Copy Image" doesn't actually
  populate the clipboard (paste yielded nothing); Tine now encodes the image and
  writes it through the Rust clipboard path instead.

- **The pinned-tab pin is back (the red 📌).** Bundling a color-emoji *font* made
  WebKitGTK paint the `📌` as a blank glyph (an empty gap on pinned tabs); emoji
  now render as Twemoji SVG images, so the red pushpin shows everywhere again.
- **Labeled block references resolve.** The `[label](((block-id)))` form — a link
  whose target is a block — now renders as a clickable block reference showing
  *label* (and navigates to the block, with a hover preview), instead of a dead
  link that tried to open `((id))` as a URL. The bare `((id))` form already
  worked; this is the labeled variant Logseq writes for *"copy as link"*.
- **Clicking a block reference jumps to the block.** A block ref now scrolls to
  and briefly highlights the referenced block (even when it's on the *same* page,
  where it previously appeared to do nothing) instead of only opening the page.
  **Shift-click** opens the referenced block in the right sidebar.
- **Block references export correctly.** The static HTML export now resolves
  `((block ref))`s (bare and `[label](((id)))`) to a link to the target block's
  anchor on its exported page, with the block's text/label — instead of the old
  broken `publish/((5cfb…` link with a stray `))`. Unresolved refs render as plain
  text, never a broken link. (The export parser is now paren-balanced too.)
- **Inline link/image targets are paren-balanced.** The `[..](..)` / `![..](..)`
  parser now counts parentheses when reading the target, so a URL that itself
  contains parentheses is captured whole — fixing not just block-ref links but
  any link/image whose URL has a `(`, e.g. `…/wiki/Foo_(bar)` or `img_(1).png`.
- **Math renders in the HTML export.** Exported pages now load KaTeX (and mhchem
  for `\ce{…}`) and wrap `$…$` / `$$…$$` as `\(…\)` / `\[…\]`, so equations
  typeset client-side instead of showing raw TeX. (Typesetting fetches KaTeX from
  a CDN, so it needs a network connection when the page is viewed.)

### Added

- **`{{namespace X}}` macro.** Renders the full nested descendant tree of a
  namespace (like Logseq), each page showing its `icon::`. Previously it was
  printed as literal text.
- **Page icons.** A page's `icon::` property now renders as an icon next to the
  page title and beside each page in the `{{namespace}}` tree, matching Logseq.
- **Emoji render everywhere (Twemoji SVGs).** Emoji — page `icon::`s, emoji in
  notes — now render as bundled **Twemoji SVG images** instead of relying on an
  emoji *font*. WebKitGTK paints a color-emoji webfont as a blank glyph (page
  icons showed as empty gaps), but an `<img>` renders in every engine. The SVGs
  are bundled locally, so it works offline.

### Fixed

- **Dark theme: native form controls follow the theme** (`color-scheme`), so the
  number-input spinners (e.g. *Carry last N days*, the agenda window) are dark in
  dark mode instead of white.
- **“Open in external player” works for video, not just audio.** Tine launched
  the OS player inheriting the environment it sets for its *own* WebKitGTK
  rendering (`LD_PRELOAD`, `WEBKIT_DISABLE_*`, `GDK_BACKEND`); under those a
  player’s video output could fail — e.g. VLC opened and closed immediately —
  while audio (no video output) was unaffected. The external opener now runs
  with those variables scrubbed.

### Added

- **Configurable `[[`/`#` autocomplete default.** Settings → *Journals & tasks* →
  **Link autocomplete default**: ON makes Enter **link the first match**; OFF
  (default, matching Logseq) makes Enter **create a new page/tag** unless an exact
  match exists. The other options stay one arrow-key away either way.

## [0.2.1] — 2026-06-27

A maintenance release: **namespaces round-trip with Logseq's default filename
format**, **graph switching fully resets the workspace**, **images are
drag-resizable**, and a batch of editor/sidebar/quick-capture fixes.

### Added

- **Drag-to-resize images.** Hover an image and drag the corner grip to resize
  it. The width is stored as a **percentage of the column** (so it stays right
  when the window or sidebar width changes) using Logseq's own image-metadata
  brace — `![](img){:width "40%"}` — written as a quoted EDN string so the same
  file renders at that width in Logseq too. (Logseq's own resize writes raw
  pixels; both round-trip.)
- **Quick-capture: optional page title.** The capture window now has a page-title
  field at the top — fill it to file the capture as a **new page**, leave it empty
  to **append to today's journal**. The "…to submit" hint shows your actual
  configured shortcut.
- **Sidebars are remembered across launches.** The left/right sidebar open/closed
  state and the right sidebar's items now persist (in the session file, since
  WebKitGTK doesn't keep localStorage), so Tine reopens exactly as you left it.
- **`[[` auto-closes its brackets** (`[[` → `[[]]`, caret between) like Logseq,
  and typing the closing `]]` types through them so you never end up with `]]]]`.
- **Open media in the default player.** Inline video/audio now has an
  always-available "open externally" button (shown on hover) — for when WebKit
  renders the player but can't actually decode the file.
- **Startup debug mode.** Run `TINE_DEBUG=1 tine` (or `tine --debug`) to write a
  timestamped startup trace — environment, milestones, panics (with backtrace),
  and the frontend's own boot/errors — to a file (default `/tmp/tine-debug.log`).
  Makes diagnosing a "won't start" report a single round-trip. See the README.
- **Software-rendering warning.** If Tine detects it's painting on the CPU
  (GPU acceleration unavailable — most often an AppImage whose bundled graphics
  libraries don't match your system), it shows a banner explaining why scrolling
  may feel slow and how to get the fast path back. Speed is the whole point; a
  silent fallback shouldn't read as "Tine is slow."
- **Smooth scrolling (experimental, opt-in).** Settings → Appearance →
  *Smooth scrolling* animates the journal feed to smooth out WebKitGTK's stepped
  mouse-wheel jumps. Off by default; a feel experiment, easy to switch back off.

### Changed

- **`/priority` now leaves a trailing space** so the next word or `/command`
  flows without manually adding one. The convenience space is never saved
  (trailing whitespace is trimmed, matching Logseq).

### Fixed

- **Namespaces round-trip with Logseq's default filename format.** Tine now
  honors `:file/name-format`: a graph without that key (Logseq's `:legacy`
  default) encodes the namespace `/` as `%2F`, and `:triple-lowbar` graphs use
  `___`. Before, Tine always used `___` and never decoded `%2F`, so a namespace
  page created in Logseq on a legacy graph showed up as a literal `a%2Fb` page
  (and vice-versa). Both formats now read and write the way Logseq does.
- **Switching graphs fully resets the workspace.** Opening a different graph now
  closes the previous graph's tabs (back to a fresh Journals tab) and clears its
  recents and right-sidebar items, so stale pages from the old graph no longer
  linger in tabs or the quick switcher — matching Logseq, which keeps one graph
  open at a time.
- **Quick-capture window is no longer too tall.** Its auto-grow is now capped at
  half the screen height (was 80%); short captures still size to their content.
- **Backspace no longer eats the space before a word.** Deleting the last letter
  of a word kept removing the preceding space too (so you had to retype it);
  the editor now keeps the trailing space while you type and only trims it on
  save, matching Logseq.
- **Sidebar editing.** The caret no longer vanishes after pressing Enter in a
  right-sidebar block (it stays in the surface you're editing), and the
  `[[`/`#`/`/` autocomplete dropdown is no longer clipped by the sidebar — it now
  renders above everything.
- **Click anywhere on a block row** — including the empty space beside or below a
  short line — now reliably places the caret in that block.

## [0.2.0] — 2026-06-26

The big one: **Tine now opens, renders, and edits Org-mode graphs**, gets real
**in-block lists & checklists**, learns to **embed video/audio and manage media**,
and handles **custom journal date formats** — on top of a round of data-safety and
performance hardening. Everything still round-trips your plain files; Tine never
takes over your graph.

### Added

- **Org-mode support.** Open, render, and edit `.org` pages and journals:
  headlines as blocks; org inline syntax (`*bold*`, `/italic/`, `_underline_`,
  `~code~`, `[[target][desc]]`); TODO markers; `#+BEGIN_SRC`/`QUOTE` blocks; org
  tables; `#+` page directives; inline timestamps; and admonitions/callouts.
  Mixed `.md` + `.org` graphs work, and the **File format** setting
  (`:preferred-format`) chooses what new pages/journals are created in. An `.org`
  file is only ever rewritten when Tine can reproduce it **byte-for-byte** —
  anything it can't round-trip loads **read-only**, so it can never corrupt an
  org graph.
- **In-block Markdown lists & checklists.** OG-faithful `-`/`*`/`+` bullets and
  `1.` numbered lists *inside* a block, plus GFM `[ ]`/`[x]` checkboxes that are
  distinct from TODO tasks. Caret-context editing (Enter continues the list,
  re-indents, etc.), and numbered lists that number the block itself the way
  Logseq does — with the `logseq.order-list-type` property kept invisible.
- **Video & audio embeds.** Insert media as assets with an inline player that
  **falls back to a click-to-open chip** when the platform lacks the codec
  (common on Linux/WebKitGTK).
- **Drag-and-drop files.** Drop files from your OS file manager onto a block to
  insert them as assets.
- **Media management.** Instant feedback when pasting an image; an
  **orphaned-media** scanner (Settings → Backups) that finds `assets/` files no
  block references and moves them to a recoverable trash (clickable names, file
  dates, empty-trash button). New assets get human-readable, timestamped names.
- **Custom journal date formats.** Tine now reads `:journal/file-name-format` and
  `:journal/page-title-format`, so graphs that previously *"wouldn't load"* (e.g.
  `dd-MM-yyyy`, `yyyy-MM-dd`, `yyyyMMdd`) open correctly; the display-title format
  is pickable in Settings → *Journals & tasks*.
- **Duplicate-day reconcile.** If two files resolve to the same day (e.g. a
  `2026_06_26.org` plus a title-named `Friday, 26-06-2026.org` left over from a
  date-format change), Tine keeps **both** rather than silently dropping one, and
  Settings → Backups → **Duplicate journal days** lets you reach each file:
  **Open** it (editable, saves back to itself), **Merge** a stray into the
  canonical day, **Rename** it to a normal page, or **Trash** the redundant one.
- **Calculator block.** An OG-style live, in-place calc block.
- **Sticky, closable toasts.** Notifications that need attention stay until you
  dismiss them.

### Changed

- The **agenda** (Scheduled & Deadline in the journal) hides `DONE`/`CANCELED`
  items, matching Logseq.
- `SCHEDULED:`/`DEADLINE:` are now detected **anywhere in a block**, not only on
  the first line — so the badge renders and agenda queries match either way.

### Fixed

- **Rename is transactional and complete.** A page rename + every
  `[[ref]]`/`#tag`/`tags::`/namespace rewrite across the graph commits
  all-or-nothing (re-checking each file just before writing, rolling back on
  conflict), handles self-references, and **leaves refs inside code fences and
  bare URLs alone**. Org `[[file:…][desc]]` link targets are rewritten too.
- Context-menu **"Rename page"** now works (the WebKitGTK prompt was a silent
  no-op).
- **CRLF line endings round-trip** — editing a Windows-authored file no longer
  flips every line and churns Syncthing diffs.
- **Linux AppImage**: a Wayland EGL crash is auto-fixed at launch (no manual
  `LD_PRELOAD` needed).
- Several editor caret/selection fixes (multi-line Shift+Down block selection,
  click-to-caret position, within-block Shift+Right).
- Removed the per-file confirm when trashing media (it's recoverable and
  batch-friendly).

### Reliability & performance

- A data-safety audit pass closed concurrency and round-trip issues across the
  rename, derived-result cache, and org write paths; Tine **never silently
  overwrites a file that changed on disk** — it surfaces a conflict instead.
- Inline parsing rewritten to be linear (was O(n²) on big blocks); the page cache
  and derived results are now `Arc`-shared; query/backlink invalidation is scoped
  to the pages that actually changed; per-block search/reference projections are
  memoized; and the launch backup is staggered off first-paint I/O.

### Notes

- macOS and Windows installers are currently **unsigned** — on macOS right-click →
  Open; on Windows choose *More info → Run anyway*.

[Unreleased]: https://github.com/martinkoutecky/tine/compare/v0.9.0-beta.1...HEAD
[0.9.0-beta.1]: https://github.com/martinkoutecky/tine/compare/v0.8.2...v0.9.0-beta.1
[0.8.2]: https://github.com/martinkoutecky/tine/compare/v0.8.1...v0.8.2
[0.8.1]: https://github.com/martinkoutecky/tine/compare/v0.8.0...v0.8.1
[0.6.98]: https://github.com/martinkoutecky/tine/compare/v0.6.97...v0.6.98
[0.6.90]: https://github.com/martinkoutecky/tine/compare/v0.6.5...v0.6.90
[0.6.0]: https://github.com/martinkoutecky/tine/compare/v0.5.10...v0.6.0
[0.5.10]: https://github.com/martinkoutecky/tine/compare/v0.5.9...v0.5.10
[0.5.9]: https://github.com/martinkoutecky/tine/compare/v0.5.8...v0.5.9
[0.5.8]: https://github.com/martinkoutecky/tine/compare/v0.5.7...v0.5.8
[0.5.7]: https://github.com/martinkoutecky/tine/compare/v0.5.6...v0.5.7
[0.5.6]: https://github.com/martinkoutecky/tine/compare/v0.5.5...v0.5.6
[0.5.5]: https://github.com/martinkoutecky/tine/compare/v0.5.4...v0.5.5
[0.5.4]: https://github.com/martinkoutecky/tine/compare/v0.5.3...v0.5.4
[0.5.3]: https://github.com/martinkoutecky/tine/compare/v0.5.2...v0.5.3
[0.5.2]: https://github.com/martinkoutecky/tine/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/martinkoutecky/tine/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/martinkoutecky/tine/compare/v0.4.7...v0.5.0
[0.4.7]: https://github.com/martinkoutecky/tine/compare/v0.4.6...v0.4.7
[0.4.6]: https://github.com/martinkoutecky/tine/compare/v0.4.5...v0.4.6
[0.4.5]: https://github.com/martinkoutecky/tine/compare/v0.4.4...v0.4.5
[0.4.4]: https://github.com/martinkoutecky/tine/compare/v0.4.3...v0.4.4
[0.4.3]: https://github.com/martinkoutecky/tine/compare/v0.4.2...v0.4.3
[0.4.2]: https://github.com/martinkoutecky/tine/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/martinkoutecky/tine/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/martinkoutecky/tine/compare/v0.3.5...v0.4.0
[0.3.5]: https://github.com/martinkoutecky/tine/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/martinkoutecky/tine/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/martinkoutecky/tine/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/martinkoutecky/tine/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/martinkoutecky/tine/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/martinkoutecky/tine/compare/v0.2.3...v0.3.0
[0.2.3]: https://github.com/martinkoutecky/tine/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/martinkoutecky/tine/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/martinkoutecky/tine/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/martinkoutecky/tine/releases/tag/v0.2.0
[0.1.0]: https://github.com/martinkoutecky/tine/releases/tag/v0.1.0
