//! Conversation navigator: the vertical rail of turn markers on the timeline's left edge, one per
//! visible user prompt (like cc-haha's conversation navigator). Hovering or focusing a marker
//! previews its prompt beside the rail; pressing it jumps the timeline to that prompt through
//! `message_nav`, as Previous/Next message and Jump to message do. The rail shows only when a
//! session has enough prompts and the pointer can hover.

use std::cell::RefCell;

use opencode_kernel::Slot;
use opencode_kit::model::Message;
use opencode_ui::focus::FocusExt as _;
use opencode_ui::palette::Elevate as _;
use opencode_ui::virtual_key::with_prefixed_key;
use rune::{Align, Cx, El, ScrollSpec, Side, Spring, TextStyle, Transition, Tx, col, el, row, text};
use session_view::recall::Marks;
use session_view::timeline::RowContent;

use crate::palette::Pal;
use crate::App;

/// Fewer prompts than this hide the rail (cc-haha's `CONVERSATION_NAVIGATION_MIN_ITEMS`).
const MIN_PROMPTS: usize = 4;
/// Share of the window height the rail may take before it scrolls (`max-h-[64%]`).
const MAX_HEIGHT: f32 = 0.64;
/// Reading anchor down the timeline viewport where the active turn is read.
const ANCHOR_RATIO: f32 = 0.25;

/// The rail sits inside the timeline's 24 pt side padding, clear of the message column.
const LANE_W: f32 = 24.0;
const ITEM_H: f32 = 12.0;
const ITEM_GAP: f32 = 1.0;
const PAD_Y: f32 = 6.0;
const REST_W: f32 = 5.0;
const NEAR_W: f32 = 8.0;
const HOVER_W: f32 = 14.0;
const ACTIVE_W: f32 = 16.0;
const PREVIEW_W: f32 = 288.0;

const TURN_FONT: TextStyle = TextStyle::new(11.0, 500.0).lh(14.0).features("\"tnum\"");
const PREVIEW_FONT: TextStyle = TextStyle::new(13.0, 440.0).lh(18.0);

pub(crate) static NAV: Slot<ConversationNav> = Slot::new();

/// Per-window conversation navigator state.
#[derive(Default)]
pub(crate) struct ConversationNav {
    /// Prompt under the pointer or keyboard focus, whose preview card shows.
    hovered: RefCell<Option<String>>,
    /// Prompt at the timeline's reading anchor, or `None` while it follows its end.
    active: RefCell<Option<String>>,
    /// Session `active` was read on.
    session: RefCell<Box<str>>,
    /// Session and transcript/projection stamp the prompt list was last checked at.
    items: RefCell<Option<(Box<str>, (u64, usize, usize, u64))>>,
}

/// The transparent full-size child retained hosts draw when the rail is hidden.
pub(crate) fn empty() -> El {
    col().key("conversation-nav").w_full().h_full()
}

/// Scroll hook (`TimelineHost::on_timeline_visible_rows`): refreshes the prompt list and the
/// active marker when the visible row window moves, invalidating the mounted rail only when
/// either changed.
pub(crate) fn on_visible_rows(s: &App, session: &str, marks: &Marks) {
    let _paused = rune::tracked::Paused::new();
    let Some(nav) = s.kernel.slots.try_untracked(&NAV) else { return };
    if crate::message_nav::displayed_session_id(s) != Some(session) {
        return;
    }
    let stamp = item_stamp(s, session, marks);
    let mut changed = false;
    {
        let mut cache = nav.items.borrow_mut();
        if cache.as_ref().is_none_or(|(cached, at)| cached.as_ref() != session || *at != stamp) {
            *cache = Some((session.into(), stamp));
            changed = true;
        }
    }
    let active = if rune::Tracked::untracked(&s.timeline_fx.ends).at_end(session) {
        None
    } else {
        active_prompt(marks)
    };
    {
        let mut cur = nav.active.borrow_mut();
        let mut cur_session = nav.session.borrow_mut();
        if cur_session.as_ref() != session || *cur != active {
            *cur = active;
            *cur_session = session.into();
            changed = true;
        }
    }
    if changed {
        let _ = crate::view::invalidate_conversation_nav(s);
    }
}

/// Follow hook (`TimelineHost::on_timeline_at_end`): drops the active marker at the timeline's
/// end, or re-reads it when the reader scrolls away from the end.
pub(crate) fn on_at_end(s: &App, session: &str, at_end: bool) {
    let _paused = rune::tracked::Paused::new();
    let Some(nav) = s.kernel.slots.try_untracked(&NAV) else { return };
    if nav.session.borrow().as_ref() != session {
        return;
    }
    let next = if at_end {
        None
    } else {
        active_prompt(&rune::Tracked::untracked(&s.timeline_fx.ends).recall.marks(session))
    };
    let mut cur = nav.active.borrow_mut();
    if *cur == next {
        return;
    }
    *cur = next;
    drop(cur);
    let _ = crate::view::invalidate_conversation_nav(s);
}

/// The navigator overlay inside a full-size transparent pinned host: the left rail and, while a
/// marker is hovered or focused, its preview card anchored beside it.
pub(crate) fn view(s: &App, p: &Pal, cx: &Cx<App>, session: &str) -> El {
    if session_view::style::narrow() || session_view::style::hover_none() {
        return empty();
    }
    let Some(nav) = s.kernel.slots.try_untracked(&NAV) else { return empty() };
    let prompts = {
        let _paused = rune::tracked::Paused::new();
        opencode_feature_history::message_nav::visible_prompts(s, session)
    };
    if prompts.len() < MIN_PROMPTS {
        return empty();
    }
    let following = rune::Tracked::untracked(&s.timeline_fx.ends).at_end(session);
    let active = if nav.session.borrow().as_ref() == session && !following {
        nav.active.borrow().clone()
    } else {
        None
    };
    let hovered = nav.hovered.borrow().clone();
    let hovered_idx = hovered.as_deref().and_then(|id| prompts.iter().position(|(prompt, _)| prompt == id));
    let active_idx = active.as_deref().and_then(|id| prompts.iter().position(|(prompt, _)| prompt == id));
    let total = prompts.len();
    let mut markers = Vec::with_capacity(total);
    for (i, (prompt, _)) in prompts.iter().enumerate() {
        let is_active = active_idx == Some(i);
        let is_hovered = hovered_idx == Some(i);
        let near = hovered_idx.is_some_and(|h| h != i && h.abs_diff(i) == 1);
        let width = if is_active {
            ACTIVE_W
        } else if is_hovered {
            HOVER_W
        } else if near {
            NEAR_W
        } else {
            REST_W
        };
        let (bar_h, color) = if is_active {
            (2.0, p.accent)
        } else if is_hovered || near {
            (1.0, p.text)
        } else {
            (1.0, p.muted.alpha(0.65))
        };
        let label = opencode_i18n::t!("rune.navigator.turn", current = i + 1, total = total);
        let (press_session, press_prompt) = (session.to_owned(), prompt.clone());
        let (hover_prompt, focus_prompt) = (prompt.clone(), prompt.clone());
        let marker = with_prefixed_key("conv-nav-item-", prompt, |key| {
            row()
                .key(key)
                .role("button")
                .label(label)
                .focusable(true)
                .w(LANE_W)
                .h(ITEM_H)
                .pl(2.0)
                .center_y()
                .radius(4.0)
                .focus_inset(p)
                .transition(Transition::none())
                .motion(Spring::NONE)
                .on_press(move |s: &mut App, tx: &mut Tx| pressed(s, &press_session, &press_prompt, tx))
                .on_hover_change(move |s: &mut App, inside, tx: &mut Tx| {
                    hover_changed(s, &hover_prompt, inside, tx)
                })
                .on_focus_change(move |s: &mut App, focused, tx: &mut Tx| {
                    hover_changed(s, &focus_prompt, focused, tx)
                })
                .child(el().key("bar").w(width).h(bar_h).radius(bar_h * 0.5).fill(color))
        });
        markers.push(marker);
    }
    let win_h = cx.layout_with("zoom", |r| r[3]).unwrap_or(800.0);
    let max_h = (win_h * MAX_HEIGHT).max(ITEM_H + 2.0 * PAD_Y);
    let rail = col()
        .key("conversation-nav-rail")
        .w(LANE_W)
        .max_h(max_h)
        .py(PAD_Y)
        .gap(ITEM_GAP)
        .scroll(ScrollSpec { stick_bottom: false })
        .children(markers);
    let lane = row()
        .key("conversation-nav-lane")
        .pin(Some(0.0), Some(0.0), None, Some(0.0))
        .w(LANE_W)
        .center_y()
        .child(rail);
    let mut inner = col()
        .key("conversation-nav")
        .role("navigation")
        .label(opencode_i18n::t!("rune.navigator.label"))
        .w_full()
        .h_full()
        .child(lane);
    if let Some(idx) = hovered_idx {
        let prompt = prompts[idx].0.as_str();
        let turn = opencode_i18n::t!("rune.navigator.turn", current = idx + 1, total = total);
        let body = preview_for(s, session, prompt);
        let anchor = with_prefixed_key("conv-nav-item-", prompt, |key| key.to_owned());
        let mut card = col()
            .key("conversation-nav-preview")
            .w(PREVIEW_W)
            .px(12.0)
            .py(10.0)
            .gap(3.0)
            .radius(10.0)
            .fill(p.layer1)
            .elevate(p.floating)
            .transition(Transition::none())
            .motion(Spring::NONE)
            .inert()
            .a11y_hidden()
            .anchored(anchor, Side::Right, Align::Center, 8.0)
            .child(text(turn).key("turn").font(TURN_FONT).color(p.faint));
        if !body.is_empty() {
            card = card.child(
                text(body)
                    .key("text")
                    .font(PREVIEW_FONT)
                    .color(p.text)
                    .w_full()
                    .max_w(PREVIEW_W - 24.0)
                    .wrap_anywhere()
                    .max_lines(3),
            );
        }
        inner = inner.child(
            el().key("conversation-nav-preview-portal")
                .role("none")
                .absolute(0.0, 0.0)
                .portal(opencode_ui::portal::POPOVERS, card),
        );
    }
    inner
}

fn item_stamp(s: &App, session: &str, marks: &Marks) -> (u64, usize, usize, u64) {
    let transcripts = rune::Tracked::untracked(&s.transcripts);
    let (rev, len, ptr) = transcripts.get(session).map_or((0, 0, 0), |t| {
        (t.structural_rev(), t.messages.len(), t.messages.as_ptr() as usize)
    });
    let generation = marks.drawn_rows().map_or(0, |(rows, _)| rows.generation);
    (rev, len, ptr, generation)
}

/// The prompt whose turn crosses the reading anchor (25% down the viewport).
fn active_prompt(marks: &Marks) -> Option<String> {
    let view = marks.view_drawn_rect()?;
    let anchor_y = view[1] + marks.header_inset() + view[3] * ANCHOR_RATIO;
    let mut out = None;
    marks.with_visible(|keys| {
        let mut anchor: Option<&str> = None;
        let mut first: Option<&str> = None;
        for key in keys {
            let Some(rect) = marks.row_drawn_rect(key) else { continue };
            if first.is_none() {
                first = Some(key.as_str());
            }
            if rect[1] <= anchor_y {
                anchor = Some(key.as_str());
            }
        }
        let Some(anchor) = anchor.or(first) else { return };
        let mut found = None;
        for key in keys {
            if let Some(id) = prompt_of_key(key) {
                found = Some(id.to_owned());
            }
            if key == anchor {
                break;
            }
        }
        out = found.or_else(|| first.and_then(|key| prompt_in_projection(marks, key)));
    });
    out
}

/// A prompt row's id: user bubbles are `u-{id}` and their images `ui-{id}`.
fn prompt_of_key(key: &str) -> Option<&str> {
    let id = key.strip_prefix("ui-").or_else(|| key.strip_prefix("u-"))?;
    (!id.is_empty()).then_some(id)
}

/// The nearest prompt above the first visible row, for a viewport scrolled inside a long turn.
fn prompt_in_projection(marks: &Marks, first_key: &str) -> Option<String> {
    let (rows, shown) = marks.drawn_rows()?;
    let origin = shown.clone().find(|&i| rows.get(i).is_some_and(|r| r.key == first_key))?;
    for i in (0..origin).rev() {
        let Some(row) = rows.get(i) else { continue };
        if matches!(row.content, RowContent::User { .. } | RowContent::UserImages { .. })
            && let Some(id) = prompt_of_key(&row.key)
        {
            return Some(id.to_owned());
        }
    }
    None
}

fn preview_for(s: &App, session: &str, prompt: &str) -> String {
    let _paused = rune::tracked::Paused::new();
    let transcripts = rune::Tracked::untracked(&s.transcripts);
    let Some(t) = transcripts.get(session) else { return String::new() };
    let text = t
        .hot_index_of(prompt)
        .and_then(|i| match t.messages.get(i) {
            Some(Message::User { text, .. }) => Some(text.as_cow()),
            _ => None,
        })
        .or_else(|| {
            t.messages.iter().find_map(|m| match m {
                Message::User { id, text } if id == prompt => Some(text.as_cow()),
                _ => None,
            })
        });
    text.map_or_else(String::new, |raw| preview_text(&raw))
}

/// Flattens a prompt's Markdown into one preview line, cut at 280 characters.
fn preview_text(raw: &str) -> String {
    let bound = &raw[..raw.char_indices().nth(2_000).map_or(raw.len(), |(i, _)| i)];
    let mut clean = String::with_capacity(bound.len());
    let mut chars = bound.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '[' => {
                let mut label = String::new();
                let mut closed = false;
                for l in chars.by_ref() {
                    if l == ']' {
                        closed = true;
                        break;
                    }
                    label.push(l);
                }
                if closed && chars.peek() == Some(&'(') {
                    let mut depth = 0usize;
                    for u in chars.by_ref() {
                        match u {
                            '(' => depth += 1,
                            ')' => {
                                depth = depth.saturating_sub(1);
                                if depth == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    clean.push_str(&label);
                } else {
                    clean.push('[');
                    clean.push_str(&label);
                    if closed {
                        clean.push(']');
                    }
                }
            }
            '`' | '*' | '_' | '>' | '#' | '~' => clean.push(' '),
            c if c.is_whitespace() => clean.push(' '),
            c => clean.push(c),
        }
    }
    let collapsed = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= 280 {
        return collapsed;
    }
    let mut cut: String = collapsed.chars().take(279).collect();
    let keep = cut.trim_end().len();
    cut.truncate(keep);
    cut.push('…');
    cut
}

fn hover_changed(s: &mut App, prompt: &str, inside: bool, tx: &mut Tx) {
    let Some(nav) = s.kernel.slots.try_untracked(&NAV) else { return };
    let mut cur = nav.hovered.borrow_mut();
    let changed = if inside {
        if cur.as_deref() == Some(prompt) {
            false
        } else {
            *cur = Some(prompt.to_owned());
            true
        }
    } else if cur.as_deref() == Some(prompt) {
        *cur = None;
        true
    } else {
        false
    };
    if changed {
        drop(cur);
        let _ = crate::view::invalidate_conversation_nav(s);
        tx.instant();
    } else {
        tx.live_only();
    }
}

fn pressed(s: &mut App, session: &str, prompt: &str, tx: &mut Tx) {
    tx.instant();
    if !crate::message_nav::jump_to(s, session, prompt, tx) {
        return;
    }
    if let Some(nav) = s.kernel.slots.try_untracked(&NAV) {
        *nav.active.borrow_mut() = Some(prompt.to_owned());
        *nav.session.borrow_mut() = session.into();
    }
    let _ = crate::view::invalidate_conversation_nav(s);
}
