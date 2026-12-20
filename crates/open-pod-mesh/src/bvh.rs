// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: a bounding volume hierarchy of the track's still triangles, for the shadow rays
//! of the placed lights (`docs/nitro/raytracing-study.md`, phase 7, §5.2).
//!
//! Built once on the CPU when the track loads (binned surface area heuristic), flattened into
//! two arrays the track shader reads from shader storage buffers (OpenGL 4.3, feature
//! `nitro-gl43`), and walked on the CPU by [`Bvh::occluded`] the same way the shader walks it:
//! the tests compare that walk with every triangle tried in turn. It lives here, without any
//! renderer, so that other back ends (the wgpu spike, `apps/wgpu-viewer`) walk the same one.
//!
//! Only what never moves is in it: the road and decoration layers. The animated objects, the
//! decorations that move, the animated faces, the wrong-way sign, the 3dfx mirror faces and the
//! colour-keyed or stippled faces (grates, foliage: their light passes between texels) are left
//! out: they cast no ray-traced shadow. Plain Rust, no raylib: it builds and is tested in every
//! configuration.

use glam::Vec3;

use crate::{KEYED_UNLIT_ALPHA, LayerKind, STIPPLE_ALPHA, TrackScene};

/// A triangle's corners.
pub type Triangle = [Vec3; 3];

/// A node: its box; a leaf holds `count` triangles from `first`, an inner node (`count` 0) has
/// its two children at `first` and `first + 1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BvhNode {
    /// The box's low corner.
    pub min: Vec3,
    /// The box's high corner.
    pub max: Vec3,
    /// The first triangle (leaf) or the left child (inner node).
    pub first: u32,
    /// The leaf's triangles; 0 for an inner node.
    pub count: u32,
}

/// A hierarchy of triangles in boxes.
#[derive(Clone, Debug, Default)]
pub struct Bvh {
    nodes: Vec<BvhNode>,
    /// The triangles in leaf order.
    triangles: Vec<Triangle>,
}

/// The deepest walk: the stack the shader keeps (`BVH_STACK`). A binned build on 10⁵ triangles
/// stays far under it; [`Bvh::build`] splits by the middle where the heuristic finds nothing,
/// so the depth only grows with the log of the triangles.
pub const BVH_STACK: usize = 48;

/// Triangles a leaf may keep without trying to split it further.
const LEAF_SIZE: usize = 4;
/// Buckets per axis of the surface area heuristic.
const BINS: usize = 12;
/// What walking into a node costs, against 1 per triangle tried.
const TRAVERSAL_COST: f32 = 1.0;

impl Bvh {
    /// The hierarchy of `triangles` (degenerate ones are kept: they are never hit).
    #[must_use]
    pub fn build(triangles: &[Triangle]) -> Self {
        let count = triangles.len();
        if count == 0 {
            return Self::default();
        }
        let centroids: Vec<Vec3> = triangles
            .iter()
            .map(|t| (t[0] + t[1] + t[2]) / 3.0)
            .collect();
        let mut order: Vec<usize> = (0..count).collect();
        let mut nodes = Vec::with_capacity(2 * count);
        nodes.push(BvhNode {
            min: Vec3::ZERO,
            max: Vec3::ZERO,
            first: 0,
            count: count as u32,
        });
        // (node, first, count) still to split.
        let mut todo = vec![(0usize, 0usize, count)];
        while let Some((at, first, n)) = todo.pop() {
            let slice = &mut order[first..first + n];
            let (min, max) = bounds(slice.iter().map(|&i| &triangles[i]));
            nodes[at].min = min;
            nodes[at].max = max;
            nodes[at].first = first as u32;
            nodes[at].count = n as u32;
            let Some(left) = split(slice, triangles, &centroids, min, max) else {
                continue;
            };
            let children = nodes.len();
            nodes[at].first = children as u32;
            nodes[at].count = 0;
            for _ in 0..2 {
                nodes.push(BvhNode {
                    min: Vec3::ZERO,
                    max: Vec3::ZERO,
                    first: 0,
                    count: 0,
                });
            }
            todo.push((children, first, left));
            todo.push((children + 1, first + left, n - left));
        }
        let triangles = order.iter().map(|&i| triangles[i]).collect();
        Self { nodes, triangles }
    }

    /// The nodes, the root first.
    #[must_use]
    pub fn nodes(&self) -> &[BvhNode] {
        &self.nodes
    }

    /// The triangles, in leaf order.
    #[must_use]
    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }

    /// Whether it holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// The nearest hit of the ray from `origin` along `dir` (not necessarily unit) closer than
    /// `t_max` (in lengths of `dir`), and its distance.
    #[must_use]
    pub fn nearest(&self, origin: Vec3, dir: Vec3, t_max: f32) -> Option<f32> {
        let mut best = None;
        self.walk(origin, dir, t_max, |t| {
            best = Some(t);
            false
        });
        best
    }

    /// Whether something lies between `from` and `to`, leaving out `skip_end` units at the
    /// `to` end (a lamp set into its ceiling must not hide behind it): the shader's
    /// `shadowRay`.
    #[must_use]
    pub fn occluded(&self, from: Vec3, to: Vec3, skip_end: f32) -> bool {
        let d = to - from;
        let length = d.length();
        if length <= skip_end {
            return false;
        }
        let mut hit = false;
        self.walk(from, d / length, length - skip_end, |_| {
            hit = true;
            true
        });
        hit
    }

    /// Walks the nodes the ray meets, nearer child first, calling `found` with each hit closer
    /// than the closest so far; stops when it returns true.
    fn walk(&self, origin: Vec3, dir: Vec3, t_max: f32, mut found: impl FnMut(f32) -> bool) {
        if self.nodes.is_empty() {
            return;
        }
        let inv = dir.recip();
        let mut t_max = t_max;
        let mut stack = [0u32; BVH_STACK];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let node = &self.nodes[stack[top] as usize];
            if node.count > 0 {
                let first = node.first as usize;
                for tri in &self.triangles[first..first + node.count as usize] {
                    if let Some(t) = ray_triangle(origin, dir, tri)
                        && t < t_max
                    {
                        t_max = t;
                        if found(t) {
                            return;
                        }
                    }
                }
                continue;
            }
            let (a, b) = (node.first, node.first + 1);
            let ta = slab(origin, inv, &self.nodes[a as usize], t_max);
            let tb = slab(origin, inv, &self.nodes[b as usize], t_max);
            // The nearer one goes on top, walked first.
            let (near, far, t_near, t_far) = if ta <= tb {
                (a, b, ta, tb)
            } else {
                (b, a, tb, ta)
            };
            if t_far.is_finite() && top < BVH_STACK {
                stack[top] = far;
                top += 1;
            }
            if t_near.is_finite() && top < BVH_STACK {
                stack[top] = near;
                top += 1;
            }
        }
    }

    /// The deepest leaf, counting the root as 1.
    #[must_use]
    pub fn depth(&self) -> usize {
        fn below(nodes: &[BvhNode], at: usize) -> usize {
            let node = &nodes[at];
            if node.count > 0 {
                1
            } else {
                let first = node.first as usize;
                1 + below(nodes, first).max(below(nodes, first + 1))
            }
        }
        if self.nodes.is_empty() {
            0
        } else {
            below(&self.nodes, 0)
        }
    }

    /// The nodes as the shader reads them (`BvhNodes`, std430): per node two `vec4`, the low
    /// corner and the first triangle or child (its bits), the high corner and the count (its
    /// bits).
    #[must_use]
    pub fn gpu_nodes(&self) -> Vec<[f32; 8]> {
        (self.nodes.iter())
            .map(|n| {
                [
                    n.min.x,
                    n.min.y,
                    n.min.z,
                    f32::from_bits(n.first),
                    n.max.x,
                    n.max.y,
                    n.max.z,
                    f32::from_bits(n.count),
                ]
            })
            .collect()
    }

    /// The triangles as the shader reads them (`BvhTriangles`, std430): per triangle three
    /// `vec4`, a corner and its two edges from it.
    #[must_use]
    pub fn gpu_triangles(&self) -> Vec<[f32; 12]> {
        (self.triangles.iter())
            .map(|[a, b, c]| {
                let (e1, e2) = (*b - *a, *c - *a);
                [
                    a.x, a.y, a.z, 0.0, e1.x, e1.y, e1.z, 0.0, e2.x, e2.y, e2.z, 0.0,
                ]
            })
            .collect()
    }
}

/// Where the ray from `origin` (along `dir`, of inverse `inv`) enters `node`'s box before
/// `t_max`, infinity if it misses (the shader's `slab`).
fn slab(origin: Vec3, inv: Vec3, node: &BvhNode, t_max: f32) -> f32 {
    let t1 = (node.min - origin) * inv;
    let t2 = (node.max - origin) * inv;
    // `min`/`max` drop the NaN of 0 × ∞ (a ray in the plane of a face of the box).
    let near = t1.min(t2).max_element().max(0.0);
    let far = t1.max(t2).min_element().min(t_max);
    if near <= far { near } else { f32::INFINITY }
}

/// The distance along `dir` where the ray from `origin` meets `tri`, beyond a small start
/// (Möller–Trumbore, both faces; the shader's `hitTriangle`).
#[must_use]
pub fn ray_triangle(origin: Vec3, dir: Vec3, tri: &Triangle) -> Option<f32> {
    /// Below this the ray runs along the triangle's plane.
    const PARALLEL: f32 = 1e-9;
    /// Nearer than this is the face the ray leaves from.
    const START: f32 = 1e-4;
    let e1 = tri[1] - tri[0];
    let e2 = tri[2] - tri[0];
    let across = dir.cross(e2);
    let det = e1.dot(across);
    if det.abs() < PARALLEL {
        return None;
    }
    let inv = 1.0 / det;
    let from = origin - tri[0];
    let u = from.dot(across) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let up = from.cross(e1);
    let v = dir.dot(up) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(up) * inv;
    (t > START).then_some(t)
}

/// The box around `triangles`.
fn bounds<'t>(triangles: impl Iterator<Item = &'t Triangle>) -> (Vec3, Vec3) {
    triangles.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), t| {
        (
            lo.min(t[0]).min(t[1]).min(t[2]),
            hi.max(t[0]).max(t[1]).max(t[2]),
        )
    })
}

/// Half the surface of a box (the heuristic only compares them).
fn half_area(min: Vec3, max: Vec3) -> f32 {
    let e = (max - min).max(Vec3::ZERO);
    e.x * e.y + e.y * e.z + e.z * e.x
}

/// Reorders `slice` (indices into `triangles`) into two runs and gives the length of the first,
/// or `None` to keep it a leaf: binned surface area heuristic over the centroids, else halves
/// by the middle of the longest axis when the leaf would be too large.
fn split(
    slice: &mut [usize],
    triangles: &[Triangle],
    centroids: &[Vec3],
    min: Vec3,
    max: Vec3,
) -> Option<usize> {
    let n = slice.len();
    if n <= LEAF_SIZE / 2 {
        return None;
    }
    let (c_min, c_max) = slice
        .iter()
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), &i| {
            (lo.min(centroids[i]), hi.max(centroids[i]))
        });
    let extent = c_max - c_min;
    let leaf_cost = n as f32;
    let parent_area = half_area(min, max).max(1e-12);
    // (cost, axis, bins on the left).
    let mut best: Option<(f32, usize, usize)> = None;
    for axis in 0..3 {
        if extent[axis] <= 1e-9 {
            continue;
        }
        let scale = BINS as f32 / extent[axis];
        let bin_of =
            |i: usize| (((centroids[i][axis] - c_min[axis]) * scale) as usize).min(BINS - 1);
        let mut counts = [0usize; BINS];
        let mut boxes = [(Vec3::INFINITY, Vec3::NEG_INFINITY); BINS];
        for &i in slice.iter() {
            let b = bin_of(i);
            counts[b] += 1;
            let t = &triangles[i];
            boxes[b].0 = boxes[b].0.min(t[0]).min(t[1]).min(t[2]);
            boxes[b].1 = boxes[b].1.max(t[0]).max(t[1]).max(t[2]);
        }
        // Sweep from the right: the area and count of bins k.. for each k.
        let mut right = [(0.0f32, 0usize); BINS];
        let (mut lo, mut hi, mut c) = (Vec3::INFINITY, Vec3::NEG_INFINITY, 0);
        for k in (1..BINS).rev() {
            lo = lo.min(boxes[k].0);
            hi = hi.max(boxes[k].1);
            c += counts[k];
            right[k] = (half_area(lo, hi), c);
        }
        let (mut lo, mut hi, mut c) = (Vec3::INFINITY, Vec3::NEG_INFINITY, 0);
        for k in 1..BINS {
            lo = lo.min(boxes[k - 1].0);
            hi = hi.max(boxes[k - 1].1);
            c += counts[k - 1];
            let (r_area, r_count) = right[k];
            if c == 0 || r_count == 0 {
                continue;
            }
            let cost = TRAVERSAL_COST
                + (half_area(lo, hi) * c as f32 + r_area * r_count as f32) / parent_area;
            if best.is_none_or(|(b, _, _)| cost < b) {
                best = Some((cost, axis, k));
            }
        }
    }
    match best {
        Some((cost, axis, k)) if cost < leaf_cost || n > LEAF_SIZE => {
            let scale = BINS as f32 / extent[axis];
            let left = partition(slice, |i| {
                (((centroids[i][axis] - c_min[axis]) * scale) as usize).min(BINS - 1) < k
            });
            (left > 0 && left < n).then_some(left)
        }
        Some(_) => None,
        // Every centroid in one point: halve the list if it is too long for a leaf.
        None => (n > LEAF_SIZE).then_some(n / 2),
    }
}

/// Moves the indices `left` accepts first; gives how many.
fn partition(slice: &mut [usize], left: impl Fn(usize) -> bool) -> usize {
    let mut k = 0;
    for j in 0..slice.len() {
        if left(slice[j]) {
            slice.swap(k, j);
            k += 1;
        }
    }
    k
}

/// The still, opaque triangles of `scene` in the world, as the module's notes say: road and
/// decoration layers, without their colour-keyed and stippled faces.
#[must_use]
pub fn track_triangles(scene: &TrackScene) -> Vec<Triangle> {
    let see_through =
        |alpha: u8| alpha == 0 || alpha == KEYED_UNLIT_ALPHA || alpha == STIPPLE_ALPHA;
    let mut all = Vec::new();
    for layer in &scene.layers {
        if layer.kind == LayerKind::Mirror {
            continue;
        }
        let mesh = &layer.mesh;
        for corners in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = corners.map(|i| i as usize);
            if [a, b, c].iter().any(|&i| see_through(mesh.colors[i][3])) {
                continue;
            }
            all.push([mesh.positions[a], mesh.positions[b], mesh.positions[c]]);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic generator (no dependency for the tests).
    struct Lcg(u64);

    impl Lcg {
        fn unit(&mut self) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
        }

        fn point(&mut self, size: f32) -> Vec3 {
            Vec3::new(self.unit(), self.unit(), self.unit()) * size
        }
    }

    /// Small triangles scattered in a box of `size`, and a few long thin ones (as the road's).
    fn scattered(count: usize, size: f32) -> Vec<Triangle> {
        let mut rng = Lcg(7);
        (0..count)
            .map(|k| {
                let a = rng.point(size);
                let reach = if k % 10 == 0 { size * 0.3 } else { size * 0.03 };
                [
                    a,
                    a + rng.point(reach),
                    a + rng.point(reach) - Vec3::splat(reach / 2.0),
                ]
            })
            .collect()
    }

    fn brute_nearest(triangles: &[Triangle], origin: Vec3, dir: Vec3, t_max: f32) -> Option<f32> {
        (triangles.iter())
            .filter_map(|t| ray_triangle(origin, dir, t))
            .filter(|&t| t < t_max)
            .min_by(f32::total_cmp)
    }

    #[test]
    fn a_ray_meets_a_triangle_inside_and_not_outside() {
        let tri = [Vec3::ZERO, Vec3::X, Vec3::Z];
        let down = Vec3::NEG_Y;
        let t = ray_triangle(Vec3::new(0.25, 2.0, 0.25), down, &tri).unwrap();
        assert!((t - 2.0).abs() < 1e-6, "{t}");
        // From below as well: both faces.
        assert!(ray_triangle(Vec3::new(0.25, -1.0, 0.25), Vec3::Y, &tri).is_some());
        // Outside the edge u + v = 1, behind the origin, along the plane.
        assert_eq!(ray_triangle(Vec3::new(0.6, 2.0, 0.6), down, &tri), None);
        assert_eq!(
            ray_triangle(Vec3::new(0.25, 2.0, 0.25), Vec3::Y, &tri),
            None
        );
        assert_eq!(
            ray_triangle(Vec3::new(-1.0, 0.0, 0.25), Vec3::X, &tri),
            None
        );
        // A degenerate triangle is never hit.
        let flat = [Vec3::ZERO, Vec3::X, Vec3::X * 2.0];
        assert_eq!(ray_triangle(Vec3::new(0.5, 1.0, 0.0), down, &flat), None);
    }

    #[test]
    fn the_walk_finds_what_trying_every_triangle_finds() {
        let triangles = scattered(3000, 100.0);
        let bvh = Bvh::build(&triangles);
        assert_eq!(bvh.triangles().len(), triangles.len());
        assert!(bvh.depth() < BVH_STACK, "depth {}", bvh.depth());
        let mut rng = Lcg(99);
        let mut hits = 0;
        for _ in 0..2000 {
            let origin = rng.point(120.0) - Vec3::splat(10.0);
            let dir = (rng.point(2.0) - Vec3::ONE).normalize_or(Vec3::X);
            let t_max = 20.0 + rng.unit() * 150.0;
            let walked = bvh.nearest(origin, dir, t_max);
            let brute = brute_nearest(&triangles, origin, dir, t_max);
            match (walked, brute) {
                (Some(a), Some(b)) => {
                    hits += 1;
                    assert!((a - b).abs() < 1e-4, "{a} against {b}");
                }
                (None, None) => {}
                other => panic!("walk and brute force disagree: {other:?}"),
            }
            let to = origin + dir * t_max;
            assert_eq!(bvh.occluded(origin, to, 0.0), brute.is_some());
        }
        // Enough rays met something for the comparison to mean something.
        assert!(hits > 200, "{hits} hits");
    }

    #[test]
    fn a_wall_hides_a_lamp_and_the_lamp_s_own_ceiling_does_not() {
        // A floor at y 0, a ceiling at y 10, a wall at x 5 between them.
        let quad = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| [[a, b, c], [a, c, d]];
        let mut triangles = Vec::new();
        let s = 50.0;
        triangles.extend(quad(
            Vec3::new(-s, 0.0, -s),
            Vec3::new(s, 0.0, -s),
            Vec3::new(s, 0.0, s),
            Vec3::new(-s, 0.0, s),
        ));
        triangles.extend(quad(
            Vec3::new(-s, 10.0, -s),
            Vec3::new(s, 10.0, -s),
            Vec3::new(s, 10.0, s),
            Vec3::new(-s, 10.0, s),
        ));
        triangles.extend(quad(
            Vec3::new(5.0, 0.0, -s),
            Vec3::new(5.0, 10.0, -s),
            Vec3::new(5.0, 10.0, s),
            Vec3::new(5.0, 0.0, s),
        ));
        let bvh = Bvh::build(&triangles);
        // The lamp sits in the ceiling's plane.
        let lamp = Vec3::new(0.0, 10.0, 0.0);
        let floor_near = Vec3::new(2.0, 0.01, 0.0);
        let floor_beyond = Vec3::new(8.0, 0.01, 0.0);
        assert!(!bvh.occluded(floor_near, lamp, 0.25));
        assert!(bvh.occluded(floor_beyond, lamp, 0.25));
        // Without leaving out the lamp's end, its own ceiling would hide it.
        assert!(bvh.occluded(floor_near, lamp + Vec3::Y * 0.1, 0.0));
    }

    #[test]
    fn the_flat_arrays_keep_the_nodes_and_the_triangles() {
        let bvh = Bvh::build(&scattered(200, 10.0));
        let nodes = bvh.gpu_nodes();
        assert_eq!(nodes.len(), bvh.nodes().len());
        let root = bvh.nodes()[0];
        assert_eq!(nodes[0][3].to_bits(), root.first);
        assert_eq!(nodes[0][7].to_bits(), root.count);
        assert_eq!(root.count, 0, "200 triangles are split");
        let tris = bvh.gpu_triangles();
        let [a, b, c] = bvh.triangles()[5];
        let t = tris[5];
        assert_eq!(Vec3::new(t[0], t[1], t[2]), a);
        assert_eq!(Vec3::new(t[0] + t[4], t[1] + t[5], t[2] + t[6]), b);
        assert!((Vec3::new(t[0] + t[8], t[1] + t[9], t[2] + t[10]) - c).length() < 1e-4);
        // Every triangle is in exactly one leaf.
        let mut seen = vec![0; tris.len()];
        for node in bvh.nodes().iter().filter(|n| n.count > 0) {
            for k in node.first..node.first + node.count {
                seen[k as usize] += 1;
            }
        }
        assert!(seen.iter().all(|&s| s == 1));
    }

    #[test]
    fn a_hierarchy_of_nothing_or_of_one_point_holds() {
        let empty = Bvh::build(&[]);
        assert!(empty.is_empty());
        assert!(!empty.occluded(Vec3::ZERO, Vec3::ONE, 0.0));
        // Many triangles on the same centroid: split by halves, still walked.
        let tri = [Vec3::ZERO, Vec3::X, Vec3::Z];
        let same = Bvh::build(&[tri; 100]);
        assert!(same.depth() < BVH_STACK);
        assert!(same.occluded(Vec3::new(0.2, 1.0, 0.2), Vec3::new(0.2, -1.0, 0.2), 0.0));
    }
}
