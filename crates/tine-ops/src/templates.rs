//! Graph templates read from the loaded graph view (`WholeGraph::templates`).

use tine_index::model::TemplateDto;
use tine_store::WholeGraph;

/// The view's templates (`WholeGraph::templates`), or with `name` the
/// first so named (at most one): the `list_templates` answer once a graph
/// view answers, on the desktop and in the browser. Up to O(B).
pub fn view_templates(view: &WholeGraph, name: Option<&str>) -> Vec<TemplateDto> {
    let templates = view.templates();
    match name {
        None => templates,
        Some(name) => templates
            .into_iter()
            .find(|t| t.name == name)
            .into_iter()
            .collect(),
    }
}

#[cfg(test)]
#[path = "templates_tests.rs"]
mod templates_tests;
