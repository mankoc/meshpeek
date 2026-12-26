//! STL reader. Binary files are read straight from the memory map in parallel; shared corners are merged.

use std::path::Path;

use rayon::prelude::*;

use crate::error::{LoadError, Result};
use crate::io::read_file;
use crate::mesh::Mesh;

const HEADER: usize = 84; // 80-byte comment + u32 triangle count
const RECORD: usize = 50; // normal, 3 corners (12 floats), u16 attribute

/// Load an STL file (binary or ASCII).
pub fn load(path: &Path) -> Result<Mesh> {
    load_bytes(&read_file(path)?, path)
}

/// Parse file contents already in memory; `path` only names the file in error messages.
pub fn load_bytes(data: &[u8], path: &Path) -> Result<Mesh> {
    let (corners, colors) = if is_binary(data) { binary_corners(data) } else { (ascii_corners(data, path)?, None) };
    if corners.is_empty() {
        return Err(LoadError::format(format!("{}: no triangles found", path.display())));
    }
    Ok(Mesh::from_colored_corners(&corners, colors.as_deref()))
}

/// Grey for triangles of a coloured STL that have no colour of their own.
const NO_COLOR: [u8; 3] = [0xc3, 0xcc, 0xd9];

/// The colour of one triangle from its attribute bytes: 5 bits per channel. VisCAM / SolidView: blue in the low bits,
/// bit 15 set = has a colour. Materialise Magics (`magics` = the header's `COLOR=` colour): red in the low bits,
/// bit 15 set = use the header colour.
fn face_color(attribute: u16, magics: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let channel = |shift: u16| {
        let v = (attribute >> shift & 31) as u8;
        v << 3 | v >> 2
    };
    let has_own = (attribute & 0x8000 != 0) != magics.is_some();
    match magics {
        _ if !has_own => magics,
        Some(_) => Some([channel(0), channel(5), channel(10)]),
        None => Some([channel(10), channel(5), channel(0)]),
    }
}

/// The 80-byte header comment of a binary STL (or the name after `solid` in an ASCII one), if it says anything.
pub fn comment(data: &[u8]) -> Option<String> {
    let mut header = &data[..data.len().min(80)];
    if !is_binary(data) {
        header = header.split(|&b| b == b'\n' || b == b'\r').next().unwrap_or_default(); // the `solid` line
    }
    let text = String::from_utf8_lossy(header);
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let text = text.trim().trim_start_matches("solid").trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Size check first rather than the "solid" prefix: many binary STLs start with "solid" too.
fn is_binary(data: &[u8]) -> bool {
    if data.len() < HEADER {
        return false;
    }
    if HEADER + count(data) * RECORD == data.len() {
        return true;
    }
    // a count that does not fit the size (some exporters write 0, or add bytes after the triangles): text that
    // starts with "solid" and has a "facet" soon after is ASCII, anything else binary
    let head = &data[..data.len().min(1024)];
    let starts = head.trim_ascii_start().get(..5).is_some_and(|w| w.eq_ignore_ascii_case(b"solid"));
    !(starts && head.windows(5).any(|w| w.eq_ignore_ascii_case(b"facet")))
}

/// The triangle count in a binary STL's header.
fn count(data: &[u8]) -> usize {
    u32::from_le_bytes(data[80..84].try_into().unwrap()) as usize
}

/// The three corners of every triangle of a binary STL, and a colour per triangle if the file has colours (see
/// [`face_color`]). A count that does not fit the size is trusted only when it is smaller (bytes after the
/// triangles); otherwise every whole record is read.
fn binary_corners(data: &[u8]) -> (Vec<[f32; 3]>, Option<Vec<[u8; 3]>>) {
    let f = |b: &[u8], i: usize| f32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let whole = (data.len() - HEADER) / RECORD;
    let records = match count(data) {
        n if n > 0 && n <= whole => n,
        _ => whole,
    };
    let records = &data[HEADER..HEADER + records * RECORD];
    let corners = records
        .par_chunks_exact(RECORD)
        .flat_map_iter(|r| (0..3).map(move |c| [f(r, 12 + c * 12), f(r, 16 + c * 12), f(r, 20 + c * 12)]))
        .collect();
    // Magics: "COLOR=" and RGBA bytes in the header
    let header = &data[..80];
    let magics = header.windows(10).find(|w| w.starts_with(b"COLOR=")).map(|w| [w[6], w[7], w[8]]);
    let attribute = |r: &[u8]| u16::from_le_bytes([r[48], r[49]]);
    let colored = magics.is_some() || records.par_chunks_exact(RECORD).any(|r| attribute(r) & 0x8000 != 0);
    let colors = colored.then(|| {
        records.par_chunks_exact(RECORD).map(|r| face_color(attribute(r), magics).unwrap_or(NO_COLOR)).collect()
    });
    (corners, colors)
}

/// The corners of every `vertex` line of an ASCII STL. Read as bytes, not text: names and comments are often
/// in a local code page rather than UTF-8.
fn ascii_corners(data: &[u8], path: &Path) -> Result<Vec<[f32; 3]>> {
    let mut tokens = data.split(u8::is_ascii_whitespace).filter(|t| !t.is_empty());
    let mut corners = Vec::new();
    while let Some(token) = tokens.next() {
        if token.eq_ignore_ascii_case(b"vertex") {
            let mut c = [0f32; 3];
            for value in &mut c {
                let t = tokens.next().unwrap_or_default();
                *value = fast_float2::parse::<f64, _>(t).map_err(|_| {
                    let t = String::from_utf8_lossy(t);
                    LoadError::format(format!("{}: bad vertex value {t:?}", path.display()))
                })? as f32;
            }
            corners.push(c);
        }
    }
    if corners.len() % 3 != 0 {
        return Err(LoadError::format(format!("{}: vertex count is not a multiple of 3", path.display())));
    }
    Ok(corners)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn write_binary(path: &Path, corners: &[[f32; 3]]) {
        let mut bytes = b"solid looks-like-ascii".to_vec(); // binary file whose header starts with "solid"
        bytes.resize(80, b' ');
        bytes.extend((corners.len() as u32 / 3).to_le_bytes());
        for tri in corners.chunks(3) {
            bytes.extend([0u8; 12]);
            tri.iter().flatten().for_each(|v| bytes.extend(v.to_le_bytes()));
            bytes.extend([0u8; 2]);
        }
        std::fs::write(path, bytes).unwrap();
    }

    const TRI: [[f32; 3]; 3] = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]];

    #[test]
    fn binary_with_solid_header() {
        let dir = std::env::temp_dir().join("meshpeek-stl-bin");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.stl");
        let shifted = TRI.map(|v| v.map(|x| x + 2.0));
        write_binary(&path, &[TRI, shifted].concat());
        let mesh = load(&path).unwrap();
        assert_eq!(mesh.n_faces(), 2);
        assert_eq!(mesh.faces[1].map(|i| mesh.vertices[i as usize]), shifted);
        assert_eq!(mesh.colors, None);
    }

    #[test]
    fn face_colours() {
        // VisCAM: bit 15 = has a colour, blue in the low bits
        assert_eq!(face_color(0x8000 | 31 << 10, None), Some([255, 0, 0]));
        assert_eq!(face_color(31 << 10, None), None);
        // Magics: red in the low bits, bit 15 = the header colour
        assert_eq!(face_color(31, Some([1, 2, 3])), Some([255, 0, 0]));
        assert_eq!(face_color(0x8000 | 31, Some([1, 2, 3])), Some([1, 2, 3]));
    }

    #[test]
    fn colour_borders_stay_sharp() {
        let quad = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 0., 0.], [1., 1., 0.], [0., 1., 0.]];
        let plain = Mesh::from_colored_corners(&quad, Some(&[[9; 3], [9; 3]]));
        assert_eq!(plain.vertices.len(), 4);
        let two = Mesh::from_colored_corners(&quad, Some(&[[255, 0, 0], [0, 0, 255]]));
        assert_eq!(two.vertices.len(), 6);
        assert_eq!(two.faces[1].map(|i| two.colors.as_ref().unwrap()[i as usize]), [[0, 0, 255]; 3]);
    }

    #[test]
    fn ascii() {
        let dir = std::env::temp_dir().join("meshpeek-stl-ascii");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.stl");
        let facet: String = TRI.iter().map(|v| format!("vertex {} {} {}\n", v[0], v[1], v[2])).collect();
        std::fs::write(
            &path,
            format!("solid t\nfacet normal 0 0 1\nouter loop\n{facet}endloop\nendfacet\nendsolid t\n"),
        )
        .unwrap();
        assert_eq!(load(&path).unwrap().n_faces(), 1);
    }

    #[test]
    fn ascii_in_a_local_code_page_and_its_comment() {
        let facet: String = TRI.iter().map(|v| format!("vertex {} {} {}\n", v[0], v[1], v[2])).collect();
        let mut data = b"solid Pi\xf1ata\n".to_vec(); // Latin-1, not UTF-8
        data.extend(format!("facet normal 0 0 1\nouter loop\n{facet}endloop\nendfacet\nendsolid\n").bytes());
        assert_eq!(load_bytes(&data, Path::new("t.stl")).unwrap().n_faces(), 1);
        assert_eq!(comment(&data).unwrap(), "Pi\u{fffd}ata"); // the first line only
    }

    #[test]
    fn binary_with_a_count_that_does_not_fit() {
        let dir = std::env::temp_dir().join("meshpeek-stl-count");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.stl");
        let shifted = TRI.map(|v| v.map(|x| x + 2.0));
        write_binary(&path, &[TRI, shifted].concat());
        let good = std::fs::read(&path).unwrap();
        let mut zero = good.clone();
        zero[80..84].fill(0); // count 0: both records are read
        assert_eq!(load_bytes(&zero, &path).unwrap().n_faces(), 2);
        let mut trailing = good.clone();
        trailing[80..84].copy_from_slice(&1u32.to_le_bytes()); // count 1, then other data: one triangle
        assert_eq!(load_bytes(&trailing, &path).unwrap().n_faces(), 1);
        let mut padded = good;
        padded.extend([0u8; 7]); // bytes after the triangles, count right
        assert_eq!(load_bytes(&padded, &path).unwrap().n_faces(), 2);
    }
}
