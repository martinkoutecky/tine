# Dates and repetition

Spec chapters 06, 08 and 13.

| File | What it shows |
|---|---|
| `journal-title-formats.json` | Logseq's formats of journal titles, each with the titles of four days. |
| `ordinals.json` | The day numbers written by `do`. |
| `link-to-day.json` | Which day a `[[link]]` reaches under a title format; `null`: it is no day, only a page. |
| `unusable-title-formats.json` | Formats that cannot name a day, and what is used instead. |
| `repeaters.json` | A repeating task before, what is done, and the first line and date lines after. `record` is the line the time record gets; the `:LOGBOOK:` drawer around it is not in `after`. Without `record`, no line is added. |
| `relative-days.json` | Relative days in queries, seen from one fixed today. |
