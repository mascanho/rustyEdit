//! The mask tools and their layers (shown in the Masks panel, see
//! `masks_panel`): Linear and Radial masks, brushes and ranges, with their own local adjustments.
//!
//! With a tool picked, clicking the photo adds a gradient there (dragging
//! sets its direction or size straight away). The selected gradient shows
//! handles: a linear one's start, end and middle (to move it); a radial
//! one's centre and its two edges. Delete (Backspace) removes it. Holding
//! Space still pans.

use rustyedit_ui::sp;
use gpui::{
    canvas, div, point, prelude::*, px, AnyElement, Bounds, ClickEvent, Context, Hsla, MouseButton,
    MouseDownEvent, PathBuilder, Pixels, Point, SharedString, Window,
};
use rustyedit_core::{
    to_display, to_source, Dab, DevelopSettings, Gradient, GradientKind, LocalAdjust, LocalProp,
    MaskCombine, DAB_SPACING, MAX_DABS, MAX_GRADIENTS,
};
use rustyedit_ui::{SliderSpec, SliderTrack, Theme};

use super::adjustments::wheel;
use crate::workspace::Workspace;

/// How close (in screen pixels) the pointer must be to grab a handle.
const HANDLE_REACH: f32 = 9.0;
const HANDLE_SIZE: f32 = 5.0;

/// Brush size when none has been chosen: a fraction of the long edge.
const DEFAULT_BRUSH_SIZE: f32 = 0.05;

/// Tool state for gradient masks.
pub(crate) struct GradientUi {
    /// Radius of new brush dabs, as a fraction of the photo's long edge.
    pub(crate) brush_size: f32,
    /// Paint the selected layer's mask over the photo in red.
    pub(crate) show_mask: bool,
    /// The range picker: which layer it sets and whether it picks the
    /// colour (else the brightness). `pending_pick` carries it into the tool.
    pub(crate) range_pick: Option<(usize, bool)>,
    pub(crate) pending_pick: Option<(usize, bool)>,
    /// The kind clicks on the photo add; `None` leaves the photo alone.
    pub(crate) tool: Option<GradientKind>,
    pub(crate) selected: Option<usize>,
    drag: Option<GradientDrag>,
    /// Where a press on empty photo started. A gradient is only added once
    /// the pointer is dragged from here, so a plain click changes nothing.
    pending: Option<Point<Pixels>>,
    /// What the pointer is over on the photo, for the cursor.
    hover: HoverKind,
    /// Painting on the selected gradient's own mask (an oval or a linear)
    /// rather than moving its handles: strokes add to its shape, Alt
    /// erases from it.
    pub(crate) paint_layer: bool,
    /// The next mask made joins the selected one's group this way (Add,
    /// Subtract, Intersect) instead of becoming a layer of its own.
    pub(crate) join: Option<MaskCombine>,
    /// Shows the photo without the selected mask's group, to compare.
    pub(crate) compare: bool,
}

/// What a press at the pointer would do to the selected or another mask.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum HoverKind {
    #[default]
    Nothing,
    /// A handle or mask that would be moved.
    Grab,
    /// A radius handle, to resize along the line it sits on: 0 is left /
    /// right, then each step is 45 degrees clockwise.
    Resize(u8),
}

impl HoverKind {
    /// `angle` is the oval's tilt on the display, in degrees.
    fn of(handle: Handle, angle: f32) -> Self {
        // Which way the handle's line runs, in 45 degree steps (a line
        // looks the same turned half a circle).
        let sector = |degrees: f32| ((degrees.rem_euclid(180.0) / 45.0).round() as u8) % 4;
        match handle {
            Handle::RadiusX => Self::Resize(sector(angle)),
            Handle::RadiusY => Self::Resize(sector(angle + 90.0)),
            Handle::Start | Handle::End | Handle::Move(_) | Handle::Rotate(_) => Self::Grab,
            Handle::Radius | Handle::Paint(..) => Self::Nothing,
        }
    }

    fn cursor(self) -> gpui::CursorStyle {
        use gpui::CursorStyle as C;
        match self {
            Self::Resize(0) => C::ResizeLeftRight,
            Self::Resize(1) => C::ResizeUpLeftDownRight,
            Self::Resize(2) => C::ResizeUpDown,
            Self::Resize(_) => C::ResizeUpRightDownLeft,
            Self::Grab => rustyedit_ui::GRAB_CURSOR,
            Self::Nothing => C::Crosshair,
        }
    }
}

impl Default for GradientUi {
    fn default() -> Self {
        Self {
            brush_size: DEFAULT_BRUSH_SIZE,
            show_mask: false,
            range_pick: None,
            pending_pick: None,
            tool: None,
            selected: None,
            drag: None,
            pending: None,
            hover: HoverKind::Nothing,
            paint_layer: false,
            join: None,
            compare: false,
        }
    }
}

impl GradientUi {
    pub(crate) fn reset_selection(&mut self) {
        self.selected = None;
        self.join = None;
        self.compare = false;
        self.drag = None;
        self.pending = None;
    }
}

/// How far outside a selected radial's edge a press still turns it, in pixels.
const ROTATE_ZONE: f32 = 36.0;

/// How far beyond a radial's edge its turn handle sits, in pixels.
const ROTATE_HANDLE_GAP: f32 = 26.0;

/// How far the pointer must move before a press becomes a new gradient.
const ADD_DRAG_THRESHOLD: f32 = 4.0;

#[derive(Clone, Copy, PartialEq)]
enum Handle {
    /// Linear: where the effect is full.
    Start,
    /// Linear: where it has faded out.
    End,
    /// The whole gradient; holds the last pointer position on the photo.
    Move((f32, f32)),
    /// Radial: the horizontal or vertical edge.
    RadiusX,
    RadiusY,
    /// Radial, while drawing it: both radii, as a circle.
    Radius,
    /// Radial: tilts the oval about its centre. Holds the oval's tilt
    /// minus the pointer's direction when it was grabbed, so a grab
    /// anywhere turns it from where it is instead of jumping.
    Rotate(f32),
    /// Brush: painting; holds the last dab's place on the photo and
    /// whether the stroke erases.
    Paint((f32, f32), bool),
}

#[derive(Clone, Copy)]
struct GradientDrag {
    index: usize,
    handle: Handle,
}

impl Workspace {
    // --- Panel ----------------------------------------------------------------

    /// The Masks section of the editing panel: one click makes a mask;
    /// the layers and their settings live in the Masks panel (the rail's
    /// Masks tab), which making one opens.
    pub(super) fn gradients_section(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme;
        let Some(develop) = self.catalog.selected_asset().map(|a| a.develop) else {
            return Vec::new();
        };
        let count = develop.gradients.len();
        let open = div()
            .id("masks-open-panel")
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .h(sp(24.0))
            .px_1()
            .rounded_md()
            .cursor_pointer()
            .text_size(sp(rustyedit_ui::type_size::BODY))
            .text_color(theme.text_muted)
            .hover(|el| el.bg(theme.surface_elevated).text_color(theme.text))
            .child(match count {
                0 => "No masks yet".to_string(),
                1 => "1 mask".to_string(),
                n => format!("{n} masks"),
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child("Open Masks panel")
                    .child(rustyedit_ui::icon(rustyedit_ui::Icon::ChevronRight, 12.0, theme.text_muted)),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| this.show_masks_panel(true, cx)))
            .into_any_element();
        vec![self.mask_tool_row(cx), self.auto_mask_buttons(cx), open]
    }

    /// The buttons that make a mask by hand: Linear, Radial, Brush, Range.
    pub(super) fn mask_tool_row(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .gap_1()
            .child(self.gradient_tool_button(GradientKind::Linear, cx))
            .child(self.gradient_tool_button(GradientKind::Radial, cx))
            .child(self.gradient_tool_button(GradientKind::Brush, cx))
            .child(self.gradient_tool_button(GradientKind::Range, cx))
            .into_any_element()
    }

    /// What the picked mask tool wants done on the photo, if any.
    pub(super) fn mask_tool_hint(&self) -> Option<&'static str> {
        match self.develop_ui.gradients.tool? {
            GradientKind::Linear => {
                Some("Drag on the photo from where the effect is full to where it fades out")
            }
            GradientKind::Radial => Some("Drag out from the centre of the area to adjust"),
            GradientKind::Brush => Some("Paint over the area to adjust \u{00B7} hold Alt to erase"),
            _ => None,
        }
    }

    /// The "Blur background" shortcut.
    pub(super) fn blur_background_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        div()
            .id("gradient-background-blur")
            .flex()
            .items_center()
            .justify_center()
            .h(sp(24.0))
            .rounded_md()
            .border_1()
            .border_color(theme.border_subtle)
            .cursor_pointer()
            .text_size(sp(rustyedit_ui::type_size::BODY))
            .text_color(theme.text_muted)
            .hover(|el| el.bg(theme.surface_elevated).text_color(theme.text))
            .tooltip(rustyedit_ui::tip(
                "Keep the middle sharp and blur the area around it, as a wide lens would",
                &theme,
            ))
            .child("Blur background")
            .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| this.add_background_blur(cx)))
            .into_any_element()
    }

    fn gradient_tool_button(&self, kind: GradientKind, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let active = self.develop_ui.gradients.tool == Some(kind);
        div()
            .id(SharedString::from(format!(
                "gradient-tool-{}",
                kind.label()
            )))
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .h(sp(30.0))
            .rounded_md()
            .border_1()
            .cursor_pointer()
            .text_size(sp(rustyedit_ui::type_size::BODY))
            .when(active, |el| {
                el.bg(theme.accent_muted)
                    .border_color(theme.accent)
                    .text_color(theme.text)
            })
            .when(!active, |el| {
                el.border_color(theme.border_subtle)
                    .text_color(theme.text_muted)
                    .hover(|el| el.bg(theme.surface_elevated).text_color(theme.text))
            })
            .child(rustyedit_ui::icon(
                match kind {
                    GradientKind::Linear => rustyedit_ui::Icon::LinearGradient,
                    GradientKind::Radial => rustyedit_ui::Icon::RadialGradient,
                    GradientKind::Brush => rustyedit_ui::Icon::Brush,
                    GradientKind::Range => rustyedit_ui::Icon::RangeMask,
                    GradientKind::Subject | GradientKind::Sky | GradientKind::Background => {
                        rustyedit_ui::Icon::Auto
                    }
                },
                16.0,
                if active { theme.text } else { theme.text_muted },
            ))
            .tooltip(rustyedit_ui::tip(
                match kind {
                    GradientKind::Linear => "Linear gradient (M)",
                    GradientKind::Radial => "Radial gradient (Shift+M)",
                    GradientKind::Brush => "Brush: paint a mask (Alt erases)",
                    GradientKind::Range => "Range: select by brightness and colour",
                    GradientKind::Subject | GradientKind::Sky | GradientKind::Background => "",
                },
                &theme,
            ))
            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                if kind == GradientKind::Range {
                    this.add_range_layer(cx);
                } else {
                    this.toggle_photo_tool(kind.into(), cx);
                }
            }))
            .into_any_element()
    }

    /// The masks as layers, front-most group first. A group is a mask
    /// with its own adjustments, followed (indented) by the masks joined
    /// to it, each marked with how: + adds, − subtracts, ∩ intersects.
    /// Each row has an eye to show or hide it, its kind, name and notes,
    /// and (on hover) buttons to reorder, duplicate and delete it; a
    /// group's buttons act on the whole group.
    pub(super) fn gradient_list(&self, develop: &DevelopSettings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme;
        let list = &develop.gradients;
        let gradients = list.as_slice();
        if gradients.is_empty() {
            return vec![div()
                .text_size(sp(rustyedit_ui::type_size::CAPTION))
                .text_color(theme.text_faint)
                .child("Make a mask above: its layer and settings appear here.")
                .into_any_element()];
        }
        let count = gradients.len();
        let mut rows = vec![div()
            .flex()
            .flex_row()
            .justify_between()
            .text_size(sp(rustyedit_ui::type_size::CAPTION))
            .text_color(theme.text_faint)
            .child(format!("{count} of {MAX_GRADIENTS} layers"))
            .child(
                div()
                    .id("gradients-clear")
                    .cursor_pointer()
                    .hover(|el| el.text_color(theme.danger))
                    .child("Clear all")
                    .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                        this.develop_ui.gradients.reset_selection();
                        this.edit_gradients("Clear masks", cx, |d| d.gradients.clear());
                    })),
            )
            .into_any_element()];

        // Groups front-most first; each group's layers in order.
        let mut groups = Vec::new();
        let mut base = 0;
        while base < count {
            let range = list.group_range(base);
            base = range.end;
            groups.push(range);
        }
        let selected_ix = self.develop_ui.gradients.selected;
        let selected_group = selected_ix.map(|ix| list.group_base(ix));
        let mut layers: Vec<AnyElement> = Vec::new();
        for range in groups.into_iter().rev() {
            for ix in range.clone() {
                let joined = ix != range.start;
                let gradient = &gradients[ix];
                let in_selected_group = selected_group == Some(range.start);
                layers.push(self.layer_row(ix, gradient, joined, in_selected_group, cx));
            }
        }
        rows.push(
            div()
                .flex()
                .flex_col()
                .bg(theme.background.opacity(0.45))
                .border_1()
                .border_color(theme.border_subtle)
                .children(layers)
                .into_any_element(),
        );
        rows
    }

    /// One row of the layer list. `joined`: it reshapes the mask of the
    /// group it's in rather than starting one.
    fn layer_row(
        &self,
        ix: usize,
        gradient: &Gradient,
        joined: bool,
        in_selected_group: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let selected = self.develop_ui.gradients.selected == Some(ix);
        let hidden = gradient.hidden;
        let group = SharedString::from(format!("gradient-layer-{ix}"));
        let action = |id: &'static str,
                      glyph: &'static str,
                      tip: &'static str,
                      danger: bool,
                      on_click: Box<dyn Fn(&mut Workspace, &mut Context<Workspace>)>,
                      cx: &mut Context<Self>|
         -> AnyElement {
            let entity = cx.entity();
            div()
                .id((id, ix))
                .flex_shrink_0()
                .px_1()
                .text_size(sp(rustyedit_ui::type_size::SMALL))
                .text_color(theme.text_faint)
                .cursor_pointer()
                .hover(|el| el.text_color(if danger { theme.danger } else { theme.text }))
                .tooltip(rustyedit_ui::tip(tip, &theme))
                .child(glyph)
                .on_click(move |_: &ClickEvent, _w: &mut gpui::Window, cx: &mut gpui::App| {
                    cx.stop_propagation();
                    entity.update(cx, |this, cx| on_click(this, cx));
                })
                .into_any_element()
        };

        let eye = {
            let entity = cx.entity();
            div()
                .id(("gradient-eye", ix))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .size(sp(20.0))
                .cursor_pointer()
                .tooltip(rustyedit_ui::tip(
                    match (hidden, joined) {
                        (true, false) => "Show mask",
                        (false, false) => "Hide mask",
                        (true, true) => "Use this part again",
                        (false, true) => "Leave this part out",
                    },
                    &theme,
                ))
                .child(rustyedit_ui::icon(
                    rustyedit_ui::Icon::View,
                    14.0,
                    if hidden { theme.text_faint.opacity(0.5) } else { theme.text_muted },
                ))
                .on_click(move |_: &ClickEvent, _w: &mut gpui::Window, cx: &mut gpui::App| {
                    cx.stop_propagation();
                    entity.update(cx, |this, cx| {
                        this.edit_gradient(ix, "Show or hide mask", cx, |g| g.hidden = !g.hidden);
                    });
                })
        };

        let mut note = Vec::new();
        if gradient.opacity < 99.5 {
            note.push(format!("{:.0}%", gradient.opacity));
        }
        if gradient.invert {
            note.push("inverted".to_string());
        }
        if gradient.kind != GradientKind::Range && gradient.has_range() {
            note.push("range".to_string());
        }

        let actions: Vec<AnyElement> = if joined {
            vec![action(
                "gradient-del",
                "\u{2715}",
                "Delete this part",
                true,
                Box::new(move |this, cx| this.remove_gradient(ix, cx)),
                cx,
            )]
        } else {
            vec![
                action(
                    "gradient-up",
                    "\u{25B2}",
                    "Bring forward",
                    false,
                    Box::new(move |this, cx| this.move_gradient(ix, 1, cx)),
                    cx,
                ),
                action(
                    "gradient-down",
                    "\u{25BC}",
                    "Send back",
                    false,
                    Box::new(move |this, cx| this.move_gradient(ix, -1, cx)),
                    cx,
                ),
                action(
                    "gradient-dup",
                    "\u{29C9}",
                    "Duplicate mask",
                    false,
                    Box::new(move |this, cx| this.duplicate_gradient(ix, cx)),
                    cx,
                ),
                action(
                    "gradient-del",
                    "\u{2715}",
                    "Delete mask (with its parts)",
                    true,
                    Box::new(move |this, cx| this.remove_gradient(ix, cx)),
                    cx,
                ),
            ]
        };

        div()
            .id(("gradient", ix))
            .group(group.clone())
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .h(sp(if joined { 24.0 } else { 28.0 }))
            .px_1()
            .when(joined, |el| el.pl(sp(14.0)))
            .cursor_pointer()
            .text_size(sp(rustyedit_ui::type_size::BODY))
            .when(selected, |el| el.bg(theme.accent_muted).text_color(theme.text))
            .when(!selected && in_selected_group, |el| {
                el.bg(theme.accent_muted.opacity(0.35)).text_color(theme.text_muted)
            })
            .when(!selected && !in_selected_group, |el| {
                el.text_color(theme.text_muted)
                    .hover(|el| el.bg(theme.surface_elevated).text_color(theme.text))
            })
            .when(hidden, |el| el.opacity(0.55))
            .child(eye)
            .when(joined, |el| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .w(sp(12.0))
                        .text_color(match gradient.combine {
                            MaskCombine::Subtract => theme.danger,
                            _ => theme.accent,
                        })
                        .child(combine_glyph(gradient.combine)),
                )
            })
            .child(rustyedit_ui::icon(
                kind_icon(gradient.kind),
                14.0,
                if selected { theme.text } else { theme.text_muted },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w(sp(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(if gradient.lens_focus {
                        format!("{} {} \u{00B7} lens focus", gradient.kind.label(), ix + 1)
                    } else {
                        format!("{} {}", gradient.kind.label(), ix + 1)
                    }),
            )
            .when(!note.is_empty(), |el| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .text_size(sp(rustyedit_ui::type_size::CAPTION))
                        .text_color(theme.text_faint)
                        .child(note.join(" \u{00B7} ")),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_shrink_0()
                    .invisible()
                    .group_hover(group.clone(), |s| s.visible())
                    .children(actions),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                let ui = &mut this.develop_ui.gradients;
                if ui.selected != Some(ix) {
                    ui.join = None;
                }
                ui.selected = Some(ix);
                cx.notify();
            }))
            .into_any_element()
    }

    /// Invert, opacity, painting, feather, tilt and ranges.
    pub(super) fn mask_shape_controls(
        &self,
        index: usize,
        gradient: &Gradient,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme;
        let invert = rustyedit_ui::mini_toggle_switch(
            ("gradient-invert", index),
            gradient.invert,
            &theme,
            cx.listener(move |this, _: &ClickEvent, _w, cx| {
                this.edit_gradient(index, "Mask invert", cx, |g| g.invert = !g.invert);
            }),
        );
        let mut rows = vec![div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .text_size(sp(rustyedit_ui::type_size::BODY))
            .text_color(theme.text_muted)
            .child("Invert")
            .child(invert)
            .into_any_element()];
        {
            let entity = cx.entity();
            rows.push(
                rustyedit_ui::labeled_slider(
                    SharedString::from(format!("gradient-{index}-opacity")),
                    "Opacity",
                    gradient.opacity,
                    SliderSpec {
                        min: 0.0,
                        max: 100.0,
                        default: 100.0,
                        signed: false,
                        track: SliderTrack::Amount,
                    },
                    &theme,
                    move |value, _w, cx| {
                        entity.update(cx, |this, cx| {
                            this.edit_gradient(index, "Gradient opacity", cx, |g| {
                                g.opacity = value.clamp(0.0, 100.0)
                            });
                        });
                    },
                )
                .into_any_element(),
            );
        }

        if gradient.kind == GradientKind::Brush {
            rows.extend(self.brush_controls(index, gradient, cx));
        }
        // An oval, a linear or an automatic mask can also be painted on, to
        // reshape it: add what the model missed, erase what it caught.
        if matches!(
            gradient.kind,
            GradientKind::Radial
                | GradientKind::Linear
                | GradientKind::Subject
                | GradientKind::Sky
                | GradientKind::Background
        ) {
            let painting = self.develop_ui.gradients.paint_layer
                && self.develop_ui.gradients.selected == Some(index);
            rows.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(super::auto::small_button(
                        "gradient-paint-layer",
                        rustyedit_ui::Icon::Brush,
                        if painting { "Done painting" } else { "Paint on this mask" },
                        "Brush onto this mask to add to its shape; hold Alt to erase from it. Enter finishes.",
                        painting,
                        true,
                        &theme,
                        cx.listener(move |this, _: &ClickEvent, _w, cx| {
                            this.toggle_layer_paint(index, cx)
                        }),
                    ))
                    .into_any_element(),
            );
            if painting || gradient.dab_count() > 0 {
                rows.extend(self.brush_controls(index, gradient, cx));
            }
        }
        if matches!(gradient.kind, GradientKind::Radial | GradientKind::Brush) {
            let entity = cx.entity();
            rows.push(
                rustyedit_ui::labeled_slider(
                    SharedString::from(format!("gradient-{index}-feather")),
                    "Feather",
                    gradient.feather * 100.0,
                    SliderSpec {
                        min: 0.0,
                        max: 100.0,
                        default: 50.0,
                        signed: false,
                        track: SliderTrack::Accent,
                    },
                    &theme,
                    move |value, _w, cx| {
                        entity.update(cx, |this, cx| {
                            this.edit_gradient(index, "Gradient feather", cx, |g| {
                                g.feather = (value / 100.0).clamp(0.0, 1.0)
                            });
                        });
                    },
                )
                .into_any_element(),
            );
        }

        if gradient.kind == GradientKind::Radial {
            let entity = cx.entity();
            rows.push(
                rustyedit_ui::labeled_slider(
                    SharedString::from(format!("gradient-{index}-angle")),
                    "Tilt",
                    gradient.angle,
                    SliderSpec {
                        min: -90.0,
                        max: 90.0,
                        default: 0.0,
                        signed: true,
                        track: SliderTrack::Accent,
                    },
                    &theme,
                    move |value, _w, cx| {
                        entity.update(cx, |this, cx| {
                            this.edit_gradient(index, "Gradient tilt", cx, |g| {
                                g.angle = value.clamp(-90.0, 90.0)
                            });
                        });
                    },
                )
                .into_any_element(),
            );
        }

        rows.extend(self.range_controls(index, gradient, cx));

        rows
    }

    /// The local adjustment sliders.
    pub(super) fn mask_adjust_controls(
        &self,
        index: usize,
        gradient: &Gradient,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme;
        let mut rows = Vec::new();
        for prop in LocalProp::ALL {
            let entity = cx.entity();
            let (min, max) = prop.range();
            rows.push(
                rustyedit_ui::labeled_slider(
                    SharedString::from(format!("gradient-{index}-{}", prop.label())),
                    prop.label(),
                    gradient.adjust.get(prop) * prop.display_sign(),
                    SliderSpec {
                        min,
                        max,
                        default: 0.0,
                        signed: min < 0.0,
                        track: local_track(prop),
                    },
                    &theme,
                    move |value, _w, cx| {
                        entity.update(cx, |this, cx| {
                            let label = format!("Gradient {}", prop.label().to_lowercase());
                            this.edit_gradient(index, &label, cx, |g| {
                                g.adjust.set(prop, value * prop.display_sign())
                            });
                        });
                    },
                )
                .into_any_element(),
            );
        }

        rows
    }

    /// A tint per tonal range, and their balance.
    pub(super) fn mask_grading_controls(
        &self,
        index: usize,
        gradient: &Gradient,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme;
        let mut rows = Vec::new();
        // Colour grading for the layer: a tint per tonal range.
        for zone in rustyedit_core::ToneZone::ALL {
            let grade = *gradient.adjust.grading.zone(zone);
            let (entity_h, entity_s) = (cx.entity(), cx.entity());
            rows.push(
                div()
                    .text_size(sp(rustyedit_ui::type_size::SMALL))
                    .text_color(theme.text_muted)
                    .child(zone.label())
                    .into_any_element(),
            );
            rows.push(
                rustyedit_ui::labeled_slider(
                    SharedString::from(format!("gradient-{index}-{}-hue", zone.label())),
                    "Hue",
                    grade.hue,
                    SliderSpec {
                        min: 0.0,
                        max: 360.0,
                        default: 0.0,
                        signed: false,
                        track: SliderTrack::Hue,
                    },
                    &theme,
                    move |value, _w, cx| {
                        entity_h.update(cx, |this, cx| {
                            this.edit_gradient(index, "Gradient grading hue", cx, |g| {
                                g.adjust.grading.zone_mut(zone).hue = value.clamp(0.0, 360.0)
                            });
                        });
                    },
                )
                .into_any_element(),
            );
            rows.push(
                rustyedit_ui::labeled_slider(
                    SharedString::from(format!("gradient-{index}-{}-sat", zone.label())),
                    "Saturation",
                    grade.saturation,
                    SliderSpec {
                        min: 0.0,
                        max: 100.0,
                        default: 0.0,
                        signed: false,
                        track: SliderTrack::Gradient(
                            gpui::hsla(0.0, 0.0, 0.5, 1.0),
                            wheel(grade.hue, 0.8, 0.5),
                        ),
                    },
                    &theme,
                    move |value, _w, cx| {
                        entity_s.update(cx, |this, cx| {
                            this.edit_gradient(index, "Gradient grading saturation", cx, |g| {
                                g.adjust.grading.zone_mut(zone).saturation =
                                    value.clamp(0.0, 100.0)
                            });
                        });
                    },
                )
                .into_any_element(),
            );
        }
        {
            let entity = cx.entity();
            rows.push(
                rustyedit_ui::labeled_slider(
                    SharedString::from(format!("gradient-{index}-grade-balance")),
                    "Balance",
                    gradient.adjust.grading.balance,
                    SliderSpec {
                        min: -100.0,
                        max: 100.0,
                        default: 0.0,
                        signed: true,
                        track: SliderTrack::Accent,
                    },
                    &theme,
                    move |value, _w, cx| {
                        entity.update(cx, |this, cx| {
                            this.edit_gradient(index, "Gradient grading balance", cx, |g| {
                                g.adjust.grading.balance = value.clamp(-100.0, 100.0)
                            });
                        });
                    },
                )
                .into_any_element(),
            );
        }
        rows
    }

    /// A slider on one field of layer `index`.
    fn gradient_slider(
        &self,
        index: usize,
        id: &'static str,
        label: &'static str,
        value: f32,
        spec: SliderSpec,
        set: fn(&mut Gradient, f32),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entity = cx.entity();
        rustyedit_ui::labeled_slider(
            SharedString::from(format!("gradient-{index}-{id}")),
            label,
            value,
            spec,
            &self.theme,
            move |value, _w, cx| {
                entity.update(cx, |this, cx| {
                    this.edit_gradient(index, &format!("Gradient {id}"), cx, |g| set(g, value));
                });
            },
        )
        .into_any_element()
    }

    /// The brush's size (for new strokes) and a way to start over.
    fn brush_controls(
        &self,
        index: usize,
        gradient: &Gradient,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme;
        let entity = cx.entity();
        let size = rustyedit_ui::labeled_slider(
            "gradient-brush-size",
            "Brush size",
            self.develop_ui.gradients.brush_size * 100.0,
            SliderSpec {
                min: 0.5,
                max: 30.0,
                default: DEFAULT_BRUSH_SIZE * 100.0,
                signed: false,
                track: SliderTrack::Accent,
            },
            &theme,
            move |value, _w, cx| {
                entity.update(cx, |this, cx| {
                    this.develop_ui.gradients.brush_size = (value / 100.0).clamp(0.005, 0.3);
                    cx.notify();
                });
            },
        )
        .into_any_element();
        let used = gradient.dab_count();
        let footer = div()
            .flex()
            .flex_row()
            .justify_between()
            .text_size(sp(rustyedit_ui::type_size::CAPTION))
            .text_color(theme.text_faint)
            .child(format!("{used} of {MAX_DABS} dabs"))
            .child(
                div()
                    .id(("gradient-brush-clear", index))
                    .cursor_pointer()
                    .hover(|el| el.text_color(theme.danger))
                    .child("Clear strokes")
                    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        this.edit_gradient(index, "Clear brush", cx, |g| {
                            while g.dab_count() > 0 {
                                g.pop_dab();
                            }
                        });
                    })),
            )
            .into_any_element();
        vec![size, footer]
    }

    /// Brightness and colour ranges, which narrow any layer to the tones
    /// and colours chosen.
    fn range_controls(
        &self,
        index: usize,
        gradient: &Gradient,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = self.theme;
        let amount = |max: f32, default: f32| SliderSpec {
            min: 0.0,
            max,
            default,
            signed: false,
            track: SliderTrack::Accent,
        };
        let mut rows = vec![div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .pt_2()
            .child(
                div()
                    .text_size(sp(rustyedit_ui::type_size::CAPTION))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_faint)
                    .child("RANGE"),
            )
            .child(self.range_picker_button(index, false, "Pick the brightness from the photo", cx))
            .into_any_element()];
        rows.push(self.gradient_slider(
            index,
            "luma-min",
            "Brightness from",
            gradient.luma_range.0 * 100.0,
            amount(100.0, 0.0),
            |g, v| g.luma_range.0 = (v / 100.0).clamp(0.0, g.luma_range.1.max(0.0)),
            cx,
        ));
        rows.push(self.gradient_slider(
            index,
            "luma-max",
            "Brightness to",
            gradient.luma_range.1 * 100.0,
            amount(100.0, 100.0),
            |g, v| g.luma_range.1 = (v / 100.0).clamp(g.luma_range.0, 1.0),
            cx,
        ));
        rows.push(self.gradient_slider(
            index,
            "luma-feather",
            "Brightness feather",
            gradient.luma_feather * 100.0,
            amount(100.0, 15.0),
            |g, v| g.luma_feather = (v / 100.0).clamp(0.0, 1.0),
            cx,
        ));

        let on = gradient.hue_on;
        rows.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pt_1()
                .text_size(sp(rustyedit_ui::type_size::BODY))
                .text_color(theme.text_muted)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child("Colour range")
                        .child(div().size(sp(12.0)).rounded_sm().bg(wheel(gradient.hue, 0.8, 0.5)))
                        .child(self.range_picker_button(index, true, "Pick the colour from the photo", cx)),
                )
                .child(rustyedit_ui::mini_toggle_switch(
                    ("gradient-hue-on", index),
                    on,
                    &theme,
                    cx.listener(move |this, _: &ClickEvent, _w, cx| {
                        this.edit_gradient(index, "Gradient colour range", cx, |g| {
                            g.hue_on = !g.hue_on
                        });
                    }),
                ))
                .into_any_element(),
        );
        if on {
            let hue = {
                let entity = cx.entity();
                rustyedit_ui::labeled_slider(
                    SharedString::from(format!("gradient-{index}-hue")),
                    "Hue",
                    gradient.hue,
                    SliderSpec {
                        min: 0.0,
                        max: 360.0,
                        default: 0.0,
                        signed: false,
                        track: SliderTrack::Hue,
                    },
                    &theme,
                    move |value, _w, cx| {
                        entity.update(cx, |this, cx| {
                            this.edit_gradient(index, "Gradient range hue", cx, |g| {
                                g.hue = value.clamp(0.0, 360.0)
                            });
                        });
                    },
                )
                .into_any_element()
            };
            rows.push(hue);
            rows.push(self.gradient_slider(
                index,
                "hue-width",
                "Colour width",
                gradient.hue_width,
                SliderSpec {
                    min: 5.0,
                    max: 180.0,
                    default: 30.0,
                    signed: false,
                    track: SliderTrack::Accent,
                },
                |g, v| g.hue_width = v.clamp(5.0, 180.0),
                cx,
            ));
            rows.push(self.gradient_slider(
                index,
                "hue-feather",
                "Colour feather",
                gradient.hue_feather * 100.0,
                amount(100.0, 50.0),
                |g, v| g.hue_feather = (v / 100.0).clamp(0.0, 1.0),
                cx,
            ));
        }
        rows
    }

    /// A small eyedropper that sets layer `index`'s brightness range (or
    /// colour range, with `hue`) from a click on the photo.
    fn range_picker_button(
        &self,
        index: usize,
        hue: bool,
        tip: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let active = self.develop_ui.gradients.range_pick == Some((index, hue));
        div()
            .id(SharedString::from(format!("gradient-pick-{index}-{hue}")))
            .flex()
            .items_center()
            .justify_center()
            .size(sp(20.0))
            .rounded_sm()
            .cursor_pointer()
            .when(active, |el| el.bg(theme.accent_muted))
            .hover(|el| el.bg(theme.surface_elevated))
            .tooltip(rustyedit_ui::tip(tip, &theme))
            .child(rustyedit_ui::icon(
                rustyedit_ui::Icon::Eyedropper,
                13.0,
                if active { theme.accent } else { theme.text_muted },
            ))
            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                use super::tool_strip::PhotoTool;
                if active {
                    // Already picking this one: put the eyedropper down.
                    this.toggle_photo_tool(PhotoTool::RangePicker, cx);
                    return;
                }
                this.develop_ui.gradients.pending_pick = Some((index, hue));
                // Picking the other target: put that down first, so the
                // toggle below picks the eyedropper up again for this one.
                if this.active_photo_tool() == Some(PhotoTool::RangePicker) {
                    this.toggle_photo_tool(PhotoTool::RangePicker, cx);
                }
                this.toggle_photo_tool(PhotoTool::RangePicker, cx);
            }))
            .into_any_element()
    }

    /// While a range is being picked: a crosshair over the photo that
    /// samples where it's clicked, and a hint at the top.
    pub(super) fn render_range_pick_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (index, hue) = self.develop_ui.gradients.range_pick?;
        if self.develop_ui.zoom.space_held {
            return None;
        }
        let theme = self.theme;
        let what = if hue { "colour" } else { "brightness" };
        Some(
            div()
                .id("range-pick-overlay")
                .absolute()
                .inset_0()
                .cursor_crosshair()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _w, cx| {
                        cx.stop_propagation();
                        this.range_pick_click(event.position, index, hue, cx);
                    }),
                )
                .child(
                    div()
                        .absolute()
                        .top(sp(8.0))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .h(sp(24.0))
                                .px_2()
                                .rounded_md()
                                .bg(theme.surface.opacity(0.9))
                                .border_1()
                                .border_color(theme.border)
                                .text_size(sp(rustyedit_ui::type_size::BODY))
                                .text_color(theme.text)
                                .child(rustyedit_ui::icon(rustyedit_ui::Icon::Eyedropper, 12.0, theme.accent))
                                .child(format!("Click a {what} to select \u{00B7} Esc to cancel")),
                        ),
                )
                .into_any_element(),
        )
    }

    fn range_pick_click(
        &mut self,
        position: Point<Pixels>,
        index: usize,
        hue: bool,
        cx: &mut Context<Self>,
    ) {
        if self.develop_ui.auto_busy {
            return;
        }
        let Some((rect, develop)) = self.gradient_space() else {
            return;
        };
        if !rect.contains(&position) {
            return;
        }
        let at = display_point(position, rect);
        let Some(asset) = self.catalog.selected_asset() else {
            return;
        };
        let id = asset.id;
        let Some(source) = self
            .source_image
            .clone()
            .filter(|_| self.source_image_for == Some(id))
        else {
            self.status_message = Some("Wait for the photo to finish loading.".into());
            cx.notify();
            return;
        };
        self.develop_ui.auto_busy = true;
        cx.notify();
        let work = cx.background_executor().spawn(async move {
            rustyedit_processing::sample_colour(&source, &develop, at)
        });
        cx.spawn(async move |this, cx| {
            let rgb = work.await;
            this.update(cx, |this, cx| {
                this.develop_ui.auto_busy = false;
                if this.catalog.selected_asset().map(|a| a.id) != Some(id) {
                    return;
                }
                let luma = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
                let (max, min) = (rgb[0].max(rgb[1]).max(rgb[2]), rgb[0].min(rgb[1]).min(rgb[2]));
                let hue_degrees = {
                    let d = max - min;
                    if d < 1e-4 {
                        None
                    } else {
                        let h = if max == rgb[0] {
                            ((rgb[1] - rgb[2]) / d).rem_euclid(6.0)
                        } else if max == rgb[1] {
                            (rgb[2] - rgb[0]) / d + 2.0
                        } else {
                            (rgb[0] - rgb[1]) / d + 4.0
                        };
                        Some(h * 60.0)
                    }
                };
                if hue && hue_degrees.is_none() {
                    this.status_message = Some("That's grey: pick something with a colour.".into());
                } else {
                    this.edit_gradient(index, "Pick mask range", cx, |g| {
                        if hue {
                            g.hue_on = true;
                            g.hue = hue_degrees.unwrap_or(g.hue);
                        } else {
                            g.luma_range = ((luma - 0.15).max(0.0), (luma + 0.15).min(1.0));
                            // A range wholly of the extremes keeps its edge at the end.
                            if g.luma_range.0 <= 0.02 {
                                g.luma_range.0 = 0.0;
                            }
                            if g.luma_range.1 >= 0.98 {
                                g.luma_range.1 = 1.0;
                            }
                        }
                    });
                }
                // Done: put the eyedropper down.
                if this.develop_ui.gradients.range_pick.is_some() {
                    this.toggle_photo_tool(super::tool_strip::PhotoTool::RangePicker, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Adds a layer that blurs everything outside a soft oval in the middle
    /// of the photo: a quick lens-blur background. Move and resize it like
    /// any radial, and set how much it blurs with its Blur slider.
    fn add_background_blur(&mut self, cx: &mut Context<Self>) {
        let layer = Gradient {
            kind: GradientKind::Radial,
            start: (0.5, 0.5),
            radius: (0.32, 0.26),
            feather: 0.75,
            invert: true,
            adjust: LocalAdjust {
                blur: 70.0,
                ..Default::default()
            },
            ..Gradient::default()
        };
        let mut added = None;
        self.edit_gradients("Blur background", cx, |d| added = d.gradients.push(layer));
        match added {
            Some(ix) => {
                // The radial tool shows its handles to fit it to the subject.
                if self.active_photo_tool() != Some(super::tool_strip::PhotoTool::Radial) {
                    self.toggle_photo_tool(super::tool_strip::PhotoTool::Radial, cx);
                }
                self.develop_ui.gradients.selected = Some(ix);
                self.status_message = Some("Blur background: drag its handles to fit your subject.".into());
            }
            None => {
                self.status_message =
                    Some(format!("A photo can have up to {MAX_GRADIENTS} gradients").into())
            }
        }
        cx.notify();
    }

    /// Adds a Range layer: a mask that needs no dragging, starting on the
    /// shadows.
    fn add_range_layer(&mut self, cx: &mut Context<Self>) {
        let layer = Gradient {
            kind: GradientKind::Range,
            luma_range: (0.0, 0.4),
            adjust: LocalAdjust {
                exposure: 25.0,
                ..Default::default()
            },
            ..Gradient::default()
        };
        if let Some(ix) = self.add_mask_layer("Add range mask", layer, cx) {
            self.develop_ui.gradients.selected = Some(ix);
            self.develop_ui.gradients.tool = None;
        }
        cx.notify();
    }

    /// Starts a brush stroke at `position`: on the selected brush layer, or
    /// on a new one.
    /// Starts or stops painting on gradient `index`'s own mask, picking
    /// the tool that shows the layer first.
    pub(crate) fn toggle_layer_paint(&mut self, index: usize, cx: &mut Context<Self>) {
        use super::tool_strip::PhotoTool;
        let was_painting = self.develop_ui.gradients.paint_layer
            && self.develop_ui.gradients.selected == Some(index);
        let kind = self
            .catalog
            .selected_asset()
            .and_then(|a| a.develop.gradients.as_slice().get(index).map(|g| g.kind));
        let tool = match kind {
            Some(GradientKind::Linear) => PhotoTool::Linear,
            Some(GradientKind::Radial) => PhotoTool::Radial,
            Some(
                GradientKind::Brush
                | GradientKind::Subject
                | GradientKind::Sky
                | GradientKind::Background,
            ) => PhotoTool::Brush,
            _ => return,
        };
        if self.active_photo_tool() != Some(tool) {
            self.toggle_photo_tool(tool, cx);
        }
        let ui = &mut self.develop_ui.gradients;
        ui.selected = Some(index);
        ui.paint_layer = !was_painting;
        cx.notify();
    }

    fn begin_brush_stroke(
        &mut self,
        position: Point<Pixels>,
        rect: Bounds<Pixels>,
        develop: &DevelopSettings,
        erase: bool,
        cx: &mut Context<Self>,
    ) {
        let painting_layer = self.develop_ui.gradients.paint_layer;
        // A pending Add / Subtract / Intersect paints a new part instead.
        let joining = self.develop_ui.gradients.join.is_some();
        let selected_brush = self
            .develop_ui
            .gradients
            .selected
            .filter(|_| !joining)
            .filter(|&ix| {
                develop.gradients.as_slice().get(ix).is_some_and(|g| {
                    g.kind == GradientKind::Brush
                        || (painting_layer && g.kind != GradientKind::Range)
                })
            });
        let index = match selected_brush {
            Some(ix) => ix,
            None => {
                let adjust = self
                    .develop_ui
                    .gradients
                    .selected
                    .and_then(|ix| develop.gradients.as_slice().get(ix))
                    .map(|g| g.adjust)
                    .unwrap_or(LocalAdjust {
                        exposure: 25.0,
                        ..Default::default()
                    });
                let layer = Gradient {
                    kind: GradientKind::Brush,
                    feather: 0.5,
                    adjust,
                    ..Gradient::default()
                };
                let Some(ix) = self.add_mask_layer("Add brush mask", layer, cx) else {
                    return;
                };
                ix
            }
        };
        let at = display_point(position, rect);
        let ui = &mut self.develop_ui.gradients;
        ui.selected = Some(index);
        ui.drag = Some(GradientDrag {
            index,
            handle: Handle::Paint(at, erase),
        });
        self.paint_dabs(index, at, at, erase, rect, develop, true, cx);
    }

    /// Lays dabs along the stretch from `from` to `to` (fractions of the
    /// displayed photo) on brush layer `index`.
    fn paint_dabs(
        &mut self,
        index: usize,
        from: (f32, f32),
        to: (f32, f32),
        erase: bool,
        rect: Bounds<Pixels>,
        develop: &DevelopSettings,
        include_start: bool,
        cx: &mut Context<Self>,
    ) {
        let (w, h) = (f32::from(rect.size.width), f32::from(rect.size.height));
        let long = w.max(h).max(1.0);
        let radius = self.develop_ui.gradients.brush_size;
        let spacing = (radius * long * DAB_SPACING).max(1.0);
        let length = ((to.0 - from.0) * w).hypot((to.1 - from.1) * h);
        let steps = (length / spacing).floor() as usize;
        let mut points = Vec::new();
        if include_start {
            points.push(from);
        }
        for i in 1..=steps {
            let t = i as f32 * spacing / length.max(1e-3);
            points.push((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t));
        }
        if points.is_empty() {
            return;
        }
        let mut full = false;
        self.edit_gradient(index, "Brush stroke", cx, |g| {
            for p in points {
                let (x, y) = to_source(p, develop);
                if !g.add_dab(Dab { x, y, radius, erase }) {
                    full = true;
                    break;
                }
            }
        });
        if full {
            self.status_message = Some(
                format!("The brush layer is full ({MAX_DABS} dabs); start another layer").into(),
            );
        }
    }

    pub(super) fn edit_gradients(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut DevelopSettings),
    ) {
        self.edit_develop(
            label,
            edit,
            |develop| {
                (
                    String::new(),
                    format!("{} gradients", develop.gradients.len()),
                )
            },
            cx,
        );
    }

    fn edit_gradient(
        &mut self,
        index: usize,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Gradient),
    ) {
        self.edit_gradients(label, cx, |develop| {
            if let Some(gradient) = develop.gradients.get_mut(index) {
                edit(gradient);
            }
        });
    }

    /// Adds `layer`: joined to the selected mask's group when an Add,
    /// Subtract or Intersect is pending, else as a mask of its own. Opens
    /// the Masks panel to show it. Returns its index, or `None` (saying
    /// so) when the photo has no room for another.
    pub(crate) fn add_mask_layer(
        &mut self,
        label: &str,
        layer: Gradient,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        let ui = &mut self.develop_ui.gradients;
        let join = ui.join.take().zip(ui.selected);
        let mut added = None;
        self.edit_gradients(label, cx, |d| {
            added = match join {
                Some((combine, to)) => d.gradients.join(to, combine, layer),
                None => d.gradients.push(layer),
            };
        });
        match added {
            Some(_) => self.develop_ui.masks_panel = true,
            None => {
                self.status_message =
                    Some(format!("A photo can have up to {MAX_GRADIENTS} mask layers").into())
            }
        }
        cx.notify();
        added
    }

    /// Moves a mask and its parts towards the front (`1`) or back (`-1`);
    /// the selection follows.
    fn move_gradient(&mut self, index: usize, delta: i32, cx: &mut Context<Self>) {
        let Some(list) = self.catalog.selected_asset().map(|a| a.develop.gradients) else {
            return;
        };
        let mut moved = list;
        if moved.move_group(list.group_base(index), delta).is_none() {
            return;
        }
        // Where each layer went: the two swapped runs keep their order.
        let from = list.group_range(list.group_base(index));
        let (a, b) = if delta > 0 {
            (from.clone(), list.group_range(from.end))
        } else {
            (list.group_range(list.group_base(from.start - 1)), from.clone())
        };
        let ui = &mut self.develop_ui.gradients;
        ui.selected = ui.selected.map(|s| {
            if a.contains(&s) {
                s + b.len()
            } else if b.contains(&s) {
                s - a.len()
            } else {
                s
            }
        });
        self.edit_gradients("Reorder masks", cx, |d| d.gradients = moved);
    }

    /// Copies a mask (with its parts) or a part, and selects the copy.
    fn duplicate_gradient(&mut self, index: usize, cx: &mut Context<Self>) {
        let mut copy = None;
        self.edit_gradients("Duplicate mask", cx, |d| {
            copy = if d.gradients.combine_of(index) == MaskCombine::New {
                d.gradients.duplicate_group(index)
            } else {
                d.gradients.duplicate(index)
            };
        });
        match copy {
            Some(ix) => self.develop_ui.gradients.selected = Some(ix),
            None => {
                self.status_message = Some(
                    format!("A photo can have at most {MAX_GRADIENTS} mask layers.").into(),
                )
            }
        }
        cx.notify();
    }

    /// Removes a mask with its parts, or just a part.
    fn remove_gradient(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(list) = self.catalog.selected_asset().map(|a| a.develop.gradients) else {
            return;
        };
        let removed = if list.combine_of(index) == MaskCombine::New {
            list.group_range(index)
        } else {
            index..index + 1
        };
        let ui = &mut self.develop_ui.gradients;
        ui.drag = None;
        ui.join = None;
        ui.selected = match ui.selected {
            Some(s) if removed.contains(&s) => None,
            Some(s) if s >= removed.end => Some(s - removed.len()),
            other => other,
        };
        if ui.selected.is_none() {
            ui.compare = false;
        }
        self.edit_gradients("Remove mask", cx, |d| {
            if removed.len() > 1 || d.gradients.combine_of(index) == MaskCombine::New {
                d.gradients.remove_group(index);
            } else {
                d.gradients.remove(index);
            }
        });
    }

    /// Delete / Backspace in Develop: removes the selected gradient while
    /// its tool is out. Returns whether it did.
    pub(crate) fn delete_selected_gradient(&mut self, cx: &mut Context<Self>) -> bool {
        match self.develop_ui.gradients.selected {
            Some(ix) if self.develop_ui.gradients.tool.is_some() => {
                self.remove_gradient(ix, cx);
                true
            }
            _ => false,
        }
    }

    // --- On the photo ---------------------------------------------------------

    /// Screen ↔ photo mapping for the current layout.
    fn gradient_space(&self) -> Option<(Bounds<Pixels>, DevelopSettings)> {
        let develop = self.catalog.selected_asset()?.develop;
        let rect = self
            .develop_ui
            .zoom
            .photo_rect(self.develop_image_size()?)?;
        Some((rect, develop))
    }

    pub(super) fn render_gradient_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ui = &self.develop_ui.gradients;
        if ui.tool.is_none() || self.develop_ui.zoom.space_held {
            return None;
        }
        let (rect, develop) = self.gradient_space()?;
        let shapes: Vec<_> = develop
            .gradients
            .as_slice()
            .iter()
            .enumerate()
            .map(|(ix, g)| Shape::new(&g.on_display(&develop), rect, ui.selected == Some(ix)))
            .collect();
        let theme = self.theme;

        Some(
            div()
                .id("gradient-overlay")
                .absolute()
                .inset_0()
                .cursor(self.gradient_cursor())
                .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _w, cx| {
                    if this.develop_ui.gradients.drag.is_none() {
                        this.gradient_hover(event.position, cx);
                    }
                }))
                .child(
                    canvas(
                        |_, _, _| {},
                        move |_, _, window, _| {
                            for shape in &shapes {
                                shape.paint(window, &theme);
                            }
                        },
                    )
                    .size_full(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _w, cx| {
                        cx.stop_propagation();
                        this.gradient_pointer_down(event.position, event.modifiers.alt, cx);
                    }),
                )
                .into_any_element(),
        )
    }

    /// The handle under `position`: the selected gradient's first, then
    /// any gradient's, the newest on top.
    fn gradient_handle_at(&self, position: Point<Pixels>) -> Option<(usize, Handle)> {
        let (rect, develop) = self.gradient_space()?;
        if !rect.contains(&position) {
            return None;
        }
        let on_photo = display_point(position, rect);
        let gradients = develop.gradients.as_slice();
        if let Some(ix) = self.develop_ui.gradients.selected {
            if let Some(g) = gradients.get(ix) {
                let shape = Shape::new(&g.on_display(&develop), rect, true);
                if let Some(handle) = shape.handle_at(position, on_photo) {
                    return Some((ix, handle));
                }
            }
        }
        gradients.iter().enumerate().rev().find_map(|(ix, g)| {
            let shape = Shape::new(&g.on_display(&develop), rect, false);
            shape.handle_at(position, on_photo).map(|handle| (ix, handle))
        })
    }

    /// The cursor over the mask overlay: a closed hand while carrying,
    /// resize arrows on a radius handle, an open hand over something that
    /// can be picked up, else the crosshair.
    fn gradient_cursor(&self) -> gpui::CursorStyle {
        use gpui::CursorStyle as C;
        let ui = &self.develop_ui.gradients;
        if ui.tool == Some(GradientKind::Brush) || ui.paint_layer {
            return C::Crosshair;
        }
        let kind = match ui.drag {
            Some(drag) => match HoverKind::of(drag.handle, self.display_tilt(drag.index)) {
                HoverKind::Grab => return rustyedit_ui::GRABBING_CURSOR,
                other => other,
            },
            None => ui.hover,
        };
        kind.cursor()
    }

    /// Gradient `index`'s tilt as shown on the photo, in degrees.
    fn display_tilt(&self, index: usize) -> f32 {
        self.gradient_space()
            .and_then(|(_, develop)| {
                develop
                    .gradients
                    .as_slice()
                    .get(index)
                    .map(|g| g.on_display(&develop).angle)
            })
            .unwrap_or(0.0)
    }

    /// Tracks what the pointer is over, redrawing only when that changes.
    fn gradient_hover(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.develop_ui.gradients.paint_layer {
            return;
        }
        let kind = self
            .gradient_handle_at(position)
            .map_or(HoverKind::Nothing, |(ix, handle)| {
                HoverKind::of(handle, self.display_tilt(ix))
            });
        if kind != self.develop_ui.gradients.hover {
            self.develop_ui.gradients.hover = kind;
            cx.notify();
        }
    }

    /// Grabs a handle of the selected gradient under the pointer, selects a
    /// gradient clicked inside, or adds a new one.
    fn gradient_pointer_down(
        &mut self,
        position: Point<Pixels>,
        erase: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((rect, develop)) = self.gradient_space() else {
            return;
        };
        if !rect.contains(&position) {
            return;
        }
        if self.develop_ui.gradients.tool == Some(GradientKind::Brush)
            || self.develop_ui.gradients.paint_layer
        {
            self.begin_brush_stroke(position, rect, &develop, erase, cx);
            return;
        }
        if let Some((ix, handle)) = self.gradient_handle_at(position) {
            let ui = &mut self.develop_ui.gradients;
            ui.selected = Some(ix);
            ui.drag = Some(GradientDrag { index: ix, handle });
            cx.notify();
            return;
        }
        // Wait for a drag before adding anything.
        self.develop_ui.gradients.pending = Some(position);
        cx.notify();
    }

    /// Adds a gradient at `position` with a sensible size, ready for the
    /// drag that follows to set its direction or radius.
    fn add_gradient(
        &mut self,
        position: Point<Pixels>,
        rect: Bounds<Pixels>,
        develop: &DevelopSettings,
        cx: &mut Context<Self>,
    ) {
        let Some(kind) = self.develop_ui.gradients.tool else {
            return;
        };
        if matches!(kind, GradientKind::Brush | GradientKind::Range) {
            return;
        }
        let at = display_point(position, rect);
        // Start from the selected gradient's adjustments, or a gentle
        // default that shows straight away what the mask covers.
        let adjust = self
            .develop_ui
            .gradients
            .selected
            .and_then(|ix| develop.gradients.as_slice().get(ix))
            .map(|g| g.adjust)
            .unwrap_or(LocalAdjust {
                exposure: if kind == GradientKind::Linear {
                    -25.0
                } else {
                    25.0
                },
                ..Default::default()
            });
        let gradient = Gradient {
            kind,
            start: to_source(at, develop),
            end: to_source((at.0, (at.1 + 0.25).min(1.0)), develop),
            radius: (0.15, 0.15),
            feather: 0.5,
            invert: false,
            adjust,
            ..Gradient::default()
        };
        if let Some(ix) = self.add_mask_layer(&format!("Add {} mask", kind.label().to_lowercase()), gradient, cx) {
            let ui = &mut self.develop_ui.gradients;
            ui.selected = Some(ix);
            ui.drag = Some(GradientDrag {
                index: ix,
                handle: match kind {
                    GradientKind::Radial => Handle::Radius,
                    _ => Handle::End,
                },
            });
        }
    }

    /// Follows a handle drag; `true` while one is in progress.
    pub(super) fn gradient_drag_move(
        &mut self,
        position: Point<Pixels>,
        dragging: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(start) = self.develop_ui.gradients.pending {
            if !dragging {
                // Released without dragging: a click, which adds nothing.
                self.develop_ui.gradients.pending = None;
                return true;
            }
            let (dx, dy) = (
                f32::from(position.x - start.x),
                f32::from(position.y - start.y),
            );
            if (dx * dx + dy * dy).sqrt() < ADD_DRAG_THRESHOLD {
                return true;
            }
            self.develop_ui.gradients.pending = None;
            let Some((rect, develop)) = self.gradient_space() else {
                return true;
            };
            self.add_gradient(start, rect, &develop, cx);
        }
        let Some(drag) = self.develop_ui.gradients.drag else {
            return false;
        };
        if !dragging {
            self.develop_ui.gradients.drag = None;
            cx.notify();
            return true;
        }
        let Some((rect, develop)) = self.gradient_space() else {
            return true;
        };
        let at = display_point(position, rect);
        let long_edge = f32::from(rect.size.width.max(rect.size.height)).max(1.0);
        let quarter_turned = ((develop.rotation_degrees / 90.0).round() as i32).rem_euclid(2) == 1;

        if let Handle::Paint(last, erase) = drag.handle {
            let dist_px = ((at.0 - last.0) * f32::from(rect.size.width))
                .hypot((at.1 - last.1) * f32::from(rect.size.height));
            let spacing = (self.develop_ui.gradients.brush_size * long_edge * DAB_SPACING).max(1.0);
            if dist_px >= spacing {
                // Lay dabs up to the pointer, and remember where the last one went.
                let steps = (dist_px / spacing).floor();
                let t = steps * spacing / dist_px;
                let reached = (last.0 + (at.0 - last.0) * t, last.1 + (at.1 - last.1) * t);
                self.paint_dabs(drag.index, last, at, erase, rect, &develop, false, cx);
                self.develop_ui.gradients.drag = Some(GradientDrag {
                    handle: Handle::Paint(reached, erase),
                    ..drag
                });
            }
            return true;
        }

        if let Handle::Move(last) = drag.handle {
            self.develop_ui.gradients.drag = Some(GradientDrag {
                handle: Handle::Move(at),
                ..drag
            });
            let delta = (at.0 - last.0, at.1 - last.1);
            self.edit_gradient(drag.index, "Move gradient", cx, |g| {
                let shift = |p: (f32, f32)| {
                    let (x, y) = to_display(p, &develop);
                    to_source((x + delta.0, y + delta.1), &develop)
                };
                g.start = shift(g.start);
                g.end = shift(g.end);
            });
            return true;
        }

        self.edit_gradient(drag.index, "Shape gradient", cx, |g| match drag.handle {
            Handle::Start => g.start = to_source(at, &develop),
            Handle::End => g.end = to_source(at, &develop),
            Handle::Radius => {
                let centre = to_display(g.start, &develop);
                let dx = (at.0 - centre.0) * f32::from(rect.size.width);
                let dy = (at.1 - centre.1) * f32::from(rect.size.height);
                let radius = ((dx * dx + dy * dy).sqrt() / long_edge).clamp(0.01, 1.5);
                g.radius = (radius, radius);
            }
            Handle::Rotate(offset) => {
                let centre = to_display(g.start, &develop);
                let dx = (at.0 - centre.0) * f32::from(rect.size.width);
                let dy = (at.1 - centre.1) * f32::from(rect.size.height);
                if dx.hypot(dy) > 2.0 {
                    // Ovals look the same turned half a circle, so the
                    // tilt is kept within a quarter either way.
                    let mut shown = (dy.atan2(dx).to_degrees() + offset + 90.0).rem_euclid(180.0) - 90.0;
                    if shown.abs() < 2.5 {
                        shown = 0.0;
                    }
                    // Back to the original photo, where a mirror reverses it.
                    g.angle = if develop.flip_horizontal != develop.flip_vertical {
                        -shown
                    } else {
                        shown
                    };
                }
            }
            Handle::RadiusX | Handle::RadiusY => {
                let centre = to_display(g.start, &develop);
                let horizontal = matches!(drag.handle, Handle::RadiusX);
                // How far along the oval's own axis the pointer is.
                let tilt = g.on_display(&develop).angle.to_radians();
                let (sin, cos) = tilt.sin_cos();
                let dx = (at.0 - centre.0) * f32::from(rect.size.width);
                let dy = (at.1 - centre.1) * f32::from(rect.size.height);
                let distance = if horizontal {
                    (dx * cos + dy * sin).abs()
                } else {
                    (-dx * sin + dy * cos).abs()
                };
                let radius = (distance / long_edge).clamp(0.01, 1.5);
                // Radii are kept on the original photo, whose axes swap
                // with a quarter turn.
                if horizontal != quarter_turned {
                    g.radius.0 = radius;
                } else {
                    g.radius.1 = radius;
                }
            }
            Handle::Move(_) | Handle::Paint(..) => {}
        });
        true
    }

    pub(super) fn end_gradient_drag(&mut self) {
        self.develop_ui.gradients.drag = None;
        self.develop_ui.gradients.pending = None;
    }
}

/// A screen position as a fraction of the displayed photo.
fn display_point(position: Point<Pixels>, rect: Bounds<Pixels>) -> (f32, f32) {
    let x = f32::from(position.x - rect.origin.x) / f32::from(rect.size.width).max(1.0);
    let y = f32::from(position.y - rect.origin.y) / f32::from(rect.size.height).max(1.0);
    (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
}

/// A gradient in screen coordinates, for drawing and picking handles.
struct Shape {
    kind: GradientKind,
    start: Point<Pixels>,
    end: Point<Pixels>,
    radius: (f32, f32),
    /// Radial: the oval's tilt, radians clockwise on screen.
    angle: f32,
    feather: f32,
    selected: bool,
    /// Brush dabs on screen: centre, radius and whether it erases.
    dabs: Vec<(Point<Pixels>, f32, bool)>,
}

impl Shape {
    /// `g` must already be on the display.
    fn new(g: &Gradient, rect: Bounds<Pixels>, selected: bool) -> Self {
        let (w, h) = (f32::from(rect.size.width), f32::from(rect.size.height));
        let at = |(x, y): (f32, f32)| point(rect.origin.x + px(x * w), rect.origin.y + px(y * h));
        let long = w.max(h);
        Self {
            kind: g.kind,
            start: at(g.start),
            end: at(g.end),
            radius: (g.radius.0 * long, g.radius.1 * long),
            angle: g.angle.to_radians(),
            feather: g.feather,
            selected,
            dabs: g
                .dabs()
                .map(|d| (at((d.x, d.y)), d.radius * long, d.erase))
                .collect(),
        }
    }

    fn handles(&self) -> Vec<(Point<Pixels>, Handle)> {
        match self.kind {
            GradientKind::Brush
            | GradientKind::Range
            | GradientKind::Subject
            | GradientKind::Sky
            | GradientKind::Background => Vec::new(),
            GradientKind::Linear => vec![
                (self.start, Handle::Start),
                (self.end, Handle::End),
                (midpoint(self.start, self.end), Handle::Move((0.0, 0.0))),
            ],
            GradientKind::Radial => {
                let (sin, cos) = self.angle.sin_cos();
                // The oval's own axes on screen.
                let along = |d: f32| point(px(cos * d), px(sin * d));
                let across = |d: f32| point(px(-sin * d), px(cos * d));
                vec![
                    (self.start, Handle::Move((0.0, 0.0))),
                    (self.start + along(self.radius.0), Handle::RadiusX),
                    (self.start + across(self.radius.1), Handle::RadiusY),
                    // Off the top, clear of the oval, to turn it by.
                    (
                        self.start - across(self.radius.1 + ROTATE_HANDLE_GAP),
                        Handle::Rotate(0.0),
                    ),
                ]
            }
        }
    }

    /// The handle under `position`; `on_photo` seeds a move's start.
    fn handle_at(&self, position: Point<Pixels>, on_photo: (f32, f32)) -> Option<Handle> {
        let near = |p: Point<Pixels>| {
            let (dx, dy) = (f32::from(p.x - position.x), f32::from(p.y - position.y));
            dx * dx + dy * dy <= HANDLE_REACH * HANDLE_REACH
        };
        let handle = self
            .handles()
            .into_iter()
            .find(|(p, _)| near(*p))
            .map(|(_, h)| h)
            // Grabbing inside a radial gradient moves it too.
            .or_else(|| {
                (self.kind == GradientKind::Radial && self.contains(position))
                    .then_some(Handle::Move((0.0, 0.0)))
            })
            // Just outside the selected oval, anywhere around it, turns it.
            .or_else(|| {
                (self.kind == GradientKind::Radial
                    && self.selected
                    && self.outside_distance(position) <= ROTATE_ZONE)
                    .then_some(Handle::Rotate(0.0))
            })?;
        Some(match handle {
            Handle::Move(_) => Handle::Move(on_photo),
            Handle::Rotate(_) => Handle::Rotate(self.angle.to_degrees() - self.pointer_direction(position)),
            other => other,
        })
    }

    /// The pointer's direction from the centre, in degrees clockwise from
    /// the right.
    fn pointer_direction(&self, position: Point<Pixels>) -> f32 {
        f32::from(position.y - self.start.y)
            .atan2(f32::from(position.x - self.start.x))
            .to_degrees()
    }

    /// Roughly how many pixels `position` is beyond the oval's edge;
    /// infinite when it is inside.
    fn outside_distance(&self, position: Point<Pixels>) -> f32 {
        if self.contains(position) {
            return f32::INFINITY;
        }
        let (sin, cos) = self.angle.sin_cos();
        let (ox, oy) = (
            f32::from(position.x - self.start.x),
            f32::from(position.y - self.start.y),
        );
        let u = (ox * cos + oy * sin) / self.radius.0.max(1.0);
        let v = (-ox * sin + oy * cos) / self.radius.1.max(1.0);
        (u.hypot(v) - 1.0) * (self.radius.0 + self.radius.1) / 2.0
    }

    fn contains(&self, position: Point<Pixels>) -> bool {
        let (sin, cos) = self.angle.sin_cos();
        let (ox, oy) = (
            f32::from(position.x - self.start.x),
            f32::from(position.y - self.start.y),
        );
        let dx = (ox * cos + oy * sin) / self.radius.0.max(1.0);
        let dy = (-ox * sin + oy * cos) / self.radius.1.max(1.0);
        dx * dx + dy * dy <= 1.0
    }

    fn paint(&self, window: &mut Window, theme: &Theme) {
        let colour = if self.selected {
            theme.accent
        } else {
            gpui::white().opacity(0.85)
        };
        let shadow = gpui::black().opacity(0.5);
        let mut both = |path: Vec<Point<Pixels>>, closed: bool, width: f32, dash: bool| {
            stroke(window, &path, closed, width + 1.5, shadow, false);
            stroke(window, &path, closed, width, colour, dash);
        };
        match self.kind {
            GradientKind::Linear => {
                // Lines across the photo at the start, middle and end,
                // perpendicular to the gradient's direction.
                let (dx, dy) = (
                    f32::from(self.end.x - self.start.x),
                    f32::from(self.end.y - self.start.y),
                );
                let length = (dx * dx + dy * dy).sqrt().max(1.0);
                let across = point(px(-dy / length * 4000.0), px(dx / length * 4000.0));
                let line = |at: Point<Pixels>| vec![at - across, at + across];
                both(line(self.start), false, 1.25, false);
                both(line(midpoint(self.start, self.end)), false, 1.0, true);
                both(line(self.end), false, 1.25, false);
                both(vec![self.start, self.end], false, 1.0, false);
            }
            GradientKind::Range
            | GradientKind::Brush
            | GradientKind::Subject
            | GradientKind::Sky
            | GradientKind::Background => {}
            GradientKind::Radial => {
                both(ellipse(self.start, self.radius, self.angle), true, 1.25, false);
                let inner = 1.0 - self.feather.clamp(0.0, 1.0);
                if inner > 0.02 {
                    let r = (self.radius.0 * inner, self.radius.1 * inner);
                    both(ellipse(self.start, r, self.angle), true, 1.0, true);
                }
                if self.selected {
                    // A stalk to the turn handle.
                    let (sin, cos) = self.angle.sin_cos();
                    let top = self.start - point(px(-sin * self.radius.1), px(cos * self.radius.1));
                    let handle = self.start
                        - point(
                            px(-sin * (self.radius.1 + ROTATE_HANDLE_GAP)),
                            px(cos * (self.radius.1 + ROTATE_HANDLE_GAP)),
                        );
                    both(vec![top, handle], false, 1.0, false);
                }
            }
        }
        // What's been painted, as a soft wash.
        if self.selected && self.kind != GradientKind::Range {
            for &(centre, radius, erase) in &self.dabs {
                if erase {
                    continue;
                }
                let mut path = PathBuilder::fill();
                path.add_polygon(&ellipse(centre, (radius, radius), 0.0), true);
                if let Ok(path) = path.build() {
                    window.paint_path(path, theme.accent.opacity(0.10));
                }
            }
        }
        if self.selected {
            for (p, _) in self.handles() {
                stroke(
                    window,
                    &ellipse(p, (HANDLE_SIZE, HANDLE_SIZE), 0.0),
                    true,
                    3.0,
                    shadow,
                    false,
                );
                stroke(
                    window,
                    &ellipse(p, (HANDLE_SIZE, HANDLE_SIZE), 0.0),
                    true,
                    1.5,
                    colour,
                    false,
                );
            }
        }
    }
}

fn midpoint(a: Point<Pixels>, b: Point<Pixels>) -> Point<Pixels> {
    point((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

/// An ellipse's outline, tilted `angle` radians clockwise.
fn ellipse(centre: Point<Pixels>, (rx, ry): (f32, f32), angle: f32) -> Vec<Point<Pixels>> {
    const STEPS: usize = 72;
    let (sin, cos) = angle.sin_cos();
    (0..STEPS)
        .map(|i| {
            let a = i as f32 / STEPS as f32 * std::f32::consts::TAU;
            let (x, y) = (a.cos() * rx, a.sin() * ry);
            centre + point(px(x * cos - y * sin), px(x * sin + y * cos))
        })
        .collect()
}

fn stroke(
    window: &mut Window,
    points: &[Point<Pixels>],
    closed: bool,
    width: f32,
    colour: Hsla,
    dashed: bool,
) {
    let mut path = PathBuilder::stroke(px(width));
    if dashed {
        path = path.dash_array(&[sp(5.0), sp(4.0)]);
    }
    path.add_polygon(points, closed);
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

/// Colour ramps for the temperature and tint sliders, as on the globals.
fn local_track(prop: LocalProp) -> SliderTrack {
    match prop {
        LocalProp::Temperature => {
            SliderTrack::Gradient(wheel(215.0, 0.6, 0.55), wheel(48.0, 0.8, 0.55))
        }
        LocalProp::Tint => SliderTrack::Gradient(wheel(120.0, 0.5, 0.5), wheel(300.0, 0.5, 0.55)),
        _ => SliderTrack::Accent,
    }
}

/// The icon a mask of `kind` is listed with.
pub(super) fn kind_icon(kind: GradientKind) -> rustyedit_ui::Icon {
    match kind {
        GradientKind::Linear => rustyedit_ui::Icon::LinearGradient,
        GradientKind::Radial => rustyedit_ui::Icon::RadialGradient,
        GradientKind::Brush => rustyedit_ui::Icon::Brush,
        GradientKind::Range => rustyedit_ui::Icon::RangeMask,
        GradientKind::Subject | GradientKind::Sky | GradientKind::Background => {
            rustyedit_ui::Icon::Auto
        }
    }
}

/// How a joined mask is marked in the list.
pub(super) fn combine_glyph(combine: MaskCombine) -> &'static str {
    match combine {
        MaskCombine::New => "",
        MaskCombine::Add => "+",
        MaskCombine::Subtract => "\u{2212}",
        MaskCombine::Intersect => "\u{2229}",
    }
}
