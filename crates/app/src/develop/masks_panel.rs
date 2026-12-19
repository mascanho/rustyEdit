//! The Masks panel: what the editing panel shows while the rail's Masks
//! tab is picked. The masks themselves (the tools that make them, the
//! layers, the overlay) are in the Masks sub-panel beside it
//! (`mask_subpanel`); this panel gives its height to the selected mask:
//! its name, how a part joins its mask, its shape, its adjustments and
//! its colour grading.
//!
//! Combining follows Lightroom: pick a mask, then Add, Subtract or
//! Intersect, then make the part (drag a linear or radial, paint, or
//! click Range / Subject / Sky / Background). The part reshapes the
//! mask; the mask's own adjustments apply to the result.

use gpui::{div, prelude::*, AnyElement, ClickEvent, Context, SharedString};
use rustyedit_core::MaskCombine;
use rustyedit_ui::sp;

use crate::workspace::Workspace;

impl Workspace {
    /// Shows the Masks panel in the editing panel's place (`true`) or the
    /// adjustments again. Leaving it stops comparing and any pending join.
    pub(crate) fn show_masks_panel(&mut self, open: bool, cx: &mut Context<Self>) {
        self.develop_ui.masks_panel = open;
        let ui = &mut self.develop_ui.gradients;
        ui.hover_layer = None;
        if !open {
            ui.join = None;
            ui.compare = false;
        }
        // Renders the sub-panel's layer thumbnails (or stops making them).
        self.request_preview_update(cx);
        cx.notify();
    }

    /// Done: puts the mask tools down, lets go of the selected mask (so
    /// its handles and overlay leave the photo) and goes back to the
    /// adjustments.
    pub(crate) fn close_masks(&mut self, cx: &mut Context<Self>) {
        let ui = &mut self.develop_ui.gradients;
        ui.tool = None;
        ui.range_pick = None;
        ui.selected = None;
        self.show_masks_panel(false, cx);
    }

    pub(super) fn masks_panel_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(develop) = self.catalog.selected_asset().map(|a| a.develop) else {
            return Vec::new();
        };
        let theme = self.theme;

        let mut sections = Vec::new();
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
            top.extend(self.mask_combine_rows(ix, &gradient, joined, cx));
            if joined {
                top.push(self.joined_note(ix, cx));
            }
            // A mask is just named; a part also says how it joins, in a
            // card.
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap_2()
                    .mx_1p5()
                    .my_0p5()
                    .px_2()
                    .py_2()
                    .when(joined, |el| {
                        el.rounded_md()
                            .border_1()
                            .border_color(theme.accent.opacity(0.5))
                            .bg(theme.background.opacity(0.45))
                    })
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
        } else {
            sections.push(self.masks_panel_hint(list.is_empty()));
        }
        sections
    }

    /// While an Add / Subtract / Intersect waits for its part: what to do
    /// next, and a way out.
    pub(super) fn join_banner(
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

    /// With no mask selected: where the masks are.
    fn masks_panel_hint(&self, empty: bool) -> AnyElement {
        let theme = self.theme;
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .mx_2()
            .my_3()
            .px_3()
            .py_4()
            .rounded_md()
            .border_1()
            .border_color(theme.border_subtle)
            .child(rustyedit_ui::icon(rustyedit_ui::Icon::Layers, 22.0, theme.text_faint))
            .child(
                div()
                    .text_center()
                    .text_size(sp(rustyedit_ui::type_size::BODY))
                    .text_color(theme.text_muted)
                    .child(if empty {
                        "Make a mask with the tools in the Masks column beside this panel."
                    } else {
                        "Pick a mask in the Masks column to edit its shape and adjustments."
                    }),
            )
            .into_any_element()
    }

    /// For a part: which way it joins its mask (or made a mask of its
    /// own). Joining a new part is in the sub-panel.
    pub(super) fn mask_combine_rows(
        &self,
        index: usize,
        gradient: &rustyedit_core::Gradient,
        joined: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme;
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
