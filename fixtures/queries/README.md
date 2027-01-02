# Queries

Spec chapter 08. `graph/` is one small graph; `simple.json`, `advanced.json` and `tine.json` are Logseq's simple
queries, Logseq's advanced ones and Tine's own language, with what each must find in it. The local day is `today`.
Each query stands in an otherwise empty block on a page that is not one of the graph's.

- `blocks`: the results in their order (journal days newest first, then pages by name, outline order within a page).
  A block is named by its page and first line. `inside` lists matching blocks directly under a result: they match, and
  show within it instead of on their own. Children that do not match are shown as usual and are not listed. What stands before a page's first bullet is a block
  of that page too: it is named by its first line and comes first.
- `pages`: page results, in any order.
- `refused_naming`: no results, and a reason that names this part.
- `ignored`: conditions that are marked as not run; the rest of the query answers.
- `any_of` with `how_many`: that many of these, chosen at random.
