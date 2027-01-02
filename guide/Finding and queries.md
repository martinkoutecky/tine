icon:: 🔎

- # Finding and queries
- ## Search box and kept search tabs
	- Press `Ctrl+K` to search pages, days, aliases, blocks, properties, and commands (leave it empty to see recent pages). Press `Ctrl+Shift+K` to search only the current page.
	- Combine terms in any order: `"exact phrase"` for a phrase, `-word` to exclude, `this OR that` for either. Case is ignored; accents are ignored unless you turn on "Accents count in search" in Settings.
	- When a search finds results (in All or Blocks), pick the last line (**Keep as a search tab**) — or run **New search tab** — to keep it open, refine fields, or save it as a live page.
	- Note: `content match` in kept searches and queries skips other query blocks so saved searches do not match one another; `Ctrl+K` searches visible block text including query blocks (skipping hidden lines like `id::`).
	- Press `Ctrl+F` to find on open pages, `Ctrl+H` to find and replace, `Ctrl+G` or `F3` for the next match. Collapsed blocks open for matches and collapse back when you close the bar unless you replaced text inside them.
	- Press `Escape` first, then `g` `a` for All pages (filter, sort by name, last change, or link count, toggle days or namespace tree). Press `Ctrl+Shift+F` to favorite a page.
- ## Live queries
	- Simple Logseq query (open tasks tagged `#guide-task`):
	- {{query (and (task TODO DOING) [[guide-task]])}}
	- Tine's own query language (`tine-query`, matching `TODO` blocks whose text contains `outline`):
	- {{tine-query @block and task = 'TODO' and content like '%outline%'}}
	- In `tine-query`, `%` in `like` matches any characters, while `_` stays a plain underscore (unlike SQL).
	- Tine query on properties (`rating >= 4`):
	- {{tine-query @block and prop('rating') >= 4}}
	- Logseq advanced query (`BEGIN_QUERY`, finding `DONE` tasks):
	- #+BEGIN_QUERY
	  {:title "Done in Guide"
	   :query [:find (pull ?b [*])
	           :where (task ?b #{"DONE"})]}
	  #+END_QUERY
	- Click a query's menu button to switch between List, Table, and Excerpts, or to sort, group, total, sample, or copy results.
	- **Formulas and filter…** in the same menu adds columns that are worked out from others, and leaves out rows. **Publish as a website…** there makes a website of the pages on which the query finds something.
- Back to [[Guide]].
