# Changelog

All notable changes to MeshPeek, newest first.

## 0.5.18 — 2026-12-30

### Added
- **DragonFruit `.voxl` scenes**: every model where it stands, with its supports (curved ones too) and all the build
  plates. Rafts are not shown: DragonFruit does not store them in the file.

## 0.5.17 — 2026-12-26

### Added
- **Face colours in PLY files**: colours on the faces (as MeshLab and some CAD tools write them), with sharp borders.
- **X / Y / Z keys** lock the rotation to that axis, like a click on the gizmo; the same key again frees it.
- **File colours button** in the button bar, next to *Colour objects*: the same switch as *View → File colours*.

## 0.5.16 — 2026-12-26

### Added
- **Colours in STL files**: per-triangle colours in binary STLs (VisCAM / SolidView and Materialise Magics), with sharp
  borders between colours.
- **View → File colours** shows or hides the colours files bring (STL, OBJ, PLY, 3MF), to see the bare model colour.
- **ZBrush polypaint in OBJ files**: the colours ZBrush writes as `#MRGB` lines are shown, as for vertex colours.

### Fixed
- The rotation lock reacts to a click anywhere along a gizmo axis, not only on its end.

## 0.5.15 — 2026-11-28

### Added
- **Rotation lock**: a click on an axis of the gizmo (top right) limits all rotation to that axis, another click frees it.
  Looking along an axis is now a double-click on its end.
- **Arrows below the gizmo** turn the model parallel to the screen: 15° a click, on and on while held.

### Changed
- After a roll or a rotation about a locked axis, dragging no longer jumps back to a level horizon; a standard view does.

## 0.5.14 — 2026-11-23

### Changed
- **Files tab: the current folder with links**: click a folder or an archive to go down into it, and *..* to go up; above
  a drive it lists all the drives. Folders no longer expand in place, and folders and archives are only read when they
  are entered or ticked.

### Fixed
- Explorer thumbnails did not appear: when Explorer asked for several at once, the thumbnail provider waited for
  itself for ever.

## 0.5.11 — 2026-11-23

### Added
- **Thumbnails in Windows Explorer** for STL, OBJ, PLY, 3MF, LYS, CHITUBOX, CTP, CTB and AGS files, an option of the
  installer (on by default): models with their supports, or the preview a CHITUBOX file stores. They are used where no
  other program provides thumbnails and for file types MeshPeek is the default app of. The option *Replace other
  programs' thumbnails* (off by default, also in *Preferences → System*) uses them for all these types; switching it
  off or uninstalling gives the other programs theirs back. Files above 300 MB get none unless they store a preview.
- The installer has a page to choose the options and the folder.

## 0.5.10 — 2026-11-09

### Changed
- **Files tab: a tick box for each model**, with its size, as in StlArchivist's model viewer. Ticking a model adds it to
  the scene and unticking it takes it out again; files in the scene are ticked, also those opened with their folder or
  archive. This replaces selecting files and *Add selected*.
- **Folders and archives have a tick box too**, half ticked when only some of their models are shown: a folder's
  models (not those of its sub-folders), all of an archive's. Next to it, the number of models.
- Files inside archives show their size as well.

### Fixed
- Taking a file out of the scene also takes away its build plate.

## 0.5.9 — 2026-11-04

### Added
- **Bracing in RuneBrace `.ags` projects**: the Xs between the supports, worked out from the project's bracing
  settings (RuneBrace does not store the braces themselves, so they match in pattern, not one by one). They are an
  object of their own under the model, so they can be hidden.

### Changed
- **RuneBrace `.ags` projects** look closer to RuneBrace: the raft is now round pads joined by bridges that
  triangulate the feet, with RuneBrace's network settings (also in projects with snapping to the grid off, which had
  no bridges at all), and the foot cones
  are as high as the project says instead of running along the whole last stretch of a support.
- `meshpeek-core` and `meshpeek-render` are now shared with StlArchivist, which builds on them straight from this
  repository instead of keeping copies: file loading is behind the default `io` feature, `wire` turns a scene into
  bytes for a web viewer, and the renderer gained per-object wireframes and `remove_object`, `set_mesh` and
  `set_plates`. `zip` 9, which needs Rust 1.88.

### Security
- Loading a Lychee or `.ags` project no longer opens other files named inside it unless the program asks for that with
  `LoadOptions::external_files`, which is off by default. The MeshPeek app turns it on, so it behaves as before.

## 0.5.8 — 2026-11-04

MeshPeek now supports `.ags` files. This release also includes the changes of 0.5.7, which had no release of its
own: the reflectiveness slider, the background colour, faster loading (hard disks, Lychee scenes, binary PLY, solid
7z and RAR archives), Esc closing the open window, and fixes for STL, PLY and OBJ files. They are listed in
`CHANGELOG.md`.

### Added
- **`.ags` support projects**: the model where it stands, with its supports (tips, bends, foot cones, branches and
  the pillars inside hollow models), built with the facets of *Support detail*. The raft is not stored in these
  files, so it is rebuilt from the feet and shows where it runs rather than its exact shape. The files keep the
  model solid: hollowing is listed in the (i) window but not shown. The layout, worked out from sample files, is
  in `docs/formats/AGS_NOTES.md`; the installer offers MeshPeek for `.ags` files.

## 0.5.7 — 2026-10-24

### Added
- **Help → About** links to the project page on GitHub (source code, releases and issues).
- **Background colour** (*Preferences → Appearance → Background*): tick *Own colour* and pick a colour to fill the 3D
  view with it instead of the theme's gradient (e.g. white for screenshots).

### Changed
- **Reflectiveness slider** instead of the material choice (Matte, Plastic, Glossy, Metal) in *Preferences →
  Appearance*, for models and for supports: it moves smoothly from matte (0 %) through plastic and gloss to metal
  (100 %). A material chosen in an earlier version starts the slider at the same look.
- **Faster loading from hard disks**: files are read from start to end in one pass before they are parsed, instead
  of being paged in piecemeal while several threads parse them. A 77 MB STL opened for the first time now takes
  0.6 s; a similar file took 3.4 s before.
- **Binary PLY files load about five times faster** (vertices and triangles are read in parallel).
- **Lychee scenes load faster**: their supports are built and model meshes read on all cores (a scene with 14
  objects and 2,000 supports: 101 ms instead of 134 ms).
- **Stepping through 7z and RAR archives**: in a solid archive (where every model has to be decoded through all
  the files before it) the models met on the way, and up to eight after the one opened, are kept in memory
  (512 MB at most) while you look. The next ones then open at once instead of decoding the archive from its
  start again (six models of a solid 7z: about 5 ms each after the first). In a 7z whose files are packed one
  by one, a model is now decoded on its own instead of after all the files before it.
- At most two files are parsed at the same time. Opening a large folder no longer holds every file in memory at
  once or makes a hard disk jump between them.
- **Esc** closes the open window (Preferences as with *Cancel*, Information, About, Controls, Guide, Check for
  updates) and only quits MeshPeek when no window is open.
- Neighbouring files larger than 300 MB are no longer preloaded for the arrow keys.

### Fixed
- **Clear** while files were still loading: they no longer show up in the emptied scene afterwards. The same
  applies to the old copies after a reload or a change of *Support detail* or the OBJ up axis.
- Opening a folder or a model inside a 7z or RAR archive no longer freezes the window while the folder is searched
  or the archive unpacked.
- Folders are searched without following links to other folders (symbolic links, junctions), which could loop.
- Binary STL files whose header gives the wrong triangle count (0, or extra bytes after the triangles) now load.
- ASCII STL files with names or comments that are not UTF-8 (e.g. accented letters in a Windows code page) now
  load. The *Comment* in the Information window only shows the `solid` line.
- PLY colours stored as floating-point numbers (0 to 1) or 16-bit values are no longer shown as black. The
  `diffuse_red/green/blue` names are recognised as well.
- OBJ vertex colours written from 0 to 255 (instead of 0 to 1) are no longer all white.
- The settings file is written to a temporary file first and then swapped in, so a crash or a full disk cannot
  leave half a file. Opening a folder saves the recent files once instead of after every file.
- The drive list in the Files tab is read once (until ⟳) instead of on every frame.

## 0.5.6 — 2026-10-15

### Added
- **CHITUBOX `.ctp` projects** (the newer CHITUBOX project files): every model where it stands on the plate, at its
  lift, with its supports. The supports are stored as parts without shapes (tips, columns, braces, joints, foot
  cones, link rods); MeshPeek builds the shapes, with the facets of *Support detail*. The (i) icon shows the lift
  and the number of contact points. The layout, worked out from a sample file, is in `docs/formats/CTP_NOTES.md`;
  the installer offers MeshPeek for `.ctp` files.

## 0.5.5 — 2026-10-14

### Added
- **CHITUBOX print files** (`.ctb`, versions 2 to 4, and the encrypted files of newer CHITUBOX versions): the
  sliced layers are stacked and the solid they print is rebuilt (surface nets on cells of about 0.1 mm,
  anti-aliasing included), model and supports as one object on the printer's plate. The information window shows
  the printer, the CHITUBOX version, layers, exposures, print time, screen and cell size. Encrypted files are
  decrypted with the key UVtools publishes. The installer offers MeshPeek for `.ctb` files; the format is
  described in `docs/formats/CTB_NOTES.md`.

### Fixed
- The Windows program gives its main thread an 8 MB stack instead of 1 MB. It crashed twice with a stack
  overflow when opening a big print file right after being built; the cause was not found.

## 0.5.0 — 2026-10-14

### Added
- **3MF files** (`.3mf`): every object the file places on the build plate, its parts joined, with the
  Production extension's objects in their own model files (Bambu Studio, OrcaSlicer) and the file's unit. Files
  from PrusaSlicer, Bambu Studio and OrcaSlicer show their build plates (all plates of a Bambu project), object
  names and colours: each part in its extruder's or filament's colour, with the colours painted on the model
  (multi-material painting, also where it subdivides triangles); modifiers, negative volumes and support
  blockers or enforcers are left out. Other files show their colour properties (`basematerials`, `colorgroup`). A
  file that uses one colour is shown in MeshPeek's model colour. 3MF is offered by Open and the Files tab, and
  the installer registers it for *Open with*. The format notes are in `docs/formats/3MF_NOTES.md`.
- **Help → Check for updates**: asks GitHub for the latest MeshPeek release; when it is newer than the running
  version, shows its release notes and a button to the download page. MeshPeek only goes online when asked, and
  uses the system's `curl` (built into Windows 10 and 11) rather than shipping its own network code.

### Changed
- The toolbar's **Colours** button is now **Colour objects**. While it is on, each model's name in the Objects
  panel is shown in the model's colour (models with colours of their own, such as 3MF files, keep theirs).

### Also in this release
The changes of 0.4.1, which was not released on its own:
- **Files tab** is a file browser: folders and archives expand in place, double-click goes into them and **Up**
  back out; double-click a model to add it, or select several and use **Add selected** / **Add all**.
- **Arrange** (toolbar, *View → Arrange objects*, key **A**) spreads the models out on the plate so they do not
  overlap, each with its supports.
- **Hide the printer volume** (*View → Printer volume*): keeps the build plate, drops the box above it.

## 0.4.1 — 2026-10-12

### Added
- **Arrange** (toolbar button, *View → Arrange objects*, key **A**): moves the models on the XY plane so their
  footprints do not overlap. Each model moves together with its supports; heights do not change, and the layout
  stays centred where the scene was. Reloading the files restores the original positions.
- **Hide the printer volume** (*View → Printer volume*, or *Preferences → Appearance*): keeps the build plate but
  drops the box above it, and the view frames the plate instead of the whole volume.

### Changed
- **Files tab** is now a file browser: folders and archives expand in place (read when opened), double-clicking a
  folder or archive goes into it and **Up** goes back out (up to the list of drives on Windows). Double-click a model
  to add it to the scene, or select several (Ctrl+click, Shift+click) and use **Add selected**; **Add all** adds every
  model of the current folder (of an archive folder including its sub-folders). All sub-folders are listed, not only
  those holding models, so any folder can be reached.
- *File → Open folder* shows the folder in the Files tab instead of loading every model in it.
- Documentation moved to `docs/` (format specifications in `docs/formats/`); the obsolete Rust migration plan is
  gone and the README has the build prerequisites.

## 0.4.0 — 2026-10-12

### Added
- **CHITUBOX projects (`.chitubox`)**: every model is shown where it stands on the plate, at its lift height, with
  the supports CHITUBOX generated for it (as a "Supports" child in the objects list), also for files from older
  CHITUBOX versions; the information window shows the lift and the number of contact points. The format is not
  published; `docs/formats/CHITUBOX_FILE_FORMAT.md` is a full specification worked out from sample files. The installer offers
  MeshPeek for `.chitubox` files too.

### Changed
- **Preferences** is arranged in sections listed on the left (Appearance with the model and support colours,
  Navigation, Space mouse and, on Windows, System) instead of one long list; the window opens centred, OK / Cancel sit at the bottom
  right, and the explanations moved into tooltips.

### Fixed
- The user guide of 0.3.1 showed wide gaps in the middle of its sentences.

## 0.3.1 — 2026-10-12

### Added
- **Instant previous / next file:** once a file is shown, MeshPeek loads the previous and next model of its folder (or
  archive) in the background, so ← / → show them at once. It costs the memory of two more models;
  *Preferences → Arrow keys* turns it off.

### Changed
- The **user guide** (Help > User guide) is up to date: folders and archives, the arrow keys, rafts and all support
  shapes, and the right menu for Preferences.
- Code documentation: every public item and nearly every function has a docstring; small clean-ups (one helper
  for box corners, the view gizmo's tooltip reuses the view names) and a slightly cheaper lighting shader.

## 0.3.0 — 2026-10-12

### Changed
- **Rafts** are now a port of Lychee's own code. `.lys` objects whose `foundation` is enabled show their raft; all
  eight types are supported (`cylinder`, `cube`, `rectangle`, `grid`, `triangle`, `vectoriel`, `vectorielWall`,
  `pixelate` / `pixelateRound`). A raft follows the object's footprint on the plate (the `triangle` type: thin bars
  between cylinders under the supports); the `angle` is a slope in percent (the top is `size * angle / 100` wider
  than the bottom); `vectorielWall` is a dish with a rim wall that leans outwards. The silhouette types use the
  convex hull or a raster of the object's projection, an approximation of Lychee's traced contour.
- **Support geometry** is now a port of Lychee's own code: every part is a capsule (two spheres joined by a cone,
  rounded ends), the join positions, radii and flat ends follow Lychee's rules, mini supports and braces use its
  short cones (a third of their length, at most 2 mm) and thin radii, braces match the diameter of the support they
  rest on, the foot pad has Lychee's shape and the join cone sits on it. Supports on a raft lose their foot pad and
  start with their join cone on top of the raft.
- **All support shape types**: `cube`, `cylinder` and `cross` tips and base tips, `cube` / `cross` middles and columns,
  `cube`, `cube45`, `octagon`, `cone` and `cross` foot pads, and break points.
- Silhouette rafts with `baseSupport` now cover the feet of the plate supports (Lychee paints a disc around each foot
  into the outline), so a support standing outside the model's outline no longer pokes out of the raft.
- **Braces** between two supports are straight again: Lychee draws each as one capsule from its base to the other
  support, narrowing from the diameter of the support it starts on to that of the support it ends on, and it
  recomputes the normals along that line. I had used the stored normals (those of the parent supports), which gave
  bent braces.

## 0.2.3 — 2026-10-12

### Added
- **Raft:** `.lys` scenes that have the raft switched on now show it: a flat disc under every foot, joined by bars
  to the neighbouring feet. Lychee does not store the raft's shape, so this is an approximation.
- A manual **Build exe** GitHub workflow that builds only the Windows executable.
- Releases now also include the **bare `meshpeek.exe`** (no archive, no installer), next to the zip and the MSI.

### Changed
- **Mouse orbit** is now a turntable by default: dragging sideways turns the model around the vertical (Z) axis
  instead of the current view axis, dragging up/down tilts, the horizon stays level and the view cannot flip over
  the poles. *Preferences → Mouse orbit* switches back to the previous trackball orbit.

### Fixed
- **Mini supports** (short bridges, also those that start on another support) are drawn as the thin uniform rods
  Lychee shows, as thick as their own `extra` point diameters, instead of bent, blunt-ended full-size tubes.
- **Supports that start on the model** (a branch with no parent support) now end in a thin base cone widening to
  the column, like Lychee, instead of a flat end with the full column diameter.
- **Rotated `.lys` objects:** an object rotated about several axes was turned in the wrong order, and the support
  feet ignored the object's yaw, so supports hung sideways and in the wrong place. Objects and their support grids
  now match Lychee (checked on a file rotated about all three axes: every branch and brace support lands on its
  parent).
- **Support rendering:** in some `.lys` files a plate support's `baseNormal` is stored in the object's own rotated
  space instead of world space, which drew long horizontal beams across the model. Both readings are now tried and
  the upward one is used, so every branch support lands on its parent column.

## 0.2.2 — 2026-10-10

### Changed
- **Keyboard:** Ctrl + arrow keys now orbit the model (Shift + arrows still pan). The plain Left / Right arrows
  open the previous / next model file of the same folder, alone in the scene (wrapping around at the ends).
- **Archives behave like folders.** Opening a `.zip`, `.7z` or `.rar` opens only its first model and lists all
  the models of the archive in the Files tab, as if it were a folder. Double-click one, or tick several and press
  *Open selected*, to open others; Left / Right step through the archive's models.
- Only the entry you open is read into memory, not the whole archive.
- *Open folder* and dropping a folder load the model files in it; archives inside it are listed in the Files tab
  (📦) instead of being unpacked automatically.
- The Files tab follows the folder (or archive) of the last file you opened.

### Fixed
- Opening a `.7z` no longer fails with a checksum error on solid archives.

## 0.2.1 — 2026-10-10

### Added
- **Archives:** open or drag and drop `.zip`, `.7z` and `.rar` files; the models inside are read straight into
  memory, nothing is written to disk.
- **Folders and Files tab:** *File → Open folder…*, a *Folder* button and folder drag and drop open every model in
  a folder (sub-folders included). A new *Files* tab next to *Objects* shows a folder tree where you can tick
  several files and open them together.
- **New application icon** (a faceted gem) and a large version of it in the About window, with the author credit.
- **Coloured toolbar icons** with the label underneath; Preferences can switch the text off.
- **Hide / show all objects:** toolbar button, *View* menu entry and the **H** key.
- **Windows installer:** MeshPeek now appears in *Open with* for STL, OBJ, PLY and LYS files (the default program
  is not changed) and adds a *Send to* entry. Preferences has *Make default app…*, which opens the Windows
  *Default apps* settings page.
- **GitHub Actions:** a *Release* workflow builds the Windows and Linux packages and publishes a GitHub release when
  a `v<version>` tag is pushed.
- The window title shows the version.

### Fixed
- Loading many models at once (for example from an archive) crashed with a stack overflow in debug builds;
  loader and parser threads now have a larger stack.

### Changed
- The *CI* workflow no longer runs on every push; start it manually from the Actions tab.

## 0.2.0 — 2026-10-10

### Added
- **Show / hide the button bar** (*View → Button bar*) and **the objects panel** (toolbar button and *View* menu).
- **Model information:** an ℹ icon next to each model opens a window with its full path, triangle count (and
  support triangles), width / depth / height, file format and size, and the STL header comment.
- **Colour each model:** a toolbar button and *View* entry give every model its own colour.
- **Hide the build plate** of `.lys` files (*Preferences → Show build plate*).
- **Esc** closes the program.

### Changed
- *Preferences…* moved from the *Settings* menu (removed) to *File*.
- The theme (System / Light / Dark) moved from *View → Theme* into *Preferences*.

## 0.1.0 — 2026-10-10

First release of the Rust version of MeshPeek (the Python viewer lives on the `python` branch).

- Fast viewer for **STL, OBJ, PLY and Lychee `.lys`** files, with a GPU renderer (wgpu) and an automatic software
  fallback when no GPU is available (`--cpu` forces it).
- `.lys` files load with their models, supports and build plate; large models stay responsive.
- Objects panel with a visibility checkbox per object (a model's supports are shown under it and follow it) and a
  crosshair icon to centre the view on a model and orbit around it.
- Orbit, pan, zoom and roll with the mouse or keyboard; standard views (**0–6**), **F** to fit all, **W** for
  wireframe, and an axis gizmo in the corner.
- **3Dconnexion space mouse** support without the vendor SDK (HID, and `spacenavd` on Linux).
- Preferences: materials and colours for models and supports, support detail, OBJ up axis, space mouse; light and
  dark theme; recent files; Help menu with Controls (F1) and an offline user guide.
- Packages: Windows zip and MSI installer, Linux `.tar.gz` and `.deb`, each with the third-party licenses.
- Licensed under CC BY-NC-SA 4.0.
