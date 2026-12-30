//! Help menu content: the controls reference (F1) and the user guide. Works offline.

use eframe::egui::{self, RichText};

/// Every control, grouped: (group, [(input, action)]). The single source for Help > Controls.
pub const CONTROLS: &[(&str, &[(&str, &str)])] = &[
    (
        "Mouse",
        &[
            ("Left drag", "Orbit (Preferences: turntable around the vertical axis, or trackball around the view)"),
            ("Middle drag, or Shift + left drag", "Pan"),
            ("Mouse wheel, or right drag", "Zoom"),
            ("Gizmo (top right): click an axis", "Rotate only about that axis; click again to rotate freely"),
            ("Gizmo: double-click an axis end", "Look along that axis"),
            ("⟲ / ⟳ below the gizmo", "Turn the model parallel to the screen (hold to keep turning)"),
        ],
    ),
    (
        "Keyboard: view",
        &[
            ("Ctrl + arrows", "Orbit (hold)"),
            ("Shift + arrows", "Pan (hold)"),
            ("+ / −, Page Up / Page Down", "Zoom (hold)"),
            ("Q / E", "Roll (hold)"),
            ("F", "Fit all (also stops centring on an object)"),
            ("0", "Isometric view"),
            ("1 / 2", "Front / back view"),
            ("3 / 4", "Left / right view"),
            ("5 / 6", "Top / bottom view"),
            ("X / Y / Z", "Rotate only about that axis; the same key again to rotate freely"),
            ("W", "Wireframe on / off"),
            ("H", "Hide all objects / show them again"),
            ("A", "Arrange: spread the models out on the plate so they do not overlap"),
        ],
    ),
    (
        "Keyboard: files and windows",
        &[
            ("← / →", "Previous / next model file in the same folder (opened alone; preloaded, so it shows at once)"),
            ("Ctrl + O", "Open files"),
            ("Ctrl + W", "Clear the scene"),
            ("Ctrl + ,", "Preferences"),
            ("F1", "This controls overview"),
            ("Esc", "Close the open window (Preferences: Cancel); with none open, quit"),
        ],
    ),
    (
        "Space mouse (3Dconnexion)",
        &[
            ("Push left / right, lift / press", "Pan"),
            ("Pull toward you / push away", "Zoom"),
            ("Tilt and spin the cap", "Orbit"),
            ("Twist left / right", "Roll"),
            ("Button 1 / button 2", "Fit all / isometric view"),
        ],
    ),
    (
        "Objects panel",
        &[
            ("Checkbox", "Show or hide an object (a model's checkbox also covers its supports)"),
            ("Crosshair icon", "Centre the view on that model and orbit around it; click again to stop"),
        ],
    ),
];

/// User guide sections: (title, paragraphs).
pub const GUIDE: &[(&str, &[&str])] = &[
    (
        "Opening files",
        &[
            "MeshPeek opens STL (binary and ASCII), OBJ, PLY, 3MF, Lychee Slicer .lys, CHITUBOX .chitubox projects \
             (.chitubox and .ctp), CHITUBOX .ctb print files, RuneBrace .ags projects and DragonFruit .voxl \
             scenes. \
             Use File > Open (Ctrl+O), File > Open Recent, drag files onto the window, or pass them on the \
             command line.",
            "Several files can be open at once; they keep their own coordinates, so parts exported from one \
             assembly line up. File > Clear scene (Ctrl+W) removes everything.",
            "The Files tab shows the current folder. Click a folder or an archive to go into it, and the .. link at \
             the top to go up; above a drive it lists all the drives. Opening a file goes to its folder. \
             Tick a model to add it to the scene and untick it to take it out again; its size is shown next to \
             it. The tick box of a folder does the same for the models in it (not in its sub-folders), the one of \
             an archive for all of its models; it is half ticked when only some are shown. Add all adds every \
             model of the current folder. File > Open folder (or Browse…) \
             chooses a folder to go to.",
            "ZIP, 7z and RAR archives are browsed like folders: their models are read straight from the \
             archive, nothing is unpacked to disk.",
            "The left / right arrow keys open the previous / next model of the same folder or archive, alone in \
             the scene. MeshPeek loads those two neighbours in the background while you look at a file, so \
             stepping through a folder is instant (Preferences > Navigation turns this off to save memory).",
        ],
    ),
    (
        "Moving around",
        &[
            "Orbit with the left mouse button, pan with the middle button (or Shift + left), zoom with the wheel \
             or the right button. The keyboard and a 3Dconnexion space mouse work too: see Help > Controls (F1).",
            "F fits everything into view. The number keys 0–6 and the gizmo in the top-right corner switch to \
             the standard views. W toggles wireframe, H hides or shows all objects.",
            "Arrange (toolbar, View menu or A) spreads the models out on the plate so they do not overlap: each \
             model moves with its supports, heights stay as they are. Reloading the files puts them back.",
        ],
    ),
    (
        "Objects panel",
        &[
            "Every model is listed with a checkbox; for Lychee and CHITUBOX files its supports appear indented \
             under it. \
             Hiding a model hides its supports as well; supports can also be hidden on their own.",
            "Click the crosshair icon next to a model to centre the view on it: rotation then pivots around that \
             model and the standard views keep it framed. Only one model can be centred at a time; click the \
             highlighted icon (or press F) to go back to the whole scene. The (i) icon shows facts about the \
             model and its file.",
            "Models that could not be loaded are listed in orange with the reason.",
        ],
    ),
    (
        "3MF files",
        &[
            "Every object a 3MF file places on the build plate is shown where it stands, its parts joined. Files \
             from PrusaSlicer, Bambu Studio and OrcaSlicer show the printer's build plates (all of a Bambu \
             project's plates), the object names given there, and their colours: each part in the colour of its \
             extruder or filament, with the colours painted on the model. Modifiers, negative volumes and support \
             blockers or enforcers are left out, as they are not printed.",
            "Other 3MF files show the colours they give their objects and triangles. A file that uses a single \
             colour is shown in MeshPeek's model colour. The (i) icon shows the program that made the file, its \
             title and designer, and how many parts and colours an object has.",
        ],
    ),
    (
        "Lychee .lys files",
        &[
            "Models are placed as in Lychee, with the build plate. Supports, braces, mini supports and rafts are \
             rebuilt from the data in the file with the same geometry rules as Lychee, including every tip, \
             middle and foot shape (cone, cube, cylinder, cross, octagon…) and all raft types.",
            "Models from the Lychee Library (.lyd) are encrypted and cannot be shown; they are listed as skipped.",
        ],
    ),
    (
        "CHITUBOX .chitubox and .ctp files",
        &[
            "Every model of a CHITUBOX project is shown where it stands on the plate, at its lift height, with \
             the supports CHITUBOX generated for it (tips, columns, braces and foot pads exactly as saved). The \
             (i) icon shows the lift and the number of contact points.",
            "Projects saved by older CHITUBOX versions open too, supports included. The newer .ctp projects \
             store the supports as a list of parts (tips, columns, braces, joints, foot cones) without their \
             shapes; MeshPeek builds the shapes, with as many facets as Preferences > Appearance > Support detail \
             asks for. The printer's build plate is not stored in these files, so none is drawn.",
        ],
    ),
    (
        "CHITUBOX .ctb print files",
        &[
            "A print file holds no model, only the image of every layer the printer exposes. MeshPeek stacks the \
             layers and rebuilds the solid they print, model and supports as one object, standing on the \
             printer's plate. The surface is rebuilt from cells of about a tenth of a millimetre (coarser for very \
             big prints), so the finest details are softened.",
            "The (i) icon shows the printer, the CHITUBOX version, the layers, exposures, print time, the screen \
             resolution and the cell size used. The encrypted print files of newer CHITUBOX versions open too.",
        ],
    ),
    (
        "DragonFruit .voxl files",
        &[
            "Every model is shown where it stands, with its supports and all the build plates of the scene. The \
             supports are built from the data in the file, with as many facets as Preferences > Appearance > \
             Support detail asks for. The (i) icon shows the printer and the number of contact points.",
            "Rafts are not shown: DragonFruit keeps their settings in the program, not in the file.",
        ],
    ),
    (
        "Preferences",
        &[
            "File > Preferences (Ctrl+,) is arranged in sections (Appearance, Navigation, Space mouse, \
             System) listed on the left. It sets how reflective models and supports are (a slider from matte to metal) and their colour (previewed live), \
             the support detail, whether OBJ files are Y-up (Blender, Maya and ZBrush export them that way), \
             the theme (light, dark or the system's) and the background colour of the 3D view, the mouse orbit style, the build plate and printer volume, preloading for the \
             arrow keys and the space mouse. Changing support detail or the OBJ axis reloads the open files.",
            "View > Colour each model (or Colour objects in the toolbar) gives every model its own colour, and \
             its name in the Objects panel takes the same colour. Models with colours of their own, from 3MF, PLY \
             or OBJ files, keep them.",
        ],
    ),
    (
        "Updates",
        &["Help > Check for updates asks GitHub whether a newer MeshPeek has been released and shows what is new, \
             with a link to the download page. MeshPeek only goes online when you ask it to."],
    ),
    (
        "Graphics card and performance",
        &["MeshPeek draws with the graphics card. Without a usable one it falls back to software rendering \
             (start with --cpu to force it); Help > About shows which is in use. Very large models stay fast on \
             a graphics card; in software mode they work but move slowly. Lowering the support detail helps \
             with large supported scenes."],
    ),
];

/// The Controls window: every mouse, keyboard and space mouse action.
pub fn controls_window(ctx: &egui::Context, open: &mut bool) {
    egui::Window::new("Controls").open(open).resizable(false).collapsible(false).show(ctx, |ui| {
        for (group, rows) in CONTROLS {
            ui.label(RichText::new(*group).strong());
            egui::Grid::new(*group).num_columns(2).spacing([24.0, 4.0]).striped(true).show(ui, |ui| {
                for (input, action) in *rows {
                    ui.label(RichText::new(*input).monospace());
                    ui.label(*action);
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
        }
    });
}

/// The User guide window.
pub fn guide_window(ctx: &egui::Context, open: &mut bool) {
    egui::Window::new("User guide").open(open).default_width(520.0).default_height(480.0).show(ctx, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (title, paragraphs) in GUIDE {
                ui.heading(*title);
                for paragraph in *paragraphs {
                    ui.label(*paragraph);
                    ui.add_space(4.0);
                }
                ui.add_space(8.0);
            }
        });
    });
}
