//! The choices of the sharpness, date and missing-metadata filters.

use std::sync::atomic::{AtomicI64, Ordering};

use serde::{Deserialize, Serialize};

use crate::{
    asset::Asset,
    culling::{SHARP_THRESHOLD, SOFT_THRESHOLD},
    zine_library::civil_date,
};

/// How sharp a photo is, from the score culling measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SharpnessBand {
    Soft,
    Fair,
    Sharp,
    /// Not measured (yet).
    Unmeasured,
}

impl SharpnessBand {
    pub const ALL: [SharpnessBand; 4] = [
        SharpnessBand::Soft,
        SharpnessBand::Fair,
        SharpnessBand::Sharp,
        SharpnessBand::Unmeasured,
    ];

    pub fn of(asset: &Asset) -> Self {
        match asset.sharpness {
            None => SharpnessBand::Unmeasured,
            Some(score) if score < SOFT_THRESHOLD => SharpnessBand::Soft,
            Some(score) if score < SHARP_THRESHOLD => SharpnessBand::Fair,
            Some(_) => SharpnessBand::Sharp,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            SharpnessBand::Soft => "Soft",
            SharpnessBand::Fair => "OK",
            SharpnessBand::Sharp => "Sharp",
            SharpnessBand::Unmeasured => "Not measured",
        }
    }
}

const DAY: i64 = 86_400;

/// Seconds the local clock is ahead of UTC. The model can't ask the system
/// itself, so the app sets it.
static UTC_OFFSET: AtomicI64 = AtomicI64::new(0);

pub fn set_utc_offset(seconds: i64) {
    UTC_OFFSET.store(seconds, Ordering::Relaxed);
}

/// Today's local date, as days since the epoch.
fn today() -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    (now + UTC_OFFSET.load(Ordering::Relaxed)).div_euclid(DAY)
}

/// When a photo was taken. The first three follow the calendar, so a smart
/// collection using one keeps up with the days.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DateRange {
    Today,
    /// Today and the six days before.
    Last7,
    /// Today and the 29 days before.
    Last30,
    Month { year: i32, month: u32 },
}

impl DateRange {
    pub const RECENT: [DateRange; 3] = [DateRange::Today, DateRange::Last7, DateRange::Last30];

    /// The month a capture time (0 = unknown) falls in.
    pub fn month_of(captured: i64) -> Option<Self> {
        (captured > 0).then(|| {
            let (year, month, _) = civil_date(captured);
            DateRange::Month { year, month }
        })
    }

    pub fn contains(&self, captured: i64) -> bool {
        self.contains_on(captured, today())
    }

    /// Capture times are the camera's local time, so they compare directly
    /// with the local date. Dates in the future are never recent.
    fn contains_on(&self, captured: i64, today: i64) -> bool {
        let days = match self {
            DateRange::Today => 1,
            DateRange::Last7 => 7,
            DateRange::Last30 => 30,
            DateRange::Month { .. } => return Self::month_of(captured) == Some(*self),
        };
        captured > 0 && (0..days).contains(&(today - captured.div_euclid(DAY)))
    }

    pub fn label(&self) -> String {
        const MONTHS: [&str; 12] = [
            "January", "February", "March", "April", "May", "June", "July", "August",
            "September", "October", "November", "December",
        ];
        match self {
            DateRange::Today => "Today".into(),
            DateRange::Last7 => "Last 7 days".into(),
            DateRange::Last30 => "Last 30 days".into(),
            DateRange::Month { year, month } => {
                let name = MONTHS.get((*month as usize).wrapping_sub(1)).unwrap_or(&"?");
                format!("{name} {year}")
            }
        }
    }
}

/// A descriptive field left empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MissingField {
    Keywords,
    Title,
    Caption,
    Creator,
    Copyright,
}

impl MissingField {
    pub const ALL: [MissingField; 5] = [
        MissingField::Keywords,
        MissingField::Title,
        MissingField::Caption,
        MissingField::Creator,
        MissingField::Copyright,
    ];

    pub fn is_missing(&self, asset: &Asset) -> bool {
        let text = match self {
            MissingField::Keywords => {
                return asset.keywords.iter().all(|k| k.trim().is_empty());
            }
            MissingField::Title => &asset.title,
            MissingField::Caption => &asset.caption,
            MissingField::Creator => &asset.creator,
            MissingField::Copyright => &asset.copyright,
        };
        text.trim().is_empty()
    }

    pub fn label(&self) -> &'static str {
        match self {
            MissingField::Keywords => "No keywords",
            MissingField::Title => "No title",
            MissingField::Caption => "No caption",
            MissingField::Creator => "No creator",
            MissingField::Copyright => "No copyright",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FilterSet;

    fn photo() -> Asset {
        Asset::new(1, "/photos/a.jpg".into())
    }

    #[test]
    fn sharpness_bands_meet_at_their_thresholds() {
        let mut asset = photo();
        for (score, band) in [
            (None, SharpnessBand::Unmeasured),
            (Some(0.0), SharpnessBand::Soft),
            (Some(SOFT_THRESHOLD), SharpnessBand::Fair),
            (Some(SHARP_THRESHOLD), SharpnessBand::Sharp),
        ] {
            asset.sharpness = score;
            for choice in SharpnessBand::ALL {
                let filter = FilterSet { sharpness: Some(choice), ..Default::default() };
                assert!(filter.has_facets());
                assert_eq!(filter.matches(&asset), choice == band);
            }
        }
    }

    #[test]
    fn recent_dates_count_calendar_days() {
        let today = 20_000;
        let at = |days_ago: i64, second: i64| (today - days_ago) * DAY + second;
        for (range, days) in DateRange::RECENT.into_iter().zip([1, 7, 30]) {
            assert!(range.contains_on(at(0, DAY - 1), today));
            assert!(range.contains_on(at(days - 1, 0), today));
            assert!(!range.contains_on(at(days, DAY - 1), today));
            assert!(!range.contains_on(at(-1, 0), today));
            assert!(!range.contains_on(0, today));
        }
    }

    #[test]
    fn months_match_their_own_photos() {
        let mut asset = photo();
        asset.meta.captured = 1_491_360_260; // 5 April 2017
        let month = DateRange::month_of(asset.meta.captured).unwrap();
        assert_eq!(month, DateRange::Month { year: 2017, month: 4 });
        assert_eq!(month.label(), "April 2017");
        let filter = FilterSet { date: Some(month), ..Default::default() };
        assert!(filter.has_facets() && filter.matches(&asset));
        asset.meta.captured += 30 * DAY;
        assert!(!filter.matches(&asset));
        asset.meta.captured = 0;
        assert!(!filter.matches(&asset));
    }

    #[test]
    fn missing_metadata_ignores_blank_text() {
        let mut asset = photo();
        let finds = |field, asset: &Asset| {
            let filter = FilterSet { missing: Some(field), ..Default::default() };
            assert!(filter.has_facets());
            filter.matches(asset)
        };
        asset.title = "  ".into();
        for field in MissingField::ALL {
            assert!(finds(field, &asset));
        }
        for text in [&mut asset.title, &mut asset.caption, &mut asset.creator, &mut asset.copyright] {
            *text = "x".into();
        }
        asset.keywords = vec!["x".into()];
        for field in MissingField::ALL {
            assert!(!finds(field, &asset));
        }
    }
}
