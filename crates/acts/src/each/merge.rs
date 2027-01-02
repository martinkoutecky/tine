//! One page goes into another (chapter 04, "Merging"): its blocks follow the other's, and of what it says of itself comes
//! along what the other doesn't say already. The rest stands in a block, as no text is lost.
use crate::draft::{Done, Draft};
use crate::{Cursor, Told, arrange};
use page::{Patch, PropertyName, lines_of_page, own_name, set_lines, set_property};
use rules::{Block, BlockId, Change, Fresh, Page, PageId, Spot};

impl Draft<'_> {
    /// Links are changed already.
    pub(crate) fn merges(&mut self, page: PageId, into: PageId) -> Done {
        let (from, name) = (self.at(page, 0)?.page, own_name(self.page(into)?));
        let mut apart = None;
        let head = self.joins(&from, into, &name)?;
        if let Some(found) = self.find(page, from.head().id)? {
            self.patch(&found, [Patch { part: 0..found.block().text().len(), text: String::new() }]);
        }
        if !head.is_empty() {
            let (place, id) = (self.last_place(into), BlockId(self.stamps.take(1).first));
            let first = self.stamps.take(head.len()).first;
            self.make(Change::Put { place, blocks: vec![Fresh { id, depth: 0, text: head, first }] });
            apart = Some(id);
        }
        let blocks: Vec<BlockId> = self.page(page)?.blocks().map(|b| b.id).collect();
        let roots = self.roots(page, &blocks)?;
        arrange::go(self, &roots, self.last_place(into))?;
        if let Some(block) = apart {
            self.cursor = Some(Cursor::At(Spot { page: into, block, behind: None }));
            self.told.push(Told::StandsApart { page: into, block });
        }
        self.make(Change::File { page, file: None });
        // what is called by its name goes along
        self.make(Change::Name { page, name });
        Ok(())
    }

    /// This other name of the page is another one from now on, or none any more.
    pub(crate) fn alias_is(&mut self, page: PageId, name: &str, new: Option<&str>) -> Done {
        let head = self.at(page, 0)?;
        let to = |line: &page::Property| page::other_alias(line, name, new, &self.settings.properties);
        let patches = set_lines(head.block(), head.kind(), to);
        self.patch(&head, patches);
        Ok(())
    }

    /// What `from` says of itself is written on the other page, where that says nothing of the kind. Answers with the rest.
    /// What stands in more than one line there or here stays, as only one of them counts and the others would be lost.
    fn joins(&mut self, from: &Page, into: PageId, own: &str) -> Done<String> {
        let lines = lines_of_page(from);
        let mut stays = Block::clone(from.head());
        for line in &lines {
            let target = self.page(into)?.clone();
            let there: Vec<_> = lines_of_page(&target).into_iter().filter(|l| l.name == line.name).collect();
            if there.len() > 1 || lines.iter().filter(|l| l.name == line.name).count() > 1 {
                continue;
            }
            let there = there.first().map(|l| l.value.as_str());
            // its title is the name that it had
            if line.name != PropertyName::TITLE {
                let Some(value) = page::joined(line, there, own, &self.settings.properties) else { continue };
                if !value.is_empty() && Some(value.as_str()) != there {
                    self.say_of_page(into, &line.name, Some(&value))?;
                }
            }
            let mut text = stays.text().to_owned();
            let without = set_property(&stays, from.kind(), &line.name, None);
            without.iter().rev().for_each(|p| text.replace_range(p.part.clone(), &p.text));
            stays = stays.saying(text);
        }
        Ok(stays.text().trim().to_owned())
    }
}
