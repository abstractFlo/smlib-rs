# Tessellation cases

Faces SMLib once meshed folded or inside out. `tests/tessellation.rs` meshes each at the settings
that showed it and compares the face's triangles with the face: their area, and that none is
wound against the surface normal.

Each case is `<name>.smb` (a body in SMLib's native binary format, as `Brep::write_to_file` writes
it with `ascii` false), converted from the reproduction attached to the usd-brep issue named.
They are open bodies: a few faces cut out of an imported part.

- **flat-cone-ring-notch** (usd-brep issue #52): face 0 is a cone with a semi-angle of 89.68
  degrees, a nearly flat ring 1 mm wide and 298 mm round, cut by a notch. One unit of v is 1 mm
  and one of u the whole circle, so a straight uv segment along u is an arc in 3D; the ear
  clipping checked an interior edge only against the surface cache tree, which a flat surface
  never subdivides, and fanned long triangles across the inner circle (8310 mm² of triangles for
  292 at chord 0.1).
- **half-ring-boundary-slivers** (usd-brep issues #56 and #53): faces 2 and 3 are half rings of
  revolution 1.1 mm wide, r = 20. At chord 0.1 the ear clipping cut triangles off three
  neighbouring points of a rim, nearly straight in uv but facing into the body in space (14
  reversed on face 3), and ears along the band, slivers in space that their uv angle hid.

`tests/mesher.rs` and `tests/closest.rs` take the next ones, for the crate's own mesher and for the
closest point of a surface. Each is one face of a hollow, twisted vase with waves around it, and the
same face once more from behind (its u and v exchanged): a closed body without a volume. The faces
run out to a tip where the wall inside is thicker than a wave is round.

- **wave-tip-cusp**: an edge comes to a stop and turns round (a cusp); halving it for its angle
  never ended, and its samples fell together.
- **wave-tip-edge-of-no-length**: the tip's edge is 1e-14 mm long.
- **wave-tip-at-a-pole**: a side of the face is a point. Triangles between two lines from one point
  to that pole stood off the mesh as flaps, and the flat tip took thousands of points.
- **wave-tip-hook**, **wave-tip-hook-slanted**: the edge turns back within less than the chord, and
  its samples' parameters were looked for on the wrong side of the hook.
- **wave-side-closest-point**: the surface's closest point to a point on its side has a v of
  -3e-33, outside its domain, where evaluating the surface refuses it.
