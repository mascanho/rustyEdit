//! The Masks sub-panel: a narrow column beside the editing panel, shown
//! while the rail's Masks tab is open, that holds the masks as layers so
//! the editing panel can give its whole height to the selected mask's
//! settings. From top to bottom:
//!
//! - a header with Done, which puts the mask tools away and goes back to
//!   the adjustments;
//! - Add a mask: the tools as icon tiles (by hand: Linear, Radial, Brush,
//!   Range; found by a model: Subject, Sky, Background; and the Blur
//!   background shortcut), with what to do next once one is picked;
//! - the layers, front-most first: each with a thumbnail of the photo with
//!   its mask painted on, its name and an eye; a mask's parts sit indented
//!   under it, marked with how they join. Hovering a layer paints its mask
//!   over the photo. The selected mask's card ends in its actions: join a
//!   part (add, subtract, intersect), reorder, duplicate, delete;
//! - pinned at the bottom: the overlay (and its colour) and a before /
//!   after of the selected mask.

use gpui::{
    div, img, prelude::*, px, AnyElement, ClickEvent, Context, ImageSource, ObjectFit,
    SharedString,
};
use rustyedit_core::{
    settings::{DockSide, MaskOverlayColor},
    Gradient, GradientKind, MaskCombine, MAX_GRADIENTS,
};
use rustyedit_ui::{sp, Icon};

use super::gradients::{combine_icon, kind_icon};
use crate::workspace::Workspace;

/// The sub-panel's width, in points.
const SUBPANEL_WIDTH: f32 = 212.0;
/// A layer thumbnail's size, in points.
const THUMB: (f32, f32) = (52.0, 36.0);

impl Workspace {
    /// The sub-panel, if it shows: while the Masks tab is open and the
    /// editing panel isn't folded away.
    pub(super) fn render_mask_subpanel(&self, side: DockSide, cx: &mut Context<Self>) -> Option<AnyElement> {
        let collapsed = match side {
            DockSide::Left => self.left_panel_collapsed,
            DockSide::Right => self.right_panel_collapsed,
        };
        if !self.develop_ui.masks_panel || collapsed {
            return None;
        }
        let asset = self.catalog.selected_asset()?;
        let (asset_id, develop) = (asset.id, asset.develop);
        let theme = self.theme;
        let count = develop.gradients.len();

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .pl_2()
            .pr_1p5()
            .h(sp(34.0))
            .border_b_1()
            .border_color(theme.border_subtle)
            .child(rustyedit_ui::icon(Icon::Masks, 14.0, theme.text_muted))
            .child(
                div()
                    .text_size(sp(rustyedit_ui::type_size::BODY))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child("Masks"),
            )
            .child(
                div()
                    .flex_1()
                    .text_size(sp(rustyedit_ui::type_size::CAPTION))
                    .text_color(if count >= MAX_GRADIENTS { theme.danger } else { theme.text_faint })
                    .when(count > 0, |el| el.child(format!("{count}/{MAX_GRADIENTS}"))),
            )
            .child(
                div()
                    .id("mask-subpanel-done")
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .h(sp(22.0))
                    .rounded_md()
                    .bg(theme.accent)
                    .text_size(sp(rustyedit_ui::type_size::SMALL))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(gpui::white())
                    .cursor_pointer()
                    .hover(|el| el.opacity(0.85))
                    .tooltip(rustyedit_ui::tip(
                        "Done: put the mask tools away and go back to the adjustments",
                        &theme,
                    ))
                    .child(rustyedit_ui::icon(Icon::Check, 12.0, gpui::white()))
                    .child("Done")
                    .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| this.close_masks(cx))),
            );

        // What to do next: a pending join's banner, the picked tool's
        // hint, or nothing.
        let prompt = self.join_banner(&develop, cx).or_else(|| {
            self.mask_tool_hint().map(|hint| {
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(theme.accent_muted.opacity(0.5))
                    .text_size(sp(rustyedit_ui::type_size::CAPTION))
                    .text_color(theme.text)
                    .child(hint)
                    .into_any_element()
            })
        });

        let body = div()
            .id("mask-subpanel-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(sp(0.0))
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap_1p5()
                    .p_2()
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(caption("ADD A MASK", &theme))
                    .child(self.subpanel_tools(cx))
                    .children(prompt),
            )
            .child(self.subpanel_layers(asset_id, &develop, cx));

        let column = div()
            .id("mask-subpanel")
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(sp(SUBPANEL_WIDTH))
            .h_full()
            .bg(theme.surface)
            .border_color(theme.border_subtle)
            .when(side == DockSide::Right, |el| el.border_l_1())
            .when(side == DockSide::Left, |el| el.border_r_1())
            .overflow_hidden()
            .child(header.flex_shrink_0())
            .child(body)
            .when(count > 0, |el| el.child(self.subpanel_view_options(cx)));
        Some(column.into_any_element())
    }

    /// The tools that make a mask, two rows of icon tiles.
    fn subpanel_tools(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let picked = self.develop_ui.gradients.tool;
        let photo = self.source_image.as_ref().map_or(0, |s| s.origin());
        let auto = &self.develop_ui.auto_mask;
        let downloading = auto.download.as_ref().map(|(kind, _)| *kind);
        let tile = |kind: GradientKind, cx: &mut Context<Self>| -> AnyElement {
            let busy = kind
                .auto_mask()
                .is_some_and(|m| auto.finding.contains(&(photo, m)) || downloading == Some(m));
            let tip = match kind {
                GradientKind::Linear => "Linear gradient (M): drag across the photo".to_string(),
                GradientKind::Radial => "Radial gradient (Shift+M): drag out an oval".to_string(),
                GradientKind::Brush => "Brush: paint the area (Alt erases)".to_string(),
                GradientKind::Range => "Range: select by brightness or colour".to_string(),
                GradientKind::Subject => "Subject: select the main subject automatically".to_string(),
                GradientKind::Sky if !rustyedit_automask::is_available(rustyedit_core::AutoMask::Sky) => format!(
                    "Sky: select the sky automatically (a one-time {} MB download)",
                    rustyedit_automask::download_size(rustyedit_core::AutoMask::Sky) / 1_000_000
                ),
                GradientKind::Sky => "Sky: select the sky automatically".to_string(),
                GradientKind::Background => "Background: everything but the subject".to_string(),
            };
            icon_tile(
                SharedString::from(format!("subpanel-tool-{}", kind.label())),
                kind_icon(kind),
                tip,
                picked == Some(kind),
                busy,
                &theme,
                cx.listener(move |this, _: &ClickEvent, _w, cx| match kind {
                    GradientKind::Range => this.add_range_layer(cx),
                    GradientKind::Subject | GradientKind::Sky | GradientKind::Background => {
                        this.add_auto_mask(kind, cx)
                    }
                    _ => this.toggle_photo_tool(kind.into(), cx),
                }),
            )
        };
        let row = |tiles: Vec<AnyElement>| div().flex().flex_row().gap_1().children(tiles);
        let blur = icon_tile(
            "subpanel-tool-blur".into(),
            Icon::Bokeh,
            "Blur background: keep the middle sharp and blur around it".to_string(),
            false,
            false,
            &theme,
            cx.listener(|this, _: &ClickEvent, _w, cx| this.add_background_blur(cx)),
        );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(row(vec![
                tile(GradientKind::Linear, cx),
                tile(GradientKind::Radial, cx),
                tile(GradientKind::Brush, cx),
                tile(GradientKind::Range, cx),
            ]))
            .child(row(vec![
                tile(GradientKind::Subject, cx),
                tile(GradientKind::Sky, cx),
                tile(GradientKind::Background, cx),
                blur,
            ]))
            .into_any_element()
    }

    /// The layers, front-most group first, each group a mask followed by
    /// its parts.
    fn subpanel_layers(
        &self,
        asset: u64,
        develop: &rustyedit_core::DevelopSettings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let list = &develop.gradients;
        let layers = list.as_slice();
        let body = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_1p5()
            .p_2();
        if layers.is_empty() {
            return body
                .items_center()
                .justify_center()
                .gap_2()
                .child(rustyedit_ui::icon(Icon::Masks, 28.0, theme.text_faint.opacity(0.6)))
                .child(
                    div()
                        .text_size(sp(rustyedit_ui::type_size::BODY))
                        .text_color(theme.text_muted)
                        .child("No masks yet"),
                )
                .child(
                    div()
                        .text_center()
                        .text_size(sp(rustyedit_ui::type_size::CAPTION))
                        .text_color(theme.text_faint)
                        .child("Pick a tool above, then edit just that part of the photo."),
                )
                .into_any_element();
        }
        let mut groups = Vec::new();
        let mut base = 0;
        while base < layers.len() {
            let range = list.group_range(base);
            base = range.end;
            groups.push(range);
        }
        let selected = self.develop_ui.gradients.selected;
        let selected_group = selected.map(|ix| list.group_base(ix));
        let cards = groups.into_iter().rev().map(|range| {
            let in_selected = selected_group == Some(range.start);
            let rows: Vec<AnyElement> = range
                .clone()
                .map(|ix| {
                    let thumb = self.live_preview.mask_thumb(asset, layers.len(), ix);
                    self.subpanel_layer_row(ix, &layers[ix], ix != range.start, thumb, cx)
                })
                .collect();
            // The selected mask's card carries its actions.
            let actions = if in_selected { self.subpanel_actions(develop, cx) } else { None };
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .rounded_md()
                .overflow_hidden()
                .border_1()
                .border_color(if in_selected { theme.accent.opacity(0.7) } else { theme.border_subtle })
                .bg(theme.background.opacity(0.45))
                .children(rows)
                .children(actions)
                .into_any_element()
        })
        .collect::<Vec<_>>();
        body.child(caption("LAYERS", &theme))
            .children(cards)
            .into_any_element()
    }

    /// One layer: thumbnail (with its kind's badge), name, notes and eye.
    /// A part is indented and marked with how it joins.
    fn subpanel_layer_row(
        &self,
        ix: usize,
        gradient: &Gradient,
        joined: bool,
        thumb: Option<std::sync::Arc<gpui::RenderImage>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let selected = self.develop_ui.gradients.selected == Some(ix);
        let hidden = gradient.hidden;
        let (tw, th) = if joined { (THUMB.0 * 0.8, THUMB.1 * 0.8) } else { THUMB };

        let picture = match thumb {
            Some(image) => img(ImageSource::Render(image))
                .w(sp(tw))
                .h(sp(th))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => div()
                .w(sp(tw))
                .h(sp(th))
                .bg(theme.surface_elevated)
                .into_any_element(),
        };
        let thumbnail = div()
            .relative()
            .flex_shrink_0()
            .w(sp(tw))
            .h(sp(th))
            .rounded_sm()
            .overflow_hidden()
            .border_1()
            .border_color(if selected { theme.accent } else { theme.border })
            .child(picture)
            .child(
                // The kind's badge in the corner.
                div()
                    .absolute()
                    .left(px(2.0))
                    .bottom(px(2.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(sp(14.0))
                    .rounded_sm()
                    .bg(gpui::black().opacity(0.6))
                    .child(rustyedit_ui::icon(kind_icon(gradient.kind), 10.0, gpui::white())),
            );

        let mut note = Vec::new();
        if gradient.lens_focus {
            note.push("lens focus".to_string());
        }
        if gradient.opacity < 99.5 {
            note.push(format!("{:.0}%", gradient.opacity));
        }
        if gradient.invert {
            note.push("inverted".to_string());
        }
        if joined {
            note.insert(0, gradient.combine.label().to_lowercase());
        }

        let eye = {
            let entity = cx.entity();
            div()
                .id(("subpanel-eye", ix))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .size(sp(22.0))
                .rounded_md()
                .cursor_pointer()
                .hover(|el| el.bg(theme.surface_elevated))
                .tooltip(rustyedit_ui::tip(
                    match (hidden, joined) {
                        (true, false) => "Show this mask's adjustments",
                        (false, false) => "Hide this mask's adjustments",
                        (true, true) => "Use this part again",
                        (false, true) => "Leave this part out",
                    },
                    &theme,
                ))
                .child(rustyedit_ui::icon(
                    if hidden { Icon::EyeOff } else { Icon::View },
                    14.0,
                    if hidden { theme.text_faint } else { theme.text_muted },
                ))
                .on_click(move |_: &ClickEvent, _w: &mut gpui::Window, cx: &mut gpui::App| {
                    cx.stop_propagation();
                    entity.update(cx, |this, cx| {
                        this.edit_gradient(ix, "Show or hide mask", cx, |g| g.hidden = !g.hidden);
                    });
                })
        };

        div()
            .id(("subpanel-layer", ix))
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .px_1p5()
            .py_1()
            .when(joined, |el| {
                el.pl(sp(8.0))
                    .border_t_1()
                    .border_color(theme.border_subtle)
                    .child(rustyedit_ui::icon(
                        combine_icon(gradient.combine),
                        12.0,
                        match gradient.combine {
                            MaskCombine::Subtract => theme.danger,
                            _ => theme.accent,
                        },
                    ))
            })
            .cursor_pointer()
            .when(selected, |el| el.bg(theme.accent_muted))
            .when(!selected, |el| el.hover(|el| el.bg(theme.surface_elevated)))
            .when(hidden, |el| el.opacity(0.55))
            .child(thumbnail)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(sp(0.0))
                    .overflow_hidden()
                    .child(
                        div()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_size(sp(rustyedit_ui::type_size::BODY))
                            .text_color(if selected { theme.text } else { theme.text_muted })
                            .child(format!("{} {}", gradient.kind.label(), ix + 1)),
                    )
                    .when(!note.is_empty(), |el| {
                        el.child(
                            div()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_size(sp(rustyedit_ui::type_size::CAPTION))
                                .text_color(theme.text_faint)
                                .child(note.join(" \u{00B7} ")),
                        )
                    }),
            )
            .child(eye)
            .on_hover(cx.listener(move |this, hovered: &bool, _w, cx| {
                let ui = &mut this.develop_ui.gradients;
                if *hovered {
                    ui.hover_layer = Some(ix);
                } else if ui.hover_layer == Some(ix) {
                    ui.hover_layer = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                let ui = &mut this.develop_ui.gradients;
                if ui.selected != Some(ix) {
                    ui.join = None;
                    ui.compare = false;
                }
                ui.selected = Some(ix);
                cx.notify();
            }))
            .into_any_element()
    }

    /// The selected layer's actions: move, duplicate and delete it, and
    /// join a new part to its mask.
    fn subpanel_actions(
        &self,
        develop: &rustyedit_core::DevelopSettings,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let theme = self.theme;
        let list = &develop.gradients;
        let ix = self.develop_ui.gradients.selected.filter(|ix| *ix < list.len())?;
        let joined = list.combine_of(ix) != MaskCombine::New;
        let pending = self.develop_ui.gradients.join;
        let base = list.group_base(ix);
        let can_raise = !joined && list.group_range(base).end < list.len();
        let can_lower = !joined && base > 0;

        let button = |id: &'static str,
                      icon: Icon,
                      tip: &'static str,
                      active: bool,
                      enabled: bool,
                      danger: bool,
                      on_click: Box<dyn Fn(&mut Workspace, &mut Context<Workspace>)>,
                      cx: &mut Context<Self>|
         -> AnyElement {
            let entity = cx.entity();
            div()
                .id(id)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(sp(24.0))
                .rounded_md()
                .when(active, |el| el.bg(theme.accent_muted).border_1().border_color(theme.accent))
                .tooltip(rustyedit_ui::tip(tip, &theme))
                .child(rustyedit_ui::icon(
                    icon,
                    14.0,
                    if active { theme.text } else { theme.text_muted },
                ))
                .when(enabled, |el| {
                    el.cursor_pointer()
                        .hover(move |el| {
                            el.bg(if danger { theme.danger.opacity(0.25) } else { theme.surface_elevated })
                        })
                        .on_click(move |_: &ClickEvent, _w: &mut gpui::Window, cx: &mut gpui::App| {
                            entity.update(cx, |this, cx| on_click(this, cx));
                        })
                })
                .when(!enabled, |el| el.opacity(0.35))
                .into_any_element()
        };
        let join = |mode: MaskCombine| -> Box<dyn Fn(&mut Workspace, &mut Context<Workspace>)> {
            Box::new(move |this, cx| {
                let ui = &mut this.develop_ui.gradients;
                ui.selected = Some(ix);
                ui.join = if ui.join == Some(mode) { None } else { Some(mode) };
                // The new part is made fresh, not painted onto this one.
                ui.paint_layer = false;
                cx.notify();
            })
        };
        let room = list.len() < MAX_GRADIENTS;
        let divider = || div().w(px(1.0)).h(sp(16.0)).mx_0p5().bg(theme.border_subtle);
        let strip = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_0p5()
            .px_1()
            .py_1()
            .border_t_1()
            .border_color(theme.border_subtle)
            .bg(theme.surface.opacity(0.6))
            .child(button(
                "subpanel-join-add",
                Icon::MaskAdd,
                "Add to this mask: then draw or pick the area to add",
                pending == Some(MaskCombine::Add),
                room,
                false,
                join(MaskCombine::Add),
                cx,
            ))
            .child(button(
                "subpanel-join-subtract",
                Icon::MaskSubtract,
                "Subtract from this mask: then draw or pick the area to take away",
                pending == Some(MaskCombine::Subtract),
                room,
                false,
                join(MaskCombine::Subtract),
                cx,
            ))
            .child(button(
                "subpanel-join-intersect",
                Icon::MaskIntersect,
                "Intersect: then draw or pick an area; only the overlap is kept",
                pending == Some(MaskCombine::Intersect),
                room,
                false,
                join(MaskCombine::Intersect),
                cx,
            ))
            .child(divider());
        let strip = if joined {
            strip
        } else {
            strip
                .child(button(
                    "subpanel-raise",
                    Icon::ArrowUp,
                    "Bring forward",
                    false,
                    can_raise,
                    false,
                    Box::new(move |this, cx| this.move_gradient(ix, 1, cx)),
                    cx,
                ))
                .child(button(
                    "subpanel-lower",
                    Icon::ArrowDown,
                    "Send back",
                    false,
                    can_lower,
                    false,
                    Box::new(move |this, cx| this.move_gradient(ix, -1, cx)),
                    cx,
                ))
        };
        let strip = strip
            .child(button(
                "subpanel-duplicate",
                Icon::Duplicates,
                if joined { "Duplicate this part" } else { "Duplicate this mask (with its parts)" },
                false,
                room,
                false,
                Box::new(move |this, cx| this.duplicate_gradient(ix, cx)),
                cx,
            ))
            .child(button(
                "subpanel-delete",
                Icon::Trash,
                if joined { "Delete this part" } else { "Delete this mask (with its parts)" },
                false,
                true,
                true,
                Box::new(move |this, cx| this.remove_gradient(ix, cx)),
                cx,
            ));
        Some(strip.into_any_element())
    }

    /// How masks show: the overlay (and its colour) and a before / after
    /// of the selected mask.
    fn subpanel_view_options(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let ui = &self.develop_ui.gradients;
        let current = self.settings.develop.mask_overlay;
        let has_selection = ui.selected.is_some();
        let toggle = |id: &'static str,
                      icon: Icon,
                      label: &'static str,
                      tip: &'static str,
                      on: bool,
                      enabled: bool,
                      on_click: Box<dyn Fn(&mut Workspace, &mut Context<Workspace>)>,
                      cx: &mut Context<Self>|
         -> AnyElement {
            let entity = cx.entity();
            let colour = if on { theme.text } else { theme.text_muted };
            div()
                .id(id)
                .flex_1()
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap_1()
                .h(sp(24.0))
                .rounded_md()
                .border_1()
                .border_color(if on { theme.accent } else { theme.border_subtle })
                .when(on, |el| el.bg(theme.accent_muted))
                .text_size(sp(rustyedit_ui::type_size::SMALL))
                .text_color(colour)
                .tooltip(rustyedit_ui::tip(tip, &theme))
                .child(rustyedit_ui::icon(icon, 13.0, colour))
                .child(label)
                .when(enabled, |el| {
                    el.cursor_pointer()
                        .hover(|el| el.bg(theme.surface_elevated))
                        .on_click(move |_: &ClickEvent, _w: &mut gpui::Window, cx: &mut gpui::App| {
                            entity.update(cx, |this, cx| on_click(this, cx));
                        })
                })
                .when(!enabled, |el| el.opacity(0.4))
                .into_any_element()
        };
        let swatches = MaskOverlayColor::ALL.iter().map(|&colour| {
            let [r, g, b] = colour.rgb();
            let fill = gpui::rgb(((r as u32) << 16) | ((g as u32) << 8) | b as u32);
            let chosen = colour == current;
            div()
                .id(SharedString::from(format!("subpanel-colour-{}", colour.label())))
                .flex()
                .items_center()
                .justify_center()
                .size(sp(20.0))
                .rounded_full()
                .border_1()
                .border_color(if chosen { theme.text } else { gpui::transparent_black() })
                .cursor_pointer()
                .tooltip(rustyedit_ui::tip(
                    format!("Show masks in {}", colour.label().to_lowercase()),
                    &theme,
                ))
                .child(div().size(sp(12.0)).rounded_full().bg(fill))
                .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    this.update_settings(|s| s.develop.mask_overlay = colour, cx);
                    // Picking a colour means wanting to see it.
                    this.develop_ui.gradients.show_mask = true;
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_1p5()
            .p_2()
            .border_t_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .child(toggle(
                        "subpanel-overlay",
                        Icon::MaskOverlay,
                        "Overlay",
                        "Paint the selected mask over the photo (hover a layer to peek at it)",
                        ui.show_mask,
                        true,
                        Box::new(|this, cx| {
                            let ui = &mut this.develop_ui.gradients;
                            ui.show_mask = !ui.show_mask;
                            cx.notify();
                        }),
                        cx,
                    ))
                    .child(toggle(
                        "subpanel-before",
                        Icon::BeforeAfter,
                        "Before",
                        "Show the photo without the selected mask's adjustments; click again for after",
                        ui.compare,
                        has_selection,
                        Box::new(|this, cx| {
                            let ui = &mut this.develop_ui.gradients;
                            ui.compare = !ui.compare;
                            cx.notify();
                        }),
                        cx,
                    )),
            )
            .when(ui.show_mask, |el| {
                // The overlay's colour, only while there is an overlay.
                el.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .children(swatches),
                )
            })
            .into_any_element()
    }
}

/// A small all-caps heading inside the sub-panel.
fn caption(text: &'static str, theme: &rustyedit_ui::Theme) -> gpui::Div {
    div()
        .text_size(sp(rustyedit_ui::type_size::CAPTION))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(theme.text_faint)
        .child(text)
}

/// A square tile with an icon: a mask tool.
fn icon_tile(
    id: SharedString,
    icon: Icon,
    tip: String,
    active: bool,
    busy: bool,
    theme: &rustyedit_ui::Theme,
    on_click: impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let theme = *theme;
    div()
        .id(id)
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .h(sp(36.0))
        .rounded_md()
        .border_1()
        .cursor_pointer()
        .when(active, |el| el.bg(theme.accent_muted).border_color(theme.accent))
        .when(!active, |el| {
            el.border_color(theme.border_subtle)
                .hover(|el| el.bg(theme.surface_elevated).border_color(theme.border))
        })
        .when(busy, |el| el.opacity(0.45))
        .tooltip(rustyedit_ui::tip(tip, &theme))
        .child(rustyedit_ui::icon(
            icon,
            18.0,
            if active { theme.text } else { theme.text_muted },
        ))
        .on_click(on_click)
        .into_any_element()
}
