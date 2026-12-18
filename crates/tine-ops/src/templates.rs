//! The templates a graph view defines (`WholeGraph::templates`).
//!
//! One named template is the configured daily template, written once into an
//! empty today: the desktop asks it of the view after the launch diff (the
//! disk's, C2747), never from the launch checkpoint or a file scan.

use tine_core::model::TemplateDto;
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
