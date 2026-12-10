use super::*;
use tine_ops::pages::WrittenCreate;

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
