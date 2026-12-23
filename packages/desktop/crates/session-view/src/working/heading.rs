//! Live thought summary heading extraction and linear-masked vertical drum beside "Thinking".

use std::borrow::Cow;

use opencode_kit::model::ReasoningText;
use opencode_ui::drum::Drum;
use opencode_ui::roll::HEADING_STAGGER;
use rune::El;

pub use opencode_kit::model::reasoning_heading;

use crate::TimelineHost;
use crate::palette::Pal;
use crate::style::UI;

/// Renders the thought-summary heading beside shimmering "Thinking" in a unified linear-masked
/// vertical drum (`Drum`), with `lead` leading gap opening/closing smoothly with the cell.
pub fn heading_row<S: TimelineHost>(s: &S, p: &Pal, key: &str, heading: &str) -> El {
    heading_row_with(s, p, key, heading, 0.0, 0.0)
}

/// Like [`heading_row`], with a leading gap (`lead`) that opens/closes with the cell and an
/// optional stagger delay when entering alongside `Working -> Thinking`.
pub fn heading_row_with<S: TimelineHost>(s: &S, p: &Pal, key: &str, heading: &str, lead: f32, delay: f32) -> El {
    heading_row_edge(s, p, key, heading, lead, delay, opencode_ui::roll::EDGE_X)
}

/// Like [`heading_row_with`], with an explicit trailing fade-ramp width (`edge_x`) so an
/// adjacent disclosure chevron (`ml(6.0)`) stays outside the ramp throughout open/close glides.
#[inline]
pub fn heading_row_edge<S: TimelineHost>(s: &S, p: &Pal, key: &str, heading: &str, lead: f32, delay: f32, edge_x: f32) -> El {
    #[cfg(not(all(target_arch = "wasm32", rune_wasm_split)))]
    { heading_row_edge_impl(s, p, key, heading, lead, delay, edge_x) }
    #[cfg(all(target_arch = "wasm32", rune_wasm_split))]
    {
        super::split_bridge::heading_row_edge(
            s, p, super::split_bridge::HeadingArgs { key, heading, lead, delay, edge_x },
        )
    }
}

#[cfg_attr(all(target_arch = "wasm32", rune_wasm_split), inline(never))]
pub(super) fn heading_row_edge_impl<S: TimelineHost>(s: &S, p: &Pal, key: &str, heading: &str, lead: f32, delay: f32, edge_x: f32) -> El {
    Drum::new(format!("heading/{key}"), heading, UI, p.muted)
        .lead(lead)
        .edge_x(edge_x)
        .delay(delay)
        .shrink(true)
        .reduced(s.reduced_motion() || s.software_decorative_reduced())
        .build()
}

/// Stagger delay when a heading enters on the same frame as `Working -> Thinking`.
pub const STAGGER: f32 = HEADING_STAGGER;

const PREVIEW_SCAN_BYTES: usize = 4096;
const PREVIEW_MAX_CHARS: usize = 180;

/// Single-line tail preview of the latest nonblank live reasoning part, if it is still streaming.
/// Settled thoughts have no live buffer and fall back to the existing heading slot.
pub fn live_thought_preview(
    messages: &[opencode_kit::model::Message],
    detail: &crate::detail::Detail,
    executing: bool,
) -> Option<String> {
    let mut preview = None;
    walk_trailing_thoughts(messages, detail, executing, |_, _, body, _| {
        if body.is_blank() {
            return true;
        }
        if let Some(live) = body.as_live_str() {
            preview = preview_from_tail(live);
        }
        false
    });
    preview
}

/// Single-line tail preview for one reasoning body while it still has a live streaming buffer.
pub fn reasoning_tail_preview(body: &opencode_kit::model::ReasoningText) -> Option<String> {
    preview_from_tail(body.as_live_str()?)
}

fn preview_from_tail(text: &str) -> Option<String> {
    let start = text.floor_char_boundary(text.len().saturating_sub(PREVIEW_SCAN_BYTES));
    let line = text[start..]
        .rsplit(|ch: char| ch == '\n' || ch == '\r')
        .find_map(clean_preview_line)?;
    let start = line
        .char_indices()
        .rev()
        .nth(PREVIEW_MAX_CHARS - 1)
        .map_or(0, |(index, _)| index);
    let tail = &line[start..];
    (!tail.is_empty()).then(|| tail.to_owned())
}

fn clean_preview_line(line: &str) -> Option<&str> {
    let mut s = line.trim();
    if s.is_empty() {
        return None;
    }
    loop {
        let before = s;
        if let Some(rest) = s.strip_prefix('>')
            && (rest.is_empty() || rest.starts_with([' ', '\t']))
        {
            s = rest.trim_start();
        }
        let hashes = s.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hashes) {
            let rest = &s[hashes..];
            if rest.is_empty() || rest.starts_with([' ', '\t']) {
                s = rest.trim_start();
            }
        }
        if let Some(rest) = s
            .strip_prefix("- ")
            .or_else(|| s.strip_prefix("* "))
            .or_else(|| s.strip_prefix("+ "))
        {
            s = rest.trim_start();
        }
        let digits = s.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0 {
            let rest = &s[digits..];
            if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
                s = rest.trim_start();
            }
        }
        if s == before {
            break;
        }
        if s.is_empty() {
            return None;
        }
    }
    if s.starts_with("```") || s.starts_with("~~~") || matches!(s, "---" | "***" | "___") {
        return None;
    }
    Some(s)
}

/// Trailing live reasoning parts of the active turn (`packages/session-ui/src/timeline-next/projection.ts`:
/// `trailingThoughts`, `TimelineRow.Thinking`). A nonblank tail and its interrupted
/// disclosure use the same `r-{msg}-{ordinal}` key.
pub struct LiveThoughts<'a> {
    pub key: String,
    pub parts: Vec<crate::style::ThoughtPart<'a>>,
    pub heading: Option<String>,
    pub has_details: bool,
}

#[inline]
pub(crate) fn walk_trailing_thoughts<'a>(
    messages: &'a [opencode_kit::model::Message],
    detail: &crate::detail::Detail,
    executing: bool,
    mut keep_going: impl FnMut(&'a str, usize, &'a ReasoningText, bool) -> bool,
) -> bool {
    walk_trailing_thoughts_dyn(messages, detail, executing, &mut keep_going)
}

#[inline(never)]
fn walk_trailing_thoughts_dyn<'a>(
    messages: &'a [opencode_kit::model::Message],
    detail: &crate::detail::Detail,
    executing: bool,
    keep_going: &mut dyn FnMut(&'a str, usize, &'a ReasoningText, bool) -> bool,
) -> bool {
    use opencode_kit::model::{Message, NoticeKind, Part};
    let mut saw_live = false;
    for m in messages.iter().rev() {
        let a = match m {
            Message::Assistant(a) => a,
            Message::Notice(n) if !matches!(n.kind, NoticeKind::Idle(_)) && (crate::detail::notice_placement(n, detail) == crate::detail::Placement::Hidden || crate::timeline::echoes_user_shell(n, messages)) => continue,
            _ => break,
        };
        if crate::turns::step_halted(a) || (!saw_live && a.completed.is_some() && !executing) {
            break;
        }
        saw_live = true;
        let mut ordinal = None;
        for part in a.parts.iter().rev() {
            match part {
                Part::Text { text } if text.is_blank() => {}
                Part::Reasoning { text, completed, .. } => {
                    let ord = ordinal.get_or_insert_with(|| a.parts.iter().filter(|p| matches!(p, Part::Reasoning { .. })).count());
                    *ord = ord.saturating_sub(1);
                    if !keep_going(&a.id, *ord, text, completed.is_none()) {
                        return true;
                    }
                }
                Part::Tool(t)
                    if crate::activity::rules::rule_summary(&t.name, t.payload.summary()).hidden
                        || (crate::activity::rules::stopped_summary(&t.status, t.payload.summary()) && t.payload.summary().input.empty_input) => {}
                _ => return false,
            }
        }
    }
    false
}

/// Collects the trailing reasoning parts of the active run, in display order.
pub fn live_thoughts<'a>(messages: &'a [opencode_kit::model::Message], detail: &crate::detail::Detail, executing: bool) -> Option<LiveThoughts<'a>> {
    let mut found = Vec::new();
    walk_trailing_thoughts(messages, detail, executing, |msg, ord, body, streaming| {
        found.push((msg, ord, body, streaming));
        true
    });
    if found.is_empty() {
        return None;
    }
    found.reverse();
    let has_details = found.iter().any(|(_, _, body, _)| !body.is_blank());
    let (msg, idx, _, _) = found.iter().copied().find(|(_, _, body, _)| !body.is_blank()).unwrap_or(found[0]);
    let mut parts = Vec::with_capacity(found.len());
    for (_, _, body, streaming) in found {
        if !has_details || streaming || !body.is_blank() {
            parts.push(crate::style::ThoughtPart { body, streaming });
        }
    }
    let heading = parts.iter().rev().find_map(|p| p.body.heading().map(Cow::into_owned));
    Some(LiveThoughts { key: format!("r-{msg}-{idx}"), parts, heading, has_details })
}
