use crate::sp;
use gpui::{div, prelude::*};
use rustyedit_core::Flag;

use crate::theme::Theme;

/// A small read-only icon badge for a cull flag. Renders nothing for
/// `Flag::Unflagged` so unflagged grid cells stay visually clean.
pub fn flag_badge(flag: Flag, theme: &Theme) -> impl IntoElement {
    let theme = *theme;
    let icon = match flag {
        Flag::Unflagged => None,
        Flag::Picked => Some(crate::icons::icon(crate::Icon::Flag, 11.0, theme.pick)),
        Flag::Rejected => Some(crate::icons::icon(crate::Icon::Close, 11.0, theme.reject)),
    };

    div()
        .flex()
        .items_center()
        .justify_center()
        .size(sp(16.0))
        .children(icon)
}
