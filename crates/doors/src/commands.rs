//! What a command does, in the process that holds the graph (N8). It looks at the page as it is now, wishes, and answers
//! when the files hold it. Each is described once, in one of the files here (O6).
#[cfg(test)]
mod again;
mod asked;
mod blocks;
pub(crate) mod desk;
mod frame;
pub(crate) mod given;
mod pages;
mod publishing;
mod runs;
pub(crate) use runs::alone;

use crate::answers::Questions;
use crate::report::Printed;
use crate::wire::{Answer, Begun};
use authority::Running;
use desk::Desk;
pub(crate) use desk::Role;
pub(crate) use frame::{ALL, Call, Carried, Command, Entry, InRun, Said};
use std::path::Path;
use std::sync::Arc;

/// `begun` is told the name of the wish before it is made. `again`: what it was told by an earlier holder. `None`: the graph
/// was let go meanwhile, so nobody here can say any more whether it was done. The next holder can: his log has it (N3).
pub(crate) fn carry_out(
    folder: &Path,
    graph: &Running,
    questions: Arc<Questions>,
    role: Role,
    call: Call,
    again: Option<Begun>,
    begun: &mut dyn FnMut(Begun),
) -> Option<Answer> {
    let (folder, graph, connection) = (folder.into(), graph.clone(), graph.connect_command());
    let mut desk = Desk { folder, graph, questions, role, connection, is_new_start: false };
    let Call { command, run, as_data } = call;
    let mut answer = desk.does(&command, frame::Turn { run, as_data, again, begun });
    if let Ok(printed) = &mut answer {
        printed.err.extend(desk::where_the_copy_is(&desk.graph));
    }
    (answer.is_ok() || !desk.graph.is_let_go()).then_some(answer)
}

/// The answer if nobody has the graph, for those commands that start nobody for it.
pub(crate) fn if_nobody_has(graph: &Path, call: &Call) -> Option<Printed> {
    match call.command {
        Command::Status(_) => Some(Printed::of(&asked::HeldBy::nobody(graph), call.as_data)),
        Command::PageCurrent(_) => Some(Printed::of(&pages::WhereOneIs::no_window(), call.as_data)),
        _ => None,
    }
}
