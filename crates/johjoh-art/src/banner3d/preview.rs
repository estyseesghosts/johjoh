//! A CPU preview of a banner scene as the HOME Menu frames it: its camera
//! (0, 1, 44.786) looking down -Z, 30 degree vertical field of view, 400x240,
//! the whole model turning once every `spin_seconds`, screen-facing cards.
//! For checking a scene on a PC; it is not the 3DS's renderer.

use super::linalg::{self, M4};
use super::scene::{AlphaMode, Attr, AttrData, Path, Scene};
use crate::Rgba8Image;

pub const W: u32 = 400;
pub const H: u32 = 240;
const CAM: [f64; 3] = [0.0, 1.0, 44.786];
// the banner camera's own value (pycgfx banner-camera.gltf), not exactly pi/6
#[allow(clippy::approx_constant)]
const YFOV: f64 = 0.523599;

fn quat_m4(q: [f64; 4]) -> M4 {
    let r = linalg::quat_matrix(&q);
    linalg::trs(None, Some(&r), None)
}

fn sample(c: &super::scene::Channel, t: f64) -> Vec<f64> {
    let n = c.input.len();
    let comps = c.output.len() / n;
    let (lo, hi) = (c.input[0] as f64, c.input[n - 1] as f64);
    // each curve loops over its own keys
    let t = if hi > lo { lo + (t - lo).rem_euclid(hi - lo) } else { lo };
    let mut k = 0;
    while k + 1 < n && (c.input[k + 1] as f64) < t {
        k += 1;
    }
    let get = |i: usize| -> Vec<f64> { c.output[i * comps..(i + 1) * comps].iter().map(|&x| x as f64).collect() };
    if k + 1 >= n {
        return get(n - 1);
    }
    let (t0, t1) = (c.input[k] as f64, c.input[k + 1] as f64);
    let g = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
    let (a, mut b) = (get(k), get(k + 1));
    if c.path == Path::Rotation && linalg::dot(&a, &b) < 0.0 {
        b.iter_mut().for_each(|x| *x = -*x);
    }
    let mut v: Vec<f64> = a.iter().zip(&b).map(|(x, y)| x * (1.0 - g) + y * g).collect();
    if c.path == Path::Rotation {
        let n = linalg::dot(&v, &v).sqrt();
        v.iter_mut().for_each(|x| *x /= n);
    }
    v
}

/// World matrix of every node at time `t` (seconds) with the HOME Menu's spin.
fn world(s: &Scene, t: f64, spin_seconds: f64) -> (Vec<M4>, Vec<bool>) {
    let n = s.nodes.len();
    let mut local = Vec::with_capacity(n);
    for (i, node) in s.nodes.iter().enumerate() {
        let mut tr = node.translation.unwrap_or([0.0; 3]);
        let mut rot = node.rotation.unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let mut sc = node.scale.unwrap_or([1.0; 3]);
        for c in s.channels.iter().filter(|c| c.node == i) {
            if s.counter_spin.as_deref() == Some(node.name.as_str()) {
                let a = -2.0 * std::f64::consts::PI * t / spin_seconds;
                rot = [0.0, (a / 2.0).sin(), 0.0, (a / 2.0).cos()];
                continue;
            }
            let v = sample(c, t);
            match c.path {
                Path::Translation => tr = [v[0], v[1], v[2]],
                Path::Rotation => rot = [v[0], v[1], v[2], v[3]],
                Path::Scale => sc = [v[0], v[1], v[2]],
            }
        }
        let r = linalg::quat_matrix(&rot);
        local.push(linalg::trs(Some(tr), Some(&r), Some(sc)));
    }
    let spin = 2.0 * std::f64::consts::PI * t / spin_seconds;
    let mut out = vec![linalg::eye4(); n];
    let mut bill = vec![false; n];
    fn walk(s: &Scene, i: usize, parent: M4, local: &[M4], out: &mut [M4]) {
        out[i] = linalg::mul(&parent, &local[i]);
        for &c in &s.nodes[i].children {
            walk(s, c, out[i], local, out);
        }
    }
    let root = quat_m4([0.0, (spin / 2.0).sin(), 0.0, (spin / 2.0).cos()]);
    walk(s, 0, root, &local, &mut out);
    for (i, node) in s.nodes.iter().enumerate() {
        if s.billboards.contains(&node.name) {
            // screen-facing at the parent's origin: drop the spin
            out[i] = local[i];
            bill[i] = true;
        }
    }
    (out, bill)
}

fn floats(d: &AttrData) -> Vec<f64> {
    match d {
        AttrData::F32(v) => v.iter().map(|&x| x as f64).collect(),
        AttrData::U8(v) => v.iter().map(|&x| x as f64).collect(),
    }
}

/// Render the scene at time `t`.
pub fn render(s: &Scene, t: f64, spin_seconds: f64) -> Rgba8Image {
    let (wm, _) = world(s, t, spin_seconds);
    let mut img = Rgba8Image::filled(W, H, [238, 238, 238, 255]);
    let mut depth = vec![f64::INFINITY; (W * H) as usize];
    let f = 1.0 / (YFOV / 2.0).tan();
    let aspect = W as f64 / H as f64;
    let project = |p: [f64; 3]| -> Option<(f64, f64, f64)> {
        let (x, y, z) = (p[0] - CAM[0], p[1] - CAM[1], p[2] - CAM[2]);
        if z > -1.0 {
            return None;
        }
        let sx = (x * f / aspect / -z * 0.5 + 0.5) * W as f64;
        let sy = (0.5 - y * f / -z * 0.5) * H as f64;
        Some((sx, sy, -z))
    };
    for pass in [false, true] {
        for (ni, node) in s.nodes.iter().enumerate() {
            let Some(mi) = node.mesh else { continue };
            for prim in &s.meshes[mi].primitives {
                let mat = &s.materials[prim.material];
                if (mat.mode == AlphaMode::Blend) != pass {
                    continue;
                }
                let get = |a: Attr| prim.attrs.iter().find(|x| x.0 == a).map(|x| floats(&x.2));
                let pos = get(Attr::Position).unwrap();
                let uv = get(Attr::TexCoord0).unwrap_or_default();
                let joints = get(Attr::Joints0);
                let skin = node.skin.map(|k| &s.skins[k]);
                let nv = pos.len() / 3;
                let mut sp = Vec::with_capacity(nv);
                for v in 0..nv {
                    let p = [pos[3 * v], pos[3 * v + 1], pos[3 * v + 2]];
                    let m = match (skin, &joints) {
                        (Some(sk), Some(j)) => {
                            let ji = j[4 * v] as usize;
                            let ib = &sk.ibm[ji];
                            let mut ibm = [[0.0; 4]; 4];
                            for c in 0..4 {
                                for r in 0..4 {
                                    ibm[r][c] = ib[c * 4 + r] as f64;
                                }
                            }
                            linalg::mul(&wm[sk.joints[ji]], &ibm)
                        }
                        _ => wm[ni],
                    };
                    sp.push(project(linalg::point(&m, &p)));
                }
                let tex = mat.texture.map(|t| (&s.images[s.textures[t].image], s.textures[t].clamp));
                for tri in prim.indices.chunks_exact(3) {
                    let (Some(a), Some(b), Some(c)) = (sp[tri[0] as usize], sp[tri[1] as usize], sp[tri[2] as usize]) else { continue };
                    let uvs = [tri[0], tri[1], tri[2]].map(|i| if uv.is_empty() { (0.0, 0.0) } else { (uv[2 * i as usize], uv[2 * i as usize + 1]) });
                    let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
                    if area.abs() < 1e-9 {
                        continue;
                    }
                    let (x0, x1) = (a.0.min(b.0).min(c.0).floor().max(0.0) as i32, a.0.max(b.0).max(c.0).ceil().min(W as f64 - 1.0) as i32);
                    let (y0, y1) = (a.1.min(b.1).min(c.1).floor().max(0.0) as i32, a.1.max(b.1).max(c.1).ceil().min(H as f64 - 1.0) as i32);
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                            let w0 = ((b.0 - px) * (c.1 - py) - (b.1 - py) * (c.0 - px)) / area;
                            let w1 = ((c.0 - px) * (a.1 - py) - (c.1 - py) * (a.0 - px)) / area;
                            let w2 = 1.0 - w0 - w1;
                            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                                continue;
                            }
                            // perspective-correct interpolation
                            let iz = w0 / a.2 + w1 / b.2 + w2 / c.2;
                            let z = 1.0 / iz;
                            let di = (y as u32 * W + x as u32) as usize;
                            if z >= depth[di] {
                                continue;
                            }
                            let u = (w0 * uvs[0].0 / a.2 + w1 * uvs[1].0 / b.2 + w2 * uvs[2].0 / c.2) * z;
                            let v = (w0 * uvs[0].1 / a.2 + w1 * uvs[1].1 / b.2 + w2 * uvs[2].1 / c.2) * z;
                            let col = match tex {
                                Some((im, clamp)) => {
                                    let wrap = |t: f64, n: u32| -> u32 {
                                        let i = (t * n as f64).floor() as i64;
                                        if clamp { i.clamp(0, n as i64 - 1) as u32 } else { i.rem_euclid(n as i64) as u32 }
                                    };
                                    let (tx, ty) = (wrap(u, im.width), wrap(v, im.height));
                                    let o = ((ty * im.width + tx) * 4) as usize;
                                    // the 3DS keeps 4 bits per channel
                                    [im.rgba[o] & 0xF0 | im.rgba[o] >> 4, im.rgba[o + 1] & 0xF0 | im.rgba[o + 1] >> 4, im.rgba[o + 2] & 0xF0 | im.rgba[o + 2] >> 4, im.rgba[o + 3] & 0xF0 | im.rgba[o + 3] >> 4]
                                }
                                None => [255, 255, 255, 255],
                            };
                            let tint = |c: u8, k: f64| (c as f64 * k) as u8;
                            let col = [tint(col[0], mat.color[0]), tint(col[1], mat.color[1]), tint(col[2], mat.color[2]), col[3]];
                            match mat.mode {
                                AlphaMode::Opaque => {}
                                AlphaMode::Mask if col[3] < 128 => continue,
                                AlphaMode::Mask => {}
                                AlphaMode::Blend => {
                                    if col[3] == 0 {
                                        continue;
                                    }
                                    let dst = img.get(x as u32, y as u32);
                                    let al = col[3] as u32;
                                    let mix = |s: u8, d: u8| ((s as u32 * al + d as u32 * (255 - al)) / 255) as u8;
                                    img.put(x as u32, y as u32, [mix(col[0], dst[0]), mix(col[1], dst[1]), mix(col[2], dst[2]), 255]);
                                    continue;
                                }
                            }
                            depth[di] = z;
                            img.put(x as u32, y as u32, [col[0], col[1], col[2], 255]);
                        }
                    }
                }
            }
        }
    }
    // the HOME Menu draws the banner only between its bars (about y 40..212)
    for y in (0..40).chain(212..H) {
        for x in 0..W {
            let p = img.get(x, y);
            img.put(x, y, [p[0] / 3 + 140, p[1] / 3 + 140, p[2] / 3 + 140, 255]);
        }
    }
    img
}

/// A contact sheet: `cols` x `rows` frames evenly spread over `seconds`.
pub fn sheet(s: &Scene, seconds: f64, spin_seconds: f64, cols: u32, rows: u32) -> Rgba8Image {
    let mut out = Rgba8Image::filled(W * cols, H * rows, [0, 0, 0, 255]);
    for k in 0..cols * rows {
        let f = render(s, seconds * k as f64 / (cols * rows) as f64, spin_seconds);
        let (ox, oy) = ((k % cols) * W, (k / cols) * H);
        for y in 0..H {
            for x in 0..W {
                out.put(ox + x, oy + y, f.get(x, y));
            }
        }
    }
    out
}
