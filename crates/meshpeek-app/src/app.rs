//! The MeshPeek window: menus, toolbar, objects tree, 3D view, status bar and dialogs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, Color32, Key, KeyboardShortcut, Modifiers, RichText, Stroke};
use eframe::egui_wgpu::RenderState;
use meshpeek_core::{ObjectKind, SUPPORTED_EXTENSIONS};
use meshpeek_render::{ObjectId, Palette, Style};

use crate::arrange;
use crate::browser::{self, Browser};
use crate::help;
use crate::loading::{self, LoadResult};
use crate::preferences;
use crate::settings::{Settings, material, rgb};
use crate::sources;
use crate::spacemouse::{self, Motion};
use crate::updates::Updates;
use crate::viewport::{View, Viewport};

mod windows;

/// One row of the objects tree.
struct Entry {
    /// The object in the renderer.
    id: ObjectId,
    name: String,
    kind: ObjectKind,
    /// Index into the entries of the model a support belongs to.
    parent: Option<usize>,
    visible: bool,
    /// The file it was loaded from.
    source: PathBuf,
    triangles: usize,
    /// The mesh has colours of its own (3MF, PLY, OBJ), drawn instead of the model colour.
    own_colours: bool,
    /// Label/value pairs for the information window.
    info: Vec<(String, String)>,
}

/// Colours handed out to the models in turn by "Colour objects".
const MODEL_COLORS: [[u8; 3]; 8] = [
    [0x4e, 0x9a, 0xe6],
    [0xe6, 0x6a, 0x4e],
    [0x5c, 0xc2, 0x7a],
    [0xe6, 0xc2, 0x4e],
    [0xb0, 0x6a, 0xe6],
    [0x4e, 0xd6, 0xd6],
    [0xe6, 0x6a, 0xb0],
    [0xa0, 0xa8, 0xb4],
];

/// Tabs of the side panel.
#[derive(Clone, Copy, PartialEq)]
enum PanelTab {
    Objects,
    Files,
}

/// A neighbouring file loaded ahead of the arrow keys.
enum Preload {
    /// Still loading; `wanted` once the user stepped to it (it then goes straight into the scene).
    Loading { wanted: bool },
    /// Loaded and on the GPU, waiting to be shown.
    Ready(LoadResult),
}

/// Coloured toolbar icons (PNG files in assets/toolbar, made by make_toolbar_icons.py).
struct ToolIcons {
    open: egui::TextureHandle,
    folder: egui::TextureHandle,
    clear: egui::TextureHandle,
    objects: egui::TextureHandle,
    eye: egui::TextureHandle,
    colours: egui::TextureHandle,
    file_colours: egui::TextureHandle,
    arrange: egui::TextureHandle,
    /// The application icon, shown large in the About window.
    app: egui::TextureHandle,
}

impl ToolIcons {
    /// Decode the embedded PNGs into textures.
    fn load(ctx: &egui::Context) -> Self {
        let texture = |name: &str, png: &[u8]| {
            let image = image::load_from_memory(png).expect("toolbar icon").to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
            ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
        };
        Self {
            open: texture("open", include_bytes!("../assets/toolbar/open.png")),
            folder: texture("folder", include_bytes!("../assets/toolbar/folder.png")),
            clear: texture("clear", include_bytes!("../assets/toolbar/clear.png")),
            objects: texture("objects", include_bytes!("../assets/toolbar/objects.png")),
            eye: texture("eye", include_bytes!("../assets/toolbar/eye.png")),
            colours: texture("colours", include_bytes!("../assets/toolbar/colours.png")),
            file_colours: texture("file_colours", include_bytes!("../assets/toolbar/file_colours.png")),
            arrange: texture("arrange", include_bytes!("../assets/toolbar/arrange.png")),
            app: texture("app", include_bytes!("../assets/icon.png")),
        }
    }
}

/// The application: loaded objects, panels, windows and the 3D view.
pub struct MeshPeekApp {
    tool_icons: ToolIcons,
    render_state: RenderState,
    viewport: Viewport,
    /// Saved preferences.
    settings: Settings,
    /// Settings being edited in the Preferences window (previewed live), if it is open.
    draft: Option<Settings>,
    /// Page shown in the Preferences window.
    preferences_section: preferences::Section,
    /// Rows of the objects tree; a model's supports follow it.
    entries: Vec<Entry>,
    /// Build plates in the scene, with the file each came from.
    plates: Vec<(PathBuf, meshpeek_core::Plate)>,
    /// Objects that could not be loaded, as `"<name>: <reason>"`.
    skipped: Vec<String>,
    /// Files in the scene, in the order they were opened (for Reload).
    loaded_paths: Vec<PathBuf>,
    /// Loads still running (one per opened path: a folder counts once until its last file arrives).
    pending: usize,
    /// Files were opened into an empty scene: keep framing until all of them have arrived.
    fit_until_loaded: bool,
    /// Loader threads send their results here. Replaced on Clear, so loads still running for the old scene
    /// send into the void.
    results: (Sender<LoadResult>, Receiver<LoadResult>),
    /// A file was added to the recent files since the settings were last saved.
    recent_unsaved: bool,
    /// The previous and next file of the folder (or archive), loaded in the background once the scene has
    /// finished loading, so the arrow keys show them at once.
    preloaded: HashMap<PathBuf, Preload>,
    /// Preload threads send their results here.
    preload_results: (Sender<LoadResult>, Receiver<LoadResult>),
    /// The file whose neighbours were preloaded last.
    preloaded_for: Option<PathBuf>,
    /// Text of the status bar.
    status: String,
    wireframe: bool,
    /// The side panel is shown.
    show_objects: bool,
    show_toolbar: bool,
    panel_tab: PanelTab,
    /// The Files tab: location, listings and selection.
    browser: Browser,
    /// Give every model its own colour instead of the preferences colour.
    color_models: bool,
    /// Entry whose information window is open.
    info_for: Option<usize>,
    show_about: bool,
    show_controls: bool,
    show_guide: bool,
    /// Help → Check for updates: its window and last result.
    updates: Updates,
    /// GPU name and backend, for the About window.
    adapter: String,
    /// Latest input from a space mouse, written by its reader thread.
    space_mouse: spacemouse::Shared,
    /// Connected space mouse, for the About window.
    space_device: Option<String>,
    /// `MESHPEEK_SNAPSHOT=<file.png>`: once loading has finished, save a screenshot and quit (for tests).
    snapshot: Option<(PathBuf, u32)>,
}

/// The colour "Colour objects" gives the model with this `ordinal` (its position among the models).
fn model_colour(ordinal: usize) -> [u8; 3] {
    MODEL_COLORS[ordinal % MODEL_COLORS.len()]
}

/// Neighbouring files larger than this are not preloaded.
const PRELOAD_MAX_BYTES: u64 = 300 << 20;

/// Extra indent of a model's supports under it in the objects tree.
const CHILD_INDENT: f32 = 16.0;

/// Open files.
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
/// Remove everything from the scene.
const CLEAR: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::W);
/// Open the Preferences window.
const PREFERENCES: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma);
/// Show the controls reference.
const CONTROLS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F1);

impl MeshPeekApp {
    /// Set up the app (settings, theme, renderer, space mouse) and start loading `files`.
    pub fn new(cc: &eframe::CreationContext<'_>, files: Vec<PathBuf>) -> Self {
        let render_state = cc.wgpu_render_state.clone().expect("MeshPeek needs the wgpu renderer");
        let info = render_state.adapter.get_info();
        let adapter = format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type);
        log::info!("rendering with {adapter}");
        let mut app = Self {
            tool_icons: ToolIcons::load(&cc.egui_ctx),
            viewport: Viewport::new(&render_state),
            render_state,
            settings: Settings::load(),
            draft: None,
            entries: Vec::new(),
            plates: Vec::new(),
            skipped: Vec::new(),
            loaded_paths: Vec::new(),
            pending: 0,
            fit_until_loaded: false,
            results: channel(),
            recent_unsaved: false,
            preloaded: HashMap::new(),
            preload_results: channel(),
            preloaded_for: None,
            preferences_section: preferences::Section::default(),
            status: "Open or drop STL, OBJ, PLY, 3MF, LYS, CHITUBOX, CTP, CTB, AGS or VOXL files".into(),
            wireframe: false,
            show_objects: true,
            show_toolbar: true,
            panel_tab: PanelTab::Objects,
            browser: Browser::default(),
            color_models: false,
            info_for: None,
            show_about: false,
            show_controls: false,
            show_guide: false,
            updates: Updates::default(),
            adapter,
            space_mouse: spacemouse::start(cc.egui_ctx.clone()),
            space_device: None,
            snapshot: std::env::var_os("MESHPEEK_SNAPSHOT").map(|p| (PathBuf::from(p), 0)),
        };
        app.open_files(&cc.egui_ctx, files);
        app
    }

    // --- loading -----------------------------------------------------------------------------------

    /// Open files and folders (all models inside). An archive lists its models in the Files tab like a folder
    /// and opens only the first one; the others open from there (or with the arrow keys).
    fn open_files(&mut self, ctx: &egui::Context, paths: impl IntoIterator<Item = PathBuf>) {
        let mut paths: Vec<PathBuf> = paths.into_iter().collect();
        for path in &mut paths {
            if path.is_file() && sources::is_archive(path) {
                let archive = path.clone();
                match self.browse(Some(archive.clone())).ok().and_then(|_| self.first_model(&archive)) {
                    Some(first) => *path = first,
                    None => self.status = format!("Could not open {}: no model files inside", archive.display()),
                }
            }
        }
        if let Some(first) = paths.first() {
            let inside = self.browser.root().is_some_and(|root| first.starts_with(root));
            if !inside {
                let root = if first.is_dir() { Some(first.clone()) } else { first.parent().map(Path::to_path_buf) };
                let _ = self.browse(root);
            }
        }
        for path in &paths {
            if !self.loaded_paths.contains(path) {
                self.loaded_paths.push(path.clone()); // what Reload opens again
            }
        }
        if self.entries.is_empty() && self.pending == 0 {
            self.fit_until_loaded = true;
        }
        let paths: Vec<PathBuf> = paths.into_iter().filter(|path| !self.take_preloaded(path)).collect();
        // folders are searched and archive members unpacked on the loader thread, not here
        for path in paths {
            self.status = format!("Loading {}…", file_name(&path));
            self.pending += 1;
            let device = self.render_state.device.clone();
            loading::spawn(path, self.settings.load_options(), device, self.results.0.clone(), ctx.clone());
        }
    }

    /// Use the preloaded copy of `path` if there is one: a finished one is handed to [`Self::receive_loads`],
    /// one still loading is marked as wanted. Returns whether `path` is taken care of.
    fn take_preloaded(&mut self, path: &Path) -> bool {
        let options = self.settings.load_options();
        match self.preloaded.remove(path) {
            Some(Preload::Ready(result)) if result.options == options => {
                self.pending += 1;
                let _ = self.results.0.send(result);
                true
            }
            Some(Preload::Loading { .. }) => {
                self.pending += 1;
                self.status = format!("Loading {}…", file_name(path));
                self.preloaded.insert(path.to_path_buf(), Preload::Loading { wanted: true });
                true
            }
            _ => false,
        }
    }

    /// File preloads that finished: keep them, or pass them on if the user already stepped to them.
    fn receive_preloads(&mut self) {
        while let Ok(result) = self.preload_results.1.try_recv() {
            match self.preloaded.get(&result.path) {
                Some(Preload::Loading { wanted: true }) => {
                    self.preloaded.remove(&result.path);
                    let _ = self.results.0.send(result); // `pending` already counts it
                }
                Some(Preload::Loading { wanted: false }) if result.options == self.settings.load_options() => {
                    self.preloaded.insert(result.path.clone(), Preload::Ready(result));
                }
                _ => {} // no longer a neighbour, or loaded with old options: drop it (frees its GPU memory)
            }
        }
    }

    /// Once a single file is fully shown, load its previous and next file in the background (and forget
    /// preloads that are no longer neighbours).
    fn preload_neighbours(&mut self, ctx: &egui::Context) {
        if self.pending > 0 {
            return;
        }
        let single = match self.loaded_paths.as_slice() {
            [path] if !self.entries.is_empty() => Some(path.clone()),
            _ => None,
        };
        let Some(current) = single.filter(|_| self.settings.preload_neighbours) else {
            self.preloaded.clear();
            self.preloaded_for = None;
            return;
        };
        if self.preloaded_for.as_ref() == Some(&current) {
            return; // already done for this file (listing the folder every frame would be wasteful)
        }
        self.preloaded_for = Some(current.clone());
        let mut wanted: Vec<PathBuf> = [self.neighbour(-1), self.neighbour(1)].into_iter().flatten().collect();
        wanted.dedup();
        wanted.retain(|p| *p != current);
        self.preloaded.retain(|path, _| wanted.contains(path));
        // a huge neighbour would hold a lot of GPU memory for a file that may never be shown
        let small = |path: &Path| std::fs::metadata(path).is_ok_and(|m| m.len() <= PRELOAD_MAX_BYTES);
        for path in wanted {
            let in_archive = sources::archive_of(&path).is_some(); // members are only read when loaded
            if !self.preloaded.contains_key(&path) && (in_archive || small(&path)) {
                self.preloaded.insert(path.clone(), Preload::Loading { wanted: false });
                let device = self.render_state.device.clone();
                let done = self.preload_results.0.clone();
                loading::spawn(path, self.settings.load_options(), device, done, ctx.clone());
            }
        }
    }

    /// Add the files whose loading finished to the scene and the objects tree.
    fn receive_loads(&mut self) {
        while let Ok(LoadResult { path, result, seconds, last, .. }) = self.results.1.try_recv() {
            if last {
                self.pending -= 1;
            }
            if !self.loaded_paths.iter().any(|p| path.starts_with(p)) {
                continue; // its tick was taken off while it loaded
            }
            let file = match result {
                Ok(file) => file,
                Err(e) => {
                    self.status = format!("Could not open {}: {e}", file_name(&path));
                    continue;
                }
            };
            let first = self.entries.is_empty();
            let base = self.entries.len();
            let triangles: usize = file.objects.iter().map(|o| o.mesh.triangles).sum();
            for plate in &file.plates {
                self.viewport.renderer.add_plate(*plate);
                self.plates.push((path.clone(), *plate));
            }
            for obj in file.objects {
                let style = self.style(obj.kind, self.model_count(), &self.settings);
                let (kind, triangles, own_colours) = (obj.kind, obj.mesh.triangles, obj.mesh.has_colors);
                let id = self.viewport.renderer.add_object(
                    &self.render_state.device,
                    obj.mesh,
                    obj.transform,
                    style,
                    obj.visible,
                );
                self.entries.push(Entry {
                    id,
                    name: obj.name,
                    kind,
                    parent: obj.parent.map(|p| base + p),
                    visible: obj.visible,
                    source: path.clone(),
                    triangles,
                    own_colours,
                    info: obj.info,
                });
            }
            self.skipped.extend(file.skipped.iter().cloned());
            let count = self.entries.len() - base;
            self.status = format!(
                "{}: {count} objects, {} triangles in {:.0} ms",
                file_name(&path),
                thousands(triangles),
                seconds * 1000.0
            );
            if !file.skipped.is_empty() {
                self.status += &format!(" — {} skipped", file.skipped.len());
            }
            if path.exists() {
                self.settings.add_recent(&path); // not files read from inside an archive
                self.recent_unsaved = true;
            }
            if self.fit_until_loaded {
                if first {
                    self.viewport.show_view(View::Isometric);
                }
                self.viewport.fit_all();
            }
        }
        if self.pending == 0 {
            self.fit_until_loaded = false;
            if std::mem::take(&mut self.recent_unsaved) {
                self.settings.save(); // once all files are in, not once per file of a folder
            }
        }
    }

    /// Take one file's objects out of the scene (its tick box in the Files tab).
    fn remove_file(&mut self, path: &Path) {
        // opened with its folder or archive: the folder's other files stay, now as files of their own
        if let Some(at) = self.loaded_paths.iter().position(|p| p != path && path.starts_with(p)) {
            let folder = self.loaded_paths.remove(at);
            let mut rest: Vec<PathBuf> =
                self.entries.iter().map(|e| e.source.clone()).filter(|s| s.starts_with(&folder)).collect();
            rest.dedup(); // a file's objects are next to each other
            self.loaded_paths.extend(rest);
        }
        self.loaded_paths.retain(|p| p != path);
        let mut kept = Vec::with_capacity(self.entries.len());
        let mut moved = vec![None; self.entries.len()]; // old index -> new index
        for (index, entry) in std::mem::take(&mut self.entries).into_iter().enumerate() {
            if entry.source == path {
                self.viewport.renderer.remove_object(entry.id);
                if self.viewport.focus == Some(entry.id) {
                    self.viewport.focus = None;
                }
            } else {
                moved[index] = Some(kept.len());
                kept.push(entry);
            }
        }
        for entry in &mut kept {
            entry.parent = entry.parent.and_then(|p| moved[p]); // supports belong to the same file as their model
        }
        self.entries = kept;
        self.plates.retain(|(source, _)| source != path);
        self.viewport.renderer.set_plates(self.plates.iter().map(|(_, plate)| *plate));
        self.info_for = None;
        if self.entries.is_empty() {
            self.clear(); // also takes away the build plates
        } else {
            self.apply_styles(&self.settings.clone()); // "Colour objects" counts the models again
        }
        self.status = format!("Removed {}", file_name(path));
    }

    /// Empty the scene.
    fn clear(&mut self) {
        self.viewport.renderer.clear();
        self.viewport.focus = None;
        self.entries.clear();
        self.plates.clear();
        self.info_for = None;
        self.skipped.clear();
        self.loaded_paths.clear();
        // loads still running were for the old scene: their results now go to the dropped receiver
        if self.pending > 0 {
            self.status = "Loading cancelled".into();
        }
        self.results = channel();
        self.pending = 0;
        self.fit_until_loaded = false;
        for preload in self.preloaded.values_mut() {
            if let Preload::Loading { wanted } = preload {
                *wanted = false; // keep it as a preload, do not put it into the new scene
            }
        }
    }

    /// Load every file of the scene again (after a change of load options, or on request).
    fn reload(&mut self, ctx: &egui::Context) {
        let paths = self.loaded_paths.clone();
        self.clear();
        self.preloaded.clear(); // they may have been loaded with the old options
        self.preloaded_for = None;
        self.open_files(ctx, paths);
    }

    /// Open the previous (`-1`) or next (`1`) model file of the current file's folder, alone in the scene.
    fn step_file(&mut self, ctx: &egui::Context, step: isize) {
        if self.pending > 0 {
            return; // still loading: the old scene would reappear
        }
        if let Some(path) = self.neighbour(step) {
            self.clear();
            self.open_files(ctx, [path]);
        }
    }

    /// The model file `step` places before (negative) or after the last opened file in its folder or archive,
    /// wrapping round; `None` when it is alone there.
    fn neighbour(&mut self, step: isize) -> Option<PathBuf> {
        let current = self.loaded_paths.last()?.clone();
        let key = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase(); // whole path: names can repeat in sub-folders
        let mut files: Vec<PathBuf> = if let Some((archive, _)) = sources::archive_of(&current) {
            // a model inside an archive: its neighbours are the archive's other models
            let entries = self.browser.archive_entries(&archive).unwrap_or_default();
            entries.iter().map(|e| archive.join(e)).collect()
        } else if current.is_file() && sources::is_model(&current) {
            let folder = current.parent()?;
            let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| sources::is_model(p) && p.is_file())
                .collect();
            files.sort_by_key(|p| key(p));
            files
        } else {
            return None;
        };
        let index = files.iter().position(|p| key(p) == key(&current))?;
        if files.len() < 2 {
            return None;
        }
        let next = (index as isize + step).rem_euclid(files.len() as isize) as usize;
        Some(files.swap_remove(next))
    }

    /// Ask for files to open (models or archives).
    fn open_dialog(&mut self, ctx: &egui::Context) {
        let all: Vec<&str> = [SUPPORTED_EXTENSIONS, sources::ARCHIVE_EXTENSIONS].concat();
        let picked = rfd::FileDialog::new()
            .add_filter("3D files and archives", &all)
            .add_filter("3D files", SUPPORTED_EXTENSIONS)
            .add_filter("Archives", sources::ARCHIVE_EXTENSIONS)
            .pick_files();
        self.open_files(ctx, picked.unwrap_or_default());
    }

    /// Ask for a folder and show it in the Files tab.
    fn open_folder_dialog(&mut self) {
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            let _ = self.browse(Some(folder));
            self.panel_tab = PanelTab::Files;
            self.show_objects = true;
        }
    }

    /// Show a folder, or the contents of an archive, in the Files tab (archives switch to that tab).
    fn browse(&mut self, root: Option<PathBuf>) -> Result<(), String> {
        if let Some(archive) = root.as_deref().filter(|r| r.is_file() && sources::is_archive(r)) {
            if let Err(e) = self.browser.archive_entries(archive) {
                self.status = format!("Could not open {}: {e}", archive.display());
                return Err(e);
            }
            self.panel_tab = PanelTab::Files;
        }
        self.browser.set_root(root);
        Ok(())
    }

    /// Virtual path of the first model of `archive`.
    fn first_model(&mut self, archive: &Path) -> Option<PathBuf> {
        self.browser.archive_entries(archive).ok()?.first().map(|e| archive.join(e))
    }

    // --- appearance --------------------------------------------------------------------------------

    /// Number of models (not supports) in the scene so far.
    fn model_count(&self) -> usize {
        self.entries.iter().filter(|e| e.kind == ObjectKind::Model).count()
    }

    /// Style for an object; `ordinal` is its position among the models (picks its colour when colouring each).
    fn style(&self, kind: ObjectKind, ordinal: usize, settings: &Settings) -> Style {
        let (mut color, reflectiveness) = match kind {
            ObjectKind::Support => (settings.support_color, settings.support_reflectiveness),
            ObjectKind::Model => (settings.model_color, settings.model_reflectiveness),
        };
        if self.color_models && kind == ObjectKind::Model {
            color = model_colour(ordinal);
        }
        Style { color: rgb(color), material: material(reflectiveness) }
    }

    /// Give every object the colour and material `settings` (or "Colour objects") call for.
    fn apply_styles(&mut self, settings: &Settings) {
        let mut models = 0;
        for entry in &self.entries {
            let style = self.style(entry.kind, models, settings);
            models += (entry.kind == ObjectKind::Model) as usize;
            self.viewport.renderer.set_style(&self.render_state.queue, entry.id, style);
        }
    }

    // --- UI ----------------------------------------------------------------------------------------

    /// Handle the keyboard shortcuts that are not tied to a widget.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_shortcut(&OPEN)) {
            self.open_dialog(ctx);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&CLEAR)) {
            self.clear();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&PREFERENCES)) {
            self.draft = Some(self.settings.clone());
        }
        if ctx.input_mut(|i| i.consume_shortcut(&CONTROLS)) {
            self.show_controls = !self.show_controls;
        }
        if ctx.wants_keyboard_input() {
            return; // typing in a text field
        }
        let pressed = |key| ctx.input(|i| i.key_pressed(key) && i.modifiers.is_none());
        if pressed(Key::Escape) && !egui::Popup::is_any_open(ctx) && !self.close_window() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close); // nothing open: Esc quits
        }
        if pressed(Key::F) {
            self.viewport.fit_all();
        }
        if pressed(Key::ArrowLeft) {
            self.step_file(ctx, -1);
        }
        if pressed(Key::ArrowRight) {
            self.step_file(ctx, 1);
        }
        if pressed(Key::H) {
            self.toggle_all_visible();
        }
        if pressed(Key::A) {
            self.arrange();
        }
        if pressed(Key::W) {
            self.set_wireframe(!self.wireframe);
        }
        // like a click on the gizmo's axis: lock the rotation to it, again to free it
        for (key, axis) in [(Key::X, glam::DVec3::X), (Key::Y, glam::DVec3::Y), (Key::Z, glam::DVec3::Z)] {
            if pressed(key) {
                self.viewport.lock = (self.viewport.lock != Some(axis)).then_some(axis);
            }
        }
        for (view, _, key) in View::ALL {
            if pressed(key) {
                self.viewport.show_view(view);
            }
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        let supported: Vec<PathBuf> =
            dropped.into_iter().filter(|p| p.is_dir() || sources::is_model(p) || sources::is_archive(p)).collect();
        if !supported.is_empty() {
            self.open_files(ctx, supported);
        }
    }

    /// Close one open window (Preferences as with Cancel); `false` if none was open.
    fn close_window(&mut self) -> bool {
        if self.draft.take().is_some() {
            self.apply_styles(&self.settings.clone()); // undo the live preview
            return true;
        }
        if self.updates.is_open() {
            self.updates.close();
            return true;
        }
        // the first one open is closed (`||` stops there)
        self.info_for.take().is_some()
            || std::mem::take(&mut self.show_about)
            || std::mem::take(&mut self.show_guide)
            || std::mem::take(&mut self.show_controls)
    }

    /// Switch wireframe drawing (stays off without adapter support).
    fn set_wireframe(&mut self, on: bool) {
        self.wireframe = on && self.viewport.renderer.supports_wireframe();
        self.viewport.renderer.set_wireframe(self.wireframe);
    }

    /// File, View and Help menus.
    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.add(egui::Button::new("Open…").shortcut_text(ctx.format_shortcut(&OPEN))).clicked() {
                    self.open_dialog(&ctx);
                }
                if ui.button("Open folder…").clicked() {
                    self.open_folder_dialog();
                }
                ui.menu_button("Open Recent", |ui| self.recent_menu(ui, &ctx));
                if ui.add(egui::Button::new("Clear scene").shortcut_text(ctx.format_shortcut(&CLEAR))).clicked() {
                    self.clear();
                }
                if ui.add(egui::Button::new("Preferences…").shortcut_text(ctx.format_shortcut(&PREFERENCES))).clicked()
                {
                    self.draft = Some(self.settings.clone());
                }
                ui.separator();
                if ui.button("Exit").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("View", |ui| {
                if ui.add(egui::Button::new("Fit all").shortcut_text("F")).clicked() {
                    self.viewport.fit_all();
                }
                for (view, label, key) in View::ALL {
                    if ui.add(egui::Button::new(label).shortcut_text(key.name())).clicked() {
                        self.viewport.show_view(view);
                    }
                }
                ui.separator();
                let mut wireframe = self.wireframe;
                let supported = self.viewport.renderer.supports_wireframe();
                let toggle = ui.add_enabled(supported, egui::Checkbox::new(&mut wireframe, "Wireframe (W)"));
                if toggle.changed() {
                    self.set_wireframe(wireframe);
                }
                let mut volume = self.settings.show_volume;
                if ui
                    .checkbox(&mut volume, "Printer volume")
                    .on_hover_text("Show the build volume above the plate")
                    .changed()
                {
                    self.settings.show_volume = volume;
                    self.settings.save();
                }
                let mut colors = self.settings.show_colors;
                if ui
                    .checkbox(&mut colors, "File colours")
                    .on_hover_text("Show the colours saved in the files")
                    .changed()
                {
                    self.settings.show_colors = colors;
                    self.settings.save();
                }
                ui.checkbox(&mut self.show_objects, "Objects panel");
                ui.checkbox(&mut self.show_toolbar, "Button bar");
                if ui.add(egui::Button::new("Arrange objects").shortcut_text("A")).clicked() {
                    self.arrange();
                }
                if ui.add(egui::Button::new("Hide / show all objects").shortcut_text("H")).clicked() {
                    self.toggle_all_visible();
                }
                let mut colored = self.color_models;
                if ui.checkbox(&mut colored, "Colour each model").changed() {
                    self.set_color_models(colored);
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.add(egui::Button::new("Controls").shortcut_text(ctx.format_shortcut(&CONTROLS))).clicked() {
                    self.show_controls = true;
                }
                if ui.button("User guide").clicked() {
                    self.show_guide = true;
                }
                if ui.button("Check for updates…").clicked() {
                    self.updates.check(&ctx);
                }
                ui.separator();
                if ui.button("About MeshPeek").clicked() {
                    self.show_about = true;
                }
            });
        });
    }

    /// The File > Open Recent submenu.
    fn recent_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.settings.recent_files.is_empty() {
            ui.add_enabled(false, egui::Button::new("No recent files"));
            return;
        }
        let mut open = None;
        for (number, path) in self.settings.recent_files.iter().enumerate() {
            let folder = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
            let label = format!("{}  {}  —  {folder}", (number + 1) % 10, file_name(path));
            let button =
                ui.add_enabled(path.exists(), egui::Button::new(label)).on_hover_text(path.display().to_string());
            if button.clicked() {
                open = Some(path.clone());
            }
        }
        ui.separator();
        if ui.button("Clear list").clicked() {
            self.settings.recent_files.clear();
            self.settings.save();
        }
        if let Some(path) = open {
            self.open_files(ctx, [path]);
        }
    }

    /// Hide everything, or show everything again when nothing is visible.
    /// Move the models (each with its supports) on the XY plane so their footprints do not overlap, then frame
    /// them. Heights do not change; reloading the files puts them back.
    fn arrange(&mut self) {
        let renderer = &self.viewport.renderer;
        // one group per model: the model and the objects that belong to it (its supports)
        let groups: Vec<Vec<usize>> = (self.children().into_iter().enumerate())
            .filter(|(i, _)| self.entries[*i].parent.is_none())
            .map(|(i, children)| std::iter::once(i).chain(children).collect())
            .collect();
        let mut boxes = Vec::new();
        let mut movable = Vec::new();
        for group in groups {
            let bounds = group.iter().filter_map(|&i| renderer.object_bounds(self.entries[i].id));
            if let Some((lo, hi)) = bounds.reduce(|(a0, a1), (b0, b1)| (a0.min(b0), a1.max(b1))) {
                boxes.push((lo.truncate(), hi.truncate()));
                movable.push(group);
            }
        }
        if boxes.len() < 2 {
            return;
        }
        // a gap of 5 % of a typical footprint, at least 1 mm
        let typical = boxes.iter().map(|(lo, hi)| (*hi - *lo).length()).sum::<f64>() / boxes.len() as f64;
        let offsets = arrange::arrange(&boxes, (typical * 0.05).max(1.0));
        let queue = &self.render_state.queue;
        for (group, offset) in movable.iter().zip(offsets) {
            for &i in group {
                self.viewport.renderer.translate(queue, self.entries[i].id, offset.extend(0.0));
            }
        }
        self.viewport.fit_all();
        self.status = format!("Arranged {} models", movable.len());
    }

    fn toggle_all_visible(&mut self) {
        let show = !self.entries.iter().any(|e| e.visible);
        for entry in &mut self.entries {
            entry.visible = show;
            self.viewport.renderer.set_visible(entry.id, show);
        }
    }

    /// Switch "Colour objects".
    fn set_color_models(&mut self, on: bool) {
        self.color_models = on;
        self.apply_styles(&self.settings.clone());
    }

    /// The row of icon buttons under the menu.
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        let text = self.draft.as_ref().unwrap_or(&self.settings).toolbar_text; // Preferences previews live
        let ctx = ui.ctx().clone();
        let icons = &self.tool_icons;
        let (open, folder, clear, objects, eye, colours, arrange) =
            (&icons.open, &icons.folder, &icons.clear, &icons.objects, &icons.eye, &icons.colours, &icons.arrange);
        let (show_objects, color_models, show_colors) =
            (self.show_objects, self.color_models, self.settings.show_colors);
        let button = |ui: &mut egui::Ui, icon: &egui::TextureHandle, label: &str, on: bool, hint: &str| {
            tool_button(ui, icon, label, text, on).on_hover_text(hint).clicked()
        };
        let mut clicked = [false; 8];
        ui.horizontal(|ui| {
            clicked[0] = button(ui, open, "Open", false, "Open files (Ctrl+O)");
            clicked[1] = button(ui, folder, "Folder", false, "Browse a folder in the Files tab");
            clicked[2] = button(ui, clear, "Clear", false, "Clear scene: remove everything (Ctrl+W)");
            ui.separator();
            clicked[3] = button(ui, objects, "Objects", show_objects, "Show/hide the objects panel");
            clicked[4] = button(ui, eye, "Hide all", false, "Hide or show all objects (H)");
            let hint = "Give every model its own colour, also its name in the objects panel";
            clicked[5] = button(ui, colours, "Colour objects", color_models, hint);
            let hint = "Show the colours saved in the files (STL, OBJ, PLY, 3MF), or the model colour";
            clicked[7] = button(ui, &icons.file_colours, "File colours", show_colors, hint);
            clicked[6] = button(ui, arrange, "Arrange", false, "Spread the models out so they do not overlap (A)");
        });
        if clicked[0] {
            self.open_dialog(&ctx);
        }
        if clicked[1] {
            self.open_folder_dialog();
        }
        if clicked[2] {
            self.clear();
        }
        if clicked[3] {
            self.show_objects = !self.show_objects;
        }
        if clicked[4] {
            self.toggle_all_visible();
        }
        if clicked[5] {
            self.set_color_models(!self.color_models);
        }
        if clicked[6] {
            self.arrange();
        }
        if clicked[7] {
            self.settings.show_colors = !self.settings.show_colors;
            self.settings.save();
        }
    }

    /// The colour of each entry's name in the Objects tab: with "Colour objects", a model's own colour (models
    /// whose mesh has colours of its own keep the text colour, as do supports).
    fn name_colours(&self) -> Vec<Option<Color32>> {
        let mut models = 0;
        self.entries
            .iter()
            .map(|entry| {
                let model = entry.kind == ObjectKind::Model;
                let [r, g, b] = model_colour(models);
                models += model as usize;
                (self.color_models && model && !entry.own_colours).then(|| Color32::from_rgb(r, g, b))
            })
            .collect()
    }

    /// For each entry, the entries that belong to it (a model's supports), in order.
    fn children(&self) -> Vec<Vec<usize>> {
        let mut children = vec![Vec::new(); self.entries.len()];
        for (index, entry) in self.entries.iter().enumerate() {
            if let Some(parent) = entry.parent {
                children[parent].push(index);
            }
        }
        children
    }

    /// The Objects tab: models with their supports, with visibility, centre and info buttons.
    fn objects_panel(&mut self, ui: &mut egui::Ui) {
        let colours = self.name_colours();
        let all_children = self.children(); // once, not a search of all entries per model
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (index, children) in all_children.iter().enumerate() {
                if self.entries[index].parent.is_some() {
                    continue;
                }
                if children.is_empty() {
                    self.object_row(ui, index, 0.0, colours[index]);
                } else {
                    let id = ui.make_persistent_id(("object", self.entries[index].id));
                    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
                        .show_header(ui, |ui| self.object_row(ui, index, 0.0, colours[index]))
                        .body(|ui| children.iter().for_each(|&c| self.object_row(ui, c, CHILD_INDENT, colours[c])));
                }
            }
            for reason in &self.skipped {
                ui.label(RichText::new(format!("⚠ {reason}")).color(Color32::from_rgb(0xc0, 0x8a, 0x3e)));
            }
        });
    }

    /// The Files tab: the file browser; double-clicked and added files go into the scene.
    fn files_panel(&mut self, ui: &mut egui::Ui) {
        let loaded = self.loaded_paths.clone();
        for action in self.browser.ui(ui, &loaded) {
            match action {
                browser::Action::Add(paths) => self.open_files(&ui.ctx().clone(), paths),
                browser::Action::Remove(paths) => paths.iter().for_each(|p| self.remove_file(p)),
                browser::Action::PickFolder => self.open_folder_dialog(),
            }
        }
    }

    /// One row of the Objects tab, `indent` points from the left, the name in `colour` when given.
    fn object_row(&mut self, ui: &mut egui::Ui, index: usize, indent: f32, colour: Option<Color32>) {
        ui.horizontal(|ui| {
            ui.add_space(indent);
            let entry = &mut self.entries[index];
            if ui.checkbox(&mut entry.visible, "").changed() {
                let (id, visible) = (entry.id, entry.visible);
                self.viewport.renderer.set_visible(id, visible);
                // A model's checkbox also shows/hides what belongs to it (its supports).
                for child in self.entries.iter_mut().filter(|e| e.parent == Some(index)) {
                    child.visible = visible;
                    self.viewport.renderer.set_visible(child.id, visible);
                }
            }
            let entry = &self.entries[index];
            let tooltip = format!("{}\n{} triangles", entry.source.display(), thousands(entry.triangles));
            let name = match colour {
                Some(colour) => RichText::new(&entry.name).color(colour),
                None => RichText::new(&entry.name),
            };
            ui.label(name).on_hover_text(tooltip);
            // Models get a centre-on icon; only one model can be centred at a time.
            if entry.kind == ObjectKind::Model && entry.parent.is_none() {
                let id = entry.id;
                let centred = self.viewport.focus == Some(id);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let info =
                        ui.add(egui::Button::new("ℹ").small().frame(false)).on_hover_text("Show model information");
                    if info.clicked() {
                        self.info_for = if self.info_for == Some(index) { None } else { Some(index) };
                    }
                    let hint = if centred {
                        "Centred on this model: rotation pivots around it. Click to show the whole scene again."
                    } else {
                        "Centre the view on this model and rotate around it"
                    };
                    if focus_icon(ui, centred).on_hover_text(hint).clicked() {
                        if centred {
                            self.viewport.fit_all();
                        } else {
                            self.viewport.center_on(id);
                        }
                    }
                });
            }
        });
    }
}

impl eframe::App for MeshPeekApp {
    /// One frame: take finished loads, handle input, draw the panels, windows and the 3D view.
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive_preloads();
        self.receive_loads();
        self.preload_neighbours(ctx);
        self.shortcuts(ctx);
        self.apply_theme(ctx);
        self.navigate(ctx);

        egui::TopBottomPanel::top("menu").show(ctx, |ui| self.menu_bar(ui));
        if self.show_toolbar {
            egui::TopBottomPanel::top("toolbar").show(ctx, |ui| self.toolbar(ui));
        }
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.pending > 0 {
                    ui.spinner();
                }
                ui.label(&self.status);
            });
        });
        if self.show_objects {
            egui::SidePanel::left("objects").resizable(true).default_width(230.0).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.panel_tab, PanelTab::Objects, "Objects");
                    ui.selectable_value(&mut self.panel_tab, PanelTab::Files, "Files");
                });
                ui.separator();
                match self.panel_tab {
                    PanelTab::Objects => self.objects_panel(ui),
                    PanelTab::Files => self.files_panel(ui),
                }
            });
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
            let render_state = self.render_state.clone();
            let settings = self.draft.as_ref().unwrap_or(&self.settings); // Preferences previews live
            self.viewport.turntable = settings.mouse_orbit == "Turntable";
            self.viewport.ui(ui, &render_state);
        });
        self.preferences_window(ctx);
        self.info_window(ctx);
        self.about_window(ctx);
        help::controls_window(ctx, &mut self.show_controls);
        help::guide_window(ctx, &mut self.show_guide);
        self.updates.window(ctx);
        self.snapshot(ctx);
    }
}

impl MeshPeekApp {
    /// Follow the theme setting in the UI and in the 3D view.
    fn apply_theme(&mut self, ctx: &egui::Context) {
        let settings = self.draft.as_ref().unwrap_or(&self.settings); // Preferences previews live
        self.viewport.renderer.set_show_plates(settings.show_plate);
        self.viewport.renderer.set_show_volume(settings.show_volume);
        self.viewport.renderer.set_show_colors(settings.show_colors);
        let preference = match settings.theme.as_str() {
            "Light" => egui::ThemePreference::Light,
            "Dark" => egui::ThemePreference::Dark,
            _ => egui::ThemePreference::System,
        };
        if ctx.options(|o| o.theme_preference) != preference {
            ctx.set_theme(preference);
        }
        let mut palette = if ctx.theme() == egui::Theme::Light { Palette::LIGHT } else { Palette::DARK };
        if settings.custom_background {
            // the chosen colour, plain: what you pick is what the view shows (e.g. white for screenshots)
            palette.background_top = rgb(settings.background_color);
            palette.background_bottom = palette.background_top;
        }
        self.viewport.renderer.set_palette(palette);
    }

    /// Keyboard and space mouse navigation; keeps repainting while either is moving the view.
    fn navigate(&mut self, ctx: &egui::Context) {
        let mut moving = self.viewport.keyboard(ctx);
        let (motion, pressed, device) = {
            let mut state = self.space_mouse.lock().unwrap();
            let fresh = state.updated.is_some_and(|t| t.elapsed() < spacemouse::STALE);
            let motion = if fresh { state.motion } else { Motion::default() };
            (motion, std::mem::take(&mut state.pressed), state.device.clone())
        };
        self.space_device = device;
        // While Preferences is open, preview its space mouse settings.
        let settings = self.draft.as_ref().unwrap_or(&self.settings).space_mouse;
        if settings.enabled {
            if pressed & 1 != 0 {
                self.viewport.fit_all();
            }
            if pressed & 2 != 0 {
                self.viewport.show_view(View::Isometric);
            }
            let dt = ctx.input(|i| i.stable_dt.min(0.1)) as f64;
            moving |= self.viewport.space_mouse(motion, &settings, dt);
        }
        if moving {
            ctx.request_repaint();
        }
    }

    /// Test hook: `MESHPEEK_SNAPSHOT_ACTIONS="theme=Light;center=Bust;view=Front;orbit=90,0;pan=100,0;dolly=4;controls;guide;about;preferences"` is
    /// applied once loading finished, before the snapshot. `preferences=<section>` opens Preferences on a section. `wait=<ms>` pauses (background preloads go on) and
    /// takes the preloads that finished; `lock=X` locks the rotation to an axis; `roll=<degrees>` turns the view; `file-colours=off` hides the files' colours; `remove=<file name>` unticks a file in the Files tab; `next` / `previous` step through the folder like the arrow keys; `files` shows the Files tab; `arrange` arranges the objects; `colours` colours each model; `updates` checks for updates.
    fn snapshot_actions(&mut self, ctx: &egui::Context) {
        let Ok(actions) = std::env::var("MESHPEEK_SNAPSHOT_ACTIONS") else { return };
        for action in actions.split(';').map(str::trim) {
            match action.split_once('=') {
                Some(("theme", theme)) => self.settings.theme = theme.to_string(),
                Some(("center", name)) => {
                    if let Some(e) = self.entries.iter().find(|e| e.name == name && e.parent.is_none()) {
                        self.viewport.center_on(e.id);
                    }
                }
                Some(("view", name)) => {
                    if let Some((view, ..)) = View::ALL.iter().find(|(_, label, _)| label.eq_ignore_ascii_case(name)) {
                        self.viewport.show_view(*view);
                    }
                }
                Some(("orbit", degrees)) => {
                    let (azimuth, elevation) = degrees.split_once(',').unwrap_or((degrees, "0"));
                    self.viewport
                        .camera
                        .orbit_turntable(azimuth.parse().unwrap_or(0.0), elevation.parse().unwrap_or(0.0));
                }
                Some(("pan", pixels)) => {
                    let (dx, dy) = pixels.split_once(',').unwrap_or((pixels, "0"));
                    self.viewport.pan_pixels(dx.parse().unwrap_or(0.0), dy.parse().unwrap_or(0.0));
                }
                Some(("preferences", name)) => {
                    self.draft = Some(self.settings.clone());
                    if let Some(section) = preferences::Section::named(name) {
                        self.preferences_section = section;
                    }
                }
                Some(("lock", axis)) => {
                    let axes = [("X", glam::DVec3::X), ("Y", glam::DVec3::Y), ("Z", glam::DVec3::Z)];
                    self.viewport.lock = axes.iter().find(|(name, _)| *name == axis).map(|(_, a)| *a);
                }
                Some(("file-colours", on)) => self.settings.show_colors = on == "on",
                Some(("roll", degrees)) => self.viewport.roll(degrees.parse().unwrap_or(0.0)),
                Some(("remove", name)) => {
                    let file = self.entries.iter().find(|e| file_name(&e.source) == name).map(|e| e.source.clone());
                    file.inspect(|f| self.remove_file(f));
                }
                Some(("wait", ms)) => {
                    std::thread::sleep(std::time::Duration::from_millis(ms.parse().unwrap_or(0)));
                    self.receive_preloads();
                }
                Some(("dolly", factor)) => {
                    self.viewport.camera.dolly(factor.parse().unwrap_or(1.0));
                }
                _ => match action {
                    "controls" => self.show_controls = true,
                    "guide" => self.show_guide = true,
                    "about" => self.show_about = true,
                    "preferences" => self.draft = Some(self.settings.clone()),
                    "files" => self.panel_tab = PanelTab::Files,
                    "arrange" => self.arrange(),
                    "colours" => self.set_color_models(true),
                    "updates" => self.updates.check(ctx),
                    "next" => self.step_file(ctx, 1),
                    "previous" => self.step_file(ctx, -1),
                    _ => {}
                },
            }
        }
    }

    /// Test hook: after loading finished and a few frames were drawn, capture the window to PNG and quit.
    fn snapshot(&mut self, ctx: &egui::Context) {
        let Some((path, frames)) = &mut self.snapshot else { return };
        let saved = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = saved {
            let [w, h] = image.size;
            let pixels: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Err(e) = image::save_buffer(&*path, &pixels, w as u32, h as u32, image::ColorType::Rgba8) {
                log::error!("snapshot failed: {e}");
            }
            println!(
                "snapshot: {} | {} | adapter: {} | memory: {:.0} MB",
                path.display(),
                self.status,
                self.adapter,
                memory_mb()
            );
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.pending == 0 {
            *frames += 1;
            if *frames == 1 {
                self.snapshot_actions(ctx);
            } else if *frames == 8 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
        }
        ctx.request_repaint();
    }
}

/// Crosshair icon for centring on a model: an outline when not centred, filled with the accent colour when
/// centred.
fn focus_icon(ui: &mut egui::Ui, centred: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
    let visuals = ui.visuals();
    let color = if centred {
        visuals.selection.bg_fill
    } else if response.hovered() {
        visuals.strong_text_color()
    } else {
        visuals.weak_text_color()
    };
    let painter = ui.painter();
    let (c, r) = (rect.center(), 5.0);
    let stroke = Stroke::new(1.5_f32, color);
    if centred {
        painter.circle_filled(c, r, color);
        painter.circle_filled(c, 1.8, Color32::WHITE);
    } else {
        painter.circle_stroke(c, r, stroke);
    }
    for d in [egui::vec2(1.0, 0.0), egui::vec2(-1.0, 0.0), egui::vec2(0.0, 1.0), egui::vec2(0.0, -1.0)] {
        painter.line_segment([c + d * (r + 0.5), c + d * (r + 3.5)], stroke);
    }
    response
}

/// Toolbar button: the coloured icon centred above its label (or the icon alone); `on` draws it pressed in.
fn tool_button(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    label: &str,
    show_text: bool,
    on: bool,
) -> egui::Response {
    const ICON: f32 = 28.0; // icon size in points
    const PAD: f32 = 5.0; // space round the icon
    let font = egui::FontId::proportional(11.0);
    let color = ui.visuals().text_color();
    let galley = show_text.then(|| ui.painter().layout_no_wrap(label.to_string(), font, color));
    let text_size = galley.as_ref().map_or(egui::Vec2::ZERO, |g| g.size());
    let width = (ICON.max(text_size.x) + 2.0 * PAD).max(if show_text { 52.0 } else { 0.0 });
    let height = ICON + 2.0 * PAD + if show_text { text_size.y + 2.0 } else { 0.0 };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let fill = if on {
            visuals.selection.bg_fill
        } else if response.is_pointer_button_down_on() {
            visuals.widgets.active.bg_fill
        } else if response.hovered() {
            visuals.widgets.hovered.bg_fill
        } else {
            Color32::TRANSPARENT
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 4.0, fill);
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + PAD + ICON / 2.0),
            egui::vec2(ICON, ICON),
        );
        painter.image(
            icon.id(),
            icon_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        if let Some(galley) = galley {
            let at = egui::pos2(rect.center().x - galley.size().x / 2.0, icon_rect.bottom() + 2.0);
            painter.galley(at, galley, color);
        }
    }
    response
}

/// Windows does not let programs set file associations themselves; open its "Default apps" page instead.
pub(crate) fn open_default_apps_settings() {
    if let Err(e) = std::process::Command::new("explorer.exe").arg("ms-settings:defaultapps").spawn() {
        log::warn!("could not open the Default apps settings: {e}");
    }
}

/// Physical memory used by the process, in MiB.
fn memory_mb() -> f64 {
    memory_stats::memory_stats().map_or(0.0, |m| m.physical_mem as f64 / (1024.0 * 1024.0))
}

/// The last component of `path` (the whole path if it has none).
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// `n` with thousands separators (1,234,567).
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn thousands_separators() {
        assert_eq!(super::thousands(1_986_598), "1,986,598");
        assert_eq!(super::thousands(999), "999");
    }
}
