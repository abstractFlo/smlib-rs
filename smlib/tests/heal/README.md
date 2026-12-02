# Healer cases

Bodies the healer once broke while reading them, each fixed in this repository. `tests/heal.rs`
reads each with `Brep::read_from_file_rebuilding(path, true, true)` and counts its faces, edges and
vertices.

Each case is `<name>.smb`, unhealed B-rep data in SMLib's text format (`Healer Version 0`, as a STEP
importer hands it to `SmBrep::MakeTopologyFromData`, so reading it runs the healer), as its reporter
attached it to the usd-brep issue named.

- **heal-sliver-strip-of-a-fillet-corner** (usd-brep issue #42): a 0.006 mm wide B-spline strip of
  a fillet corner, bounded by edges 0.0012 to 0.0042 mm long, and its five neighbours, zone
  tolerance 0.005. `SmHealData::Cache_CoinVertices` took two vertices of the strip for duplicates and
  merged them; the neighbouring loops were left with gaps larger than their tolerance. 6 faces,
  24 edges, 19 vertices (22 edges and 17 vertices before).
- **heal-cone-with-a-touching-pocket** (usd-brep issue #47): a body of 109 faces with two cone faces
  whose hexagonal pocket loop touches the outer circle loop at its six corners.
  `SmHealData::Fix_MoveSeam` / `SmFace::MoveSeam` put the seam through one of those corners, where
  it has no face interior: the seam split inserted nothing, and each face ended with two closed
  loops and no seam edge. A manifold solid of 109 faces, 286 edges, 200 vertices (280 edges and
  196 vertices before).
- **heal-hole-corner-on-a-seam** (usd-brep issue #48): a body of 228 faces with a cylinder face
  (r 3.4) crossed by a second cylinder of the same radius, whose hole loop of two ellipse halves
  has a corner exactly on the face's seam. `SmVertexuse::ComputeUVSector` did not see the seam run
  on into the face past a seam edge already ending at that vertex, and `SmFace::SplitAtSeam`
  inserted no seam: the face kept no seam edge. A manifold solid of 228 faces, 596 edges,
  405 vertices (595 edges before).
