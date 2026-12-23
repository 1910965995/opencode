use rune::{El, Tx, icon};
use rune_theme_opencode::icons as ic;
use session_view::palette::Pal;

use super::{RewindHost, can_rewind_session};

/// A settled reply's action after Copy in its hover footer: Fork from here, keeping everything
/// above the reply footer in the new session without restoring a prompt.
pub fn reply_actions<H: RewindHost + 'static>(host: &H, p: &Pal, session: &str, id: &str) -> Option<El> {
    if session.is_empty() || !can_rewind_session(host, session) { return None; }
    let busy = host.rewind().busy_on(host.rewind_server(), session);
    let turn = host.assistive()
        .then(|| host.transcript(session).and_then(|t| t.hot_index_of(id).map(|i| session_view::timeline::message_turn(t, i))))
        .flatten();
    let (sid, mid) = (session.to_owned(), id.to_owned());
    let label = opencode_i18n::t!("ui.message.forkMessage");
    let button = session_view::timeline::user_action_button(p, format!("fork-{id}"), label);
    let button = match turn { Some(n) => button.label(format!("{label} ({n})")), None => button }
        .child(icon(&ic::FORK, 14.0).color(p.icon_muted));
    let button = if busy {
        button.inert().opacity(0.5)
    } else {
        button.on_press(move |s: &mut H, tx: &mut Tx| s.fork_from_reply(&sid, &mid, tx))
    };
    Some(button)
}

/// What [`reply_actions`] shows for reply `id`, for its row's memo key.
pub fn reply_actions_version(host: &dyn RewindHost, session: &str, _id: &str) -> u64 {
    if session.is_empty() || !can_rewind_session(host, session) { return 0; }
    1 | (u64::from(host.rewind().busy_on(host.rewind_server(), session)) << 1) | (u64::from(host.assistive()) << 2)
}
