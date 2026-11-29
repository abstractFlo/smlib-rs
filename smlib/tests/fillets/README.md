# Fillet cases

Inputs SMLib once refused to round although a round of that size exists, each fixed in this
repository. `tests/fillets.rs` runs them; every one must give a closed solid.

Each case is `<name>.smb` (a body in SMLib's native binary format, as `Brep::write_to_file` writes
it with `ascii` false: read back from the text format the body rounds, its UV trim curves rebuilt)
and `<name>.json` (the operation, the indices of its edges in `Brep::edges()`, the radius, and where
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
  start of a fillet. The strips and seams go into the round: 8 faces, the volume that of the
  plain cylinder rounded 4 mm (128802.23 mm³ in SMLib) to 0.1 mm³.

