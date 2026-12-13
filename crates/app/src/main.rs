//! RustyEdit: a Lightroom-inspired cataloging and editing app built with
//! GPUI. The binary is intentionally thin — it only wires up keybindings,
//! the menu, and the window, then hands off to `Workspace`.

mod actions;
mod activity;
mod albums;
mod catalogs;
mod commands;
mod compare;
mod context_menu;
mod cull;
mod cull_bar;
mod develop;
mod app_icon;
mod display_profile;
mod duplicates;
mod edit_clipboard;
mod export;
mod export_presets;
mod file_ops;
mod file_tree;
mod filmstrip;
mod filters_panel;
mod footer_zoom;
mod grid;
mod hdr_merge;
mod histogram;
mod histogram_panel;
mod history_panel;
mod import;
mod before_after;
mod edited_thumbs;
mod dropdown;
mod focus_point;
mod import_filter;
mod info_overlay;
mod inspector_tabs;
mod keywords;
mod library;
mod maintenance;
mod metadata_panel;
mod panel_footers;
mod rail;
mod resize;
mod selection;
mod sidecars;
mod settings_view;
mod quit_prompt;
mod size_menu;
mod stacks;
mod sync_settings;
mod toasts;
mod undo;
mod virtual_copies;
mod wheel_zoom;
mod workspace;
mod zine_bar;
mod zine_compose;
mod zine_edit;
mod zine_ideas;
mod zine_manage;
mod zine_pages;
mod zine_panel;
mod zine_visuals;
mod zines;

use gpui::{
    point, prelude::*, px, size, App, Application, Bounds, KeyBinding, Menu, MenuItem,
    TitlebarOptions, WindowBounds, WindowOptions,
};

use actions::{
    AutoStack, BackupCatalog, ClearCache, CloseSettings, CycleBackground, CycleFilter, CycleLayout,
    DeleteFromCatalog, DeleteFromDisk, FindDuplicates, FlagPick, FlagReject, FlagUnflag,
    FocusSearch, GoDevelop, GoExport, GoLibrary, ImportFolder, LabelBlue, LabelGreen, LabelRed,
    LabelYellow, NextImage, OpenSettings, OptimizeCatalog, PrevImage, Quit, Rating0, Rating1,
    Rating2, Rating3, Rating4, Rating5, Redo, RenamePhoto, RestoreAutoBackup, RestoreCatalog, RestoreRemoved,
    RevealInFinder, RotateLeft, RotateRight, SelectAll, StackSelected, SyncFolders, ToggleBeforeAfter, ToggleFocusPoint, ToggleInfo,
    ToggleStack, ToggleZoom, Undo, Unstack, ViewCompare, ViewSurvey,
};
use actions::{
    AutoTone, CreateVirtualCopy, MatchLook, MergeFocusStack, MergePanorama, MergeToHdr, PickBestOfBursts, PresetFromPhoto, RejectSoftPhotos, RejectBadExposures,
    SyncSettings, ToggleCommandPalette, ToggleCullView, ToggleLoupe, ToggleShortcuts, ToolRemove,
    ToolWhiteBalance, ToolCrop,
    CycleGridStyle, GridLarger, GridSmaller, ToolLinearGradient, ToolRadialGradient,
    ToolSpotRemoval, ExtendDown, ExtendFirst, ExtendLast, ExtendLeft, ExtendRight, ExtendUp,
    SelectDown, SelectFirst, SelectLast, SelectPageDown, SelectPageUp, SelectUp,
};
use workspace::Workspace;

const KEY_CONTEXT: &str = "Workspace";

/// Every shortcut's default key, before any of the user's own changes
/// (see `apply_key_bindings`) are layered on.
fn default_key_bindings() -> Vec<KeyBinding> {
    vec![
            KeyBinding::new("secondary-q", Quit, None),
            KeyBinding::new("secondary-o", ImportFolder, Some(KEY_CONTEXT)),
            KeyBinding::new("right", NextImage, Some(KEY_CONTEXT)),
            KeyBinding::new("left", PrevImage, Some(KEY_CONTEXT)),
            KeyBinding::new("up", SelectUp, Some(KEY_CONTEXT)),
            KeyBinding::new("down", SelectDown, Some(KEY_CONTEXT)),
            KeyBinding::new("home", SelectFirst, Some(KEY_CONTEXT)),
            KeyBinding::new("end", SelectLast, Some(KEY_CONTEXT)),
            KeyBinding::new("pageup", SelectPageUp, Some(KEY_CONTEXT)),
            KeyBinding::new("pagedown", SelectPageDown, Some(KEY_CONTEXT)),
            KeyBinding::new("shift-left", ExtendLeft, Some(KEY_CONTEXT)),
            KeyBinding::new("shift-right", ExtendRight, Some(KEY_CONTEXT)),
            KeyBinding::new("shift-up", ExtendUp, Some(KEY_CONTEXT)),
            KeyBinding::new("shift-down", ExtendDown, Some(KEY_CONTEXT)),
            KeyBinding::new("shift-home", ExtendFirst, Some(KEY_CONTEXT)),
            KeyBinding::new("shift-end", ExtendLast, Some(KEY_CONTEXT)),
            KeyBinding::new("p", FlagPick, Some(KEY_CONTEXT)),
            KeyBinding::new("x", FlagReject, Some(KEY_CONTEXT)),
            KeyBinding::new("u", FlagUnflag, Some(KEY_CONTEXT)),
            KeyBinding::new("0", Rating0, Some(KEY_CONTEXT)),
            KeyBinding::new("1", Rating1, Some(KEY_CONTEXT)),
            KeyBinding::new("2", Rating2, Some(KEY_CONTEXT)),
            KeyBinding::new("3", Rating3, Some(KEY_CONTEXT)),
            KeyBinding::new("4", Rating4, Some(KEY_CONTEXT)),
            KeyBinding::new("5", Rating5, Some(KEY_CONTEXT)),
            KeyBinding::new("6", LabelRed, Some(KEY_CONTEXT)),
            KeyBinding::new("7", LabelYellow, Some(KEY_CONTEXT)),
            KeyBinding::new("8", LabelGreen, Some(KEY_CONTEXT)),
            KeyBinding::new("9", LabelBlue, Some(KEY_CONTEXT)),
            KeyBinding::new("g", GoLibrary, Some(KEY_CONTEXT)),
            KeyBinding::new("\\", ToggleBeforeAfter, Some(KEY_CONTEXT)),
            KeyBinding::new("l", ToggleLoupe, Some(KEY_CONTEXT)),
            KeyBinding::new("d", GoDevelop, Some(KEY_CONTEXT)),
            KeyBinding::new("e", GoExport, Some(KEY_CONTEXT)),
            KeyBinding::new("escape", GoLibrary, Some(KEY_CONTEXT)),
            KeyBinding::new("f", CycleFilter, Some(KEY_CONTEXT)),
            KeyBinding::new("z", ToggleZoom, Some(KEY_CONTEXT)),
            KeyBinding::new("i", ToggleInfo, Some(KEY_CONTEXT)),
            KeyBinding::new("a", ToggleFocusPoint, Some(KEY_CONTEXT)),
            KeyBinding::new("b", CycleBackground, Some(KEY_CONTEXT)),
            KeyBinding::new("j", CycleGridStyle, Some(KEY_CONTEXT)),
            KeyBinding::new("q", ToolSpotRemoval, Some(KEY_CONTEXT)),
            KeyBinding::new("m", ToolLinearGradient, Some(KEY_CONTEXT)),
            KeyBinding::new("shift-m", ToolRadialGradient, Some(KEY_CONTEXT)),
            KeyBinding::new("w", ToolWhiteBalance, Some(KEY_CONTEXT)),
            KeyBinding::new("r", ToolCrop, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-u", AutoTone, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-shift-s", SyncSettings, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-'", CreateVirtualCopy, Some(KEY_CONTEXT)),
            KeyBinding::new("shift-f", ToggleCullView, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-k", ToggleCommandPalette, Some(KEY_CONTEXT)),
            // "?" arrives as shift-/ on most layouts; bind every way it can.
            KeyBinding::new("shift-/", ToggleShortcuts, Some(KEY_CONTEXT)),
            KeyBinding::new("?", ToggleShortcuts, Some(KEY_CONTEXT)),
            KeyBinding::new("shift-q", ToolRemove, Some(KEY_CONTEXT)),
            // "+" is shift-= on most layouts; bind every way it can arrive.
            KeyBinding::new("ctrl-=", GridLarger, Some(KEY_CONTEXT)),
            KeyBinding::new("ctrl-+", GridLarger, Some(KEY_CONTEXT)),
            KeyBinding::new("ctrl-shift-=", GridLarger, Some(KEY_CONTEXT)),
            KeyBinding::new("ctrl--", GridSmaller, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-f", FocusSearch, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-z", Undo, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-shift-z", Redo, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-a", SelectAll, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-d", actions::ZineDuplicate, Some(KEY_CONTEXT)),
            KeyBinding::new("c", ViewCompare, Some(KEY_CONTEXT)),
            KeyBinding::new("n", ViewSurvey, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-,", OpenSettings, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-shift-l", CycleLayout, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-g", StackSelected, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-shift-g", AutoStack, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-shift-u", Unstack, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-shift-k", ToggleStack, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-shift-d", FindDuplicates, Some(KEY_CONTEXT)),
            KeyBinding::new("backspace", DeleteFromCatalog, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-backspace", DeleteFromDisk, Some(KEY_CONTEXT)),
            KeyBinding::new("f2", RenamePhoto, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-[", RotateLeft, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-]", RotateRight, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-shift-o", RevealInFinder, Some(KEY_CONTEXT)),
            KeyBinding::new("secondary-shift-r", SyncFolders, Some(KEY_CONTEXT)),
            KeyBinding::new("escape", CloseSettings, Some("SettingsModal")),
    ]
}

/// A binding the user has given a different key to (see the shortcut
/// sheet), its action and context kept but its keystroke swapped in.
/// `None` if the keystroke doesn't parse (left as the default then).
fn rebind(binding: &KeyBinding, keystroke: &str) -> Option<KeyBinding> {
    KeyBinding::load(
        keystroke,
        binding.action().boxed_clone(),
        binding.predicate(),
        false,
        None,
        &gpui::DummyKeyboardMapper,
    )
    .ok()
}

/// Rebuilds the whole keymap from the defaults, with the user's own
/// changes layered on by action name. Safe to call again any time a
/// shortcut changes (see `commands.rs`'s recorder): it replaces the
/// keymap outright rather than adding to it, so an old key never lingers
/// bound to an action it's been moved away from.
pub(crate) fn apply_key_bindings(cx: &mut App) {
    let overrides = rustyedit_io::load_shortcut_overrides();
    let defaults = default_key_bindings();
    // Commands that ship without a key can be given one from the shortcut
    // sheet; they join the keymap in the app's own key context.
    let template = defaults
        .iter()
        .find(|b| b.predicate().is_some())
        .cloned();
    let added: Vec<KeyBinding> = match template {
        Some(template) => commands::commands()
            .iter()
            .filter_map(|command| {
                let action = (command.action)();
                let keystroke = overrides.get(action.name())?;
                let has_default = defaults
                    .iter()
                    .any(|b| b.action().name() == action.name());
                if has_default {
                    return None;
                }
                KeyBinding::load(
                    keystroke,
                    action,
                    template.predicate(),
                    false,
                    None,
                    &gpui::DummyKeyboardMapper,
                )
                .ok()
            })
            .collect(),
        None => Vec::new(),
    };
    let bindings: Vec<KeyBinding> = defaults
        .into_iter()
        .map(|binding| {
            match overrides.get(binding.action().name()) {
                Some(keystroke) => rebind(&binding, keystroke).unwrap_or(binding),
                None => binding,
            }
        })
        .chain(added)
        .collect();
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
}

fn main() {
    // For the date filters ("Today", "Last 7 days").
    rustyedit_core::set_utc_offset(rustyedit_io::local_utc_offset());
    rustyedit_processing::auto_masks::set_cache_dir(rustyedit_io::mask_cache_dir());
    Application::new().run(|cx: &mut App| {
        app_icon::install();
        apply_key_bindings(cx);

        cx.on_action(|_: &Quit, cx| quit_prompt::request_quit(cx));
        cx.on_action(|_: &rustyedit_ui::CloseWindow, cx| quit_prompt::request_quit(cx));

        cx.set_menus(vec![
            Menu {
                name: "RustyEdit".into(),
                items: vec![
                    MenuItem::action("Settings…", OpenSettings),
                    MenuItem::action("Next Layout", CycleLayout),
                    MenuItem::separator(),
                    MenuItem::action("Quit RustyEdit", Quit),
                ],
            },
            Menu {
                name: "Photo".into(),
                items: vec![
                    MenuItem::action("Reveal in Finder", RevealInFinder),
                    MenuItem::action("Rename Photo…", RenamePhoto),
                    MenuItem::action("Rotate Left", RotateLeft),
                    MenuItem::action("Rotate Right", RotateRight),
                    MenuItem::separator(),
                    MenuItem::action("Create Virtual Copy", CreateVirtualCopy),
                    MenuItem::action("Merge to HDR…", MergeToHdr),
                    MenuItem::action("Focus Stack…", MergeFocusStack),
                    MenuItem::action("Merge to Panorama…", MergePanorama),
                    MenuItem::action("Sync Settings…", SyncSettings),
                    MenuItem::action("Auto Tone", AutoTone),
                    MenuItem::action("Match Look to a Photo…", MatchLook),
                    MenuItem::action("New Preset from a Photo…", PresetFromPhoto),
                    MenuItem::separator(),
                    MenuItem::action("Remove from Catalog", DeleteFromCatalog),
                    MenuItem::action("Move to Trash…", DeleteFromDisk),
                    MenuItem::separator(),
                    MenuItem::action("Stack Selected Photos", StackSelected),
                    MenuItem::action("Auto-stack by Capture Time", AutoStack),
                    MenuItem::action("Unstack", Unstack),
                    MenuItem::action("Collapse/Expand Stack", ToggleStack),
                    MenuItem::action("Find Duplicates…", FindDuplicates),
                    MenuItem::separator(),
                    MenuItem::action("Full-Screen Cull", ToggleCullView),
                    MenuItem::action("Pick Best of Each Burst", PickBestOfBursts),
                    MenuItem::action("Reject Soft Photos", RejectSoftPhotos),
                    MenuItem::action("Reject Bad Exposures", RejectBadExposures),
                ],
            },
            Menu {
                name: "Catalog".into(),
                items: vec![
                    MenuItem::action("Synchronize Folders", SyncFolders),
                    MenuItem::action("Restore Removed Photos", RestoreRemoved),
                    MenuItem::separator(),
                    MenuItem::action("Back Up Catalog…", BackupCatalog),
                    MenuItem::action("Restore Catalog from Backup…", RestoreCatalog),
                    MenuItem::action("Restore from Automatic Backup…", RestoreAutoBackup),
                    MenuItem::action("Optimize Catalog", OptimizeCatalog),
                    MenuItem::action("Clear Thumbnail & Preview Cache", ClearCache),
                ],
            },
            Menu {
                name: "Help".into(),
                items: vec![
                    MenuItem::action("Command Palette…", ToggleCommandPalette),
                    MenuItem::action("Keyboard Shortcuts", ToggleShortcuts),
                ],
            },
        ]);

        // 20% bigger than the old 1440 x 900, but never larger than the
        // screen it opens on.
        let (mut width, mut height) = (1728.0f32, 1080.0f32);
        if let Some(display) = cx.primary_display() {
            let screen = display.bounds().size;
            width = width.min(f32::from(screen.width));
            height = height.min(f32::from(screen.height));
        }
        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);

        cx.open_window(
            WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: None,
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(12.0), px(12.0))),
                }),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // Linux desktops match this (Wayland's app id, X11's
                // WM_CLASS) to `rustyedit.desktop` for the window's icon.
                app_id: Some("rustyedit".into()),
                ..Default::default()
            },
            |window, cx| {
                window.on_window_should_close(cx, quit_prompt::should_close);
                let workspace = cx.new(Workspace::new);
                window.focus(&workspace.read(cx).focus_handle.clone());
                workspace.update(cx, |this, cx| this.refresh_catalog_counts(cx));
                workspace
            },
        )
        .unwrap();

        cx.activate(true);

        // Keep the thumbnail and preview cache within its size limit, giving
        // up the least recently used previews first. Off the UI thread and
        // at low priority: it walks every cached file.
        crate::settings_view::prune_cache_in_background(
            rustyedit_io::load_settings().library.cache_limit_gb,
        );
    });
}

#[cfg(test)]
mod keymap_tests {
    use super::*;
    use std::collections::HashMap;

    /// Two actions on one key in one context would make one of them
    /// unreachable, so the defaults must never share a keystroke.
    #[test]
    fn no_default_shortcut_is_bound_twice() {
        let mut seen: HashMap<String, String> = HashMap::new();
        for binding in default_key_bindings() {
            let key = format!("{:?}|{:?}", binding.keystrokes(), binding.predicate());
            let action = binding.action().name().to_string();
            if let Some(other) = seen.insert(key.clone(), action.clone()) {
                assert_eq!(other, action, "{key} is bound to {other} and {action}");
            }
        }
    }

    /// Every command can be run from its row in the sheet, so the sheet
    /// shows each one once.
    #[test]
    fn every_command_has_a_distinct_action() {
        let mut names = std::collections::HashSet::new();
        for command in commands::commands() {
            let name = (command.action)().name();
            assert!(names.insert(name), "{name} is listed twice");
        }
    }
}
