use super::*;
use tine_ops::pages::WrittenCreate;

#[tine_interface::command]
pub(crate) async fn written_proposal(
    name: String,
    state: GraphContext<'_>,
) -> Result<Option<(String, String, Option<i64>)>, String> {
    off_ui_graph_read(&state, move |_, view| {
        Ok(tine_ops::pages::written_proposal(&view, &name))
    })
    .await
}

#[tine_interface::command]
pub(crate) async fn create_written_page(
    name: String,
    state: GraphContext<'_>,
) -> Result<PageWire, String> {
    let slot = slot_for_context(&state)?;
    crate::state::off_ui(move || {
        tine_ops::pages::create_written(&slot.store, slot.host_slot()?.running()?, &name)
            .map(|created| match created {
                WrittenCreate::File(page) => page.into(),
                WrittenCreate::Proposed(id, proposal) => {
                    PageWire::from_proposal(id, proposal.day, proposal.dto)
                }
            })
            .map_err(|error| error.to_string())
    })
    .await
}
