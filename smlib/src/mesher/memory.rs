// SPDX-License-Identifier: Apache-2.0
//! What was worked out for bodies meshed before, for the surfaces, edges and faces of the next one that are the
//! same: a change to one side of a body leaves most of it as it was, to the bit.
//!
//! Unlike within one body (repeats.rs), nothing is moved or compared within a rounding here. A key holds every
//! number that a result follows from, where it lies, and is compared in full: what is taken is what would be
//! worked out, and a mesh is the same to the bit with a memory as without, whatever was meshed before. Where not
//! all of those numbers can be read (a line, which SMLib evaluates from fields of its own, or a free-form surface
//! that is no b-spline), nothing is kept. A b-spline is keyed by its points and weights, its knots and degrees,
//! which is what can be read of it.

use super::chart::{Chart, FreeForm, Measures};
use super::faces::IndexHasher;
use super::loops::LoopPoint;
use super::repeats::Between;
use super::{FaceNeeds, Limits};
use crate::{CurveKind, CurveLike, Edge, Face, NurbsSurface, Point, Vector};
use std::cmp::Reverse;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::mem::{size_of, size_of_val};
use std::sync::Arc;

/// All numbers that a result follows from, as their bits. A list comes after its length, so that no two
/// different things read alike. The surfaces stand apart, so that the keys they go into can share them.
#[derive(Default, PartialEq, Eq, Hash)]
pub(super) struct Key {
    bits: Vec<u64>,
    surfaces: Vec<Arc<SurfaceBits>>,
}

impl Key {
    fn of(subject: Subject) -> Key {
        Key { bits: vec![subject as u64], surfaces: Vec::new() }
    }

    fn count(&mut self, count: usize) {
        self.bits.push(count as u64);
    }

    fn numbers(&mut self, numbers: impl IntoIterator<Item = f64>) {
        self.bits.extend(numbers.into_iter().map(f64::to_bits));
    }

    fn optional<const COUNT: usize>(&mut self, numbers: Option<[f64; COUNT]>) {
        self.count(usize::from(numbers.is_some()));
        self.numbers(numbers.into_iter().flatten());
    }

    fn limits(&mut self, limits: &Limits) {
        self.numbers([limits.chord, limits.curve_angle, limits.surface_angle, limits.shortest_bent]);
    }
}

/// What a key is of: its first number.
enum Subject {
    Surface,
    Edge,
    Face,
}

/// What a b-spline surface is made of, to the bit. It is long, so it is held once for all keys and hashed once.
#[derive(PartialEq, Eq)]
struct SurfaceBits {
    hash: u64,
    bits: Box<[u64]>,
}

impl SurfaceBits {
    fn bytes(&self) -> usize {
        size_of::<SurfaceBits>() + size_of_val(&self.bits[..])
    }
}

impl Hash for SurfaceBits {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash);
    }
}

/// A face's triangulation as it came out: the points it added inside, and for each of its corners the point, by
/// its place among the boundary's and then those inside, and the surface's normal there.
pub(super) struct MeshedFace {
    inside: Vec<Point>,
    slots: Vec<usize>,
    pub(super) normals: Vec<Vector>,
    pub(super) triangles: Vec<[usize; 3]>,
}

impl MeshedFace {
    /// `boundary`: the points of the face's loops; those from `first_inside` on are the ones it added.
    pub(super) fn new(boundary: &[u32], first_inside: usize, points: &[Point], globals: &[u32], normals: &[Vector], triangles: &[[usize; 3]]) -> MeshedFace {
        let mut slots_of: HashMap<u32, usize, BuildHasherDefault<IndexHasher>> = HashMap::default();
        for (slot, &global) in boundary.iter().enumerate() {
            slots_of.entry(global).or_insert(slot);
        }
        let slot_of = |global: &u32| slots_of.get(global).copied().unwrap_or_else(|| boundary.len() + *global as usize - first_inside);
        MeshedFace { inside: points[first_inside..].to_vec(), slots: globals.iter().map(slot_of).collect(), normals: normals.to_vec(), triangles: triangles.to_vec() }
    }

    /// Adds the face's inner points to the mesh's; gives the point of each corner, in a boundary of these points.
    pub(super) fn add_points(&self, boundary: &[u32], points: &mut Vec<Point>) -> Vec<u32> {
        let first_inside = points.len();
        points.extend_from_slice(&self.inside);
        self.slots.iter().map(|&slot| boundary.get(slot).copied().unwrap_or_else(|| (first_inside + slot - boundary.len()) as u32)).collect()
    }
}

enum Kept {
    Surface(Measures),
    Edge(Between),
    Face(MeshedFace),
}

impl Kept {
    /// About how many bytes this takes beside its own size.
    fn bytes(&self) -> usize {
        match self {
            Kept::Surface(_) => 0,
            Kept::Edge(between) => size_of_val(&between.points[..]) + size_of_val(&between.parameters[..]) + between.parameters.iter().map(|(_, known)| size_of_val(&known[..])).sum::<usize>(),
            Kept::Face(face) => size_of_val(&face.inside[..]) + size_of_val(&face.slots[..]) + size_of_val(&face.normals[..]) + size_of_val(&face.triangles[..]),
        }
    }
}

struct Entry {
    kept: Kept,
    bytes: usize,
    /// the memory's count of uses when this one was used last: no two have the same
    last_use: u64,
}

/// What the crate's own mesher has worked out for bodies before, for the parts of the next one that are the same
/// ([`Brep::tessellate_with`](crate::Brep::tessellate_with)). It holds no more than about its limit: after each
/// mesh it lets go of what was not used for the longest time.
pub struct MeshMemory {
    entries: HashMap<Key, Entry>,
    /// the surfaces in the keys of the entries, each once
    surfaces: HashSet<Arc<SurfaceBits>>,
    limit: usize,
    held: usize,
    uses: u64,
}

impl MeshMemory {
    /// An empty memory that holds about `bytes` at most between two meshes.
    pub fn with_limit(bytes: usize) -> MeshMemory {
        MeshMemory { entries: HashMap::new(), surfaces: HashSet::new(), limit: bytes, held: 0, uses: 0 }
    }

    /// Forgets everything.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.surfaces.clear();
        self.held = 0;
    }

    /// About how many bytes it holds.
    pub fn held_bytes(&self) -> usize {
        self.held
    }

    fn find(&mut self, key: &Key) -> Option<&Kept> {
        let entry = self.entries.get_mut(key)?;
        self.uses += 1;
        entry.last_use = self.uses;
        Some(&entry.kept)
    }

    fn keep(&mut self, mut key: Key, kept: Kept) {
        for surface in &mut key.surfaces {
            match self.surfaces.get(surface) {
                Some(held) => *surface = held.clone(),
                None => {
                    self.held += surface.bytes();
                    self.surfaces.insert(surface.clone());
                }
            }
        }
        key.bits.shrink_to_fit();
        self.uses += 1;
        let bytes = size_of::<(Key, Entry)>() + size_of_val(&key.bits[..]) + size_of_val(&key.surfaces[..]) + kept.bytes();
        self.held += bytes;
        if let Some(replaced) = self.entries.insert(key, Entry { kept, bytes, last_use: self.uses }) {
            self.held -= replaced.bytes;
        }
    }

    /// Lets go of what was used longest ago until no more than the limit is held.
    fn trim(&mut self) {
        if self.held <= self.limit {
            return;
        }
        let mut latest_first: Vec<(&Key, &Entry)> = self.entries.iter().collect();
        latest_first.sort_unstable_by_key(|(_, entry)| Reverse(entry.last_use));
        // a surface counts with the latest entry that has it
        let mut counted = HashSet::new();
        let (mut held, mut oldest_kept) = (0, u64::MAX);
        for (key, entry) in latest_first {
            let surfaces: usize = key.surfaces.iter().filter(|surface| counted.insert(Arc::as_ptr(surface))).map(|surface| surface.bytes()).sum();
            if held + entry.bytes + surfaces > self.limit {
                break;
            }
            (held, oldest_kept) = (held + entry.bytes + surfaces, entry.last_use);
        }
        self.entries.retain(|_, entry| entry.last_use >= oldest_kept);
        self.surfaces.retain(|surface| Arc::strong_count(surface) > 1);
        self.held = held;
    }
}

/// One mesh's use of a memory, if it has one: what it asks for, and what it works out, which the memory gets
/// only once the whole body has been meshed.
pub(super) struct Recall<'body, 'memory> {
    memory: Option<&'memory mut MeshMemory>,
    /// the b-spline surface of each free-form face, as it goes into the keys
    surfaces: HashMap<Face<'body>, Arc<SurfaceBits>>,
    worked_out: Vec<(Key, Kept)>,
    remembered_faces: usize,
}

impl<'body, 'memory> Recall<'body, 'memory> {
    pub(super) fn new(memory: Option<&'memory mut MeshMemory>) -> Self {
        Recall { memory, surfaces: HashMap::new(), worked_out: Vec::new(), remembered_faces: 0 }
    }

    /// Reads for the keys what a face's b-spline surface is made of.
    pub(super) fn note_surface(&mut self, face: &Face<'body>, spline: &NurbsSurface) {
        if self.memory.is_none() {
            return;
        }
        let surface = face.surface();
        let mut key = Key::default();
        for count in [spline.count_u, spline.count_v, spline.degree_u, spline.degree_v] {
            key.count(count as usize);
        }
        for knots in [&spline.knots_u, &spline.knots_v] {
            key.count(knots.len());
            key.numbers(knots.iter().copied());
        }
        key.count(spline.points.len());
        key.numbers(spline.points.iter().flatten().copied());
        let ((low, high), (in_u, in_v)) = (surface.uv_domain(), surface.is_periodic());
        key.numbers(low.into_iter().chain(high));
        key.count(usize::from(in_u));
        key.count(usize::from(in_v));
        let bits = key.bits.into_boxed_slice();
        let mut hasher = DefaultHasher::new();
        bits.hash(&mut hasher);
        self.surfaces.insert(*face, Arc::new(SurfaceBits { hash: hasher.finish(), bits }));
    }

    /// A free-form face's surface laid out, with the measures of an equal face met before.
    pub(super) fn free_form(&mut self, face: &Face<'body>) -> Option<FreeForm<'body>> {
        let (Some(memory), Some(surface)) = (self.memory.as_deref_mut(), self.surfaces.get(face)) else {
            return FreeForm::new(face);
        };
        let mut key = Key::of(Subject::Surface);
        key.surfaces.push(surface.clone());
        let (low, high) = face.uv_domain();
        key.numbers(low.into_iter().chain(high));
        if let Some(Kept::Surface(measures)) = memory.find(&key) {
            return Some(FreeForm::with_measures(face.surface(), *measures));
        }
        let free = FreeForm::new(face)?;
        self.worked_out.push((key, Kept::Surface(free.measures())));
        Some(free)
    }

    /// The samples of an edge between its ends, those of an equal edge between equal faces met before, or as
    /// `sample` finds them.
    pub(super) fn between_ends(
        &mut self,
        edge: &Edge,
        limits: &Limits,
        around: &[FaceNeeds<'body>],
        ends: [(f64, Point); 2],
        is_closed: bool,
        sample: impl FnOnce() -> Option<Between>,
    ) -> Option<Between> {
        let Some(key) = self.edge_key(edge, limits, around, ends, is_closed) else {
            return sample();
        };
        if let Some(Kept::Edge(between)) = self.memory.as_deref_mut().and_then(|memory| memory.find(&key)) {
            return Some(between.clone());
        }
        let between = sample()?;
        self.worked_out.push((key, Kept::Edge(between.clone())));
        Some(between)
    }

    /// None without a memory, and for a curve or a surface of which not everything can be read.
    fn edge_key(&self, edge: &Edge, limits: &Limits, around: &[FaceNeeds<'body>], ends: [(f64, Point); 2], is_closed: bool) -> Option<Key> {
        self.memory.as_ref()?;
        let curve = edge.curve()?;
        let kind = curve.kind();
        if !matches!(kind, CurveKind::BSpline | CurveKind::Circle | CurveKind::Ellipse) {
            return None;
        }
        let nurbs = curve.nurbs().ok()?;
        let mut key = Key::of(Subject::Edge);
        key.limits(limits);
        key.count(usize::from(is_closed));
        for (parameter, point) in ends {
            key.numbers([parameter]);
            key.numbers(point);
        }
        key.count(nurbs.degree as usize);
        key.count(nurbs.knots.len());
        key.numbers(nurbs.knots.iter().copied());
        key.count(nurbs.points.len());
        key.numbers(nurbs.points.iter().flatten().copied());
        key.count(around.len());
        for needs in around {
            self.add_shape(&mut key, needs)?;
        }
        Some(key)
    }

    /// A face's chart, its limits and its steps.
    fn add_shape(&self, key: &mut Key, needs: &FaceNeeds<'body>) -> Option<()> {
        match &needs.chart {
            Chart::Free(free) => {
                let surface = self.surfaces.get(&needs.face)?;
                let Measures { swapped, low, high, periods, lengths, turning, poles } = free.measures();
                key.count(0);
                key.surfaces.push(surface.clone());
                key.count(usize::from(swapped));
                key.numbers([low, high, periods, lengths, turning].into_iter().flatten());
                for pole in poles {
                    key.optional(pole);
                }
            }
            chart => {
                let (kind, sizes, frame) = chart.exact_shape()?;
                key.count(if matches!(chart, Chart::Stereographic { .. }) { 1 } else { 2 });
                key.count(usize::from(chart.is_whole_sphere()));
                key.count(kind);
                key.numbers(sizes);
                key.numbers([frame.origin, frame.x, frame.y, frame.z].into_iter().flatten());
            }
        }
        key.limits(&needs.limits);
        for step in needs.steps {
            key.optional(step.map(|step| [step]));
        }
        Some(())
    }

    /// What a face's triangulation follows from: its shape and the points of its boundary loop by loop, with the
    /// parameters its edges told, and where the same point comes again. None as for an edge.
    pub(super) fn face_key(&self, needs: &FaceNeeds<'body>, loops: &[Vec<LoopPoint>], points: &[Point]) -> Option<Key> {
        self.memory.as_ref()?;
        let mut key = Key::of(Subject::Face);
        self.add_shape(&mut key, needs)?;
        key.count(loops.len());
        let mut first_at: HashMap<u32, usize, BuildHasherDefault<IndexHasher>> = HashMap::default();
        for loop_points in loops {
            key.count(loop_points.len());
            for &(global, parameters) in loop_points {
                let next = first_at.len();
                key.count(*first_at.entry(global).or_insert(next));
                key.numbers(points[global as usize]);
                key.optional(parameters);
            }
        }
        Some(key)
    }

    /// The triangulation of an equal face met before.
    pub(super) fn find_face(&mut self, key: &Key) -> Option<&MeshedFace> {
        let Kept::Face(face) = self.memory.as_deref_mut()?.find(key)? else {
            return None;
        };
        self.remembered_faces += 1;
        Some(face)
    }

    pub(super) fn keep_face(&mut self, key: Key, face: MeshedFace) {
        self.worked_out.push((key, Kept::Face(face)));
    }

    /// Hands the memory what was worked out, once the body is meshed; how many faces came from it.
    pub(super) fn finish(self) -> usize {
        if let Some(memory) = self.memory {
            for (key, kept) in self.worked_out {
                memory.keep(key, kept);
            }
            // trimming lets go of the surfaces that no entry has any more: this mesh must not hold them then
            drop(self.surfaces);
            memory.trim();
        }
        self.remembered_faces
    }
}
