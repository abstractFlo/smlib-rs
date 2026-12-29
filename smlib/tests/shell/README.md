# Hollowed bodies

Bodies that SMLib once could not hollow (`tests/shell.rs`), as `Brep::write_to_file` writes them in its binary format:
the fault hangs on the last digits of their coordinates.

- **plate-with-a-post-and-a-notch**: a plate of 60 x 40 x 5 with holes of radius 1.9 at (27, 9) and 2.5 at (45, 15), a
  notch of radius 1.9 at (27, 39) whose upper rim has a round of 0.8, a post of radius 2.5 and height 3 at (57, 3), and
  a disc of radius 2.5 from 6 to 8 over the hole at (45, 15). Hollowed to a wall of 0.45, open below:
  `SmSurfaceIntersector::DoIntersection` traced a curve from a start on one found before, which leaves no point, and
  `ReverseCurveDirection` took that for an error (`SM_ERR_NULL_POINTER`).
  Hollowed to 0.25, 0.3, 0.38 or 0.55, the plate came back solid, though SMLib reported success: the edge between the
  notch and the plane below its round ends on the notch's seam, `SmOffsetGeometryCreation::ExtendTrimEdges` drew it out
  far past its ends, off the notch, and kept of its picture on the notch only the piece beyond the seam. Hollowed to
  1.44, it crashed once that was mended: `SmProtoTopologyManager::ResolveOverlappingProtoEdges` deleted an edge twice.
