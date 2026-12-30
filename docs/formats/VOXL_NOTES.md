# DragonFruit `.voxl` scenes

Sources: DragonFruit's own `docs/dev/voxl-format-spec.md` and source (0.2.3, commit `2c910f0`,
<https://github.com/Open-Resin-Alliance/DragonFruit>), checked against five scenes (not in the repository): one
model with 1819 braces (the counts below), a model and its copy, the same on two plates, and with curved supports.
Points marked **spec only** do not occur in them.

DragonFruit is AGPL-3.0 and MeshPeek is CC-BY-NC-SA-4.0: its code must not be copied or translated. The format facts
below are what our own loader, `crates/meshpeek-core/src/io/voxl/`, is written from.

Despite the name there are no voxels: a `.voxl` is a scene of STL meshes, JSON and support descriptions, neither
encrypted nor obfuscated. Units are mm, right-handed, Z up, as in MeshPeek.

## Container

Little-endian. A 16-byte header, a directory of 20-byte entries, then the chunks.

| Offset | Type | Header field |
|---|---|---|
| 0 | 4 bytes | `VOXL` |
| 4 | u32 | Oldest reader generation that can read the file: 2, or 3 if models share a mesh chunk |
| 8 | u32 | Number of chunks |
| 12 | u32 | 0 |

| Offset | Type | Directory entry field |
|---|---|---|
| 0 | 4 bytes | Chunk type |
| 4 | u16 | Index (the model's index for `MESH`) |
| 6 | u16 | Compression: 0 none, 1 zlib |
| 8 | u32 | Offset in the file |
| 12 | u32 | Stored size |
| 16 | u32 | Unpacked size |

A file starting with `{` is the old version 1 (JSON, pre-release builds only). DragonFruit refuses it as well, and so does MeshPeek.

| Chunk | Content | In the sample (unpacked) |
|---|---|---|
| `META` | JSON: dates, units, printer and resin profiles | 2 KB |
| `SCNE` | JSON: plates, selected models | 228 bytes |
| `MODL` | JSON: list of models | 1.8 KB |
| `MESH` | One mesh, as a binary STL | 68.8 MB |
| `SUPP` | JSON: all supports | 2.8 MB |
| `EXTD` | JSON: preview picture, plate grid | 855 KB |
| `HSRC`, `CAVT`, `PSRC` | Meshes from before hollowing and hole punching, for editing. Not needed: `MESH` has the result | absent |
| `ORIG` | Full-resolution original of a model that was reduced on import. In the source, missing from the spec | absent |

Unknown chunk types are to be ignored.

## Models

Each `MODL` entry has `name`, `visible`, `color`, `plateId`, `transform` and `mesh`. Its mesh is the `MESH` chunk whose
index is `mesh.chunkIndex`, or else the entry's own position in the list. `mesh.mode` other than `embedded-chunk` means
that there is no mesh in the file (**spec only**).
A copied model has `chunkIndex` and no chunk of its own; the file is then version 3.

Placement: `world = position + Rz · Ry · Rx · scale · (vertex − centre of the mesh's bounding box)`, angles in radians.
Unlike in Lychee, `position.z` is the height of that centre, not of the lowest point.

Checked on the sample: the stored SHA-256 matches the mesh, and the mesh is already centred. With this order the 999
support tips lie a median 0.13 mm from the nearest mesh vertex (99 % within 0.53 mm); with the opposite order the
median is beyond the 3 mm search limit.

`classification.model_triangle_count` can mark the end of an imported mesh as supports. DragonFruit itself no longer
trusts it on load, so neither should we.

## Supports

All positions are world coordinates, whatever the model's transform. Every entity has a `modelId`. In the sample all
references resolve.

| List | Sample | Shape |
|---|---|---|
| `roots` | 316 | Foot on the plate: disc (`diameter`, `diskHeight`), then a cone (`coneHeight`) narrowing to the shaft |
| `trunks` | 272 | Shaft from its root (`rootId`) through `segments` to a contact cone |
| `branches` | 349 | The same, starting at a knot (`parentKnotId`) |
| `leaves` | 378 | Only a contact cone, from a knot to the model |
| `braces` | 1819 | Bar between two knots (`startKnotId`, `endKnotId`), `profile.diameter` |
| `kickstands` | 44 | `{root, hostKnot, kickstand}`: shaft from a root to a knot |
| `twigs` | 8 | Thin model-to-model shaft with a contact disc at each end |
| `sticks` | 3 | Model-to-model shaft with a contact cone at each end |
| `stumps` | 0 | Short support near the plate: frustum foot and contact cone (**spec only**) |
| `knots` | 4409 | Attachment points (`pos`, `diameter`), not drawn themselves |

* **Segments** run from the previous joint to `topJoint.pos`. The first starts at the top of the root
  (`z + diskHeight + coneHeight`), at the parent knot, or at `bottomJoint` for twigs and sticks. A kickstand's last
  segment has no `topJoint` and ends at its host knot. Joints are spheres of their own `diameter`.
* **Contact cone**: a small disc from `pos` along `surfaceNormal`, `diskLengthOverride` long and `contactDiameterMm`
  wide, then a cone along `normal` for `lengthMm`, widening to `bodyDiameterMm`. In the sample the end calculated this
  way meets the shaft's last joint, or the leaf's knot, exactly.
* If `diskLengthOverride` is missing, the disc length depends on the angle between the two normals (**spec only**).
* The disc extends `penetrationMm` into the model.
* **Braces** are drawn no thicker than the shafts they join: a knot's `diameter` is its shaft's plus 0.1 mm.
* A kickstand's root and knot are listed in `roots` and `knots` too, so they must be drawn only once.
* A segment of type `bezier` is a cubic curve with `controlPoint1` and `controlPoint2` between its ends; `resolution` is
  the number of pieces it is drawn with. A brace has the same data in `curve` (**spec only**).
* In twigs and sticks, contact A can be at either end of the shaft: use the joints.

## Raft

**The file has no raft settings.** DragonFruit takes them from the program's settings when it draws or exports, so a
raft seen in DragonFruit cannot be reproduced from the file. The supports stand on their own feet.

## Plates

`META.printer.printer.buildVolumeMm` is the build volume (143.43 × 89.6 × 175 for the sample's Mars 3 Pro).
`SCNE.plates` lists the plates; without it there is one. Plate *n* lies at column × (width + 24), row × (depth + 24) mm
from the first. `EXTD.plateOrdering` gives the grid: `fixed` with a number of `columns`, or `dynamic` (as square as
possible; also when missing). Model and support positions already include this offset. `plateId` is only written for
models that are not on the first plate.

Whether the origin is the centre or the front left corner of the plate is a program setting that is *not* in the file.
The samples use the centre. MeshPeek does too, unless the models fit on the plate only the other way.

## Preview picture

`EXTD["ora.preview"].dataBase64` is a PNG, 1600 × 960 RGBA in the sample, showing model and supports on a transparent
background. It is at the end of the file, but the directory at the start says where. It shows only the active plate, as
it looked in the program (raft, selection, editing handles), and autosaved files have none.

MeshPeek does not use it: thumbnails are drawn from the geometry.

## Not shown

Rafts, the meshes from before hollowing, the `ORIG` originals (the reduced mesh is shown), the models' colours (the
preview does not use them either) and the resin settings.
