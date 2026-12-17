//! The live preview shown while editing: the develop pipeline runs on a
//! background thread and its output goes straight to the GPU as an
//! in-memory image.
//!
//! Earlier versions wrote each render to a temp JPEG and showed it by path.
//! GPUI loads path images asynchronously, so every slider step left the
//! viewer empty for a frame or two until the new file was read back. That
//! was the flicker while dragging. An in-memory `RenderImage` is ready the
//! moment it's swapped in, so the old frame stays until the new one replaces it.

use std::sync::Arc;

use gpui::{Context, RenderImage, Window};
use image::{Frame, RgbaImage};
use rustyedit_core::{DevelopSettings, FrameSettings};
use rustyedit_processing::ClipWarnings;

use crate::workspace::Workspace;

/// How masks show on the preview: the layer whose group is painted over
/// it, in which colour, and the group turned off to compare the photo
/// without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct MaskView {
    pub(crate) overlay: Option<usize>,
    pub(crate) colour: [u8; 3],
    pub(crate) without: Option<usize>,
}

/// The current preview frame plus the bookkeeping that coalesces renders.
#[derive(Default)]
pub(crate) struct LivePreview {
    /// What the viewer shows. `None` until the first render of this photo.
    image: Option<Arc<RenderImage>>,
    /// Frames that were replaced and still occupy GPU atlas space, with
    /// how many render passes have happened since. See `release_retired`.
    retired: Vec<(Arc<RenderImage>, u8)>,
    /// The photo without its edits (but with its crop and rotation), for
    /// Before / After; `before_key` says which photo and geometry it is for.
    before: Option<Arc<RenderImage>>,
    before_key: Option<(u64, DevelopSettings)>,
    /// The frame the current image has drawn around it (none if unframed).
    shown_frame: FrameSettings,
    /// The mask painted over it and the layer turned off to compare, if any.
    shown_mask: MaskView,
    /// It shows the whole canvas, for the Crop tool.
    shown_crop_full: bool,
    /// The Masks sub-panel's layer thumbnails (the photo with each layer's
    /// mask painted on), in layer order, and the photo they're of.
    mask_thumbs: Vec<Arc<RenderImage>>,
    mask_thumbs_for: Option<u64>,
    /// A render is running on the background executor.
    busy: bool,
    /// Adjustments changed while busy; render again when it finishes.
    pending: bool,
    /// The sharp render of the visible part when zoomed in.
    pub(crate) detail: super::detail_view::DetailView,
}

impl LivePreview {
    pub(crate) fn image(&self) -> Option<Arc<RenderImage>> {
        self.image.clone()
    }

    pub(crate) fn before(&self) -> Option<Arc<RenderImage>> {
        self.before.clone()
    }

    fn show_before(&mut self, image: Arc<RenderImage>, key: (u64, DevelopSettings)) {
        if let Some(old) = self.before.replace(image) {
            self.retire(old);
        }
        self.before_key = Some(key);
    }

    fn retire(&mut self, image: Arc<RenderImage>) {
        self.retired.push((image, 0));
    }

    /// Hands an image the viewer no longer shows over to be freed safely
    /// (see `release_retired`).
    pub(crate) fn retire_image(&mut self, image: Arc<RenderImage>) {
        self.retire(image);
    }

    /// Layer `index`'s thumbnail, if the last render made one for `asset`
    /// with `count` layers (an older one would show the wrong mask).
    pub(crate) fn mask_thumb(&self, asset: u64, count: usize, index: usize) -> Option<Arc<RenderImage>> {
        if self.mask_thumbs_for != Some(asset) || self.mask_thumbs.len() != count {
            return None;
        }
        self.mask_thumbs.get(index).cloned()
    }

    fn show_mask_thumbs(&mut self, thumbs: Vec<Arc<RenderImage>>, asset: u64) {
        for old in std::mem::replace(&mut self.mask_thumbs, thumbs) {
            self.retire(old);
        }
        self.mask_thumbs_for = Some(asset);
    }

    /// Pixel size of the current frame.
    pub(crate) fn size(&self) -> Option<(f32, f32)> {
        self.image.as_ref().map(|image| {
            let size = image.size(0);
            (size.width.0 as f32, size.height.0 as f32)
        })
    }

    /// Swaps in a freshly rendered frame, retiring the one it replaces.
    pub(crate) fn shown_crop_full(&self) -> bool {
        self.shown_crop_full
    }

    fn show(&mut self, image: Arc<RenderImage>, frame: FrameSettings, mask: MaskView, crop_full: bool) {
        if let Some(old) = self.image.replace(image) {
            self.retire(old);
        }
        self.shown_frame = frame;
        self.shown_mask = mask;
        self.shown_crop_full = crop_full;
    }

    /// Forgets the current frame (another photo was selected, caches were
    /// cleared). The viewer falls back to the photo's file until the next
    /// render arrives.
    pub(crate) fn clear(&mut self) {
        if let Some(old) = self.image.take() {
            self.retire(old);
        }
        if let Some(old) = self.before.take() {
            self.retire(old);
        }
        self.before_key = None;
        for old in std::mem::take(&mut self.mask_thumbs) {
            self.retire(old);
        }
        self.mask_thumbs_for = None;
        for old in self.detail.take() {
            self.retire(old);
        }
        self.shown_frame = FrameSettings::default();
        self.shown_mask = MaskView::default();
        self.shown_crop_full = false;
    }

    /// Frees the GPU memory of retired frames. Call once per render.
    ///
    /// A frame is only freed on the third render pass after it was
    /// replaced. GPUI destroys an image's texture immediately, but the
    /// frame drawn just before may still be running on the GPU and reading
    /// it; freeing it then faults the GPU, and GPUI waits forever for that
    /// frame (the app froze mid slider drag). GPUI waits for each frame
    /// to finish before drawing the next, so two passes later nothing in
    /// flight can still be using it; the third is a margin.
    pub(crate) fn release_retired(&mut self, window: &mut Window) {
        const PASSES: u8 = 2;
        self.retired.retain_mut(|(image, passes)| {
            if *passes >= PASSES {
                let _ = window.drop_image(image.clone());
                false
            } else {
                *passes += 1;
                true
            }
        });
    }
}

impl Workspace {
    /// The frame the Develop viewer should show around the photo right now.
    /// Editing tools and the zoomed-in view work on the bare photo (their
    /// overlays and detail renders are measured against it), so the frame
    /// steps aside for them.
    pub(crate) fn frame_in_view(&self) -> FrameSettings {
        use crate::workspace::Mode;
        let Some(asset) = self.catalog.selected_asset() else {
            return FrameSettings::default();
        };
        // What's rendered: the photo's settings, or the hovered preset's
        // preview of them (which keep the photo's frame, so the preview
        // stays inside it).
        let frame = self.preview_override.unwrap_or(asset.develop).effective().frame;
        if self.mode == Mode::Develop
            && frame.is_active()
            && self.active_photo_tool().is_none()
            && self.develop_ui.zoom.scale.is_none()
        {
            frame
        } else {
            FrameSettings::default()
        }
    }

    /// The mask layer to paint over the preview (one hovered in the Masks
    /// sub-panel, else the selected one while "Show mask" is on) and the
    /// group left out to compare without it (the selected one's, while its
    /// Before is held).
    pub(crate) fn mask_in_view(&self) -> MaskView {
        use crate::workspace::Mode;
        let colour = self.settings.develop.mask_overlay.rgb();
        let Some(asset) = self.catalog.selected_asset() else {
            return MaskView { colour, ..Default::default() };
        };
        let ui = &self.develop_ui.gradients;
        let list = &asset.develop.gradients;
        let live = self.mode == Mode::Develop && self.preview_override.is_none();
        let selected = ui.selected.filter(|ix| live && *ix < list.len());
        let fitted = self.develop_ui.zoom.scale.is_none();
        let hovered = ui
            .hover_layer
            .filter(|ix| live && fitted && self.develop_ui.masks_panel && *ix < list.len());
        MaskView {
            overlay: hovered.or(selected.filter(|_| ui.show_mask && fitted)),
            colour,
            // Only while the Masks panel shows the compare button.
            without: selected
                .filter(|_| ui.compare && self.develop_ui.masks_panel)
                .map(|ix| list.group_base(ix)),
        }
    }

    /// Re-renders the preview when the frame that ought to be around it
    /// isn't (a tool was picked, or the view zoomed). Called as the window
    /// is drawn.
    pub(crate) fn sync_frame_preview(&mut self, cx: &mut Context<Self>) {
        if self.live_preview.image().is_none() || !self.wants_live_preview() {
            return;
        }
        if self.frame_in_view() != self.live_preview.shown_frame
            || self.mask_in_view() != self.live_preview.shown_mask
            || self.crop_in_view() != self.live_preview.shown_crop_full
        {
            self.request_preview_update(cx);
        }
    }

    /// Whether something on screen shows the selected photo rendered with
    /// its edits: Develop, Before / After, the Library's Presets panel, or
    /// the Library loupe for an edited photo.
    pub(crate) fn wants_live_preview(&self) -> bool {
        use crate::workspace::{LibraryView, Mode};
        let edited = self
            .catalog
            .selected_asset()
            .is_some_and(|a| a.develop.is_edited());
        self.mode == Mode::Develop
            || self.ba_active()
            || self.library_presets_open()
            // Not in the cull view: decoding there would slow culling.
            || (self.mode == Mode::Library
                && self.library_view == LibraryView::Loupe
                && !self.cull_view
                && edited)
    }

    /// After the selected photo's edits changed: re-renders its preview if
    /// one is on screen, decoding the photo first if it isn't yet.
    pub(crate) fn refresh_live_preview(&mut self, cx: &mut Context<Self>) {
        if !self.wants_live_preview() {
            return;
        }
        let selected = self.catalog.selected_asset().map(|a| a.id);
        if selected.is_some() && self.source_image_for != selected {
            self.load_source_image(cx);
        } else {
            self.request_preview_update(cx);
        }
    }

    /// Re-renders the develop pipeline for the current asset's adjustments.
    /// Coalesces rapid changes (e.g. a slider drag) into a single trailing
    /// render instead of queueing one render per mouse-move event.
    pub(crate) fn request_preview_update(&mut self, cx: &mut Context<Self>) {
        if self.live_preview.busy {
            self.live_preview.pending = true;
            return;
        }

        let Some(source) = self.source_image.clone() else {
            return;
        };
        let Some(asset) = self.catalog.selected_asset() else {
            return;
        };
        if self.source_image_for != Some(asset.id) {
            return;
        }

        // A hovered preset is previewed without touching the photo.
        let crop_full = self.crop_in_view();
        let mut settings = self.preview_override.unwrap_or(asset.develop);
        if crop_full {
            // The Crop tool shows the whole canvas (straightened, with its
            // perspective) to drag the box on.
            settings.crop.rect = (0.0, 0.0, 1.0, 1.0);
        }
        let asset_id = asset.id;
        let epoch = self.preview_epoch;
        let clipping = ClipWarnings {
            shadows: self.histogram_ui.show_shadow_clipping,
            highlights: self.histogram_ui.show_highlight_clipping,
        };
        // The before image only depends on the photo and its geometry, so it
        // is rendered once, not on every slider step.
        let frame = self.frame_in_view();
        let mask = self.mask_in_view();
        // Comparing one mask: the photo without that group's adjustments
        // (the overlay, drawn from the real settings, still shows it).
        let mut settings = settings;
        let shown = settings;
        if let Some(base) = mask.without {
            if let Some(g) = settings.gradients.get_mut(base) {
                g.hidden = true;
            }
        }
        let oriented = (asset.width.max(1) as f32, asset.height.max(1) as f32);
        // Distortion correction reshapes the photo (it scales the edges),
        // so the before keeps it like the crop: otherwise Before looks
        // zoomed and the split's halves don't line up.
        let geometry = DevelopSettings {
            frame,
            lens_distortion: settings.lens_distortion,
            crop: settings.crop,
            rotation_degrees: settings.rotation_degrees,
            flip_horizontal: settings.flip_horizontal,
            flip_vertical: settings.flip_vertical,
            ..DevelopSettings::default()
        };
        let proof = self.develop_ui.proof.settings();
        // The Masks sub-panel shows each layer's mask on a small copy.
        let thumbs_wanted = self.mode == crate::workspace::Mode::Develop
            && self.develop_ui.masks_panel
            && self.preview_override.is_none()
            && !shown.gradients.is_empty();
        let photo = source.origin();
        let before_key = (asset_id, geometry);
        let need_before =
            self.ba_active() && self.live_preview.before_key.as_ref() != Some(&before_key);
        self.live_preview.busy = true;
        self.live_preview.pending = false;

        // The frame, its clipping warnings and the histogram all come
        // from one GPU pass (or the CPU fallback); nothing per-pixel is
        // left to do here.
        let framing = frame;
        let render = cx.background_executor().spawn(async move {
            let mut frame = rustyedit_processing::render_preview(&source, &settings, clipping);
            let thumbs = thumbs_wanted
                .then(|| mask_thumbnails(&frame.bgra, &shown, oriented, photo, mask.colour));
            // Soft proof (and the gamut warning) on top of the frame.
            if let Some(proof) = &proof {
                rustyedit_processing::apply_proof(&mut frame.bgra, proof);
            }
            if let Some(layer) = mask.overlay {
                rustyedit_processing::overlay_mask(
                    &mut frame.bgra,
                    &shown,
                    layer,
                    oriented,
                    source.origin(),
                    mask.colour,
                );
            }
            if framing.is_active() {
                frame.bgra = rustyedit_processing::frame_bgra(&frame.bgra, &framing);
            }
            let before = need_before.then(|| {
                let mut plain = rustyedit_processing::render_preview(
                    &source,
                    &geometry,
                    ClipWarnings::default(),
                );
                if let Some(proof) = &proof {
                    rustyedit_processing::apply_proof(&mut plain.bgra, proof);
                }
                if framing.is_active() {
                    plain.bgra = rustyedit_processing::frame_bgra(&plain.bgra, &framing);
                }
                to_render_image(plain.bgra)
            });
            (to_render_image(frame.bgra), frame.histogram, before, thumbs)
        });

        cx.spawn(async move |this, cx| {
            let (image, histogram, before, thumbs) = render.await;
            this.update(cx, |this, cx| {
                this.live_preview.busy = false;
                // A render for a photo that's no longer selected is dropped
                // without ever reaching the GPU.
                if this.preview_epoch == epoch {
                    this.live_preview.show(image, framing, mask, crop_full);
                    if let Some(before) = before {
                        this.live_preview.show_before(before, before_key);
                    }
                    if let Some(thumbs) = thumbs {
                        this.live_preview.show_mask_thumbs(thumbs, asset_id);
                    }
                    this.develop_histogram = Some((asset_id, Arc::new(histogram)));
                }
                if this.live_preview.pending {
                    this.request_preview_update(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Longest edge of a layer thumbnail, in pixels (shown at half that on a
/// Retina display).
const THUMB_EDGE: u32 = 112;

/// A small copy of `frame` per mask layer, dimmed, with the layer's mask
/// painted on in `colour`: a mask's whole combined shape, a part's own.
fn mask_thumbnails(
    frame: &RgbaImage,
    settings: &DevelopSettings,
    oriented: (f32, f32),
    photo: u64,
    colour: [u8; 3],
) -> Vec<Arc<RenderImage>> {
    let (w, h) = frame.dimensions();
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let scale = THUMB_EDGE as f32 / w.max(h) as f32;
    let (tw, th) = (
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
    );
    let mut small = image::imageops::thumbnail(frame, tw, th);
    // Dimmed, so the mask's colour stands out.
    for px in small.pixels_mut() {
        for c in &mut px.0[..3] {
            *c = (*c as f32 * 0.55) as u8;
        }
    }
    let list = &settings.gradients;
    (0..list.len())
        .map(|ix| {
            let mut thumb = small.clone();
            if list.combine_of(ix) == rustyedit_core::MaskCombine::New {
                rustyedit_processing::overlay_mask(&mut thumb, settings, ix, oriented, photo, colour);
            } else {
                // A part on its own, as if it were a mask by itself.
                let mut alone = *settings;
                alone.gradients = rustyedit_core::Gradients::default();
                alone.gradients.push(rustyedit_core::Gradient {
                    combine: rustyedit_core::MaskCombine::New,
                    hidden: false,
                    ..list.as_slice()[ix]
                });
                rustyedit_processing::overlay_mask(&mut thumb, &alone, 0, oriented, photo, colour);
            }
            to_render_image(thumb)
        })
        .collect()
}

/// Wraps a BGRA frame as an image GPUI can upload as-is.
fn to_render_image(bgra: RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![Frame::new(bgra)]))
}
