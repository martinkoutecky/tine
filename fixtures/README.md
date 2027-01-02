# Example files

Made-up files and the exact results that Logseq, other programs and scripts depend on. The specification is in
`spec/`; where a file here and the specification disagree, the specification is right.

| Folder | What it holds | Chapters |
|---|---|---|
| `graphs/` | Whole graphs and `config.edn` in several states. | 04, 05, 06, 11, 13 |
| `round-trip/` | Files that must not change, and one small edit at a time. | 02, 05, 06, 12, 13 |
| `names/` | Page names and file names; which file a name opens. | 04, 11, 12, 13 |
| `dates/` | Journal titles, links to days, repetition, relative days. | 06, 08, 13 |
| `queries/` | One graph; simple, advanced and Tine's queries with their results. | 08 |
| `formulas/` | Formulas, filters, column totals, the calculator. | 03, 09 |
| `calculator/` | More of the calculator: what surprises, by Logseq's own rules. | 03 |
| `code-colours/` | Languages by the name behind the fence; which stretch of code is what. | 03 |
| `pinyin/` | Chinese names found by their sound, and the table of readings. | 07 |
| `export/` | Clipboard, capture, set-aside file names, links into Tine. | 02, 09, 12, 15 |
| `cli/` | Commands, their exit codes, output and effect on files. | 16 |
| `make-large-graph.py` | `python3 make-large-graph.py OUT --pages N --seed S` writes a large graph. | 20 |

Bytes matter: line endings, byte order marks and missing final newlines are part of the examples
(`.gitattributes` keeps Git from changing them). Everything that stands in `<CAPITALS>` is a value that may differ
from run to run.
