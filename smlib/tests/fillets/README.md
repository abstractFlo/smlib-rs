# Fillet cases

Inputs SMLib once refused to round although a round of that size exists, each fixed in this
repository. `tests/fillets.rs` runs them; every one must give a closed solid.

Each case is `<name>.smb` (a body in SMLib's native binary format, as `Brep::write_to_file` writes
it with `ascii` false: read back from the text format the body rounds, its UV trim curves rebuilt)
and `<name>.json` (the operation, `fillet` or `fillet_rolled`, the indices of its edges in `Brep::edges()`, the radius, and where
given the volume the rounds add).

- **fillet-guess-past-edge-end**: the top and bottom rims of a sleeve and a plate joined by a
  concave round, cut by an extruded rounded rectangle whose smooth seam crosses the round's rim
  (4 mm; the rounded rectangle's corner 16 mm). The guess for starting a rail at a corner lay just
  past the end of the neighbouring filleted edge, where a closest point on that edge gave no
  solution, and the fillet failed instead of dropping the guess on the surface
  (`SmConstantRadiusFS::LoadInitialValues`).
- **fillet-rollover-at-closed-edge-vertex**: the foot of a boss on a block whose top edge is rounded
  3 mm, 0.4 mm from the boss (1 mm). The round rolls over onto the rounded edge, and the boss's
  circle has its one vertex just there: recomputing that corner after the rollover took the uv the
  vertex had on the top face as its guess on the rounded edge, far outside it, and the solver
  never converged (`SmConstantRadiusFS::LoadInitialValues`). 5.6124 mm³ is what the round adds with
  the boss turned so its vertex lies elsewhere, which SMLib rounded before.
- **fillet-rollover-onto-concave-round**: the foot of a boss under the ceiling of a pocket whose
  top edges are rounded 1.6 mm, 0.67 mm from the boss (1 mm). The rail runs onto a concave round:
  a tangent side edge of the same convexity as the filleted edge was taken for one the fillet
  crashes into, every interval was skipped, and a broken body of 3 faces came back as a success
  (`sm_FindRolloverSideEdge`).
- **fillet-rollover-in-shelled-corner**: the foot of a boss in a corner of a rounded box shelled
  2.4 mm open at the bottom (1 mm), both of the above at once.
- **fillet-rollover-swallows-a-strip**: the top rim of a cylinder (r 20.7) cut by a box whose top
  edges are rounded 18 mm, so that a strip of that round, 0.7 mm wide, crosses the cylinder's top
  at y = ±20 (4 mm). The fillet of the rim's arcs on the strips touches only the flat top: the
  corners where they meet the rest of the rim found no crossing of the rail with the seam
  (`SmFilletVertex::CalcRailIntEdgeuse`), and SMLib had no rollover onto a tangent face from the
  start of a fillet. Rounded with `fillet_edges_rolled`, the strips and seams go into the round: 8 faces, the volume that of the
  plain cylinder rounded 4 mm (128802.23 mm³ in SMLib) to 0.1 mm³.
- **fillet-rollover-strip-and-back**: the top and bottom rims (4 mm) of a holder, a sleeve
  (r 20.7) and a plate joined by a concave neck (r 12), cut by a box whose long edges are rounded
  18 mm. The sleeve's rim runs over a 0.7 mm strip of that round, and the neck's rim, which starts
  past the seam too, rolls back onto the round further on. Rounded with `fillet_edges_rolled`:
  the solver sorted a rolled-over rail's points by the uv trim curve of the face it left
  (`SmFilletSolver::CalcFilletGeom`), and the sleeve rim's rails came out as long as the next rim's;
  the fillet brep was open. 34 faces; the volume the rounds take, 1329.79 mm³, goes with the
  square of the radius (83.72 at 1 mm, 334.54 at 2).
- **fillet-arc-of-fillet-radius**: the five top edges of a 20 x 10 x 5 block extruded from a profile
  whose corner at the origin is an arc of radius 1, rounded 1 mm (usd-brep issue #40, its model).
  The torus along the arc was built from its samples in curve order, against the rails, and the
  sign of its axis came from the arc's tangent at an arbitrary point (the round's circle centre
  lies on the arc's axis, so every point of the arc was closest): the rails ran backwards and
  their trim was refused (`SmFilletSolver::CalcTorusFilletGeom`). 12 faces, 986.5059 mm³.

