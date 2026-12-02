# Stitching cases

Loose faces for `Brep::stitch_into_solid`: those of an issue once made a solid that meshed and cut
wrongly, fixed in this repository, and a plain case that must keep working. `tests/stitch.rs`
stitches each, meshes the solid and cuts with it where the issue did.

Each case is `<name>.smb`, a body in SMLib's native binary format, as `Brep::write_to_file` writes
it with `ascii` false, built from the reproduction attached to the usd-brep issue named, if any.

- **neck-cutter-faces** (usd-brep issue #38): the three faces of a cutter, not yet stitched: a
  ruled wall between two copies of a closed outline wrapped round cylinders of radius 11.969 and
  13.969, and the two cylinders trimmed by them, merged into one body. The outline is fitted
  through 900 points, coarser than a neck where it comes within 0.12 mm of itself, so the faces
  meet within about 11 µm, not exactly, and the merge split their edges into 388.
  Dropping the end of a wall edge at the neck onto the wall found the far side of the neck, 0.1 mm
  away, instead of the point itself: the global point solve started from the nearest part of the
  wall's control net, which there belongs to the far side. The edge's uv curve then ran along the
  far side, its tolerance grew to 0.54 mm, and once `unify_normals` turned the wall the stitched
  solid meshed with 1160 open edges, and a ring cut by it lost 225.7 mm³ instead of the 108.4
  the cutter takes out of it.
- **neck-ring-band** (usd-brep issue #38): the ring band that cutter is subtracted from, a profile
  revolved about z.
- **cube-faces**: the six faces of a cube of side 10, each made by `create_planar_faces` from
  four lines and merged into one sheet body (SMLib's `SmApiMergeBreps` with `SM_BO_MERGE`) that
  shares their edges but is no solid: plain stitching, where the faces meet exactly.
