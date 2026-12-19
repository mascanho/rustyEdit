//! Text search and the facet filters (colour label, camera, lens, file type,
//! year, date, ISO, focal length, orientation, sharpness, missing metadata,
//! edited state). Both live in the left dock, as
//! the Search and Filters rail tools. The matching itself is
//! `rustyedit_core::FilterSet`; this is the UI and the plumbing to apply it.

use rustyedit_ui::sp;
use std::collections::HashMap;

use gpui::{div, prelude::*, AnyElement, ClickEvent, Context, SharedString, Window};
use rustyedit_core::{
    Catalog, ColorLabel, DateRange, Facet, FilterCounts, FilterMode, FilterSet, FocalBand, IsoBand, MissingField,
    PhotoOrientation, RatingFilter, SharpnessBand,
};

use crate::workspace::{TextTarget, Workspace};

/// Distinct values (with counts) of the facets that never change while a
/// catalog is open, computed once at import.
#[derive(Default)]
pub(crate) struct Facets {
    cameras: Vec<(String, usize)>,
    lenses: Vec<(String, usize)>,
    kinds: Vec<(String, usize)>,
    years: Vec<(i32, usize)>,
    iso: [usize; 4],
    focal: [usize; 3],
}

impl Facets {
    pub(crate) fn build(catalog: &Catalog) -> Self {
        let mut cameras: HashMap<&str, usize> = HashMap::new();
        let mut lenses: HashMap<&str, usize> = HashMap::new();
        let mut kinds: HashMap<String, usize> = HashMap::new();
        let mut years: HashMap<i32, usize> = HashMap::new();
        let mut facets = Facets::default();

        for asset in &catalog.assets {
            if !asset.meta.camera.is_empty() {
                *cameras.entry(&asset.meta.camera).or_default() += 1;
            }
            if !asset.meta.lens.is_empty() {
                *lenses.entry(&asset.meta.lens).or_default() += 1;
            }
            *kinds.entry(asset.kind()).or_default() += 1;
            if let Some(year) = asset.meta.year() {
                *years.entry(year).or_default() += 1;
            }
            if let Some(band) = IsoBand::of(asset.meta.iso) {
                facets.iso[IsoBand::ALL.iter().position(|b| *b == band).unwrap_or(0)] += 1;
            }
            if let Some(band) = FocalBand::of(asset.meta.focal_mm) {
                facets.focal[FocalBand::ALL.iter().position(|b| *b == band).unwrap_or(0)] += 1;
            }
        }

        let by_count = |map: HashMap<String, usize>| {
            let mut list: Vec<_> = map.into_iter().collect();
            list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            list
        };
        facets.cameras = by_count(
            cameras
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        );
        facets.lenses = by_count(
            lenses
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        );
        facets.kinds = by_count(kinds);
        facets.years = {
            let mut list: Vec<_> = years.into_iter().collect();
            list.sort_by(|a, b| b.0.cmp(&a.0));
            list
        };
        facets
    }
}

impl Workspace {
    /// Applies a change to the facet filters and refreshes the view.
    pub(crate) fn update_filters(
        &mut self,
        change: impl FnOnce(&mut FilterSet),
        cx: &mut Context<Self>,
    ) {
        // The clock may have changed since (travel, daylight saving).
        rustyedit_core::set_utc_offset(rustyedit_io::local_utc_offset());
        let mut filters = self.catalog.filters().clone();
        change(&mut filters);
        self.catalog.set_filters(filters);
        self.on_selection_changed(cx);
    }

    /// Re-applies the filters after photos changed in ways they depend on.
    /// Only in the Library: in Develop the photo being worked on would be
    /// swapped out mid-edit (going back to the Library catches up).
    pub(crate) fn refresh_filtered_view(&mut self, cx: &mut Context<Self>) {
        if self.mode != crate::workspace::Mode::Library || !self.catalog.filters().is_active() {
            return;
        }
        let selected = self.catalog.selected;
        let before = self.catalog.visible_indices().to_vec();
        let at = before.iter().position(|&ix| ix == selected);
        self.catalog.refresh();
        if self.catalog.selected != selected {
            // The photo no longer matches the filters (editing it in
            // Develop can do that): move to its nearest neighbour that
            // still does, not back to the first photo.
            if let Some(at) = at {
                let still_shown = |ix: &&usize| self.catalog.visible_position(**ix).is_some();
                let next = before[at..].iter().find(still_shown);
                let previous = before[..at].iter().rev().find(still_shown);
                if let Some(&ix) = next.or(previous) {
                    self.catalog.select(ix);
                }
            }
            self.on_selection_changed(cx);
        }
    }

    pub(crate) fn set_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.update_filters(|f| f.search = query, cx);
    }

    /// Opens the left dock on `tool` (Search / Filters).
    pub(crate) fn open_left_tool(
        &mut self,
        tool: rustyedit_core::RailTool,
        cx: &mut Context<Self>,
    ) {
        self.left_panel_collapsed = false;
        self.left_rail_tool = Some(tool);
        cx.notify();
    }

    pub fn focus_search(
        &mut self,
        _: &crate::actions::FocusSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode != crate::workspace::Mode::Library {
            return;
        }
        self.open_left_tool(rustyedit_core::RailTool::Search, cx);
        self.begin_search(window, cx);
    }

    fn begin_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.catalog.filters().search.clone();
        self.text_draft = Some((TextTarget::Search, current));
        window.focus(&self.focus_handle);
        cx.notify();
    }

    /// The active text search, floating at the top-right of the photos. It
    /// has a fixed maximum width so a long query truncates instead of
    /// resizing anything.
    pub(crate) fn render_search_chip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = self.theme;
        let query = self.catalog.filters().search.trim().to_string();
        if query.is_empty() {
            return None;
        }
        Some(
            div()
                .id("search-chip")
                .absolute()
                .top(sp(12.0))
                .right(sp(12.0))
                .max_w(sp(260.0))
                .occlude()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .h(sp(28.0))
                .pl_3()
                .pr_1()
                .rounded_full()
                .bg(theme.background.opacity(0.85))
                .border_1()
                .border_color(theme.accent.opacity(0.6))
                .shadow_md()
                .text_xs()
                .text_color(theme.text)
                .cursor_pointer()
                .child(rustyedit_ui::icon(rustyedit_ui::Icon::Search, 12.0, theme.accent))
                .child(
                    div()
                        .min_w(sp(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(query),
                )
                .child(rustyedit_ui::glyph_button(
                    "search-chip-clear",
                    rustyedit_ui::Icon::Close,
                    "Clear search",
                    theme.text_muted,
                    true,
                    &theme,
                    cx.listener(|this, _: &ClickEvent, _w, cx| {
                        this.text_draft = None;
                        this.set_search_query(String::new(), cx);
                    }),
                ))
                // Clicking the chip itself reopens the search panel.
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.open_left_tool(rustyedit_core::RailTool::Search, cx);
                    this.begin_search(window, cx);
                }))
                .into_any_element(),
        )
    }

    // --- Search panel ----------------------------------------------------------

    pub(crate) fn search_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme;
        let editing = self.draft_for(TextTarget::Search);
        let query = editing
            .unwrap_or(&self.catalog.filters().search)
            .to_string();
        let matched = self.catalog.visible_indices().len();
        let total = self.catalog.unfiltered_count();

        let field = div()
            .id("search-field")
            .flex()
            .flex_row()
            .items_center()
            .h(sp(28.0))
            .px_2()
            .bg(theme.background)
            .border_1()
            .border_color(if editing.is_some() {
                theme.accent
            } else {
                theme.border_subtle
            })
            .text_sm()
            .cursor_text()
            .child(
                div()
                    .text_color(if query.is_empty() {
                        theme.text_faint
                    } else {
                        theme.text
                    })
                    .child(if query.is_empty() && editing.is_none() {
                        "Search photos\u{2026}".to_string()
                    } else {
                        query.clone()
                    }),
            )
            .when(editing.is_some(), |el| {
                el.child(div().w(sp(1.0)).h(sp(14.0)).ml(sp(1.0)).bg(theme.accent))
            })
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.begin_search(window, cx)))
            .into_any_element();

        let mut sections = vec![
            div()
                .pt_3()
                .pb_1()
                .text_size(sp(rustyedit_ui::type_size::CAPTION))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme.accent)
                .child("SEARCH")
                .into_any_element(),
            field,
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pt_2()
                .text_size(sp(rustyedit_ui::type_size::SMALL))
                .text_color(theme.text_faint)
                .child(if self.catalog.filters().search.trim().is_empty() {
                    format!("{total} photos")
                } else {
                    format!("{matched} of {total} match")
                })
                .child(rustyedit_ui::glyph_button(
                    "search-clear",
                    rustyedit_ui::Icon::Close,
                    "Clear search",
                    theme.text_muted,
                    !query.is_empty(),
                    &theme,
                    cx.listener(|this, _: &ClickEvent, _w, cx| {
                        this.text_draft = None;
                        this.set_search_query(String::new(), cx);
                    }),
                ))
                .into_any_element(),
            div()
                .pt_2()
                .text_size(sp(rustyedit_ui::type_size::SMALL))
                .text_color(theme.text_faint)
                .child(
                    "Every word must appear in the file name, camera, lens, file type, \
                     title, caption, creator, copyright or keywords. Combine with the \
                     Filters panel to narrow further.",
                )
                .into_any_element(),
        ];
        if self.catalog.assets.is_empty() {
            sections.push(
                div()
                    .pt_2()
                    .text_xs()
                    .text_color(theme.text_faint)
                    .child("Import a folder to search it.")
                    .into_any_element(),
            );
        }
        sections
    }

    // --- Filters panel ---------------------------------------------------------

    pub(crate) fn filters_sections(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme;
        let filters = self.catalog.filters().clone();
        let facets = &self.facets;

        // Each count is what the grid would show with that row chosen, so
        // they follow the other filters, albums, stacks and RAW + JPEG pairs.
        let counts = FilterCounts::new(&self.catalog);
        let current_rating = self.catalog.rating_filter();
        let current_flag = self.catalog.filter();
        let by_label = counts.by_key(Facet::Label, |a| {
            vec![ColorLabel::ALL.iter().position(|l| *l == a.color_label)]
        });
        let label_count = |key| by_label.get(&key).copied().unwrap_or(0);
        let edited = counts.facet(Facet::Edited, |a| a.develop.is_edited());
        let untouched = counts.facet(Facet::Edited, |a| !a.develop.is_edited());
        let by_camera = counts.by_key(Facet::Camera, |a| vec![a.meta.camera.clone()]);
        let by_lens = counts.by_key(Facet::Lens, |a| vec![a.meta.lens.clone()]);
        let by_kind = counts.by_key(Facet::Kind, |a| vec![a.kind()]);
        let by_year = counts.by_key(Facet::Year, |a| vec![a.meta.year()]);
        let by_iso = counts.by_key(Facet::Iso, |a| vec![IsoBand::of(a.meta.iso)]);
        let by_focal = counts.by_key(Facet::Focal, |a| vec![FocalBand::of(a.meta.focal_mm)]);
        let orientations = counts.by_key(Facet::Orientation, |a| vec![PhotoOrientation::of(a)]);
        let by_orientation =
            PhotoOrientation::ALL.map(|o| orientations.get(&Some(o)).copied().unwrap_or(0));
        let sharpness = counts.by_key(Facet::Sharpness, |a| vec![SharpnessBand::of(a)]);
        let by_sharpness = SharpnessBand::ALL.map(|b| sharpness.get(&b).copied().unwrap_or(0));
        let by_recent = DateRange::RECENT
            .map(|range| counts.facet(Facet::Date, |a| range.contains(a.meta.captured)));
        let by_missing =
            MissingField::ALL.map(|field| counts.facet(Facet::Missing, |a| field.is_missing(a)));
        // Counted here rather than in the facets because dates can arrive
        // with the thumbnails, after those were built.
        let by_month: std::collections::BTreeMap<(i32, u32), usize> = counts
            .by_key(Facet::Date, |a| {
                DateRange::month_of(a.meta.captured).into_iter().collect()
            })
            .into_iter()
            .filter_map(|(range, n)| match range {
                DateRange::Month { year, month } if n > 0 => Some(((year, month), n)),
                _ => None,
            })
            .collect();
        // Keywords are matched whatever their case, and listed as first seen.
        let mut names: HashMap<String, String> = HashMap::new();
        for asset in &self.catalog.assets {
            for keyword in &asset.keywords {
                names.entry(keyword.to_lowercase()).or_insert_with(|| keyword.clone());
            }
        }
        let by_keyword = counts.by_key(Facet::Keyword, |a| {
            a.keywords.iter().map(|k| k.to_lowercase()).collect()
        });
        let mut keyword_list: Vec<(String, usize)> = names
            .into_iter()
            .map(|(key, name)| (name, by_keyword.get(&key).copied().unwrap_or(0)))
            .collect();
        keyword_list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

        let mut out: Vec<AnyElement> = Vec::new();

        // Header with a way back to the unfiltered library.
        out.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .pt_3()
                .pb_1()
                .child(
                    div()
                        .text_size(sp(rustyedit_ui::type_size::CAPTION))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.accent)
                        .child(if filters.has_facets() {
                            format!("FILTERS \u{00B7} {} ACTIVE", filters.active_count())
                        } else {
                            "FILTERS".to_string()
                        }),
                )
                .child(rustyedit_ui::chrome_button(
                    "filters-clear",
                    "Clear all",
                    false,
                    &theme,
                    cx.listener(|this, _: &ClickEvent, _w, cx| {
                        this.catalog.set_filter(rustyedit_core::FilterMode::All);
                        this.catalog
                            .set_rating_filter(rustyedit_core::RatingFilter::Any);
                        this.update_filters(
                            |f| {
                                *f = FilterSet {
                                    search: f.search.clone(),
                                    ..Default::default()
                                }
                            },
                            cx,
                        );
                    }),
                ))
                .into_any_element(),
        );
        out.push(
            div()
                .pb_1()
                .child(rustyedit_ui::chrome_button(
                    "filters-save-smart",
                    "Save as smart collection…",
                    false,
                    &theme,
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.begin_smart_draft(window, cx)
                    }),
                ))
                .into_any_element(),
        );

        // Flag
        let flag_rows: Vec<AnyElement> = [
            (FilterMode::All, counts.flag(FilterMode::All)),
            (FilterMode::Picked, counts.flag(FilterMode::Picked)),
            (FilterMode::Rejected, counts.flag(FilterMode::Rejected)),
            (FilterMode::Unflagged, counts.flag(FilterMode::Unflagged)),
        ]
        .into_iter()
        .map(|(mode, count)| {
            self.choice_row(
                format!("filter-flag-{}", mode.label()),
                mode.label(),
                count,
                current_flag == mode,
                None,
                cx,
                move |this, cx| {
                    this.catalog.set_filter(mode);
                    this.on_selection_changed(cx);
                },
            )
        })
        .collect();
        let mut flag_rows = flag_rows;
        // Photos queued to be deleted from disk, as a filter of their own
        // (alongside Rejected, which only hides them).
        let marked = self.marked_count();
        flag_rows.push(self.facet_row(
            "filter-marked",
            "Marked for deletion",
            counts.facet(Facet::Marked, |a| a.marked_delete),
            filters.marked == Some(true),
            Some(theme.danger),
            cx,
            |f| toggle(&mut f.marked, true),
        ));
        out.push(self.facet_group("FLAG", flag_rows));
        if marked > 0 {
            out.push(
                div()
                    .flex()
                    .flex_row()
                    .gap_1()
                    .pt_2()
                    .child(
                        div()
                            .id("filters-delete-marked")
                            .flex_1()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap_1p5()
                            .h(rustyedit_ui::sp(28.0))
                            .cursor_pointer()
                            .border_1()
                            .border_color(theme.danger.opacity(0.6))
                            .bg(theme.danger.opacity(0.12))
                            .text_size(rustyedit_ui::sp(11.5))
                            .text_color(theme.danger)
                            .hover(|el| el.bg(theme.danger.opacity(0.22)))
                            .tooltip(rustyedit_ui::tip(
                                "Move the marked photos to the Trash (asks first)",
                                &theme,
                            ))
                            .child(rustyedit_ui::icon(rustyedit_ui::Icon::Close, 12.0, theme.danger))
                            .child(format!("Delete {marked} marked\u{2026}"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                                this.delete_marked(cx)
                            })),
                    )
                    .child(rustyedit_ui::chrome_button(
                        "filters-clear-marks",
                        "Clear marks",
                        false,
                        &theme,
                        cx.listener(|this, _: &ClickEvent, _w, cx| {
                            this.clear_deletion_marks(cx)
                        }),
                    ))
                    .into_any_element(),
            );
        }

        // Star rating
        let mut rating_options = vec![
            (RatingFilter::Any, counts.rating(RatingFilter::Any)),
            (RatingFilter::Unrated, counts.rating(RatingFilter::Unrated)),
        ];
        for n in 1..=5u8 {
            rating_options.push((
                RatingFilter::AtLeast(n),
                counts.rating(RatingFilter::AtLeast(n)),
            ));
        }
        let rating_rows: Vec<AnyElement> = rating_options
            .into_iter()
            .map(|(option, count)| {
                self.choice_row(
                    format!("filter-rating-{}", option.label()),
                    option.label(),
                    count,
                    current_rating == option,
                    Some(theme.star),
                    cx,
                    move |this, cx| {
                        this.catalog.set_rating_filter(option);
                        this.on_selection_changed(cx);
                    },
                )
            })
            .collect();
        out.push(self.facet_group("RATING", rating_rows));

        // Colour label
        let mut rows = vec![self.facet_row(
            "filter-label-none",
            "No label",
            // Whatever isn't a colour is "no label".
            label_count(None),
            filters.label == Some(ColorLabel::None),
            None,
            cx,
            |f| toggle(&mut f.label, ColorLabel::None),
        )];
        for (i, label) in ColorLabel::ALL.into_iter().enumerate() {
            rows.push(self.facet_row(
                format!("filter-label-{}", label.label()),
                label.label(),
                label_count(Some(i)),
                filters.label == Some(label),
                theme.color_label(label),
                cx,
                move |f| toggle(&mut f.label, label),
            ));
        }
        out.push(self.facet_group("COLOUR LABEL", rows));

        // Square appears only when there are such photos (or it's active, so
        // it can always be turned off).
        let orientation_rows = PhotoOrientation::ALL
            .into_iter()
            .zip(by_orientation)
            .filter(|(o, n)| {
                *o != PhotoOrientation::Square || *n > 0 || filters.orientation == Some(*o)
            })
            .map(|(orientation, n)| {
                self.facet_row(
                    format!("filter-orientation-{}", orientation.label()),
                    orientation.label(),
                    n,
                    filters.orientation == Some(orientation),
                    None,
                    cx,
                    move |f| toggle(&mut f.orientation, orientation),
                )
            })
            .collect();
        out.push(self.facet_group("ORIENTATION", orientation_rows));

        let sharpness_rows = SharpnessBand::ALL
            .into_iter()
            .zip(by_sharpness)
            .filter(|(band, n)| {
                *band != SharpnessBand::Unmeasured || *n > 0 || filters.sharpness == Some(*band)
            })
            .map(|(band, n)| {
                self.facet_row(
                    format!("filter-sharpness-{}", band.label()),
                    band.label(),
                    n,
                    filters.sharpness == Some(band),
                    None,
                    cx,
                    move |f| toggle(&mut f.sharpness, band),
                )
            })
            .collect();
        out.push(self.facet_group("SHARPNESS", sharpness_rows));
        if by_sharpness[3] > 0 && !self.settings.culling.enabled {
            out.push(
                div()
                    .pt_1()
                    .text_size(sp(rustyedit_ui::type_size::SMALL))
                    .text_color(theme.text_faint)
                    .child("Turn on Settings \u{25B8} Culling to measure the rest.")
                    .into_any_element(),
            );
        }

        if !facets.cameras.is_empty() {
            out.push(
                self.facet_group(
                    "CAMERA",
                    facets
                        .cameras
                        .iter()
                        .map(|(name, _)| {
                            let value = name.clone();
                            self.facet_row(
                                format!("filter-camera-{name}"),
                                name.clone(),
                                by_camera.get(name).copied().unwrap_or(0),
                                filters.camera.as_ref() == Some(name),
                                None,
                                cx,
                                move |f| toggle(&mut f.camera, value.clone()),
                            )
                        })
                        .collect(),
                ),
            );
        }
        if !facets.lenses.is_empty() {
            out.push(
                self.facet_group(
                    "LENS",
                    facets
                        .lenses
                        .iter()
                        .map(|(name, _)| {
                            let value = name.clone();
                            self.facet_row(
                                format!("filter-lens-{name}"),
                                name.clone(),
                                by_lens.get(name).copied().unwrap_or(0),
                                filters.lens.as_ref() == Some(name),
                                None,
                                cx,
                                move |f| toggle(&mut f.lens, value.clone()),
                            )
                        })
                        .collect(),
                ),
            );
        }
        out.push(
            self.facet_group(
                "FILE TYPE",
                facets
                    .kinds
                    .iter()
                    .map(|(kind, _)| {
                        let value = kind.clone();
                        self.facet_row(
                            format!("filter-kind-{kind}"),
                            kind.clone(),
                            by_kind.get(kind).copied().unwrap_or(0),
                            filters.kind.as_ref() == Some(kind),
                            None,
                            cx,
                            move |f| toggle(&mut f.kind, value.clone()),
                        )
                    })
                    .collect(),
            ),
        );
        if !facets.years.is_empty() {
            out.push(
                self.facet_group(
                    "YEAR",
                    facets
                        .years
                        .iter()
                        .map(|(year, _)| {
                            let year = *year;
                            self.facet_row(
                                format!("filter-year-{year}"),
                                year.to_string(),
                                by_year.get(&Some(year)).copied().unwrap_or(0),
                                filters.year == Some(year),
                                None,
                                cx,
                                move |f| {
                                    toggle(&mut f.year, year);
                                    // A month of another year would leave
                                    // nothing to show.
                                    if let (Some(y), Some(DateRange::Month { year, .. })) =
                                        (f.year, f.date)
                                    {
                                        if y != year {
                                            f.date = None;
                                        }
                                    }
                                },
                            )
                        })
                        .collect(),
                ),
            );
        }
        // Recent days, then the chosen year's months, or without one the
        // latest twelve that have photos. The active choice is always
        // listed, so it can be turned off.
        let mut dates: Vec<(DateRange, usize)> =
            DateRange::RECENT.into_iter().zip(by_recent).collect();
        dates.extend(
            by_month
                .iter()
                .rev()
                .filter(|((year, _), _)| filters.year.is_none_or(|y| y == *year))
                .take(12)
                .map(|(&(year, month), &n)| (DateRange::Month { year, month }, n)),
        );
        if let Some(active) = filters.date {
            if !dates.iter().any(|(range, _)| *range == active) {
                let n = match active {
                    DateRange::Month { year, month } => {
                        by_month.get(&(year, month)).copied().unwrap_or(0)
                    }
                    _ => 0,
                };
                dates.push((active, n));
            }
        }
        let date_rows = dates
            .into_iter()
            .map(|(range, n)| {
                self.facet_row(
                    format!("filter-date-{}", range.label()),
                    range.label(),
                    n,
                    filters.date == Some(range),
                    None,
                    cx,
                    move |f| toggle(&mut f.date, range),
                )
            })
            .collect();
        out.push(self.facet_group("DATE", date_rows));
        out.push(
            self.facet_group(
                "ISO",
                IsoBand::ALL
                    .into_iter()
                    .zip(facets.iso)
                    .filter(|(_, n)| *n > 0)
                    .map(|(band, _)| {
                        self.facet_row(
                            format!("filter-iso-{}", band.label()),
                            band.label(),
                            by_iso.get(&Some(band)).copied().unwrap_or(0),
                            filters.iso == Some(band),
                            None,
                            cx,
                            move |f| toggle(&mut f.iso, band),
                        )
                    })
                    .collect(),
            ),
        );
        out.push(
            self.facet_group(
                "FOCAL LENGTH",
                FocalBand::ALL
                    .into_iter()
                    .zip(facets.focal)
                    .filter(|(_, n)| *n > 0)
                    .map(|(band, _)| {
                        self.facet_row(
                            format!("filter-focal-{}", band.label()),
                            band.label(),
                            by_focal.get(&Some(band)).copied().unwrap_or(0),
                            filters.focal == Some(band),
                            None,
                            cx,
                            move |f| toggle(&mut f.focal, band),
                        )
                    })
                    .collect(),
            ),
        );
        if !keyword_list.is_empty() {
            out.push(
                self.facet_group(
                    "KEYWORDS",
                    keyword_list
                        .into_iter()
                        .map(|(keyword, n)| {
                            let value = keyword.clone();
                            self.facet_row(
                                format!("filter-keyword-{keyword}"),
                                keyword,
                                n,
                                filters.keyword.as_deref() == Some(value.as_str()),
                                None,
                                cx,
                                move |f| toggle(&mut f.keyword, value.clone()),
                            )
                        })
                        .collect(),
                ),
            );
        }
        let missing_rows = MissingField::ALL
            .into_iter()
            .zip(by_missing)
            .map(|(field, n)| {
                self.facet_row(
                    format!("filter-missing-{}", field.label()),
                    field.label(),
                    n,
                    filters.missing == Some(field),
                    None,
                    cx,
                    move |f| toggle(&mut f.missing, field),
                )
            })
            .collect();
        out.push(self.facet_group("MISSING METADATA", missing_rows));
        out.push(self.facet_group(
            "EDITS",
            vec![
                self.facet_row(
                    "filter-edited",
                    "Edited",
                    edited,
                    filters.edited == Some(true),
                    None,
                    cx,
                    |f| toggle(&mut f.edited, true),
                ),
                self.facet_row(
                    "filter-untouched",
                    "Not edited",
                    untouched,
                    filters.edited == Some(false),
                    None,
                    cx,
                    |f| toggle(&mut f.edited, false),
                ),
            ],
        ));
        // Side padding for the whole panel.
        vec![div()
            .flex()
            .flex_col()
            .px_3()
            .children(out)
            .into_any_element()]
    }

    fn facet_group(&self, title: &'static str, rows: Vec<AnyElement>) -> AnyElement {
        let theme = self.theme;
        div()
            .flex()
            .flex_col()
            .mt_2()
            .rounded_md()
            .overflow_hidden()
            .border_1()
            .border_color(theme.border)
            .child(
                div()
                    .px_2()
                    .py_1()
                    .bg(theme.surface_elevated)
                    .text_size(sp(rustyedit_ui::type_size::CAPTION))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_muted)
                    .child(title),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .p_1()
                    .bg(theme.background.opacity(0.45))
                    .children(rows),
            )
            .into_any_element()
    }

    /// One clickable row: optional colour swatch, label, count, and a ✓ when
    /// active. Clicking applies `change` to the filters.
    fn facet_row(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        count: usize,
        active: bool,
        swatch: Option<gpui::Hsla>,
        cx: &mut Context<Self>,
        change: impl Fn(&mut FilterSet) + 'static,
    ) -> AnyElement {
        self.choice_row(id, label, count, active, swatch, cx, move |this, cx| {
            this.update_filters(|f| change(f), cx)
        })
    }

    /// [`facet_row`](Self::facet_row) with an arbitrary click action, for
    /// filters that don't live in the `FilterSet` (flag, rating).
    fn choice_row(
        &self,
        id: impl Into<SharedString>,
        label: impl Into<SharedString>,
        count: usize,
        active: bool,
        swatch: Option<gpui::Hsla>,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let theme = self.theme;
        div()
            .id(id.into())
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .h(sp(24.0))
            .px_2()
            .cursor_pointer()
            .text_size(sp(rustyedit_ui::type_size::BODY))
            .when(active, |el| {
                el.bg(theme.accent_muted).text_color(theme.text)
            })
            .when(!active, |el| {
                el.text_color(theme.text_muted)
                    .hover(|el| el.bg(theme.surface_elevated).text_color(theme.text))
            })
            .when_some(swatch, |el, color| {
                el.child(div().size(sp(9.0)).rounded_full().bg(color))
            })
            .child(
                div()
                    .flex_1()
                    .min_w(sp(0.0))
                    .overflow_hidden()
                    .child(label.into()),
            )
            .child(
                div()
                    .text_size(sp(rustyedit_ui::type_size::CAPTION))
                    .text_color(theme.text_faint)
                    .child(count.to_string()),
            )
            .child(
                div()
                    .w(sp(10.0))
                    .text_xs()
                    .child(if active { "\u{2713}" } else { "" }),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| on_click(this, cx)))
            .into_any_element()
    }
}

/// Selects `value`, or clears the facet if it's already the selection.
fn toggle<T: PartialEq>(slot: &mut Option<T>, value: T) {
    *slot = if slot.as_ref() == Some(&value) {
        None
    } else {
        Some(value)
    };
}
