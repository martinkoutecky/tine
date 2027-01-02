icon:: 🔗

- # Links, tags, references, and templates
- Write `[[Page name]]` or `#tag` to link to any page. Typing `[[` or `#` offers matching pages; a missing page looks lighter and gets no file until you write on it or create it explicitly.
- Open links by keyboard with `Ctrl+O` (here) or `Ctrl+Shift+O` (in the right sidebar). Turn on short names in Settings to shorten nested names while keeping enough parent parts to tell pages apart.
- ## Block references and embeds
	- Every block can get a lasting UUID (`id::` in Markdown, `:ID:` in Org, hidden while you read). Copy a reference from a block's menu or copy an embed with `Ctrl+E` to paste `((<block-id>))` or `{{embed ((<block-id>))}}`.
	- Referenced source block #guide-demo
	  id:: 67740000-0000-4000-8000-000000000001
		- Child inside the referenced block
	- Block reference (shows the live first line): ((67740000-0000-4000-8000-000000000001))
	- Embed of the same block (shows the block and its children, editable in place):
	- {{embed ((67740000-0000-4000-8000-000000000001))}}
- ## Properties and templates
	- Add facts to a block or page as `name:: value` in Markdown (or `:PROPERTIES:` drawers / `#+name: value` in Org). Type `::` for property names and values already used in your graph.
	- Sample block with properties
	  status:: active
	  rating:: 5
	- Make any block a template via **Make a template…** in the block menu, and insert a template with `/Template` (or `Ctrl+Shift+P`). Placeholders `<% today %>`, `<% tomorrow %>`, `<% yesterday %>`, `<% time %>`, and `<% current page %>` fill in when inserted.
	- Guide Note
	  template:: Guide Note
		- Written on <% today %> from <% current page %>
- ## Renaming, deleting, and linked references
	- Click a page's title or run **Rename page…** to rename it; links, tags, embeds, aliases, namespaces, favorites, your home page, and page names in queries follow, and one Undo (`Ctrl+Z`) takes it back. Renaming onto an existing page of the same format offers to merge them.
	- Deleting a page moves its file to `logseq/.recycle`. Restore it with `Ctrl+Z` or **Deleted pages and files…**.
	- Under every page, **Linked references** lists blocks on other pages that link to it, editable in place and filterable.
	- Below them, **Unlinked References** lists where the page's name stands as mere words; one press makes such words a link.
	- **Copy page link for other programs** and **Copy link to block** give a `tine://` link. This version does not yet make your system open such links by itself; `tine-next "tine://…"` does.
- Back to [[Guide]].
