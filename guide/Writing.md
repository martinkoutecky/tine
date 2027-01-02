icon:: 📖

- # Writing and outlining
- Each bullet is a **block**. Press `Enter` for a new block and `Shift+Enter` for a new line inside the block (in document mode, `Enter` starts a new line unless you change that in Settings).
- Press `Tab` to indent a block under the one above it, and `Shift+Tab` to outdent it. Move blocks with `Alt+Shift+Up` and `Alt+Shift+Down`, or drag a bullet.
- Press `Ctrl+Up` to collapse a block's children and `Ctrl+Down` to expand them. The small number behind a collapsed block says how many blocks are under it, all levels together (**Show how much is folded** in Settings switches it off). Press `Escape`, then `t` `o` (without a space) to collapse or expand the whole page. Click any bullet or press `Ctrl+.` to zoom into that block alone, and `Ctrl+Shift+.` to zoom back out.
- Press `Escape` to select the whole block, `Ctrl+A` to grow the selection step by step, `Ctrl+D` to duplicate, `Ctrl+Shift+J` to join selected plain blocks into one, `Ctrl+Z` to undo, and `Ctrl+Shift+Z` (or `Ctrl+Y`) to redo.
- ## Live outline example
	- Parent block (click its arrow to collapse or expand, or click its bullet to zoom in)
		- Child block inside the outline
			- Grandchild block
	- Collapsed block (click its arrow to open)
	  collapsed:: true
		- Hidden until you open the block above
- ## Formatting, checklists, and boxes
	- **Bold** (`Ctrl+B`), *italic* (`Ctrl+I`), ~~struck through~~ (`Ctrl+Shift+S`), ==highlighted== (`Ctrl+Shift+H`), `inline code`, and [a link](https://example.org) (`Ctrl+L`). Select words to see the formatting bar, including text colours on Markdown pages.
	- Type `/` in a block for the insert menu, `<` for callout boxes, or `Ctrl+Shift+P` for all commands. Press `Escape`, then `t` `d` for document mode without bullets.
	- Checklists inside one block — write `* [ ] item` for an open box and `* [x] item` for a finished one (click any box to toggle it):
	  * [ ] Open item
	  * [x] Finished item
	- Numbered block
	  logseq.order-list-type:: number
	- > A quote stays indented with a bar beside it.
	- #+BEGIN_NOTE
	  A note box highlights a remark. Also available: `TIP`, `IMPORTANT`, `WARNING`, `CAUTION`, `QUOTE`, `EXAMPLE`, `CENTER`, `VERSE`, and `PINNED`.
	  #+END_NOTE
	- | Feature | Key |
	  |---|---|
	  | Search or go | `Ctrl+K` |
	  | All commands | `Ctrl+Shift+P` |
	  | Help and keys | `F1` |
	- Hidden words with cloze (click to reveal): the capital of Czechia is {{cloze Prague}}.
	- Highlighted block colour
	  background-color:: yellow
- Back to [[Guide]].
