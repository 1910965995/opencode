//! What the timeline shows of a call, where, and how: Desktop's New timeline's rules
//! (`session-ui/src/timeline-next/rules.ts`). Each tool has a category (the Timeline detail
//! setting that places it), a mode (what the agent was doing, which names its group: Explored,
//! Edited, Ran, Used) and a layout (a line of activity, a file, or work that runs on).

use opencode_kit::model::{Message, Part, ToolFileSummary, ToolPayload, ToolStatus, ToolSummary, Transcript};
use serde_json::Value;

use crate::detail::{Category, Detail, Placement};
use crate::turns::Loc;

/// What the agent was doing with a call (`ToolMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Explore,
    Edit,
    Run,
    Tool,
}

/// How a call shows when it stands on its own (`ToolLayout`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// One line of activity.
    Line,
    /// A file's name and changes, opening to its diff.
    File,
    /// Work that runs on: a subagent, or a shell started in the background. Started together,
    /// such calls count in one events row ("Started 2 subagents", `rules.ts:22-23`).
    Event,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub name: &'static str,
    pub category: Category,
    pub mode: Mode,
    pub layout: Layout,
    /// Shows only once settled, and never folds into a group (a question).
    pub alone: bool,
    /// Never shows (to-dos).
    pub hidden: bool,
}

/// A tool's current name: sessions migrated from v1 keep the old ones (`renamed`).
pub fn current_name(name: &str) -> &str {
    match name {
        "bash" => "shell",
        "task" => "subagent",
        "apply_patch" | "multiedit" => "patch",
        other => other,
    }
}

pub fn rule_bg(name: &str, background: bool) -> Rule {
    let name = current_name(name);
    let r = |name: &'static str, category, mode, layout| Rule {
        name,
        category,
        mode,
        layout,
        alone: false,
        hidden: false,
    };
    let explore = |n| r(n, Category::Tools, Mode::Explore, Layout::Line);
    let file = |n| r(n, Category::Edit, Mode::Edit, Layout::File);
    match name {
        "read" => explore("read"),
        "list" => explore("list"),
        "glob" => explore("glob"),
        "grep" => explore("grep"),
        "webfetch" => explore("webfetch"),
        "websearch" => explore("websearch"),
        "skill" => explore("skill"),
        "codemode_search" => explore("codemode_search"),
        "edit" => file("edit"),
        "write" => file("write"),
        "patch" => file("patch"),
        "shell" if background => r("shell", Category::Shell, Mode::Run, Layout::Event),
        "shell" => r("shell", Category::Shell, Mode::Run, Layout::Line),
        "execute" => r("execute", Category::Shell, Mode::Run, Layout::Line),
        "subagent" => r("subagent", Category::Subagents, Mode::Tool, Layout::Event),
        "question" => Rule { alone: true, ..r("question", Category::Tools, Mode::Tool, Layout::Line) },
        "todowrite" => Rule { hidden: true, ..r("todowrite", Category::Tools, Mode::Tool, Layout::Line) },
        _ => r("", Category::Tools, Mode::Tool, Layout::Line),
    }
}

/// Call `name`'s rule (`toolRule`). A shell the agent started in the background reports back
/// like a subagent, so it lays out as an event.
pub fn rule_summary(name: &str, summary: &ToolSummary) -> Rule {
    rule_bg(name, summary.input.input_background == Some(true))
}

/// `session.tool.called` sets `time.ran` before permission is granted. The shell reports
/// its ID only after spawn; a final result can replace that progress metadata.
pub(super) fn shell_started(status: &ToolStatus, summary: &ToolSummary) -> bool {
    *status == ToolStatus::Completed
        || summary.shell_id().is_some()
        || summary.exit().is_some()
        || summary.timeout
        || summary.interrupted
        || summary.has_clean_output()
}

pub fn stopped_msg(status: &ToolStatus, message: Option<&str>) -> bool {
    *status == ToolStatus::Error
        && message.is_some_and(|m| m == "Command cancelled" || crate::timeline::interrupted(m))
}

/// Whether the user stopped a call, by stopping the turn or cancelling its command (`toolStopped`).
pub fn stopped_summary(status: &ToolStatus, summary: &ToolSummary) -> bool {
    stopped_msg(status, summary.error())
}

fn tool_has_group_header(name: &str, payload: &ToolPayload, detail: &Detail) -> bool {
    let rule = rule_summary(name, payload.summary());
    !rule.hidden
        && !rule.alone
        && rule.layout != Layout::Event
        && detail.placement(rule.category) == Placement::Grouped
}

/// Whether the turn containing `anchor` already draws an activity group header (the summary line
/// that carries counts and elapsed time).
pub(crate) fn has_activity_header(t: &Transcript, anchor: usize, detail: &Detail) -> bool {
    let end = anchor.saturating_add(1).min(t.messages.len());
    let start = t.prev_turn_boundary_before(end).map_or(0, |i| i + 1);
    t.messages[start..end].iter().rev().any(|m| match m {
        Message::Assistant(a) => a.parts.iter().rev().any(|p| match p {
            Part::Tool(t) => tool_has_group_header(t.name.as_str(), &t.payload, detail),
            _ => false,
        }),
        _ => false,
    })
}

/// Whether a thought block starting at `first` follows any visible grouped tool call in its turn.
pub(crate) fn thought_has_prior_header(t: &Transcript, turn_start: usize, first: Loc, detail: &Detail) -> bool {
    let last_entry = turn_start + first.entry as usize;
    let end = last_entry.saturating_add(1).min(t.messages.len());
    for (mi, msg) in t.messages.iter().enumerate().take(end).skip(turn_start) {
        let Message::Assistant(a) = msg else { continue };
        let limit = if mi == last_entry {
            (first.part as usize).min(a.parts.len())
        } else {
            a.parts.len()
        };
        if a.parts[..limit].iter().any(|p| match p {
            Part::Tool(t) => tool_has_group_header(t.name.as_str(), &t.payload, detail),
            _ => false,
        }) {
            return true;
        }
    }
    false
}

/// The changes a script made to files, in order, one per change (`scriptChanges`,
/// `session-ui/src/timeline/facts.ts`): its `metadata.files` while it runs and once it ends in the
/// foreground, each with its offset in that array.
pub fn script_change_summaries<'a>(
    name: &str,
    status: &ToolStatus,
    summary: &'a ToolSummary,
) -> impl Iterator<Item = (usize, &'a ToolFileSummary)> + 'a {
    let shown = shows_changes_summary(name, status, summary);
    summary.files().iter().filter(move |f| shown && f.script_valid).map(|f| (f.raw_index, f))
}

/// The change at offset `raw` of a script's `metadata.files`, where [`script_change_summaries`] lists it.
pub fn script_change_summary_at<'a>(
    name: &str,
    status: &ToolStatus,
    summary: &'a ToolSummary,
    raw: usize,
) -> Option<&'a ToolFileSummary> {
    shows_changes_summary(name, status, summary)
        .then(|| summary.files().iter().find(|f| f.raw_index == raw && f.script_valid))
        .flatten()
}

pub fn shows_changes_summary(name: &str, status: &ToolStatus, summary: &ToolSummary) -> bool {
    name == "execute"
        && *status != ToolStatus::Pending
        && summary.job_id_is_absent()
        && !(*status == ToolStatus::Completed && summary.meta_background == Some(true))
}

/// A change's line count (`additions`, `deletions`) as a whole number: `1.0` is 1, and anything
/// that isn't a count is 0.
pub fn count(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_f64().filter(|f| f.is_finite() && *f >= 0.0).map(|f| f as u64))
        .unwrap_or(0)
}

/// Whether a call failed (`toolFailed`): a call the user stopped did not.
pub fn failed_summary(name: &str, status: &ToolStatus, summary: &ToolSummary) -> bool {
    !stopped_summary(status, summary)
        && crate::detail::failed_summary(current_name(name), status, summary)
}
