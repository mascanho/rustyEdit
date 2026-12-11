//! The icon rails beside the side docks: which tools each shows, which one
//! is active, and what activating it does. The rail widget lives in
//! `rustyedit_ui`; the tool registry in `rustyedit_core::RailTool`.

use gpui::{prelude::*, AnyElement, Context};
use rustyedit_core::{settings::DockSide, RailTool};
use rustyedit_ui::{Icon, PanelSide, RailButton};

use crate::workspace::Workspace;

impl Workspace {
    /// The Info tab is showing in the Library, so the photo's metadata is
    /// wanted.
    pub(crate) fn library_info_tab_open(&self) -> bool {
        self.mode == crate::workspace::Mode::Library
            && !self.right_panel_collapsed
            && self.active_rail_tool(DockSide::Right) == Some(RailTool::Info)
    }

    /// The Presets tab is open in a Library dock.
    pub(crate) fn library_presets_open(&self) -> bool {
        self.mode == crate::workspace::Mode::Library
            && (self.left_rail_tool == Some(RailTool::Presets)
                || self.right_rail_tool == Some(RailTool::Presets))
    }

    /// Opens the Presets panel in the Library's left dock (or closes it if
    /// it's open), for applying presets while looking at the loupe.
    pub(crate) fn toggle_library_presets(&mut self, cx: &mut Context<Self>) {
        if self.library_presets_open() {
            self.toggle_rail_tool(DockSide::Left, RailTool::Presets, cx);
            return;
        }
        self.left_panel_collapsed = false;
        self.left_rail_tool = None;
        self.toggle_rail_tool(DockSide::Left, RailTool::Presets, cx);
    }

    pub(crate) fn active_rail_tool(&self, side: DockSide) -> Option<RailTool> {
        match side {
            // Frames belong to Develop; the Library never shows them.
            DockSide::Left => self
                .left_rail_tool
                .filter(|tool| *tool != RailTool::Frames || self.mode == crate::workspace::Mode::Develop),
            // In the Library the right column's icons are tabs: one is
            // always showing, Info by default.
            DockSide::Right if self.mode == crate::workspace::Mode::Library => {
                self.right_rail_tool.or(Some(RailTool::Info))
            }
            DockSide::Right => self.right_rail_tool,
        }
    }

    /// Builds `side`'s rail from the tool registry.
    pub(crate) fn render_rail(&self, side: DockSide, cx: &mut Context<Self>) -> AnyElement {
        let active = self.active_rail_tool(side);
        let (id, panel_side) = match side {
            DockSide::Left => ("rail-left", PanelSide::Left),
            DockSide::Right => ("rail-right", PanelSide::Right),
        };
        let develop = self.mode == crate::workspace::Mode::Develop;
        // Beside Develop's editing panel the rail switches what the panel
        // shows: the adjustments, or the masks and their layers. (The
        // Library's tools there had nothing to show in Develop.)
        let buttons = if develop && side == self.develop_panel_side() {
            let masks = self.develop_ui.masks_panel;
            let count = self
                .catalog
                .selected_asset()
                .map_or(0, |a| a.develop.gradients.len());
            vec![
                RailButton {
                    id: format!("{id}-develop-edit").into(),
                    icon: Icon::Adjust,
                    tooltip: "Edit: the adjustments".into(),
                    active: !masks,
                    on_click: Box::new(cx.listener(|this, _, _window, cx| {
                        this.show_masks_panel(false, cx);
                    })),
                },
                RailButton {
                    id: format!("{id}-develop-masks").into(),
                    icon: Icon::Masks,
                    tooltip: if count == 0 {
                        "Masks: local adjustments".into()
                    } else {
                        format!("Masks ({count})").into()
                    },
                    active: masks,
                    on_click: Box::new(cx.listener(|this, _, _window, cx| {
                        let open = !this.develop_ui.masks_panel;
                        this.show_masks_panel(open, cx);
                    })),
                },
            ]
        } else {
            RailTool::for_side(side)
                .iter()
                .filter(|tool| develop || **tool != RailTool::Frames)
                .map(|&tool| RailButton {
                    id: format!("{id}-{}", tool.label()).into(),
                    icon: rail_icon(tool),
                    tooltip: tool.label().into(),
                    active: active == Some(tool),
                    on_click: Box::new(cx.listener(move |this, _, _window, cx| {
                        this.toggle_rail_tool(side, tool, cx);
                    })),
                })
                .collect()
        };
        // The rail beside Develop's editing panel also holds the
        // composition guides, the view options and the Before / After bar's
        // switch, which act on the photo; the Library's right rail, that
        // switch.
        let tail = if develop && side == self.develop_panel_side() {
            vec![
                self.guides_rail_button(side, cx),
                self.view_rail_button(side, cx),
                self.compare_bar_rail_button(cx),
                self.rating_rail_button(cx),
            ]
        } else if self.mode == crate::workspace::Mode::Library && side == DockSide::Right {
            vec![self.compare_bar_rail_button(cx)]
        } else {
            Vec::new()
        };
        rustyedit_ui::icon_rail_with(id, &self.theme, panel_side, buttons, tail).into_any_element()
    }

    /// Orders a dock and its rail so the rail sits on the edge facing the
    /// photo: right of a left dock, left of a right dock. A layout with no
    /// dock on that side gets no rail either.
    pub(crate) fn dock_with_rail(
        &self,
        side: DockSide,
        dock: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(dock) = dock else {
            return Vec::new();
        };
        // A collapsed dock collapses entirely, rail included; only the
        // dock's own thin expand strip remains.
        let collapsed = match side {
            DockSide::Left => self.left_panel_collapsed,
            DockSide::Right => self.right_panel_collapsed,
        };
        if collapsed {
            return vec![dock];
        }
        let rail = self.render_rail(side, cx);
        let grip = self.resize_grip(crate::resize::ResizeTarget::Dock(side), cx);
        match side {
            DockSide::Left => vec![dock, grip, rail],
            DockSide::Right => vec![rail, grip, dock],
        }
    }

    pub(crate) fn toggle_rail_tool(
        &mut self,
        side: DockSide,
        tool: RailTool,
        cx: &mut Context<Self>,
    ) {
        // The Library's right-hand icons are tabs, so clicking the open one
        // keeps it open rather than closing it.
        let tabs = side == DockSide::Right && self.mode == crate::workspace::Mode::Library;
        let current = self.active_rail_tool(side);
        let slot = match side {
            DockSide::Left => &mut self.left_rail_tool,
            DockSide::Right => &mut self.right_rail_tool,
        };
        *slot = if current == Some(tool) && !tabs {
            None
        } else {
            Some(tool)
        };
        if *slot == Some(tool) {
            self.activate_rail_tool(tool, cx);
        }
        cx.notify();
    }

    /// A tool that takes over its dock shows its own content instead of the
    /// layout's panels; tools without one return `None` and leave the dock
    /// as it was. Add new dock-hosted tools here.
    pub(crate) fn rail_tool_content(
        &self,
        tool: RailTool,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        match tool {
            RailTool::Folders => Some(self.navigator_sections(cx)),
            RailTool::History => Some(self.history_sections()),
            RailTool::Snapshots => Some(self.snapshots_section(cx)),
            RailTool::Collections => Some(self.albums_sections(cx)),
            RailTool::Search => Some(self.search_sections(cx)),
            RailTool::Filters => Some(self.filters_sections(cx)),
            RailTool::Presets => Some(self.presets_sections(cx)),
            RailTool::Frames => Some(self.frames_sections(cx)),
            RailTool::Keywords => Some(self.keywords_sections(cx)),
            RailTool::Info => Some(self.info_tab_sections(cx)),
            RailTool::Details => Some(self.details_tab_sections(cx)),
            RailTool::Adjust => Some(self.adjust_tab_sections(cx)),
            RailTool::Duplicates => Some(self.duplicates_sections(cx)),
        }
    }

    /// Opens the right dock on `tool` (Keywords, Duplicates, …).
    pub(crate) fn open_right_tool(&mut self, tool: RailTool, cx: &mut Context<Self>) {
        self.right_panel_collapsed = false;
        self.right_rail_tool = Some(tool);
        self.activate_rail_tool(tool, cx);
        cx.notify();
    }

    /// The extension point: give each tool its behaviour here as it's built.
    fn activate_rail_tool(&mut self, tool: RailTool, cx: &mut Context<Self>) {
        // In the Library, the Presets tab renders the selected photo's edits
        // so the Navigator shows what a preset does.
        if tool == RailTool::Presets && self.library_presets_open() {
            if self.source_image_for != self.catalog.selected_asset().map(|a| a.id) {
                self.load_source_image(cx);
            }
            return;
        }
        if tool == RailTool::Info {
            self.request_metadata(cx);
        }
        if tool == RailTool::Duplicates {
            self.ensure_duplicates(cx);
            return;
        }
        if matches!(
            tool,
            RailTool::Folders
                | RailTool::History
                | RailTool::Snapshots
                | RailTool::Collections
                | RailTool::Search
                | RailTool::Filters
                | RailTool::Presets
                | RailTool::Frames
                | RailTool::Keywords
                | RailTool::Info
                | RailTool::Details
                | RailTool::Adjust
        ) {
            return; // Shown in the dock itself; nothing to announce.
        }
        self.status_message = Some(format!("{} \u{2014} coming soon", tool.label()).into());
    }
}

/// The icon each rail tool is drawn with.
fn rail_icon(tool: RailTool) -> Icon {
    match tool {
        RailTool::Folders => Icon::Folder,
        RailTool::Search => Icon::Search,
        RailTool::Collections => Icon::Collections,
        RailTool::Filters => Icon::Filter,
        RailTool::Presets => Icon::Presets,
        RailTool::Frames => Icon::Frame,
        RailTool::Duplicates => Icon::Duplicates,
        RailTool::History => Icon::History,
        RailTool::Snapshots => Icon::Camera,
        RailTool::Info => Icon::Info,
        RailTool::Details => Icon::Edit,
        RailTool::Adjust => Icon::Adjust,
        RailTool::Keywords => Icon::Tag,
    }
}

impl Workspace {
    /// The rail button that shows or hides the floating stars and colour
    /// labels over the photo (Develop only).
    fn rating_rail_button(&self, cx: &mut Context<Self>) -> AnyElement {
        use gpui::{div, ClickEvent};
        let theme = self.theme;
        let on = self.settings.layout.rating_rail;
        div()
            .id("rail-rating")
            .flex()
            .items_center()
            .justify_center()
            .size(gpui::px(rustyedit_ui::RAIL_BUTTON_SIZE))
            .rounded_md()
            .cursor_pointer()
            .when(on, |el| el.bg(theme.accent_muted))
            .when(!on, |el| el.hover(|el| el.bg(theme.surface_elevated)))
            .child(rustyedit_ui::icon(
                if on { Icon::StarFilled } else { Icon::Star },
                16.0,
                if on { theme.star } else { theme.text_muted },
            ))
            .tooltip(rustyedit_ui::tip(
                if on { "Hide the stars and colours over the photo" } else { "Show the stars and colours over the photo" },
                &theme,
            ))
            .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                let show = !this.settings.layout.rating_rail;
                this.update_settings(|s| s.layout.rating_rail = show, cx);
                cx.notify();
            }))
            .into_any_element()
    }
}
