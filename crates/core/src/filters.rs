//! Facet filters beyond flag and rating: colour label, camera, lens, file
//! type, year, ISO and focal-length bands, orientation, sharpness, capture
//! date, missing metadata, edited state, and text search.
//! Each facet is single-choice; all active facets must match.

use serde::{Deserialize, Serialize};

use crate::{
    asset::Asset,
    color_label::ColorLabel,
    filter_kinds::{DateRange, MissingField, SharpnessBand},
    sections::DevelopSection,
};

/// Sensitivity bands, since exact ISO values are too many to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IsoBand {
    /// ISO 400 and below.
    Low,
    /// 401 to 1600.
    Medium,
    /// 1601 to 6400.
    High,
    /// Above 6400.
    Extreme,
}

impl IsoBand {
    pub const ALL: [IsoBand; 4] = [
        IsoBand::Low,
        IsoBand::Medium,
        IsoBand::High,
        IsoBand::Extreme,
    ];

    pub fn of(iso: u32) -> Option<Self> {
        match iso {
            0 => None,
            1..=400 => Some(IsoBand::Low),
            401..=1600 => Some(IsoBand::Medium),
            1601..=6400 => Some(IsoBand::High),
            _ => Some(IsoBand::Extreme),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            IsoBand::Low => "ISO \u{2264} 400",
            IsoBand::Medium => "ISO 401\u{2013}1600",
            IsoBand::High => "ISO 1601\u{2013}6400",
            IsoBand::Extreme => "ISO > 6400",
        }
    }
}

/// Focal-length bands (as marked on the lens, not 35mm-equivalent).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FocalBand {
    /// Under 35 mm.
    Wide,
    /// 35 to 85 mm.
    Standard,
    /// Over 85 mm.
    Tele,
}

impl FocalBand {
    pub const ALL: [FocalBand; 3] = [FocalBand::Wide, FocalBand::Standard, FocalBand::Tele];

    pub fn of(focal_mm: f32) -> Option<Self> {
        if focal_mm <= 0.0 {
            None
        } else if focal_mm < 35.0 {
            Some(FocalBand::Wide)
        } else if focal_mm <= 85.0 {
            Some(FocalBand::Standard)
        } else {
            Some(FocalBand::Tele)
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            FocalBand::Wide => "Wide \u{00B7} under 35 mm",
            FocalBand::Standard => "Standard \u{00B7} 35\u{2013}85 mm",
            FocalBand::Tele => "Telephoto \u{00B7} over 85 mm",
        }
    }
}

/// The shape of a photo as shown: after its rotation and crop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PhotoOrientation {
    Landscape,
    Vertical,
    Square,
}

impl PhotoOrientation {
    pub const ALL: [PhotoOrientation; 3] = [
        PhotoOrientation::Landscape,
        PhotoOrientation::Vertical,
        PhotoOrientation::Square,
    ];

    /// `None` until the photo's size is known. The recorded size already has
    /// the EXIF orientation and library rotation applied. Sides within 1% of
    /// each other count as square, so a rounded 1:1 crop does too.
    pub fn of(asset: &Asset) -> Option<Self> {
        if asset.width == 0 || asset.height == 0 {
            return None;
        }
        // A switched-off crop doesn't count. (Not `effective()`, which copies
        // every setting: this runs for each photo whenever the panel draws.)
        let (_, _, crop_w, crop_h) = if asset.develop.is_section_enabled(DevelopSection::Crop) {
            asset.develop.crop.rect
        } else {
            (0.0, 0.0, 1.0, 1.0)
        };
        let width = asset.width as f32 * crop_w;
        let height = asset.height as f32 * crop_h;
        Some(if (width - height).abs() <= width.max(height) * 0.01 {
            PhotoOrientation::Square
        } else if width > height {
            PhotoOrientation::Landscape
        } else {
            PhotoOrientation::Vertical
        })
    }

    pub fn label(&self) -> &'static str {
        match self {
            PhotoOrientation::Landscape => "Landscape",
            PhotoOrientation::Vertical => "Vertical",
            PhotoOrientation::Square => "Square",
        }
    }
}

/// The independent parts of a [`FilterSet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facet {
    Label,
    Camera,
    Lens,
    Kind,
    Year,
    Iso,
    Focal,
    Orientation,
    Sharpness,
    Date,
    Missing,
    Edited,
    Marked,
    Keyword,
    Search,
}

impl Facet {
    /// Text search last: it is the slowest to check.
    pub const ALL: [Facet; 15] = [
        Facet::Label,
        Facet::Camera,
        Facet::Lens,
        Facet::Kind,
        Facet::Year,
        Facet::Iso,
        Facet::Focal,
        Facet::Orientation,
        Facet::Sharpness,
        Facet::Date,
        Facet::Missing,
        Facet::Edited,
        Facet::Marked,
        Facet::Keyword,
        Facet::Search,
    ];
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterSet {
    /// `Some(ColorLabel::None)` means "no label".
    pub label: Option<ColorLabel>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    /// Upper-case file extension, e.g. `"DNG"`.
    pub kind: Option<String>,
    pub year: Option<i32>,
    pub iso: Option<IsoBand>,
    pub focal: Option<FocalBand>,
    /// Defaulted (like the next three) so smart collections saved before
    /// it existed still load.
    #[serde(default)]
    pub orientation: Option<PhotoOrientation>,
    #[serde(default)]
    pub sharpness: Option<SharpnessBand>,
    #[serde(default)]
    pub date: Option<DateRange>,
    #[serde(default)]
    pub missing: Option<MissingField>,
    /// `Some(true)` = has Develop edits, `Some(false)` = untouched.
    pub edited: Option<bool>,
    /// `Some(true)` = only photos marked for deletion, `Some(false)` = only
    /// those that are not.
    pub marked: Option<bool>,
    /// One keyword that every visible photo must carry (matched
    /// case-insensitively).
    pub keyword: Option<String>,
    /// Free text; every word must appear in the file name or in the photo's
    /// metadata (camera, lens, file type, title, caption, creator, copyright,
    /// keywords).
    pub search: String,
}

impl FilterSet {
    /// How many facets are narrowing the view (search counts as one).
    pub fn active_count(&self) -> usize {
        [
            self.label.is_some(),
            self.camera.is_some(),
            self.lens.is_some(),
            self.kind.is_some(),
            self.year.is_some(),
            self.iso.is_some(),
            self.focal.is_some(),
            self.orientation.is_some(),
            self.sharpness.is_some(),
            self.date.is_some(),
            self.missing.is_some(),
            self.edited.is_some(),
            self.marked.is_some(),
            self.keyword.is_some(),
            !self.search.trim().is_empty(),
        ]
        .into_iter()
        .filter(|on| *on)
        .count()
    }

    pub fn is_active(&self) -> bool {
        self.active_count() > 0
    }

    /// Whether any facet other than text search is set.
    pub fn has_facets(&self) -> bool {
        self.active_count() - usize::from(!self.search.trim().is_empty()) > 0
    }

    pub fn matches(&self, asset: &Asset) -> bool {
        Facet::ALL.into_iter().all(|facet| self.passes(facet, asset))
    }

    /// Whether `asset` satisfies this one facet (an unset one always is).
    pub fn passes(&self, facet: Facet, asset: &Asset) -> bool {
        match facet {
            Facet::Label => {
                if let Some(label) = self.label {
                    if asset.color_label != label {
                        return false;
                    }
                }
            }
            Facet::Camera => {
                if let Some(camera) = &self.camera {
                    if &asset.meta.camera != camera {
                        return false;
                    }
                }
            }
            Facet::Lens => {
                if let Some(lens) = &self.lens {
                    if &asset.meta.lens != lens {
                        return false;
                    }
                }
            }
            Facet::Kind => {
                if let Some(kind) = &self.kind {
                    if !asset.kind().eq_ignore_ascii_case(kind) {
                        return false;
                    }
                }
            }
            Facet::Year => {
                if let Some(year) = self.year {
                    if asset.meta.year() != Some(year) {
                        return false;
                    }
                }
            }
            Facet::Iso => {
                if let Some(band) = self.iso {
                    if IsoBand::of(asset.meta.iso) != Some(band) {
                        return false;
                    }
                }
            }
            Facet::Focal => {
                if let Some(band) = self.focal {
                    if FocalBand::of(asset.meta.focal_mm) != Some(band) {
                        return false;
                    }
                }
            }
            Facet::Orientation => {
                if let Some(orientation) = self.orientation {
                    if PhotoOrientation::of(asset) != Some(orientation) {
                        return false;
                    }
                }
            }
            Facet::Sharpness => {
                if let Some(band) = self.sharpness {
                    if SharpnessBand::of(asset) != band {
                        return false;
                    }
                }
            }
            Facet::Date => {
                if let Some(date) = self.date {
                    if !date.contains(asset.meta.captured) {
                        return false;
                    }
                }
            }
            Facet::Missing => {
                if let Some(field) = self.missing {
                    if !field.is_missing(asset) {
                        return false;
                    }
                }
            }
            Facet::Edited => {
                if let Some(edited) = self.edited {
                    if asset.develop.is_edited() != edited {
                        return false;
                    }
                }
            }
            Facet::Marked => {
                if let Some(marked) = self.marked {
                    if asset.marked_delete != marked {
                        return false;
                    }
                }
            }
            Facet::Keyword => {
                if let Some(keyword) = &self.keyword {
                    if !asset
                        .keywords
                        .iter()
                        .any(|k| k.eq_ignore_ascii_case(keyword))
                    {
                        return false;
                    }
                }
            }
            Facet::Search => {
                let query = self.search.trim();
                if !query.is_empty() {
                    let haystack = format!(
                        "{} {} {} {} {} {} {} {} {}",
                        asset.file_name(),
                        asset.meta.camera,
                        asset.meta.lens,
                        asset.kind(),
                        asset.title,
                        asset.caption,
                        asset.creator,
                        asset.copyright,
                        asset.keywords.join(" ")
                    )
                    .to_lowercase();
                    if !query
                        .to_lowercase()
                        .split_whitespace()
                        .all(|word| haystack.contains(word))
                    {
                        return false;
                    }
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn the_marked_for_deletion_filter_selects_only_marked_photos() {
        let plain = Asset::new(1, PathBuf::from("/photos/a.jpg"));
        let mut marked = Asset::new(2, PathBuf::from("/photos/b.jpg"));
        marked.marked_delete = true;

        let only_marked = FilterSet {
            marked: Some(true),
            ..Default::default()
        };
        assert!(only_marked.is_active());
        assert!(only_marked.matches(&marked));
        assert!(!only_marked.matches(&plain));

        let not_marked = FilterSet {
            marked: Some(false),
            ..Default::default()
        };
        assert!(not_marked.matches(&plain) && !not_marked.matches(&marked));
        assert!(FilterSet::default().matches(&marked));
    }

    fn sized(width: u32, height: u32) -> Asset {
        let mut asset = Asset::new(1, PathBuf::from("/photos/a.jpg"));
        (asset.width, asset.height) = (width, height);
        asset
    }

    #[test]
    fn the_orientation_filter_selects_by_shape() {
        let photos = [sized(6000, 4000), sized(4000, 6000), sized(4000, 4001)];
        for (i, orientation) in PhotoOrientation::ALL.into_iter().enumerate() {
            let filter = FilterSet {
                orientation: Some(orientation),
                ..Default::default()
            };
            assert!(filter.has_facets());
            for (j, photo) in photos.iter().enumerate() {
                assert_eq!(filter.matches(photo), i == j);
            }
            // A photo whose size isn't known yet has no orientation.
            assert!(!filter.matches(&sized(0, 0)));
        }
        assert!(FilterSet::default().matches(&sized(0, 0)));
    }

    #[test]
    fn orientation_follows_the_crop() {
        let mut photo = sized(6000, 4000);
        photo.develop.crop.rect = (0.0, 0.0, 0.25, 1.0);
        assert_eq!(PhotoOrientation::of(&photo), Some(PhotoOrientation::Vertical));
    }

    #[test]
    fn filters_saved_before_newer_facets_still_load() {
        let mut saved = serde_json::to_value(FilterSet::default()).unwrap();
        for field in ["orientation", "sharpness", "date", "missing"] {
            saved.as_object_mut().unwrap().remove(field);
        }
        let loaded: FilterSet = serde_json::from_value(saved).unwrap();
        assert_eq!(loaded, FilterSet::default());
    }

    #[test]
    fn marks_survive_a_state_round_trip() {
        let mut catalog = crate::Catalog::new(
            PathBuf::from("/photos"),
            vec![Asset::new(1, PathBuf::from("/photos/a.jpg"))],
        );
        let mut state = catalog.assets[0].state();
        state.marked_delete = true;
        catalog.restore_state(0, &state);
        assert!(catalog.assets[0].marked_delete);
        assert!(catalog.assets[0].state().marked_delete);
    }
}
