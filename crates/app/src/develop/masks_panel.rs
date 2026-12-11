//! The Masks panel: what the editing panel shows while the rail's Masks
//! tab is picked. It gathers everything about local adjustments in one
//! place, so the adjustments panel stays uncluttered:
//!
//! - **New mask**: the tools that make one (by hand or found by a model).
//! - **Layers**: the masks, each with the parts joined to it.
//! - the selected mask: how it shows (the overlay and its colour, and a
//!   before / after of just this mask), how it combines with the others,
//!   its shape, its adjustments and its colour grading.
//!
//! Combining follows Lightroom: pick a mask, then Add, Subtract or
//! Intersect, then make the part (drag a linear or radial, paint, or
//! click Range / Subject / Sky / Background). The part reshapes the
//! mask; the mask's own adjustments apply to the result.

use gpui::{div, prelude::*, px, AnyElement, ClickEvent, Context, SharedString};
use rustyedit_core::{settings::MaskOverlayColor, MaskCombine};
use rustyedit_ui::sp;

use crate::workspace::Workspace;

impl Workspace {
    /// Shows the Masks panel in the editing panel's place (`true`) or the
    /// adjustments again. Leaving it stops comparing and any pending join.
    pub(crate) fn show_masks_panel(&mut self, open: bool, cx: &mut Context<Self>) {
        self.develop_ui.masks_panel = open;
        if !open {
            let ui = &mut self.develop_ui.gradients;
            ui.join = None;
            ui.compare = false;
        }
        cx.notify();
    }

    pub(super) fn masks_panel_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(develop) = self.catalog.selected_asset().map(|a| a.develop) else {
            return Vec::new();
        };
        let theme = self.theme;

        let mut create = vec![self.mask_tool_row(cx), self.auto_mask_buttons(cx)];
        if let Some(banner) = self.join_banner(&develop, cx) {
            create.push(banner);
        } else if let Some(hint) = self.mask_tool_hint() {
            create.push(
                div()
                    .text_size(sp(rustyedit_ui::type_size::CAPTION))
                    .text_color(theme.text_faint)
                    .child(hint)
                    .into_any_element(),
            );
        }
        create.push(self.blur_background_button(cx));

        let mut sections = vec![
            self.disclosure("masks-create", "New mask", create, cx),
            self.disclosure("masks-layers", "Layers", self.gradient_list(&develop, cx), cx),
        ];
        let list = &develop.gradients;
        if let Some((ix, gradient)) = self
            .develop_ui
            .gradients
            .selected
            .and_then(|ix| list.as_slice().get(ix).map(|g| (ix, *g)))
        {
            let joined = list.combine_of(ix) != MaskCombine::New;
            // The selected mask: its name, how it shows and how it
            // combines, as a card like the sections around it.
            let mut top = vec![div()
                .text_size(sp(rustyedit_ui::type_size::CAPTION))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme.text_faint)
                .child(format!(
                    "{} {}{}",
                    gradient.kind.label().to_uppercase(),
                    ix + 1,
                    if joined { " \u{00B7} PART" } else { "" }
                ))
                .into_any_element()];
            top.push(self.mask_view_row(ix, cx));
            top.extend(self.mask_combine_rows(ix, &gradient, joined, cx));
            if joined {
                top.push(self.joined_note(ix, cx));
            }
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .mx_1p5()
                    .my_0p5()
                    .px_2()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.accent.opacity(0.5))
                    .bg(theme.background.opacity(0.45))
                    .children(top)
                    .into_any_element(),
            );
            sections.push(self.disclosure(
                "masks-shape",
                "Mask",
                self.mask_shape_controls(ix, &gradient, cx),
                cx,
            ));
            if !joined {
                sections.push(self.disclosure(
                    "masks-adjust",
                    "Adjustments",
                    self.mask_adjust_controls(ix, &gradient, cx),
                    cx,
                ));
                sections.push(self.disclosure(
                    "masks-grading",
                    "Colour grading",
                    self.mask_grading_controls(ix, &gradient, cx),
                    cx,
                ));
            }
        }
        sections
    }

    /// While an Add / Subtract / Intersect waits for its part: what to do
    /// next, and a way out.
    fn join_banner(
        &self,
        develop: &rustyedit_core::DevelopSettings,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ui = &self.develop_ui.gradients;
        let combine = ui.join?;
        let base = develop.gradients.group_base(ui.selected?);
        let name = develop
            .gradients
            .as_slice()
            .get(base)
            .map(|g| format!("{} {}", g.kind.label(), base + 1))?;
        let theme = self.theme;
        let text = match combine {
            MaskCombine::Add => format!("Make the part to add to {name}"),
            MaskCombine::Subtract => format!("Make the part to take away from {name}"),
            MaskCombine::Intersect => format!("Make the part to keep of {name}"),
            MaskCombine::New => return None,
        };
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(theme.accent_muted.opacity(0.6))
                .text_size(sp(rustyedit_ui::type_size::SMALL))
                .text_color(theme.text)
                .child(div().flex_1().child(text))
                .child(
                    div()
                        .id("masks-join-cancel")
                        .cursor_pointer()
                        .text_color(theme.text_muted)
                        .hover(|el| el.text_color(theme.text))
                        .child("Cancel")
                        .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                            this.develop_ui.gradients.join = None;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    /// Show the mask (in the chosen colour) and compare the photo with
    /// and without it.
    pub(super) fn mask_view_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let ui = &self.develop_ui.gradients;
        let current = self.settings.develop.mask_overlay;
        let swatches = MaskOverlayColor::ALL.iter().map(|&colour| {
            let [r, g, b] = colour.rgb();
            let fill = gpui::rgb(((r as u32) << 16) | ((g as u32) << 8) | b as u32);
            let chosen = colour == current;
            div()
                .id(SharedString::from(format!("mask-colour-{}", colour.label())))
                .size(sp(14.0))
                .rounded_full()
                .bg(fill)
                .border_2()
                .border_color(if chosen { theme.text } else { theme.border_subtle })
                .cursor_pointer()
                .tooltip(rustyedit_ui::tip(
                    format!("Show masks in {}", colour.label().to_lowercase()),
                    &theme,
                ))
                .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    this.update_settings(|s| s.develop.mask_overlay = colour, cx);
                    // Picking a colour means wanting to see it.
                    this.develop_ui.gradients.show_mask = true;
                    cx.notify();
                }))
                .into_any_element()
        });
        let show = super::auto::small_button(
            "masks-show-overlay",
            rustyedit_ui::Icon::View,
            "Overlay",
            "Paint the mask over the photo, to see what it covers",
            ui.show_mask,
            true,
            &theme,
            cx.listener(|this, _: &ClickEvent, _w, cx| {
                let ui = &mut this.develop_ui.gradients;
                ui.show_mask = !ui.show_mask;
                cx.notify();
            }),
        );
        let compare = super::auto::small_button(
            "masks-compare",
            rustyedit_ui::Icon::BeforeAfter,
            if ui.compare { "Showing before" } else { "Before" },
            "Show the photo without this mask's adjustments, to compare; click again for after",
            ui.compare,
            true,
            &theme,
            cx.listener(move |this, _: &ClickEvent, _w, cx| {
                let ui = &mut this.develop_ui.gradients;
                ui.selected = Some(index);
                ui.compare = !ui.compare;
                cx.notify();
            }),
        );
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(div().flex().flex_row().gap_1().child(show).child(compare))
            .child(div().flex().flex_row().gap(px(5.0)).children(swatches))
            .into_any_element()
    }

    /// How the mask combines: for a part, which way it's joined (or made
    /// a mask of its own); for any, buttons to join a new part to it.
    pub(super) fn mask_combine_rows(
        &self,
        index: usize,
        gradient: &rustyedit_core::Gradient,
        joined: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme;
        let pending = self.develop_ui.gradients.join;
        let mut rows = Vec::new();
        if joined {
            let segments = MaskCombine::ALL.iter().map(|&mode| {
                let on = gradient.combine == mode;
                div()
                    .id(SharedString::from(format!("mask-combine-{}", mode.label())))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(sp(22.0))
                    .cursor_pointer()
                    .text_size(sp(rustyedit_ui::type_size::SMALL))
                    .when(on, |el| el.bg(theme.accent_muted).text_color(theme.text))
                    .when(!on, |el| {
                        el.text_color(theme.text_muted)
                            .hover(|el| el.bg(theme.surface_elevated).text_color(theme.text))
                    })
                    .tooltip(rustyedit_ui::tip(
                        match mode {
                            MaskCombine::New => "Make this its own mask, with its own adjustments",
                            MaskCombine::Add => "Add this area to the mask",
                            MaskCombine::Subtract => "Take this area away from the mask",
                            MaskCombine::Intersect => "Keep only where the mask and this overlap",
                        },
                        &theme,
                    ))
                    .child(if mode == MaskCombine::New { "Separate" } else { mode.label() })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        this.set_mask_combine(index, mode, cx);
                    }))
                    .into_any_element()
            });
            rows.push(
                div()
                    .flex()
                    .flex_row()
                    .rounded_md()
                    .overflow_hidden()
                    .border_1()
                    .border_color(theme.border_subtle)
                    .children(segments)
                    .into_any_element(),
            );
        }
        let join_button = |mode: MaskCombine, id: &'static str, label: &'static str, tip: &'static str| {
            super::auto::small_button(
                id,
                match mode {
                    MaskCombine::Subtract => rustyedit_ui::Icon::Minus,
                    MaskCombine::Intersect => rustyedit_ui::Icon::Masks,
                    _ => rustyedit_ui::Icon::Plus,
                },
                label,
                tip,
                pending == Some(mode),
                true,
                &theme,
                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    let ui = &mut this.develop_ui.gradients;
                    ui.selected = Some(index);
                    ui.join = if ui.join == Some(mode) { None } else { Some(mode) };
                    // The new part is made fresh, not painted onto this one.
                    ui.paint_layer = false;
                    cx.notify();
                }),
            )
        };
        rows.push(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .text_size(sp(rustyedit_ui::type_size::SMALL))
                        .text_color(theme.text_faint)
                        .child("Combine"),
                )
                .child(join_button(
                    MaskCombine::Add,
                    "masks-join-add",
                    "Add",
                    "Add another area to this mask: then make it with any mask tool",
                ))
                .child(join_button(
                    MaskCombine::Subtract,
                    "masks-join-subtract",
                    "Subtract",
                    "Take an area away from this mask: then make it with any mask tool",
                ))
                .child(join_button(
                    MaskCombine::Intersect,
                    "masks-join-intersect",
                    "Intersect",
                    "Keep only the part of this mask inside another: then make it with any mask tool",
                ))
                .into_any_element(),
        );
        rows
    }

    /// For a part: its adjustments are its mask's.
    pub(super) fn joined_note(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let Some(list) = self.catalog.selected_asset().map(|a| a.develop.gradients) else {
            return div().into_any_element();
        };
        let base = list.group_base(index);
        let name = list
            .as_slice()
            .get(base)
            .map(|g| format!("{} {}", g.kind.label(), base + 1))
            .unwrap_or_default();
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_2()
            .text_size(sp(rustyedit_ui::type_size::SMALL))
            .text_color(theme.text_faint)
            .child(format!("This part shapes {name}, whose adjustments apply."))
            .child(
                div()
                    .id("masks-edit-base")
                    .flex_shrink_0()
                    .cursor_pointer()
                    .text_color(theme.accent)
                    .hover(|el| el.text_color(theme.text))
                    .child("Edit adjustments")
                    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        this.develop_ui.gradients.selected = Some(base);
                        this.develop_ui.gradients.join = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// Joins layer `index` to the mask before it as `mode`, or makes it a
    /// mask of its own (`New`), which starts from its group's adjustments
    /// so it doesn't silently do nothing.
    fn set_mask_combine(&mut self, index: usize, mode: MaskCombine, cx: &mut Context<Self>) {
        self.edit_gradients("Combine masks", cx, |d| {
            let base = d.gradients.group_base(index);
            let adjust = d.gradients.as_slice().get(base).map(|g| g.adjust);
            if let Some(g) = d.gradients.get_mut(index) {
                if mode == MaskCombine::New && g.combine != MaskCombine::New {
                    g.adjust = adjust.unwrap_or_default();
                }
                g.combine = mode;
            }
        });
        cx.notify();
    }
}
