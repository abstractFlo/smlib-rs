# Changelog

What changed in smlib-rs, for people who use it. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/) (before 1.0, a minor version may break the API).
`smlib` and `smlib-sys` always share one version. Each release says which usd-brep release of
NVIDIA's its SMLib is based on.

## [Unreleased]

## [0.2.0] - 2027-01-02

Based on NVIDIA usd-brep 2.0.0. One change breaks the API: `thread::end` gives a `Result`.

### Added

- `Brep::tessellate_near` and `Nearness`: a mesh that is as close to the body as the quality's chord
  only near given places (boxes). The chord of each stretch of an edge and of each triangle follows
  from the gap between its box and the nearest place: `share * (gap - margin)`, no less than the
  quality's chord and no more than `widest`. So a tall wall with a place at its foot is fine at the
  foot and coarse above it; `Brep::tessellate_by_face` gives such a wall one chord. The mesh is
  closed all the same. A body that the crate's own mesher does not cover is meshed as
  `Brep::tessellate` does it, at the quality's chord all over. Measured on one machine at a chord of
  0.005 mm and 20°, `share` 0.25, `widest` 20 chords: a hollowed, twisted vase of 77 faces with
  places at the floor inside, 106482 → 16184 triangles and 148 → 43 ms (medians of 7) against
  `tessellate_by_face` with the same law face by face. Its triangles are thinner than an even
  mesh's.

- `Brep::tessellate_with` and `MeshMemory`: the crate's own mesher remembers, from one body to the
  next, what did not change. Keep one `MeshMemory::with_limit(bytes)` and mesh every body with it:
  after a change somewhere, only the faces that changed are triangulated again, and the edges and
  surfaces beside them worked out anew. The mesh is the same to the last bit as `Brep::tessellate`
  gives, whatever was meshed before; a face is taken only where all that its triangles follow from
  is equal to the bit, in place and for the same quality, and `Mesh::remembered_faces` tells how
  many were. The memory holds about no more than its limit, letting go of what was not used for
  longest, and can be sent to another thread. Measured on one machine (medians of 7): a hollowed,
  twisted vase of 77 faces (74 of them free-form) with a cut through two sides (93 faces), meshed
  after the vase with one of the cuts: at 0.05 mm and 15° 37.7 → 11.9 ms (74 faces remembered), at
  0.01 mm and 6° 161 → 32 ms. A first body, which the memory has nothing of yet, costs 4 to 6 % more
  than without one. After those two meshes the memory holds 3 MB at 0.05 mm and 11 MB at 0.01 mm.
  Not remembered, and worked out each time: the samples along straight lines, surfaces that are
  neither exact shapes nor B-splines, and a whole sphere.
- `Brep::tessellate` meshes bodies with a mesher of the crate's own, to the same chord and angles
  as SMLib's tessellator: the mesh stays closed and wound outward. Each edge is sampled once for
  both of its faces; each face is triangulated in its own parameters (a sphere seen
  stereographically from a point off the face, a free-form face in parameters scaled to its
  lengths) and refined where it strays from the exact surface or turns past the angle. Planes,
  cones, cylinders, spheres and tori are meshed this way, and so are free-form faces (B-splines,
  surfaces of revolution and of extrusion). A free-form face starts from a grid of points as close
  as the surface bends there and wider where it runs flat, and its edges are sampled as finely as
  the faces' normals turn along them; a triangle that lies turned over across a tight bend is split
  until it lies right. A wall over a curve that bends unevenly keeps to the chord all along it, also
  where the curve strays furthest off the middle of a stretch. An edge that comes to a stop and turns
  round (a cusp), and a face that runs out to a tip, are meshed up to a thousandth of the chord. A whole sphere is meshed in two
  halves, split along the great circle through its seam, each seen from the middle of the other. A ball with holes
  in its surface (a post joined to it, a drill from the side, a cavity open through a narrower bore) is meshed too:
  a ball of radius 25 with a post of radius 8 on its side, at 0.01 mm and 15°, in 14 ms instead of SMLib's 251 ms
  (median of 7). A free-form face with a side that shrinks to a point (a profile turned about an
  axis it touches, at either end or both) meets it in a pole. A body goes to SMLib, with the same result as before,
  when it holds a free-form face whose mesh folds over in triangles too small to split, or a face
  with a hole outside its outer loop (as a face moved by `replace_faces` can leave it), whose mesh
  by SMLib shows that, and when the mesh is asked for with `max_edge` or `max_aspect` (textures).
  Measured on one machine (SMLib → own), for a mesh export (chord 0.015 % of the diagonal, 3°,
  median of 3 runs): an enclosure of 83 faces 1682 → 107 ms, a torus 243 → 13 ms, a box rounded
  on every edge 196 → 5.4 ms, a profile turned from a spline 261 → 28 ms, a whole sphere 98 →
  9.0 ms, a spindle (a spline turned from the axis back to it) 242 → 24 ms; for the view (0.08 %,
  15°, median of 5): the enclosure 229 → 8.3 ms, the turned profile 38 → 5.2 ms, the sphere 21 →
  1.4 ms, the spindle 32 → 4.6 ms. A vase of 121 free-form faces with narrow twisted flutes
  (chord 0.036 mm, 3°, median of 3): 20.4 s and 1.79 million triangles → 3.4 s and 1.46 million
  triangles, closed and within the chord. A body that goes to SMLib costs no more than before.
  `Brep::tessellate_by_mesher` and `Brep::tessellate_by_kernel` choose one of the two.
- `Brep::tessellate_by_face` meshes each face to a chord of its own, for a closed mesh that is fine only
  where that matters. Where chords that coarse would make the borders of a face cross, as on a ring with a
  thin wall, the body is meshed evenly, as `Brep::tessellate` does it.
- The crate's own mesher works out once what a body has at several places, such as the walls and
  rims of a pattern of holes: the samples along equal edges, the measures of equal free-form
  surfaces and the triangles of equal faces, on planes, cones, cylinders, spheres and tori also
  where they are turned. Equal means that every number they follow from is the same within 1e-9;
  each face keeps the points of its own edges, so the mesh is as closed as before.
  `Mesh::repeated_faces` tells how many faces took over the triangles of another one.
- `Surface::nurbs` tells a b-spline surface's control points, knots and degrees.
- `Face::volume_above` tells the volume between a face of a solid and a level plane: the share of the
  solid's volume that this face stands for, for a check of a few faces without the whole body.
- `Surface::analytic` tells the exact plane, cone or cylinder, sphere or torus behind a surface
  (`Analytic`, placed by a `Frame`), also where SMLib keeps it as a general surface of revolution
  (rounds) or of extrusion (the sides of a swept sketch).
- `Brep::fillet_two_distances` rounds edges with each edge's two faces set back by distances of
  their own (`SmApiFilletEdgesTwoDistances`), on any edge between two faces: the round meets each
  face at exactly its distance from the edge, also where the angle between the faces changes along
  the edge, such as where two tubes meet at a slant. Its section is a blend curve tangent to both
  faces (G1, G2 or G3). Where a box's end faces cut the round of a straight edge, G2 takes equal
  distances only. In SMLib, a fillet law with a second law (`SmFilletLaw::SetSecondLaw`) gives the
  two setbacks to the new fillet solver `SmTwoSetbackFS`.
- `Brep::fillet_edges_setback` (`SmApiFilletEdgesSetback`, new in SM_API): rounds as
  `fillet_edges` does, every corner where three or more of the rounds meet set back: its patch
  starts the setback along each edge from the vertex, a larger and smoother corner. It must reach
  past where the rounds' rails would cross (more than the radius at a right angle) and leave some
  of each edge between the setbacks of its two ends; else it fails and the body is unchanged.
- `SMLIB_SYS_STORE` names a folder in which `smlib-sys` keeps the finished library, so that SMLib is
  compiled once for all profiles and checkouts and then only linked. The library is named by a hash
  of the sources, the C interface, the build script, the compiler, its version and flags, so a change
  in any of them compiles anew. Without the variable the crate builds as before.

### Changed

- SMLib builds more than ten times faster for Windows: with clang-cl on one machine a file takes 1.1 s
  on average (all 235), where it took 20 s before (35 of them measured). The headers marked every
  class as exported from a DLL and wrote their templates out in full, so each file compiled all of
  them again. `smlib.lib` shrinks from 1.58 GB to 50 MB and a small program from 17.6 to 9.3 MB, as it
  no longer exports SMLib's functions. The 47 operations of `tools/threads` give the same results to
  the last bit, as fast as before. C++ of your own that is compiled with `DEP_SMLIB_DEFINES` gets
  `SMLIB_STATIC` in place of `SM_API_EXPORTS`.
- `thread::end` gives a `Result`: it refuses, and leaves the thread's context as it is, while a body
  or curve that the thread built, used or changed still lives in any thread. Ending the context
  under them crashed the process at their next use.
- `smlib-sys`: a list function of the C interface answers `CS_LIST_FAILED` when it fails; the `smlib`
  crate then panics with the reason. The exception SMLib throws when memory runs out used to run
  out of the C interface into Rust, which is undefined.
- A union of closed solids whose boxes lie apart (the copies of a pattern, a part beside another)
  is no boolean any more: one body takes copies of the others' faces, with the same result. Both
  `boolean_union` and `merge_breps` with `BooleanOp::Union` take this way. Measured in cadler
  (median of 3 cold runs, before → after): a plate with 600 holes, its pattern of pins 3962 →
  373 ms and the whole model 6530 → 2915 ms; a heatsink's 196 pins 593 → 126 ms; a housing's
  patterns 77 → 31 ms.
- Rounds, chamfers and booleans take less time, with the same results: a point is found outside a
  face's loop at once where it lies beyond the box of every trim curve of the loop and away from
  each of its edges, and a ray fired to tell inside from outside works out the body's box only
  where two hits come close enough to need it. Measured in cadler (median of 3 cold runs): a knob
  with 48 rounded edges 6611 → 6247 ms (its rounds 5861 → 5515), a heatsink's rounds 900 →
  624 ms, an organizer's chamfers 616 → 530 ms, the 600 holes' pattern 4448 → 3743 ms.
- Booleans take less time where many outlines stand on a face with many edges, as letters on a sign do,
  with the same results: the boxes of the face's edges are grown once, not for each curve that is held
  against them. Measured on one machine (median of 5 alternating runs, before → after): 30 combs of 50
  edges put on a plate with as many cut into it 7211 → 6338 ms.
- Rounds take less time where faces have many trim curves, with the same results: whether a curve
  is straight is worked out once per curve and kept until the curve changes. Measured in cadler
  (median of 3 cold runs): a knob's 48 rounds 5576 → 4953 ms.
- Rounds, chamfers and booleans take less time, with the same results. Whether a side of a
  surface shrinks to a point is settled from its samples alone where they already show it does
  not. A face deleted by a boolean looks for its vertices among the nearby faces first, not
  across the whole body each time. A loop split on a cylinder, as on a plane, sorts the other
  loops of the face by its box first. Measured on one machine with `examples/rounds_bench.rs`
  (median of 5 alternating runs, before → after): a knob with 48 rounded grooves 3397 → 2532 ms
  (its rounds 2976 → 2203 ms, its grooves cut 183 → 113 ms), a plate with 600 holes 3047 →
  2115 ms (the cut 2492 → 1658 ms), a heatsink 1269 → 1174 ms, a tray with 15 pockets 619 →
  581 ms.
- `Brep::shell` takes less time where planar faces meet, with the same results: a plane extended to
  find where it meets its neighbours stays a plane, so two of them meet in a line worked out at
  once instead of a curve traced step by step. Measured on one machine (median of 21 runs, before →
  after): a box 80 × 50 × 30 hollowed to a 2 mm wall 5.2 → 1.6 ms, the box with its upright edges
  rounded 54 → 38–46 ms, a plate with a boss 21 → 17 ms, a cylinder 19.4 → 17.6 ms; a box rounded
  on every edge stays at about 96 ms. In cadler the hollowed box's run 6.5 → 3.0 ms.
- `Brep::shell` takes less time on rounded and curved bodies, with the same results: a face whose
  surface keeps its parameters where it is extended keeps its trim curves instead of having them
  worked out again, and is left on its surface where they lie on it; the faces moved by the offset
  take the trim curves they were made from. Measured on one machine (median of 4 alternating rounds
  of 21 runs, before → after), hollowed to a 2 mm wall: a box 80 × 50 × 30 rounded on every edge
  84.8 → 69.6 ms, the box with its upright edges rounded 35.3 → 29.7 ms, a cylinder 15.4 →
  12.8 ms, a cone 21.9 → 20.0 ms, a plate with a boss 15.8 → 14.2 ms.
- Booleans, rounds and `Brep::shell` take less time, with the same faces and edges: a face a
  boolean copies into its result takes the trim curves it has, on a seam too, instead of having
  them worked out again when they are first needed. Volumes move by about 1e-10 of themselves at
  most. Measured on one machine (median of alternating runs, before → after): hollowed to a 2 mm
  wall, a cylinder 12.8 → 11.2 ms, a cone 19.9 → 17.1 ms, a plate with a boss 14.2 → 11.9 ms, a box
  rounded on every edge 70.9 → 67.2 ms, the box with its upright edges rounded 29.8 → 28.3 ms; with
  `examples/rounds_bench.rs`, a knob with 48 rounded grooves 3068 → 2959 ms, a heatsink 1158 →
  1106 ms (its union 161 → 134 ms), a plate with 600 holes 2706 → 2606 ms.
- `Brep::shell` and other booleans that merge faces one by one take less time, with the same
  faces, edges and volumes: an edge whose curve is the curve of an edge of the face it is checked
  against meets that face along the edge's trim curve, which is taken as it is instead of tracing
  the curve over the face. Measured on one machine (median of 4 alternating rounds of 21 runs,
  before → after), hollowed to a 2 mm wall: a cylinder 10.2 → 9.3 ms, a cone 15.8 → 13.5 ms, a
  plate with a boss 10.8 → 9.8 ms, a box with its upright edges rounded 26.4 → 25.4 ms.
- SMLib and SM_API are those of NVIDIA usd-brep 2.0.0 (was 1.0.2). Their changes come from 1.1.0;
  2.0.0 itself changes only the USD format, which is not part of these crates. With it:
  - `Brep::volume` takes less time on curved bodies, and works on a whole sphere at an accuracy of
    1e-8 and finer, where it failed with an error. Measured on one machine (median of 11 runs,
    before → after): at 1e-9 a torus 2336 → 248 ms, a cylinder 10.0 → 3.8 ms, a box rounded on
    every edge 270 → 168 ms, a plate with 45 holes 239 → 155 ms; at 1e-7 a sphere 183 → 39 ms.
    NVIDIA's version keeps each face's share of the volume to the accuracy and not their sum, which
    put thin-walled bodies off (a hollow sphere of radius 50 with a 1 mm wall by 3.4e-6 at 1e-7);
    here it integrates a second time, finer, where the shares cancel, so the volume of such a body
    takes longer than before: at 1e-7 that sphere 293 → 329 ms and is 1.2e-7 off (6.8e-8 before), a
    tube with a 0.1 mm wall 11 → 16 ms and 1.1e-8 off (3.4e-7 before), a hollow ribbed vase 2.2 →
    3.1 s, at 1e-9 10.8 → 15.0 s.
  - Tight boxes (`bounding_box(true)`) reach a turned sphere's full extent in every position: about
    one in four hundred came out short, by up to 0.5 mm on a radius of 10. The fix made here in
    0.1.11 gives way to NVIDIA's.
  - Rounds along a chain of straight edges in one line fail with an error where they crashed, a
    round's corner beside an edge whose curve is not a B-spline gets its face, and
    `relationship_to` sees that bodies of several pieces, or one filling the other's cavity, meet.

  Results can change: volumes move by about the accuracy asked for; a partial cone or torus with an edge
  shorter than 1e-5, a torus with a radius that is not positive and finite, and
  `sweep_along_planar_path` along a path in separate pieces are refused with an error;
  `relationship_to` calls two coincident bodies intersecting, not touching.

### Fixed

- The crate's own mesher handed out triangles that face the wrong way beside a side of a free-form
  face that shrinks to a point, as SMLib's corner patches of a fillet have. Three points there lie
  almost on one line across the round, and the triangle between them stands on the surface: up to a
  fifth of the chord high on Linux, its normal against the surface's. Such a triangle and the one at
  its longest side are now joined the other way; in a face with such a point, what that leaves tall
  is split once, where the face gets better by it. Measured on a ball with a rounded box joined into
  it at 129 meshes from 0.003 to 0.1 mm: the highest such triangle 0.21 → 0.0095 chords (on macOS
  0.29 → 0.001), those higher than a thousandth of the chord 2429 → 169, with 22 triangles more among
  3 million.
- `sweep_along_planar_path` makes exact walls along the arcs of its path: planes, cylinders, cones and
  turned surfaces of a few control points, as `rotational_sweep` does, in place of approximations of up
  to hundreds of points along each bend. What follows on such a body is much faster, and a shell of a
  rounded profile led round a bend, which was refused, is now made. Where the approximation left one
  flat wall in several faces, it is now one. Not where the profile reaches the bend's axis, or where
  the path turns a sharp corner right at the start or end of the arc.
- The crate's own mesher gave a normal that points anywhere at the pole of a free-form face whose
  side shrinks to a point only nearly, as SMLib's corner patches of a fillet do (a box joined into a
  ball, the edges between them rounded). At some chords the mesh then looked folded over there, and
  the whole body went to SMLib's tessellator; at others the mesh had normals a quarter turn off at
  the pole. Such a body is now meshed by the crate's mesher: that one at 0.05 mm and 10° in 8 ms in
  place of 50 ms. Other meshes keep their points and triangles; normals at a pole may differ by a
  rounding.
- On Windows, a program whose first calls into SMLib come from several threads at once no longer
  crashes with an access violation.
- `boolean_difference` and the other booleans keep the wall of a whole circle whole where it becomes one face with the wall
  of an arc on the same circle. The arc's surface could be taken for both though it left a gap, or be widened over a
  narrow one until it lay over itself. A cut made with the body afterwards then gave an empty one without an error, on
  some runs and not on others.
- A body put together from parts that share a small round corner can be cut with again. Where their round walls became one
  face, rounding let its range stick out of its surface by some 1e-12, and such a face took no new edge: a cut with that body
  took all away, without an error.
- Two bodies turned about one axis can be cut with each other where both are whole turns that begin some 1e-12 degrees
  apart. What they share of a turn was taken for the tiny piece between the two beginnings, so that a cut left the body as
  it was or took all of it, without an error.
- `Brep::shell` and other operations no longer end with `SM_ERR_NULL_POINTER` where two surfaces are to meet from a point
  that lies on a curve found before. Whether they did could hang on the last digit of a coordinate, so that a body was
  hollowed on one system and refused on another.
- `Brep::remove_fillet_faces` and `Brep::delete_faces` take faces off a body whose faces have tags; they failed on every
  one, as a tag had no context and SMLib's own check then called the body unsound.
- `Brep::shell` hollows a body whose edge ends on the seam of a round wall, such as a notch with a rounded rim: for some
  wall thicknesses that part of the body stayed solid, though the call succeeded.
- A boolean, and with it `Brep::shell`, no longer deletes one of several overlapping edges twice, which could crash the
  process.
- Safe calls no longer read freed or foreign memory. `chamfer_two_distances`, `fillet_edges_per_edge`
  and `create_canonical_curve` answer lists of different lengths with an error; every operation of
  a `Brep` that takes a `FaceHandle` or `EdgeHandle` refuses one that is not (or no longer) the
  body's. Before, too short a list crashed the process, as did `replace_faces` and `squeeze_face`
  with a face of a body that was gone, and `replace_faces` with another body's face answered
  success and changed nothing.
- `Brep::replace_faces` frees the surfaces it made when it fails before SMLib takes them.
- Chamfers that meet at an inner corner of the face they share (the rim of a rectangular pocket, the
  top of an L-shaped block) end on a flat triangle there. 0.1.19 filled the corner with a slightly
  curved face; commits after it made a patch that bulged far out of the body, which still counted as
  a solid.
- The round rim of a hole that opens to a side of a body is chamfered and rounded wherever the opening
  lies, as a whole and in pieces. Whether it worked or failed with an error went by rounding noise: at
  the cylinder's seam SMLib asked whether the smooth edge there is convex, and a strip that ran on
  round the cylinder past its own other end had two places for each of its ends. As before, where the
  rim meets the side at less than 10 degrees (the hole only scratches it), the strip ends square at
  the side instead of running on over it, so it takes off too little.
- Chamfers and rounds that do not fit a corner end with an error in four cases where they crashed the
  process: a corner's edge, a rail or a rail's neighbouring face SMLib had not been able to work out,
  and a corner given up halfway. Found with random chamfers; 6000 of them no longer crash.
- A chamfer or a round no longer merges two faces on one surface (the sides beside a point in the
  middle of an outline's straight line) that it has nothing to do with: it once did so anywhere in
  the body, and one of the two faces was lost with its tag.
- Two faces made into one, as a union makes of faces in one plane, keep the smaller of their two
  tags. Which of them SMLib kept went by where they lay in memory, so the same union could end
  with either.
- A cut whose end touches a round wall in one point (a slot along a block that ends exactly where its
  round side meets the wall of a round recess) comes out right. It used to leave a wrong body without
  an error, to fail, or, touching at both ends, to crash the process: SMLib traced the closed curve of
  the opening from the touching point, missed that it was back there, and went round and round. Of
  1981 random cuts that touch exactly, 872 came out right before and all do now. Where the tool pokes
  past the touching point by a hair, some still fail or come out wrong, as before: at 1e-9 one in
  seven, at 1e-8 and 1e-6 one to three in a hundred.
- `Brep::volume` and `mass_properties` keep to the accuracy asked for on round faces, and mostly take
  less time. The integration stepped across the kinks that the B-spline of a circle has at its
  quarters, where it cannot see its error; it now goes from kink to kink. A torus was 1.8e-6 off at
  1e-6 and is 2.2e-8 off, a hollow sphere of radius 50 with a 1 mm wall 1.0e-7 at 1e-7 and 1.4e-10.
  Measured on one machine (fastest of 4 runs, before → after): that torus at 1e-6 42 → 15 ms, the
  hollow sphere at 1e-7 263 → 143 ms, a bent tube at 1e-9 1789 → 1313 ms. The hollow sphere at 1e-9
  takes longer, 300 → 586 ms: the second, finer integration that such a body needs used to fail
  there without a word, and the volume stayed 9.4e-9 off (2.9e-12 now).
- `Surface::closest_point` gives parameters inside the surface's domain. For a point on a side of the
  surface they could lie outside by a rounding error (-3e-33 where the side is at 0), and
  `Surface::normal`, `Face::normal_at_uv` and `Face::outward_normal_at_uv` refused them with
  `SM_ERR_INVALID_INPUT`.
- A round whose end lies beside the rim of a hole in a face (the corner between a bar and a post
  under a plate) closes at small radii too. Up to 0.1 mm in one such corner it left the body open
  there without an error: close to a tangent SMLib asks whether a point lies within the rim, and
  took "outside the rim of the hole" for "outside the face". Booleans still do, as that answer
  holds where two surfaces all but coincide.
- Rounds, chamfers and hollowing end with an error where they crashed the process: a chamfer that
  ends where a post touches the side or a hole opens to it, a round along edges that run on
  smoothly into one another beside a post (the joined curve had no owner), a round that rolls over
  a seam and off an end on the same stretch, and three places where hollowing a plate with a post
  half over its side went on using an edge that had been squeezed out, deleted or joined with
  another.
- A round or a chamfer that leaves a solid open, and a hollowing that loses all its material, are
  errors. They used to be reported as done, with an open body or one of volume 0. The body that was
  to be rounded is changed then, as it was before: round a copy to keep it.
- `Face::set_tag` keeps all 64 bits of the tag on Windows and in WebAssembly; the upper 32 were lost
  there without an error.

- A round's corner patch with five or more sides (a set-back corner, for one) is tangent to the
  rounds along its whole border; it used to kink by up to about 5° between the ends of a round's
  cross-section.

- Where three rounds meet at an oblique corner, the corner's face now runs on into them without a
  kink. A G1 corner made a sphere that met the corner's edges but missed one round's tangent by
  up to 3.4°; such a sphere (or surface of revolution) is now checked against the rounds' normals
  and the corner gets a patch instead. The patch of G2 and G3 corners kinked by up to 14° (G2) and
  19° (G3) towards its point side, because its cross tangents were approximated to a distance
  where they shrink to nothing; they are now approximated until they leave the rounds' tangent
  planes by less than 0.1°. A box keeps its spherical corners. Measured on one machine, an
  oblique prism rounded at r 2 on its 8 upper edges: G1 3.43° → 0.006° (10 → 19 ms), G2 14.4° → 0.10°
  (15 → 21 ms), G3 19.5° → 0.10° (32 → 79 ms); a box 40 × 30 × 20 rounded at r 3 on every edge
  G1 12.2 → 14 ms, G2 17.3 → 19.5 ms, G3 21.5 → 24 ms.
- `Brep::tessellate` meshes a face with a great many points around it, such as a plate with thousands
  of round holes: only what is added inside a face counts against the most it may take. Such a face went
  to SMLib's tessellator, which took more than 6 GB for 3,600 holes. A face that this crate's mesher
  leaves to SMLib and that needs more than 300,000 points is an error now, as SMLib takes 13 KB of
  memory and more for each.

## [0.1.19] - 2026-12-07

Based on NVIDIA usd-brep 1.0.2.

### Changed

- Booleans, sweeps and rounds take less time on bodies with many faces, such as raised or sunk
  text, with the same results. A boolean skips pairs of faces that cannot meet (their boxes lie
  apart, or one lies inside the other's cylinder), checks a curve on two coincident faces only
  against the edges near it, and places an imprinted edge without classifying it again. Stitching
  splits no edge at its own end, keeps the gap it measured when it picks what to keep, and finds
  the side of a one-sided edge without building curves it drops again. After a round or chamfer
  has oriented the faces, the stitch that follows orients them again only when it changed
  something. Measured in cadler (exact run of a slider tick, median of 3): a coaster with text
  266 → 148 ms, a keychain tag 228 → 145 ms, a name sign 425 → 177 ms.

## [0.1.18] - 2026-12-06

Based on NVIDIA usd-brep 1.0.2.

### Added

- `Brep::remove_fillet_faces` (`SmApiRemoveFilletFaces`): rounds taken off, the faces around them
  extended over them; a round that cannot go alone goes with its group, and the indices of every
  face that went come back. A face that is no round fails.
- `Brep::delete_faces` (`SmApiDeleteFaces`, new in SM_API): any faces taken off, the faces around
  them extended over them and trimmed where they meet: a chamfer, a round, a step or a boss's
  sides. Faces that touch go as one; the body changes only when the result is sound.

## [0.1.17] - 2026-12-06

Based on NVIDIA usd-brep 1.0.2.

### Added

- `Brep::replace_faces` (`SmBrep::LocalOperation`): faces moved in place, out of the body by a
  distance (negative: into it) and then by a vector, their neighbours extended or trimmed to meet
  them: a face pushed or pulled, a hole made wider or moved, a round body made thicker. Where the
  neighbours would have to change shape to follow, it answers success with a body that is not
  sound, so the result is to be checked.

## [0.1.16] - 2026-12-04

Based on NVIDIA usd-brep 1.0.2.

### Fixed

- `Edge::closest_point` (`SmApiEdgeClosestPoint`) answers for a point from which every point of
  the edge is equally far, such as a point on the axis of an arc that a b-spline carries (the
  rims of a body skinned round an axis); it failed with `SM_ERR` there. SMLib's solver finds no
  minimum where the distance does not change; the edge's nearest evenly spaced sample is now
  given when all of them lie within the edge's tolerance of the same distance.

## [0.1.15] - 2026-12-04

Based on NVIDIA usd-brep 1.0.2.

### Changed

- Rounding many edges that end inside one face is about ten times faster: 96 groove edges on a
  cylinder take 0.9 s instead of 10 s, with the same body. Each place where a round ends splits
  the face, and every split used to re-sort every round's points on that face against all of its
  trim curves; points outside the new piece's box now stay where they are without that check.

## [0.1.14] - 2026-12-03

Based on NVIDIA usd-brep 1.0.2.

### Fixed

- A chamfer with two distances (`chamfer_two_distances`) along a closed rim of lines and arcs
  with a concave arc in it, such as the top of an L-shaped block with rounded vertical edges,
  works again; since 0.1.11 it failed with `SM_ERR`. At a vertex between two tangent edges the
  fillets' radii were compared by their order, not by the face each one belongs to, and at the
  concave arc that order is the other way round: equal chamfers looked like a step between two
  radii and got a cap that could not be built.

## [0.1.13] - 2026-12-03

Based on NVIDIA usd-brep 1.0.2.

### Fixed

- Meshes of twisted B-spline faces are closed again: the twist test of 0.1.11 also split single
  patches where a face's other tests passed, which its neighbours did not split alike, and left
  open edges between them (a twisted ribbed vase: 12384). Faces with a chord height are refined
  for their twist across the whole face only, as they already were; the single-patch split is
  kept for a surface angle tolerance without chord height, which it alone covers (usd-brep issue
  #20's two-section loft).
- Meshing no longer fails with `SM_ERR` where the twist test cannot evaluate the surface at a
  patch's corner (threads, a fillet with two distances along a box's top edges): such a patch is
  no longer refined for its twist instead of failing the whole mesh.

## [0.1.12] - 2026-12-03

Based on NVIDIA usd-brep 1.0.2.

### Changed

- `Brep::volume` integrates every mass property again, as up to 0.1.10, and keeps to the accuracy
  asked for. Integrating the volume alone kept each face's share to that accuracy but not their
  sum where the shares cancel: a ribbed vase of 1926 B-spline faces came out 0.37 % off at 1e-3
  (now 0.02 %) and 1e-6 off at 1e-7. On simple bodies it is up to 2 times slower than in 0.1.11
  again; volumes of faces whose trim crosses hundreds of spans still finish (usd-brep issue #44).

### Fixed

- Meshing no longer runs out of memory on B-spline faces with slivers where the surface all but
  collapses (a face along the tip of a sharp, twisted rib): the twist test of 0.1.11 split such
  faces into blocks until the block limit, over and over, so a twisted ribbed vase grew past 16 GB
  instead of meshing in 13 s and 2 GB. A patch or side shorter than the chord height, or than a
  thousandth of the patch, no longer counts in the twist's angle; the vase meshes in 13 to 15 s and
  2.1 GB again, twisted skins (usd-brep issue #20) as finely as in 0.1.11.

## [0.1.11] - 2026-12-02

Based on NVIDIA usd-brep 1.0.2.

### Added

- `Brep::unify_normals` (C: `cs_unify_normals`) turns a body's faces so that their normals agree
  with a given face's across its edges, as usd-brep does after stitching loose faces, and
  returns the faces it turned.

### Changed

- `Brep::volume` integrates the volume alone, not every mass property with it: 3 to 1000 times
  faster (a body with a B-spline face of 519 spans: 10 ms instead of 12 s). Its result keeps to
  the accuracy asked for but is no longer the volume `mass_properties` gives to the last digit
  (a torus at accuracy 1e-6: 1.1e-6 apart; usd-brep issue #69).
- `Brep::mass_properties` without an origin integrates once and moves the moments to the centroid
  with the parallel axis theorem, instead of integrating a second time about the centroid: twice
  as fast, the same results to round-off.

### Fixed

- Spheres, and other faces whose subdivision widens towards a pole, keep the chord height and
  surface angle tolerances near their seam. Where the subdivision widened, the strip between it
  and the seam was meshed as a fan of long triangles that cut into the body and stood almost
  perpendicular to the surface: a sphere of radius 10 came out up to 0.57 off at chord 0.01 and
  one of radius 5 0.066 off at chord 0.001 (usd-brep issue #7); both now keep within about the
  chord height. Whole, partial and turned spheres are fixed alike; meshes of other bodies do not
  change.
- A twisted B-spline face, such as the sides of a `skin` of three or more sections turned
  between them, keeps the chord height and surface angle tolerances when meshed. Only its edges'
  curvature was tested, not its twist, so only `max_edge` refined it: the 4-section skin of
  usd-brep issue #20 came out at chord 0.05 as 20 triangles up to 0.2 off its faces and 3 % short
  of its volume, and now as 148 triangles within 0.055 and 0.25 % short. At chord 0 a small angle
  tolerance now refines it too, as it does a two-section loft. Faces that do not twist mesh as
  before.
- Loose faces that meet within a few µm and pass close to themselves (a cutter wrapped round a
  cylinder along an outline with a narrow neck) stitch into a solid that meshes closed and cuts
  what it should: finding the point of a surface nearest a point started from the part of the
  surface's control net nearest it, which at the neck belonged to the far side, so the end of an
  edge was dropped onto the far side 0.1 mm away, the edge's trim curve ran along it and the
  edge's tolerance grew to 0.54 mm. Once the faces were turned to agree, the solid meshed with
  1160 open edges, and a ring cut by it lost 225.7 mm³ instead of 108.4. A solution that is not
  on the surface is now checked against every knot span whose control points come nearer, and
  replaced by the closest point found there (usd-brep issue #38).
- `Brep::fillet_edges` and `Brep::fillet_edges_per_edge` can round an edge made by an earlier
  round, such as the arc a rounded vertical edge leaves on a box's top (usd-brep issue #29). They
  failed with `SM_ERR` wherever that edge, or a straight edge running on tangent into it, was
  rounded alone. The round now ends at its cross section there, closed by a flat cap. Straight
  edges and arcs of one rim rounded to different radii now give a closed solid with a flat step
  between the two rounds. Before, they gave a broken body as success. Radii that differ by only
  a few percent fail with `SM_ERR` instead, as the step would be thinner at its ends than the
  fillets' tolerance (1.0 and 1.02 fail; 1.0 and 1.03 work).
- A mirrored body with a cavity inside (scaled by -1, as a mirror is made) meshes its cavity the
  right way round, and `Face::outward_normal_at_uv` points out of the material on the cavity's
  faces: both took "not the infinite region" for the body's inside, which the reflection made
  true of the cavity, so its triangles were wound inside out (a mesh volume of 8.79 for a body of
  7.21). They now go by whether the region is a void (usd-brep issue #68).
- A face whose surface is flat but whose parameters are curved (a cone almost as flat as a
  plane, as importers make annular faces) no longer meshes as fans of long folded triangles
  across its rim: a triangle edge inside a face was only split where the surface curves, and a
  straight line in uv on such a face is an arc in space (a 292 mm² ring came out as 8310 mm² of
  triangles at chord 0.1). Such an edge is now split until it keeps the chord height and angle
  tolerances (usd-brep issue #52).
- Fewer dark slivers along curved edges: a triangle of three neighbouring points of a curved
  edge, nearly straight in uv but bowing the other way in space, was the cheapest triangle the
  mesher could cut off and faced into the body. It is now taken only when no other is left
  (usd-brep issue #56).
- A thin band of a surface of revolution (a chamfer or ring stretched far along its
  parameters) no longer prefers triangles along the band, slivers in space whose uv angle looks
  harmless, which could grow into a fan of chords across the ring (usd-brep issue #53); with the
  previous fix it leaves no reversed triangle on such a ring.
- A surface that is just over the chord height only across its diagonal is now refined in the
  direction that carries the deviation, not in the one longer in space: a thin ring of
  revolution was cut into ever narrower slices round its circumference, gave one rim four times
  the points of the other, and could be meshed as a fan across the ring (usd-brep issue #55). A
  chamfer ring of an imported part now meshes with 768 triangles instead of 2808 at chord 0.1,
  angle 15, and nearer its area.
- Where the 3D lengths of a surface patch still choose its split direction, they are compared
  as lengths: the test weighed squared derivatives by plain parameter ranges, so a patch whose
  ranges differ was split in the wrong direction. No mesh of our test bodies changes.
- A piece of a seam edge that lost its uv curve when the mesher split it is placed on the side
  of the seam its neighbours are on, so it can no longer add a strip across the whole face and a
  triangle through the body (usd-brep issue #54; not seen on our tessellation path, where such
  pieces keep their curves).
- The mesher no longer leaves a hole where it gave up on the rest of a face whose corners it had
  last judged while other points still lay inside their triangles: it judges them all again
  before giving up (usd-brep issue #57, a face whose loop crosses itself; not seen on our
  tessellation path).
- Trimming a uv curve (as the mesher does to every edge it splits) keeps its spans: spans
  shorter than the 3D tolerance, measured in parameter space where that tolerance means nothing,
  were removed as degenerate, which on a surface with a [0, 1] domain could strip most of a
  hole's trim curve and fold the triangles round it (usd-brep issue #51). Only numerically empty
  spans are removed from a uv curve now.
- `create_planar_faces` (`cs_create_planar_faces`) no longer makes the caller's curves the new
  body's edge curves: dropping the curves afterwards, or the body after them, freed them twice and
  crashed. The body now gets copies, and the curves stay the caller's.
- `taper_extrude` of a single closed curve (a whole circle) drafted to its apex no longer crashes:
  it read past the end of the one-curve profile (usd-brep issue #63). It gives the cone.
- A capped `rotational_sweep` of less than a whole turn has its surface normals pointing out of
  the solid whichever way its profile runs: for a clockwise profile they pointed in
  (`Face::normal_at_uv` against `Face::outward_normal_at_uv`; usd-brep issue #43).
- `boolean_union` of two capsules (balls swept along lines) meeting at right angles in a shared
  ball out of the first one's plane no longer loses most of a capsule: the check for coincident
  surfaces sampled the ball at a pole and took its meridian on the other capsule's cylinder for
  coincidence (usd-brep issue #66).
- `boolean_union` of a hollow body and a body that fills its cavity is solid throughout with the
  hollow body as the first operand too: its material was deleted with the faces between it and the
  cavity (volume 0 for a hollow box and its core, 1000 for the other order; usd-brep issue #50).
- The tight bounding box (`Brep::bounding_box(true)`, `Face::bounding_box(true)`) of a sphere
  turned off its axis reaches the sphere's full extent: the search for the surface's furthest
  point stopped at a pole, and the box came out short (a radius of 62 turned by 11 degrees about x:
  60.86 down instead of 62; usd-brep issue #75).
- `Brep::scale` and `Brep::scale_about` with negative factors (a mirror) keep the body's lines,
  circles, planes, cylinders, cones, spheres and tori where the factors are all one size (they all
  became B-splines), and leave its surface normals pointing out of the solid as before, for
  factors of different sizes too (they pointed in; usd-brep issue #37).
- A round along a circular edge whose arc does not start at angle 0 of its circle (the top rim
  of a cylinder with a notch cut into its side, rounded 5 mm) no longer fails with `SM_ERR`:
  the torus of the round was given a span less the arc's start angle (usd-brep issue #46).
- A round along an arc whose radius is the round's own (the rim of a block with a corner rounded
  1 mm, rounded 1 mm) no longer fails with `SM_ERR`: the torus along the arc ran against the
  rails (usd-brep issue #40).
- Chamfers (`CrossSection::Linear`) are fitted inside their edges' tolerance, not at 4 times it:
  their faces did not quite close on their neighbours, and the volume of a body with a chamfered
  rim came out wrong in proportion to the rim's height (a cylinder r 5, h 10 with its top rim
  chamfered 1 mm: 3.1e-6 of its volume, now 1.6e-7; usd-brep issue #71).
- A boolean that glues coincident vertices of its two bodies and so deletes edges no longer keeps
  the intersection record of every second deleted edge in a row, which pointed at the deleted
  edge's freed memory (usd-brep issue #10).
- Reading unhealed B-rep data (`Healer Version 0`, as a STEP importer writes it) no longer merges
  two vertices of the same face that lie within the zone tolerance of each other, the ends of a
  chain of tiny edges along a sliver face: the edge between them was squeezed away and the
  neighbouring faces were left with gaps in their loops (usd-brep issue #42).
- Reading unhealed B-rep data no longer moves the seam of a face onto a vertex where two of its
  loops touch (a hexagonal pocket in a cone face, its corners on the cone's base circle): no seam
  edge could be inserted there, and the face was left with two closed loops and no seam
  (usd-brep issue #47).
- A face on a periodic surface whose hole has a corner exactly on the surface's seam (a cylinder
  crossed by another of the same radius) gets its seam edge when the body is read or healed; it
  was left without one, its loops badly nested (usd-brep issue #48).
- A planar face trimmed by an arc wider than 90 degrees (the end face of a partial revolve) keeps
  the exact arc as its UV trim curve instead of a fitted one, which put volumes off by up to
  2.6e-6 (a ring revolved 120 degrees) whatever accuracy was asked; now 5e-12 at 1e-9
  (usd-brep issue #67).
- Mass properties, areas and volumes of a face whose trim curve crosses hundreds of knot spans of
  its surface no longer fail with `SM_ERR` once the integrator's step budget runs out: the curve's
  interval is halved until each part fits (`mass_properties` at 1e-6 of a body with a B-spline face
  of 519 spans failed after 5 minutes; it now finishes, if slowly; usd-brep issue #44).

## [0.1.10] - 2026-12-02

Based on NVIDIA usd-brep 1.0.2.

### Fixed

- Copies of different bodies taken in several threads at once (`Brep::copy`, `Curve::copy`,
  `SmApiBrepCopy`) no longer corrupt the heap when the bodies share attributes, as a shell's
  `SM_AI_SURFACEMAP` attributes are shared by every body built from a copy of it: a copy joined
  its source's shared attributes as a user, so threads copying related bodies each under their
  own lock all changed one unguarded list (double frees, crashes in 1 of 5 runs of a large
  enclosure). A copy now gets its own attribute for each shared one and never touches its
  source's.

## [0.1.9] - 2026-12-01

Based on NVIDIA usd-brep 1.0.2.

### Fixed

- A face's tight bounding box (`Face::bounding_box(true)`, and so a body's) reaches the face's own
  furthest point where its surface's furthest point lies outside the face: the surface's global
  extreme was the only one looked for, and when the face's trim left it out, the box stopped at
  the face's edges (an imported freeform shell: 1.7 mm short).

## [0.1.8] - 2026-11-30

Based on NVIDIA usd-brep 1.0.2.

### Added

- `Brep::fillet_edges_rolled` (`SmApiFilletEdgesRolled`): rounds as `fillet_edges` does, a rail
  that lies past a smooth seam at both ends of its edge rolled over onto the face beyond it first,
  for a rim along a strip of round narrower than the fillet. Meant as a second try where
  `fillet_edges` fails, on a copy of the body as it was before: a failed fillet does not leave
  the body exactly as it was.

### Changed

- `SmApiFilletEdges` and `SmApiFilletEdgesPerEdge` no longer try a failed fillet a second time
  with such rails rolled over (0.1.7): the second try worked on the body the first had changed.

### Fixed

- A rolled-over rail's points were sorted along the uv trim curve of the face it left, and its
  fillet came out as long as the next one in a tangent chain: where a rim's round runs over a
  strip of round and back onto it (a holder's sleeve and neck under a box with rounded edges),
  the body came out open. It rounds now.

## [0.1.7] - 2026-11-29

Based on NVIDIA usd-brep 1.0.2.

### Fixed

- A constant-radius fillet along a strip of round so narrow that the fillet touches only the face
  beyond it, such as the top rim of a cylinder cut by a box with rounded edges, rounds at the size
  asked: the strip and its seam go into the round. Where a fillet fails, `SmApiFilletEdges` and
  `SmApiFilletEdgesPerEdge` try it once more with such rails rolled over onto the face beyond
  before the corners are made; a fillet that works keeps its result. A corner whose side edge is
  a smooth seam its rail does not reach puts its vertex on the fillet's cross section instead of
  failing.

## [0.1.6] - 2026-11-29

Based on NVIDIA usd-brep 1.0.2.

### Fixed

- A constant-radius fillet whose contact line runs over a smooth seam onto the next face rolls
  over onto it in two cases it failed in before: where the filleted edge is closed and its one
  vertex lies where the line has left the face (the corner was recomputed from the uv it had on
  the face before, far outside the next one, and the fillet failed), and where the next face is a
  concave round, such as the ceiling of a shelled box going over into its rounded edge (the seam
  was taken for a face the fillet crashes into, and a broken body came back as a success).

## [0.1.5] - 2026-11-23

Based on NVIDIA usd-brep 1.0.2.

### Changed

- On macOS (Apple silicon) and iOS, SMLib no longer fuses multiply-adds (`-ffp-contract=off`), as
  usd-brep's macOS build does since 1.0.2, so it rounds as on x86-64, Linux aarch64 and Windows.
  With fused multiply-adds, marginal geometry could take another branch there: a boolean or a
  tessellation could give a different result than on the other platforms.

### Fixed

- `Brep::squeeze_face`, and SM_API's `SmApiRemoveFillet` and `SmApiRemoveFilletFaces`, fail and
  leave the body as it was where copying it fails, instead of working on an incomplete copy or
  restoring the body from one (`SmBrep::GetCopyStatus`, new in usd-brep 1.0.2).

## [0.1.4] - 2026-11-23

Based on NVIDIA usd-brep 1.0.2.

### Changed

- SMLib and SM_API are those of NVIDIA usd-brep 1.0.2 (was 1.0.1), with its fixes: booleans of
  crossing cylinders, of cones and of nearly parallel curves that failed or gave invalid solids,
  transforms that set a torus's tolerances to 0, fillet rails that left their start in the wrong
  direction, `create_cylindrical_box` over a full turn, and native files that crashed the reader
  (they now fail with `SM_ERR_INVALID_INPUT`). Results can change: a boolean turns a cylinder, cone
  or other solid of revolution about its axis so that its seams clear the points where it touches
  the other body (the same shape, its faces split elsewhere); booleans of bodies under about 5
  units across merge intersection points less than 0.01 apart; `Brep::is_manifold_solid` is false
  for a body without a solid region; and `create_box`, `Brep::copy`, `Brep::shell`, `Brep::offset`
  (with self-intersection on) and `Edge::length` fail where they returned an incomplete or wrong
  result.

## [0.1.3] - 2026-11-23

Based on NVIDIA usd-brep 1.0.1.

### Added

- `Brep::from_rows` builds a body from `BrepRows`, the rows of SMLib's own B-rep data (regions,
  shells, face-uses, faces, loops, edge-uses, edges, vertices, b-spline curves and surfaces), in
  memory: the same body that writing them to a native file and reading it back with
  `Brep::read_from_file_rebuilding(path, true, true)` gives, without the file or its parsing. Rows
  that point past the others are refused with an error. In C: `cs_brep_from_rows`; in SMLib,
  `SmBSplineCurve::TakeOverNurb` and `SmBSplineSurface::TakeOverNurb` take over a NURB as the file
  readers build one, its knots as given.

## [0.1.2] - 2026-11-16

Based on NVIDIA usd-brep 1.0.1.

### Fixed

- `Edge::parameter_range` no longer reaches a rounding step past the edge's curve: where a boolean
  left an edge's interval starting 1e-16 before its curve's, `Edge::point_at` at the edge's own
  start failed with `SmApiEvaluateCurve` `SM_ERR_INVALID_INPUT`.

## [0.1.1] - 2026-11-14

Based on NVIDIA usd-brep 1.0.1.

### Fixed

- A fillet whose rail starts at a corner just past the end of the neighbouring filleted edge no
  longer fails: where no closest point on that edge is found, the start is looked for on the
  surface instead (a round over a rim that a smooth seam crosses failed at every radius).

## [0.1.0] - 2026-11-10

Based on NVIDIA usd-brep 1.0.1. The first release: SMLib and SM_API from usd-brep, without its
OpenUSD layer, Python bindings and build tooling, with the changes below.

### Added

- `smlib-sys`: compiles SMLib, SM_API and a C interface over them into one static library with
  Cargo, for Linux (x86_64, aarch64), macOS, Windows (MSVC), iOS (device and simulator) and
  `wasm32-unknown-emscripten` (WebAssembly exceptions, Emscripten's libc++ and libc++abi linked).
- `smlib`: safe Rust types over that interface: owned bodies and curves, borrowed faces, edges,
  vertices and surfaces; primitives, sweeps, lofts, booleans, fillets and chamfers, shells and
  offsets, healing, measurement, tessellation, native file reading and writing.
- SMLib in several threads at once: a context per thread and every global an operation writes
  `thread_local`, checked by a harness that compares every operation in 1 to N threads with a
  serial run, under ThreadSanitizer, and by a check of the library's writable globals
  (`tools/threads/`, `docs/concurrency.md`).
- Chamfers with two distances, one per face of the edge.
- Taking fillets off faces that sit on patches of their own, as STEP imports have them, and a
  tiny face squeezed away so that the faces around it meet at a vertex.
- `Brep::memory_used`, the bytes a body holds.
- `scripts/sync-upstream.sh`, which takes a new usd-brep release into the `nvidia` branch.

### Changed

- A planar face with many holes is built in linear time (600 holes: 3.2 s to 0.7 s).
- A large polygon on a plane (1000 corners and more) is tessellated ear by ear as a walk finds
  them (a plate with 600 holes: 3.0 s to 2.1 s, the same triangles).
- Where two G2 rounds meet at a box corner, the end of their intersection is straightened along
  the bisector, so it tessellates closed.
- A curve sweep with caps takes its caps from every side face that reaches the path's start or end.

### Fixed

- Crashes in fillets at corners SMLib had no case for, in booleans that left an edge without its
  vertex, and in rounding the seams of a rounded top (a vertex loop made twice, a box without a
  surface, a vertex used after it was glued away, an edge between two loops of one face deleted
  with that face). The inputs are in `smlib/tests/crashes/`.
- NURBS with unclamped knot vectors, as OpenCASCADE writes them to STEP, are clamped where SMLib
  reads them instead of crashing the volume.
- Builds with gcc 15 under `-Werror`.

[Unreleased]: https://github.com/abstractFlo/smlib-rs/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.19...v0.2.0
[0.1.19]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.18...v0.1.19
[0.1.18]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.17...v0.1.18
[0.1.17]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.16...v0.1.17
[0.1.16]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.15...v0.1.16
[0.1.15]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.14...v0.1.15
[0.1.14]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.13...v0.1.14
[0.1.13]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.12...v0.1.13
[0.1.12]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.11...v0.1.12
[0.1.11]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.10...v0.1.11
[0.1.10]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.9...v0.1.10
[0.1.9]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/abstractFlo/smlib-rs/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/abstractFlo/smlib-rs/releases/tag/v0.1.0
