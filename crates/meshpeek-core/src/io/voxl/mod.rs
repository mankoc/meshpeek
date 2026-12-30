//! DragonFruit `.voxl` scenes. Format notes: `docs/formats/VOXL_NOTES.md`.
//!
//! In short, little-endian: a 16-byte header, a directory of 20-byte entries, and the chunks it points to, each plain
//! or zlib-compressed. The scene, models and supports are JSON, every mesh is a binary STL.

mod supports;

use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::Path;

use glam::{DMat3, DMat4, DVec3};
use rayon::prelude::*;
use serde_json::Value;

use crate::error::{LoadError, Result};
use crate::io::stl;
use crate::mesh::Mesh;
use crate::scene::{ObjectKind, Plate, Scene, SceneObject};

const HEADER: usize = 16;
const ENTRY: usize = 20;
/// Newest container version this reader understands (3: models can share a mesh chunk).
const VERSION: u32 = 3;
/// Zlib cannot pack more than this many bytes into one: a chunk that claims more is broken.
const MAX_RATIO: usize = 1032;
/// Free space between two plates, in mm.
const PLATE_GAP: f64 = 24.0;
/// More plates than anyone lays out: a broken file must not fill the scene with them.
const MAX_PLATES: usize = 1000;

/// One directory entry whose data lies within the file.
struct Chunk<'a> {
    kind: [u8; 4],
    index: usize,
    compression: u16,
    data: &'a [u8],
    /// Size once unpacked.
    size: usize,
}

impl Chunk<'_> {
    /// The chunk's contents, unpacked.
    fn unpack(&self) -> std::result::Result<Vec<u8>, String> {
        let name = String::from_utf8_lossy(&self.kind);
        let bytes = match self.compression {
            0 => self.data.to_vec(),
            1 if self.size / MAX_RATIO > self.data.len() => {
                return Err(format!("the size of its {name} data is wrong"));
            }
            1 => {
                let mut bytes = Vec::with_capacity(self.size);
                flate2::read::ZlibDecoder::new(self.data)
                    .take(self.size as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| format!("its {name} data is damaged ({e})"))?;
                bytes
            }
            other => return Err(format!("its {name} data uses an unknown compression ({other})")),
        };
        if bytes.len() != self.size {
            return Err(format!("the size of its {name} data is wrong"));
        }
        Ok(bytes)
    }
}

/// The chunks listed in the file's directory.
fn directory(data: &[u8]) -> std::result::Result<Vec<Chunk<'_>>, String> {
    if data.trim_ascii_start().starts_with(b"{") {
        return Err("saved by a pre-release DragonFruit (format version 1), which is not supported".into());
    }
    if data.len() < HEADER || !data.starts_with(b"VOXL") {
        return Err("not a DragonFruit scene (unknown file signature)".into());
    }
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let half = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
    let version = word(4);
    if !(2..=VERSION).contains(&version) {
        return Err(format!("format version {version} is not supported"));
    }
    let count = word(8) as usize;
    if count > (data.len() - HEADER) / ENTRY {
        return Err("the chunk directory is cut short".into());
    }
    (0..count)
        .map(|i| {
            let at = HEADER + i * ENTRY;
            let (offset, stored) = (word(at + 8) as usize, word(at + 12) as usize);
            let kind: [u8; 4] = data[at..at + 4].try_into().unwrap();
            let chunk = data
                .get(offset..offset.saturating_add(stored))
                .ok_or_else(|| format!("its {} data lies outside the file", String::from_utf8_lossy(&kind)))?;
            let (index, compression) = (half(at + 4) as usize, half(at + 6));
            Ok(Chunk { kind, index, compression, data: chunk, size: word(at + 16) as usize })
        })
        .collect()
}

/// `value[key]` as a finite number.
fn number(value: &Value, key: &str) -> Option<f64> {
    value.get(key)?.as_f64().filter(|n| n.is_finite())
}

/// `value[key]` as a point or vector `{x, y, z}`.
fn vector(value: &Value, key: &str) -> Option<DVec3> {
    let v = value.get(key)?;
    Some(DVec3::new(number(v, "x")?, number(v, "y")?, number(v, "z")?))
}

/// `value[key]` as text.
fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

/// `value[key]` as a list; empty if it is missing.
fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Index of the mesh chunk a model uses: its own, or that of the model it is a copy of.
fn mesh_index(model: &Value, position: usize) -> usize {
    let shared = model.get("mesh").and_then(|m| m.get("chunkIndex")).and_then(Value::as_u64);
    shared.and_then(|i| usize::try_from(i).ok()).unwrap_or(position)
}

/// Object -> world: the mesh is centred on its bounding box, scaled, turned about X, then Y, then Z (radians) and
/// moved to its position, which is the height of its centre.
fn placement(model: &Value, mesh: &Mesh) -> Option<DMat4> {
    let transform = model.get("transform")?;
    let (position, turn) = (vector(transform, "position")?, vector(transform, "rotation")?);
    let scale = vector(transform, "scale")?;
    let (lo, hi) = mesh.bounds()?;
    let centre = (DVec3::from_array(lo.map(f64::from)) + DVec3::from_array(hi.map(f64::from))) / 2.0;
    let linear = DMat3::from_rotation_z(turn.z)
        * DMat3::from_rotation_y(turn.y)
        * DMat3::from_rotation_x(turn.x)
        * DMat3::from_diagonal(scale);
    Some(DMat4::from_translation(position) * DMat4::from_mat3(linear) * DMat4::from_translation(-centre))
}

/// The build plates: the printer's build volume, repeated in the grid DragonFruit lays several plates out in.
fn plates(meta: &Value, scene: &Value, extensions: &Value, models: &[Value]) -> Vec<Plate> {
    let volume = meta.pointer("/printer/printer/buildVolumeMm").unwrap_or(&Value::Null);
    let side = |key: &str| number(volume, key).filter(|n| *n > 0.0);
    let (Some(width), Some(depth), Some(height)) = (side("width"), side("depth"), side("height")) else {
        return Vec::new();
    };
    let listed = list(scene, "plates");
    let count = listed.len().clamp(1, MAX_PLATES);
    let ordering = extensions.get("plateOrdering").unwrap_or(&Value::Null);
    let columns = if text(ordering, "mode") == Some("fixed") {
        number(ordering, "columns").map_or(3, |n| n.round().clamp(1.0, 12.0) as usize)
    } else {
        (1..).find(|n| n * n >= count).unwrap_or(1) // as square as possible, wider rather than deeper
    };
    let offset = |i: usize| {
        DVec3::new((i % columns) as f64 * (width + PLATE_GAP), (i / columns) as f64 * (depth + PLATE_GAP), 0.0)
    };

    // The origin is the centre or the front left corner of the first plate, by a setting the file does not have:
    // take the corner only if the models fit that way and no other.
    let on_plate: Vec<DVec3> = models
        .iter()
        .filter_map(|model| {
            let id = text(model, "plateId");
            let plate = listed.iter().take(count).position(|p| id.is_some() && text(p, "id") == id).unwrap_or(0);
            Some(vector(model.get("transform")?, "position")? - offset(plate))
        })
        .collect();
    let fits = |low: DVec3| {
        on_plate.iter().all(|p| (low.x..=low.x + width).contains(&p.x) && (low.y..=low.y + depth).contains(&p.y))
    };
    let half = DVec3::new(width / 2.0, depth / 2.0, 0.0);
    let first = if !fits(-half) && fits(DVec3::ZERO) { half } else { DVec3::ZERO };
    (0..count).map(|i| Plate { size: [width, depth, height], position: (first + offset(i)).to_array() }).collect()
}

/// Load a `.voxl` scene whose bytes are `data`: its models, their supports (with `support_sides` facets round) and
/// the build plates. `path` names it in errors and in the objects.
pub fn load_bytes(data: &[u8], path: &Path, support_sides: u32) -> Result<Scene> {
    let bad = |what: String| LoadError::format(format!("{}: {what}", path.display()));
    let chunks = directory(data).map_err(bad)?;
    let json = |kind: &[u8; 4]| -> Result<Value> {
        let Some(chunk) = chunks.iter().find(|c| c.kind == *kind) else { return Ok(Value::Null) };
        let bytes = chunk.unpack().map_err(bad)?;
        serde_json::from_slice(&bytes)
            .map_err(|e| bad(format!("its {} data is not valid ({e})", String::from_utf8_lossy(kind))))
    };
    let models = json(b"MODL")?;
    let models = models.as_array().ok_or_else(|| bad("it has no list of models".into()))?;
    let (meta, scene_state, support_state) = (json(b"META")?, json(b"SCNE")?, json(b"SUPP")?);
    let extensions = json(b"EXTD").unwrap_or_default(); // only for the plate grid

    // copies of a model share its mesh: read each one once
    let wanted: BTreeSet<usize> = models.iter().enumerate().map(|(i, m)| mesh_index(m, i)).collect();
    let mut meshes: HashMap<usize, std::result::Result<Mesh, String>> = wanted
        .into_par_iter()
        .map(|index| {
            let chunk = chunks.iter().find(|c| c.kind == *b"MESH" && c.index == index);
            let mesh = chunk
                .ok_or_else(|| "its mesh is not in the file".to_string())
                .and_then(Chunk::unpack)
                .and_then(|bytes| stl::load_bytes(&bytes, path).map_err(|e| e.to_string()));
            (index, mesh)
        })
        .collect();
    let mut uses: HashMap<usize, usize> = HashMap::new();
    for (i, model) in models.iter().enumerate() {
        *uses.entry(mesh_index(model, i)).or_default() += 1;
    }

    let printer = meta.pointer("/printer/printer/name").and_then(Value::as_str);
    let mut support_meshes = supports::build(&support_state, support_sides.max(3) as usize);
    let mut scene = Scene { plates: plates(&meta, &scene_state, &extensions, models), ..Scene::default() };
    for (i, model) in models.iter().enumerate() {
        let name = text(model, "name").filter(|n| !n.is_empty()).map_or_else(|| format!("Model {}", i + 1), Into::into);
        let index = mesh_index(model, i);
        let left = uses.entry(index).or_default();
        *left = left.saturating_sub(1);
        // the last model that uses a mesh takes it, the others get a copy
        let mesh = if *left == 0 { meshes.remove(&index) } else { meshes.get(&index).cloned() };
        let mesh = match mesh.unwrap_or_else(|| Err("its mesh is not in the file".into())) {
            Ok(mesh) => mesh,
            Err(reason) => {
                scene.skipped.push(format!("{name}: {reason}"));
                continue;
            }
        };
        let Some(transform) = placement(model, &mesh) else {
            scene.skipped.push(format!("{name}: its placement is not valid"));
            continue;
        };
        let supports = text(model, "id").and_then(|id| support_meshes.remove(id));
        let mut info = Vec::new();
        if let Some(printer) = printer {
            info.push(("Printer".to_string(), printer.to_string()));
        }
        if let Some(supports) = &supports {
            info.push(("Contact points".to_string(), supports.contacts.to_string()));
        }
        let mut object = SceneObject::new(name, mesh, path);
        object.transform = transform;
        object.visible = model.get("visible").and_then(Value::as_bool).unwrap_or(true);
        object.info = info.clone();
        let parent = scene.objects.len();
        scene.objects.push(object);
        if let Some(supports) = supports.filter(|s| s.mesh.n_faces() > 0) {
            let mut child = SceneObject::new("Supports", supports.mesh, path); // already in world coordinates
            child.kind = ObjectKind::Support;
            child.parent = Some(parent);
            child.info = info;
            scene.objects.push(child);
        }
    }
    if scene.objects.is_empty() {
        let reason = scene.skipped.first().map_or("the scene is empty".into(), |s| format!("no readable models ({s})"));
        return Err(bad(reason));
    }
    Ok(scene)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use serde_json::json;

    use super::*;

    /// A `.voxl` file with these chunks: type, index, packed or not, contents.
    fn file(version: u32, chunks: &[(&[u8; 4], u16, bool, Vec<u8>)]) -> Vec<u8> {
        let mut data = b"VOXL".to_vec();
        for word in [version, chunks.len() as u32, 0] {
            data.extend(word.to_le_bytes());
        }
        let mut body = Vec::new();
        for (kind, index, packed, contents) in chunks {
            let stored = if *packed {
                let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
                encoder.write_all(contents).unwrap();
                encoder.finish().unwrap()
            } else {
                contents.clone()
            };
            data.extend(*kind);
            data.extend(index.to_le_bytes());
            data.extend((*packed as u16).to_le_bytes());
            let offset = HEADER + chunks.len() * ENTRY + body.len();
            for word in [offset, stored.len(), contents.len()] {
                data.extend((word as u32).to_le_bytes());
            }
            body.extend(stored);
        }
        data.extend(body);
        data
    }

    /// A binary STL of one triangle spanning (10, 0, 0) to (12, 4, 6): its centre is (11, 2, 3).
    fn triangle() -> Vec<u8> {
        let mut stl = vec![0u8; 80];
        stl.extend(1u32.to_le_bytes());
        for v in [0.0f32, 0.0, 1.0, 10.0, 0.0, 0.0, 12.0, 0.0, 6.0, 10.0, 4.0, 0.0] {
            stl.extend(v.to_le_bytes());
        }
        stl.extend([0, 0]);
        stl
    }

    fn model(id: &str, position: [f64; 3], rotation: [f64; 3]) -> Value {
        let xyz = |v: [f64; 3]| json!({"x": v[0], "y": v[1], "z": v[2]});
        json!({
            "id": id, "name": format!("{id}.stl"), "visible": true, "mesh": {"mode": "embedded-chunk"},
            "transform": {"position": xyz(position), "rotation": xyz(rotation), "scale": xyz([1.0, 1.0, 1.0])},
        })
    }

    fn scene(models: Value, scene: Value, supports: Value, extensions: Value) -> Vec<u8> {
        let meta = json!({"printer": {"printer": {
            "name": "Test", "buildVolumeMm": {"width": 100.0, "depth": 50.0, "height": 150.0}}}});
        let bytes = |v: Value| v.to_string().into_bytes();
        file(
            3,
            &[
                (b"META", 0, false, bytes(meta)),
                (b"SCNE", 0, false, bytes(scene)),
                (b"MODL", 0, true, bytes(models)),
                (b"NEW!", 7, false, vec![1, 2, 3]), // unknown chunks are ignored
                (b"MESH", 0, true, triangle()),
                (b"SUPP", 0, true, bytes(supports)),
                (b"EXTD", 0, false, bytes(extensions)),
            ],
        )
    }

    fn load(data: &[u8]) -> Result<Scene> {
        load_bytes(data, Path::new("t.voxl"), 12)
    }

    fn close(a: DVec3, b: [f64; 3]) {
        assert!((a - DVec3::from_array(b)).length() < 1e-6, "{a} is not {b:?}");
    }

    #[test]
    fn a_model_is_centred_then_turned_about_x_y_z_and_moved() {
        let quarter = std::f64::consts::FRAC_PI_2;
        let data =
            scene(json!([model("a", [5.0, 6.0, 7.0], [quarter, 0.0, quarter])]), json!({}), json!({}), json!({}));
        let scene = load(&data).unwrap();
        assert_eq!((scene.objects.len(), scene.objects[0].name.as_str()), (1, "a.stl"));
        let at = |p: [f64; 3]| scene.objects[0].transform.transform_point3(DVec3::from_array(p));
        close(at([11.0, 2.0, 3.0]), [5.0, 6.0, 7.0]); // the centre
        close(at([12.0, 2.0, 3.0]), [5.0, 7.0, 7.0]); // X: unchanged by the first turn, to Y by the last
        close(at([11.0, 3.0, 3.0]), [5.0, 6.0, 8.0]); // Y: up, and stays
        close(at([11.0, 2.0, 4.0]), [6.0, 6.0, 7.0]); // Z: to -Y, then to X
    }

    #[test]
    fn copies_share_a_mesh_and_a_model_without_one_is_skipped() {
        let mut copy = model("b", [0.0; 3], [0.0; 3]);
        copy["mesh"]["chunkIndex"] = json!(0);
        copy["visible"] = json!(false);
        let lost = model("c", [0.0; 3], [0.0; 3]); // chunk 2 does not exist
        let data = scene(json!([model("a", [0.0; 3], [0.0; 3]), copy, lost]), json!({}), json!({}), json!({}));
        let scene = load(&data).unwrap();
        assert_eq!(scene.objects.len(), 2);
        assert_eq!(scene.objects[0].mesh, scene.objects[1].mesh);
        assert!(scene.objects[0].visible && !scene.objects[1].visible);
        assert_eq!(scene.skipped, ["c.stl: its mesh is not in the file"]);
    }

    #[test]
    fn supports_belong_to_their_model_and_stay_in_world_coordinates() {
        let root = |model: &str, x: f64| {
            json!({"id": format!("r{model}"), "modelId": model, "diameter": 4.0, "diskHeight": 0.5, "coneHeight": 1.0,
                   "transform": {"pos": {"x": x, "y": 0.0, "z": 0.0}}})
        };
        let mut copy = model("b", [30.0, 0.0, 9.0], [0.0; 3]);
        copy["mesh"]["chunkIndex"] = json!(0);
        let supports = json!({"roots": [root("a", 1.0), root("b", 30.0)]});
        let data = scene(json!([model("a", [0.0, 0.0, 9.0], [0.0; 3]), copy]), json!({}), supports, json!({}));
        let scene = load(&data).unwrap();
        let children: Vec<_> = scene.objects.iter().filter(|o| o.kind == ObjectKind::Support).collect();
        assert_eq!(children.iter().map(|o| o.parent).collect::<Vec<_>>(), [Some(0), Some(2)]);
        assert_eq!(children[1].transform, DMat4::IDENTITY);
        let (lo, hi) = children[1].mesh.bounds().unwrap();
        assert!((lo[0] - 28.0).abs() < 1e-4 && (hi[0] - 32.0).abs() < 1e-4 && lo[2].abs() < 1e-4);
    }

    #[test]
    fn plates_form_the_grid_of_the_file() {
        let at = |ids: usize, extensions: Value, models: Value| -> Vec<[f64; 3]> {
            let ids: Vec<Value> = (0..ids).map(|i| json!({"id": format!("p{i}")})).collect();
            let scene = load(&scene(models, json!({"plates": ids}), json!({}), extensions)).unwrap();
            assert!(scene.plates.iter().all(|p| p.size == [100.0, 50.0, 150.0]));
            scene.plates.iter().map(|p| p.position).collect()
        };
        let one = |x: f64, y: f64| json!([model("a", [x, y, 0.0], [0.0; 3])]);
        assert_eq!(at(0, json!({}), one(-5.0, 0.0)), [[0.0; 3]]);
        let fixed = json!({"plateOrdering": {"mode": "fixed", "columns": 2}});
        assert_eq!(at(3, fixed, one(0.0, 0.0)), [[0.0; 3], [124.0, 0.0, 0.0], [0.0, 74.0, 0.0]]);
        // without a stored grid it is as square as possible: five plates are three wide
        assert_eq!(at(5, json!({}), one(0.0, 0.0))[2..4], [[248.0, 0.0, 0.0], [0.0, 74.0, 0.0]]);
        // a model that only fits with the origin in the corner, and one on the second plate that fits either way
        assert_eq!(at(1, json!({}), one(90.0, 40.0)), [[50.0, 25.0, 0.0]]);
        let mut second = one(124.0 - 5.0, 0.0);
        second[0]["plateId"] = json!("p1");
        assert_eq!(at(2, json!({}), second)[0], [0.0; 3]);
    }

    #[test]
    fn broken_files_are_refused() {
        let good = scene(json!([model("a", [0.0; 3], [0.0; 3])]), json!({}), json!({}), json!({}));
        assert!(load(&good).is_ok());
        for length in 0..good.len() {
            assert!(load(&good[..length]).is_err(), "cut to {length} bytes");
        }
        let with = |at: usize, value: u32| {
            let mut data = good.clone();
            data[at..at + 4].copy_from_slice(&value.to_le_bytes());
            load(&data).unwrap_err().to_string()
        };
        assert!(with(4, 4).contains("version 4"));
        assert!(with(8, u32::MAX).contains("directory"));
        let models = HEADER + 2 * ENTRY;
        assert!(with(models + 8, u32::MAX).contains("outside the file"));
        assert!(with(models + 16, u32::MAX).contains("size")); // claims far more than zlib can pack
        assert!(with(models + 16, 5).contains("size"));
        assert!(load(b"{\"magic\":\"VOXL\",\"version\":1}").unwrap_err().to_string().contains("version 1"));
    }
}
