use crate::sp;
use gpui::{
    div, prelude::*, AnyElement, App, ClickEvent, Div, ElementId, Hsla, SharedString, Stateful,
    Window,
};

use crate::{icons::Icon, theme::Theme};

/// What a button shows: text, one of the drawn icons, or an icon with text
/// after it. Icons are drawn (see `icons`) rather than Unicode symbols,
/// which depend on whichever fallback font has them: some come out as
/// colour emoji, at odd sizes, or as empty boxes.
pub enum Glyph {
    Text(SharedString),
    Icon(Icon),
    IconText(Icon, SharedString),
}

impl From<Icon> for Glyph {
    fn from(icon: Icon) -> Self {
        Glyph::Icon(icon)
    }
}

impl From<&str> for Glyph {
    fn from(text: &str) -> Self {
        Glyph::Text(SharedString::from(text.to_string()))
    }
}

impl From<String> for Glyph {
    fn from(text: String) -> Self {
        Glyph::Text(text.into())
    }
}

impl From<SharedString> for Glyph {
    fn from(text: SharedString) -> Self {
        Glyph::Text(text)
    }
}

impl<T: Into<SharedString>> From<(Icon, T)> for Glyph {
    fn from((icon, text): (Icon, T)) -> Self {
        Glyph::IconText(icon, text.into())
    }
}

impl Glyph {
    /// The glyph as an element, its icon `size` points square in `color`
    /// (text takes the colour it's given by its parent).
    pub fn render(self, size: f32, color: Hsla) -> AnyElement {
        match self {
            Glyph::Text(text) => text.into_any_element(),
            Glyph::Icon(icon) => crate::icons::icon(icon, size, color).into_any_element(),
            Glyph::IconText(icon, text) => div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(crate::icons::icon(icon, size, color))
                .child(text)
                .into_any_element(),
        }
    }
}

/// A small, chrome-style text/icon button used in the title bar and status
/// bar (import, grid/loupe toggle, mode switch, etc).
pub fn chrome_button(
    id: impl Into<ElementId>,
    label: impl Into<Glyph>,
    selected: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    chrome_icon_button(id, label, None, selected, theme, on_click)
}

/// A chrome button styled as a tab (the Library / Develop / Export mode
/// switch): rounded only along the top, so it reads as a tab on the bar.
pub fn chrome_tab(
    id: impl Into<ElementId>,
    label: impl Into<Glyph>,
    selected: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    chrome_base(id, label, None, selected, theme, on_click).rounded_t_md()
}

/// A chrome tab hanging from the top of a toolbar (the Library's Loupe /
/// Grid switch): rounded only along the bottom.
pub fn chrome_bottom_tab(
    id: impl Into<ElementId>,
    label: impl Into<Glyph>,
    selected: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    chrome_base(id, label, None, selected, theme, on_click).rounded_b_md()
}

/// A chrome button for an icon with no text label, so it carries a tooltip.
pub fn chrome_icon_button(
    id: impl Into<ElementId>,
    label: impl Into<Glyph>,
    tooltip: Option<SharedString>,
    selected: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    chrome_base(id, label, tooltip, selected, theme, on_click)
}

fn chrome_base(
    id: impl Into<ElementId>,
    label: impl Into<Glyph>,
    tooltip: Option<SharedString>,
    selected: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let theme = *theme;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(sp(24.0))
        .px_2()
        .text_xs()
        .cursor_pointer()
        .when(selected, |el| {
            el.bg(theme.accent_muted).text_color(theme.text)
        })
        .when(!selected, |el| {
            el.text_color(theme.text_muted)
                .hover(|el| el.bg(theme.surface_elevated).text_color(theme.text))
        })
        .child(label.into().render(
            14.0,
            if selected { theme.text } else { theme.text_muted },
        ))
        .when_some(tooltip, |el, text| {
            el.tooltip(crate::tooltip::tip(text, &theme))
        })
        .on_click(on_click)
}

/// A tiny glyph-only button (flag/star/filter-type controls) sized to sit
/// comfortably in the thin bottom status bar.
pub fn glyph_button(
    id: impl Into<ElementId>,
    glyph: impl Into<Glyph>,
    tooltip: impl Into<SharedString>,
    color: gpui::Hsla,
    active: bool,
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let theme = *theme;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(sp(20.0))
        .cursor_pointer()
        .text_color(if active { color } else { theme.text_faint })
        .hover(|el| el.bg(theme.surface_elevated))
        .child(glyph.into().render(12.0, if active { color } else { theme.text_faint }))
        .tooltip(crate::tooltip::tip(tooltip, &theme))
        .on_click(on_click)
}
