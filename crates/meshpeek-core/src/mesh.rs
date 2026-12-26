//! The triangle mesh shared by all loaders and the renderer.

use rayon::prelude::*;

/// Triangle mesh as plain arrays: float32 positions and 32-bit triangle indices.
///
/// `colors` holds per-vertex RGB when the file provides it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    /// Vertex positions.
    pub vertices: Vec<[f32; 3]>,
    /// Triangles as three indices into `vertices`, counter-clockwise seen from outside.
    pub faces: Vec<[u32; 3]>,
    /// Per-vertex colours, as long as `vertices` when present.
    pub colors: Option<Vec<[u8; 3]>>,
}

impl Mesh {
    /// A mesh without colours.
    pub fn new(vertices: Vec<[f32; 3]>, faces: Vec<[u32; 3]>) -> Self {
        Self { vertices, faces, colors: None }
    }

    /// Number of triangles.
    pub fn n_faces(&self) -> usize {
        self.faces.len()
    }

    /// Axis-aligned bounds `(min, max)`; `None` for a mesh without vertices.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let first = *self.vertices.first()?;
        Some(self.vertices.iter().fold((first, first), |(mut lo, mut hi), v| {
            for i in 0..3 {
                lo[i] = lo[i].min(v[i]);
                hi[i] = hi[i].max(v[i]);
            }
            (lo, hi)
        }))
    }

    /// Indexed mesh from triangle corner coordinates (three per triangle), merging corners at identical
    /// positions.
    ///
    /// Formats like STL repeat every shared vertex for each triangle (about 6x on a closed mesh); merging
    /// them cuts vertex memory and GPU vertex work by that factor. Matches positions bit-for-bit.
    pub fn from_corners(corners: &[[f32; 3]]) -> Self {
        Self::from_colored_corners(corners, None)
    }

    /// Like [`Self::from_corners`], with one colour per triangle: corners are merged only where the colours match too,
    /// so colour borders stay sharp.
    pub fn from_colored_corners(corners: &[[f32; 3]], face_colors: Option<&[[u8; 3]]>) -> Self {
        assert!(corners.len().is_multiple_of(3), "corner count must be a multiple of 3");
        let color = |i: usize| face_colors.map_or([0; 3], |c| c[i / 3]);
        let key = |i: usize| {
            let (c, [r, g, b]) = (corners[i], color(i));
            (
                (c[0].to_bits() as u64) << 32 | c[1].to_bits() as u64,
                (c[2].to_bits() as u64) << 24 | u64::from_be_bytes([0, 0, 0, 0, 0, r, g, b]),
            )
        };
        let mut order: Vec<u32> = (0..corners.len() as u32).collect();
        order.par_sort_unstable_by_key(|&i| key(i as usize));

        let mut vertices = Vec::new();
        let mut colors = Vec::new();
        let mut remap = vec![0u32; corners.len()];
        let mut previous = None;
        for &i in &order {
            let k = key(i as usize);
            if previous != Some(k) {
                vertices.push(corners[i as usize]);
                colors.push(color(i as usize));
                previous = Some(k);
            }
            remap[i as usize] = (vertices.len() - 1) as u32;
        }
        let faces = remap.as_chunks::<3>().0.iter().map(|t| [t[0], t[1], t[2]]).collect();
        Self { vertices, faces, colors: face_colors.map(|_| colors) }
    }

    /// Concatenate meshes, offsetting each one's indices. Colours are kept only if every mesh has them.
    pub fn merge(meshes: impl IntoIterator<Item = Mesh>) -> Self {
        let meshes: Vec<Mesh> = meshes.into_iter().collect();
        let (vertices, faces) = meshes.iter().fold((0, 0), |(v, f), m| (v + m.vertices.len(), f + m.faces.len()));
        // the room for all of them at once: supports are thousands of small pieces, so growing step by step
        // would copy the arrays again and again
        let mut out = Mesh { vertices: Vec::with_capacity(vertices), faces: Vec::with_capacity(faces), colors: None };
        let mut colors = Some(Vec::new());
        for mesh in meshes {
            let offset = out.vertices.len() as u32;
            out.faces.extend(mesh.faces.iter().map(|f| [f[0] + offset, f[1] + offset, f[2] + offset]));
            colors = match (colors, mesh.colors) {
                (Some(mut all), Some(c)) => {
                    all.extend(c);
                    Some(all)
                }
                _ => None,
            };
            out.vertices.extend(mesh.vertices);
        }
        out.colors = colors.filter(|c| !c.is_empty());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_corners_merges_shared_corners_and_keeps_triangles() {
        let quad = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 0., 0.], [1., 1., 0.], [0., 1., 0.]];
        let mesh = Mesh::from_corners(&quad);
        assert_eq!(mesh.vertices.len(), 4);
        let rebuilt: Vec<[f32; 3]> = mesh.faces.iter().flatten().map(|&i| mesh.vertices[i as usize]).collect();
        assert_eq!(rebuilt, quad);
    }

    #[test]
    fn merge_offsets_indices() {
        let tri = Mesh::new(vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]], vec![[0, 1, 2]]);
        let merged = Mesh::merge([tri.clone(), tri]);
        assert_eq!(merged.faces, vec![[0, 1, 2], [3, 4, 5]]);
        assert_eq!(merged.vertices.len(), 6);
    }
}
