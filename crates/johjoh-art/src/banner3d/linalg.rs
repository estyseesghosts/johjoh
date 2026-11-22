//! Small f64 matrix maths for the 3D banner, with the exact operation order of
//! the hardware-tested reference build (pokeplatinum-3ds `tools/banner3d/
//! linalg.py`), so the same ROM gives the same CGFX bytes.
//!
//! Matrices are rows, column-vector convention (p' = M p). Sums start from
//! +0.0 and add left to right, like Python's `sum()`, which also turns a lone
//! -0.0 product into +0.0.

pub type M4 = [[f64; 4]; 4];
pub type M3 = [[f64; 3]; 3];

pub fn eye4() -> M4 {
    let mut m = [[0.0; 4]; 4];
    for (i, row) in m.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    m
}

pub fn eye3() -> M3 {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    m
}

pub fn mul<const N: usize>(a: &[[f64; N]; N], b: &[[f64; N]; N]) -> [[f64; N]; N] {
    let mut out = [[0.0; N]; N];
    for i in 0..N {
        for j in 0..N {
            let mut acc = 0.0;
            for k in 0..N {
                acc += a[i][k] * b[k][j];
            }
            out[i][j] = acc;
        }
    }
    out
}

pub fn apply<const N: usize>(m: &[[f64; N]; N], v: &[f64; N]) -> [f64; N] {
    let mut out = [0.0; N];
    for i in 0..N {
        let mut acc = 0.0;
        for k in 0..N {
            acc += m[i][k] * v[k];
        }
        out[i] = acc;
    }
    out
}

pub fn point(m: &M4, p: &[f64; 3]) -> [f64; 3] {
    let r = apply(m, &[p[0], p[1], p[2], 1.0]);
    [r[0], r[1], r[2]]
}

pub fn upper3(m: &M4) -> M3 {
    let mut o = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = m[i][j];
        }
    }
    o
}

pub fn transpose<const N: usize>(m: &[[f64; N]; N]) -> [[f64; N]; N] {
    let mut o = [[0.0; N]; N];
    for i in 0..N {
        for j in 0..N {
            o[i][j] = m[j][i];
        }
    }
    o
}

/// Gauss-Jordan with partial pivoting (first maximum wins ties).
pub fn inverse<const N: usize>(m: &[[f64; N]; N]) -> Option<[[f64; N]; N]> {
    let mut a: Vec<Vec<f64>> = (0..N)
        .map(|i| {
            let mut row: Vec<f64> = m[i].to_vec();
            row.extend((0..N).map(|j| if i == j { 1.0 } else { 0.0 }));
            row
        })
        .collect();
    for c in 0..N {
        let mut p = c;
        for r in c + 1..N {
            if a[r][c].abs() > a[p][c].abs() {
                p = r;
            }
        }
        if a[p][c].abs() < 1e-12 {
            return None;
        }
        a.swap(c, p);
        let piv = a[c][c];
        a[c] = a[c].iter().map(|x| x / piv).collect();
        for r in 0..N {
            if r != c && a[r][c] != 0.0 {
                let f = a[r][c];
                let rc = a[c].clone();
                a[r] = a[r].iter().zip(&rc).map(|(x, y)| x - f * y).collect();
            }
        }
    }
    let mut o = [[0.0; N]; N];
    for i in 0..N {
        for j in 0..N {
            o[i][j] = a[i][N + j];
        }
    }
    Some(o)
}

pub fn diag4(v: [f64; 4]) -> M4 {
    let mut m = [[0.0; 4]; 4];
    for i in 0..4 {
        m[i][i] = v[i];
    }
    m
}

/// 3x3 from 9 numbers in column-major order.
pub fn cols3(v: [f64; 9]) -> M3 {
    [[v[0], v[3], v[6]], [v[1], v[4], v[7]], [v[2], v[5], v[8]]]
}

pub fn trs(t: Option<[f64; 3]>, r: Option<&M3>, s: Option<[f64; 3]>) -> M4 {
    let mut m = eye4();
    if let Some(s) = s {
        m = diag4([s[0], s[1], s[2], 1.0]);
    }
    if let Some(r) = r {
        let mut r4 = eye4();
        for i in 0..3 {
            r4[i][..3].copy_from_slice(&r[i]);
        }
        m = mul(&r4, &m);
    }
    if let Some(t) = t {
        let mut t4 = eye4();
        for i in 0..3 {
            t4[i][3] = t[i];
        }
        m = mul(&t4, &m);
    }
    m
}

pub fn scale4(s: f64) -> M4 {
    diag4([s, s, s, 1.0])
}

pub fn cross(a: &[f64; 3], b: &[f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    let mut acc = 0.0;
    for (x, y) in a.iter().zip(b) {
        acc += x * y;
    }
    acc
}

pub fn normalize(a: [f64; 3]) -> [f64; 3] {
    let n = dot(&a, &a).sqrt();
    if n != 0.0 {
        [a[0] / n, a[1] / n, a[2] / n]
    } else {
        a
    }
}

/// numpy.allclose: |a - b| <= atol + rtol * |b| everywhere.
pub fn close(a: &[f64], b: &[f64], atol: f64, rtol: f64) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= atol + rtol * y.abs())
}

pub fn close_m<const N: usize>(a: &[[f64; N]; N], b: &[[f64; N]; N], atol: f64, rtol: f64) -> bool {
    (0..N).all(|i| close(&a[i], &b[i], atol, rtol))
}

/// Unit quaternion [x, y, z, w] of a 3x3 rotation.
pub fn quat_from_matrix(r: &M3) -> [f64; 4] {
    let tr = r[0][0] + r[1][1] + r[2][2];
    let w = (1.0 + tr).max(0.0).sqrt() / 2.0;
    if w > 1e-6 {
        return [
            (r[2][1] - r[1][2]) / (4.0 * w),
            (r[0][2] - r[2][0]) / (4.0 * w),
            (r[1][0] - r[0][1]) / (4.0 * w),
            w,
        ];
    }
    let mut i = 0;
    for k in 1..3 {
        if r[k][k] > r[i][i] {
            i = k;
        }
    }
    let (j, k) = ((i + 1) % 3, (i + 2) % 3);
    let s = (1.0 + r[i][i] - r[j][j] - r[k][k]).max(0.0).sqrt();
    let mut q = [0.0; 4];
    q[i] = s / 2.0;
    q[j] = (r[j][i] + r[i][j]) / (2.0 * s);
    q[k] = (r[k][i] + r[i][k]) / (2.0 * s);
    q[3] = (r[k][j] - r[j][k]) / (2.0 * s);
    q
}

pub fn quat_matrix(q: &[f64; 4]) -> M3 {
    let [x, y, z, w] = *q;
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

pub fn quat_mul(a: &[f64; 4], b: &[f64; 4]) -> [f64; 4] {
    let [ax, ay, az, aw] = *a;
    let [bx, by, bz, bw] = *b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

pub fn det3(a: &M3) -> f64 {
    a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
}

/// The rotation nearest to `a` (its polar factor), by Newton's iteration.
pub fn nearest_rotation(a: &M3) -> M3 {
    let mut r = *a;
    if det3(&r) < 0.0 {
        for row in r.iter_mut() {
            for x in row.iter_mut() {
                *x = -*x;
            }
        }
    }
    for _ in 0..100 {
        let Some(inv) = inverse(&r) else { break };
        let it = transpose(&inv);
        let mut nxt = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                nxt[i][j] = (r[i][j] + it[i][j]) / 2.0;
            }
        }
        let done = close_m(&nxt, &r, 1e-15, 0.0);
        r = nxt;
        if done {
            break;
        }
    }
    r
}

/// Translation, rotation quaternion and per-axis scale of an affine 4x4.
pub fn decompose(m: &M4) -> ([f64; 3], [f64; 4], [f64; 3]) {
    let t = [m[0][3], m[1][3], m[2][3]];
    let a = upper3(m);
    let r = nearest_rotation(&a);
    let s_m = mul(&transpose(&r), &a);
    (t, quat_from_matrix(&r), [s_m[0][0], s_m[1][1], s_m[2][2]])
}
