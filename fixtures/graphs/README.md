# Whole graphs

Made-up graphs as they lie on disk. Spec chapters 13 (files and names), 04, 05, 06 and 11.

| Folder | What it shows |
|---|---|
| `notebook/` | Markdown: namespaces written `___`, aliases, percent-escaped names, a `title::`, block references and embeds, properties in their forms, drawers, tasks with time records and repeaters, templates, queries, a favorites page, hidden files, a richly commented `config.edn` with default queries. |
| `org-notes/` | Org: page properties, property drawers, headline tags, dates, time record, `id:` links, source and quote blocks, queries. |
| `old-mixed/` | The older name format (`%2F`, a dot meaning `/`), own folder names, own date formats, Markdown and Org together, a day written among the pages, a file at the top of the graph. |
| `odd-files/` | Odd but legal: no bullets, CRLF, byte order mark, spaces for indentation, tabs inside text, sixty levels, many scripts, names with punctuation and emoji, composed and decomposed accents, empty and header-only files, an unclosed fence, broken HTML, two blocks with one id, conflict copies, a symbolic link and other files that are not pages, and a page whose name has a sync mark without a date. |
| `research/` | PDF highlights as Logseq stores them (`assets/<name>.edn`, `hls__` pages in Markdown and Org, an area picture), fields Tine does not know, comments on a block. |
| `config-states/` | Not a graph: `logseq/config.edn` in many states, with the values that are then in force (`expected.json`). `read_only` and `can_publish` stand only where they differ from a graph that opens normally. |

`<graph>.expected.json` beside each graph lists its pages (file, name, format, day for journals) and the files that are
not pages. It is not part of the graph. Names that exist only because something links to them are not listed.
The bytes matter (CRLF, byte order mark, missing final newline): copy the files as they are.
