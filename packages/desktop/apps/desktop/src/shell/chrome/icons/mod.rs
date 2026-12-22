//! Tab shortcut keycaps shown while Mod is held.

use crate::palette::Pal;
use project_icon::Palette;
use rune::El;

pub fn palette(p: &Pal) -> Palette {
    Palette {
        dark: p.dark,
        forced: p.forced,
        avatars: p.avatars,
        fg: p.avatar_fg,
        ink: p.text,
        bg: p.bg_base,
        tile: p.layer3,
        ring: if p.forced { p.q.border_strong } else { p.ring },
    }
}

/// Crisp `1..=9` shortcut keycap revealed while Mod is held.
pub fn shortcut_badge(p: &Pal, shortcut: usize) -> El {
    project_icon::shortcut(&palette(p), &shortcut.to_string(), 16.0)
}
