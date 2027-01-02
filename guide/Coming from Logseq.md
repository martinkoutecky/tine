icon:: 📂

- # Coming from Logseq
- Tine opens Logseq's file-based graph folder (by default `pages/`, `journals/`, `assets/`, and `logseq/config.edn`), in both Markdown and Org.
- ## Habits that work the same
	- Links `[[Page]]`, tags `#tag`, namespaces `Project/Plan`, block references `((<block-id>))`, embeds `{{embed [[Page]]}}` and `{{embed ((<block-id>))}}`, and templates (`template::` in Markdown, `:template:` in Org).
	- Search with `Ctrl+K`, all commands with `Ctrl+Shift+P`, task cycling with `Ctrl+Enter`, and Settings with `Ctrl+,`.
	- Two-letter shortcuts work after pressing `Escape` once (when typing in a block), without a space: `g` `j` for today, `g` `a` for All pages, `t` `l` and `t` `r` for the sidebars, `t` `d` for document mode, `t` `o` for collapsing, and `t` `s` for Settings.
	- Internal links: click opens here, middle-click or `Ctrl+click` (`Cmd+click` on macOS) opens a background tab, `Shift+click` opens in the right sidebar, and `Ctrl+Shift+click` (`Cmd+Shift+click` on macOS) opens in the other split.
	- Recorded shortcuts in `:shortcuts` of `logseq/config.edn` are read; record your own under **Keyboard shortcuts** in Settings.
	- Logseq simple queries `{{query ...}}` and supported `BEGIN_QUERY` blocks run directly; unsupported advanced clauses say so by name instead of failing silently.
- ## Differences worth knowing
	- **Properties:** Markdown uses `name:: value` (at the top of the file for page properties, without a `- ` bullet). Org uses `#+name: value` at the top of the file and `:PROPERTIES:` drawers on blocks (including `:ID:` and `:template:`).
	- **Settings** mark clearly which choices live in `logseq/config.edn` (and travel with the graph) and which belong only to this device.
	- **Favorites** use `:favorites` in `logseq/config.edn` by default. You can switch to a Tine favorites page (stored under `:tine/favorites-page`) to group them under headings, and switch back any time.
	- **Built into Tine:** kept search tabs, Tine's own `{{tine-query ...}}` syntax, live `calc` blocks, per-page older versions, splits right and down, and the `tine-next` command line.
	- **Not built yet in this version:** plugins, Git sync UI, comments, highlights in PDFs, new and removed rows and columns in tables, boards and grids, export of a whole graph, text size and font settings, and mobile apps. See [[Guide/What Tine can do]] for what is ready now.
- Back to [[Guide]].
