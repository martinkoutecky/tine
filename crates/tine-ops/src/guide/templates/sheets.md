icon:: ▦

- # Sheets
	- Sheets turn ordinary outline branches into 2-D views — tables, boards, and grids. The same file still opens in Logseq as nested bullets with harmless `tine.*` properties.
	- Wide Markdown and Org tables use the free space around the text column first, then wrap cell text to fit the pane. Only content that cannot wrap, such as a very long unbroken token or an oversized image, scrolls horizontally inside the table. Short tables keep their usual width. Sheet tables use free pane space and scroll horizontally only when wider than the pane; tables inside a sheet cell stay within that cell. A table in a query box or a sidebar item never leaves its box. Numbers stay on one line.
	- This page starts with the easiest path — viewing bullets you already have — and shows fields, formulas, and grids after.
- ## Start from bullets you already have
	- Sheets never move your data: rows are child bullets, columns are their properties, cards are child bullets. Nothing is converted or copied.
	- Right-click a parent bullet and choose **Show children as → Grid** or **Tine table** — or type `/Grid`, `/Tine table`, or `/Board` on that block.
	- What Tine writes: plain block properties such as `tine.view:: table` on the view-owning block. Editing a sheet cell writes back into the underlying bullet, so the outline and the sheet always agree.
	- When a row has no matching property, a declared column with spaces in its name uses a hyphenated key. For example, `Due Date` adds `due-date::` in Markdown or `:due-date:` in an Org property drawer. The column still reads `Due Date`. If the row's format cannot carry the key, Tine shows a notice and leaves the row unchanged.
	- Formula columns derive values live (the *Typed reading list* below computes `effort` from `rating`); derived values are shown, never written onto the rows.
- ## Positional grid
  tine.view:: grid
  tine.header:: true
  tine.col-widths:: 0=140;1=130;2=220
	-
		- Area
		- Owner
		- Notes
	-
		- Spec
		  background-color:: yellow
		- Martin
		- Nested sub-grid
		  tine.view:: grid
			-
				- Risk
				- Mitigation
			-
				- Scope drift
				- Keep v1 narrow
	-
		- Build
		- Codex
		- Ragged rows are fine
	-
		- Empty middle cell
		-
		- Still round-trips
- ### Create one yourself — grid
	- 1. On an empty block, type `/Grid` and pick **Grid**. Tine seeds one editable cell — just start typing.
	- 2. Grow it by its **edges**: hover the grid and click the **`+`** on the right edge for a new column, or the **`+`** on the bottom edge for a new row. Drag row or cell bullets to reshape it; the grid follows the tree.
	- 3. Already have an outline? Right-click its parent bullet and choose **Show children as → Grid** (or run `/Grid` on that block) to turn the existing bullets into a grid in place.
	- 4. What you should see: a live grid whose cells are still ordinary Logseq bullets.
	- 5. Under the hood: the block just carries `tine.view:: grid` (plus optional `tine.header:: true` for a label row and `tine.col-widths::`). You never have to type those by hand.
- ### Turn a Markdown table into a grid
	- A grid cell is a block, so it can hold an outline; a cell of a Markdown table cannot. Your Markdown tables stay as they are unless you convert them.
	- 1. Type `/Markdown table` on a block and fill in the cells, or use a table you already have.
	- 2. On that block, choose **Turn into a grid** from the `/` menu or from the bullet's right-click (on a phone, long-press) menu.
	- 3. What you should see: every cell is its own block. Only the table's lines leave the block's text: the rest, formula lines included, stays above the grid, with one empty line where the table kept two parts apart. Column alignment is dropped, and Tine says so. Undo brings the table back.
	- A block with child bullets or with more than one table is not converted, and Tine says why. The same holds for a table with a row that is empty or holds only `-`, `+` or `:`, which would disappear, and for a table that opens the block when the text under it would be read as the block's task or heading.
	- To go back, right-click the grid and choose **Convert to pipe table**. A grid does not record where its table stood, so this is refused while there is text under the block's title: move that text into a block of its own, or, right after converting, use Undo to bring the table back.
- ### Editing a grid
	- Single-click a cell to edit at the click point. Down from the grid block's text enters its top-left cell; Up from the block below enters the last block of its bottom-left cell. Enter or Right on a selected grid block also enters Edit.
	- Use links and controls such as date chips directly in sheet cells. Click plain grid cell text to edit it, or start a range drag from the cell itself.
	- Arrows move through text. At its edge, Left and Right continue in reading order, including from the last cell of a row to the first cell of the next row. Up and Down walk the cell's outline, then the cell above or below, keeping the caret column. Up from the top row reaches the grid block's text; Down from the bottom row reaches the block after the grid.
	- Enter on the cell's own text creates its first child, moving text after the caret into it. Inside display math, Enter adds a line. Alt+Enter works too. Inside a cell's child outline, Enter splits blocks and Tab / Shift+Tab indent / outdent as on a page; children stay inside their cell. On the cell's own text, Tab / Shift+Tab move to the next / previous cell in Edit. Backspace in an empty first child, or Delete at the end of the cell's text before one, removes that empty child; blocks with text are not merged.
	- Typing `::` in a cell leaves the caret after the colons so you can keep typing in the cell.
	- Esc keeps your text and switches to Cell Selection. Enter, F2 or typing edits again; another Esc selects the grid block. In Cell Selection, arrows step through seams, Shift+arrow extends a range, and typing replaces the selection. Drag across cells to select a range, or click a ruling to select a seam for row and column changes.
- ## Task table
  tine.view:: table
  tine.col-aggregates:: prop:estimate=sum
	- TODO [#A] Draft the sheet docs #sheets-demo
	  SCHEDULED: <2026-07-08 Wed>
	  owner:: Martin
	  estimate:: 2
	- DOING Polish cell menus #sheets-demo
	  owner:: Codex
	  estimate:: 5
	- DONE Add aggregate footer #sheets-demo
	  DEADLINE: <2026-07-10 Fri>
	  owner:: Codex
	  estimate:: 1
- ### Create one yourself — table
	- 1. On a block, type `/Table` and pick **Tine table** (or right-click an existing outline and choose **Show children as → Tine table**). The **Markdown table** entry beside it inserts an ordinary pipe table of text instead.
	- 2. Use the ghost **+ Add row** and **+ Add column** buttons to build it out. Each row is a child bullet; each column is a property such as `owner::` or `estimate::`, edited right in the cells.
	- A field rename preserves query aggregate configuration too: bare count, average, repeated aggregate entries, and unrelated segments stay in their original order.
	- 3. Right-click a children-backed column header or double-click its name to rename the field and its dependent filter, group, aggregate, and formula references together. Ambiguous or colliding names are refused.
	- Drag the narrow handle at a Table column's right edge to resize it. Double-click the handle to restore its automatic width. Tine stores widths by column identity in `tine.table-widths::`, so reordering columns keeps their sizes.
	- The **+ Add row** label stays at the visible edge when a wide table scrolls sideways. **Copy / export…** can produce HTML from the same table content.
	- 4. Press **Tab** after editing a cell to commit its value and move to the next cell.
	- `Ready::` and `ready::` share a column, as do `a_b::` and `a-b::`. The column uses the spelling declared in its schema or the first spelling in the rows. A cell shows the last value. Changing it updates every matching line and keeps each key’s spelling. Clearing it removes all those lines. If the row has no matching property, the cell uses the column's spelling when it fits the row's format.
	- 5. What you should see: each child bullet becomes a row, and properties become editable table columns. A column named `id`, `collapsed`, `logseq.order-list-type` or `tine.*` only shows its value: Tine keeps those properties for itself.
	- Use **Flatten** in the sheet menu to lift rows out of groups. If a row cannot take its group label as a field value, Tine shows an error and keeps the original groups and rows.
	- 6. Under the hood: the block carries `tine.view:: table` (with optional `tine.fields::` to type columns and `tine.col-aggregates:: prop:estimate=sum` to total a numeric column in the footer). The ghost buttons write these for you.
- ## Typed reading list
  tine.view:: table
  tine.fields:: status=enum:todo,reading,done;rating=number;done=checkbox;owner=ref
  tine.formula.effort:: rating * 2
	- Bases study
	  status:: reading
	  rating:: 5
	  done:: false
	  owner:: [[Martin]]
	- CSV import notes
	  status:: todo
	  rating:: 3
	  done:: false
	  owner:: [[Codex]]
- ### Create one yourself — formula
	- 1. Start with a table that has a numeric or enum field, for example `rating=number`.
	- 2. Right-click a column header and choose **Add/Edit formula**, then build the value from the visual faces (or the `</> raw` box).
	- 3. What you should see: a read-only computed column whose values evaluate live and are not written onto the rows.
	- 4. For the full walkthrough — the value picker, IF / THEN / ELSE, transforms, and when to reach for `</> raw` — see [[Features/Formulas]].
- ## Task board
	- {{query (and (task TODO DOING DONE) #sheets-demo)}}
	  tine.view:: board
	  tine.group-by:: state
- ### Create one yourself — query
	- 1. Type `/Query` and create a query for the blocks you want, such as tasks tagged `#sheets-demo`.
	- 2. Keep the query in one block, then run `/Tine table` or `/Board` on that same block to view the results.
	- 3. For a board, use the **Group by** dropdown (see below) to pick the column axis.
	- In a query table, a sort that cannot be saved with the query is labeled **Table-only sort**. Click that label to clear that local order; the saved query order stays as it was.
	- 4. What you should see: query results render as a live sheet view without copying the source blocks.
- ### Create one yourself — board
	- 1. On a block, type `/Board` and pick **Board** (`/Kanban` finds it too).
	- 2. Choose the column axis with the **Group by** dropdown in the board header, or right-click and use **Group by →** to pick State, Tags, Priority, or any field. On a query's board the same menu also offers **No grouping**: one column holding every result.
	- 3. Add child bullets, or run `/Board` on a query block to board over query results.
	- 4. What you should see: cards group into columns while staying normal outline blocks underneath.
	- 5. Under the hood: the dropdown just writes `tine.view:: board` and `tine.group-by:: state` (or your chosen axis) for you.
- ## Topic board
  tine.view:: board
  tine.group-by:: tags
	- Schema menu polish #schema #sheets-demo
	- CSV drop walkthrough #interop #sheets-demo
