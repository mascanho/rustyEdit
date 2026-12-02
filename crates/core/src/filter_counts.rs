//! The number next to each filter choice: how many photos show once it is
//! chosen, with every other filter left as it is. The active choice of a
//! group therefore has exactly as many as the grid shows.

use crate::{
    asset::Asset,
    catalog::{Catalog, FilterMode, RatingFilter},
    filters::{Facet, FilterSet},
    DateRange,
};

const FLAG: usize = Facet::ALL.len();
const RATING: usize = FLAG + 1;
const GROUPS: usize = RATING + 1;

pub struct FilterCounts<'a> {
    catalog: &'a Catalog,
    /// For each group, the photos that pass all the other groups.
    candidates: [Vec<usize>; GROUPS],
}

impl<'a> FilterCounts<'a> {
    pub fn new(catalog: &'a Catalog) -> Self {
        let mut candidates: [Vec<usize>; GROUPS] = std::array::from_fn(|_| Vec::new());
        let filters = catalog.filters();
        for (ix, asset) in catalog.assets.iter().enumerate() {
            if !catalog.available(asset) {
                continue;
            }
            let mut failed = Facet::ALL
                .iter()
                .enumerate()
                .filter(|(_, facet)| !filters.passes(**facet, asset))
                .map(|(group, _)| group)
                .chain((!catalog.filter().matches(asset.flag)).then_some(FLAG))
                .chain((!catalog.rating_filter().matches(asset.rating)).then_some(RATING));
            match (failed.next(), failed.next()) {
                (None, _) => candidates.iter_mut().for_each(|list| list.push(ix)),
                (Some(only), None) => candidates[only].push(ix),
                _ => {}
            }
        }
        // Choosing a year drops a month of another year, so those photos
        // count as if no month were set.
        if let Some(DateRange::Month { year, .. }) = filters.date {
            let without_month = FilterSet { date: None, year: None, ..filters.clone() };
            let list = &mut candidates[Facet::Year as usize];
            list.extend(catalog.assets.iter().enumerate().filter_map(|(ix, asset)| {
                (asset.meta.year() != Some(year)
                    && catalog.available(asset)
                    && catalog.filter().matches(asset.flag)
                    && catalog.rating_filter().matches(asset.rating)
                    && without_month.matches(asset))
                .then_some(ix)
            }));
            list.sort_unstable();
            list.dedup();
        }
        Self { catalog, candidates }
    }

    fn count_in(&self, group: usize, choice: impl Fn(&Asset) -> bool) -> usize {
        self.catalog.shown_of(
            self.candidates[group]
                .iter()
                .copied()
                .filter(|&ix| choice(&self.catalog.assets[ix]))
                .collect(),
        )
    }

    /// Photos showing if `facet` were set to what `choice` accepts.
    pub fn facet(&self, facet: Facet, choice: impl Fn(&Asset) -> bool) -> usize {
        self.count_in(facet as usize, choice)
    }

    /// The same for many choices at once: how many per value `key` gives.
    /// A photo can have several values (keywords).
    pub fn by_key<K: std::hash::Hash + Eq>(
        &self,
        facet: Facet,
        keys: impl Fn(&Asset) -> Vec<K>,
    ) -> std::collections::HashMap<K, usize> {
        let mut groups: std::collections::HashMap<K, Vec<usize>> = Default::default();
        for &ix in &self.candidates[facet as usize] {
            for key in keys(&self.catalog.assets[ix]) {
                let list = groups.entry(key).or_default();
                if list.last() != Some(&ix) {
                    list.push(ix);
                }
            }
        }
        groups
            .into_iter()
            .map(|(key, list)| (key, self.catalog.shown_of(list)))
            .collect()
    }

    pub fn flag(&self, mode: FilterMode) -> usize {
        self.count_in(FLAG, |a| mode.matches(a.flag))
    }

    pub fn rating(&self, rating: RatingFilter) -> usize {
        self.count_in(RATING, |a| rating.matches(a.rating))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColorLabel, Flag, PairView, Rating};

    /// Forty photos of every kind: RAW + JPEG pairs, a missing file, a
    /// collapsed stack, and a mix of everything filterable.
    fn library() -> Catalog {
        let mut assets = Vec::new();
        for i in 0..40u64 {
            let ext = if i % 2 == 0 { "raf" } else { "jpg" };
            let mut a = Asset::new(i, format!("/p/{}.{ext}", i / 2).into());
            a.flag = [Flag::Unflagged, Flag::Picked, Flag::Rejected][i as usize % 3];
            a.rating = Rating::new((i % 6) as u8);
            a.meta.captured = 1_491_360_260 + i as i64 * 86_400 * 20;
            a.meta.camera = ["A", "B"][i as usize / 3 % 2].into();
            a.keywords = if i % 4 == 0 { vec!["Sea".into(), "sea".into()] } else { vec![] };
            a.color_label = ColorLabel::ALL[i as usize % ColorLabel::ALL.len()];
            a.missing = i == 7;
            a.stack_id = (10..16).contains(&i).then_some(1);
            a.stack_cover = i == 12;
            assets.push(a);
        }
        Catalog::new("/p".into(), assets)
    }

    /// Every count equals what the grid shows after choosing it.
    fn assert_counts_match(c: &Catalog) {
        let counts = FilterCounts::new(c);
        let shown = |change: &dyn Fn(&mut Catalog)| {
            let mut c = c.clone();
            change(&mut c);
            c.visible_indices().len()
        };
        let with = |change: &dyn Fn(&mut FilterSet)| {
            shown(&|c| {
                let mut f = c.filters().clone();
                change(&mut f);
                c.set_filters(f);
            })
        };
        for mode in [FilterMode::All, FilterMode::Picked, FilterMode::Rejected, FilterMode::Unflagged] {
            assert_eq!(counts.flag(mode), shown(&|c| c.set_filter(mode)));
        }
        for rating in [RatingFilter::Any, RatingFilter::Unrated, RatingFilter::AtLeast(3)] {
            assert_eq!(counts.rating(rating), shown(&|c| c.set_rating_filter(rating)));
        }
        for camera in ["A", "B"] {
            assert_eq!(
                counts.facet(Facet::Camera, |a| a.meta.camera == camera),
                with(&|f| f.camera = Some(camera.into())),
            );
        }
        for label in ColorLabel::ALL {
            assert_eq!(
                counts.facet(Facet::Label, |a| a.color_label == label),
                with(&|f| f.label = Some(label)),
            );
        }
        let keywords = counts.by_key(Facet::Keyword, |a| {
            a.keywords.iter().map(|k| k.to_lowercase()).collect()
        });
        assert_eq!(
            keywords.get("sea").copied().unwrap_or(0),
            with(&|f| f.keyword = Some("Sea".into())),
        );
        for year in [2017, 2018, 2019] {
            assert_eq!(
                counts.facet(Facet::Year, |a| a.meta.year() == Some(year)),
                with(&|f| {
                    f.year = Some(year);
                    if matches!(f.date, Some(DateRange::Month { year: y, .. }) if y != year) {
                        f.date = None;
                    }
                }),
            );
        }
        assert_eq!(
            c.unfiltered_count(),
            shown(&|c| {
                c.set_filter(FilterMode::All);
                c.set_rating_filter(RatingFilter::Any);
                c.set_filters(FilterSet::default());
            })
        );
    }

    #[test]
    fn counts_equal_what_the_grid_shows() {
        let sets = [
            FilterSet::default(),
            FilterSet { camera: Some("A".into()), ..Default::default() },
            FilterSet { search: "raf".into(), year: Some(2018), ..Default::default() },
            FilterSet { date: Some(DateRange::Month { year: 2017, month: 4 }), ..Default::default() },
        ];
        for view in PairView::ALL {
            for collapsed in [false, true] {
                for scoped in [false, true] {
                    for filters in &sets {
                        for mode in [FilterMode::All, FilterMode::Unflagged] {
                            let mut c = library();
                            c.set_pair_view(view);
                            c.set_stack_collapsed(1, collapsed);
                            c.set_filter(mode);
                            c.set_filters(filters.clone());
                            if scoped {
                                let paths = c.assets[..25].iter().map(|a| a.path.clone());
                                c.set_scope(Some(paths.collect()));
                            }
                            assert_counts_match(&c);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn changing_a_photo_keeps_hidden_halves_hidden() {
        for view in PairView::ALL {
            let mut c = library();
            c.set_pair_view(view);
            c.set_filter(FilterMode::Picked);
            c.set_filters(FilterSet { label: Some(ColorLabel::ALL[0]), ..Default::default() });
            for ix in 0..6 {
                c.assign_flag(ix, Flag::Picked);
                c.assign_rating(ix, Rating::new(5));
                c.assign_color_label(ix, ColorLabel::ALL[0]);
                let mut fresh = c.clone();
                fresh.refresh();
                assert_eq!(c.visible_indices(), fresh.visible_indices());
            }
            assert_counts_match(&c);
        }
    }
}
