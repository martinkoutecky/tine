# `tine_text::block`: the interface

The public items of `block.rs`, each with the question it answers.
`tests/interface.rs` compares the first column with the module's `pub` items;
an item added to or removed from either side fails it.

| Item | Question it answers |
|---|---|
| `BlockText` | one read of a block's stored text (closed: no `Deref`, `AsRef<str>`, `Display`, `Debug` or `Serialize`) |
| `BlockText::titled(raw, format)` | the read of a block's stored text, its first line the title |
| `BlockText::untitled(raw, format)` | the read of stored text with no title |
| `BlockText::projected(raw, format) -> (BlockText, Refs)` | the titled read through lsdoc's projection, with its references |
| `BlockText::tree(&self) -> &[Block]` | the parsed tree; its spans are parser offsets |
| `BlockText::tree_mut(&mut self) -> &mut Vec<Block>` | the tree, for a reader that drops or rewrites nodes before showing it |
| `BlockText::positions(&self) -> Positions` | the map of this read |
| `BlockText::json(&self) -> String` | the tree for the window, every position written through `Positions::covers` |
| `Positions` | which stored bytes a parser offset of one read names (`Copy`; only `BlockText` makes one) |
| `Positions::covers(Span) -> StoredRange` | which stored bytes a node covers (an end inside the head at the content start, past the end at the end) |
| `Positions::cut(Span) -> Option<StoredRange>` | which stored bytes an edit of this span replaces (`None` inside the head, reversed or past the end) |
| `Positions::content_start() -> usize` | where the stored content the parse reads starts |
| `StoredRange` | a byte range of stored text (fields private; only `Positions` makes one) |
| `StoredRange::start() -> usize` | its first byte |
| `StoredRange::end() -> usize` | the byte after its last |
| `StoredRange::range() -> Range<usize>` | `start..end` |
