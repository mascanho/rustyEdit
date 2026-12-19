use rustyedit_ui::sp;
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui::{
    div, prelude::*, App, ClickEvent, Context, FocusHandle, Focusable, ScrollHandle, SharedString,
    Subscription, UniformListScrollHandle, Window,
};
use rustyedit_processing::DevelopSource;
use rustyedit_core::{
    settings::StartupView, Catalog, ColorLabel, ExportOptions, Flag, Histogram, RailTool, Settings,
};
use rustyedit_io::ThumbnailCache;
use rustyedit_ui::Theme;

use crate::actions::{
    CycleFilter, CycleLayout, FlagPick, FlagReject, FlagUnflag, GoDevelop, GoExport, GoLibrary,
    ImportFolder, LabelBlue, LabelGreen, LabelRed, LabelYellow, NextImage, OpenSettings, PrevImage,
    Rating0, Rating1, Rating2, Rating3, Rating4, Rating5, ToggleZoom,
};
use crate::develop::{DevelopUi, LivePreview};
use crate::file_tree::FileTree;
use crate::histogram_panel::HistogramUi;
use crate::selection::CullOp;

/// The window's root element, for styling things while files are dragged
/// over it.
const ROOT_GROUP: &str = "workspace-root";

/// "Drop to import", shown over the whole window only while files are
/// dragged over it. It has no hit area, so it never takes clicks.
fn drop_overlay(theme: &Theme) -> impl IntoElement {
    let theme = *theme;
    div()
        .absolute()
        .inset_0()
        .invisible()
        .group_drag_over::<gpui::ExternalPaths>(ROOT_GROUP, |style| style.visible())
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::black().opacity(0.45))
        .border_2()
        .border_color(theme.accent)
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .px_6()
                .py_4()
                .rounded_lg()
                .bg(theme.surface_elevated)
                .border_1()
                .border_color(theme.accent)
                .shadow_lg()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child("Drop to import"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child("Folders are added to this catalog; photos bring their folder"),
                ),
        )
}

/// How long after the last edit the catalog is written to disk.
const CATALOG_SAVE_DEBOUNCE: Duration = Duration::from_millis(750);

/// How often a real catalog save also refreshes the active catalog's
/// automatic backup (see `rustyedit_io::write_auto_backup`). These stand
/// in for going back further than Undo reaches, or after a crash, so they
/// don't need to be frequent; piggybacking on real saves means none is
/// written while nothing has changed.
const AUTO_BACKUP_INTERVAL: Duration = Duration::from_secs(30 * 60);

/// Which top-level module the workspace is showing, mirroring Lightroom's
/// Library (cull/organize) and Develop (edit) modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Library,
    Develop,
    /// Zines made from photos picked with right-click ▸ Add to zine.
    Zines,
    Export,
}

/// Which text field a typed draft belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTarget {
    Album,
    SmartCollection,
    NewCatalog,
    /// Renaming a catalog from the switcher menu.
    RenameCatalog,
    /// Live: every keystroke updates the library's text search.
    Search,
    Title,
    Caption,
    Creator,
    Copyright,
    Keyword,
    /// Renaming the original file of the selected photo.
    Rename,
    /// Naming a new Develop preset from the current look.
    PresetName,
    /// Renaming a saved preset.
    PresetRename,
    /// Fujifilm recipe modal text fields.
    RecipeName,
    RecipeIso,
    RecipeExposure,
    /// Naming a new snapshot of the selected photo.
    SnapshotName,
    /// A text setting in the Settings window (see `settings_text_item`).
    SettingText,
    /// Naming a new export preset.
    ExportPresetName,
    /// The zine's title and author.
    ZineTitle,
    ZineAuthor,
    /// The words of a text box on a zine page.
    ZineText,
    /// The name a zine's design is saved under.
    ZineDesignName,
    /// The story of a zine, to split across its pages.
    ZineStory,
    /// The command palette's search.
    CommandPalette,
}

/// What the Library module's center area shows: the selected photo large
/// (Lightroom's "Loupe") or the full thumbnail grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryView {
    Loupe,
    Grid,
    /// Two photos side by side.
    Compare,
    /// Several photos at once.
    Survey,
}

/// Root view of the application: owns the catalog, the current mode, and
/// all of the background-job bookkeeping for thumbnails and live develop
/// previews. Rendering itself is split across `workspace.rs` (chrome),
/// `library.rs` (culling grid) and `develop.rs` (editor) via separate
/// `impl Workspace` blocks.
pub struct Workspace {
    pub(crate) focus_handle: FocusHandle,
    pub(crate) theme: Theme,
    pub(crate) mode: Mode,
    pub(crate) catalog: Catalog,
    pub(crate) thumbnail_cache: Option<Arc<ThumbnailCache>>,
    pub(crate) status_message: Option<SharedString>,
    /// Message to show once the next catalog scan finishes (e.g. "Restored…").
    pub(crate) post_scan_message: Option<SharedString>,
    pub(crate) is_importing: bool,
    /// Whether an HDR merge is rendering in the background.
    pub(crate) hdr_merge_running: bool,
    // Multi-selection, undo, compare and loupe zoom (see their modules).
    pub(crate) bottom_menu: Option<crate::size_menu::BottomMenu>,
    // Right-click menu, and the state its entries use (see `context_menu.rs`).
    pub(crate) context_menu: Option<crate::context_menu::ContextMenu>,
    /// The photo whose ⓘ popup is open, and where it was clicked.
    pub(crate) card_info: Option<(usize, gpui::Point<gpui::Pixels>)>,
    pub(crate) edit_clipboard: Option<rustyedit_core::DevelopSettings>,
    /// The photo shown now and the one before it (asset ids), for
    /// "Previous" in Develop.
    pub(crate) current_photo: Option<u64>,
    pub(crate) previous_photo: Option<u64>,
    pub(crate) pending_album_photos: Vec<PathBuf>,
    /// Distinct cameras, lenses, years… for the Filters panel.
    pub(crate) facets: crate::filters_panel::Facets,
    /// Unspent Ctrl+wheel travel (see `wheel_zoom.rs`).
    pub(crate) wheel_accum: f32,
    pub(crate) selection: HashSet<usize>,
    pub(crate) selection_anchor: Option<usize>,
    pub(crate) undo_stack: Vec<crate::undo::UndoEntry>,
    pub(crate) redo_stack: Vec<crate::undo::UndoEntry>,
    pub(crate) compare_pair: (usize, usize),
    pub(crate) compare_active_left: bool,
    pub(crate) loupe_zoom: Option<f32>,
    pub(crate) loupe_scroll: ScrollHandle,
    pub(crate) loupe_center_pending: Cell<bool>,
    /// The zoomed loupe photo's size in logical pixels, from the last render
    /// (for the sharp detail view of an edited photo).
    pub(crate) loupe_zoomed_size: Cell<(f32, f32)>,
    pub(crate) loupe_drag: Option<(gpui::Point<gpui::Pixels>, gpui::Point<gpui::Pixels>)>,
    /// The loupe's photo area, recorded every frame (for its fit scale).
    pub(crate) loupe_bounds: Rc<Cell<gpui::Bounds<gpui::Pixels>>>,
    /// The display's pixel ratio, recorded every frame.
    pub(crate) pixel_ratio: Cell<f32>,
    pub(crate) loupe_full_paths: HashMap<u64, PathBuf>,
    pub(crate) loupe_full_loading: HashSet<u64>,
    // Albums and smart collections (see `albums.rs`).
    pub(crate) active_album: Option<u64>,
    pub(crate) active_smart: Option<u64>,
    /// Duplicate/similar groups, computed on demand (see `duplicates.rs`).
    pub(crate) duplicate_groups: Option<Vec<rustyedit_core::DuplicateGroup>>,
    pub(crate) duplicates_loading: bool,
    // The active catalog and the others available (see `catalogs.rs`).
    pub(crate) catalog_def: rustyedit_core::CatalogDef,
    pub(crate) catalog_list: Vec<rustyedit_core::CatalogDef>,
    /// Photo counts of the catalogs that aren't open, by catalog id, shown
    /// in the switcher (the open one is counted live).
    pub(crate) catalog_counts: HashMap<String, usize>,
    pub(crate) catalog_menu_open: bool,
    /// The catalog (by id) being renamed in the switcher menu.
    pub(crate) catalog_renaming: Option<String>,
    /// Catalogs whose folder list in the left column is flipped from its
    /// default (open for the active catalog, closed for the others).
    pub(crate) catalog_tree_toggled: std::collections::HashSet<String>,
    /// The text field currently being typed into, if any.
    pub(crate) text_draft: Option<(TextTarget, String)>,
    /// The command palette, when open: which match is selected.
    pub(crate) palette: Option<usize>,
    /// Whether the keyboard shortcut sheet is showing.
    pub(crate) shortcut_sheet: bool,
    /// The user's own shortcuts, by action name (see `main.rs`'s
    /// `apply_key_bindings`, which this mirrors so the sheet can show and
    /// edit them without re-reading the file each render).
    pub(crate) shortcut_overrides: std::collections::HashMap<String, String>,
    /// Waiting for the next keystroke to become this action's shortcut
    /// (see `commands.rs`'s recorder): the action's name and its label,
    /// for showing "Press a key for Undo…" while it waits.
    pub(crate) recording_shortcut: Option<(String, &'static str)>,
    /// Asset index the rename draft applies to (the selection may move while
    /// the filename is being typed).
    pub(crate) rename_target: Option<usize>,
    /// Set while a rescan should report added/removed/missing counts.
    pub(crate) pending_sync_report: bool,
    /// The dock or filmstrip edge currently being dragged (see `resize.rs`).
    pub(crate) resizing: Option<crate::resize::ResizeTarget>,
    /// Pointer y and starting size when a relative drag began.
    pub(crate) resize_anchor: (f32, f32),
    // Loupe info overlay (see `info_overlay.rs`).
    pub(crate) info_visible: bool,
    /// The dropdown that's open, by name (see `dropdown.rs`).
    pub(crate) open_dropdown: Option<&'static str>,
    /// Each photo's recorded focus point (`None`: the file has none).
    pub(crate) focus_cache: HashMap<PathBuf, Option<(f32, f32)>>,
    pub(crate) focus_loading: HashSet<PathBuf>,
    /// Titles of the info groups the user has collapsed.
    pub(crate) info_collapsed: HashSet<&'static str>,
    pub(crate) metadata_cache: HashMap<u64, Arc<rustyedit_io::Metadata>>,
    pub(crate) metadata_loading: HashSet<u64>,
    // Export module state (see `export.rs`).
    pub(crate) export_options: ExportOptions,
    pub(crate) ba: crate::before_after::BaState,
    pub(crate) export_run: Option<crate::export::ExportRun>,
    /// Exports asked for while one was running, started one after another
    /// as each finishes: the photos (numbered) and where they go.
    pub(crate) export_queue: std::collections::VecDeque<crate::export::QueuedExport>,
    /// Photos (by id) the user took out of the export queue.
    pub(crate) export_excluded: HashSet<u64>,
    /// Photos (by id) added to the export queue by clicking them in the
    /// filmstrip, in the order they were added; they're exported on top of
    /// whatever the scope picks.
    pub(crate) export_added: Vec<u64>,
    /// The photos picked for a zine, and how it is made.
    pub(crate) zine: rustyedit_core::Zine,
    /// Every zine (the one being worked on is `zine`), and saved designs.
    pub(crate) zine_library: rustyedit_core::ZineLibrary,
    pub(crate) zine_designs: rustyedit_core::ZineDesigns,
    pub(crate) zine_run: Option<crate::zines::ZineRun>,
    pub(crate) zine_message: Option<SharedString>,
    pub(crate) zine_panel_scroll: ScrollHandle,
    /// The Zines workbench's selection, drags, undo history and views.
    pub(crate) zine_ui: crate::zine_edit::ZineUi,
    /// Smallest width of an export tile; the size slider in the queue bar.
    pub(crate) export_tile_size: f32,
    pub(crate) export_message: Option<SharedString>,
    /// Active tool on each side's icon rail (see `rail.rs`).
    pub(crate) left_rail_tool: Option<RailTool>,
    pub(crate) right_rail_tool: Option<RailTool>,
    /// Thumbnail progress of the running import: (done counter, total).
    pub(crate) import_progress: Option<(Arc<std::sync::atomic::AtomicUsize>, usize)>,
    /// Stops the thumbnails of a catalog that was opened over (see
    /// `open_catalog`), and which opening is the current one.
    pub(crate) import_cancel: Arc<std::sync::atomic::AtomicBool>,
    pub(crate) import_epoch: u64,
    pub(crate) grid_scroll: UniformListScrollHandle,
    // Scroll positions of the side panels and Settings content, which
    // also drive their scrollbars.
    pub(crate) left_dock_scroll: ScrollHandle,
    pub(crate) right_dock_scroll: ScrollHandle,
    pub(crate) develop_panel_scroll: ScrollHandle,
    pub(crate) export_panel_scroll: ScrollHandle,
    pub(crate) settings_scroll: ScrollHandle,
    /// Filmstrip scroll position in content pixels (see `filmstrip.rs`).
    pub(crate) filmstrip_scroll_x: f64,
    pub(crate) filmstrip_viewport: Rc<Cell<f32>>,
    pub(crate) grid_columns_cache: Rc<Cell<usize>>,
    pub(crate) library_view: LibraryView,
    pub(crate) left_panel_collapsed: bool,
    pub(crate) right_panel_collapsed: bool,
    pub(crate) filmstrip_collapsed: bool,
    /// The header's black-and-white / colour choice; `None` follows the
    /// filmstrip style.
    pub(crate) filmstrip_mono: Option<bool>,
    pub(crate) file_tree: FileTree,
    /// Keys of side-panel disclosure sections the user has collapsed.
    pub(crate) collapsed_sections: HashSet<&'static str>,

    // Catalog persistence: edits mark the catalog dirty and a debounced
    // background task writes it out (see `mark_catalog_dirty`).
    pub(crate) catalog_dirty: bool,
    pub(crate) catalog_save_scheduled: bool,
    pub(crate) catalog_save_in_flight: bool,
    /// When the active catalog's automatic backup (see `rustyedit_io`'s
    /// `write_auto_backup`) was last refreshed, so it's done again only
    /// every so often, piggybacking on real catalog saves rather than its
    /// own timer.
    pub(crate) last_auto_backup_at: Option<std::time::Instant>,
    _quit_subscription: Subscription,
    /// Sends keystrokes to the Develop sliders (typed values, arrow-key
    /// nudges) before any shortcut sees them.
    _slider_keys: Subscription,

    // Preferences and the Settings window (see `settings_view.rs`).
    pub(crate) settings: Settings,
    pub(crate) settings_open: bool,
    pub(crate) settings_page: usize,
    pub(crate) settings_focus: FocusHandle,

    // Histogram panel (see `histogram.rs`): per-photo histograms of the
    // original keyed by asset id, plus the live one for the edited preview.
    pub(crate) histogram_cache: HashMap<u64, Arc<Histogram>>,
    pub(crate) histogram_loading: Option<u64>,

    // Loupe-size previews generated for RAW files, keyed by asset id.
    pub(crate) loupe_paths: HashMap<u64, PathBuf>,
    pub(crate) loupe_loading: HashSet<u64>,
    pub(crate) develop_histogram: Option<(u64, Arc<Histogram>)>,

    // Develop-mode live preview pipeline state.
    /// The selected photo as the live preview renders it (preview-sized)
    /// and in full, for the zoomed-in detail view and exports.
    pub(crate) source_image: Option<DevelopSource>,
    pub(crate) full_source: Option<DevelopSource>,
    pub(crate) source_image_for: Option<u64>,
    /// The file the decoded source came from. Virtual copies share their
    /// original's file, so switching between them reuses it.
    pub(crate) source_image_path: Option<PathBuf>,
    pub(crate) live_preview: LivePreview,
    pub(crate) develop_ui: DevelopUi,
    pub(crate) histogram_ui: HistogramUi,
    pub(crate) preview_epoch: u64,

    /// The Sync Settings dialog, while open (see `sync_settings.rs`), and
    /// the sections last chosen in it.
    pub(crate) sync_dialog: Option<crate::sync_settings::SyncDialog>,
    /// The import dialog's choices, while it's open (see `import_filter.rs`).
    pub(crate) import_dialog: Option<crate::import_filter::ImportDialog>,
    pub(crate) sync_choice: Vec<rustyedit_core::DevelopSection>,

    /// Grid thumbnails rendered with each photo's edits (see
    /// `edited_thumbs.rs`).
    pub(crate) edited_thumbs: crate::edited_thumbs::EditedThumbs,
    /// The scan under way is an import: select the first new photo and
    /// report how many were added.
    pub(crate) import_append: bool,

    /// Smart culling (see `cull.rs`): the cached analysis with the
    /// fingerprint it was made from, the full-screen cull view, and whether
    /// entering it made the window full screen (so leaving undoes that).
    pub(crate) cull_cache: std::cell::RefCell<Option<(u64, Rc<rustyedit_core::CullInfo>)>>,
    /// When the cull cache was last checked against the photos, with the
    /// photo count and settings it was checked at (see `cull_info`).
    /// Measuring photos' exposure in the background: whether a scan runs,
    /// when the last started, and photos that couldn't be read.
    /// Survey view: the zoom every tile shares (1 fits), the point they are
    /// centred on (fractions), a pan in progress, and the tile size.
    pub(crate) survey_zoom: f32,
    pub(crate) survey_centre: (f32, f32),
    pub(crate) survey_pan: Option<(gpui::Point<gpui::Pixels>, (f32, f32))>,
    pub(crate) survey_tile_size: std::rc::Rc<std::cell::Cell<(f32, f32)>>,
    pub(crate) exposure_scan_busy: bool,
    pub(crate) exposure_scan_at: Option<std::time::Instant>,
    /// Photos still to have their exposure measured, at the last batch.
    pub(crate) exposure_left: usize,
    /// Sharpness measuring: (done counter, total), while it runs.
    pub(crate) sharpness_progress: Option<(Arc<std::sync::atomic::AtomicUsize>, usize)>,
    /// The background-activity list is open (see `activity.rs`).
    pub(crate) activity_open: bool,
    /// Repaints while background work runs, so progress moves.
    pub(crate) activity_ticker: Option<gpui::Task<()>>,
    pub(crate) exposure_failed: HashSet<u64>,
    pub(crate) cull_checked: std::cell::Cell<Option<(std::time::Instant, usize, bool, bool)>>,
    pub(crate) cull_view: bool,
    pub(crate) cull_made_fullscreen: bool,

    /// XMP sidecars (see `rustyedit_io::xmp`): what each photo's sidecar
    /// was last found or made to be, so saves only rewrite changed ones,
    /// and whether skipped foreign sidecars were already reported.
    pub(crate) xmp_known: Arc<std::sync::Mutex<HashMap<PathBuf, u64>>>,
    pub(crate) xmp_foreign_reported: bool,
    /// The Settings text field being edited (its item's address).
    pub(crate) settings_text_item: Option<usize>,

    /// Settings the live preview shows instead of the selected photo's own,
    /// while a preset or a History step is hovered (see
    /// `develop/presets.rs`, `develop/history.rs`), and which one.
    pub(crate) preview_override: Option<rustyedit_core::DevelopSettings>,
    pub(crate) preset_hover: Option<String>,
    /// The History entry being hovered: its index, or `usize::MAX` for
    /// "Original".
    pub(crate) history_hover: Option<usize>,

    /// Pop-up notifications (see `toasts.rs`).
    pub(crate) toasts: crate::toasts::Toasts,
}

impl Workspace {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = rustyedit_io::load_settings();
        // Whether last session's marker is still there, meaning it never
        // reached a clean shutdown; `end_session` (in the quit handler
        // below) is what normally clears it. Checked before this session
        // writes its own marker over it.
        let had_unclean_exit = rustyedit_io::had_unclean_exit();
        rustyedit_io::begin_session();
        let zine_library = rustyedit_io::zine::load_library();
        let develop_ui = DevelopUi::new(&settings);
        let (catalog_def, catalog_list) = Self::init_catalogs();
        // A crash (or a force quit, or power loss) only risks the few
        // hundred milliseconds of edits not yet written by the debounced
        // save below; the message just points at the automatic backups
        // (see `flush_catalog`) in case an earlier point is ever wanted.
        let crash_notice = had_unclean_exit.then(|| {
            match rustyedit_io::latest_auto_backup(&catalog_def.id) {
                Some(backup) => format!(
                    "RustyEdit didn't close properly last time. An automatic backup from {} is \
                     available from Catalog \u{25B8} Restore from Automatic Backup\u{2026} if \
                     you need it.",
                    rustyedit_io::relative_time(backup.created_at)
                ),
                None => "RustyEdit didn't close properly last time, but your catalog is up to \
                     date."
                    .to_string(),
            }
        });
        // Flush any not-yet-written edits synchronously on quit, since the
        // debounced background save may not have fired yet (or may be cut
        // off mid-write when the process exits).
        let quit_subscription = cx.on_app_quit(|this: &mut Self, _cx| {
            let unsaved = this.catalog_dirty || this.catalog_save_in_flight;
            if unsaved && this.catalog.folder.is_some() {
                let _ = rustyedit_io::save_catalog(&this.catalog);
                if this.settings.sidecars.write {
                    if let Ok(mut known) = this.xmp_known.lock() {
                        rustyedit_io::xmp::sync_sidecars(
                            &this.catalog.assets,
                            this.settings.sidecars.include_edits,
                            &mut known,
                        );
                    }
                }
            }
            // A clean shutdown: the next launch won't offer recovery.
            rustyedit_io::end_session();
            async {}
        });
        // Bring the GPU device up in the background so the first Develop
        // slider drag doesn't pay for adapter discovery and shader compile.
        cx.background_executor()
            .spawn(async { rustyedit_processing::gpu_adapter_name() })
            .detach();
        crate::display_profile::refresh();
        // Parse any installed Lensfun database now, off the UI thread, so the
        // Lens Corrections section opens instantly.
        {
            let folder = settings.develop.lens_db_folder.clone();
            cx.background_executor()
                .spawn(async move { rustyedit_io::lens_database_size(folder.as_deref()) })
                .detach();
        }
        let workspace = cx.weak_entity();
        let slider_keys = cx.intercept_keystrokes(move |event, window, cx| {
            // Arrows move a slider only in Develop, and not while a text
            // field is being typed into.
            let arrows = workspace.upgrade().is_some_and(|ws| {
                let ws = ws.read(cx);
                ws.mode == Mode::Develop && ws.text_draft.is_none()
            });
            if rustyedit_ui::slider_keystroke(&event.keystroke, arrows, window, cx) {
                cx.stop_propagation();
            }
        });
        let mut this = Self {
            focus_handle: cx.focus_handle(),
            theme: Theme::from_appearance(&settings.appearance),
            mode: Mode::Library,
            catalog: Catalog::default(),
            thumbnail_cache: None,
            status_message: Some("Import a folder to get started.".into()),
            post_scan_message: crash_notice.map(Into::into),
            is_importing: false,
            hdr_merge_running: false,
            bottom_menu: None,
            context_menu: None,
            card_info: None,
            edit_clipboard: None,
            current_photo: None,
            previous_photo: None,
            pending_album_photos: Vec::new(),
            facets: Default::default(),
            wheel_accum: 0.0,
            selection: HashSet::new(),
            selection_anchor: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            compare_pair: (0, 0),
            compare_active_left: true,
            loupe_zoom: None,
            loupe_scroll: ScrollHandle::new(),
            loupe_zoomed_size: Cell::new((0.0, 0.0)),
            loupe_center_pending: Cell::new(false),
            loupe_drag: None,
            loupe_bounds: Rc::new(Cell::new(gpui::Bounds::default())),
            pixel_ratio: Cell::new(1.0),
            loupe_full_paths: HashMap::new(),
            loupe_full_loading: HashSet::new(),
            active_album: None,
            active_smart: None,
            duplicate_groups: None,
            duplicates_loading: false,
            catalog_def,
            catalog_list,
            catalog_counts: HashMap::new(),
            catalog_menu_open: false,
            catalog_renaming: None,
            catalog_tree_toggled: Default::default(),
            text_draft: None,
            palette: None,
            shortcut_sheet: false,
            shortcut_overrides: rustyedit_io::load_shortcut_overrides(),
            recording_shortcut: None,
            rename_target: None,
            pending_sync_report: false,
            resizing: None,
            resize_anchor: (0.0, 0.0),
            info_visible: false,
            open_dropdown: None,
            focus_cache: HashMap::new(),
            focus_loading: HashSet::new(),
            info_collapsed: HashSet::new(),
            metadata_cache: HashMap::new(),
            metadata_loading: HashSet::new(),
            export_options: ExportOptions::default(),
            ba: Default::default(),
            export_run: None,
            export_queue: Default::default(),
            export_excluded: HashSet::new(),
            export_added: Vec::new(),
            zine: zine_library.zines[zine_library.active].clone(),
            zine_library,
            zine_designs: rustyedit_io::zine::load_designs(),
            zine_run: None,
            zine_message: None,
            zine_panel_scroll: ScrollHandle::new(),
            zine_ui: Default::default(),
            export_tile_size: crate::export::TILE_MIN,
            export_message: None,
            left_rail_tool: None,
            right_rail_tool: None,
            import_progress: None,
            import_cancel: Default::default(),
            import_epoch: 0,
            grid_scroll: UniformListScrollHandle::new(),
            left_dock_scroll: ScrollHandle::new(),
            right_dock_scroll: ScrollHandle::new(),
            develop_panel_scroll: ScrollHandle::new(),
            export_panel_scroll: ScrollHandle::new(),
            settings_scroll: ScrollHandle::new(),
            filmstrip_scroll_x: 0.0,
            filmstrip_viewport: Rc::new(Cell::new(0.0)),
            grid_columns_cache: Rc::new(Cell::new(1)),
            library_view: match settings.library.startup_view {
                StartupView::Loupe => LibraryView::Loupe,
                StartupView::Grid => LibraryView::Grid,
            },
            left_panel_collapsed: !settings.library.show_left_panel,
            right_panel_collapsed: !settings.library.show_right_panel,
            filmstrip_collapsed: !settings.filmstrip.show_on_startup,
            filmstrip_mono: None,
            file_tree: FileTree::new(),
            // A mask's colour grading starts folded: it's rarely wanted.
            collapsed_sections: HashSet::from(["masks-grading"]),
            catalog_dirty: false,
            catalog_save_scheduled: false,
            catalog_save_in_flight: false,
            last_auto_backup_at: None,
            _quit_subscription: quit_subscription,
            _slider_keys: slider_keys,
            settings,
            settings_open: false,
            settings_page: 0,
            settings_focus: cx.focus_handle(),
            histogram_cache: HashMap::new(),
            loupe_paths: HashMap::new(),
            loupe_loading: HashSet::new(),
            histogram_loading: None,
            develop_histogram: None,
            source_image: None,
            full_source: None,
            source_image_for: None,
            source_image_path: None,
            live_preview: LivePreview::default(),
            develop_ui,
            histogram_ui: HistogramUi::default(),
            preview_epoch: 0,
            sync_dialog: None,
            import_dialog: None,
            sync_choice: crate::sync_settings::default_choice(),
            edited_thumbs: Default::default(),
            import_append: false,
            cull_cache: Default::default(),
            cull_checked: Default::default(),
            survey_zoom: 1.0,
            survey_centre: (0.5, 0.5),
            survey_pan: None,
            survey_tile_size: Default::default(),
            exposure_scan_busy: false,
            exposure_scan_at: None,
            exposure_left: 0,
            sharpness_progress: None,
            activity_open: false,
            activity_ticker: None,
            exposure_failed: HashSet::new(),
            cull_view: false,
            cull_made_fullscreen: false,
            xmp_known: Default::default(),
            xmp_foreign_reported: false,
            settings_text_item: None,
            preview_override: None,
            preset_hover: None,
            history_hover: None,
            toasts: Default::default(),
        };
        this.toasts = crate::toasts::Toasts::starting_with(this.status_message.clone());
        // Pick up where the last session left off.
        if !this.catalog_def.folders.is_empty() {
            this.open_catalog(None, cx);
        }
        this
    }

    /// A side-panel section that expands/collapses on click. `key` must be
    /// unique per section; it doubles as the element id and the key the
    /// open/closed state is remembered under.
    pub(crate) fn disclosure(
        &self,
        key: &'static str,
        title: &'static str,
        children: Vec<gpui::AnyElement>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        rustyedit_ui::disclosure_section(
            key,
            &self.theme,
            title,
            !self.collapsed_sections.contains(key),
            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                if !this.collapsed_sections.remove(key) {
                    this.collapsed_sections.insert(key);
                }
                cx.notify();
            }),
            children,
        )
        .into_any_element()
    }

    /// Columns the grid laid out on its last render (it derives them from
    /// the card size and the space available), for keeping scroll in sync.
    pub(crate) fn grid_columns(&self) -> usize {
        self.grid_columns_cache.get().max(1)
    }

    /// Records that the catalog has unsaved edits and schedules a save.
    /// Bursts of edits (holding an arrow key while flagging, dragging a
    /// develop slider) coalesce into one write, and the write itself happens
    /// off the UI thread, so large catalogs never stall interaction.
    pub(crate) fn mark_catalog_dirty(&mut self, cx: &mut Context<Self>) {
        self.catalog_dirty = true;
        if self.catalog_save_scheduled {
            return;
        }
        self.catalog_save_scheduled = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(CATALOG_SAVE_DEBOUNCE).await;
            this.update(cx, |this, cx| this.flush_catalog(cx)).ok();
        })
        .detach();
    }

    /// Synchronously writes unsaved edits before the catalog is replaced
    /// (opening another folder), since the debounced save would otherwise
    /// write the *new* catalog and silently drop them. Callers must make
    /// sure no background save is in flight.
    pub(crate) fn save_outgoing_catalog(&mut self) {
        if self.catalog_dirty && self.catalog.folder.is_some() {
            if let Err(err) = rustyedit_io::save_catalog(&self.catalog) {
                self.status_message = Some(format!("Couldn't save catalog: {err}").into());
            }
        }
        self.catalog_dirty = false;
    }

    fn flush_catalog(&mut self, cx: &mut Context<Self>) {
        self.catalog_save_scheduled = false;
        // Only one write at a time, so an older snapshot can never land on
        // disk after a newer one; the in-flight save re-checks when done.
        if !self.catalog_dirty || self.catalog_save_in_flight || self.catalog.folder.is_none() {
            return;
        }
        self.catalog_dirty = false;
        self.catalog_save_in_flight = true;

        // An automatic backup, alongside this real save, every so often.
        let due_for_backup = self
            .last_auto_backup_at
            .is_none_or(|at| at.elapsed() >= AUTO_BACKUP_INTERVAL);
        let backup_def = due_for_backup.then(|| {
            self.last_auto_backup_at = Some(std::time::Instant::now());
            self.catalog_def.clone()
        });

        let snapshot = self.catalog.clone();
        // Sidecars are brought up to date in the same background job.
        let sidecars = self
            .settings
            .sidecars
            .write
            .then(|| (self.settings.sidecars.include_edits, self.xmp_known.clone()));
        let save = cx.background_executor().spawn(async move {
            let saved = rustyedit_io::save_catalog(&snapshot);
            let report = sidecars.and_then(|(include_edits, known)| {
                let mut known = known.lock().ok()?;
                Some(rustyedit_io::xmp::sync_sidecars(
                    &snapshot.assets,
                    include_edits,
                    &mut known,
                ))
            });
            if let Some(def) = &backup_def {
                let _ = rustyedit_io::write_auto_backup(def);
            }
            (saved, report)
        });

        cx.spawn(async move |this, cx| {
            let (result, report) = save.await;
            this.update(cx, |this, cx| {
                this.catalog_save_in_flight = false;
                if let Err(err) = result {
                    this.status_message = Some(format!("Couldn't save catalog: {err}").into());
                    cx.notify();
                }
                if let Some(report) = report {
                    if report.failed > 0 {
                        this.status_message = Some(
                            format!("Couldn't write {} XMP sidecar(s).", report.failed).into(),
                        );
                        cx.notify();
                    } else if report.foreign > 0 && !this.xmp_foreign_reported {
                        this.xmp_foreign_reported = true;
                        this.status_message = Some(
                            format!(
                                "Left {} sidecar(s) made by other apps untouched.",
                                report.foreign
                            )
                            .into(),
                        );
                        cx.notify();
                    }
                }
                if this.catalog_dirty {
                    this.mark_catalog_dirty(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    // --- Selection & mode ---------------------------------------------------

    pub fn next_image(&mut self, _: &NextImage, _window: &mut Window, cx: &mut Context<Self>) {
        self.clear_selection();
        if let Some(ix) = self.catalog.select_relative(1) {
            self.selection_anchor = Some(ix);
            self.on_selection_changed(cx);
        }
    }

    pub fn prev_image(&mut self, _: &PrevImage, _window: &mut Window, cx: &mut Context<Self>) {
        self.clear_selection();
        if let Some(ix) = self.catalog.select_relative(-1) {
            self.selection_anchor = Some(ix);
            self.on_selection_changed(cx);
        }
    }

    pub fn select_asset(&mut self, index: usize, cx: &mut Context<Self>) {
        self.clear_selection();
        self.catalog.select(index);
        self.on_selection_changed(cx);
    }

    pub(crate) fn on_selection_changed(&mut self, cx: &mut Context<Self>) {
        self.remember_previous_photo();
        self.sync_compare_with_selection();
        // A new photo starts at fit-to-window.
        if self.loupe_zoom.is_some() {
            self.loupe_zoom = None;
        }
        self.preview_epoch += 1;
        // A hovered preset or History step's preview was for the photo
        // being left.
        self.preview_override = None;
        self.preset_hover = None;
        self.history_hover = None;
        // Another version of the same file (a virtual copy or its
        // original) can keep the decoded photo and just re-render.
        let selected = self
            .catalog
            .selected_asset()
            .map(|a| (a.id, a.path.clone()));
        let reuse = self.source_image.is_some()
            && selected.as_ref().map(|(_, path)| path) == self.source_image_path.as_ref();
        let kept = reuse.then(|| {
            (
                self.source_image.take(),
                self.full_source.take(),
                self.source_image_path.take(),
            )
        });
        // The previous asset's rendered preview is now meaningless for the
        // newly selected asset; drop it immediately so the viewer falls
        // back to the (correct) source image while the new preview is
        // generated, instead of briefly showing the old photo.
        self.reset_develop_preview();
        if let (Some((source, full, path)), Some((id, _))) = (kept, selected) {
            self.source_image = source;
            self.full_source = full;
            self.source_image_path = path;
            self.source_image_for = Some(id);
            if self.wants_live_preview() {
                self.request_preview_update(cx);
            }
        } else if self.wants_live_preview() {
            self.load_source_image(cx);
        }
        self.scroll_grid_to_selected();
        self.reveal_in_filmstrip(self.catalog.selected);
        self.request_histogram(cx);
        self.request_loupe(cx);
        self.prefetch_cull_neighbours(cx);
        if self.info_visible || self.library_info_tab_open() {
            self.request_metadata(cx);
        }
        cx.notify();
    }

    pub fn go_library(&mut self, _: &GoLibrary, window: &mut Window, cx: &mut Context<Self>) {
        // In the Zines workbench Escape first lets go of the selection and
        // closes the preview.
        if self.zine_key(crate::zine_edit::ZineKey::Escape, cx) {
            return;
        }
        // Escape first leaves the cull view, then closes a dialog, then a
        // context menu.
        if self.shortcut_sheet {
            self.shortcut_sheet = false;
            cx.notify();
            return;
        }
        if self.cull_view {
            self.leave_cull_view(window, cx);
            return;
        }
        if self.open_dropdown.take().is_some() {
            cx.notify();
            return;
        }
        if self.import_dialog.is_some() {
            self.close_import_dialog(cx);
            return;
        }
        if self.sync_dialog.is_some() {
            self.close_sync_dialog(cx);
            return;
        }
        if self.develop_ui.preset_ui.recipe.is_some() {
            self.close_recipe_modal(cx);
            return;
        }
        // Then an open context menu.
        if self.context_menu.take().is_some() || self.card_info.take().is_some() {
            cx.notify();
            return;
        }
        // Then a pending mask Add / Subtract / Intersect, or a mask's
        // before view.
        if self.mode == Mode::Develop
            && (self.develop_ui.gradients.join.is_some() || self.develop_ui.gradients.compare)
        {
            self.develop_ui.gradients.join = None;
            self.develop_ui.gradients.compare = false;
            cx.notify();
            return;
        }
        // Then puts down a Develop photo tool (Heal, Clone, gradients).
        if self.mode == Mode::Develop && self.put_down_photo_tool(cx) {
            return;
        }
        // In the Library's loupe (or compare / survey), G goes back to the
        // grid.
        if self.mode == Mode::Library && self.library_view != LibraryView::Grid {
            self.set_library_view(LibraryView::Grid, cx);
            return;
        }
        self.mode = Mode::Library;
        self.refresh_filtered_view(cx);
        // Back on the photo that was being edited, not wherever the grid
        // was last scrolled to.
        self.scroll_grid_to_selected();
        cx.notify();
    }

    /// Scrolls the Library grid so the selected photo is in the middle of
    /// it. The grid isn't drawn outside the Library, so this is also called
    /// on coming back to it: the scroll happens the next time it's laid out.
    pub(crate) fn scroll_grid_to_selected(&self) {
        if let Some(pos) = self.catalog.visible_position(self.catalog.selected) {
            let row = pos / self.grid_columns();
            self.grid_scroll
                .scroll_to_item(row, gpui::ScrollStrategy::Center);
        }
    }

    /// L: in the Library's grid, opens the selected photo in the loupe; in
    /// the loupe (or compare / survey), back to the grid; anywhere else,
    /// to the Library.
    pub fn toggle_loupe(
        &mut self,
        _: &crate::actions::ToggleLoupe,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode != Mode::Library || self.cull_view {
            self.go_library(&GoLibrary, window, cx);
            return;
        }
        if self.library_view == LibraryView::Grid {
            if self.catalog.selected_asset().is_some() {
                self.set_library_view(LibraryView::Loupe, cx);
            }
        } else {
            self.set_library_view(LibraryView::Grid, cx);
        }
    }

    pub fn go_export(&mut self, _: &GoExport, _window: &mut Window, cx: &mut Context<Self>) {
        self.mode = Mode::Export;
        cx.notify();
    }

    pub fn go_develop(&mut self, _: &GoDevelop, _window: &mut Window, cx: &mut Context<Self>) {
        self.enter_develop(cx);
    }

    pub fn enter_develop(&mut self, cx: &mut Context<Self>) {
        if self.catalog.selected_asset().is_none() {
            return;
        }
        self.mode = Mode::Develop;
        // The edited thumbnail stands in until the first render is ready.
        let selected = self.catalog.selected;
        self.ensure_edited_thumbnails(&[selected], cx);
        // Decodes the photo if it isn't yet, else renders it again: picking
        // it in the grid keeps the decoded photo but drops its render (and
        // edits made outside Develop aren't rendered), which left the
        // viewer on the small thumbnail, looking soft.
        self.refresh_live_preview(cx);
        if self.info_visible {
            self.request_metadata(cx);
        }
        cx.notify();
    }

    pub fn toggle_zoom(&mut self, _: &ToggleZoom, _window: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Library && self.library_view == LibraryView::Loupe {
            self.toggle_loupe_zoom(cx);
            return;
        }
        self.toggle_develop_zoom(cx);
    }

    // --- Flags & ratings -----------------------------------------------------

    pub fn flag_pick(&mut self, _: &FlagPick, _window: &mut Window, cx: &mut Context<Self>) {
        self.apply_cull(CullOp::Flag(Flag::Picked), cx);
    }

    pub fn flag_reject(&mut self, _: &FlagReject, _window: &mut Window, cx: &mut Context<Self>) {
        // With the Crop tool out, X flips the box instead.
        if self.crop_in_view() {
            self.flip_crop_orientation(cx);
            return;
        }
        self.apply_cull(CullOp::Flag(Flag::Rejected), cx);
    }

    pub fn flag_unflag(&mut self, _: &FlagUnflag, _window: &mut Window, cx: &mut Context<Self>) {
        self.apply_cull(CullOp::Flag(Flag::Unflagged), cx);
    }

    pub fn set_rating_value(&mut self, value: u8, cx: &mut Context<Self>) {
        self.apply_cull(CullOp::Rating(value), cx);
    }

    pub fn rating_0(&mut self, _: &Rating0, _w: &mut Window, cx: &mut Context<Self>) {
        self.set_rating_value(0, cx);
    }
    pub fn rating_1(&mut self, _: &Rating1, _w: &mut Window, cx: &mut Context<Self>) {
        self.set_rating_value(1, cx);
    }
    pub fn rating_2(&mut self, _: &Rating2, _w: &mut Window, cx: &mut Context<Self>) {
        self.set_rating_value(2, cx);
    }
    pub fn rating_3(&mut self, _: &Rating3, _w: &mut Window, cx: &mut Context<Self>) {
        self.set_rating_value(3, cx);
    }
    pub fn rating_4(&mut self, _: &Rating4, _w: &mut Window, cx: &mut Context<Self>) {
        self.set_rating_value(4, cx);
    }
    pub fn rating_5(&mut self, _: &Rating5, _w: &mut Window, cx: &mut Context<Self>) {
        self.set_rating_value(5, cx);
    }

    pub fn set_color_label_value(&mut self, label: ColorLabel, cx: &mut Context<Self>) {
        self.apply_cull(CullOp::Label(label), cx);
    }

    pub fn label_red(&mut self, _: &LabelRed, _w: &mut Window, cx: &mut Context<Self>) {
        self.set_color_label_value(ColorLabel::Red, cx);
    }
    pub fn label_yellow(&mut self, _: &LabelYellow, _w: &mut Window, cx: &mut Context<Self>) {
        self.set_color_label_value(ColorLabel::Yellow, cx);
    }
    pub fn label_green(&mut self, _: &LabelGreen, _w: &mut Window, cx: &mut Context<Self>) {
        self.set_color_label_value(ColorLabel::Green, cx);
    }
    pub fn label_blue(&mut self, _: &LabelBlue, _w: &mut Window, cx: &mut Context<Self>) {
        self.set_color_label_value(ColorLabel::Blue, cx);
    }

    pub fn cycle_filter(&mut self, _: &CycleFilter, _window: &mut Window, cx: &mut Context<Self>) {
        self.catalog.cycle_filter();
        // Cycling the filter can silently move `selected` (if the
        // previously selected asset no longer matches), so route through
        // the same path a manual selection would take to keep the develop
        // preview/filmstrip/grid scroll in sync with whatever is now
        // actually selected.
        self.on_selection_changed(cx);
    }

    /// Switches to the next layout preset (⌘⇧L), saving it like any other
    /// setting and announcing the new layout in the status bar.
    pub fn cycle_layout(&mut self, _: &CycleLayout, _window: &mut Window, cx: &mut Context<Self>) {
        let next = self.settings.layout.preset.next();
        self.update_settings(|s| s.layout.preset = next, cx);
        // Make sure the newly arranged panels are actually visible.
        self.left_panel_collapsed = false;
        self.right_panel_collapsed = false;
        self.status_message = Some(format!("Layout: {}", next.label()).into());
        cx.notify();
    }

    pub fn open_settings_action(
        &mut self,
        _: &OpenSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_settings(window, cx);
    }

    pub fn import_folder_action(
        &mut self,
        _: &ImportFolder,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.start_import(cx);
    }

    // --- Chrome click handlers (title bar / status bar buttons) -------------

    fn click_go_library(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.go_library(&GoLibrary, window, cx);
    }

    fn click_go_export(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.go_export(&GoExport, window, cx);
    }

    fn click_go_develop(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.enter_develop(cx);
    }

    fn click_import(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.start_import(cx);
    }

    fn click_settings(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(window, cx);
    }

    pub(crate) fn click_cycle_filter(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cycle_filter(&CycleFilter, window, cx);
    }

    // --- Shared chrome --------------------------------------------------------

    pub(crate) fn render_title_bar(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let theme = self.theme;

        let left = vec![
            rustyedit_ui::chrome_button(
                "catalog-switcher",
                format!("{} \u{25BE}", self.catalog_def.name),
                self.catalog_menu_open,
                &theme,
                cx.listener(|this, _: &ClickEvent, _w, cx| {
                    this.catalog_menu_open = !this.catalog_menu_open;
                    cx.notify();
                }),
            )
            .into_any_element(),
            rustyedit_ui::chrome_button(
                "import",
                "Import…",
                false,
                &theme,
                cx.listener(Self::click_import),
            )
            .into_any_element(),
        ];

        let right = vec![
            rustyedit_ui::chrome_tab(
                "mode-library",
                "Library",
                self.mode == Mode::Library,
                &theme,
                cx.listener(Self::click_go_library),
            )
            .into_any_element(),
            rustyedit_ui::chrome_tab(
                "mode-develop",
                "Develop",
                self.mode == Mode::Develop,
                &theme,
                cx.listener(Self::click_go_develop),
            )
            .into_any_element(),
            rustyedit_ui::chrome_tab(
                "mode-zines",
                "Zines",
                self.mode == Mode::Zines,
                &theme,
                cx.listener(|this, _: &ClickEvent, _w, cx| this.go_zines(cx)),
            )
            .into_any_element(),
            rustyedit_ui::chrome_tab(
                "mode-export",
                "Export",
                self.mode == Mode::Export,
                &theme,
                cx.listener(Self::click_go_export),
            )
            .into_any_element(),
            {
                let selected = self.settings_open;
                div()
                    .id("settings")
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(sp(24.0))
                    .px_2()
                    .rounded_md()
                    .text_xl()
                    .cursor_pointer()
                    .when(selected, |el| {
                        el.bg(theme.accent_muted).text_color(theme.text)
                    })
                    .when(!selected, |el| {
                        el.text_color(theme.text_muted)
                            .hover(|el| el.bg(theme.surface_elevated).text_color(theme.text))
                    })
                    .child(rustyedit_ui::icon(
                        rustyedit_ui::Icon::Settings,
                        16.0,
                        if selected { theme.text } else { theme.text_muted },
                    ))
                    .tooltip(rustyedit_ui::tip("Settings (\u{2318},)", &theme))
                    .on_click(cx.listener(Self::click_settings))
                    .into_any_element()
            },
        ];

        rustyedit_ui::title_bar(&theme, "RustyEdit", left, right).into_any_element()
    }

    pub(crate) fn render_status_bar(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let theme = self.theme;
        // All about the photos on show, like the grid and the filters.
        let visible = self.catalog.visible_indices();
        let flagged = |flag| {
            visible
                .iter()
                .filter(|&&ix| self.catalog.assets.get(ix).is_some_and(|a| a.flag == flag))
                .count()
        };
        let (picked, rejected) = (
            flagged(rustyedit_core::Flag::Picked),
            flagged(rustyedit_core::Flag::Rejected),
        );
        let total = self.catalog.unfiltered_count();
        let photos = if visible.len() == total {
            format!("{total} photos")
        } else {
            format!("{} of {total} photos", visible.len())
        };

        let mut left: Vec<gpui::AnyElement> = Vec::new();
        if let Some(message) = &self.status_message {
            left.push(div().child(message.clone()).into_any_element());
        } else {
            left.push(
                div()
                    .child(format!(
                        "{} \u{00B7} {} folder{}",
                        self.catalog_def.name,
                        self.catalog_def.folders.len(),
                        if self.catalog_def.folders.len() == 1 {
                            ""
                        } else {
                            "s"
                        }
                    ))
                    .into_any_element(),
            );
        }
        left.push(rustyedit_ui::status_divider(&theme).into_any_element());
        left.push(
            div()
                .child(format!(
                    "{photos} · {picked} picked · {rejected} rejected"
                ))
                .into_any_element(),
        );

        let mut right: Vec<gpui::AnyElement> = Vec::new();
        // The Library has the filter dropdown in its bottom bar.
        if self.mode != Mode::Library {
            right.push(
                rustyedit_ui::chrome_button(
                    "filter",
                    format!("Filter: {}", self.catalog.filter().label()),
                    false,
                    &theme,
                    cx.listener(Self::click_cycle_filter),
                )
                .into_any_element(),
            );
        }

        // What's running in the background, first on the right.
        if let Some(chip) = self.render_activity_chip(cx) {
            right.insert(0, chip);
        }

        if let Some(zoom) = self.render_footer_zoom(cx) {
            right.push(rustyedit_ui::status_divider(&theme).into_any_element());
            right.push(zoom);
        }

        if let Some(asset) = self.catalog.selected_asset() {
            let entity = cx.entity();
            right.push(rustyedit_ui::status_divider(&theme).into_any_element());
            right.push(
                rustyedit_ui::rating_stars(
                    "status-rating",
                    asset.rating,
                    &theme,
                    12.0,
                    Some(move |value: u8, _window: &mut Window, cx: &mut App| {
                        entity.update(cx, |this, cx| this.set_rating_value(value, cx));
                    }),
                )
                .into_any_element(),
            );
        }

        rustyedit_ui::status_bar(&theme, left, right).into_any_element()
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Replaced Develop preview frames are no longer drawn; free their
        // GPU memory before this frame paints.
        self.live_preview.release_retired(window);
        self.sync_frame_preview(cx);
        self.sync_detail_view(cx);
        self.sync_activity_ticker(cx);
        self.pixel_ratio.set(window.scale_factor());
        // Interface scale: fixed sizes (`sp`) and rem-based ones together.
        let scale = self.settings.appearance.ui_scale.clamp(90, 130) as f32 / 100.0;
        rustyedit_ui::set_ui_scale(scale);
        window.set_rem_size(gpui::px(16.0 * scale));
        // New status messages pop up as notifications.
        self.sync_toasts(cx);
        let theme = self.theme;
        let focus_handle = self.focus_handle.clone();

        div()
            .id("workspace-root")
            .group(ROOT_GROUP)
            // Folders (or photos) dropped on the window are imported.
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _w, cx| {
                this.import_dropped(paths.paths().to_vec(), cx);
            }))
            .key_context(if self.text_draft.is_some() {
                "TextEntry"
            } else if self.context_menu.is_some() {
                // The menu takes the keys (see `on_context_menu_key`).
                "ContextMenu"
            } else {
                "Workspace"
            })
            // Clicking anywhere applies a slider value being typed.
            .capture_any_mouse_down(|_, window, cx| rustyedit_ui::sliders_pointer_down(window, cx))
            .on_key_down(cx.listener(Self::on_shortcut_recorder_key))
            .on_key_down(cx.listener(Self::on_text_key))
            .on_key_down(cx.listener(Self::on_context_menu_key))
            .on_key_down(cx.listener(Self::develop_key_down))
            .on_key_up(cx.listener(Self::develop_key_up))
            .track_focus(&focus_handle)
            .on_action(cx.listener(Self::go_export))
            .on_action(cx.listener(Self::toggle_info))
            .on_action(cx.listener(Self::cycle_background))
            .on_action(cx.listener(Self::focus_search))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::view_compare))
            .on_action(cx.listener(Self::view_survey))
            .on_action(cx.listener(Self::stack_selected))
            .on_action(cx.listener(Self::auto_stack))
            .on_action(cx.listener(Self::unstack_selected))
            .on_action(cx.listener(Self::toggle_stack))
            .on_action(cx.listener(Self::find_duplicates))
            .on_action(cx.listener(Self::delete_from_catalog))
            .on_action(cx.listener(Self::delete_from_disk))
            .on_action(cx.listener(Self::rename_photo))
            .on_action(cx.listener(Self::rotate_left))
            .on_action(cx.listener(Self::rotate_right))
            .on_action(cx.listener(Self::reveal_in_finder))
            .on_action(cx.listener(Self::sync_folders_action))
            .on_action(cx.listener(Self::restore_removed_photos))
            .on_action(cx.listener(Self::backup_catalog_action))
            .on_action(cx.listener(Self::restore_catalog_action))
            .on_action(cx.listener(Self::restore_auto_backup_action))
            .on_action(cx.listener(Self::optimize_catalog_action))
            .on_action(cx.listener(Self::clear_cache_action))
            .on_action(cx.listener(Self::next_image))
            .on_action(cx.listener(Self::prev_image))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_first))
            .on_action(cx.listener(Self::select_last))
            .on_action(cx.listener(Self::select_page_up))
            .on_action(cx.listener(Self::select_page_down))
            .on_action(cx.listener(Self::extend_left))
            .on_action(cx.listener(Self::extend_right))
            .on_action(cx.listener(Self::extend_up))
            .on_action(cx.listener(Self::extend_down))
            .on_action(cx.listener(Self::extend_first))
            .on_action(cx.listener(Self::extend_last))
            .on_action(cx.listener(Self::cycle_grid_style))
            .on_action(cx.listener(Self::grid_larger))
            .on_action(cx.listener(Self::grid_smaller))
            .on_action(cx.listener(Self::tool_spot_removal))
            .on_action(cx.listener(Self::tool_remove))
            .on_action(cx.listener(Self::tool_linear_gradient))
            .on_action(cx.listener(Self::tool_radial_gradient))
            .on_action(cx.listener(Self::tool_white_balance))
            .on_action(cx.listener(Self::tool_crop))
            .on_action(cx.listener(Self::auto_tone_action))
            .on_action(cx.listener(Self::sync_settings_action))
            .on_action(cx.listener(Self::create_virtual_copy))
            .on_action(cx.listener(Self::toggle_focus_point))
            .on_action(cx.listener(Self::merge_to_hdr))
            .on_action(cx.listener(Self::merge_focus_stack))
            .on_action(cx.listener(Self::merge_panorama))
            .on_action(cx.listener(Self::match_look_action))
            .on_action(cx.listener(Self::preset_from_photo_action))
            .on_action(cx.listener(Self::toggle_cull_view))
            .on_action(cx.listener(Self::pick_best_of_bursts))
            .on_action(cx.listener(Self::reject_soft_photos))
            .on_action(cx.listener(Self::reject_bad_exposures))
            .on_action(cx.listener(Self::flag_pick))
            .on_action(cx.listener(Self::flag_reject))
            .on_action(cx.listener(Self::flag_unflag))
            .on_action(cx.listener(Self::rating_0))
            .on_action(cx.listener(Self::rating_1))
            .on_action(cx.listener(Self::rating_2))
            .on_action(cx.listener(Self::rating_3))
            .on_action(cx.listener(Self::rating_4))
            .on_action(cx.listener(Self::rating_5))
            .on_action(cx.listener(Self::label_red))
            .on_action(cx.listener(Self::label_yellow))
            .on_action(cx.listener(Self::label_green))
            .on_action(cx.listener(Self::label_blue))
            .on_action(cx.listener(Self::go_library))
            .on_action(cx.listener(Self::zine_duplicate_action))
            .on_action(cx.listener(Self::toggle_loupe))
            .on_action(cx.listener(Self::go_develop))
            .on_action(cx.listener(Self::cycle_filter))
            .on_action(cx.listener(Self::toggle_before_after))
            .on_action(cx.listener(Self::toggle_zoom))
            .on_action(cx.listener(Self::import_folder_action))
            .on_action(cx.listener(Self::open_settings_action))
            .on_action(cx.listener(Self::cycle_layout))
            .on_action(cx.listener(Self::toggle_command_palette))
            .on_action(cx.listener(Self::toggle_shortcuts))
            .on_mouse_move(cx.listener(Self::on_resize_move))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(Self::on_resize_up))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background)
            .text_color(theme.text)
            .child(self.render_title_bar(cx))
            .child(match self.mode {
                Mode::Library => self.render_library(window, cx),
                Mode::Develop => self.render_develop(window, cx),
                Mode::Zines => self.render_zines(window, cx),
                Mode::Export => self.render_export(window, cx),
            })
            .child(self.render_status_bar(cx))
            .child(self.wheel_zoom_hook(cx))
            .when(
                self.bottom_menu.is_some() && self.mode == Mode::Library,
                |el| el.child(self.render_bottom_menu(cx)),
            )
            .when(self.card_info.is_some(), |el| {
                el.child(self.render_card_info(window, cx))
            })
            .when(self.context_menu.is_some(), |el| {
                el.child(self.render_context_menu(window, cx))
            })
            .when(self.catalog_menu_open, |el| {
                el.child(self.render_catalog_menu(cx))
            })
            .when(self.settings_open, |el| {
                el.child(self.render_settings_modal(cx))
            })
            .when(self.develop_ui.preset_ui.recipe.is_some(), |el| {
                el.child(self.render_recipe_modal(cx))
            })
            .when(self.sync_dialog.is_some(), |el| {
                el.child(self.render_sync_dialog(cx))
            })
            .when(self.import_dialog.is_some(), |el| {
                el.child(self.render_import_dialog(cx))
            })
            .when(self.cull_view, |el| el.child(self.render_cull_view(cx)))
            .children(self.render_toasts(cx))
            .children(self.render_activity_panel(cx))
            .children(self.render_shortcut_sheet(cx))
            .children(self.render_command_palette(cx))
            .child(drop_overlay(&theme))
    }
}
