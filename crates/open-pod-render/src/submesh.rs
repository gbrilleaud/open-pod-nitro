// SPDX-License-Identifier: GPL-3.0-or-later
//! A car's parts merged into one mesh, drawn by one call. All vertices stay on the GPU; the index
//! list selects the parts shown, so a damaged piece only changes that list.
//!
//! ```text
//! vertices  | hood intact | door intact | hood wrecked | door wrecked |
//! indices   | hood wrecked | door intact |
//! ```

use std::ops::Range;

use glam::Mat4;
use open_pod_mesh::{PartKind, ScenePart, TriMesh};

use crate::frustum::{BoundingSphere, Culling};

/// A part within the merged mesh, with its bounding sphere in model and in world space.
struct SubMesh {
    kind: PartKind,
    first_vertex: usize,
    /// Its triangles within [`SubMeshes::indices`].
    indices: Range<usize>,
    bounds: BoundingSphere,
    world_bounds: BoundingSphere,
    shown: bool,
}

/// The parts of a merged mesh.
pub(crate) struct SubMeshes {
    submeshes: Vec<SubMesh>,
    /// Every part's triangles.
    indices: Vec<u32>,
}

impl SubMeshes {
    /// Merges `parts`, which must move together; all are shown.
    pub(crate) fn merge(parts: &[&ScenePart]) -> (TriMesh, Self) {
        let mut merged = TriMesh::default();
        let mut submeshes = Vec::with_capacity(parts.len());
        for part in parts {
            let mesh = &part.mesh;
            let (first_vertex, first_index) = (merged.vertex_count(), merged.indices.len());
            merged.positions.extend_from_slice(&mesh.positions);
            merged.normals.extend_from_slice(&mesh.normals);
            merged.uvs.extend_from_slice(&mesh.uvs);
            merged.colors.extend_from_slice(&mesh.colors);
            (merged.indices).extend(mesh.indices.iter().map(|&i| first_vertex as u32 + i));

            let bounds = BoundingSphere::around(&mesh.positions);
            submeshes.push(SubMesh {
                kind: part.kind,
                first_vertex,
                indices: first_index..merged.indices.len(),
                bounds,
                world_bounds: bounds.moved(part.transform),
                shown: true,
            });
        }
        let indices = merged.indices.clone();
        (merged, Self { submeshes, indices })
    }

    /// Shows the parts `accepts` takes: the new index list, if they changed.
    pub(crate) fn select(&mut self, accepts: impl Fn(PartKind) -> bool) -> Option<Vec<u32>> {
        let mut changed = false;
        for submesh in &mut self.submeshes {
            let shown = accepts(submesh.kind);
            changed |= shown != submesh.shown;
            submesh.shown = shown;
        }
        changed.then(|| {
            (self.submeshes.iter().filter(|submesh| submesh.shown))
                .flat_map(|submesh| &self.indices[submesh.indices.clone()])
                .copied()
                .collect()
        })
    }

    /// Whether `culling` keeps any part shown.
    pub(crate) fn visible(&self, culling: Culling<'_>) -> bool {
        (self.submeshes.iter()).any(|submesh| submesh.shown && culling.keeps(submesh.world_bounds))
    }

    /// Moves the bounding spheres: `place` gives each part's transform.
    pub(crate) fn place(&mut self, place: impl Fn(PartKind) -> Mat4) {
        for submesh in &mut self.submeshes {
            submesh.world_bounds = submesh.bounds.moved(place(submesh.kind));
        }
    }

    /// A part's first vertex in the merged mesh.
    pub(crate) fn first_vertex(&self, kind: PartKind) -> Option<usize> {
        let submesh = self.submeshes.iter().find(|submesh| submesh.kind == kind)?;
        Some(submesh.first_vertex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec2, Vec3};
    use open_pod_mesh::Detail;
    use raylib::prelude::{Camera3D, Vector3};

    use crate::Frustum;

    const LEFT: PartKind = PartKind::Lod(Detail::Lod1);
    const RIGHT: PartKind = PartKind::Lod(Detail::Lod2);

    /// A triangle around `x`.
    fn part(kind: PartKind, x: f32) -> ScenePart {
        let corners = [Vec3::NEG_X, Vec3::X, Vec3::Y];
        ScenePart {
            kind,
            transform: Mat4::IDENTITY,
            mesh: TriMesh {
                positions: corners.map(|p| p + Vec3::X * x).to_vec(),
                normals: vec![Vec3::Z; 3],
                uvs: vec![Vec2::ZERO; 3],
                colors: vec![[255; 4]; 3],
                indices: vec![0, 1, 2],
            },
        }
    }

    fn merged() -> (TriMesh, SubMeshes) {
        SubMeshes::merge(&[&part(LEFT, -50.0), &part(RIGHT, 50.0)])
    }

    #[test]
    fn a_merged_mesh_holds_every_part() {
        let (mesh, submeshes) = merged();
        assert_eq!(mesh.vertex_count(), 6);
        assert_eq!(mesh.indices, [0, 1, 2, 3, 4, 5]);
        assert_eq!(submeshes.first_vertex(RIGHT), Some(3));
    }

    #[test]
    fn the_index_list_changes_only_with_the_parts_shown() {
        let (_, mut submeshes) = merged();
        assert_eq!(submeshes.select(|_| true), None);
        assert_eq!(submeshes.select(|k| k == RIGHT), Some(vec![3, 4, 5]));
        assert_eq!(submeshes.select(|k| k == RIGHT), None);
        assert_eq!(submeshes.select(|k| k == LEFT), Some(vec![0, 1, 2]));
        assert_eq!(submeshes.select(|_| false), Some(Vec::new()));
    }

    /// Only the right part is in the picture.
    #[test]
    fn a_merged_mesh_is_visible_by_a_part_shown_in_the_frustum() {
        let camera = Camera3D::perspective(
            Vector3::new(50.0, 0.0, 10.0),
            Vector3::new(50.0, 0.0, 0.0),
            Vector3::new(0.0, 1.0, 0.0),
            60.0,
        );
        let frustum = Frustum::new(&camera, 1.0);
        let culling = Culling::Frustum(&frustum);
        let (_, mut submeshes) = merged();
        assert!(submeshes.visible(culling));

        submeshes.select(|k| k == LEFT);
        assert!(!submeshes.visible(culling));
        submeshes.place(|_| Mat4::from_translation(Vec3::X * 100.0));
        assert!(submeshes.visible(culling));

        submeshes.select(|_| false);
        assert!(!submeshes.visible(Culling::Off));
    }
}
