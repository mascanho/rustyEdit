<div align="center">

<h1>RustyEdit</h1>

<img src="assets/icon.png" width="128" height="128" alt="RustyEdit icon">

![Rust](https://img.shields.io/badge/Rust-red.svg?style=for-the-badge&logo=rust)
![GPUI](https://img.shields.io/badge/UI-GPUI-7C3AED?style=for-the-badge)
![wgpu](https://img.shields.io/badge/GPU-wgpu-38B2AC?style=for-the-badge)
![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-black?style=for-the-badge)

##### A fast, Lightroom-inspired photo cataloguing and editing app, written entirely in Rust.
Non-destructive RAW development, a GPU-accelerated 16-bit pipeline, and a native desktop app with no Electron, no web view, no telemetry.

</div>

---

## RustyEdit

RustyEdit is a local-first photo cataloguing and editing app: import folders of RAW and ordinary images, cull and organise them, develop them with a full non-destructive editing toolkit, then export or lay them out in a printable zine. Everything — the RAW decoder, the edit pipeline, the UI — is Rust; the window and every widget are drawn directly through [GPUI](https://www.gpui.rs/) (the UI framework behind Zed), with [wgpu](https://wgpu.rs/) running the edit pipeline on the GPU in 16-bit floats end to end, and a CPU path as the reference and fallback.

There's no cloud sync, no account, no subscription. Your catalog, your edits and your originals stay on your disk; sidecar/XMP support means your edits are readable by other tools too.

This is an active, evolving personal project — expect rough edges, and treat it as pre-release software.

## ⭐ Highlights

- **Non-destructive RAW development** — exposure, white balance, tone curves, Color Mixer and Color Grading wheels, detail and lens corrections, all editable at any time, with full undo/redo history per photo;
- **GPU-accelerated pipeline** — every stage (demosaic through output colour conversion) runs on the GPU in 16-bit float when one is available, with a matching CPU path as a tested fallback;
- **Multi-photo editing** — move a slider, drag a curve point, reposition a Color Mixer puck or a Color Grading wheel with several photos selected, and every selected photo moves together, Lightroom's Auto-Sync style;
- **HDR merge** — fuse a bracketed set of same-framing exposures into one well-exposed photo (Mertens-style exposure fusion, blended across a Laplacian pyramid so there's no seam);
- **Smart culling** — automatic sharpness/exposure scoring picks the best of a burst, flags soft or badly-exposed shots, for fast first passes over a big import;
- **Masks that combine** — gradient, brush, range and one-click automatic masks (subject, sky, background), added, subtracted or intersected into one, each with its own adjustments, all managed in a dedicated Masks panel;
- **Lens Blur** — a synthetic, shape-and-falloff-tunable depth-of-field effect, GPU and CPU paths;
- **Zines** — lay photos out on pages (mat, shadow, rounded corners, tilt) and export a PDF, a booklet-fold sheet, a web page, or an EPUB;
- **Crash-safe** — automatic rolling catalog backups and unclean-exit detection, so a crash doesn't cost you a session's edits;
- **Fully remappable keyboard shortcuts**, a command palette, and an in-app shortcut cheat sheet;

## 🤘 Features

### 📚 Library & Culling

- Grid and filmstrip views, a large single-photo Loupe, side-by-side Compare and multi-photo Survey;
- Stacks (by hand or auto, by capture time), virtual copies, albums/collections, keyword tagging with autocomplete;
- Search and facet filters — colour label, camera, lens, file type, year, ISO, capture date, focal length, orientation, sharpness, missing metadata, edited state;
- Smart culling: **Pick best of each burst**, **Reject soft photos**, **Reject bad exposures**, plus flags, 0–5 star ratings and colour labels;
- Exact and visually-similar duplicate detection (sampled content hash + perceptual hash);
- A folder-tree Navigator, multiple named catalogs, and folder sync that picks up new/removed files without losing existing edits;

### 🎛️ Develop

- The full tonal toolkit — Exposure, Contrast, Highlights, Shadows, Whites, Blacks, Texture, Clarity, Dehaze, Vibrance, Saturation;
- **Tone Curve** (master + RGB channels), **Color Mixer** (hue/saturation/luminance per colour band) and four-way **Color Grading** wheels (shadows, midtones, highlights, global);
- **Crop & Straighten** with shape presets, plus automatic upright/level detection;
- **Lens Corrections** — distortion, vignetting and chromatic aberration, matched against the [Lensfun](https://lensfun.github.io) database (if installed) or fitted automatically from the photo itself;
- **Retouch** (Heal/Clone spot removal) and **Content-aware Remove**;
- **Linear and Radial Gradient masks**, brush and range masks, each with its own local adjustments;
- **Automatic masks** — select the subject, the sky or the background in one click. Small models find them on this computer (the subject model ships with the app; the sky model is a one-time 176 MB download, after asking); refine them with the brush or a brightness/colour range;
- **Combine masks** — add, subtract or intersect any mask with another to shape one ("the subject, minus the brushed-out hand", "the sky, only in the top third"). Pick a mask, choose **Add**, **Subtract** or **Intersect**, then draw, paint or click the part with any mask tool; parts stay listed under their mask (+, −, ∩) and can be switched, hidden or split off later;
- **Masks panel and sub-panel** — the rail's Masks tab opens a column of mask layers beside the editing panel: icon tiles for every mask tool, each layer with a thumbnail of the photo with its mask painted on (hover one to see its mask on the photo), parts indented under their mask with their add / subtract / intersect badge, the selected mask's card ending in buttons to combine, reorder, duplicate and delete, and a **Done** button that puts the mask tools away and returns to the adjustments. The editing panel then gives its whole height to the selected mask's shape, adjustments and colour grading;
- **Mask overlay and before / after** — show a mask's combined area over the photo in red, green, blue, yellow, magenta or white (remembered between sessions), and compare the photo with and without one mask while every other edit stays on;
- **Lens Blur** — adjustable amount, boost, falloff and bokeh shape, with a focus point/plane picked on the photo;
- **Frames** — mats, instant-film borders, film rebates, gilded mouldings;
- Composition guides (thirds, a finer grid, golden ratio, a Fibonacci spiral, golden triangles, diagonals, centre cross);
- Camera matching, Match Look (fit a photo's tones/cast/grade to a reference image), and "new preset from a photo";
- Fujifilm film-simulation recipe import, turned straight into Develop settings;
- Soft-proofing against another colour space, with out-of-gamut warnings;
- A sharp full-resolution detail view when zoomed in past what the working preview can show;

### 🕘 History, Snapshots & Undo

- A full change log per photo, oldest to newest, each step hoverable for an instant before/after preview;
- Named snapshots to keep alternative edits and return to them;
- Undo/redo across flags, ratings, labels and every Develop change, including multi-photo edits as one step;
- Copy/paste edits, "sync settings" (chosen sections only) across a selection, and a one-click reset;

### 📤 Export & 📰 Zines

- JPEG, PNG, TIFF and BMP, 8- or 16-bit, with resizing, output sharpening, colour-space conversion and a configurable text watermark;
- Export presets (Web, Instagram, Client proofs, …) and live preview tiles showing exactly what will be written;
- **Zines**: lay out photos on pages — framed with shadow, mat, rounded corners and tilt — and export a print-ready PDF (flat pages or a booklet-fold sheet), a standalone web page, or an EPUB;

### 🗄️ Catalog, Backups & Recovery

- Automatic rolling catalog backups and unclean-exit (crash) detection, offering the latest backup back on the next launch;
- Manual backup/restore, catalog optimisation, and thumbnail/preview cache management;
- XMP sidecar read/write, so edits are visible to (and readable from) other tools;

### ⌨️ Built your way

- A searchable command palette for every action in the app;
- Every keyboard shortcut is remappable from a live recorder in Settings, with an in-app cheat sheet (`?`);

## 🏗️ Architecture

RustyEdit is a Rust workspace of six crates:

- **`rustyedit-core`** — the domain model: assets, catalogs, Develop settings, curves, history, presets. No UI or filesystem dependency, so it's cheap to test in isolation.
- **`rustyedit-processing`** — the non-destructive edit pipeline: RAW development, lens/geometry corrections, tone/colour/detail, finishing (curves, mixer, grading, local adjustments through combined masks), crop, HDR merge, lens blur, and colour-space conversion. Every stage runs on the GPU (via [wgpu](https://wgpu.rs/)) in 16-bit floats when one's available, with CPU implementations as the reference and fallback.
- **`rustyedit-io`** — filesystem concerns: folder scanning, thumbnail generation and caching, catalog persistence, XMP sidecars, zine rendering (PDF/web/EPUB), kept free of any UI dependency so it can run on background threads.
- **`rustyedit-automask`** — automatic subject and sky masks: runs the models in [`assets/models`](assets/models/README.md) with [ONNX Runtime](https://onnxruntime.ai/) (through [`ort`](https://crates.io/crates/ort)) and fits their answers to the photo's edges.
- **`rustyedit-ui`** — shared GPUI widgets: sliders, panels, icons, the design system the rest of the app is built from.
- **`rustyedit`** (`crates/app`) — the window, menus, keybindings, and every screen (Library, Develop, Export, Zines), built on [GPUI](https://www.gpui.rs/).

RAW decoding is handled by [`rawler`](https://crates.io/crates/rawler); colour management by [`moxcms`](https://crates.io/crates/moxcms); vector rendering (watermarks, the app icon) by [`resvg`](https://crates.io/crates/resvg).

GPUI targets macOS, Windows and Linux; RustyEdit is developed and tested mainly on macOS so far.

## 🛠️ Building from source

```bash
git clone https://github.com/mascanho/rustyEdit.git
cd rustyEdit
cargo run -p rustyedit
```

The first build downloads a prebuilt ONNX Runtime library (for the automatic masks), which is linked into the app; later builds use the cached copy.

### 📦 Installing and the app icon

Each platform gets the RustyEdit icon (the robot with a lens for a forehead) wherever the system shows apps:

| Platform | How | Where the icon shows |
| -------- | --- | -------------------- |
| **macOS** | `./scripts/bundle-mac.sh` builds `target/release/bundle/RustyEdit.app`; drag it into `/Applications` | Finder, Spotlight, Launchpad and the Dock (a bare `cargo run` sets the Dock icon too) |
| **Windows** | `cargo build --release -p rustyedit`; the icon is embedded in `target\release\rustyedit.exe` (needs the MSVC build tools' `rc.exe`, or `windres` with MinGW) | Explorer, the taskbar, Alt-Tab and the title bar |
| **Linux** | `./scripts/install-linux.sh` installs the binary, a `rustyedit.desktop` launcher and the icons into `~/.local` (`PREFIX=/usr/local` for every user) | The app menu, dock / taskbar and window switcher (Wayland and X11) |

The icon is drawn once, in [`assets/icon.svg`](assets/icon.svg). After editing it, `cargo run -p rustyedit-processing --example render_icon` regenerates `icon.png`, the Windows `icon.ico`, the Linux sizes in `assets/linux/icons` and (on a Mac) `icon.icns`.

## ⌨️ A few keymaps

The full list is live in-app: press **?** (or Shift+/) for the shortcut sheet, or **⌘K** for the command palette. Every shortcut can be remapped in Settings.

|      Keys       | Result                      |
| :--------------: | --------------------------- |
|        G         | Library                     |
|        D         | Develop                     |
|        L         | Loupe / grid                |
|        E         | Export                      |
|        M         | Linear gradient mask         |
|       ⇧M        | Radial gradient mask         |
|       Esc        | Cancel a mask combine / before view, put down a tool, back to the Library |
| ⌘O | Import a folder              |
|        P         | Pick                         |
|        X         | Reject                       |
|      0 – 5       | Star rating                  |
|      6 – 9       | Colour label                 |
| ⌘Z / ⌘⇧Z | Undo / redo           |
| ⌘'          | Create virtual copy          |
| ⌘⇧S | Sync settings                |
|  ⌘K  | Command palette              |

