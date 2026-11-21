//! A narrowly scoped, deterministic CPU model of the DS 3D engine: the
//! geometry commands NitroSystem display lists use, per-vertex lighting,
//! and a rasteriser with the DS colour/alpha/depth rules the title scenes
//! need (W-buffer, modulate/decal texturing, translucent sorting and
//! blending). It is a reference renderer for one still frame, not an
//! emulator: everything is f64 with plain IEEE operations, so output is the
//! same on every platform.

use std::collections::HashMap;

use crate::nitro::tex::{Tex0, Texture};
use crate::ArtError;

pub const W: usize = 256;
pub const H: usize = 192;

/// Row-vector 4x4 matrix (v' = v * M), the DS/NitroSystem convention.
pub type M4 = [[f64; 4]; 4];

pub const IDENTITY: M4 = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

pub fn mul(a: &M4, b: &M4) -> M4 {
    let mut r = [[0.0; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[i][k] * b[k][j];
            }
            r[i][j] = s;
        }
    }
    r
}

pub fn fx(v: i32) -> f64 {
    v as f64 / 4096.0
}

/// A 4x3 matrix from 12 fx32 values (rows 0-2 rotation, row 3 translation).
pub fn m43(v: &[i32]) -> M4 {
    let mut m = IDENTITY;
    for r in 0..4 {
        for c in 0..3 {
            m[r][c] = fx(v[r * 3 + c]);
        }
    }
    m
}

pub fn m33(v: &[i32]) -> M4 {
    let mut m = IDENTITY;
    for r in 0..3 {
        for c in 0..3 {
            m[r][c] = fx(v[r * 3 + c]);
        }
    }
    m
}

pub fn translate(t: [f64; 3]) -> M4 {
    let mut m = IDENTITY;
    m[3][0] = t[0];
    m[3][1] = t[1];
    m[3][2] = t[2];
    m
}

pub fn scale(s: [f64; 3]) -> M4 {
    let mut m = IDENTITY;
    m[0][0] = s[0];
    m[1][1] = s[1];
    m[2][2] = s[2];
    m
}

pub fn xform(v: [f64; 4], m: &M4) -> [f64; 4] {
    let mut r = [0.0; 4];
    for (j, rj) in r.iter_mut().enumerate() {
        *rj = v[0] * m[0][j] + v[1] * m[1][j] + v[2] * m[2][j] + v[3] * m[3][j];
    }
    r
}

/// MTX_LookAt (right-handed, row-vector).
pub fn look_at(eye: [f64; 3], up: [f64; 3], target: [f64; 3]) -> M4 {
    let norm = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let z = norm([eye[0] - target[0], eye[1] - target[1], eye[2] - target[2]]);
    let x = norm(cross(up, z));
    let y = cross(z, x);
    [
        [x[0], y[0], z[0], 0.0],
        [x[1], y[1], z[1], 0.0],
        [x[2], y[2], z[2], 0.0],
        [-dot(x, eye), -dot(y, eye), -dot(z, eye), 1.0],
    ]
}

/// MTX_PerspectiveW with NitroSystem's arguments (sine/cosine of the half
/// angle, aspect, near, far).
pub fn perspective(sin: f64, cos: f64, aspect: f64, near: f64, far: f64) -> M4 {
    let cot = cos / sin;
    let mut m = [[0.0; 4]; 4];
    m[0][0] = cot / aspect;
    m[1][1] = cot;
    m[2][2] = (far + near) / (near - far);
    m[2][3] = -1.0;
    m[3][2] = 2.0 * far * near / (near - far);
    m
}

/// DS 10-bit light / normal component (sign + 9-bit fraction).
pub fn s10(v: u32) -> f64 {
    let v = (v & 0x3FF) as i32;
    let v = if v & 0x200 != 0 { v - 0x400 } else { v };
    v as f64 / 512.0
}

/// The light vector NNS_G3dGlbLightVector packs from fx16 components (so a
/// component of exactly 1.0 wraps to -1.0, as on hardware).
pub fn light_vector_fx16(x: i32, y: i32, z: i32) -> [f64; 3] {
    [
        s10((x >> 3) as u32),
        s10((y >> 3) as u32),
        s10((z >> 3) as u32),
    ]
}

fn rgb555(c: u32) -> [i32; 3] {
    [
        (c & 31) as i32,
        ((c >> 5) & 31) as i32,
        ((c >> 10) & 31) as i32,
    ]
}

#[derive(Clone, Copy, Debug)]
pub struct Vtx {
    pub clip: [f64; 4],
    /// 6-bit colour.
    pub color: [f64; 3],
    /// Texel coordinates.
    pub st: [f64; 2],
}

#[derive(Clone, Debug)]
pub struct Poly {
    pub v: Vec<Vtx>,
    pub attr: u32,
    pub tex_param: u32,
    /// Palette byte offset (this model's convention for PLTT_BASE).
    pub pltt: u32,
    pub tex_src: usize,
}

/// The geometry engine state for one frame.
pub struct Gx {
    pub proj: M4,
    pub pos: M4,
    pub vec: M4,
    pub tex: M4,
    mode: u32,
    stack: Vec<(M4, M4)>,
    proj_stack: M4,
    color: [i32; 3],
    pub diffuse: [i32; 3],
    pub ambient: [i32; 3],
    pub specular: [i32; 3],
    pub emission: [i32; 3],
    pub lights: [([f64; 3], [i32; 3]); 4],
    pending_attr: u32,
    attr: u32,
    tex_param: u32,
    pltt: u32,
    raw_st: [f64; 2],
    st: [f64; 2],
    prim: Option<u32>,
    strip: Vec<Vtx>,
    count: usize,
    last: [i32; 3],
    pub tex_src: usize,
    pub polys: Vec<Poly>,
}

impl Default for Gx {
    fn default() -> Self {
        Self::new()
    }
}

impl Gx {
    pub fn new() -> Gx {
        Gx {
            proj: IDENTITY,
            pos: IDENTITY,
            vec: IDENTITY,
            tex: IDENTITY,
            mode: 2,
            stack: vec![(IDENTITY, IDENTITY); 32],
            proj_stack: IDENTITY,
            color: [31, 31, 31],
            diffuse: [0; 3],
            ambient: [0; 3],
            specular: [0; 3],
            emission: [0; 3],
            lights: [([0.0; 3], [0; 3]); 4],
            pending_attr: 0,
            attr: 0,
            tex_param: 0,
            pltt: 0,
            raw_st: [0.0; 2],
            st: [0.0; 2],
            prim: None,
            strip: Vec::new(),
            count: 0,
            last: [0; 3],
            tex_src: 0,
            polys: Vec::new(),
        }
    }

    /// Set light `i` from a world-space direction, transformed by the
    /// current vector matrix (what LIGHT_VECTOR does).
    pub fn set_light(&mut self, i: usize, dir: [f64; 3], color: u32) {
        let d = xform([dir[0], dir[1], dir[2], 0.0], &self.vec);
        self.lights[i] = ([d[0], d[1], d[2]], rgb555(color));
    }

    pub fn store(&mut self, i: usize) -> Result<(), ArtError> {
        let slot = self
            .stack
            .get_mut(i)
            .ok_or_else(|| ArtError::Decode(format!("matrix stack index {i} is out of range")))?;
        *slot = (self.pos, self.vec);
        Ok(())
    }

    pub fn restore(&mut self, i: usize) -> Result<(), ArtError> {
        let (p, v) = *self
            .stack
            .get(i)
            .ok_or_else(|| ArtError::Decode(format!("matrix stack index {i} is out of range")))?;
        self.pos = p;
        self.vec = v;
        Ok(())
    }

    pub fn stack_entry(&self, i: usize) -> Result<(M4, M4), ArtError> {
        self.stack
            .get(i)
            .copied()
            .ok_or_else(|| ArtError::Decode(format!("matrix stack index {i} is out of range")))
    }

    pub fn set_stack(&mut self, i: usize, pos: M4, vec: M4) -> Result<(), ArtError> {
        let slot = self
            .stack
            .get_mut(i)
            .ok_or_else(|| ArtError::Decode(format!("matrix stack index {i} is out of range")))?;
        *slot = (pos, vec);
        Ok(())
    }

    /// current = m * current, in the current matrix mode.
    pub fn mult(&mut self, m: &M4, rotation_like: bool) {
        match self.mode {
            0 => self.proj = mul(m, &self.proj),
            1 => self.pos = mul(m, &self.pos),
            2 => {
                self.pos = mul(m, &self.pos);
                if rotation_like {
                    let mut r = *m;
                    r[3] = [0.0, 0.0, 0.0, 1.0];
                    self.vec = mul(&r, &self.vec);
                }
            }
            _ => self.tex = mul(m, &self.tex),
        }
    }

    fn load(&mut self, m: &M4) {
        match self.mode {
            0 => self.proj = *m,
            1 => self.pos = *m,
            2 => {
                self.pos = *m;
                self.vec = *m;
            }
            _ => self.tex = *m,
        }
    }

    pub fn set_mode(&mut self, m: u32) {
        self.mode = m & 3;
    }

    /// Apply one geometry command with its parameters.
    pub fn command(&mut self, op: u8, p: &[u32]) -> Result<(), ArtError> {
        let fxp = |i: usize| fx(p[i] as i32);
        match op {
            0x00 => {}
            0x10 => self.mode = p[0] & 3,
            0x11 => {
                if self.mode == 0 {
                    self.proj_stack = self.proj;
                }
            }
            0x12 => {
                if self.mode == 0 {
                    self.proj = self.proj_stack;
                }
            }
            0x13 => {
                if self.mode == 0 {
                    self.proj_stack = self.proj;
                } else {
                    self.store((p[0] & 31) as usize)?;
                }
            }
            0x14 => {
                if self.mode == 0 {
                    self.proj = self.proj_stack;
                } else {
                    self.restore((p[0] & 31) as usize)?;
                }
            }
            0x15 => self.load(&IDENTITY),
            0x16 | 0x18 => {
                let mut m = [[0.0; 4]; 4];
                for (i, row) in m.iter_mut().enumerate() {
                    for (j, v) in row.iter_mut().enumerate() {
                        *v = fxp(i * 4 + j);
                    }
                }
                if op == 0x16 {
                    self.load(&m)
                } else {
                    self.mult(&m, true)
                }
            }
            0x17 | 0x19 => {
                let v: Vec<i32> = p[..12].iter().map(|&x| x as i32).collect();
                let m = m43(&v);
                if op == 0x17 {
                    self.load(&m)
                } else {
                    self.mult(&m, true)
                }
            }
            0x1A => {
                let v: Vec<i32> = p[..9].iter().map(|&x| x as i32).collect();
                self.mult(&m33(&v), true)
            }
            0x1B => {
                let s = scale([fxp(0), fxp(1), fxp(2)]);
                if self.mode == 2 {
                    self.pos = mul(&s, &self.pos);
                } else {
                    self.mult(&s, false);
                }
            }
            0x1C => {
                let t = translate([fxp(0), fxp(1), fxp(2)]);
                self.mult(&t, false);
            }
            0x20 => self.color = rgb555(p[0]),
            0x21 => self.normal(p[0]),
            0x22 => {
                let s = (p[0] & 0xFFFF) as u16 as i16 as f64 / 16.0;
                let t = (p[0] >> 16) as u16 as i16 as f64 / 16.0;
                self.raw_st = [s, t];
                self.st = if (self.tex_param >> 30) == 1 {
                    let m = &self.tex;
                    [
                        s * m[0][0] + t * m[1][0] + (m[2][0] + m[3][0]) / 16.0,
                        s * m[0][1] + t * m[1][1] + (m[2][1] + m[3][1]) / 16.0,
                    ]
                } else {
                    [s, t]
                };
            }
            0x23 => {
                let v = [
                    (p[0] & 0xFFFF) as u16 as i16 as i32,
                    (p[0] >> 16) as u16 as i16 as i32,
                    (p[1] & 0xFFFF) as u16 as i16 as i32,
                ];
                self.vertex(v);
            }
            0x24 => {
                let c = |sh: u32| ((((p[0] >> sh) & 0x3FF) << 22) as i32 >> 22) << 6;
                self.vertex([c(0), c(10), c(20)]);
            }
            0x25 => self.vertex([
                (p[0] & 0xFFFF) as u16 as i16 as i32,
                (p[0] >> 16) as u16 as i16 as i32,
                self.last[2],
            ]),
            0x26 => self.vertex([
                (p[0] & 0xFFFF) as u16 as i16 as i32,
                self.last[1],
                (p[0] >> 16) as u16 as i16 as i32,
            ]),
            0x27 => self.vertex([
                self.last[0],
                (p[0] & 0xFFFF) as u16 as i16 as i32,
                (p[0] >> 16) as u16 as i16 as i32,
            ]),
            0x28 => {
                let c = |sh: u32| (((p[0] >> sh) & 0x3FF) << 22) as i32 >> 22;
                self.vertex([
                    self.last[0] + c(0),
                    self.last[1] + c(10),
                    self.last[2] + c(20),
                ]);
            }
            0x29 => self.pending_attr = p[0],
            0x2A => self.tex_param = p[0],
            0x2B => self.pltt = p[0],
            0x30 => {
                self.diffuse = rgb555(p[0]);
                self.ambient = rgb555(p[0] >> 16);
                if p[0] & 0x8000 != 0 {
                    self.color = self.diffuse;
                }
            }
            0x31 => {
                self.specular = rgb555(p[0]);
                self.emission = rgb555(p[0] >> 16);
            }
            0x32 => {
                let i = (p[0] >> 30) as usize;
                let d = [s10(p[0]), s10(p[0] >> 10), s10(p[0] >> 20)];
                let c = self.lights[i].1;
                self.set_light(i, d, 0);
                self.lights[i].1 = c;
            }
            0x33 => self.lights[(p[0] >> 30) as usize].1 = rgb555(p[0]),
            0x34 => {}
            0x40 => {
                self.attr = self.pending_attr;
                self.prim = Some(p[0] & 3);
                self.strip.clear();
                self.count = 0;
            }
            0x41 => self.prim = None,
            0x50 | 0x60 | 0x70..=0x72 => {}
            _ => {
                return Err(ArtError::Decode(format!(
                    "unsupported geometry command {op:#04x}"
                )))
            }
        }
        Ok(())
    }

    fn normal(&mut self, p: u32) {
        let n = [s10(p), s10(p >> 10), s10(p >> 20)];
        let nv = xform([n[0], n[1], n[2], 0.0], &self.vec);
        if (self.tex_param >> 30) == 2 {
            let m = &self.tex;
            self.st = [
                self.raw_st[0] + n[0] * m[0][0] + n[1] * m[1][0] + n[2] * m[2][0],
                self.raw_st[1] + n[0] * m[0][1] + n[1] * m[1][1] + n[2] * m[2][1],
            ];
        }
        let mut c = [
            self.emission[0] as f64,
            self.emission[1] as f64,
            self.emission[2] as f64,
        ];
        for (i, (l, lc)) in self.lights.iter().enumerate() {
            if self.attr & (1 << i) == 0 {
                continue;
            }
            let dot = l[0] * nv[0] + l[1] * nv[1] + l[2] * nv[2];
            let diff = (-dot).clamp(0.0, 1.0);
            let h = [l[0] / 2.0, l[1] / 2.0, (l[2] - 1.0) / 2.0];
            let mut shine = (-(h[0] * nv[0] + h[1] * nv[1] + h[2] * nv[2])).clamp(0.0, 1.0);
            shine = (2.0 * shine * shine - 1.0).max(0.0);
            for k in 0..3 {
                let lck = lc[k] as f64 / 31.0;
                c[k] += lck
                    * (self.specular[k] as f64 * shine
                        + self.diffuse[k] as f64 * diff
                        + self.ambient[k] as f64);
            }
        }
        self.color = [
            c[0].min(31.0) as i32,
            c[1].min(31.0) as i32,
            c[2].min(31.0) as i32,
        ];
    }

    fn vertex(&mut self, v: [i32; 3]) {
        self.last = v;
        let Some(prim) = self.prim else { return };
        let world = xform([fx(v[0]), fx(v[1]), fx(v[2]), 1.0], &self.pos);
        let clip = xform(world, &self.proj);
        let c6 = |c: i32| if c > 0 { (c * 2 + 1) as f64 } else { 0.0 };
        let vtx = Vtx {
            clip,
            color: [c6(self.color[0]), c6(self.color[1]), c6(self.color[2])],
            st: self.st,
        };
        self.strip.push(vtx);
        self.count += 1;
        let s = &self.strip;
        let poly = match prim {
            0 if s.len() == 3 => Some(vec![s[0], s[1], s[2]]),
            1 if s.len() == 4 => Some(vec![s[0], s[1], s[2], s[3]]),
            2 if s.len() == 3 => Some(if self.count % 2 == 1 {
                vec![s[0], s[1], s[2]]
            } else {
                vec![s[1], s[0], s[2]]
            }),
            3 if s.len() == 4 => Some(vec![s[0], s[1], s[3], s[2]]),
            _ => None,
        };
        if let Some(v) = poly {
            match prim {
                0 | 1 => self.strip.clear(),
                2 => {
                    self.strip.remove(0);
                }
                _ => {
                    self.strip.drain(0..2);
                }
            }
            self.polys.push(Poly {
                v,
                attr: self.attr,
                tex_param: self.tex_param,
                pltt: self.pltt,
                tex_src: self.tex_src,
            });
        }
    }

    /// Run a packed display list.
    pub fn run_dl(&mut self, words: &[u32]) -> Result<(), ArtError> {
        let mut i = 0;
        while i < words.len() {
            let packed = words[i];
            i += 1;
            for k in 0..4 {
                let op = (packed >> (k * 8)) as u8;
                let n = params(op)?;
                if op == 0 && k > 0 {
                    continue;
                }
                let p = words
                    .get(i..i + n)
                    .ok_or_else(|| ArtError::Decode("a display list is truncated".into()))?;
                i += n;
                self.command(op, p)?;
            }
        }
        Ok(())
    }
}

pub fn params(op: u8) -> Result<usize, ArtError> {
    Ok(match op {
        0x00 | 0x11 | 0x15 | 0x41 => 0,
        0x10
        | 0x12
        | 0x13
        | 0x14
        | 0x20..=0x22
        | 0x24..=0x2B
        | 0x30..=0x33
        | 0x40
        | 0x50
        | 0x60
        | 0x72 => 1,
        0x23 | 0x71 => 2,
        0x1B | 0x1C | 0x70 => 3,
        0x1A => 9,
        0x17 | 0x19 => 12,
        0x16 | 0x18 => 16,
        0x34 => 32,
        _ => {
            return Err(ArtError::Decode(format!(
                "unknown geometry command {op:#04x}"
            )))
        }
    })
}

// ---- rasteriser -------------------------------------------------------------

/// The rendered 3D layer: 6-bit colour, 5-bit alpha (0 = clear).
#[derive(Clone)]
pub struct Frame3d {
    pub color: Vec<[u8; 3]>,
    pub alpha: Vec<u8>,
}

impl Frame3d {
    pub fn to_rgba(&self) -> crate::Rgba8Image {
        let mut img = crate::Rgba8Image::new(W as u32, H as u32);
        for i in 0..W * H {
            let c = self.color[i];
            let e = |v: u8| (v << 2) | (v >> 4);
            let a = self.alpha[i];
            img.pixels[i * 4..i * 4 + 4].copy_from_slice(&[
                e(c[0]),
                e(c[1]),
                e(c[2]),
                ((a as u32 * 255 + 15) / 31) as u8,
            ]);
        }
        img
    }
}

struct Fb {
    color: Vec<[u8; 3]>,
    alpha: Vec<u8>,
    depth: Vec<f64>,
    trans_id: Vec<i16>,
}

fn clip_near(v: &[Vtx]) -> Vec<Vtx> {
    const EPS: f64 = 1.0 / 4096.0;
    let mut out = Vec::with_capacity(v.len() + 2);
    for i in 0..v.len() {
        let a = v[i];
        let b = v[(i + 1) % v.len()];
        let ina = a.clip[3] >= EPS;
        let inb = b.clip[3] >= EPS;
        if ina {
            out.push(a);
        }
        if ina != inb {
            let t = (EPS - a.clip[3]) / (b.clip[3] - a.clip[3]);
            let l = |x: f64, y: f64| x + (y - x) * t;
            out.push(Vtx {
                clip: [
                    l(a.clip[0], b.clip[0]),
                    l(a.clip[1], b.clip[1]),
                    l(a.clip[2], b.clip[2]),
                    l(a.clip[3], b.clip[3]),
                ],
                color: [
                    l(a.color[0], b.color[0]),
                    l(a.color[1], b.color[1]),
                    l(a.color[2], b.color[2]),
                ],
                st: [l(a.st[0], b.st[0]), l(a.st[1], b.st[1])],
            });
        }
    }
    out
}

fn wrap(c: i64, size: i64, repeat: bool, flip: bool) -> usize {
    if !repeat {
        return c.clamp(0, size - 1) as usize;
    }
    if flip {
        let p = c.rem_euclid(size * 2);
        (if p >= size { size * 2 - 1 - p } else { p }) as usize
    } else {
        c.rem_euclid(size) as usize
    }
}

/// Render the polygons the geometry engine produced.
pub fn rasterize(polys: &[Poly], texsrc: &[&Tex0]) -> Result<Frame3d, ArtError> {
    let mut fb = Fb {
        color: vec![[0; 3]; W * H],
        alpha: vec![0; W * H],
        depth: vec![f64::INFINITY; W * H],
        trans_id: vec![-1; W * H],
    };
    let mut cache: HashMap<(usize, u32, u32), Texture> = HashMap::new();

    struct Prep {
        sv: Vec<[f64; 8]>, // sx, sy, 1/w, r/w, g/w, b/w, s/w, t/w
        attr: u32,
        tex: Option<(usize, u32, u32)>,
        param: u32,
        trans: bool,
        ymin: f64,
        ymax: f64,
    }
    let mut preps = Vec::new();
    for p in polys {
        let alpha = (p.attr >> 16) & 31;
        let mode = (p.attr >> 4) & 3;
        if alpha == 0 || mode == 3 {
            continue; // wireframe and shadow polygons are not part of these scenes
        }
        let v = clip_near(&p.v);
        if v.len() < 3 {
            continue;
        }
        let sv: Vec<[f64; 8]> = v
            .iter()
            .map(|x| {
                let iw = 1.0 / x.clip[3];
                let sx = (x.clip[0] * iw + 1.0) * (W as f64 / 2.0);
                let sy = (1.0 - x.clip[1] * iw) * (H as f64 / 2.0);
                [
                    sx,
                    sy,
                    iw,
                    x.color[0] * iw,
                    x.color[1] * iw,
                    x.color[2] * iw,
                    x.st[0] * iw,
                    x.st[1] * iw,
                ]
            })
            .collect();
        // Facing: counter-clockwise in Y-up device space is the front.
        let mut area = 0.0;
        for i in 0..sv.len() {
            let a = sv[i];
            let b = sv[(i + 1) % sv.len()];
            area += a[0] * b[1] - b[0] * a[1];
        }
        let front = area < 0.0; // screen Y points down
        let show = if front {
            p.attr & 0x80 != 0
        } else {
            p.attr & 0x40 != 0
        };
        if !show || area == 0.0 {
            continue;
        }
        let fmt = (p.tex_param >> 26) & 7;
        let tex = (fmt != 0).then(|| (p.tex_src, p.tex_param & 0x3FF0_FFFF, p.pltt));
        if let Some(key) = tex {
            if let std::collections::hash_map::Entry::Vacant(e) = cache.entry(key) {
                let src = texsrc.get(key.0).ok_or_else(|| {
                    ArtError::Decode("a polygon references a missing texture block".into())
                })?;
                e.insert(src.decode(key.1, key.2 as usize)?);
            }
        }
        let trans = (1..31).contains(&alpha) || fmt == 1 || fmt == 6;
        let ymin = sv.iter().map(|x| x[1]).fold(f64::INFINITY, f64::min);
        let ymax = sv.iter().map(|x| x[1]).fold(f64::NEG_INFINITY, f64::max);
        preps.push(Prep {
            sv,
            attr: p.attr,
            tex,
            param: p.tex_param,
            trans,
            ymin,
            ymax,
        });
    }
    let mut order: Vec<usize> = (0..preps.len()).filter(|&i| !preps[i].trans).collect();
    let mut tr: Vec<usize> = (0..preps.len()).filter(|&i| preps[i].trans).collect();
    tr.sort_by(|&a, &b| {
        preps[a]
            .ymax
            .total_cmp(&preps[b].ymax)
            .then(preps[a].ymin.total_cmp(&preps[b].ymin))
    });
    order.extend(tr);

    for &pi in &order {
        let p = &preps[pi];
        let tex = p.tex.map(|k| &cache[&k]);
        let palpha = ((p.attr >> 16) & 31) as i32;
        let mode = (p.attr >> 4) & 3;
        let id = ((p.attr >> 24) & 63) as i16;
        for k in 1..p.sv.len() - 1 {
            let (a, b, c) = (p.sv[0], p.sv[k], p.sv[k + 1]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area == 0.0 {
                continue;
            }
            let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
            let x1 = (a[0].max(b[0]).max(c[0]).ceil().min(W as f64)) as usize;
            let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
            let y1 = (a[1].max(b[1]).max(c[1]).ceil().min(H as f64)) as usize;
            let edge = |p0: [f64; 8], p1: [f64; 8], x: f64, y: f64| {
                (p1[0] - p0[0]) * (y - p0[1]) - (p1[1] - p0[1]) * (x - p0[0])
            };
            // Top-left rule, oriented by the triangle's winding.
            let owns = |p0: [f64; 8], p1: [f64; 8], e: f64| {
                if e != 0.0 {
                    return (e > 0.0) == (area > 0.0);
                }
                let (dx, dy) = (p1[0] - p0[0], p1[1] - p0[1]);
                let (dx, dy) = if area > 0.0 { (dx, dy) } else { (-dx, -dy) };
                dy < 0.0 || (dy == 0.0 && dx > 0.0)
            };
            for y in y0..y1 {
                for x in x0..x1 {
                    let (fx_, fy) = (x as f64 + 0.5, y as f64 + 0.5);
                    let e0 = edge(b, c, fx_, fy);
                    let e1 = edge(c, a, fx_, fy);
                    let e2 = edge(a, b, fx_, fy);
                    if !(owns(b, c, e0) && owns(c, a, e1) && owns(a, b, e2)) {
                        continue;
                    }
                    let (l0, l1, l2) = (e0 / area, e1 / area, e2 / area);
                    let iw = l0 * a[2] + l1 * b[2] + l2 * c[2];
                    if iw <= 0.0 {
                        continue;
                    }
                    let w = 1.0 / iw;
                    let at = |k: usize| (l0 * a[k] + l1 * b[k] + l2 * c[k]) * w;
                    let i = y * W + x;
                    if w >= fb.depth[i] {
                        continue;
                    }
                    let vc = [
                        at(3).clamp(0.0, 63.0) as i32,
                        at(4).clamp(0.0, 63.0) as i32,
                        at(5).clamp(0.0, 63.0) as i32,
                    ];
                    let (mut rgb, mut alpha) = (vc, palpha);
                    if let Some(t) = tex {
                        let (tw, th) = (t.width as i64, t.height as i64);
                        let s = wrap(
                            at(6).floor() as i64,
                            tw,
                            p.param & (1 << 16) != 0,
                            p.param & (1 << 18) != 0,
                        );
                        let tt = wrap(
                            at(7).floor() as i64,
                            th,
                            p.param & (1 << 17) != 0,
                            p.param & (1 << 19) != 0,
                        );
                        let tx = t.texels[tt * t.width as usize + s];
                        let tc = [tx[0] as i32, tx[1] as i32, tx[2] as i32].map(|c| {
                            if c > 0 {
                                c * 2 + 1
                            } else {
                                0
                            }
                        });
                        let ta = tx[3] as i32;
                        match mode {
                            1 => {
                                for k in 0..3 {
                                    rgb[k] = if ta == 0 {
                                        vc[k]
                                    } else if ta == 31 {
                                        tc[k]
                                    } else {
                                        (tc[k] * ta + vc[k] * (31 - ta)) / 32
                                    };
                                }
                            }
                            _ => {
                                for k in 0..3 {
                                    rgb[k] = ((tc[k] + 1) * (vc[k] + 1) - 1) / 64;
                                }
                                alpha = ((ta + 1) * (palpha + 1) - 1) / 32;
                            }
                        }
                    }
                    if alpha == 0 {
                        continue;
                    }
                    if alpha >= 31 {
                        fb.color[i] = [rgb[0] as u8, rgb[1] as u8, rgb[2] as u8];
                        fb.alpha[i] = 31;
                        fb.depth[i] = w;
                        fb.trans_id[i] = -1;
                    } else {
                        if fb.trans_id[i] == id {
                            continue;
                        }
                        let da = fb.alpha[i] as i32;
                        if da == 0 {
                            fb.color[i] = [rgb[0] as u8, rgb[1] as u8, rgb[2] as u8];
                            fb.alpha[i] = alpha as u8;
                        } else {
                            let d = fb.color[i];
                            for k in 0..3 {
                                fb.color[i][k] = ((rgb[k] * (alpha + 1)
                                    + d[k] as i32 * (31 - alpha))
                                    / 32) as u8;
                            }
                            fb.alpha[i] = alpha.max(da) as u8;
                        }
                        fb.trans_id[i] = id;
                        if p.attr & (1 << 11) != 0 {
                            fb.depth[i] = w;
                        }
                    }
                }
            }
        }
    }
    Ok(Frame3d {
        color: fb.color,
        alpha: fb.alpha,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad_dl(attr: u32) -> Vec<u32> {
        // POLYGON_ATTR, BEGIN_VTXS(quads), COLOR, VTX_16 x4, END
        let v16 = |x: i32, y: i32| [((x as u16 as u32) | ((y as u16 as u32) << 16)), 0u32];
        let mut w = vec![0x20_40_29, attr, 1, 0x001F, 0x23_23_23_23]; // POLYGON_ATTR, BEGIN_VTXS, COLOR; then VTX_16 x4
        for (x, y) in [(-4096, -4096), (4096, -4096), (4096, 4096), (-4096, 4096)] {
            w.extend_from_slice(&v16(x, y));
        }
        w.push(0x41);
        w
    }

    #[test]
    fn renders_a_front_facing_red_quad_and_culls_its_back() {
        let mut gx = Gx::new();
        gx.proj = perspective(0.5f64.sin(), 0.5f64.cos(), 4.0 / 3.0, 0.0, 1.0);
        gx.pos = translate([0.0, 0.0, -4.0]);
        gx.run_dl(&quad_dl(0x001F_0080)).unwrap();
        assert_eq!(gx.polys.len(), 1);
        let f = rasterize(&gx.polys, &[]).unwrap();
        let c = 96 * W + 128;
        assert_eq!(f.alpha[c], 31);
        assert_eq!(f.color[c], [63, 0, 0]);
        assert_eq!(f.alpha[0], 0, "outside the quad stays clear");
        // Same quad, back faces only: nothing is drawn.
        let mut gx2 = Gx::new();
        gx2.proj = gx.proj;
        gx2.pos = gx.pos;
        gx2.run_dl(&quad_dl(0x001F_0040)).unwrap();
        assert!(rasterize(&gx2.polys, &[])
            .unwrap()
            .alpha
            .iter()
            .all(|&a| a == 0));
    }

    #[test]
    fn translucent_blends_and_light_vector_wraps() {
        let mut gx = Gx::new();
        gx.proj = perspective(0.5f64.sin(), 0.5f64.cos(), 4.0 / 3.0, 0.0, 1.0);
        gx.pos = translate([0.0, 0.0, -4.0]);
        gx.run_dl(&quad_dl(0x001F_0080)).unwrap();
        gx.pos = translate([0.0, 0.0, -3.0]);
        gx.run_dl(&quad_dl(0x010F_0080)).unwrap();
        let f = rasterize(&gx.polys, &[]).unwrap();
        let c = 96 * W + 128;
        assert_eq!(f.alpha[c], 31);
        assert_eq!(f.color[c][0], 63);
        assert_eq!(light_vector_fx16(0, 4096, 0), [0.0, -1.0, 0.0]);
    }
}
