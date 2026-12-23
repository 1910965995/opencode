//! Reply durations, shared by the settled footer and the live activity group header.

use opencode_kit::model::{self, Message, Transcript};

/// Formats whole seconds as the reply footer does (`ui.message.duration.*`): "3s", "1m 5s".
pub(crate) fn duration_label(total_secs: i64) -> String {
    use opencode_i18n::{integer, t};
    let total = total_secs.max(0);
    if total < 60 {
        return t!("ui.message.duration.seconds", count = integer(total));
    }
    t!(
        "ui.message.duration.minutesSeconds",
        minutes = integer(total / 60),
        seconds = integer(total % 60)
    )
}

/// A turn's elapsed label and whether the turn is still executing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TurnElapsed {
    pub(crate) label: String,
    pub(crate) running: bool,
}

/// The elapsed label for the turn starting at `turn_start` (its first assistant step). While the
/// trailing turn executes, `now_ms` is its end; otherwise it ends at the turn's last completed step.
pub(crate) fn turn_elapsed_label(
    t: &Transcript,
    turn_start: usize,
    executing: bool,
    now_ms: i64,
) -> Option<TurnElapsed> {
    if let Some(Message::Note { failed, step, .. }) = t.messages.get(turn_start) {
        let since = (step.created > 0).then_some(step.created)?;
        let running = executing && !*failed && step.completed.is_none();
        let done = if running {
            if now_ms <= 0 {
                return None;
            }
            now_ms.max(since)
        } else {
            step.completed.get()?
        };
        let total = ((done - since).max(0) as f64 / 1000.0).round() as i64;
        return Some(TurnElapsed { label: duration_label(total), running });
    }
    let prompt = t.prev_turn_boundary_before(turn_start);
    let from = prompt.map_or(0, |i| i + 1);
    elapsed_from(t, from, executing, now_ms)
}

/// The elapsed label for the turn containing `message`, including a prompt whose assistant reply
/// has not started yet (`from` may be past the last message).
pub(crate) fn elapsed_at_message(
    t: &Transcript,
    message: usize,
    executing: bool,
    now_ms: i64,
) -> Option<TurnElapsed> {
    if matches!(t.messages.get(message), Some(Message::Note { .. })) {
        return turn_elapsed_label(t, message, executing, now_ms);
    }
    let prompt = t.prev_turn_boundary_before(message.saturating_add(1));
    let from = prompt.map_or(0, |i| i + 1);
    elapsed_from(t, from, executing, now_ms)
}

fn elapsed_from(t: &Transcript, from: usize, executing: bool, now_ms: i64) -> Option<TurnElapsed> {
    if from > t.messages.len() {
        return None;
    }
    let prompt = t.prev_turn_boundary_before(from);
    let started = prompt.and_then(|i| match t.messages.get(i) {
        Some(Message::User { id, .. }) => model::user_created(id),
        _ => None,
    });
    let next = t.next_turn_boundary_from(from);
    let end = next.unwrap_or(t.messages.len()).max(from);
    let messages = t.messages.get(from..end)?;
    let first_step = messages.iter().find_map(|m| match m {
        Message::Assistant(a) if a.created > 0 => Some(a.created),
        _ => None,
    });
    let since = started.or(first_step)?;
    let running = executing && next.is_none();
    let done = if running {
        if now_ms <= 0 {
            return None;
        }
        now_ms.max(since)
    } else {
        messages.iter().rev().find_map(|m| match m {
            Message::Assistant(a) => a.completed.get(),
            _ => None,
        })?
    };
    let total = ((done - since).max(0) as f64 / 1000.0).round() as i64;
    Some(TurnElapsed { label: duration_label(total), running })
}
