//! Automatic masks in Develop: one click selects the photo's subject, its
//! sky, or everything but the subject (`rustyedit_automask`). The layer
//! is added at once; its mask is found in the background (a second or so,
//! longer the first time a model loads) and the preview updates when it's
//! ready. Like any layer it can then be refined with the brush and with
//! brightness and colour ranges.
//!
//! Masks are kept per photo (`rustyedit_processing::auto_masks`), so
//! they're found once; a photo whose file changes gets new ones. The sky
//! model is a one-time download, made only after asking.

use std::collections::HashSet;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

use gpui::{div, prelude::*, AnyElement, ClickEvent, Context, SharedString};
use rustyedit_core::{AutoMask, Gradient, GradientKind, LocalAdjust};
use rustyedit_processing::auto_masks;
use rustyedit_ui::sp;

use crate::workspace::Workspace;

#[derive(Default)]
pub(crate) struct AutoMaskUi {
    /// Masks being found now: (photo key, kind).
    pub(crate) finding: Vec<(u64, AutoMask)>,
    /// A model being downloaded, and the bytes received so far.
    pub(crate) download: Option<(AutoMask, Arc<AtomicU64>)>,
    /// Masks that couldn't be made: not tried again this session.
    failed: HashSet<(u64, AutoMask)>,
}

/// What a new layer of `kind` starts with: a visible, typical first step
/// (lift the subject, deepen the sky, quieten the background).
fn starting_adjust(kind: GradientKind) -> LocalAdjust {
    match kind {
        GradientKind::Subject => LocalAdjust { exposure: 20.0, ..Default::default() },
        GradientKind::Sky => LocalAdjust { exposure: -30.0, saturation: 15.0, ..Default::default() },
        _ => LocalAdjust { exposure: -25.0, ..Default::default() },
    }
}

fn finding_title(kind: AutoMask) -> &'static str {
    match kind {
        AutoMask::Subject => "Finding the subject",
        AutoMask::Sky => "Finding the sky",
    }
}

impl Workspace {
    /// The Subject / Sky / Background buttons of the Masks section and panel.
    pub(super) fn auto_mask_buttons(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let photo = self.source_image.as_ref().map_or(0, |s| s.origin());
        let ui = &self.develop_ui.auto_mask;
        let downloading = ui.download.as_ref().map(|(kind, _)| *kind);
        let button = |kind: GradientKind| {
            let mask = kind.auto_mask().expect("an automatic kind");
            let busy = ui.finding.contains(&(photo, mask)) || downloading == Some(mask);
            let tip = match kind {
                GradientKind::Subject => {
                    "Select the main subject: people, animals, objects (found on this computer)"
                        .to_string()
                }
                GradientKind::Sky if !rustyedit_automask::is_available(AutoMask::Sky) => format!(
                    "Select the sky. Needs a one-time download of its model ({} MB)",
                    rustyedit_automask::download_size(AutoMask::Sky) / 1_000_000
                ),
                GradientKind::Sky => "Select the sky (found on this computer)".to_string(),
                _ => "Select everything but the subject".to_string(),
            };
            div()
                .id(SharedString::from(format!("auto-mask-{}", kind.label())))
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .gap_1()
                .h(sp(24.0))
                .rounded_md()
                .border_1()
                .border_color(theme.border_subtle)
                .cursor_pointer()
                .text_size(sp(rustyedit_ui::type_size::BODY))
                .text_color(if busy { theme.text_faint } else { theme.text_muted })
                .hover(|el| el.bg(theme.surface_elevated).text_color(theme.text))
                .tooltip(rustyedit_ui::tip(tip, &theme))
                .child(rustyedit_ui::icon(super::gradients::kind_icon(kind), 12.0, theme.text_muted))
                .child(if busy { "\u{2026}" } else { kind.label() })
                .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    this.add_auto_mask(kind, cx)
                }))
                .into_any_element()
        };
        div()
            .flex()
            .flex_row()
            .gap_1()
            .child(button(GradientKind::Subject))
            .child(button(GradientKind::Sky))
            .child(button(GradientKind::Background))
            .into_any_element()
    }

    /// Adds a layer of automatic `kind` to the photo, first downloading
    /// its model (after asking) if it isn't here yet.
    pub(crate) fn add_auto_mask(&mut self, kind: GradientKind, cx: &mut Context<Self>) {
        let Some(mask) = kind.auto_mask() else {
            return;
        };
        if self.catalog.selected_asset().is_none() {
            return;
        }
        if !rustyedit_automask::is_available(mask) {
            self.ask_to_download(mask, kind, cx);
            return;
        }
        let layer = Gradient { kind, adjust: starting_adjust(kind), ..Gradient::default() };
        let label = format!("Add {} mask", kind.label().to_lowercase());
        if let Some(ix) = self.add_mask_layer(&label, layer, cx) {
            self.develop_ui.gradients.selected = Some(ix);
            self.develop_ui.gradients.tool = None;
            self.ensure_auto_masks(cx);
        }
        cx.notify();
    }

    /// Finds, in the background, the automatic masks the open photo's
    /// layers need and doesn't have yet. Called when a photo opens in
    /// Develop and whenever such a layer is added.
    pub(crate) fn ensure_auto_masks(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.source_image.clone() else {
            return;
        };
        let Some(asset) = self.catalog.selected_asset() else {
            return;
        };
        if self.source_image_for != Some(asset.id) {
            return;
        }
        let photo = source.origin();
        let ui = &self.develop_ui.auto_mask;
        let wanted: Vec<AutoMask> = asset
            .develop
            .gradients
            .auto_masks()
            .into_iter()
            .filter(|kind| {
                rustyedit_automask::is_available(*kind)
                    && !ui.finding.contains(&(photo, *kind))
                    && !ui.failed.contains(&(photo, *kind))
                    && !auto_masks::has(photo, *kind)
            })
            .collect();
        for kind in wanted {
            self.develop_ui.auto_mask.finding.push((photo, kind));
            let source = source.clone();
            let job = cx.background_executor().spawn(async move {
                rustyedit_processing::enter_background();
                rustyedit_automask::make_from(&source, kind)
            });
            cx.spawn(async move |this, cx| {
                let result = job.await;
                this.update(cx, |this, cx| {
                    this.develop_ui.auto_mask.finding.retain(|job| *job != (photo, kind));
                    match result {
                        Ok(()) => this.auto_mask_ready(photo, cx),
                        Err(error) => {
                            this.develop_ui.auto_mask.failed.insert((photo, kind));
                            this.status_message = Some(
                                format!("{} failed: {error}", finding_title(kind)).into(),
                            );
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    /// A mask of `photo` was just made: show it.
    fn auto_mask_ready(&mut self, photo: u64, cx: &mut Context<Self>) {
        if self.source_image.as_ref().map(|s| s.origin()) == Some(photo) {
            self.request_preview_update(cx);
        }
        // Grid thumbnails of the photo (and its virtual copies) were drawn
        // without the mask.
        let ids: Vec<u64> = self
            .catalog
            .assets
            .iter()
            .filter(|a| self.source_image_path.as_ref() == Some(&a.path))
            .map(|a| a.id)
            .collect();
        for id in ids {
            self.edited_thumbs.forget(id);
        }
    }

    /// Asks before downloading `mask`'s model; if agreed, downloads it in
    /// the background and then adds the `kind` layer.
    fn ask_to_download(&mut self, mask: AutoMask, kind: GradientKind, cx: &mut Context<Self>) {
        if self.develop_ui.auto_mask.download.is_some() {
            return;
        }
        let megabytes = rustyedit_automask::download_size(mask) / 1_000_000;
        cx.spawn(async move |this, cx| {
            let agreed = cx
                .background_executor()
                .spawn(async move {
                    rfd::MessageDialog::new()
                        .set_title("Download the sky model?")
                        .set_level(rfd::MessageLevel::Info)
                        .set_description(format!(
                            "Finding the sky needs a {megabytes} MB model. It is downloaded once, \
                             from Hugging Face, and kept on this computer. Your photos are never \
                             uploaded: masks are made here."
                        ))
                        .set_buttons(rfd::MessageButtons::OkCancelCustom(
                            "Download".into(),
                            "Cancel".into(),
                        ))
                        .show()
                })
                .await;
            let agreed = matches!(agreed, rfd::MessageDialogResult::Ok | rfd::MessageDialogResult::Yes)
                || agreed == rfd::MessageDialogResult::Custom("Download".into());
            if !agreed {
                return;
            }
            let progress = Arc::new(AtomicU64::new(0));
            let counter = progress.clone();
            if this
                .update(cx, |this, cx| {
                    this.develop_ui.auto_mask.download = Some((mask, progress));
                    this.sync_activity_ticker(cx);
                    cx.notify();
                })
                .is_err()
            {
                return;
            }
            let result = cx
                .background_executor()
                .spawn(async move { rustyedit_automask::download(mask, &counter) })
                .await;
            this.update(cx, |this, cx| {
                this.develop_ui.auto_mask.download = None;
                match result {
                    Ok(()) => {
                        // Load it now, so the first mask doesn't wait for it.
                        cx.background_executor()
                            .spawn(async move { rustyedit_automask::warm_up(mask) })
                            .detach();
                        this.add_auto_mask(kind, cx);
                    }
                    Err(error) => {
                        this.status_message =
                            Some(format!("Couldn't download the model: {error}").into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The automatic-mask jobs, for the activity chip: (title, progress).
    pub(crate) fn auto_mask_activity(&self) -> Vec<(&'static str, Option<f32>)> {
        let ui = &self.develop_ui.auto_mask;
        let mut out: Vec<(&'static str, Option<f32>)> =
            ui.finding.iter().map(|(_, kind)| (finding_title(*kind), None)).collect();
        if let Some((kind, bytes)) = &ui.download {
            let total = rustyedit_automask::download_size(*kind).max(1);
            let done = bytes.load(Ordering::Relaxed);
            out.push(("Downloading the sky model", Some((done as f32 / total as f32).min(1.0))));
        }
        out
    }
}
