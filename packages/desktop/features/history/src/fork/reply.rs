use opencode_kit::model::Message;
use rune::Tx;

use super::{Boundary, Event, ForkHost, ForkModal, Surface, is_root_session, step_fork};

/// Forks `session` after assistant reply `reply_id`, keeping everything visible above its footer
/// and leaving the new session's composer empty. False when none started.
pub fn fork_from_reply(host: &mut dyn ForkHost, session: &str, reply_id: &str, tx: &mut Tx) -> bool {
    if !is_root_session(host, session) {
        return false;
    }
    let Some(t) = host.transcript(session) else { return false };
    let Some(index) = t.messages.iter().position(|m| m.id() == reply_id) else { return false };
    if !matches!(t.messages.get(index), Some(Message::Assistant(_))) {
        return false;
    }
    let boundary = t.messages[index + 1..]
        .iter()
        .find_map(|m| match m {
            Message::User { id, .. } | Message::Note { id, .. } => Some(id.clone()),
            _ => None,
        })
        .map_or(Boundary::Full, |message| Boundary::Before { message, draft: None });
    let surface = match host.fork().modal {
        ForkModal::Open { .. } => Surface::Dialog,
        ForkModal::Closed => Surface::Inline,
    };
    let now = host.clock();
    let event = Event::Requested { surface, session: session.to_owned(), boundary, now };
    step_fork(host, event, tx)
}
