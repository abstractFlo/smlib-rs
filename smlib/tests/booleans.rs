// SPDX-License-Identifier: Apache-2.0
//! Booleans whose results once came out wrong.

use smlib::*;

fn volume(body: &Brep) -> f64 {
    body.volume(1e-6).unwrap()
}

/// A capsule of radius 1 from `a` to `b`: a ball swept along the line between them.
fn capsule(a: Point, b: Point) -> Brep {
    let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
    let profile = vec![
        create_arc([length, 0.0, 0.0], 1.0, 0.0, 90.0).unwrap(),
        create_line_segment([length, 1.0, 0.0], [0.0, 1.0, 0.0]).unwrap(),
        create_arc([0.0, 0.0, 0.0], 1.0, 90.0, 180.0).unwrap(),
        create_line_segment([-1.0, 0.0, 0.0], [length + 1.0, 0.0, 0.0]).unwrap(),
    ];
    let mut body = rotational_sweep(&profile, [0.0; 3], [1.0, 0.0, 0.0], 360.0, false).unwrap();
    let x = [(b[0] - a[0]) / length, (b[1] - a[1]) / length, (b[2] - a[2]) / length];
    let mut y = if x[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let along = y[0] * x[0] + y[1] * x[1] + y[2] * x[2];
    (0..3).for_each(|index| y[index] -= along * x[index]);
    let norm = (y[0] * y[0] + y[1] * y[1] + y[2] * y[2]).sqrt();
    (0..3).for_each(|index| y[index] /= norm);
    body.transform(a, x, y).unwrap();
    body
}

/// Two capsules of length 10 meeting at right angles in a shared ball, in and out of the plane of
/// the first: the shape check that tells coincident surfaces apart sampled a pole of a ball, took
/// its meridian on the other capsule's cylinder for coincidence, and the union lost most of a
/// capsule (35.34, less than one).
#[test]
fn union_of_capsules_meeting_at_a_ball() {
    thread::start();
    let pi = std::f64::consts::PI;
    let one = 10.0 * pi + 4.0 / 3.0 * pi;
    // what the two share: the ball, and a quarter of the bicylinder of their cylinders
    let expected = 2.0 * one - pi - 4.0 / 3.0;
    let pairs = [
        ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
        ([10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [10.0, 10.0, 0.0], [10.0, 10.0, 10.0]),
        ([10.0, 10.0, 0.0], [10.0, 10.0, 10.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
    ];
    for (a, b, c, d) in pairs {
        let union = boolean_union(capsule(a, b), capsule(c, d)).unwrap();
        assert!(union.is_manifold_solid());
        let got = volume(&union);
        assert!((got - expected).abs() < 1e-3, "{a:?}-{b:?} with {c:?}-{d:?}: volume {got}, expected {expected}");
    }
    thread::bury();
}

fn cube(origin: Point, size: f64) -> Brep {
    create_box(origin, size, size, size).unwrap()
}

/// A box of 10 with a cavity of 6 inside it.
fn hollow_box() -> Brep {
    boolean_difference(cube([0.0; 3], 10.0), cube([2.0; 3], 6.0)).unwrap()
}

/// A union that fills a cavity exactly is solid throughout, whichever operand comes first: with
/// the hollow body first, its material region was deleted with the faces between it and the void.
#[test]
fn union_filling_a_cavity() {
    thread::start();
    let with_other_box = || boolean_union(hollow_box(), cube([20.0, 0.0, 0.0], 10.0)).unwrap();
    let cases: [(&str, Brep, Brep, f64, (i64, i64)); 4] = [
        ("hollow box with its core", hollow_box(), cube([2.0; 3], 6.0), 1000.0, (1, 0)),
        ("core with the hollow box", cube([2.0; 3], 6.0), hollow_box(), 1000.0, (1, 0)),
        ("hollow and other box with the core", with_other_box(), cube([2.0; 3], 6.0), 2000.0, (2, 0)),
        ("core with the hollow and other box", cube([2.0; 3], 6.0), with_other_box(), 2000.0, (2, 0)),
    ];
    for (name, first, second, expected, census) in cases {
        let union = boolean_union(first, second).unwrap();
        assert_eq!(union.material_census().unwrap(), census, "{name}");
        let got = volume(&union);
        assert!((got - expected).abs() < 1e-6 * expected, "{name}: volume {got}, expected {expected}");
    }
    thread::bury();
}

/// Solids whose boxes lie apart unite without a boolean into one body that holds each of them
/// whole, by two and by a list, a hollow one with its cavity; solids that touch still go through
/// the boolean and become one.
#[test]
fn union_of_solids_apart() {
    thread::start();
    let pair = boolean_union(cube([0.0; 3], 10.0), cube([20.0, 0.0, 0.0], 10.0)).unwrap();
    assert!(pair.is_manifold_solid());
    assert_eq!((pair.material_census().unwrap(), pair.face_count()), ((2, 0), 12));
    assert!((volume(&pair) - 2000.0).abs() < 1e-6 * 2000.0, "pair volume {}", volume(&pair));

    let row: Vec<Brep> = (0..5).map(|index| cube([15.0 * index as f64, 0.0, 0.0], 10.0)).collect();
    let row = merge_breps(row, BooleanOp::Union).map_err(|(error, _)| error).unwrap();
    assert!(row.is_manifold_solid());
    assert_eq!((row.material_census().unwrap(), row.face_count()), ((5, 0), 30));
    assert!((volume(&row) - 5000.0).abs() < 1e-6 * 5000.0, "row volume {}", volume(&row));

    let hollow = boolean_union(hollow_box(), cube([20.0, 0.0, 0.0], 10.0)).unwrap();
    assert_eq!(hollow.material_census().unwrap(), (2, 1));
    assert!((volume(&hollow) - 1784.0).abs() < 1e-6 * 1784.0, "hollow volume {}", volume(&hollow));

    let touching = boolean_union(cube([0.0; 3], 10.0), cube([10.0, 0.0, 0.0], 10.0)).unwrap();
    assert_eq!(touching.material_census().unwrap(), (1, 0));
    assert!((volume(&touching) - 2000.0).abs() < 1e-6 * 2000.0, "touching volume {}", volume(&touching));
    thread::bury();
}

/// A block with a round recess in its front, cut by a rod of radius 2 along x from `from` to `to`.
/// The wall of the recess is at y 3 at x 7 and at x 13, where the rod's side is at y 3 as well when
/// `aside` is 0: a rod that ends there touches the wall in one point of its rim.
fn recess_cut_by_a_rod(from: f64, to: f64, aside: f64) -> Brep {
    let block = create_box([0.0; 3], 20.0, 15.0, 10.0).unwrap();
    let recess = create_cylinder([10.0, -1.0, 2.0], 5.0, 14.0).unwrap();
    let mut rod = create_cylinder([0.0; 3], 2.0, to - from).unwrap();
    rod.transform([from, 5.0 + aside, 5.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]).unwrap();
    boolean_difference(boolean_difference(block, recess).unwrap(), rod).unwrap()
}

/// The curve in which the rod's side meets the wall closes and touches the rod's rim in one point.
/// Tracing it from there, SMLib did not notice that it was back and went on for 5000 points: the
/// body came out 63 too large with the rod on to x 16, and from x 7 to x 13 (touching at both
/// ends) SMLib crashed. With the rod a hair aside, the start lies a hair beside the curve.
#[test]
fn rod_ending_where_it_touches_a_round_wall() {
    thread::start();
    for aside in [0.0, 1e-9, 1e-6] {
        for (from, to) in [(7.0, 16.0), (7.0, 13.0), (4.0, 13.0)] {
            let cut = recess_cut_by_a_rod(from, to, aside);
            assert!(cut.is_manifold_solid(), "{from}..{to}, {aside} aside");
            // shorter and longer by a hair, the rod touches nothing and the result was always right
            let hair = 1e-3;
            let shorter = volume(&recess_cut_by_a_rod(from + hair, to - hair, aside));
            let longer = volume(&recess_cut_by_a_rod(from - hair, to + hair, aside));
            let (got, expected) = (volume(&cut), (shorter + longer) / 2.0);
            assert!((got - expected).abs() < 1e-3, "{from}..{to}, {aside} aside: volume {got}, expected {expected}");
        }
    }
    thread::bury();
}

/// A hole from below ends under a block and touches the block's side from inside: the ceiling it leaves there is a
/// face of its own. Taken for a part of the plate's top, it left a body of the right volume with a face missing.
#[test]
fn hole_ending_under_a_block_whose_side_it_touches() {
    thread::start();
    let plate = create_box([0.0; 3], 60.0, 40.0, 5.0).unwrap();
    let block = create_box([9.5, 16.0, 5.0], 5.0, 16.0, 3.0).unwrap();
    let hole = create_cylinder([12.0, 30.0, 0.0], 2.0, 5.0).unwrap();
    let body = boolean_difference(boolean_union(plate, block).unwrap(), hole).unwrap();
    assert!(body.is_manifold_solid());
    let ceiling = std::f64::consts::PI * 4.0;
    assert!((volume(&body) - (12240.0 - 5.0 * ceiling)).abs() < 1e-4, "volume {}", volume(&body));
    let level = |face: &Face| {
        let (low, high) = face.bounding_box(true).unwrap();
        (low[2] - 5.0).abs() < 1e-6 && (high[2] - 5.0).abs() < 1e-6
    };
    let mut areas: Vec<f64> = body.faces().iter().filter(|face| level(face)).map(|face| face.area(1e-9).unwrap()).collect();
    areas.sort_by(f64::total_cmp);
    assert_eq!(areas.len(), 2, "the faces at the plate's top: {areas:?}");
    assert!((areas[0] - ceiling).abs() < 1e-4 && (areas[1] - 2320.0).abs() < 1e-4, "{areas:?}");
    // the plate's 6, the block's 5, the hole's wall and ceiling
    assert_eq!(body.face_count(), 13);
    thread::bury();
}

/// A rod put back into a hole of its own size, a hair beside its middle. With "outside a hole's loop" taken for "in the
/// face" in booleans too, as it is where rounds are merged, the rod was gone.
#[test]
fn rod_a_hair_beside_the_middle_of_its_hole() {
    thread::start();
    let plate = create_box([0.0; 3], 40.0, 20.0, 5.0).unwrap();
    let drilled = boolean_difference(plate, create_cylinder([20.0, 10.0, -1.0], 1.0, 7.0).unwrap()).unwrap();
    let body = boolean_union(drilled, create_cylinder([20.0, 10.0001, -1.0], 1.0, 7.0).unwrap()).unwrap();
    assert!(body.is_manifold_solid());
    let expected = 4000.0 + 2.0 * std::f64::consts::PI;
    assert!((volume(&body) - expected).abs() < 2e-3, "volume {}, expected {expected}", volume(&body));
    thread::bury();
}

/// The room in a plate around a hole and a pocket beside it, the plate less that room, and its volume.
struct PocketBesideHole {
    centre: [f64; 2],
    /// Of the hole's wall, 2 mm around it.
    radius: f64,
    /// Of the pocket's wall, whose lower right corner lies in the circle.
    low: [f64; 2],
    high: [f64; 2],
}

impl PocketBesideHole {
    /// Where the circle goes into the pocket's wall on its right side, and out of it on its lower one.
    fn crossings(&self) -> [[f64; 2]; 2] {
        let across = |offset: f64| (self.radius.powi(2) - offset.powi(2)).sqrt();
        let [x, y] = [self.high[0] - self.centre[0], self.low[1] - self.centre[1]];
        [[self.high[0], self.centre[1] + across(x)], [self.centre[0] - across(y), self.low[1]]]
    }

    fn post(&self, radius: f64, from: f64, to: f64) -> Brep {
        create_cylinder([self.centre[0], self.centre[1], from], radius, to - from).unwrap()
    }

    /// The outline of the two walls together, up from there.
    fn both_walls(&self, from: f64) -> Brep {
        let [right, lower] = self.crossings();
        let corners = [right, self.high, [self.low[0], self.high[1]], self.low, lower].map(|[x, y]| [x, y, from]);
        let mut outline: Vec<Curve> = corners.windows(2).map(|ends| create_line_segment(ends[0], ends[1]).unwrap()).collect();
        let angle = |[x, y]: [f64; 2]| (y - self.centre[1]).atan2(x - self.centre[0]).to_degrees();
        let (start, end) = (angle(lower), angle(right));
        let start = if start > end { start - 360.0 } else { start };
        outline.push(create_arc([self.centre[0], self.centre[1], from], self.radius, start, end).unwrap());
        linear_sweep(&outline, [0.0, 0.0, 1.0], 5.0 - from, true).unwrap()
    }

    /// `is_joined`: whether the room is put together from two parts, or both walls are taken off it.
    fn hollow(&self, turn: f64, is_joined: bool) -> Brep {
        let block = |from: Point, to: Point| create_box(from, to[0] - from[0], to[1] - from[1], to[2] - from[2]).unwrap();
        let turned = |mut body: Brep| {
            body.rotate([0.0; 3], [0.0, 0.0, 1.0], turn).unwrap();
            body
        };
        let hole = self.post(self.radius - 2.0, -1.0, 6.0);
        let plate = boolean_difference(block([0.0; 3], [60.0, 40.0, 5.0]), hole).unwrap();
        let room = |high| turned(block([2.0, 2.0, -2.0], [58.0, 38.0, high]));
        let less = |room, walls| boolean_difference(room, turned(walls)).unwrap();
        let room = if is_joined {
            let lower = less(room(1.5), self.post(self.radius, -4.0, 3.0));
            boolean_union(less(room(3.0), self.both_walls(-4.0)), lower).unwrap()
        } else {
            less(less(room(3.0), self.both_walls(1.5)), self.post(self.radius, -4.0, 2.25))
        };
        boolean_difference(turned(plate), room).unwrap()
    }

    fn volume(&self) -> f64 {
        let area = |radius: f64| std::f64::consts::PI * radius * radius;
        // what the circle and the pocket's wall share, by the integral of the circle's left side
        let under = |height: f64| {
            let offset = height - self.centre[1];
            let across = (self.radius.powi(2) - offset.powi(2)).sqrt();
            let round = offset * across + self.radius.powi(2) * (offset / self.radius).asin();
            (self.high[0] - self.centre[0]) * height + 0.5 * round
        };
        let [right, _] = self.crossings();
        let shared = under(right[1]) - under(self.low[1]);
        let circle = area(self.radius);
        let both = circle + (self.high[0] - self.low[0]) * (self.high[1] - self.low[1]) - shared;
        (60.0 * 40.0 - area(self.radius - 2.0)) * 5.0 - 1.5 * (2.0 * 56.0 * 36.0 - circle - both)
    }
}

/// The upper part of a room leaves out an arc, its lower part all of the same circle. When the two walls there became one
/// face, the surface of the arc was taken for both. Either it left the gap of the arc (13 degrees in the first body), or
/// the margin that it got went over the gap (0.8 degrees in the second one), so that it lay over itself. What was cut with
/// the room afterwards lost a curve there, and all of the body with it, without an error. Which of the two surfaces was
/// taken changed from run to run, so each is tried from several sides.
#[test]
fn wall_of_an_arc_joined_with_that_of_its_circle() {
    thread::start();
    let wide_gap = PocketBesideHole { centre: [53.3, 17.2], radius: 4.5, low: [43.3, 16.8], high: [49.3, 25.6] };
    let narrow_gap = PocketBesideHole { centre: [38.3, 29.2], radius: 5.3, low: [26.4, 32.5], high: [34.2, 37.0] };
    for case in [wide_gap, narrow_gap] {
        let expected = case.volume();
        for step in 0..12 {
            for is_joined in [false, true] {
                let got = volume(&case.hollow(31.0 * f64::from(step), is_joined));
                assert!((got - expected).abs() < 1e-3, "{:?} turned {step} times, {is_joined}: {got}, not {expected}", case.centre);
            }
        }
    }
    thread::bury();
}

/// The outline of a square of 10 mm in the plate below, from `top` down to under the plate: its upper left corner is a round
/// one, and `notch` is left out at its right side.
fn room_with_round_corner(radius: f64, notch: f64, top: f64) -> Brep {
    let at = |x: f64, y: f64| [50.0 + x, 30.0 + y, top];
    let mut corners = vec![at(radius, 10.0), at(10.0, 10.0)];
    if notch > 0.0 {
        corners.extend([at(10.0, 6.0), at(10.0 - notch, 6.0), at(10.0 - notch, 3.0), at(10.0, 3.0)]);
    }
    corners.extend([at(10.0, 0.0), at(0.0, 0.0), at(0.0, 10.0 - radius)]);
    let mut outline: Vec<Curve> = corners.windows(2).map(|ends| create_line_segment(ends[0], ends[1]).unwrap()).collect();
    outline.push(create_arc(at(radius, 10.0 - radius), radius, 90.0, 180.0).unwrap());
    linear_sweep(&outline, [0.0, 0.0, -1.0], top + 0.8, true).unwrap()
}

/// Three parts of a room share a small round corner. As their round walls became one face, its range on its surface was
/// worked out anew, and rounding let that stick out of the surface by some 1e-12. A face like that takes no new edge: a cut
/// with the room lost the curve there, and all of the plate with it, without an error.
#[test]
fn parts_that_share_a_small_round_corner() {
    thread::start();
    for radius in [0.02, 0.03, 0.05, 0.1] {
        for step in 0..24 {
            let turned = |mut body: Brep| {
                body.rotate([0.0; 3], [0.0, 0.0, 1.0], 17.0 * f64::from(step)).unwrap();
                body
            };
            let part = |notch, top| turned(room_with_round_corner(radius, notch, top));
            let upper = boolean_union(part(4.0, 4.2), part(2.0, 2.7)).unwrap();
            let room = boolean_union(upper, part(0.0, 1.2)).unwrap();
            let plate = turned(create_box([49.0, 29.0, 0.0], 12.0, 12.0, 5.0).unwrap());
            let got = volume(&boolean_difference(plate, room).unwrap());
            let level = 100.0 - (1.0 - std::f64::consts::FRAC_PI_4) * radius * radius;
            // the notches are 3 mm wide, each in the 1.5 mm between two tops
            let expected = 12.0 * 12.0 * 5.0 - 4.2 * level + 1.5 * 3.0 * (4.0 + 2.0);
            assert!((got - expected).abs() < 1e-3, "radius {radius}, turned {step} times: {got}, not {expected}");
        }
    }
    thread::bury();
}

/// All that lies within `reach` of the circle of radius 1 around the axis at `centre`, at height 5 and below, and what is
/// around that circle above it. Outside the axis alone.
fn tube_around_edge(centre: [f64; 2], reach: f64) -> Brep {
    let at = |aside: f64, deep: f64| [centre[0] + 1.0 - aside, centre[1], 5.0 - deep];
    let past = 0.4;
    let depth_at = |aside: f64| (reach * reach - aside * aside).sqrt();
    let angles = [depth_at(1.0).atan2(1.0), depth_at(past).atan2(-past)];
    let (middle, half) = ((angles[0] + angles[1]) / 2.0, (angles[1] - angles[0]) / 2.0);
    let ends = [at(1.0, depth_at(1.0)), at(-past, depth_at(past))];
    let corner = at(reach * middle.cos() / half.cos(), reach * middle.sin() / half.cos());
    let arc = create_canonical_curve(&[ends[0], corner, ends[1]], &[0.0, 1.0], &[3, 3], Some(&[1.0, half.cos(), 1.0]), 2);
    let mut outline = vec![arc.unwrap()];
    let corners = [ends[1], at(-past, -past), at(1.0, -past), ends[0]];
    outline.extend(corners.windows(2).map(|ends| create_line_segment(ends[0], ends[1]).unwrap()));
    rotational_sweep(&outline, [centre[0], centre[1], 0.0], [0.0, 0.0, 1.0], 360.0, true).unwrap()
}

/// A post and a tube around its edge, both whole turns about one axis, that begin 1e-12 degrees apart. What they share of a
/// turn was taken for the tiny piece between the two beginnings: their edge became a point, and the cut left the post as it
/// was or took all of it, without an error.
#[test]
fn whole_turns_that_begin_a_rounding_apart() {
    thread::start();
    let reach = 1.6_f64;
    let slope = (reach * reach - 1.0).sqrt();
    // the post less what is within reach of its edge, in rings around the axis
    let rings = 1.15 - (slope + reach * reach * (1.0 / reach).asin()) / 2.0 + (reach.powi(3) - slope.powi(3)) / 3.0;
    let expected = std::f64::consts::TAU * rings;
    for centre in [[0.0, 0.0], [39.3, 1.4], [39.3, -1.4]] {
        let turned = |mut body: Brep, angle: f64| {
            body.rotate([centre[0], centre[1], 0.0], [0.0, 0.0, 1.0], angle).unwrap();
            body
        };
        for angle in [30.0, 37.0, 90.0, 123.0, 200.0, 270.0] {
            for step in -20..=20 {
                let further = 1e-13 * f64::from(step);
                let post = turned(create_cylinder([centre[0], centre[1], 2.7], 1.0, 2.3).unwrap(), angle);
                let tube = turned(tube_around_edge(centre, reach), angle + further);
                let got = volume(&boolean_difference(post, tube).unwrap());
                assert!((got - expected).abs() < 1e-5, "{centre:?}, turned by {angle} and {further:e}: {got}, not {expected}");
            }
        }
    }
    thread::bury();
}

/// A comb of so many teeth, 2 mm high and with 1 mm of spine, from its lower left corner.
fn comb([x, y, z]: Point, teeth: usize) -> Brep {
    let mut points = vec![[x, y, z], [x + 0.8 * teeth as f64, y, z]];
    for tooth in (0..teeth).rev() {
        let left = x + 0.8 * tooth as f64;
        points.extend([[left + 0.8, y + 1.0, z], [left + 0.4, y + 1.0, z], [left + 0.4, y + 5.0, z], [left, y + 5.0, z]]);
    }
    let sides: Vec<_> = (0..points.len()).map(|index| create_line_segment(points[index], points[(index + 1) % points.len()]).unwrap()).collect();
    taper_extrude(&sides, 2.0, 0.0, 3, false).unwrap()
}

/// A sign: combs stand on a plate and reach over others that are cut into it. Each edge that one stands on is held
/// against those of the plate's top that lie near it, and each that it crosses is found.
#[test]
fn raised_letters_that_reach_over_engraved_ones() {
    thread::start();
    const TEETH: usize = 12;
    let combs = |x: f64, y: f64, z: f64| {
        let row = (0..4).map(|column| comb([x + 12.0 * f64::from(column), y, z], TEETH));
        merge_breps(row.collect(), BooleanOp::Union).map_err(|(error, _)| error).unwrap()
    };
    let plate = create_box([0.0; 3], 49.0, 10.0, 5.0).unwrap();
    let engraved = boolean_difference(plate, combs(1.0, 1.0, 4.0)).unwrap();
    let sign = boolean_union(engraved, combs(1.2, 3.5, 5.0)).unwrap();
    assert!(sign.is_manifold_solid());
    // 1 mm deep is cut away, 2 mm high is put on
    let area = TEETH as f64 * (0.8 + 0.4 * 4.0);
    let exact = 490.0 * 5.0 + 4.0 * area;
    assert!((volume(&sign) - exact).abs() < 1e-4, "volume {}, exact {exact}", volume(&sign));
    // the spine lies over 0.4 mm of each tooth but for 0.2 mm of the first, the teeth over 0.2 mm by 1.5 mm
    let shared = TEETH as f64 * (0.4 + 0.2 * 1.5) - 0.2;
    // what is left of the plate's top, and the ceilings over what is cut away
    let exact = 490.0 - 4.0 * (2.0 * area - shared) + 4.0 * shared;
    let is_level = |face: &Face| {
        let (low, high) = face.bounding_box(true).unwrap();
        (low[2] - 5.0).abs() < 1e-6 && (high[2] - 5.0).abs() < 1e-6
    };
    let level: f64 = sign.faces().iter().filter(|face| is_level(face)).map(|face| face.area(1e-9).unwrap()).sum();
    assert!((level - exact).abs() < 1e-4, "at the plate's top {level}, exact {exact}");
    thread::bury();
}
