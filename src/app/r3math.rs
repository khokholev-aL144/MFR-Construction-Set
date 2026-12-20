//! небольшая математика для 3D-окна: векторы [f32; 3], матрицы 4x4 по столбцам (как в OpenGL)
pub type V3 = [f32; 3];
pub type M4 = [f32; 16];

pub const IDENT: M4 = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn mul(a: V3, k: f32) -> V3 { [a[0] * k, a[1] * k, a[2] * k] }
pub fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn len(a: V3) -> f32 { dot(a, a).sqrt() }
pub fn norm(a: V3) -> V3 { let l = len(a); if l < 1e-12 { [0., 0., 1.] } else { mul(a, 1.0 / l) } }

/// a * b (сначала b, потом a)
pub fn mmul(a: &M4, b: &M4) -> M4 {
    let mut o = [0f32; 16];
    for c in 0..4 { for r in 0..4 { let mut s = 0.0; for k in 0..4 { s += a[k * 4 + r] * b[c * 4 + k]; } o[c * 4 + r] = s; } }
    o
}

pub fn translate(t: V3) -> M4 { let mut m = IDENT; m[12] = t[0]; m[13] = t[1]; m[14] = t[2]; m }

pub fn scale(s: f32) -> M4 { let mut m = IDENT; m[0] = s; m[5] = s; m[10] = s; m }

/// поворот объекта Morrowind (углы в радианах): Rx(-x)·Ry(-y)·Rz(-z), то есть сначала Z, потом Y, потом X.
/// Подтверждено сверкой с картинкой TES CS на ячейке Abernanit (MFRCS_ROT=0..3 включает другие варианты для отладки)
pub fn rot_xyz(r: V3) -> M4 {
    let v: i32 = std::env::var("MFRCS_ROT").ok().and_then(|s| s.parse().ok()).unwrap_or(2);
    let sg: f32 = if v % 2 == 0 { -1.0 } else { 1.0 };
    let rx = rot_axis(0, sg * r[0]); let ry = rot_axis(1, sg * r[1]); let rz = rot_axis(2, sg * r[2]);
    if v < 2 { mmul(&rz, &mmul(&ry, &rx)) } else { mmul(&rx, &mmul(&ry, &rz)) }
}

fn rot_axis(axis: usize, a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    let mut m = IDENT;
    match axis {
        0 => { m[5] = c; m[6] = s; m[9] = -s; m[10] = c; }
        1 => { m[0] = c; m[2] = -s; m[8] = s; m[10] = c; }
        _ => { m[0] = c; m[1] = s; m[4] = -s; m[5] = c; }
    }
    m
}

/// матрица объекта: T * R * S
pub fn obj_matrix(pos: V3, rot: V3, sc: f32) -> M4 { mmul(&translate(pos), &mmul(&rot_xyz(rot), &scale(sc))) }

pub fn xform_point(m: &M4, p: V3) -> V3 {
    [m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12], m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13], m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]]
}
pub fn xform_dir(m: &M4, p: V3) -> V3 { [m[0] * p[0] + m[4] * p[1] + m[8] * p[2], m[1] * p[0] + m[5] * p[1] + m[9] * p[2], m[2] * p[0] + m[6] * p[1] + m[10] * p[2]] }

/// обратная матрица (для аффинных преобразований вида T*R*S)
pub fn inv_affine(m: &M4) -> M4 {
    // 3x3 обратная
    let a = [[m[0], m[4], m[8]], [m[1], m[5], m[9]], [m[2], m[6], m[10]]];
    let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0]) + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
    if det.abs() < 1e-20 { return IDENT; }
    let id = 1.0 / det;
    let b = [
        [(a[1][1] * a[2][2] - a[1][2] * a[2][1]) * id, (a[0][2] * a[2][1] - a[0][1] * a[2][2]) * id, (a[0][1] * a[1][2] - a[0][2] * a[1][1]) * id],
        [(a[1][2] * a[2][0] - a[1][0] * a[2][2]) * id, (a[0][0] * a[2][2] - a[0][2] * a[2][0]) * id, (a[0][2] * a[1][0] - a[0][0] * a[1][2]) * id],
        [(a[1][0] * a[2][1] - a[1][1] * a[2][0]) * id, (a[0][1] * a[2][0] - a[0][0] * a[2][1]) * id, (a[0][0] * a[1][1] - a[0][1] * a[1][0]) * id],
    ];
    let t = [m[12], m[13], m[14]];
    let nt = [-(b[0][0] * t[0] + b[0][1] * t[1] + b[0][2] * t[2]), -(b[1][0] * t[0] + b[1][1] * t[1] + b[1][2] * t[2]), -(b[2][0] * t[0] + b[2][1] * t[1] + b[2][2] * t[2])];
    [b[0][0], b[1][0], b[2][0], 0., b[0][1], b[1][1], b[2][1], 0., b[0][2], b[1][2], b[2][2], 0., nt[0], nt[1], nt[2], 1.]
}

pub fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> M4 {
    let f = 1.0 / (fov_y * 0.5).tan();
    let mut m = [0f32; 16];
    m[0] = f / aspect; m[5] = f; m[10] = (far + near) / (near - far); m[11] = -1.0; m[14] = 2.0 * far * near / (near - far);
    m
}

pub fn look_at(eye: V3, target: V3, up: V3) -> M4 {
    let f = norm(sub(target, eye));
    let s = norm(cross(f, up));
    let u = cross(s, f);
    [s[0], u[0], -f[0], 0., s[1], u[1], -f[1], 0., s[2], u[2], -f[2], 0., -dot(s, eye), -dot(u, eye), dot(f, eye), 1.]
}

/// вид по готовому направлению взгляда: eye + fwd в f32 терял точность в экстерьере (координаты ~1e5, шаг 0.016) и вид дрожал при вращении
pub fn look_dir(eye: V3, f: V3, up: V3) -> M4 {
    let s = norm(cross(f, up));
    let u = cross(s, f);
    let d = |a: V3| -> f32 { -(a[0] as f64 * eye[0] as f64 + a[1] as f64 * eye[1] as f64 + a[2] as f64 * eye[2] as f64) as f32 };
    [s[0], u[0], -f[0], 0., s[1], u[1], -f[1], 0., s[2], u[2], -f[2], 0., d(s), d(u), d([-f[0], -f[1], -f[2]]), 1.]
}

/// луч из точки экрана (nx, ny в долях [0..1], y вниз): начало и направление в мировых координатах
pub fn unproject(inv_vp: &M4, nx: f32, ny: f32) -> (V3, V3) {
    let (x, y) = (nx * 2.0 - 1.0, 1.0 - ny * 2.0);
    let p = |z: f32| -> V3 {
        let v = [x, y, z, 1.0];
        let mut o = [0f32; 4];
        for r in 0..4 { o[r] = inv_vp[r] * v[0] + inv_vp[4 + r] * v[1] + inv_vp[8 + r] * v[2] + inv_vp[12 + r] * v[3]; }
        [o[0] / o[3], o[1] / o[3], o[2] / o[3]]
    };
    let (a, b) = (p(-1.0), p(1.0));
    (a, norm(sub(b, a)))
}

/// общая (4x4) обратная матрица
pub fn inv4(m: &M4) -> M4 {
    let mut inv = [0f32; 16];
    inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15] + m[9] * m[7] * m[14] + m[13] * m[6] * m[11] - m[13] * m[7] * m[10];
    inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15] - m[8] * m[7] * m[14] - m[12] * m[6] * m[11] + m[12] * m[7] * m[10];
    inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15] + m[8] * m[7] * m[13] + m[12] * m[5] * m[11] - m[12] * m[7] * m[9];
    inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14] - m[8] * m[6] * m[13] - m[12] * m[5] * m[10] + m[12] * m[6] * m[9];
    inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15] - m[9] * m[3] * m[14] - m[13] * m[2] * m[11] + m[13] * m[3] * m[10];
    inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15] + m[8] * m[3] * m[14] + m[12] * m[2] * m[11] - m[12] * m[3] * m[10];
    inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15] - m[8] * m[3] * m[13] - m[12] * m[1] * m[11] + m[12] * m[3] * m[9];
    inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14] + m[8] * m[2] * m[13] + m[12] * m[1] * m[10] - m[12] * m[2] * m[9];
    inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15] + m[5] * m[3] * m[14] + m[13] * m[2] * m[7] - m[13] * m[3] * m[6];
    inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15] - m[4] * m[3] * m[14] - m[12] * m[2] * m[7] + m[12] * m[3] * m[6];
    inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15] + m[4] * m[3] * m[13] + m[12] * m[1] * m[7] - m[12] * m[3] * m[5];
    inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14] - m[4] * m[2] * m[13] - m[12] * m[1] * m[6] + m[12] * m[2] * m[5];
    inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11] - m[5] * m[3] * m[10] - m[9] * m[2] * m[7] + m[9] * m[3] * m[6];
    inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11] + m[4] * m[3] * m[10] + m[8] * m[2] * m[7] - m[8] * m[3] * m[6];
    inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11] - m[4] * m[3] * m[9] - m[8] * m[1] * m[7] + m[8] * m[3] * m[5];
    inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10] + m[4] * m[2] * m[9] + m[8] * m[1] * m[6] - m[8] * m[2] * m[5];
    let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
    if det.abs() < 1e-30 { return IDENT; }
    let id = 1.0 / det;
    for v in inv.iter_mut() { *v *= id; }
    inv
}

/// пересечение луча с треугольником (Мёллер-Трамбор), двусторонне; возвращает расстояние вдоль луча
pub fn ray_tri(o: V3, d: V3, a: V3, b: V3, c: V3) -> Option<f32> {
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-12 { return None; }
    let id = 1.0 / det;
    let t0 = sub(o, a);
    let u = dot(t0, p) * id;
    if !(0.0..=1.0).contains(&u) { return None; }
    let q = cross(t0, e1);
    let v = dot(d, q) * id;
    if v < 0.0 || u + v > 1.0 { return None; }
    let t = dot(e2, q) * id;
    if t > 1e-4 { Some(t) } else { None }
}

/// пересечение луча с AABB: расстояние входа
pub fn ray_aabb(o: V3, d: V3, mn: V3, mx: V3) -> Option<f32> {
    let (mut t0, mut t1) = (0.0f32, f32::MAX);
    for i in 0..3 {
        if d[i].abs() < 1e-12 { if o[i] < mn[i] || o[i] > mx[i] { return None; } continue; }
        let inv = 1.0 / d[i];
        let (mut a, mut b) = ((mn[i] - o[i]) * inv, (mx[i] - o[i]) * inv);
        if a > b { std::mem::swap(&mut a, &mut b); }
        t0 = t0.max(a); t1 = t1.min(b);
        if t0 > t1 { return None; }
    }
    Some(t0)
}

/// как ray_tri, но при cull=true грани, повернутые от луча обратной стороной, игнорируются (как при отрисовке с отсечением)
pub fn ray_tri_c(o: V3, d: V3, a: V3, b: V3, c: V3, cull: bool) -> Option<f32> {
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let p = cross(d, e2);
    let det = dot(e1, p);
    if cull { if det < 1e-12 { return None; } } else if det.abs() < 1e-12 { return None; }
    let id = 1.0 / det;
    let t0 = sub(o, a);
    let u = dot(t0, p) * id;
    if !(0.0..=1.0).contains(&u) { return None; }
    let q = cross(t0, e1);
    let v = dot(d, q) * id;
    if v < 0.0 || u + v > 1.0 { return None; }
    let t = dot(e2, q) * id;
    if t > 1e-4 { Some(t) } else { None }
}

/// луч и плоскость (точка p0, нормаль n): расстояние вдоль луча
pub fn ray_plane(o: V3, d: V3, p0: V3, n: V3) -> Option<f32> {
    let dn = dot(d, n);
    if dn.abs() < 1e-7 { return None; }
    let t = dot(sub(p0, o), n) / dn;
    if t > 0.0 { Some(t) } else { None }
}

/// ближайшая к лучу точка прямой (p0, dir): параметр вдоль прямой
pub fn line_param_near_ray(o: V3, d: V3, p0: V3, dir: V3) -> Option<f32> {
    let w = sub(p0, o);
    let (a, b, c) = (dot(dir, dir), dot(dir, d), dot(d, d));
    let (dd, e) = (dot(dir, w), dot(d, w));
    let den = a * c - b * b;
    if den.abs() < 1e-9 { return None; }
    Some((b * e - c * dd) / den)
}

/// углы объекта Morrowind из матрицы поворота (обратное к rot_xyz): R = Rx(-x)·Ry(-y)·Rz(-z)
pub fn euler_from_rot(m: &M4) -> V3 {
    let r = |row: usize, col: usize| m[col * 4 + row];
    let beta = r(0, 2).clamp(-1.0, 1.0).asin();
    let (alpha, gamma);
    if r(0, 2).abs() < 0.99999 {
        alpha = (-r(1, 2)).atan2(r(2, 2));
        gamma = (-r(0, 1)).atan2(r(0, 0));
    } else {
        gamma = 0.0;
        alpha = r(2, 1).atan2(r(1, 1));
    }
    [-alpha, -beta, -gamma]
}

/// поворот вокруг мировой оси axis (0,1,2) на угол a
pub fn world_axis_rot(axis: usize, a: f32) -> M4 {
    let (s, c) = a.sin_cos();
    let mut m = IDENT;
    match axis {
        0 => { m[5] = c; m[6] = s; m[9] = -s; m[10] = c; }
        1 => { m[0] = c; m[2] = -s; m[8] = s; m[10] = c; }
        _ => { m[0] = c; m[1] = s; m[4] = -s; m[5] = c; }
    }
    m
}

/// поворот, переводящий направление a в направление b (оба единичные)
pub fn rot_between(a: V3, b: V3) -> M4 {
    let v = cross(a, b);
    let c = dot(a, b);
    let mut m = IDENT;
    if c < -0.99999 {
        // противоположные направления: разворот на 180 градусов вокруг оси X
        m[5] = -1.0; m[10] = -1.0;
        return m;
    }
    let k = 1.0 / (1.0 + c);
    // R = I + [v]x + [v]x^2 / (1 + c); индексы column-major: m[col*4+row]
    let r = [
        [1.0 + k * (-v[2] * v[2] - v[1] * v[1]), -v[2] + k * v[0] * v[1], v[1] + k * v[0] * v[2]],
        [v[2] + k * v[0] * v[1], 1.0 + k * (-v[2] * v[2] - v[0] * v[0]), -v[0] + k * v[1] * v[2]],
        [-v[1] + k * v[0] * v[2], v[0] + k * v[1] * v[2], 1.0 + k * (-v[1] * v[1] - v[0] * v[0])],
    ];
    for row in 0..3 { for col in 0..3 { m[col * 4 + row] = r[row][col]; } }
    m
}
