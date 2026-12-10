//! A face's boundary segments in its scaled parameters, indexed on a grid, so that the seeds can ask
//! whether a point lies inside the face and clear of its boundary without walking every segment.

/// A straight piece of the boundary, from one point to the next.
pub(super) type Segment = [[f64; 2]; 2];

/// At most this many cells along either side of the grid.
const MOST_CELLS: usize = 512;

pub(super) struct Outline {
    segments: Vec<Segment>,
    low: [f64; 2],
    cell: f64,
    columns: usize,
    rows: usize,
    /// The segments whose bounding box reaches into each cell, row by row.
    cells: Vec<Vec<u32>>,
    /// The segments whose height reaches into each row of cells.
    bands: Vec<Vec<u32>>,
}

impl Outline {
    pub(super) fn new(segments: Vec<Segment>) -> Self {
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for point in segments.iter().flatten() {
            for axis in 0..2 {
                low[axis] = low[axis].min(point[axis]);
                high[axis] = high[axis].max(point[axis]);
            }
        }
        let extent = (high[0] - low[0]).max(high[1] - low[1]);
        // about as many cells as segments, so that each holds a few
        let side = ((segments.len() as f64).sqrt().ceil() as usize).clamp(1, MOST_CELLS);
        let cell = if extent.is_finite() && extent > 0.0 { extent / side as f64 } else { 1.0 };
        let count = |axis: usize| if high[axis] >= low[axis] { (((high[axis] - low[axis]) / cell).floor() as usize + 1).min(MOST_CELLS) } else { 1 };
        let (columns, rows) = (count(0), count(1));
        let mut outline = Outline { segments: Vec::new(), low, cell, columns, rows, cells: vec![Vec::new(); columns * rows], bands: vec![Vec::new(); rows] };
        for (index, segment) in segments.iter().enumerate() {
            let [first, second] = *segment;
            let (column_low, row_low) = outline.cell_of([first[0].min(second[0]), first[1].min(second[1])]);
            let (column_high, row_high) = outline.cell_of([first[0].max(second[0]), first[1].max(second[1])]);
            for row in row_low..=row_high {
                outline.bands[row].push(index as u32);
                for column in column_low..=column_high {
                    outline.cells[row * columns + column].push(index as u32);
                }
            }
        }
        outline.segments = segments;
        outline
    }

    /// The cell a point falls in, points outside the grid on its nearest cell.
    fn cell_of(&self, at: [f64; 2]) -> (usize, usize) {
        let index = |axis: usize, count: usize| (((at[axis] - self.low[axis]) / self.cell).floor().max(0.0) as usize).min(count - 1);
        (index(0, self.columns), index(1, self.rows))
    }

    /// Whether a point lies inside the loops (even-odd): the segments its line to the right crosses.
    pub(super) fn inside(&self, at: [f64; 2]) -> bool {
        self.crossings(at[1]).iter().filter(|&&crossing| crossing > at[0]).count() % 2 == 1
    }

    /// Where the segments cross the line at height `y`, in order along it: a point of that line lies
    /// inside the loops where an odd number of them lie to its right.
    pub(super) fn crossings(&self, y: f64) -> Vec<f64> {
        let (_, row) = self.cell_of([self.low[0], y]);
        let mut crossings: Vec<f64> = self.bands[row]
            .iter()
            .map(|&index| self.segments[index as usize])
            .filter(|[first, second]| (first[1] > y) != (second[1] > y))
            .map(|[first, second]| first[0] + (y - first[1]) / (second[1] - first[1]) * (second[0] - first[0]))
            .collect();
        crossings.sort_unstable_by(f64::total_cmp);
        crossings
    }

    /// Whether no segment comes nearer to the point than `distance`.
    pub(super) fn clear_of(&self, at: [f64; 2], distance: f64) -> bool {
        let (column_low, row_low) = self.cell_of([at[0] - distance, at[1] - distance]);
        let (column_high, row_high) = self.cell_of([at[0] + distance, at[1] + distance]);
        for row in row_low..=row_high {
            for column in column_low..=column_high {
                for &index in &self.cells[row * self.columns + column] {
                    if distance_to(at, self.segments[index as usize]) < distance {
                        return false;
                    }
                }
            }
        }
        true
    }
}

fn distance_to(at: [f64; 2], [first, second]: Segment) -> f64 {
    let along = [second[0] - first[0], second[1] - first[1]];
    let span = along[0] * along[0] + along[1] * along[1];
    let share = if span > 0.0 { (((at[0] - first[0]) * along[0] + (at[1] - first[1]) * along[1]) / span).clamp(0.0, 1.0) } else { 0.0 };
    let off = [at[0] - first[0] - share * along[0], at[1] - first[1] - share * along[1]];
    (off[0] * off[0] + off[1] * off[1]).sqrt()
}
