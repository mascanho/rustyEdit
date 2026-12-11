//! User preferences, plus a declarative registry describing how each one is
//! presented in the Settings window.
//!
//! Adding a new option is two steps:
//! 1. add a field (with a default) to one of the settings structs below;
//! 2. add a `SettingItem` describing it to a section in [`SETTINGS_PAGES`].
//!
//! The Settings window renders itself entirely from the registry, so no UI
//! code needs to change. Every struct is `#[serde(default)]`, so settings
//! files written by older versions keep loading after fields are added.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub library: LibrarySettings,
    pub layout: LayoutSettings,
    pub folders: FolderTreeSettings,
    pub filmstrip: FilmstripSettings,
    pub develop: DevelopPreferences,
    pub grid: GridSettings,
    pub appearance: AppearanceSettings,
    pub culling: CullingSettings,
    pub export: ExportSettings,
    pub sidecars: SidecarSettings,
}

// --- Appearance -------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub theme: AppTheme,
    pub accent: AccentColor,
    /// How strongly panels, controls and text stand apart, 0-100.
    /// 50 is the standard look.
    pub contrast: u8,
    /// Confirmations and problems pop up in a corner (with Undo where it
    /// applies), not only in the status bar.
    pub notifications: bool,
    /// Size of text and controls, as a percentage (100 = standard).
    pub ui_scale: u16,
    /// Background work (imports, exports, preview updates, culling
    /// measurements) shows its progress in the status bar.
    pub activity_indicator: bool,
    /// ⌘K / Ctrl+K opens the command palette.
    pub command_palette: bool,
    /// ? shows the keyboard shortcut sheet.
    pub shortcut_sheet: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: AppTheme::Dark,
            accent: AccentColor::Blue,
            contrast: 50,
            notifications: true,
            ui_scale: 100,
            activity_indicator: true,
            command_palette: true,
            shortcut_sheet: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppTheme {
    #[default]
    Dark,
    Midnight,
    Graphite,
    Light,
}

impl AppTheme {
    pub const ALL: [AppTheme; 4] = [
        AppTheme::Dark,
        AppTheme::Midnight,
        AppTheme::Graphite,
        AppTheme::Light,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            AppTheme::Dark => "Dark",
            AppTheme::Midnight => "Midnight",
            AppTheme::Graphite => "Graphite",
            AppTheme::Light => "Light",
        }
    }

    pub fn index(&self) -> usize {
        Self::ALL.iter().position(|t| t == self).unwrap_or(0)
    }

    pub fn from_index(ix: usize) -> Self {
        Self::ALL.get(ix).copied().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AccentColor {
    #[default]
    Blue,
    Teal,
    Green,
    Orange,
    Pink,
    Purple,
}

impl AccentColor {
    pub const ALL: [AccentColor; 6] = [
        AccentColor::Blue,
        AccentColor::Teal,
        AccentColor::Green,
        AccentColor::Orange,
        AccentColor::Pink,
        AccentColor::Purple,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            AccentColor::Blue => "Blue",
            AccentColor::Teal => "Teal",
            AccentColor::Green => "Green",
            AccentColor::Orange => "Orange",
            AccentColor::Pink => "Pink",
            AccentColor::Purple => "Purple",
        }
    }

    pub fn index(&self) -> usize {
        Self::ALL.iter().position(|a| a == self).unwrap_or(0)
    }

    pub fn from_index(ix: usize) -> Self {
        Self::ALL.get(ix).copied().unwrap_or_default()
    }

    /// Hue in degrees.
    pub fn hue(&self) -> f32 {
        match self {
            AccentColor::Blue => 205.0,
            AccentColor::Teal => 175.0,
            AccentColor::Green => 142.0,
            AccentColor::Orange => 28.0,
            AccentColor::Pink => 330.0,
            AccentColor::Purple => 265.0,
        }
    }
}

// --- Grid -----------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GridSettings {
    pub style: GridStyle,
    pub aspect: GridAspect,
    /// Fill the thumbnail area (cropping the photo) instead of fitting it.
    pub crop_to_fill: bool,
    pub spacing: GridSpacing,
    /// Pick / reject / rotate buttons over a hovered card.
    pub hover_controls: bool,
    /// Colour bar along the bottom edge of labelled cards.
    pub show_label_bar: bool,
    pub dim_rejected: bool,
    pub tooltips: bool,
    /// Which pieces of information the cards show.
    pub show: GridInfo,
}

/// Each piece of information a grid card can show, switched on or off.
/// Where it appears depends on the card style: the top strip (Detailed,
/// Compact), the lines under the photo (Detailed) or badges over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GridInfo {
    // The top strip, and Minimal's corner pill.
    pub rating: bool,
    pub flag: bool,
    pub label_dot: bool,
    pub keyword_count: bool,
    pub edited_mark: bool,
    // Under the photo.
    pub name: bool,
    /// The photo's title when it has one, else the file name; off always
    /// shows the file name.
    pub prefer_title: bool,
    pub date: bool,
    pub camera: bool,
    pub dimensions: bool,
    // Over the photo.
    pub cull_marks: bool,
    pub file_type: bool,
    pub copy_name: bool,
    pub stack_badge: bool,
    pub pair_badge: bool,
    pub delete_mark: bool,
}

impl Default for GridInfo {
    fn default() -> Self {
        Self {
            rating: true,
            flag: true,
            label_dot: true,
            keyword_count: true,
            edited_mark: true,
            name: true,
            prefer_title: true,
            date: true,
            camera: true,
            dimensions: true,
            cull_marks: true,
            file_type: true,
            copy_name: true,
            stack_badge: true,
            pair_badge: true,
            delete_mark: true,
        }
    }
}

impl GridInfo {
    /// Anything shows in the top strip.
    pub fn any_header(&self) -> bool {
        self.rating || self.flag || self.label_dot || self.keyword_count || self.edited_mark
    }

    /// Any of the capture details shows.
    pub fn any_details(&self) -> bool {
        self.date || self.camera || self.dimensions
    }
}

impl Default for GridSettings {
    fn default() -> Self {
        Self {
            style: GridStyle::Detailed,
            aspect: GridAspect::Landscape,
            crop_to_fill: false,
            spacing: GridSpacing::Normal,
            hover_controls: true,
            show_label_bar: true,
            dim_rejected: true,
            tooltips: true,
            show: GridInfo::default(),
        }
    }
}

/// How much each grid card shows around its thumbnail, from everything
/// down to the bare photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GridStyle {
    /// Rating strip on top, name and details underneath.
    #[default]
    Detailed,
    /// Just the rating strip on top of the thumbnail.
    Compact,
    /// The thumbnail with small flag / label badges over it.
    Minimal,
    /// Only the photo; the selection outline is the sole chrome.
    Bare,
}

impl GridStyle {
    pub const ALL: [GridStyle; 4] = [
        GridStyle::Detailed,
        GridStyle::Compact,
        GridStyle::Minimal,
        GridStyle::Bare,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            GridStyle::Detailed => "Detailed",
            GridStyle::Compact => "Compact",
            GridStyle::Minimal => "Minimal",
            GridStyle::Bare => "Bare",
        }
    }

    pub fn index(&self) -> usize {
        Self::ALL.iter().position(|s| s == self).unwrap_or(0)
    }

    pub fn from_index(ix: usize) -> Self {
        Self::ALL.get(ix).copied().unwrap_or_default()
    }

    pub fn next(&self) -> Self {
        Self::from_index((self.index() + 1) % Self::ALL.len())
    }
}

/// Card metadata for each style, in `GridStyle::ALL` order.
pub static GRID_STYLE_CARDS: [CardOption; 4] = [
    CardOption {
        title: "Detailed",
        description: "Rating, flag and label on top; name and details below.",
        preview: CardPreview::Grid(GridStyle::Detailed),
    },
    CardOption {
        title: "Compact",
        description: "A slim rating strip over each thumbnail.",
        preview: CardPreview::Grid(GridStyle::Compact),
    },
    CardOption {
        title: "Minimal",
        description: "Thumbnails with small flag and label badges.",
        preview: CardPreview::Grid(GridStyle::Minimal),
    },
    CardOption {
        title: "Bare",
        description: "Just the photos. Details live in the tooltip.",
        preview: CardPreview::Grid(GridStyle::Bare),
    },
];

/// Shape of the thumbnail area in grid cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GridAspect {
    /// 4:3
    #[default]
    Landscape,
    /// 3:2, like most camera sensors.
    Classic,
    Square,
}

impl GridAspect {
    /// Thumbnail height as a fraction of its width.
    pub fn height_ratio(&self) -> f32 {
        match self {
            GridAspect::Landscape => 0.75,
            GridAspect::Classic => 2.0 / 3.0,
            GridAspect::Square => 1.0,
        }
    }
}

/// Gap between grid cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GridSpacing {
    Tight,
    #[default]
    Normal,
    Roomy,
}

impl GridSpacing {
    pub fn gap(&self) -> f32 {
        match self {
            GridSpacing::Tight => 3.0,
            GridSpacing::Normal => 10.0,
            GridSpacing::Roomy => 18.0,
        }
    }
}

/// Bounds and step for the Grid card size, shared by Settings and the
/// grid's own +/- control.
pub const GRID_CARD_MIN: u32 = 90;
pub const GRID_CARD_MAX: u32 = 420;
pub const GRID_CARD_STEP: u32 = 20;
pub const GRID_CARD_DEFAULT: u32 = 180;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibrarySettings {
    pub startup_view: StartupView,
    /// Width of a grid card in pixels; the column count follows from it.
    pub grid_card_size: u32,
    pub show_left_panel: bool,
    pub show_right_panel: bool,
    /// After flagging or rating a single photo, move on to the next one.
    pub auto_advance: bool,
    /// What the loupe shows the photo against.
    pub loupe_background: LoupeBackground,
    /// How photos are ordered.
    pub sort: crate::catalog::SortOrder,
    /// Which half of a RAW + JPEG pair the library shows.
    pub pair_view: crate::catalog::PairView,
    /// How much disk the thumbnail and preview cache may use, in GB; past
    /// that the least recently used previews are deleted.
    pub cache_limit_gb: u32,
}

/// Range and default of [`LibrarySettings::cache_limit_gb`].
pub const CACHE_LIMIT_GB_MIN: u32 = 1;
pub const CACHE_LIMIT_GB_MAX: u32 = 200;
pub const CACHE_LIMIT_GB_DEFAULT: u32 = 3;

impl Default for LibrarySettings {
    fn default() -> Self {
        Self {
            startup_view: StartupView::Loupe,
            grid_card_size: GRID_CARD_DEFAULT,
            show_left_panel: true,
            show_right_panel: true,
            auto_advance: false,
            loupe_background: LoupeBackground::Theme,
            sort: crate::catalog::SortOrder::default(),
            pair_view: crate::catalog::PairView::default(),
            cache_limit_gb: CACHE_LIMIT_GB_DEFAULT,
        }
    }
}

// --- Export -------------------------------------------------------------------

/// Export presets and the watermark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    /// Show the preset picker at the top of the Export panel.
    pub presets_enabled: bool,
    /// The user's own presets (the built-in ones aren't stored).
    pub presets: Vec<crate::ExportPreset>,
    /// Allow watermarks on exports. Off: none is ever stamped, and the
    /// Export panel doesn't offer it.
    pub watermark_enabled: bool,
    pub watermark: crate::Watermark,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            presets_enabled: true,
            presets: Vec::new(),
            watermark_enabled: false,
            watermark: crate::Watermark::default(),
        }
    }
}

// --- Sidecars ------------------------------------------------------------------

/// XMP sidecar files next to the photos.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidecarSettings {
    /// Write a sidecar for each photo whenever its rating, flag, label,
    /// keywords, metadata or edits change. Off by default: it creates
    /// files in the photo folders.
    pub write: bool,
    /// Include the edits (the tone sliders in a form other apps read, and
    /// this app's full settings).
    pub include_edits: bool,
    /// When importing photos the catalog doesn't know yet, take their
    /// rating, label, keywords and metadata from existing sidecars.
    pub read_on_import: bool,
}

impl Default for SidecarSettings {
    fn default() -> Self {
        Self {
            write: false,
            include_edits: true,
            read_on_import: true,
        }
    }
}

// --- Culling ------------------------------------------------------------------

/// Smart culling (see `crate::culling`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CullingSettings {
    /// Measure each photo's sharpness and make suggestions. Off: nothing
    /// is measured and no badges show.
    pub enabled: bool,
    /// "BEST" on the sharpest frame of each burst.
    pub show_best: bool,
    /// "SOFT" on photos that are probably out of focus.
    pub show_soft: bool,
    /// "DARK" / "BRIGHT" on photos that are probably under- or overexposed.
    pub show_exposure: bool,
    /// Frames shot within seconds of each other count as a burst (stacks
    /// always do).
    pub detect_bursts: bool,
    /// The full-screen cull view moves to the next photo after a decision.
    pub auto_advance: bool,
    /// The cull view makes the window full screen.
    pub full_screen: bool,
}

impl Default for CullingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_best: true,
            show_soft: true,
            show_exposure: true,
            detect_bursts: true,
            auto_advance: true,
            full_screen: true,
        }
    }
}

/// What the loupe's backdrop looks like. Photographers judge tone, colour
/// and edges differently against black, 18% grey and white.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LoupeBackground {
    /// The app's own dark theme.
    #[default]
    Theme,
    Black,
    DarkGrey,
    /// 18% reflectance grey, the photographic mid-tone.
    MidGrey,
    LightGrey,
    White,
    /// Warm off-white, close to unbleached print paper.
    Paper,
}

impl LoupeBackground {
    pub const ALL: [LoupeBackground; 7] = [
        LoupeBackground::Theme,
        LoupeBackground::Black,
        LoupeBackground::DarkGrey,
        LoupeBackground::MidGrey,
        LoupeBackground::LightGrey,
        LoupeBackground::White,
        LoupeBackground::Paper,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            LoupeBackground::Theme => "App theme",
            LoupeBackground::Black => "Black",
            LoupeBackground::DarkGrey => "Dark grey",
            LoupeBackground::MidGrey => "18% grey",
            LoupeBackground::LightGrey => "Light grey",
            LoupeBackground::White => "White",
            LoupeBackground::Paper => "Paper",
        }
    }

    /// `(hue 0-1, saturation, lightness)`, or `None` to use the theme.
    pub fn hsl(&self) -> Option<(f32, f32, f32)> {
        match self {
            LoupeBackground::Theme => None,
            LoupeBackground::Black => Some((0.0, 0.0, 0.0)),
            LoupeBackground::DarkGrey => Some((0.0, 0.0, 0.16)),
            LoupeBackground::MidGrey => Some((0.0, 0.0, 0.46)),
            LoupeBackground::LightGrey => Some((0.0, 0.0, 0.78)),
            LoupeBackground::White => Some((0.0, 0.0, 1.0)),
            LoupeBackground::Paper => Some((40.0 / 360.0, 0.30, 0.93)),
        }
    }

    pub fn next(&self) -> Self {
        let all = Self::ALL;
        let at = all.iter().position(|b| b == self).unwrap_or(0);
        all[(at + 1) % all.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StartupView {
    #[default]
    Loupe,
    Grid,
}

// --- Layout ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutSettings {
    pub preset: LayoutPreset,
    pub filmstrip_position: FilmstripPosition,
    pub navigator_width: u32,
    pub inspector_width: u32,
    /// Height of the filmstrip's picture area; the frames scale with it.
    pub filmstrip_height: u32,
    /// The Before / After bar under the photo (Develop and the Library
    /// loupe), switched by its button in the right-hand rail.
    pub compare_bar: bool,
    /// Stars and colour labels down the right-hand rail in Develop,
    /// switched by the star button under the Before / After one.
    pub rating_rail: bool,
    /// A square over the camera's autofocus point in Develop.
    pub show_focus_point: bool,
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self {
            preset: LayoutPreset::Classic,
            filmstrip_position: FilmstripPosition::Bottom,
            navigator_width: 280,
            inspector_width: 300,
            filmstrip_height: 80,
            compare_bar: false,
            rating_rail: true,
            show_focus_point: false,
        }
    }
}

/// The panels that can be docked beside the photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
    /// Catalog overview and filters.
    Navigator,
    /// Histogram and metadata for the selected photo. In Develop, the
    /// editing panel takes this slot.
    Inspector,
}

impl PanelKind {
    pub fn label(&self) -> &'static str {
        match self {
            PanelKind::Navigator => "Navigator",
            PanelKind::Inspector => "Inspector",
        }
    }
}

/// Which panels sit in the left and right docks, top to bottom. A dock
/// holding two panels stacks them in one column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelArrangement {
    pub left: &'static [PanelKind],
    pub right: &'static [PanelKind],
}

impl PanelArrangement {
    /// Which side the Inspector (and so Develop's editing panel) lives on;
    /// `None` when the arrangement hides it.
    pub fn inspector_side(&self) -> Option<DockSide> {
        self.side_of(PanelKind::Inspector)
    }

    /// Which side the Navigator (and so Develop's tools column) lives on;
    /// `None` when the arrangement hides it.
    pub fn navigator_side(&self) -> Option<DockSide> {
        self.side_of(PanelKind::Navigator)
    }

    fn side_of(&self, panel: PanelKind) -> Option<DockSide> {
        if self.left.contains(&panel) {
            Some(DockSide::Left)
        } else if self.right.contains(&panel) {
            Some(DockSide::Right)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockSide {
    Left,
    Right,
}

/// Named arrangements of the side panels, picked in Settings → Layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LayoutPreset {
    #[default]
    Classic,
    Mirrored,
    StackedRight,
    StackedLeft,
    InspectorOnly,
    Focus,
}

impl LayoutPreset {
    pub const ALL: [LayoutPreset; 6] = [
        LayoutPreset::Classic,
        LayoutPreset::Mirrored,
        LayoutPreset::StackedRight,
        LayoutPreset::StackedLeft,
        LayoutPreset::InspectorOnly,
        LayoutPreset::Focus,
    ];

    pub fn arrangement(&self) -> PanelArrangement {
        use PanelKind::{Inspector, Navigator};
        let (left, right): (&'static [PanelKind], &'static [PanelKind]) = match self {
            LayoutPreset::Classic => (&[Navigator], &[Inspector]),
            LayoutPreset::Mirrored => (&[Inspector], &[Navigator]),
            LayoutPreset::StackedRight => (&[], &[Navigator, Inspector]),
            LayoutPreset::StackedLeft => (&[Navigator, Inspector], &[]),
            LayoutPreset::InspectorOnly => (&[], &[Inspector]),
            LayoutPreset::Focus => (&[], &[]),
        };
        PanelArrangement { left, right }
    }

    pub fn label(&self) -> &'static str {
        LAYOUT_CARDS[self.index()].title
    }

    pub fn index(&self) -> usize {
        Self::ALL.iter().position(|p| p == self).unwrap_or(0)
    }

    pub fn from_index(ix: usize) -> Self {
        Self::ALL.get(ix).copied().unwrap_or_default()
    }

    /// The next preset, wrapping around; used by the cycle-layout shortcut.
    pub fn next(&self) -> Self {
        Self::from_index((self.index() + 1) % Self::ALL.len())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FilmstripPosition {
    #[default]
    Bottom,
    Top,
}

/// Card metadata for each preset, in `LayoutPreset::ALL` order.
pub static LAYOUT_CARDS: [CardOption; 6] = [
    CardOption {
        title: "Classic",
        description: "Navigator left, Inspector right.",
        preview: CardPreview::Layout(LayoutPreset::Classic),
    },
    CardOption {
        title: "Mirrored",
        description: "Inspector left, Navigator right.",
        preview: CardPreview::Layout(LayoutPreset::Mirrored),
    },
    CardOption {
        title: "Stacked Right",
        description: "Both panels in one column on the right.",
        preview: CardPreview::Layout(LayoutPreset::StackedRight),
    },
    CardOption {
        title: "Stacked Left",
        description: "Both panels in one column on the left.",
        preview: CardPreview::Layout(LayoutPreset::StackedLeft),
    },
    CardOption {
        title: "Inspector Only",
        description: "Just the Inspector, for culling.",
        preview: CardPreview::Layout(LayoutPreset::InspectorOnly),
    },
    CardOption {
        title: "Focus",
        description: "No side panels — all photo.",
        preview: CardPreview::Layout(LayoutPreset::Focus),
    },
];

// --- Folder tree ----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderTreeSettings {
    pub show_photos: bool,
    pub show_hidden: bool,
    pub tree_height: u32,
}

impl Default for FolderTreeSettings {
    fn default() -> Self {
        Self {
            show_photos: true,
            show_hidden: false,
            tree_height: 280,
        }
    }
}

// --- Filmstrip ------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilmstripSettings {
    pub style: FilmstripStyle,
    pub show_on_startup: bool,
    pub show_ratings: bool,
    pub show_color_labels: bool,
    pub show_edge_print: bool,
}

impl Default for FilmstripSettings {
    fn default() -> Self {
        Self {
            style: FilmstripStyle::ColorNegative,
            show_on_startup: true,
            show_ratings: true,
            show_color_labels: true,
            show_edge_print: true,
        }
    }
}

/// The filmstrip's look and feel. The palettes and structure for each live
/// in the UI crate (`rustyedit_ui::FilmLook`); this is just the choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FilmstripStyle {
    #[default]
    ColorNegative,
    BlackAndWhite,
    Slide,
    Cinema,
    Instant,
    Minimal,
}

impl FilmstripStyle {
    pub const ALL: [FilmstripStyle; 6] = [
        FilmstripStyle::ColorNegative,
        FilmstripStyle::BlackAndWhite,
        FilmstripStyle::Slide,
        FilmstripStyle::Cinema,
        FilmstripStyle::Instant,
        FilmstripStyle::Minimal,
    ];

    pub fn index(&self) -> usize {
        Self::ALL.iter().position(|s| s == self).unwrap_or(0)
    }

    pub fn from_index(ix: usize) -> Self {
        Self::ALL.get(ix).copied().unwrap_or_default()
    }
}

/// Card metadata for each style, in `FilmstripStyle::ALL` order.
pub static FILMSTRIP_STYLE_CARDS: [CardOption; 6] = [
    CardOption {
        title: "Colour Negative",
        description: "Orange C-41 base with amber edge print.",
        preview: CardPreview::Filmstrip(FilmstripStyle::ColorNegative),
    },
    CardOption {
        title: "Black & White",
        description: "Silver-grey stock; previews in monochrome.",
        preview: CardPreview::Filmstrip(FilmstripStyle::BlackAndWhite),
    },
    CardOption {
        title: "Slide",
        description: "Inky E-6 base with green edge print.",
        preview: CardPreview::Filmstrip(FilmstripStyle::Slide),
    },
    CardOption {
        title: "Cinema",
        description: "35mm motion picture: 4-perf, frame lines, key codes.",
        preview: CardPreview::Filmstrip(FilmstripStyle::Cinema),
    },
    CardOption {
        title: "Instant",
        description: "Prints with white borders on a dark desk.",
        preview: CardPreview::Filmstrip(FilmstripStyle::Instant),
    },
    CardOption {
        title: "Minimal",
        description: "Clean rounded thumbnails that match the app.",
        preview: CardPreview::Filmstrip(FilmstripStyle::Minimal),
    },
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DevelopPreferences {
    pub preview_quality: PreviewQuality,
    /// What Develop shows the photo against.
    pub viewer_background: LoupeBackground,
    /// Open Develop's tools column (Navigator, Presets, Snapshots, History)
    /// expanded instead of collapsed.
    pub tools_expanded_on_startup: bool,
    /// The editing panel's section order, by `DevelopSection::key`; empty
    /// for the default. See `DevelopSection::arrange`.
    pub section_order: Vec<String>,
    /// Hovering a preset, or a step in the History panel, shows the
    /// photo's look there before it's applied or stepped to.
    pub preset_hover_preview: bool,
    /// The first time a RAW photo is opened in Develop, start it from the
    /// camera's own colour look (taken from the JPEG preview in the file).
    /// Off unless the user turns it on: nothing is adjusted for them. The
    /// saved key is new, so the earlier default of "on" isn't carried over.
    #[serde(rename = "start_from_camera_look")]
    pub camera_look_on_open: bool,
    /// ...and with lens corrections: the lens profile when the lens is
    /// known, otherwise the corrections the camera applied.
    #[serde(rename = "start_with_lens_corrections")]
    pub camera_lens_on_open: bool,
    /// The ICC profile (a printer's, usually) last loaded for soft-proofing.
    pub proof_profile: Option<std::path::PathBuf>,
    /// A folder of Lensfun XML files to read lens profiles from, besides
    /// the places Lensfun installs itself.
    pub lens_db_folder: Option<std::path::PathBuf>,
    /// The parametric tone curve shows a draggable point per band. The
    /// line itself can be dragged either way.
    pub parametric_points: bool,
    /// The content-aware remove tool (paint over an object to fill it in).
    pub remove_tool: bool,
    /// The Lens Blur section in the editing panel.
    pub lens_blur_section: bool,
    /// The colour "Show mask" paints a mask in.
    pub mask_overlay: MaskOverlayColor,
}

impl Default for DevelopPreferences {
    fn default() -> Self {
        Self {
            preview_quality: PreviewQuality::default(),
            viewer_background: LoupeBackground::Theme,
            tools_expanded_on_startup: true,
            section_order: Vec::new(),
            preset_hover_preview: true,
            camera_look_on_open: false,
            camera_lens_on_open: false,
            proof_profile: None,
            lens_db_folder: None,
            parametric_points: true,
            remove_tool: true,
            lens_blur_section: true,
            mask_overlay: MaskOverlayColor::default(),
        }
    }
}

/// The colour a mask is shown in over the photo. Red suits most photos;
/// on a red subject, or a green field, another stands out better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MaskOverlayColor {
    #[default]
    Red,
    Green,
    Blue,
    Yellow,
    Magenta,
    White,
}

impl MaskOverlayColor {
    pub const ALL: [MaskOverlayColor; 6] = [
        MaskOverlayColor::Red,
        MaskOverlayColor::Green,
        MaskOverlayColor::Blue,
        MaskOverlayColor::Yellow,
        MaskOverlayColor::Magenta,
        MaskOverlayColor::White,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            MaskOverlayColor::Red => "Red",
            MaskOverlayColor::Green => "Green",
            MaskOverlayColor::Blue => "Blue",
            MaskOverlayColor::Yellow => "Yellow",
            MaskOverlayColor::Magenta => "Magenta",
            MaskOverlayColor::White => "White",
        }
    }

    /// The colour as sRGB.
    pub fn rgb(&self) -> [u8; 3] {
        match self {
            MaskOverlayColor::Red => [255, 40, 40],
            MaskOverlayColor::Green => [40, 230, 70],
            MaskOverlayColor::Blue => [50, 110, 255],
            MaskOverlayColor::Yellow => [255, 220, 30],
            MaskOverlayColor::Magenta => [240, 40, 220],
            MaskOverlayColor::White => [255, 255, 255],
        }
    }
}

/// How large the decoded "smart preview" used while editing is. Bigger is
/// sharper but makes every slider drag slower.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PreviewQuality {
    Fast,
    #[default]
    Balanced,
    High,
}

impl PreviewQuality {
    pub fn max_edge(&self) -> u32 {
        match self {
            PreviewQuality::Fast => 1024,
            PreviewQuality::Balanced => 2048,
            PreviewQuality::High => 4096,
        }
    }
}

// --- Registry -----------------------------------------------------------------

/// A top-level entry in the Settings window's sidebar.
pub struct SettingsPage {
    pub title: &'static str,
    pub sections: &'static [SettingsSection],
}

/// A titled group of related settings within a page.
pub struct SettingsSection {
    pub title: &'static str,
    pub items: &'static [SettingItem],
}

/// One user-facing option: what it's called, what it does, and which
/// control edits it.
pub struct SettingItem {
    pub label: &'static str,
    pub description: &'static str,
    pub control: SettingControl,
}

/// The kind of control used to edit a setting. Accessors are plain function
/// pointers so the whole registry can live in a `static`.
pub enum SettingControl {
    Toggle {
        get: fn(&Settings) -> bool,
        set: fn(&mut Settings, bool),
    },
    /// Pick one of a fixed set of options, addressed by index.
    Choice {
        options: &'static [&'static str],
        get: fn(&Settings) -> usize,
        set: fn(&mut Settings, usize),
    },
    /// An integer value edited with −/+ steppers, clamped to `min..=max`.
    Stepper {
        min: i64,
        max: i64,
        step: i64,
        /// Shown after the value, e.g. "px". Empty for none.
        unit: &'static str,
        get: fn(&Settings) -> i64,
        set: fn(&mut Settings, i64),
    },
    /// A line of text, edited in place.
    Text {
        /// Shown while it's empty.
        placeholder: &'static str,
        get: fn(&Settings) -> String,
        set: fn(&mut Settings, String),
    },
    /// Pick one of several options shown as large cards with a visual
    /// preview. The row's label and description sit above the cards.
    Cards {
        options: &'static [CardOption],
        get: fn(&Settings) -> usize,
        set: fn(&mut Settings, usize),
    },
}

/// One option in a [`SettingControl::Cards`] picker.
pub struct CardOption {
    pub title: &'static str,
    pub description: &'static str,
    pub preview: CardPreview,
}

/// What a card's preview illustrates. The UI decides how to draw each kind,
/// keeping this crate free of any rendering code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardPreview {
    Layout(LayoutPreset),
    Filmstrip(FilmstripStyle),
    Grid(GridStyle),
}

pub static SETTINGS_PAGES: &[SettingsPage] = &[
    SettingsPage {
        title: "Appearance",
        sections: &[
            SettingsSection {
                title: "Theme",
                items: &[
                    SettingItem {
                        label: "Colour theme",
                        description: "The overall look of the app.",
                        control: SettingControl::Choice {
                            options: &["Dark", "Midnight", "Graphite", "Light"],
                            get: |s| s.appearance.theme.index(),
                            set: |s, ix| s.appearance.theme = AppTheme::from_index(ix),
                        },
                    },
                    SettingItem {
                        label: "Accent colour",
                        description: "Highlights, selections and active controls.",
                        control: SettingControl::Choice {
                            options: &["Blue", "Teal", "Green", "Orange", "Pink", "Purple"],
                            get: |s| s.appearance.accent.index(),
                            set: |s, ix| s.appearance.accent = AccentColor::from_index(ix),
                        },
                    },
                ],
            },
            SettingsSection {
                title: "Size",
                items: &[SettingItem {
                    label: "Interface scale",
                    description: "Make text and controls larger (for high-resolution or far-away \
                                  screens) or smaller. Photos keep their size.",
                    control: SettingControl::Stepper {
                        min: 90,
                        max: 130,
                        step: 5,
                        unit: "%",
                        get: |s| s.appearance.ui_scale as i64,
                        set: |s, v| s.appearance.ui_scale = v.clamp(90, 130) as u16,
                    },
                }],
            },
            SettingsSection {
                title: "Notifications",
                items: &[
                    SettingItem {
                        label: "Pop-up notifications",
                        description: "Show confirmations and problems in the corner of the window \
                                      for a few seconds, with Undo where it applies. They always \
                                      appear in the status bar too.",
                        control: SettingControl::Toggle {
                            get: |s| s.appearance.notifications,
                            set: |s, v| s.appearance.notifications = v,
                        },
                    },
                    SettingItem {
                        label: "Command palette",
                        description: "Press \u{2318}K (Ctrl+K on Windows and Linux) to find and \
                                      run any command by typing its name.",
                        control: SettingControl::Toggle {
                            get: |s| s.appearance.command_palette,
                            set: |s, v| s.appearance.command_palette = v,
                        },
                    },
                    SettingItem {
                        label: "Keyboard shortcut sheet",
                        description: "Press ? to see every keyboard shortcut, grouped.",
                        control: SettingControl::Toggle {
                            get: |s| s.appearance.shortcut_sheet,
                            set: |s, v| s.appearance.shortcut_sheet = v,
                        },
                    },
                    SettingItem {
                        label: "Background activity",
                        description: "Show what's running in the background (imports, exports, \
                                      preview updates, culling measurements) with its progress \
                                      in the status bar. Click it to see every job.",
                        control: SettingControl::Toggle {
                            get: |s| s.appearance.activity_indicator,
                            set: |s, v| s.appearance.activity_indicator = v,
                        },
                    },
                ],
            },
            SettingsSection {
                title: "Contrast",
                items: &[SettingItem {
                    label: "Interface contrast",
                    description: "How strongly panels, controls and text stand apart. \
                                  50 is the standard look.",
                    control: SettingControl::Stepper {
                        min: 0,
                        max: 100,
                        step: 5,
                        unit: "",
                        get: |s| s.appearance.contrast as i64,
                        set: |s, v| s.appearance.contrast = v.clamp(0, 100) as u8,
                    },
                }],
            },
        ],
    },
    SettingsPage {
        title: "Library",
        sections: &[SettingsSection {
            title: "View",
            items: &[
                SettingItem {
                    label: "Startup view",
                    description: "What the center of the Library shows when the app opens.",
                    control: SettingControl::Choice {
                        options: &["Loupe", "Grid"],
                        get: |s| s.library.startup_view as usize,
                        set: |s, ix| {
                            s.library.startup_view = if ix == 0 {
                                StartupView::Loupe
                            } else {
                                StartupView::Grid
                            }
                        },
                    },
                },
                SettingItem {
                    label: "Auto-advance",
                    description: "After flagging or rating a photo, jump to the next one.",
                    control: SettingControl::Toggle {
                        get: |s| s.library.auto_advance,
                        set: |s, v| s.library.auto_advance = v,
                    },
                },
            ],
        },
        SettingsSection {
            title: "Storage",
            items: &[SettingItem {
                label: "Preview cache size",
                description: "Disk space for thumbnails and previews. Past this, the ones \
                              used least recently are deleted (full-size previews first); \
                              they are made again when needed.",
                control: SettingControl::Stepper {
                    min: CACHE_LIMIT_GB_MIN as i64,
                    max: CACHE_LIMIT_GB_MAX as i64,
                    step: 1,
                    unit: " GB",
                    get: |s| s.library.cache_limit_gb as i64,
                    set: |s, v| s.library.cache_limit_gb = v as u32,
                },
            }],
        }],
    },
    SettingsPage {
        title: "Culling",
        sections: &[
            SettingsSection {
                title: "Suggestions",
                items: &[
                    SettingItem {
                        label: "Smart culling",
                        description: "Measure how sharp each photo is and suggest the best \
                                      frame of each burst. Measuring happens in the \
                                      background, once per photo.",
                        control: SettingControl::Toggle {
                            get: |s| s.culling.enabled,
                            set: |s, v| s.culling.enabled = v,
                        },
                    },
                    SettingItem {
                        label: "Best of burst badges",
                        description: "Mark the sharpest frame of each burst with BEST.",
                        control: SettingControl::Toggle {
                            get: |s| s.culling.show_best,
                            set: |s, v| s.culling.show_best = v,
                        },
                    },
                    SettingItem {
                        label: "Soft photo badges",
                        description: "Mark photos that are probably out of focus or blurred \
                                      with SOFT.",
                        control: SettingControl::Toggle {
                            get: |s| s.culling.show_soft,
                            set: |s, v| s.culling.show_soft = v,
                        },
                    },
                    SettingItem {
                        label: "Exposure badges",
                        description: "Mark photos that are probably underexposed (DARK) or \
                                      overexposed (BRIGHT), measured on their thumbnails.",
                        control: SettingControl::Toggle {
                            get: |s| s.culling.show_exposure,
                            set: |s, v| s.culling.show_exposure = v,
                        },
                    },
                    SettingItem {
                        label: "Detect bursts",
                        description: "Treat look-alike frames shot within 2 seconds as a \
                                      burst. Stacks always count as one.",
                        control: SettingControl::Toggle {
                            get: |s| s.culling.detect_bursts,
                            set: |s, v| s.culling.detect_bursts = v,
                        },
                    },
                ],
            },
            SettingsSection {
                title: "Full-screen cull (Shift+F)",
                items: &[
                    SettingItem {
                        label: "Auto-advance",
                        description: "After picking, rejecting or rating, move to the next \
                                      photo.",
                        control: SettingControl::Toggle {
                            get: |s| s.culling.auto_advance,
                            set: |s, v| s.culling.auto_advance = v,
                        },
                    },
                    SettingItem {
                        label: "Use the whole screen",
                        description: "Make the window full screen while culling.",
                        control: SettingControl::Toggle {
                            get: |s| s.culling.full_screen,
                            set: |s, v| s.culling.full_screen = v,
                        },
                    },
                ],
            },
        ],
    },
    SettingsPage {
        title: "Export",
        sections: &[
            SettingsSection {
                title: "Presets",
                items: &[SettingItem {
                    label: "Export presets",
                    description: "Show saved export setups (Web, Instagram, Client proofs, \
                                  your own) at the top of the Export panel.",
                    control: SettingControl::Toggle {
                        get: |s| s.export.presets_enabled,
                        set: |s, v| s.export.presets_enabled = v,
                    },
                }],
            },
            SettingsSection {
                title: "Watermark",
                items: &[
                    SettingItem {
                        label: "Watermarks",
                        description: "Allow a text watermark on exported photos. Turn it on \
                                      per export in the Export panel (or in a preset).",
                        control: SettingControl::Toggle {
                            get: |s| s.export.watermark_enabled,
                            set: |s, v| s.export.watermark_enabled = v,
                        },
                    },
                    SettingItem {
                        label: "Text",
                        description: "What the watermark says.",
                        control: SettingControl::Text {
                            placeholder: "\u{00A9} Your Name",
                            get: |s| s.export.watermark.text.clone(),
                            set: |s, v| s.export.watermark.text = v,
                        },
                    },
                    SettingItem {
                        label: "Position",
                        description: "Where on the photo it goes.",
                        control: SettingControl::Choice {
                            options: &["Bottom right", "Bottom left", "Top right", "Top left", "Centre"],
                            get: |s| s.export.watermark.position.index(),
                            set: |s, ix| {
                                s.export.watermark.position = crate::WatermarkPosition::from_index(ix)
                            },
                        },
                    },
                    SettingItem {
                        label: "Size",
                        description: "Text height, as a percentage of the photo's long edge.",
                        control: SettingControl::Stepper {
                            min: 1,
                            max: 15,
                            step: 1,
                            unit: "%",
                            get: |s| s.export.watermark.size as i64,
                            set: |s, v| s.export.watermark.size = v.clamp(1, 15) as u8,
                        },
                    },
                    SettingItem {
                        label: "Opacity",
                        description: "How solid the text is.",
                        control: SettingControl::Stepper {
                            min: 10,
                            max: 100,
                            step: 10,
                            unit: "%",
                            get: |s| s.export.watermark.opacity as i64,
                            set: |s, v| s.export.watermark.opacity = v.clamp(10, 100) as u8,
                        },
                    },
                    SettingItem {
                        label: "Colour",
                        description: "White suits most photos; black suits bright ones.",
                        control: SettingControl::Choice {
                            options: &["White", "Black"],
                            get: |s| usize::from(!s.export.watermark.white),
                            set: |s, ix| s.export.watermark.white = ix == 0,
                        },
                    },
                ],
            },
        ],
    },
    SettingsPage {
        title: "Sidecars (XMP)",
        sections: &[SettingsSection {
            title: "XMP sidecar files",
            items: &[
                SettingItem {
                    label: "Write sidecars",
                    description: "Keep a small .xmp file next to each photo with its rating, \
                                  reject flag, colour label, keywords and metadata, so other \
                                  apps can read them and they survive a lost catalog. \
                                  Sidecars made by other apps are never overwritten.",
                    control: SettingControl::Toggle {
                        get: |s| s.sidecars.write,
                        set: |s, v| s.sidecars.write = v,
                    },
                },
                SettingItem {
                    label: "Include edits",
                    description: "Also store the edits: the basic tone sliders in the form \
                                  Lightroom reads, and this app's full settings.",
                    control: SettingControl::Toggle {
                        get: |s| s.sidecars.include_edits,
                        set: |s, v| s.sidecars.include_edits = v,
                    },
                },
                SettingItem {
                    label: "Read sidecars on import",
                    description: "When importing photos that are new to the catalog, take \
                                  their rating, label, keywords and metadata (and edits made \
                                  here) from existing sidecars.",
                    control: SettingControl::Toggle {
                        get: |s| s.sidecars.read_on_import,
                        set: |s, v| s.sidecars.read_on_import = v,
                    },
                },
            ],
        }],
    },
    SettingsPage {
        title: "Grid",
        sections: &[
            SettingsSection {
                title: "Cards",
                items: &[SettingItem {
                    label: "Card style",
                    description: "How much each card shows around its photo. \
                                  Cycle through these anytime with J.",
                    control: SettingControl::Cards {
                        options: &GRID_STYLE_CARDS,
                        get: |s| s.grid.style.index(),
                        set: |s, ix| s.grid.style = GridStyle::from_index(ix),
                    },
                }],
            },
            SettingsSection {
                title: "Thumbnails",
                items: &[
                    SettingItem {
                        label: "Thumbnail size",
                        description: "Width of each card; the number of columns follows.",
                        control: SettingControl::Stepper {
                            min: GRID_CARD_MIN as i64,
                            max: GRID_CARD_MAX as i64,
                            step: GRID_CARD_STEP as i64,
                            unit: " px",
                            get: |s| s.library.grid_card_size as i64,
                            set: |s, v| s.library.grid_card_size = v as u32,
                        },
                    },
                    SettingItem {
                        label: "Shape",
                        description: "Proportions of the thumbnail area.",
                        control: SettingControl::Choice {
                            options: &["4:3", "3:2", "Square"],
                            get: |s| s.grid.aspect as usize,
                            set: |s, ix| {
                                s.grid.aspect = match ix {
                                    1 => GridAspect::Classic,
                                    2 => GridAspect::Square,
                                    _ => GridAspect::Landscape,
                                }
                            },
                        },
                    },
                    SettingItem {
                        label: "Crop to fill",
                        description: "Fill the whole thumbnail area, trimming the photo's edges.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.crop_to_fill,
                            set: |s, v| s.grid.crop_to_fill = v,
                        },
                    },
                    SettingItem {
                        label: "Spacing",
                        description: "Gap between cards.",
                        control: SettingControl::Choice {
                            options: &["Tight", "Normal", "Roomy"],
                            get: |s| s.grid.spacing as usize,
                            set: |s, ix| {
                                s.grid.spacing = match ix {
                                    0 => GridSpacing::Tight,
                                    2 => GridSpacing::Roomy,
                                    _ => GridSpacing::Normal,
                                }
                            },
                        },
                    },
                ],
            },
            SettingsSection {
                title: "Top strip",
                items: &[
                    SettingItem {
                        label: "Rating",
                        description: "The stars, which can be clicked to rate. Also in the Minimal style's corner badge.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.rating,
                            set: |s, v| s.grid.show.rating = v,
                        },
                    },
                    SettingItem {
                        label: "Flag",
                        description: "Picked or rejected. Also in the Minimal style's corner badge.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.flag,
                            set: |s, v| s.grid.show.flag = v,
                        },
                    },
                    SettingItem {
                        label: "Colour label",
                        description: "A dot in the label's colour. Also in the Minimal style's corner badge.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.label_dot,
                            set: |s, v| s.grid.show.label_dot = v,
                        },
                    },
                    SettingItem {
                        label: "Keyword count",
                        description: "How many keywords the photo has, as #3.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.keyword_count,
                            set: |s, v| s.grid.show.keyword_count = v,
                        },
                    },
                    SettingItem {
                        label: "Edited mark",
                        description: "A pencil on photos that have been edited.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.edited_mark,
                            set: |s, v| s.grid.show.edited_mark = v,
                        },
                    },
                ],
            },
            SettingsSection {
                title: "Under the photo",
                items: &[
                    SettingItem {
                        label: "Name",
                        description: "The photo's name (Detailed style).",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.name,
                            set: |s, v| s.grid.show.name = v,
                        },
                    },
                    SettingItem {
                        label: "Title instead of file name",
                        description: "Show the photo's title as its name when it has one.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.prefer_title,
                            set: |s, v| s.grid.show.prefer_title = v,
                        },
                    },
                    SettingItem {
                        label: "Capture date",
                        description: "When the photo was taken (Detailed style).",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.date,
                            set: |s, v| s.grid.show.date = v,
                        },
                    },
                    SettingItem {
                        label: "Camera",
                        description: "The camera it was taken with (Detailed style).",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.camera,
                            set: |s, v| s.grid.show.camera = v,
                        },
                    },
                    SettingItem {
                        label: "Pixel size",
                        description: "Width and height in pixels (Detailed style).",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.dimensions,
                            set: |s, v| s.grid.show.dimensions = v,
                        },
                    },
                ],
            },
            SettingsSection {
                title: "Over the photo",
                items: &[
                    SettingItem {
                        label: "Culling marks",
                        description: "BEST, SOFT, DARK and BRIGHT from smart culling.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.cull_marks,
                            set: |s, v| s.grid.show.cull_marks = v,
                        },
                    },
                    SettingItem {
                        label: "RAW / JPG tag",
                        description: "Which file of a RAW + JPEG pair a card is.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.file_type,
                            set: |s, v| s.grid.show.file_type = v,
                        },
                    },
                    SettingItem {
                        label: "Virtual copy name",
                        description: "The name of a virtual copy.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.copy_name,
                            set: |s, v| s.grid.show.copy_name = v,
                        },
                    },
                    SettingItem {
                        label: "Stack count",
                        description: "The size of a stack, and its expand / collapse toggle (also in the right-click menu).",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.stack_badge,
                            set: |s, v| s.grid.show.stack_badge = v,
                        },
                    },
                    SettingItem {
                        label: "RAW + JPEG toggle",
                        description: "Shows or hides the JPEG shot with a RAW (also in the right-click menu).",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.pair_badge,
                            set: |s, v| s.grid.show.pair_badge = v,
                        },
                    },
                    SettingItem {
                        label: "Marked for deletion",
                        description: "A red badge on photos marked to be deleted.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show.delete_mark,
                            set: |s, v| s.grid.show.delete_mark = v,
                        },
                    },
                ],
            },
            SettingsSection {
                title: "Behaviour",
                items: &[
                    SettingItem {
                        label: "Hover controls",
                        description: "Show pick, reject and rotate buttons over a hovered card.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.hover_controls,
                            set: |s, v| s.grid.hover_controls = v,
                        },
                    },
                    SettingItem {
                        label: "Colour label bar",
                        description: "Run a bar in the label's colour along the card's bottom edge.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.show_label_bar,
                            set: |s, v| s.grid.show_label_bar = v,
                        },
                    },
                    SettingItem {
                        label: "Dim rejected photos",
                        description: "Fade cards that are flagged as rejected.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.dim_rejected,
                            set: |s, v| s.grid.dim_rejected = v,
                        },
                    },
                    SettingItem {
                        label: "Info button",
                        description: "Show an \u{24D8} on each card; click it to see the photo's metadata.",
                        control: SettingControl::Toggle {
                            get: |s| s.grid.tooltips,
                            set: |s, v| s.grid.tooltips = v,
                        },
                    },
                ],
            },
        ],
    },
    SettingsPage {
        title: "Layout",
        sections: &[
            SettingsSection {
                title: "Before / After",
                items: &[SettingItem {
                    label: "Before / After bar",
                    description: "Show the bar under the photo in Develop and the Library loupe, \
                                  with the comparison views. Also switched by its button in the \
                                  right-hand rail. It shows anyway while a comparison is on.",
                    control: SettingControl::Toggle {
                        get: |s| s.layout.compare_bar,
                        set: |s, v| s.layout.compare_bar = v,
                    },
                }],
            },
            SettingsSection {
                title: "Panels",
                items: &[SettingItem {
                    label: "Arrangement",
                    description: "Where the Navigator and Inspector panels sit around the photo. \
                                  Cycle through these anytime with ⌘⇧L.",
                    control: SettingControl::Cards {
                        options: &LAYOUT_CARDS,
                        get: |s| s.layout.preset.index(),
                        set: |s, ix| s.layout.preset = LayoutPreset::from_index(ix),
                    },
                }],
            },
            SettingsSection {
                title: "Sizing",
                items: &[
                    SettingItem {
                        label: "Navigator width",
                        description: "Width of the Navigator panel when expanded.",
                        control: SettingControl::Stepper {
                            min: 200,
                            max: 420,
                            step: 20,
                            unit: "px",
                            get: |s| s.layout.navigator_width as i64,
                            set: |s, v| s.layout.navigator_width = v as u32,
                        },
                    },
                    SettingItem {
                        label: "Inspector width",
                        description: "Width of the Inspector and Develop panels when expanded.",
                        control: SettingControl::Stepper {
                            min: 220,
                            max: 440,
                            step: 20,
                            unit: "px",
                            get: |s| s.layout.inspector_width as i64,
                            set: |s, v| s.layout.inspector_width = v as u32,
                        },
                    },
                ],
            },
            SettingsSection {
                title: "Filmstrip",
                items: &[SettingItem {
                    label: "Filmstrip position",
                    description: "Run the filmstrip along the bottom or the top of the window.",
                    control: SettingControl::Choice {
                        options: &["Bottom", "Top"],
                        get: |s| s.layout.filmstrip_position as usize,
                        set: |s, ix| {
                            s.layout.filmstrip_position = if ix == 1 {
                                FilmstripPosition::Top
                            } else {
                                FilmstripPosition::Bottom
                            }
                        },
                    },
                }],
            },
            SettingsSection {
                title: "Startup",
                items: &[
                    SettingItem {
                        label: "Expand left dock on startup",
                        description: "Open the left-hand panels expanded instead of collapsed.",
                        control: SettingControl::Toggle {
                            get: |s| s.library.show_left_panel,
                            set: |s, v| s.library.show_left_panel = v,
                        },
                    },
                    SettingItem {
                        label: "Expand right dock on startup",
                        description: "Open the right-hand panels expanded instead of collapsed.",
                        control: SettingControl::Toggle {
                            get: |s| s.library.show_right_panel,
                            set: |s, v| s.library.show_right_panel = v,
                        },
                    },
                ],
            },
        ],
    },
    SettingsPage {
        title: "Folders",
        sections: &[SettingsSection {
            title: "Folder tree",
            items: &[
                SettingItem {
                    label: "Show photos",
                    description: "List photo files under each folder, not just subfolders.",
                    control: SettingControl::Toggle {
                        get: |s| s.folders.show_photos,
                        set: |s, v| s.folders.show_photos = v,
                    },
                },
                SettingItem {
                    label: "Show hidden items",
                    description: "Include files and folders whose names start with a dot.",
                    control: SettingControl::Toggle {
                        get: |s| s.folders.show_hidden,
                        set: |s, v| s.folders.show_hidden = v,
                    },
                },
                SettingItem {
                    label: "Tree height",
                    description: "Height of the folder tree in the Navigator.",
                    control: SettingControl::Stepper {
                        min: 160,
                        max: 640,
                        step: 40,
                        unit: "px",
                        get: |s| s.folders.tree_height as i64,
                        set: |s, v| s.folders.tree_height = v as u32,
                    },
                },
            ],
        }],
    },
    SettingsPage {
        title: "Filmstrip",
        sections: &[
            SettingsSection {
                title: "Look",
                items: &[SettingItem {
                    label: "Style",
                    description: "The filmstrip's look and feel.",
                    control: SettingControl::Cards {
                        options: &FILMSTRIP_STYLE_CARDS,
                        get: |s| s.filmstrip.style.index(),
                        set: |s, ix| s.filmstrip.style = FilmstripStyle::from_index(ix),
                    },
                }],
            },
            SettingsSection {
                title: "Appearance",
                items: &[
                    SettingItem {
                        label: "Show filmstrip on startup",
                        description: "Open the filmstrip expanded instead of collapsed.",
                        control: SettingControl::Toggle {
                            get: |s| s.filmstrip.show_on_startup,
                            set: |s, v| s.filmstrip.show_on_startup = v,
                        },
                    },
                    SettingItem {
                        label: "Star ratings",
                        description: "Print each photo's rating under its frame.",
                        control: SettingControl::Toggle {
                            get: |s| s.filmstrip.show_ratings,
                            set: |s, v| s.filmstrip.show_ratings = v,
                        },
                    },
                    SettingItem {
                        label: "Colour labels",
                        description: "Show the colour label bar and dot on each frame.",
                        control: SettingControl::Toggle {
                            get: |s| s.filmstrip.show_color_labels,
                            set: |s, v| s.filmstrip.show_color_labels = v,
                        },
                    },
                    SettingItem {
                        label: "Edge print",
                        description: "Show frame numbers and film stock along the film's edge.",
                        control: SettingControl::Toggle {
                            get: |s| s.filmstrip.show_edge_print,
                            set: |s, v| s.filmstrip.show_edge_print = v,
                        },
                    },
                ],
            },
        ],
    },
    SettingsPage {
        title: "Develop",
        sections: &[
            SettingsSection {
                title: "Tools column",
                items: &[SettingItem {
                    label: "Expand on startup",
                    description: "Open the Navigator, Presets, Snapshots and History column \
                                  expanded. It sits where the layout puts the Navigator.",
                    control: SettingControl::Toggle {
                        get: |s| s.develop.tools_expanded_on_startup,
                        set: |s, v| s.develop.tools_expanded_on_startup = v,
                    },
                }],
            },
            SettingsSection {
                title: "RAW photos",
                items: &[
                    SettingItem {
                        label: "Start from the camera's look",
                        description: "The first time a RAW photo is opened in Develop, match its \
                                      tone and colour to how the camera showed it (from the \
                                      preview in the file). One undo step; edits stay yours.",
                        control: SettingControl::Toggle {
                            get: |s| s.develop.camera_look_on_open,
                            set: |s, v| s.develop.camera_look_on_open = v,
                        },
                    },
                    SettingItem {
                        label: "Start with lens corrections",
                        description: "Also correct distortion and vignetting: from the lens \
                                      profile when the lens is known, otherwise as the camera \
                                      corrected it.",
                        control: SettingControl::Toggle {
                            get: |s| s.develop.camera_lens_on_open,
                            set: |s, v| s.develop.camera_lens_on_open = v,
                        },
                    },
                ],
            },
            SettingsSection {
                title: "Retouch",
                items: &[SettingItem {
                    label: "Content-aware remove",
                    description: "The Remove tool (Shift+Q): paint over an object and it's \
                                  filled in from around it. Off hides it from the tool strip \
                                  and the Retouch section.",
                    control: SettingControl::Toggle {
                        get: |s| s.develop.remove_tool,
                        set: |s, v| s.develop.remove_tool = v,
                    },
                }],
            },
            SettingsSection {
                title: "Effects",
                items: &[SettingItem {
                    label: "Lens Blur",
                    description: "A shallow-depth-of-field look: the focus stays sharp, the rest \
                                  blurs like a fast lens with bokeh. Off hides the section; photos \
                                  already blurred keep their blur.",
                    control: SettingControl::Toggle {
                        get: |s| s.develop.lens_blur_section,
                        set: |s, v| s.develop.lens_blur_section = v,
                    },
                }],
            },
            SettingsSection {
                title: "Tone curve",
                items: &[SettingItem {
                    label: "Points on the parametric curve",
                    description: "Show a point for each band (shadows, darks, lights, \
                                  highlights) to drag. Without them, drag the line itself: \
                                  up or down anywhere in a band moves that band.",
                    control: SettingControl::Toggle {
                        get: |s| s.develop.parametric_points,
                        set: |s, v| s.develop.parametric_points = v,
                    },
                }],
            },
            SettingsSection {
                title: "Presets & History",
                items: &[SettingItem {
                    label: "Preview on hover",
                    description: "Show the photo's look while the pointer is over a preset, or \
                                  a step in the History panel; click either to use it.",
                    control: SettingControl::Toggle {
                        get: |s| s.develop.preset_hover_preview,
                        set: |s, v| s.develop.preset_hover_preview = v,
                    },
                }],
            },
            SettingsSection {
                title: "Performance",
                items: &[SettingItem {
                    label: "Preview quality",
                    description: "Size of the working preview while editing. Higher is sharper \
                              but makes sliders slower.",
                    control: SettingControl::Choice {
                        options: &["Fast (1024px)", "Balanced (2048px)", "High (4096px)"],
                        get: |s| s.develop.preview_quality as usize,
                        set: |s, ix| {
                            s.develop.preview_quality = match ix {
                                0 => PreviewQuality::Fast,
                                2 => PreviewQuality::High,
                                _ => PreviewQuality::Balanced,
                            }
                        },
                    },
                }],
            },
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_cards_match_styles_in_order() {
        for (ix, style) in GridStyle::ALL.iter().enumerate() {
            assert_eq!(style.index(), ix);
            assert_eq!(GridStyle::from_index(ix), *style);
            assert_eq!(GRID_STYLE_CARDS[ix].preview, CardPreview::Grid(*style));
        }
        assert_eq!(GridStyle::Bare.next(), GridStyle::Detailed);
    }

    #[test]
    fn layout_cards_match_presets_in_order() {
        for (ix, preset) in LayoutPreset::ALL.iter().enumerate() {
            assert_eq!(preset.index(), ix);
            assert_eq!(LayoutPreset::from_index(ix), *preset);
            assert_eq!(LAYOUT_CARDS[ix].preview, CardPreview::Layout(*preset));
        }
    }

    #[test]
    fn every_preset_places_each_panel_at_most_once() {
        for preset in LayoutPreset::ALL {
            let a = preset.arrangement();
            for kind in [PanelKind::Navigator, PanelKind::Inspector] {
                let n = a.left.iter().chain(a.right).filter(|k| **k == kind).count();
                assert!(n <= 1, "{preset:?} places {kind:?} {n} times");
            }
        }
    }

    #[test]
    fn filmstrip_style_cards_match_styles_in_order() {
        for (ix, style) in FilmstripStyle::ALL.iter().enumerate() {
            assert_eq!(style.index(), ix);
            assert_eq!(FilmstripStyle::from_index(ix), *style);
            assert_eq!(
                FILMSTRIP_STYLE_CARDS[ix].preview,
                CardPreview::Filmstrip(*style)
            );
        }
    }

    #[test]
    fn next_cycles_through_every_preset() {
        let mut seen = vec![LayoutPreset::default()];
        let mut p = LayoutPreset::default().next();
        while p != LayoutPreset::default() {
            seen.push(p);
            p = p.next();
        }
        assert_eq!(seen.len(), LayoutPreset::ALL.len());
    }
}
