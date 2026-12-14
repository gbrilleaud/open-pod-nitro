// SPDX-License-Identifier: GPL-3.0-or-later
//! `export-mesh` and `split-atlas`: a car or a stretch of track as a Wavefront OBJ whose texture
//! coordinates point into one picture of its chapter's pages laid out in a grid, for tools that
//! paint a model in 3D (Blender with a projection add-on); then that painted picture cut back
//! into the pages `assemble --from` reads.
//!
//! The game's faces address texels of a 256 × 256 page whatever the stored size, at texel
//! centres (`TextureAtlas::uv`). The meshes come from `open_pod_mesh`'s scenes, so their texture
//! coordinates are the renderer's, into the pages stacked vertically. Here each page gets a cell
//! of a grid that is as square as possible (a 3D tool bakes into one square-ish image) and the
//! coordinates are moved into that cell. Faces that share texels (a car's two sides drawn with
//! one picture, a road tile repeated along the track) still share them: whatever is baked last
//! wins there. `mesh.toml` says how many texels of each page are painted more than once.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use glam::{Mat4, Vec2, Vec3};
use open_pod_mesh::{RgbaImage, TextureAtlas, TriMesh};
use open_pod_nitro::hd_generate::page_image;
use open_pod_nitro::png_io::{read_png, write_png};
use open_pod_nitro::texture_pack::smooth_enlarge;
use serde::{Deserialize, Serialize};

/// The layout file written beside the mesh, read back by `split-atlas`.
pub(crate) const LAYOUT: &str = "mesh.toml";
/// The material of textured faces.
const TEXTURED: &str = "pod_pages";
/// The material of faces drawn in a plain colour (no page).
const PLAIN: &str = "pod_plain";

/// The pages of a chapter in a grid of cells of `size` texels, row by row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Grid {
    pub(crate) pages: usize,
    pub(crate) size: usize,
    pub(crate) cols: usize,
    pub(crate) rows: usize,
}

impl Grid {
    /// The squarest grid that holds `pages` cells.
    pub(crate) fn new(pages: usize, size: usize) -> Self {
        let pages = pages.max(1);
        let cols = (1..=pages).find(|c| c * c >= pages).unwrap_or(pages);
        Self {
            pages,
            size,
            cols,
            rows: pages.div_ceil(cols),
        }
    }

    /// Width and height of the grid's picture at `scale`.
    pub(crate) fn picture_size(&self, scale: usize) -> (usize, usize) {
        (self.cols * self.size * scale, self.rows * self.size * scale)
    }

    /// OBJ texture coordinates (v up) of the point at `[u, v]` within `page` (0..1, v down).
    pub(crate) fn uv(&self, page: usize, [u, v]: [f32; 2]) -> [f32; 2] {
        let (col, row) = (page % self.cols, page / self.cols);
        [
            (col as f32 + u) / self.cols as f32,
            1.0 - (row as f32 + v) / self.rows as f32,
        ]
    }

    /// The game's pages laid out in the grid; empty cells black.
    pub(crate) fn picture(&self, atlas: &TextureAtlas) -> RgbaImage {
        let (w, h) = self.picture_size(1);
        let mut out = RgbaImage::filled(w, h, [0, 0, 0, 255]);
        for page in 0..atlas.page_count().min(self.pages) {
            let texels = page_image(atlas, page);
            let (x0, y0) = (
                (page % self.cols) * self.size,
                (page / self.cols) * self.size,
            );
            for y in 0..self.size {
                for x in 0..self.size {
                    out.row_mut(y0 + y)[x0 + x] = texels.get(x, y);
                }
            }
        }
        out
    }
}

/// The page and the place within it (0..1, v down) of a renderer texture coordinate into the
/// stacked `atlas`, or `None` for the white strip of untextured faces.
pub(crate) fn page_of(atlas: &TextureAtlas, uv: Vec2) -> Option<(usize, [f32; 2])> {
    let size = atlas.image().width() as f32;
    let y = uv.y * atlas.image().height() as f32;
    let page = (y / size).floor();
    if page < 0.0 || page as usize >= atlas.page_count() {
        return None;
    }
    Some((page as usize, [uv.x, y / size - page]))
}

/// A page and a place within it (0..1, v down).
type PagePoint = (usize, [f32; 2]);

/// A page and a triangle's corners on it, sorted, in quarter texels of a 256 page.
type TexelKey = (usize, [[i32; 2]; 3]);

/// One object of the OBJ: a scene's mesh placed by `transform`.
pub(crate) struct Part<'a> {
    pub(crate) name: String,
    pub(crate) mesh: &'a TriMesh,
    pub(crate) transform: Mat4,
}

/// Texels of a page that the mesh paints, and those it paints more than once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PageUse {
    pub(crate) page: usize,
    pub(crate) covered: usize,
    pub(crate) shared: usize,
    /// Of those, the texels still painted more than once by the faces that are baked (once
    /// the `_shared` objects are left out): faces that overlap without matching exactly.
    #[serde(default)]
    pub(crate) shared_baked: usize,
}

/// Counts how often each texel centre of each page falls in a textured triangle.
struct Coverage {
    size: usize,
    counts: Vec<Vec<u16>>,
}

impl Coverage {
    fn new(pages: usize, size: usize) -> Self {
        Self {
            size,
            counts: vec![vec![0; size * size]; pages],
        }
    }

    /// Adds a triangle given in page coordinates (0..1). Texel centres on an edge count for one
    /// triangle only (top-left rule), so the two halves of a quad do not overlap.
    fn add(&mut self, page: usize, corners: [[f32; 2]; 3]) {
        let texels = self.size as f32;
        let [first, mut second, mut third] =
            corners.map(|[u, v]| Vec2::new(u * texels, v * texels));
        let area = (second - first).perp_dot(third - first);
        if area.abs() < 1e-6 {
            return;
        }
        // One winding for every triangle makes every edge function positive inside.
        if area < 0.0 {
            std::mem::swap(&mut second, &mut third);
        }
        let lo = first.min(second).min(third).max(Vec2::ZERO);
        let hi = first.max(second).max(third).min(Vec2::splat(texels));
        let edges = [(first, second), (second, third), (third, first)];
        // An edge is "top" (horizontal, going right) or "left" (going up, y decreasing).
        let top_left = |(from, to): (Vec2, Vec2)| {
            let along = to - from;
            (along.y == 0.0 && along.x > 0.0) || along.y < 0.0
        };
        let counts = &mut self.counts[page];
        for row in lo.y.floor() as usize..(hi.y.ceil() as usize).min(self.size) {
            for col in lo.x.floor() as usize..(hi.x.ceil() as usize).min(self.size) {
                let centre = Vec2::new(col as f32 + 0.5, row as f32 + 0.5);
                let inside = edges.iter().all(|&(from, to)| {
                    let side = (to - from).perp_dot(centre - from);
                    side > 0.0 || (side == 0.0 && top_left((from, to)))
                });
                if inside {
                    let count = &mut counts[row * self.size + col];
                    *count = count.saturating_add(1);
                }
            }
        }
    }

    fn uses(&self) -> Vec<PageUse> {
        (self.counts.iter().enumerate())
            .map(|(page, counts)| PageUse {
                page,
                covered: counts.iter().filter(|&&n| n > 0).count(),
                shared: counts.iter().filter(|&&n| n > 1).count(),
                shared_baked: 0,
            })
            .collect()
    }
}

/// A triangle of a part, placed: its corners and, if textured, its page.
struct Triangle {
    part: usize,
    corners: [(Vec3, Option<PagePoint>); 3],
    page: Option<usize>,
}

impl Triangle {
    /// Its texels, whatever the order of its corners: triangles of equal keys paint the same
    /// texels. Quarter-texel precision of a 256 page.
    fn key(&self) -> Option<TexelKey> {
        let page = self.page?;
        let mut corners = self.corners.map(|(_, at)| {
            let [u, v] = at.map_or([0.0; 2], |(_, inside)| inside);
            [(u * 1024.0).round() as i32, (v * 1024.0).round() as i32]
        });
        corners.sort_unstable();
        Some((page, corners))
    }

    fn area(&self) -> f32 {
        let [a, b, c] = self.corners.map(|(p, _)| p);
        (b - a).cross(c - a).length()
    }
}

/// The placed triangles of `parts`.
fn triangles(parts: &[Part<'_>], atlas: &TextureAtlas, grid: Grid) -> Vec<Triangle> {
    let mut out = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        for tri in part.mesh.indices.as_chunks::<3>().0 {
            let corners = tri.map(|i| {
                let i = i as usize;
                let at = part.transform.transform_point3(part.mesh.positions[i]);
                (at, page_of(atlas, part.mesh.uvs[i]))
            });
            // A textured triangle has its three corners on one page.
            let pages = corners.map(|(_, at)| at.map(|(page, _)| page));
            let page = match pages {
                [Some(first), Some(second), Some(third)]
                    if first == second && second == third && first < grid.pages =>
                {
                    Some(first)
                }
                _ => None,
            };
            out.push(Triangle {
                part: index,
                corners,
                page,
            });
        }
    }
    out
}

/// The OBJ text of `parts` with texture coordinates into `grid`, and how it uses the pages.
///
/// Positions are welded (one `v` per distinct point) so the 3D tool sees connected surfaces;
/// texture coordinates are welded too. Untextured faces get [`PLAIN`]. Of the triangles that
/// paint exactly the same texels, the largest stays in its part; the others go to the part's
/// `_shared` object, which the 3D tool shows and projects onto but leaves out of the bake, so
/// each picture is baked from one place only.
pub(crate) fn obj(
    parts: &[Part<'_>],
    atlas: &TextureAtlas,
    grid: Grid,
    mtl: &str,
) -> (String, Vec<PageUse>) {
    let all = triangles(parts, atlas, grid);
    // The largest triangle of each set that paints the same texels.
    let mut owners: HashMap<TexelKey, (f32, usize)> = HashMap::new();
    for (index, tri) in all.iter().enumerate() {
        if let Some(key) = tri.key() {
            let area = tri.area();
            let owner = owners.entry(key).or_insert((area, index));
            if area > owner.0 {
                *owner = (area, index);
            }
        }
    }
    let baked = |index: usize| (all[index].key()).is_none_or(|key| owners[&key].1 == index);

    let mut out = format!("# Open-Pod Nitro export-mesh: usage local uniquement.\nmtllib {mtl}\n");
    let mut body = String::new();
    let mut positions: HashMap<[u32; 3], usize> = HashMap::new();
    let mut uvs: HashMap<[u32; 2], usize> = HashMap::new();
    let mut coverage = Coverage::new(grid.pages, grid.size);
    let mut baked_coverage = Coverage::new(grid.pages, grid.size);
    for (index, part) in parts.iter().enumerate() {
        for shared in [false, true] {
            let mine: Vec<usize> = (0..all.len())
                .filter(|&k| all[k].part == index && baked(k) != shared)
                .collect();
            if mine.is_empty() {
                continue;
            }
            let suffix = if shared { "_shared" } else { "" };
            let _ = writeln!(body, "o {}{suffix}", part.name);
            let mut material = "";
            for k in mine {
                let tri = &all[k];
                let wanted = if tri.page.is_some() { TEXTURED } else { PLAIN };
                if wanted != material {
                    material = wanted;
                    let _ = writeln!(body, "usemtl {material}");
                }
                let mut face = String::from("f");
                for (at, inside) in &tri.corners {
                    let next = positions.len() + 1;
                    let v = *positions
                        .entry(at.to_array().map(f32::to_bits))
                        .or_insert_with(|| {
                            let _ = writeln!(out, "v {} {} {}", at.x, at.y, at.z);
                            next
                        });
                    match (tri.page, inside) {
                        (Some(page), Some((_, inside))) => {
                            let [u, w] = grid.uv(page, *inside);
                            let next = uvs.len() + 1;
                            let t = *uvs.entry([u.to_bits(), w.to_bits()]).or_insert_with(|| {
                                let _ = writeln!(out, "vt {u} {w}");
                                next
                            });
                            let _ = write!(face, " {v}/{t}");
                        }
                        _ => {
                            let _ = write!(face, " {v}");
                        }
                    }
                }
                if let Some(page) = tri.page {
                    let corners = tri.corners.map(|(_, at)| at.expect("textured").1);
                    coverage.add(page, corners);
                    if !shared {
                        baked_coverage.add(page, corners);
                    }
                }
                body.push_str(&face);
                body.push('\n');
            }
        }
    }
    out.push_str(&body);
    let uses = (coverage.uses().into_iter())
        .zip(baked_coverage.uses())
        .map(|(all, baked)| PageUse {
            shared_baked: baked.shared,
            ..all
        })
        .collect();
    (out, uses)
}

/// `base` with the textured triangles of `parts` drawn over it in white, at their place in the
/// grid: which texels the mesh paints, and where faces share them.
pub(crate) fn uv_wire(
    parts: &[Part<'_>],
    atlas: &TextureAtlas,
    grid: Grid,
    base: &RgbaImage,
) -> RgbaImage {
    let mut out = base.clone();
    let (width, height) = (out.width() as f32, out.height() as f32);
    for part in parts {
        for tri in part.mesh.indices.as_chunks::<3>().0 {
            let at = tri.map(|i| page_of(atlas, part.mesh.uvs[i as usize]));
            let [
                Some((page, first)),
                Some((page_b, second)),
                Some((page_c, third)),
            ] = at
            else {
                continue;
            };
            if page != page_b || page != page_c || page >= grid.pages {
                continue;
            }
            let ends = [first, second, third].map(|inside| {
                let [across, up] = grid.uv(page, inside);
                Vec2::new(across * width, (1.0 - up) * height)
            });
            for k in 0..3 {
                line(&mut out, ends[k], ends[(k + 1) % 3]);
            }
        }
    }
    out
}

/// A white line from `from` to `to`, in pixels.
fn line(image: &mut RgbaImage, from: Vec2, to: Vec2) {
    let steps = (to - from).abs().max_element().ceil().max(1.0) as usize;
    for step in 0..=steps {
        let at = from.lerp(to, step as f32 / steps as f32);
        let (col, row) = (at.x.floor(), at.y.floor());
        if col >= 0.0 && row >= 0.0 {
            let (col, row) = (col as usize, row as usize);
            if col < image.width() && row < image.height() {
                image.row_mut(row)[col] = [255, 255, 255, 255];
            }
        }
    }
}

/// The MTL beside the OBJ: the grid picture on the textured faces.
pub(crate) fn mtl(picture: &str) -> String {
    format!(
        "# Open-Pod Nitro export-mesh\nnewmtl {TEXTURED}\nKd 1 1 1\nmap_Kd {picture}\n\n\
         newmtl {PLAIN}\nKd 0.5 0.5 0.5\n"
    )
}

/// `mesh.toml`: what `split-atlas` needs to cut a baked picture back into pages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Layout {
    /// `car` or `track`.
    pub(crate) kind: String,
    /// The car's or the track's file name.
    pub(crate) source: String,
    /// The track's atlas number (`catalog`), 0 for a car.
    pub(crate) atlas: usize,
    /// The texture chapter's name.
    pub(crate) chapter: String,
    /// Route sectors exported, empty for all.
    #[serde(default)]
    pub(crate) sectors: Vec<usize>,
    pub(crate) obj: PathBuf,
    /// The game's pages in the grid.
    pub(crate) picture: PathBuf,
    /// The same enlarged ×`bake_scale`, to bake into.
    pub(crate) bake_picture: PathBuf,
    pub(crate) bake_scale: usize,
    pub(crate) grid: Grid,
    #[serde(rename = "page")]
    pub(crate) pages: Vec<PageUse>,
}

/// Writes the OBJ, the MTL, the grid pictures and `mesh.toml` into `out`.
pub(crate) fn write_export(
    out: &Path,
    mut layout: Layout,
    parts: &[Part<'_>],
    atlas: &TextureAtlas,
) -> Result<Layout> {
    std::fs::create_dir_all(out).with_context(|| format!("creating {}", out.display()))?;
    let stem = open_pod_nitro::hd_generate::file_stem(&layout.source);
    let grid = layout.grid;
    let picture = grid.picture(atlas);
    layout.picture = PathBuf::from(format!("{stem}_pages.png"));
    layout.bake_picture = PathBuf::from(format!("{stem}_pages_x{}.png", layout.bake_scale));
    layout.obj = PathBuf::from(format!("{stem}.obj"));
    let mtl_name = format!("{stem}.mtl");
    write_png(&out.join(&layout.picture), &picture)?;
    let bake = smooth_enlarge(&picture, layout.bake_scale);
    write_png(&out.join(&layout.bake_picture), &bake)?;
    write_png(
        &out.join(format!("{stem}_uv.png")),
        &uv_wire(parts, atlas, grid, &bake),
    )?;
    let (text, uses) = obj(parts, atlas, grid, &mtl_name);
    std::fs::write(out.join(&layout.obj), text)?;
    std::fs::write(out.join(&mtl_name), mtl(&layout.picture.to_string_lossy()))?;
    layout.pages = uses;
    std::fs::write(out.join(LAYOUT), toml::to_string(&layout)?)?;
    Ok(layout)
}

/// The colour of `image` around the point `(x, y)` (pixel units) averaged over a box of
/// `(w, h)` pixels, at least the four nearest pixels blended.
fn sample(image: &RgbaImage, at: Vec2, footprint: Vec2) -> [u8; 4] {
    let (width, height) = (image.width() as i64, image.height() as i64);
    let clamp = |value: i64, size: i64| value.clamp(0, size - 1) as usize;
    if footprint.x <= 1.0 && footprint.y <= 1.0 {
        // Bilinear between the four nearest pixel centres.
        let from = at - Vec2::splat(0.5);
        let base = from.floor();
        let frac = from - base;
        let mut acc = [0.0f32; 4];
        for (dx, dy, weight) in [
            (0, 0, (1.0 - frac.x) * (1.0 - frac.y)),
            (1, 0, frac.x * (1.0 - frac.y)),
            (0, 1, (1.0 - frac.x) * frac.y),
            (1, 1, frac.x * frac.y),
        ] {
            let texel = image.get(
                clamp(base.x as i64 + dx, width),
                clamp(base.y as i64 + dy, height),
            );
            for (sum, channel) in acc.iter_mut().zip(texel) {
                *sum += weight * f32::from(channel);
            }
        }
        return acc.map(|sum| sum.round().clamp(0.0, 255.0) as u8);
    }
    // Box average of the pixels whose centres fall in the footprint.
    let lo = (at - footprint / 2.0).round();
    let hi = (at + footprint / 2.0).round();
    let (x0, y0) = (lo.x as i64, lo.y as i64);
    let (x1, y1) = ((hi.x as i64).max(x0 + 1), (hi.y as i64).max(y0 + 1));
    let mut acc = [0u64; 4];
    let mut count = 0u64;
    for row in y0..y1 {
        for col in x0..x1 {
            let texel = image.get(clamp(col, width), clamp(row, height));
            for (sum, channel) in acc.iter_mut().zip(texel) {
                *sum += u64::from(channel);
            }
            count += 1;
        }
    }
    acc.map(|sum| ((sum + count / 2) / count) as u8)
}

/// Page `page`'s cell of a grid picture, resampled to `target` texels square.
pub(crate) fn cut(picture: &RgbaImage, grid: Grid, page: usize, target: usize) -> RgbaImage {
    let cell_w = picture.width() as f32 / grid.cols as f32;
    let cell_h = picture.height() as f32 / grid.rows as f32;
    let (x0, y0) = (
        (page % grid.cols) as f32 * cell_w,
        (page / grid.cols) as f32 * cell_h,
    );
    let (sx, sy) = (cell_w / target as f32, cell_h / target as f32);
    let mut out = RgbaImage::filled(target, target, [0; 4]);
    for y in 0..target {
        let row = out.row_mut(y);
        for (x, dst) in row.iter_mut().enumerate() {
            let at = Vec2::new(x0 + (x as f32 + 0.5) * sx, y0 + (y as f32 + 0.5) * sy);
            *dst = sample(picture, at, Vec2::new(sx, sy));
        }
    }
    out
}

/// `split-atlas`: the baked `image` cut into `NN.png` pages of `size × scale` texels in `out`,
/// for `assemble --from`. Only the pages the mesh paints, unless `all`.
pub(crate) fn split(
    layout: &Layout,
    image: &Path,
    scale: usize,
    all: bool,
    out: &Path,
) -> Result<usize> {
    if !(scale.is_power_of_two() && (2..=8).contains(&scale)) {
        bail!("--scale {scale}: 2, 4 or 8, as assemble reads");
    }
    let picture = read_png(image).with_context(|| format!("reading {}", image.display()))?;
    let grid = layout.grid;
    let (w, h) = grid.picture_size(1);
    let (ratio_w, ratio_h) = (
        picture.width() as f32 / w as f32,
        picture.height() as f32 / h as f32,
    );
    if (ratio_w - ratio_h).abs() > 0.01 * ratio_w.max(ratio_h) {
        log::warn!(
            "{}: {}×{} is not in the grid's proportions {w}×{h}; each cell is stretched",
            image.display(),
            picture.width(),
            picture.height()
        );
    }
    std::fs::create_dir_all(out).with_context(|| format!("creating {}", out.display()))?;
    let mut written = 0;
    for page in 0..grid.pages {
        let painted = (layout.pages.iter()).any(|u| u.page == page && u.covered > 0);
        if !all && !painted {
            continue;
        }
        let file = out.join(format!("{page:02}.png"));
        write_png(&file, &cut(&picture, grid, page, grid.size * scale))?;
        written += 1;
    }
    Ok(written)
}

/// Reads `mesh.toml`, given as the file or its folder.
pub(crate) fn read_layout(path: &Path) -> Result<Layout> {
    let file = if path.is_dir() {
        path.join(LAYOUT)
    } else {
        path.to_owned()
    };
    let text =
        std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    toml::from_str(&text).with_context(|| format!("reading {}", file.display()))
}

/// Parses `3`, `10-25` into the sectors they name.
pub(crate) fn parse_sectors(items: &[String]) -> Result<Vec<usize>> {
    let mut out = Vec::new();
    for item in items {
        let number = |s: &str| {
            (s.trim().parse::<usize>()).with_context(|| format!("--sectors {item}: not a number"))
        };
        match item.split_once('-') {
            Some((a, b)) => {
                let (a, b) = (number(a)?, number(b)?);
                if a > b {
                    bail!("--sectors {item}: the first is past the last");
                }
                out.extend(a..=b);
            }
            None => out.push(number(item)?),
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use open_pod_formats::common::{ColorFormat, TextureChapter};

    use super::*;

    /// A chapter of `pages` RGB565 pages of `size` texels, page `p` all of value `p + 1`.
    fn chapter(pages: usize, size: usize) -> TextureChapter {
        TextureChapter {
            regions: vec![Vec::new(); pages],
            format: ColorFormat::Rgb565,
            page_size: size,
            pages: (0..pages)
                .map(|p| (((p as u16 + 1) * 0x0841).to_le_bytes()).repeat(size * size))
                .collect(),
        }
    }

    #[test]
    fn grids_are_as_square_as_possible() {
        assert_eq!((Grid::new(1, 8).cols, Grid::new(1, 8).rows), (1, 1));
        assert_eq!((Grid::new(8, 8).cols, Grid::new(8, 8).rows), (3, 3));
        assert_eq!((Grid::new(9, 8).cols, Grid::new(9, 8).rows), (3, 3));
        assert_eq!((Grid::new(10, 8).cols, Grid::new(10, 8).rows), (4, 3));
        assert_eq!(Grid::new(10, 128).picture_size(4), (2048, 1536));
    }

    #[test]
    fn texture_coordinates_move_from_the_stack_into_the_grid() {
        let atlas = TextureAtlas::from_chapter(Some(&chapter(5, 128)));
        let grid = Grid::new(5, 128);
        // Texel (64, 32) of page 4, at its centre, as the renderer addresses it.
        let uv = atlas.uv(4, [128, 64]).expect("page 4");
        let (page, inside) = page_of(&atlas, uv).expect("textured");
        assert_eq!(page, 4);
        assert!((inside[0] - 128.5 / 256.0).abs() < 1e-5);
        assert!((inside[1] - 64.5 / 256.0).abs() < 1e-4);
        // Page 4 is the second row's second cell of a 3 × 2 grid.
        let [u, v] = grid.uv(page, inside);
        assert!((u - (1.0 + 128.5 / 256.0) / 3.0).abs() < 1e-5);
        assert!((v - (1.0 - f32::midpoint(1.0, 64.5 / 256.0))).abs() < 1e-4);
        assert_eq!(page_of(&atlas, atlas.white_uv()), None);
    }

    #[test]
    fn the_grid_picture_holds_every_page_in_its_cell() {
        let atlas = TextureAtlas::from_chapter(Some(&chapter(5, 4)));
        let grid = Grid::new(5, 4);
        let picture = grid.picture(&atlas);
        for page in 0..5 {
            let cell = cut(&picture, grid, page, 4);
            assert_eq!(cell, page_image(&atlas, page), "page {page}");
        }
        // The sixth cell is empty, black.
        assert_eq!(picture.get(9, 5), [0, 0, 0, 255]);
    }

    #[test]
    fn cutting_resamples_a_bake_of_any_size() {
        let atlas = TextureAtlas::from_chapter(Some(&chapter(4, 4)));
        let grid = Grid::new(4, 4);
        let base = grid.picture(&atlas);
        // A bake ×4 then a bake of an odd size: each cell's flat colour survives.
        for picture in [smooth_enlarge(&base, 4), smooth_enlarge(&base, 3)] {
            for page in 0..4 {
                let want = page_image(&atlas, page).get(0, 0);
                let cell = cut(&picture, grid, page, 16);
                assert_eq!((cell.width(), cell.height()), (16, 16));
                assert_eq!(cell.get(8, 8), want, "page {page}");
            }
        }
    }

    /// A quad of two triangles on page 0, its corners at texels `(a..=b)²`.
    fn quad(atlas: &TextureAtlas, a: u32, b: u32, z: f32) -> TriMesh {
        let corners = [[a, a], [b, a], [b, b], [a, b]];
        TriMesh {
            positions: (corners.iter())
                .map(|&[x, y]| Vec3::new(x as f32, y as f32, z))
                .collect(),
            normals: vec![Vec3::Z; 4],
            uvs: corners.iter().map(|&t| atlas.uv(0, t).unwrap()).collect(),
            colors: vec![[255; 4]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
        }
    }

    #[test]
    fn the_obj_welds_points_and_counts_shared_texels() {
        let atlas = TextureAtlas::from_chapter(Some(&chapter(2, 256)));
        let grid = Grid::new(2, 256);
        let near = quad(&atlas, 0, 127, 0.0);
        let far = quad(&atlas, 64, 127, 1.0);
        let mut plain = quad(&atlas, 0, 1, 2.0);
        plain.uvs = vec![atlas.white_uv(); 4];
        let parts = [
            Part {
                name: "near".into(),
                mesh: &near,
                transform: Mat4::IDENTITY,
            },
            Part {
                name: "far".into(),
                mesh: &far,
                transform: Mat4::IDENTITY,
            },
            Part {
                name: "plain".into(),
                mesh: &plain,
                transform: Mat4::IDENTITY,
            },
        ];
        let (text, uses) = obj(&parts, &atlas, grid, "x.mtl");
        let count = |prefix: &str| text.lines().filter(|l| l.starts_with(prefix)).count();
        // Each quad's four corners once (the two triangles share two of them).
        assert_eq!(count("v "), 12);
        assert_eq!(count("f "), 6);
        assert!(text.contains(&format!("usemtl {PLAIN}")));
        // The near quad covers the texel centres 0.5..=127.5 of a 256-wide page: 127² texels
        // once its edges are shared out, and the far one a quarter of that again.
        assert_eq!(uses[0].covered, 127 * 127);
        assert_eq!(uses[0].shared, 63 * 63);
        // They overlap without matching: both are baked.
        assert_eq!(uses[0].shared_baked, 63 * 63);
        assert!(!text.contains("_shared"));
        assert_eq!(uses[1], PageUse::default_for(1));
    }

    #[test]
    fn the_wire_picture_outlines_the_textured_triangles() {
        let atlas = TextureAtlas::from_chapter(Some(&chapter(2, 4)));
        let grid = Grid::new(2, 4);
        let near = quad(&atlas, 0, 127, 0.0);
        let parts = [Part {
            name: "near".into(),
            mesh: &near,
            transform: Mat4::IDENTITY,
        }];
        let base = smooth_enlarge(&grid.picture(&atlas), 4);
        let wire = uv_wire(&parts, &atlas, grid, &base);
        // The quad spans the first half of page 0's cell (16 × 16 pixels): its corner at
        // texel 0 is drawn, the second page's cell is untouched.
        assert_eq!(wire.get(0, 0), [255; 4]);
        assert_eq!(wire.get(7, 0), [255; 4]);
        assert_eq!(wire.get(9, 0), base.get(9, 0));
        assert_eq!(wire.get(12, 12), base.get(12, 12));
        assert_eq!(wire.get(24, 8), base.get(24, 8));
    }

    impl PageUse {
        fn default_for(page: usize) -> Self {
            Self {
                page,
                ..Self::default()
            }
        }
    }

    #[test]
    fn of_faces_painting_the_same_texels_only_the_largest_is_baked() {
        let atlas = TextureAtlas::from_chapter(Some(&chapter(1, 256)));
        let grid = Grid::new(1, 256);
        let big = quad(&atlas, 0, 127, 0.0);
        // The same texels on a quad a tenth the size, elsewhere.
        let mut small = big.clone();
        for at in &mut small.positions {
            *at = *at * 0.1 + Vec3::new(0.0, 0.0, 5.0);
        }
        let parts = [
            Part {
                name: "small".into(),
                mesh: &small,
                transform: Mat4::IDENTITY,
            },
            Part {
                name: "big".into(),
                mesh: &big,
                transform: Mat4::IDENTITY,
            },
        ];
        let (text, uses) = obj(&parts, &atlas, grid, "x.mtl");
        let objects: Vec<_> = text.lines().filter(|l| l.starts_with("o ")).collect();
        assert_eq!(objects, ["o small_shared", "o big"]);
        assert_eq!(uses[0].shared, 127 * 127);
        assert_eq!(uses[0].shared_baked, 0);
    }

    #[test]
    fn sectors_are_numbers_and_ranges() {
        let items = ["3".to_owned(), "10-12".to_owned(), "11".to_owned()];
        assert_eq!(parse_sectors(&items).unwrap(), vec![3, 10, 11, 12]);
        assert!(parse_sectors(&["5-2".to_owned()]).is_err());
        assert!(parse_sectors(&["x".to_owned()]).is_err());
    }

    #[test]
    fn the_layout_reads_back() {
        let layout = Layout {
            kind: "car".into(),
            source: "AV1".into(),
            atlas: 0,
            chapter: "AV1".into(),
            sectors: Vec::new(),
            obj: "av1.obj".into(),
            picture: "av1_pages.png".into(),
            bake_picture: "av1_pages_x4.png".into(),
            bake_scale: 4,
            grid: Grid::new(8, 128),
            pages: vec![PageUse {
                page: 0,
                covered: 10,
                shared: 2,
                shared_baked: 1,
            }],
        };
        let text = toml::to_string(&layout).unwrap();
        assert_eq!(toml::from_str::<Layout>(&text).unwrap(), layout);
    }
}
