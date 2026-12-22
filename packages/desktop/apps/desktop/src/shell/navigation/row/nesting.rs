//! How a session row nests under its parent: the indent step, where a row's content starts, and the
//! guide lines that join a parent to its subagents.

use opencode_ui::palette::Pal;
use opencode_ui::virtual_key::with_u64_key;
use rune::{El, el};

const INDENT_STEP: f32 = 16.0;

/// Logical-start padding for a row at `depth`.
pub(super) fn row_start(depth: usize) -> f32 {
    if depth == 0 {
        return 8.0;
    }
    depth as f32 * INDENT_STEP + 8.0
}

fn rail(p: &Pal, parent_depth: usize, top: f32, bottom: f32) -> El {
    let x = row_start(parent_depth) + 7.5;
    el().pin(Some(x), Some(top), None, Some(bottom)).w(1.0).fill(p.q.border_strong)
}

/// Virtual rows paint their own segment, including the gap above them. Carry outer
/// rails through deeper branches and stop each one at its last descendant.
pub(super) fn guides(p: &Pal, depth: usize, next_depth: usize, trim: f32) -> impl Iterator<Item = El> + '_ {
    (0..depth).map(move |parent| {
        let bottom = if parent < next_depth { 0.0 } else { trim };
        with_u64_key("guide-", parent as u64, |k| {
            rail(p, parent, -super::ROW_GAP, bottom).key(k)
        })
    })
}
