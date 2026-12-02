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
