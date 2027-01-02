//! `export`: a website without opening Tine, so that a script can keep it fresh (spec/16). The same as from the window
//! (`publish`), and with its rules on what is private.
use super::asked::whole_answer;
use super::desk::{Desk, Result, no_block, no_page};
use super::frame::{Outside, Said, command};
use super::given::{AllPages, Folder, GraphNext, LimitMib, NoComments, Selecting, ShowQuery, Yes};
use crate::device::{InLanguage, system_language};
use crate::publish::{NotDone, Place, PublishedSite, Publishing, USUAL_MOST, found_in, no_text, publish};
use crate::wire::{Begun, Code, Failure};
use crate::words;
use authority::PageId;
use facts::{AllOfIt, Selected, StandingQuery};
use page::{GivenId, Language, QueryText};
use serde::Serialize;
use std::collections::BTreeSet;

command! {
    ExportStatic "export static [GRAPH] --output FOLDER [--name NAME] [--all-pages] [--no-comments] [--attachment-limit-mib N]":
        "the public pages as a website in FOLDER/NAME; --all-pages: all that are not private" {
        graph: GraphNext,
        output: Folder = "where to? --output FOLDER",
        name: Option<String>,
        all_pages: AllPages,
        no_comments: NoComments,
        limit: LimitMib,
    }
}

command! {
    ExportLive "export live [GRAPH] --output FOLDER [--name NAME] [--all-pages] [--no-comments] [--attachment-limit-mib N]":
        "the same, and from a web host its readers get a Tine in which they can read, search and run your queries" {
        graph: GraphNext,
        output: Folder = "where to? --output FOLDER",
        name: Option<String>,
        all_pages: AllPages,
        no_comments: NoComments,
        limit: LimitMib,
    }
}

command! {
    ExportQuery "export query [GRAPH] ((ID)) | --query TEXT --name NAME | --page PAGE [--name NAME] [--force] [--no-comments] [--show-query]":
        "the pages a query finds as a website in published-queries/NAME of the graph; --force: replace it; --show-query: its readers see the query" {
        graph: GraphNext,
        what: Selecting = "what? One of ((ID)), --query TEXT, --page PAGE",
        name: Option<String>,
        force: Yes,
        no_comments: NoComments,
        show_query: ShowQuery,
        limit: LimitMib,
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename = "export")]
pub(crate) struct Exported {
    #[serde(flatten)]
    site: PublishedSite,
}

impl Said for Exported {
    fn as_text(&self) -> String {
        format!("{}\n", self.site.folder)
    }
    fn remarks(&self) -> Vec<String> {
        let (site, mut remarks) = (&self.site, vec![]);
        for (what, say) in [
            (&site.doubtful, words::publish_cli_doubtful as fn(&str) -> String),
            (&site.new, words::publish_cli_new),
            (&site.private, words::publish_cli_private),
            (&site.missing, words::publish_cli_missing),
            (&site.too_large, words::publish_cli_too_large),
        ] {
            if !what.is_empty() {
                remarks.push(say(&what.join(", ")));
            }
        }
        remarks.insert(usize::from(!site.doubtful.is_empty()), words::publish_cli_pages(&site.pages.to_string()));
        remarks
    }
}

impl Outside for ExportLive {
    type Answer = Exported;

    fn answer(&self, desk: &mut Desk, _: &mut dyn FnMut(Begun)) -> Result<Exported> {
        let ExportLive { graph, output, name, all_pages, no_comments, limit } = self.clone();
        ExportStatic { graph, output, name, all_pages, no_comments, limit }.publishes(desk, true)
    }
}

impl Outside for ExportStatic {
    type Answer = Exported;

    fn answer(&self, desk: &mut Desk, _: &mut dyn FnMut(Begun)) -> Result<Exported> {
        self.publishes(desk, false)
    }
}

impl ExportStatic {
    fn publishes(&self, desk: &Desk, is_live: bool) -> Result<Exported> {
        let of_graph = desk.folder.file_name().map_or("graph".into(), |name| name.to_string_lossy().into_owned());
        desk.publishes(|_| {
            Ok(Publishing {
                selected: if self.all_pages.0 { Selected::All } else { Selected::AsMarked },
                seen: None,
                place: Place::Outside(self.output.0.clone()),
                name: self.name.clone().unwrap_or_else(|| of_graph.clone()),
                comments: !self.no_comments.0,
                query: None,
                is_live,
                most: self.limit.0.unwrap_or(USUAL_MOST),
                language: system_language(),
            })
        })
    }
}

impl Outside for ExportQuery {
    type Answer = Exported;

    fn answer(&self, desk: &mut Desk, _: &mut dyn FnMut(Begun)) -> Result<Exported> {
        let bad = |why| Failure::new(Code::BadArgs, why);
        desk.publishes(|desk| {
            let (graph, no_text) = (desk.graph.snapshot(), no_text(&desk.graph));
            let all = AllOfIt { graph: &graph, no_text: &no_text };
            let (pages, usual, query) = match &self.what {
                Selecting::Query(text) => {
                    (desk.found_by(QueryText::alone(text, Language::Logseq), None)?, None, Some(text.clone()))
                }
                Selecting::Page(name) => {
                    let page = all.page_named(name).map_err(NotDone::Not)?.ok_or_else(|| no_page(name))?;
                    (BTreeSet::from([page]), Some(name.clone()), None)
                }
                Selecting::Block(id) => {
                    let found = all.query_at(&GivenId::of(id)).map_err(NotDone::Not)?.ok_or_else(|| no_block(id))?;
                    let StandingQuery { query, page, name, is_marked } =
                        found.ok_or_else(|| bad(words::publish_cli_no_query()))?;
                    let (text, title) = (query.text.clone(), query.title.clone());
                    let pages = desk.found_by(query, Some(page))?;
                    // the site's name is no way out for the words of a page that isn't published
                    let name = name.filter(|_| is_marked || pages.contains(&page)).map(|name| title.unwrap_or(name));
                    if self.name.is_none() && name.is_none() {
                        return Err(bad(words::publish_cli_no_name_private()));
                    }
                    (pages, name, Some(text))
                }
            };
            if self.show_query.0 && query.is_none() {
                return Err(bad(words::publish_cli_no_query_to_show()));
            }
            let name = self.name.clone().or_else(|| usual.map(|name| name.replace(['/', '\\', ':', '\n'], "-")));
            Ok(Publishing {
                selected: Selected::These(pages),
                seen: None,
                place: Place::InGraph { replaces: self.force.0 },
                name: name.ok_or_else(|| bad(words::publish_cli_no_name()))?,
                comments: !self.no_comments.0,
                query: query.filter(|_| self.show_query.0),
                is_live: true,
                most: self.limit.0.unwrap_or(USUAL_MOST),
                language: system_language(),
            })
        })
    }
}

impl From<NotDone> for Failure {
    fn from(why: NotDone) -> Self {
        let code = if why.is_unsure() { Code::NotExported } else { Code::Internal };
        Failure::new(code, why.why(InLanguage::English))
    }
}

impl Desk {
    fn found_by(&self, query: QueryText, here: Option<PageId>) -> Result<BTreeSet<PageId>> {
        let here = here.and_then(|page| self.graph.snapshot().directory.name_of(page).map(str::to_owned));
        let (_, answer) = whole_answer(self, query, here)?;
        Ok(found_in(answer)?)
    }

    fn publishes(&self, wish: impl Fn(&Self) -> Result<Publishing>) -> Result<Exported> {
        self.until_read()?;
        Ok(Exported { site: publish(&self.graph, &self.folder, || wish(self))? })
    }
}
