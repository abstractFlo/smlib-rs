// SPDX-License-Identifier: Apache-2.0
//! Bodies moved, turned, scaled and mirrored.

use smlib::*;

fn shapes() -> Vec<(&'static str, Brep)> {
    vec![
        ("box", create_box([1.0, 2.0, 3.0], 20.0, 20.0, 10.0).unwrap()),
        ("cylinder", create_cylinder([1.0, 2.0, 3.0], 5.0, 10.0).unwrap()),
        ("cone", create_cone([1.0, 2.0, 3.0], 5.0, 2.0, 7.0).unwrap()),
        ("sphere", create_sphere([1.0, 2.0, 3.0], 4.0).unwrap()),
        ("torus", create_torus([1.0, 2.0, 3.0], 10.0, 3.0).unwrap()),
    ]
}

/// The kinds of the body's edge curves and of its face surfaces, sorted.
fn kinds(body: &Brep) -> (Vec<String>, Vec<String>) {
    let mut curves: Vec<String> = body.edges().iter().map(|edge| format!("{:?}", edge.curve().map(|curve| curve.kind()))).collect();
    let mut surfaces: Vec<String> = body.faces().iter().map(|face| format!("{:?}", face.surface().kind())).collect();
    curves.sort();
    surfaces.sort();
    (curves, surfaces)
}

/// How many of the body's faces have a surface normal pointing into the solid.
fn inward_faces(body: &Brep) -> usize {
    body.faces()
        .iter()
        .filter(|face| {
            let inside = face.interior_point().unwrap();
            let uv = face.surface().closest_point(inside).unwrap().1.unwrap();
            let normal = face.normal_at_uv(uv[0], uv[1]).unwrap();
            let outward = face.outward_normal_at_uv(uv[0], uv[1]).unwrap();
            normal[0] * outward[0] + normal[1] * outward[1] + normal[2] * outward[2] < 0.0
        })
        .count()
}

/// Scaling by factors some of which are negative mirrors the body: lines, circles, planes and
/// the other analytic surfaces stay what they were (they all became B-splines), the surface
/// normals point out of the solid (they pointed in), and the body is where and as large as the
/// factors say.
#[test]
fn negative_scale_mirrors_and_keeps_the_geometry() {
    thread::start();
    let factors = [[-1.0, 1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, -1.0], [-1.0, -1.0, 1.0], [-1.0, -1.0, -1.0], [-2.0, 2.0, 2.0], [-1.0, 2.0, 1.0]];
    for factor in factors {
        let uniform = factor.iter().all(|value: &f64| value.abs() == factor[0].abs());
        for (name, before) in shapes() {
            let volume = before.volume(1e-5).unwrap();
            let (low, high) = before.bounding_box(true).unwrap();
            let mut body = before.copy().unwrap();
            body.scale(factor).unwrap();
            let case = format!("{name} scaled by {factor:?}");
            assert!(body.is_manifold_solid(), "{case}");
            if uniform {
                assert_eq!(kinds(&body), kinds(&before), "{case}");
            }
            assert_eq!(inward_faces(&body), 0, "{case}: surface normals pointing into the solid");
            let scale = (factor[0] * factor[1] * factor[2]).abs();
            let got = body.volume(1e-5).unwrap();
            assert!((got - scale * volume).abs() < 1e-4 * scale * volume, "{case}: volume {got}, expected {}", scale * volume);
            let (box_low, box_high) = body.bounding_box(true).unwrap();
            for axis in 0..3 {
                let (one, other) = (factor[axis] * low[axis], factor[axis] * high[axis]);
                assert!((box_low[axis] - one.min(other)).abs() < 1e-6 && (box_high[axis] - one.max(other)).abs() < 1e-6, "{case}: box {box_low:?} {box_high:?}");
            }
        }
    }
    thread::bury();
}

/// A body mirrored about a plane through its middle and moved off is the same body, for the
/// booleans too: mirrored about x = 14 or the point (14, 12, 8), a box from x 1 to 21 joins
/// itself moved 6 along x as the moved copy does.
#[test]
fn mirrored_body_in_booleans() {
    thread::start();
    let block = || create_box([1.0, 2.0, 3.0], 20.0, 20.0, 10.0).unwrap();
    for factor in [[-1.0, 1.0, 1.0], [-1.0, -1.0, -1.0]] {
        let mut mirrored = block();
        mirrored.scale_about([14.0, 12.0, 8.0], factor).unwrap();
        let mut moved = block();
        moved.translate([6.0, 0.0, 0.0]).unwrap();
        let union = boolean_union(block(), mirrored.copy().unwrap()).unwrap();
        assert!(union.is_manifold_solid());
        assert!((union.volume(1e-6).unwrap() - 5200.0).abs() < 1e-6, "{factor:?}");
        let difference = boolean_difference(block(), mirrored).unwrap();
        assert!((difference.volume(1e-6).unwrap() - 1200.0).abs() < 1e-6, "{factor:?}");
        let difference = boolean_difference(block(), moved).unwrap();
        assert!((difference.volume(1e-6).unwrap() - 1200.0).abs() < 1e-6);
    }
    thread::bury();
}
