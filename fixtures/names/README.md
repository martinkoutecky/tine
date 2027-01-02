# Page names and files

Spec chapters 13 ("File names and page names"), 04, 11 and 12.

| File | What it shows |
|---|---|
| `name-to-file.json` | The file stem written for a page name, in Logseq's newer format (`:file/name-format :triple-lowbar`) and in the older one. |
| `file-to-name.json` | The page name a file stem means in each format. |
| `which-file.json` | Several files (or names, aliases, `title::`) and the file a name opens; `null`: none of them. |
| `which-files-are-pages.json` | Paths that are pages and paths that are not, with a `:hidden` setting. A conflict copy carries a sync tool's mark and its date; the same words without a date make an ordinary page. |
| `pdf-to-highlights-page.json` | From a PDF in `assets/` to its highlight file and page. |
| `links-and-tags.json` | How a name is written as a link and as a tag. |
