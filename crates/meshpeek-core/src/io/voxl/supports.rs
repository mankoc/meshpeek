//! The supports of a `.voxl` scene, built from their description (`docs/formats/VOXL_NOTES.md`, "Supports").
//!
//! Everything is in world coordinates. A support whose data is incomplete is left out, the others are still built.

use std::collections::HashMap;

use glam::DVec3;
use rayon::prelude::*;
use serde_json::Value;

use super::{list, number, text, vector};
use crate::io::lys::supports::{polygon, prism, sphere};
use crate::mesh::Mesh;

/// A joint, and so a knot, is this much wider than its shaft (mm).
const JOINT_EXTRA: f64 = 0.1;
/// Height of the disc under a stump (mm).
const STUMP_DISC: f64 = 0.1;

/// The supports of one model.
#[derive(Default)]
pub struct Supports {
    pub mesh: Mesh,
    /// Number of places where they touch a model.
    pub contacts: usize,
}

/// One simple shape a support is made of.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    /// Round bar or cone with flat ends: end points and radii.
    Bar(DVec3, DVec3, f64, f64),
    Ball(DVec3, f64),
}

impl Shape {
    /// Its surface with `sides` facets around; `None` if a number in it is unusable.
    fn mesh(self, sides: usize) -> Option<Mesh> {
        match self {
            Self::Bar(a, b, r_a, r_b) => ((b - a).length() > 1e-6 && r_a.max(r_b) > 0.0)
                .then(|| prism(a, b, &polygon(sides, 1.0, 0.0), r_a.max(1e-4), r_b.max(1e-4))),
            Self::Ball(centre, radius) => (radius > 0.0).then(|| sphere(centre, radius, sides)),
        }
    }
}

/// The lists the supports refer to by id.
struct Index<'a> {
    knots: HashMap<&'a str, &'a Value>,
    roots: HashMap<&'a str, &'a Value>,
}

/// The support meshes of each model (by model id), with `sides` facets around.
pub fn build(state: &Value, sides: usize) -> HashMap<String, Supports> {
    let by_id = |key: &str| list(state, key).iter().filter_map(|v| Some((text(v, "id")?, v))).collect();
    let mut index = Index { knots: by_id("knots"), roots: by_id("roots") };
    // kickstands come with their root and knot, normally listed above as well
    for stand in list(state, "kickstands") {
        for (key, all) in [("root", &mut index.roots), ("hostKnot", &mut index.knots)] {
            if let Some((id, value)) = stand.get(key).and_then(|v| Some((text(v, "id")?, v))) {
                all.entry(id).or_insert(value);
            }
        }
    }

    let mut shapes: HashMap<&str, (Vec<Shape>, usize)> = HashMap::new();
    let mut shaft_radius: HashMap<&str, f64> = HashMap::new(); // root id -> radius of the shaft on it
    type Builder = for<'a> fn(&'a Value, &Index<'a>, &mut Vec<Shape>) -> Option<usize>;
    let kinds: [(&str, Builder); 8] = [
        ("trunks", trunk),
        ("branches", branch),
        ("leaves", leaf),
        ("braces", brace),
        ("kickstands", kickstand),
        ("twigs", twig),
        ("sticks", stick),
        ("stumps", stump),
    ];
    for (key, builder) in kinds {
        for entity in list(state, key) {
            let entity = entity.get("kickstand").unwrap_or(entity);
            let Some(model) = text(entity, "modelId") else { continue };
            if let (Some(root), Some(first)) = (text(entity, "rootId"), list(entity, "segments").first()) {
                shaft_radius.extend(number(first, "diameter").map(|d| (root, d / 2.0)));
            }
            let mut parts = Vec::new();
            if let Some(contacts) = builder(entity, &index, &mut parts) {
                let (all, count) = shapes.entry(model).or_default();
                all.append(&mut parts);
                *count += contacts;
            }
        }
    }
    for (id, root) in &index.roots {
        let (Some(model), Some(foot)) = (text(root, "modelId"), Foot::of_root(root)) else { continue };
        let top = shaft_radius.get(id).copied().unwrap_or(foot.radius / 2.0);
        foot.shapes(top, &mut shapes.entry(model).or_default().0);
    }

    shapes
        .into_iter()
        .map(|(model, (shapes, contacts))| {
            let meshes: Vec<Mesh> = shapes.into_par_iter().filter_map(|s| s.mesh(sides)).collect();
            (model.to_string(), Supports { mesh: Mesh::merge(meshes), contacts })
        })
        .collect()
}

/// The foot of a support on the plate: a disc and a cone on it that narrows to the shaft.
struct Foot {
    centre: DVec3,
    radius: f64,
    disc: f64,
    cone: f64,
}

impl Foot {
    fn of_root(root: &Value) -> Option<Self> {
        Some(Self {
            centre: vector(root.get("transform")?, "pos")?,
            radius: number(root, "diameter")? / 2.0,
            disc: number(root, "diskHeight").unwrap_or(0.0).max(0.0),
            cone: number(root, "coneHeight").unwrap_or(0.0).max(0.0),
        })
    }

    /// Where the shaft starts.
    fn top(&self) -> DVec3 {
        self.centre + DVec3::Z * (self.disc + self.cone)
    }

    /// Its shapes, for a shaft of radius `shaft`.
    fn shapes(&self, shaft: f64, out: &mut Vec<Shape>) {
        let middle = self.centre + DVec3::Z * self.disc;
        out.push(Shape::Bar(self.centre, middle, self.radius, self.radius));
        if self.cone > 0.0 {
            out.push(Shape::Bar(middle, self.top(), self.radius, shaft));
            out.push(Shape::Ball(self.top(), shaft));
        }
    }
}

/// The part that touches the model.
struct Contact {
    /// Contact point, and the end of the small disc on it, where the cone starts.
    point: DVec3,
    start: DVec3,
    /// The wide end of the cone, where the shaft joins.
    socket: DVec3,
    /// How far the disc reaches into the model, as a vector.
    sunk: DVec3,
    has_disc: bool,
    contact_radius: f64,
    body_radius: f64,
}

impl Contact {
    /// Read `entity[key]`, a contact cone or the contact disc of a twig (which has no cone).
    fn of(entity: &Value, key: &str) -> Option<Self> {
        let contact = entity.get(key)?;
        let profile = contact.get("profile")?;
        let point = vector(contact, "pos")?;
        let axis = vector(contact, "normal").or_else(|| vector(contact, "coneAxis"))?;
        let surface = vector(contact, "surfaceNormal").unwrap_or(axis);
        let contact_diameter = number(profile, "contactDiameterMm").or_else(|| number(contact, "contactDiameterMm"))?;
        let has_disc = text(profile, "type") == Some("disk");
        let disc = match number(contact, "diskLengthOverride") {
            _ if !has_disc => 0.0,
            Some(length) => length,
            None => disc_length(surface, axis, contact_diameter, profile),
        };
        let start = point + surface * disc;
        Some(Self {
            point,
            start,
            socket: start + axis * number(profile, "lengthMm").unwrap_or(0.0),
            sunk: surface * number(profile, "penetrationMm").unwrap_or(0.0).max(0.0),
            has_disc,
            contact_radius: contact_diameter / 2.0,
            body_radius: number(profile, "bodyDiameterMm").unwrap_or(contact_diameter) / 2.0,
        })
    }

    fn shapes(&self, out: &mut Vec<Shape>) {
        if self.has_disc {
            out.push(Shape::Bar(self.point - self.sunk, self.start, self.contact_radius, self.contact_radius));
        }
        out.push(Shape::Ball(self.start, self.contact_radius));
        out.push(Shape::Bar(self.start, self.socket, self.contact_radius, self.body_radius));
    }
}

/// Length of a contact disc the file gives none for: at least the contact's radius, and longer the flatter the cone
/// lies on the surface, up to a maximum at 81 degrees from the surface normal.
fn disc_length(surface: DVec3, axis: DVec3, contact_diameter: f64, profile: &Value) -> f64 {
    let shortest = number(profile, "diskThicknessMm").unwrap_or(0.1).max(contact_diameter / 2.0);
    // DragonFruit reads its old default of 1.5 mm as 0.35 mm
    let longest = number(profile, "maxStandoffMm").filter(|m| *m != 1.5).unwrap_or(0.35).max(shortest);
    let from = number(profile, "standoffAngleThreshold").unwrap_or(std::f64::consts::FRAC_PI_4);
    let to = 81f64.to_radians();
    let angle = surface.angle_between(axis);
    if !angle.is_finite() || angle <= from || to <= from {
        return shortest;
    }
    shortest + (longest - shortest) * ((angle - from) / (to - from)).min(1.0)
}

/// Position of `segment[key]`, a joint.
fn joint(segment: &Value, key: &str) -> Option<DVec3> {
    vector(segment.get(key)?, "pos")
}

/// Add a bar from `a` to `b`, along the cubic curve of `curve` if it has one.
fn bar(a: DVec3, b: DVec3, radius: f64, curve: &Value, out: &mut Vec<Shape>) {
    let controls = (vector(curve, "controlPoint1"), vector(curve, "controlPoint2"));
    let (Some("bezier"), (Some(c1), Some(c2))) = (text(curve, "type"), controls) else {
        out.push(Shape::Bar(a, b, radius, radius));
        return;
    };
    let steps = number(curve, "resolution").map_or(16, |n| n.clamp(4.0, 64.0) as usize);
    let at = |i: usize| {
        let t = i as f64 / steps as f64;
        let s = 1.0 - t;
        a * (s * s * s) + c1 * (3.0 * s * s * t) + c2 * (3.0 * s * t * t) + b * (t * t * t)
    };
    for i in 0..steps {
        out.push(Shape::Bar(at(i), at(i + 1), radius, radius));
        if i > 0 {
            out.push(Shape::Ball(at(i), radius)); // rounds the bend
        }
    }
}

/// Add a shaft: its segments from `start` to `end`, each up to its top joint, and the joints between them.
fn shaft(entity: &Value, start: DVec3, end: DVec3, out: &mut Vec<Shape>) -> Option<()> {
    let mut from = start;
    for segment in list(entity, "segments") {
        let radius = number(segment, "diameter")? / 2.0;
        let top = joint(segment, "topJoint");
        let to = top.unwrap_or(end);
        bar(from, to, radius, segment, out);
        if top.is_some() {
            let width = segment.get("topJoint").and_then(|j| number(j, "diameter"));
            out.push(Shape::Ball(to, width.map_or(radius, |d| d / 2.0)));
        }
        from = to;
    }
    Some(())
}

// Each builder adds the shapes of one support and returns how often it touches a model, or None if its data is
// incomplete.

/// From its foot on the plate to the model.
fn trunk<'a>(entity: &'a Value, index: &Index<'a>, out: &mut Vec<Shape>) -> Option<usize> {
    let foot = Foot::of_root(index.roots.get(text(entity, "rootId")?)?)?;
    column(entity, foot.top(), out)
}

/// From a knot on another support to the model.
fn branch<'a>(entity: &'a Value, index: &Index<'a>, out: &mut Vec<Shape>) -> Option<usize> {
    column(entity, knot(entity, "parentKnotId", index)?.0, out)
}

/// A shaft from `start` to the entity's contact cone; without one it ends at its last joint.
fn column(entity: &Value, start: DVec3, out: &mut Vec<Shape>) -> Option<usize> {
    let contact = Contact::of(entity, "contactCone");
    let end = contact.as_ref().map(|c| c.socket);
    let last = list(entity, "segments").last().and_then(|s| joint(s, "topJoint"));
    shaft(entity, start, end.or(last)?, out)?;
    contact.iter().for_each(|c| c.shapes(out));
    Some(contact.is_some() as usize)
}

/// Only a contact cone, whose wide end sits on another support.
fn leaf<'a>(entity: &'a Value, _: &Index<'a>, out: &mut Vec<Shape>) -> Option<usize> {
    Contact::of(entity, "contactCone")?.shapes(out);
    Some(1)
}

/// The knot `entity[key]` names: its position and the radius of the shaft it sits on, if known.
fn knot<'a>(entity: &'a Value, key: &str, index: &Index<'a>) -> Option<(DVec3, Option<f64>)> {
    let knot = index.knots.get(text(entity, key)?)?;
    Some((vector(knot, "pos")?, number(knot, "diameter").map(|d| ((d - JOINT_EXTRA) / 2.0).max(0.0005))))
}

/// A bar between two supports, no thicker than they are.
fn brace<'a>(entity: &'a Value, index: &Index<'a>, out: &mut Vec<Shape>) -> Option<usize> {
    let (a, host_a) = knot(entity, "startKnotId", index)?;
    let (b, host_b) = knot(entity, "endKnotId", index)?;
    let own = entity.get("profile").and_then(|p| number(p, "diameter")).unwrap_or(1.0) / 2.0;
    let radius = (own.min(host_a.unwrap_or(own)) + own.min(host_b.unwrap_or(own))) / 2.0;
    bar(a, b, radius, entity.get("curve").unwrap_or(&Value::Null), out);
    Some(0)
}

/// From its foot on the plate to a knot on the support it holds.
fn kickstand<'a>(entity: &'a Value, index: &Index<'a>, out: &mut Vec<Shape>) -> Option<usize> {
    let foot = Foot::of_root(index.roots.get(text(entity, "rootId")?)?)?;
    shaft(entity, foot.top(), knot(entity, "hostKnotId", index)?.0, out)?;
    Some(0)
}

/// A thin bar between two points of the model, with a contact disc at each end.
fn twig<'a>(entity: &'a Value, _: &Index<'a>, out: &mut Vec<Shape>) -> Option<usize> {
    between(entity, "contactDiskA", "contactDiskB", out)
}

/// A bar between two points of the model, with a contact cone at each end.
fn stick<'a>(entity: &'a Value, _: &Index<'a>, out: &mut Vec<Shape>) -> Option<usize> {
    between(entity, "contactConeA", "contactConeB", out)
}

/// A shaft between two contacts. It runs between its own joints: which contact is at which end varies.
fn between(entity: &Value, a: &str, b: &str, out: &mut Vec<Shape>) -> Option<usize> {
    let (a, b) = (Contact::of(entity, a)?, Contact::of(entity, b)?);
    for segment in list(entity, "segments") {
        let radius = number(segment, "diameter")? / 2.0;
        let (from, to) = (joint(segment, "bottomJoint"), joint(segment, "topJoint"));
        bar(from.unwrap_or(a.socket), to.unwrap_or(b.socket), radius, segment, out);
        out.extend([from, to].into_iter().flatten().map(|p| Shape::Ball(p, radius)));
    }
    a.shapes(out);
    b.shapes(out);
    Some(2)
}

/// A short support close to the plate: a foot and a contact cone.
fn stump<'a>(entity: &'a Value, _: &Index<'a>, out: &mut Vec<Shape>) -> Option<usize> {
    let foot = Foot {
        centre: vector(entity, "rootPos")?,
        radius: number(entity, "rootBaseDiameter")? / 2.0,
        disc: STUMP_DISC,
        cone: number(entity, "rootHeight")?.max(0.0),
    };
    let contact = Contact::of(entity, "contactCone")?;
    foot.shapes(number(entity, "rootTopDiameter")? / 2.0, out);
    contact.shapes(out);
    Some(1)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn p(x: f64, y: f64, z: f64) -> Value {
        json!({"x": x, "y": y, "z": z})
    }

    /// A contact 0.4 wide at `pos`, with the support below it: a disc of 0.2 and a cone of 2 mm to 1 mm width.
    fn cone(pos: Value) -> Value {
        json!({"pos": pos, "normal": p(0., 0., -1.), "surfaceNormal": p(0., 0., -1.), "diskLengthOverride": 0.2,
               "profile": {"type": "disk", "contactDiameterMm": 0.4, "bodyDiameterMm": 1.0, "lengthMm": 2.0,
                           "penetrationMm": 0.1}})
    }

    fn root(id: &str, x: f64) -> Value {
        json!({"id": id, "modelId": "m", "transform": {"pos": p(x, 0., 0.)}, "diameter": 3.0, "diskHeight": 0.5,
               "coneHeight": 1.5})
    }

    /// The shapes of one entity.
    fn shapes(
        builder: fn(&Value, &Index, &mut Vec<Shape>) -> Option<usize>,
        entity: Value,
        state: Value,
    ) -> Vec<Shape> {
        let by_id = |key: &str| list(&state, key).iter().map(|v| (text(v, "id").unwrap(), v)).collect();
        // the entity must live as long as the index
        let index = Index { knots: by_id("knots"), roots: by_id("roots") };
        let mut out = Vec::new();
        builder(&entity, &index, &mut out).unwrap();
        out
    }

    fn v(x: f64, y: f64, z: f64) -> DVec3 {
        DVec3::new(x, y, z)
    }

    #[test]
    fn a_trunk_runs_from_the_top_of_its_foot_through_its_joint_to_the_contact() {
        let state = json!({
            "roots": [root("r", 0.0)],
            "trunks": [{"id": "t", "modelId": "m", "rootId": "r", "contactCone": cone(p(1., 0., 12.2)), "segments": [
                {"diameter": 1.0, "topJoint": {"pos": p(0., 0., 8.), "diameter": 1.1}},
                {"diameter": 1.0},
            ]}],
        });
        let built = build(&state, 12);
        let supports = &built["m"];
        assert_eq!(supports.contacts, 1);
        let (lo, hi) = supports.mesh.bounds().unwrap();
        assert!(lo[2].abs() < 1e-6 && (hi[2] - 12.3).abs() < 1e-5, "{lo:?} {hi:?}"); // sunk 0.1 into the model
        assert!((lo[0] + 1.5).abs() < 1e-5);

        // the last segment has no joint: it ends at the wide end of the cone, 2.2 below the contact
        let entity = state["trunks"][0].clone();
        let mut out = Vec::new();
        let index = Index { knots: HashMap::new(), roots: HashMap::from([("r", &state["roots"][0])]) };
        trunk(&entity, &index, &mut out).unwrap();
        assert_eq!(out[0], Shape::Bar(v(0., 0., 2.), v(0., 0., 8.), 0.5, 0.5));
        assert_eq!(out[1], Shape::Ball(v(0., 0., 8.), 0.55));
        assert_eq!(out[2], Shape::Bar(v(0., 0., 8.), v(1., 0., 10.), 0.5, 0.5));
    }

    #[test]
    fn braces_are_no_thicker_than_the_supports_they_join() {
        let knots = json!({"knots": [{"id": "a", "pos": p(0., 0., 5.), "diameter": 1.1},
                                     {"id": "b", "pos": p(4., 0., 9.), "diameter": 0.7}]});
        let entity = json!({"startKnotId": "a", "endKnotId": "b", "profile": {"diameter": 0.8}});
        let [Shape::Bar(a, b, r, _)] = shapes(brace, entity, knots)[..] else { panic!() };
        assert_eq!((a, b), (v(0., 0., 5.), v(4., 0., 9.)));
        assert!((r - 0.35).abs() < 1e-9, "{r}"); // the mean of 0.8 and 0.6, halved
    }

    #[test]
    fn curves_pass_through_their_ends_and_bend_towards_the_control_points() {
        let curve =
            json!({"type": "bezier", "controlPoint1": p(3., 0., 0.), "controlPoint2": p(3., 0., 8.), "resolution": 8});
        let mut out = Vec::new();
        bar(v(0., 0., 0.), v(0., 0., 8.), 0.5, &curve, &mut out);
        let bars: Vec<_> =
            out.iter().filter_map(|s| if let Shape::Bar(a, b, ..) = s { Some((*a, *b)) } else { None }).collect();
        assert_eq!(bars.len(), 8);
        assert_eq!((bars[0].0, bars[7].1), (v(0., 0., 0.), v(0., 0., 8.)));
        assert!((bars[3].1 - v(2.25, 0., 4.)).length() < 1e-9); // the middle of the curve
        assert!(bars.windows(2).all(|w| w[0].1 == w[1].0));
    }

    #[test]
    fn a_kickstand_ends_at_its_knot_and_its_foot_is_built_once() {
        let stand = json!({"root": root("r", 6.0), "hostKnot": {"id": "k", "pos": p(0., 0., 9.), "diameter": 1.1},
            "kickstand": {"modelId": "m", "rootId": "r", "hostKnotId": "k", "segments": [{"diameter": 1.0}]}});
        let alone = build(&json!({"kickstands": [stand.clone()]}), 8);
        let listed = build(&json!({"kickstands": [stand], "roots": [root("r", 6.0)]}), 8);
        assert_eq!(alone["m"].mesh.n_faces(), listed["m"].mesh.n_faces());
        let (lo, hi) = alone["m"].mesh.bounds().unwrap();
        assert!(lo[0] < 0.1 && (hi[0] - 7.5).abs() < 1e-5 && hi[2] > 8.9);
        assert_eq!(alone["m"].contacts, 0);
    }

    #[test]
    fn twigs_sticks_and_stumps_touch_the_model() {
        let disc = |z: f64, up: f64| {
            json!({"pos": p(0., 0., z), "coneAxis": p(0., 0., up), "surfaceNormal": p(0., 0., up),
                   "contactDiameterMm": 0.3, "diskLengthOverride": 0.2, "profile": {"type": "disk"}})
        };
        let segment =
            json!([{"diameter": 0.3, "bottomJoint": {"pos": p(0., 0., 3.8)}, "topJoint": {"pos": p(0., 0., 1.2)}}]);
        let state = json!({
            "twigs": [{"modelId": "twig", "segments": segment, "contactDiskA": disc(4., -1.), "contactDiskB": disc(1., 1.)}],
            "stumps": [{"modelId": "stump", "rootPos": p(0., 0., 0.), "rootBaseDiameter": 2.0, "rootTopDiameter": 1.0,
                        "rootHeight": 0.7, "contactCone": cone(p(0., 0., 3.))}],
        });
        let built = build(&state, 8);
        let range = |id: &str| built[id].mesh.bounds().map(|(lo, hi)| (lo[2], hi[2])).unwrap();
        assert_eq!((built["twig"].contacts, built["stump"].contacts), (2, 1));
        let (lo, hi) = range("twig");
        assert!((lo - 1.0).abs() < 1e-5 && (hi - 4.0).abs() < 1e-5, "{lo} {hi}");
        let (lo, hi) = range("stump");
        assert!(lo.abs() < 1e-5 && (hi - 3.1).abs() < 1e-5, "{lo} {hi}");
    }

    #[test]
    fn discs_without_a_length_grow_with_the_angle() {
        let profile = json!({"diskThicknessMm": 0.1, "maxStandoffMm": 1.5});
        let length = |degrees: f64| {
            let a = degrees.to_radians();
            disc_length(DVec3::Z, v(a.sin(), 0., a.cos()), 0.3, &profile)
        };
        assert!((length(0.0) - 0.15).abs() < 1e-9 && (length(45.0) - 0.15).abs() < 1e-6);
        assert!((length(63.0) - 0.25).abs() < 1e-6 && (length(89.0) - 0.35).abs() < 1e-9);
    }

    #[test]
    fn broken_supports_are_left_out() {
        let state = json!({
            "roots": [root("r", 0.0), {"id": "x", "modelId": "m"}],
            "trunks": [{"modelId": "m", "rootId": "nowhere", "segments": []}, 5, {"modelId": "m"}],
            "braces": [{"modelId": "m", "startKnotId": "a", "endKnotId": "b"}],
            "leaves": [{"modelId": "m", "contactCone": {"pos": p(0., 0., 1.)}}],
        });
        let built = build(&state, 8);
        let (_, hi) = built["m"].mesh.bounds().unwrap(); // only the foot
        assert!(hi[2] < 3.0 && built["m"].contacts == 0);
        assert!(build(&Value::Null, 8).is_empty());
    }
}
