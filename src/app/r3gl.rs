//! OpenGL-часть 3D-окна: шейдеры, буферы моделей, текстуры, экземпляры (instancing) и линии.
//! Работает внутри обратного вызова eframe (egui_glow): состояние GL egui восстанавливает сам после вызова.
use eframe::glow::{self, HasContext};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const VSTRIDE: usize = 20; // pos3 nrm3 uv2 col4 detail_uv2 bump_uv2 decal_uv2 glow_uv2
pub const ISTRIDE: usize = 20; // матрица 16 + тон 4

pub const KIND_MODEL: u8 = 0;
pub const KIND_COLL: u8 = 1;
pub const KIND_LAND: u8 = 2;
pub const KIND_WATER: u8 = 3;
pub const KIND_BILL: u8 = 4;
/// части, повёрнутые к камере: целиком и вокруг вертикали
pub const KIND_FACE: u8 = 5;
pub const KIND_POLE: u8 = 6;

#[derive(Clone, Copy)]
pub struct BumpData { pub id: usize, pub clamp: u32, pub luma: [f32; 2], pub matrix: [f32; 4] }

pub struct PartData { pub verts: Vec<f32>, pub idx: Vec<u32>, pub env: Option<usize>, pub detail: Option<(usize, u32)>, pub decal: Option<(usize, u32)>, pub glow: Option<(usize, u32)>, pub bump: Option<BumpData>, pub material_ambient: [f32; 3], pub emissive: [f32; 3], pub tex: Option<usize>, pub mode: u8, pub thr: u8, pub two: bool, pub col: [f32; 4], pub clamp: u32, pub kind: u8 }
pub struct TexData { pub w: u32, pub h: u32, pub rgba: Vec<u8> }
#[derive(Clone, Copy)]
pub struct LineV { pub p: [f32; 3], pub c: [f32; 4] }
#[derive(Clone, Copy)]
pub struct Batch { pub part: usize, pub first: u32, pub count: u32, pub sel: bool }

#[derive(Default, Clone)]
pub struct Frame {
    pub vp: [f32; 16],
    pub cam: [f32; 3],
    pub fwd: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub fog: [f32; 4],
    pub fogc: [f32; 3],
    pub vps: [f32; 2],
    pub bright: bool,
    pub wire: bool,
    pub show_coll: bool,
    pub hide_land: bool,
    pub hide_water: bool,
    pub ambient: [f32; 3],
    pub sun: [f32; 3],
    pub sun_dir: [f32; 3],
    pub lights: Vec<[f32; 8]>,
    pub bg: [f32; 3],
    pub batches: Vec<Batch>,
    /// части вокруг камеры (купол неба): дальняя граница видимости их не режет
    pub domes: Vec<usize>,
    pub sel_batches: Vec<Batch>,
    pub ownership_batches: Vec<Batch>,
    pub lines_depth: Vec<LineV>,
    pub lines_top: Vec<LineV>,
    pub tris_depth: Vec<LineV>,
}

#[derive(Default)]
pub struct Shared {
    pub parts_new: Vec<(usize, PartData)>,
    pub parts_remove: Vec<usize>,
    pub tex_new: Vec<(usize, TexData)>,
    /// объём текстур в tex_new
    pub tex_bytes: usize,
    /// сколько текстур ещё распаковывается
    pub tex_wait: usize,
    /// текстуры, чей файл не распаковался: (номер, имя)
    pub tex_bad: Vec<(usize, String)>,
    /// номер сцены: текстура, начатая для прежней сцены, в новую не попадает
    pub scene: u64,
    pub clear: bool,
    pub insts: Vec<f32>,
    pub frame: Frame,
    pub gl: Option<GlRes>,
    pub err: Option<String>,
    pub draw_calls: u32,
    pub tris: u64,
}

struct GpuPart { vao: glow::VertexArray, vbo: glow::Buffer, ebo: glow::Buffer, n: i32, env: Option<usize>, detail: Option<(usize, u32)>, decal: Option<(usize, u32)>, glow: Option<(usize, u32)>, bump: Option<BumpData>, material_ambient: [f32; 3], emissive: [f32; 3], tex: Option<usize>, mode: u8, thr: u8, two: bool, col: [f32; 4], clamp: u32, kind: u8 }

/// столько распакованных текстур ждёт видеокарту, дальше распаковка приостанавливается
const TEX_QUEUE: usize = 192 << 20;
/// столько отправляется видеокарте за кадр
const TEX_FRAME: usize = 48 << 20;

impl Shared {
    pub fn push_tex(&mut self, id: usize, t: TexData) { self.tex_bytes += t.rgba.len(); self.tex_new.push((id, t)); }
    /// порция текстур для этого кадра, хотя бы одна
    fn take_tex(&mut self) -> Vec<(usize, TexData)> {
        let (mut n, mut size) = (0, 0);
        for (_, t) in &self.tex_new { if n > 0 && size + t.rgba.len() > TEX_FRAME { break; } n += 1; size += t.rgba.len(); }
        self.tex_bytes = self.tex_bytes.saturating_sub(size);
        self.tex_new.drain(..n).collect()
    }
}

struct TexJob { shared: std::sync::Weak<Mutex<Shared>>, scene: u64, id: usize, name: String, bytes: Vec<u8> }
impl TexJob {
    fn run(self) {
        let current = |ready: bool| self.shared.upgrade().and_then(|s| s.lock().ok().map(|s| s.scene == self.scene && !(ready && s.tex_bytes > TEX_QUEUE)));
        // сцену уже сменили: распаковывать незачем
        if current(false) != Some(true) { return; }
        let img = std::panic::catch_unwind(|| super::assets::decode_tex(&self.bytes)).ok().flatten();
        while current(true) == Some(false) {
            if current(false) != Some(true) { return; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let Some(shared) = self.shared.upgrade() else { return };
        let Ok(mut s) = shared.lock() else { return };
        if s.scene != self.scene { return; }
        s.tex_wait = s.tex_wait.saturating_sub(1);
        match img { Some(t) => s.push_tex(self.id, TexData { w: t.w as u32, h: t.h as u32, rgba: t.rgba }), None => s.tex_bad.push((self.id, self.name)) }
    }
}

/// распаковывает текстуру в фоне и отдаёт её видеокарте под этим номером; до того деталь рисуется без текстуры
pub fn decode(shared: &Arc<Mutex<Shared>>, id: usize, name: String, bytes: Vec<u8>) {
    static POOL: std::sync::OnceLock<Mutex<std::sync::mpsc::Sender<TexJob>>> = std::sync::OnceLock::new();
    let pool = POOL.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<TexJob>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1)).clamp(1, 6) {
            let rx = rx.clone();
            std::thread::spawn(move || loop {
                let job = match rx.lock() { Ok(rx) => rx.recv(), Err(_) => return };
                match job { Ok(job) => job.run(), Err(_) => return }
            });
        }
        Mutex::new(tx)
    });
    let scene = match shared.lock() { Ok(mut s) => { s.tex_wait += 1; s.scene } Err(_) => return };
    if let Ok(tx) = pool.lock() { let _ = tx.send(TexJob { shared: Arc::downgrade(shared), scene, id, name, bytes }); }
}

pub struct GlRes {
    prog: glow::Program,
    lprog: glow::Program,
    parts: HashMap<usize, GpuPart>,
    texs: HashMap<usize, glow::Texture>,
    samplers: [glow::Sampler; 4],
    inst_vbo: glow::Buffer,
    line_vao: glow::VertexArray,
    line_vbo: glow::Buffer,
    u: HashMap<&'static str, Option<glow::UniformLocation>>,
    lu_vp: Option<glow::UniformLocation>,
}

const VS: &str = r#"#version 330 core
layout(location=0) in vec3 pos;
layout(location=1) in vec3 nrm;
layout(location=2) in vec2 uv;
layout(location=3) in vec4 vcol;
layout(location=4) in vec4 m0;
layout(location=5) in vec4 m1;
layout(location=6) in vec4 m2;
layout(location=7) in vec4 m3;
layout(location=8) in vec4 tint;
layout(location=9) in vec2 detail_uv;
layout(location=10) in vec2 bump_uv;
uniform mat4 vp; uniform int bb; uniform vec3 crt; uniform vec3 cup; uniform int ol; uniform vec2 ooff;
layout(location=11) in vec2 decal_uv;
layout(location=12) in vec2 glow_uv;
out vec2 vdecal_uv; out vec2 vglow_uv;
out vec3 vn; out vec2 vuv; out vec2 vdetail_uv; out vec2 vbump_uv; out vec3 vc; out float hl; out vec3 vw; out float va; out vec3 vt;
void main(){
  mat4 m = mat4(m0,m1,m2,m3);
  vec3 wp = (m * vec4(pos,1.0)).xyz;
  if (bb == 1) { wp += (crt * nrm.x + cup * nrm.y) * nrm.z * length(m0.xyz); vn = -cross(crt, cup); }
  else if (bb != 0) {
    // узел, повёрнутый к камере: сдвиг вправо, вверх и к зрителю; bb == 3 — вокруг вертикали
    vec3 r = crt; vec3 u = cup;
    if (bb == 3) { u = normalize(m2.xyz); r = normalize(crt - u * dot(crt, u)); }
    vec3 b = cross(r, u);
    wp += (r * nrm.x + u * nrm.y + b * nrm.z) * length(m0.xyz); vn = b;
  }
  else vn = mat3(m) * nrm;
  vw = wp;
  gl_Position = vp * vec4(wp, 1.0);
  if (ol == 1) {
    gl_Position.xy += ooff * gl_Position.w;
  }
  vglow_uv = glow_uv; vdecal_uv = decal_uv; vuv = uv; vdetail_uv = detail_uv; vbump_uv = bump_uv; vc = vcol.rgb; va = vcol.a; hl = tint.x; vt = tint.yzw;
}"#;

const FS: &str = r#"#version 330 core
in vec2 vdecal_uv; in vec2 vglow_uv;
uniform sampler2D decal_tex; uniform int has_decal;
uniform sampler2D glow_tex; uniform int has_glow;
in vec3 vn; in vec2 vuv; in vec2 vdetail_uv; in vec2 vbump_uv; in vec3 vc; in float hl; in vec3 vw; in float va; in vec3 vt;
uniform int nl; uniform vec4 lpos[64]; uniform vec3 lcol[64];
uniform sampler2D tex; uniform sampler2D envt; uniform int has_env; uniform int ol; uniform int fogon; uniform vec4 fogp; uniform vec3 fogc; uniform vec3 campos;
uniform sampler2D bump_tex; uniform vec2 bump_luma; uniform mat2 bump_matrix;
uniform sampler2D detail_tex; uniform int has_detail; uniform vec3 emissive; uniform vec3 material_ambient;
uniform int unlit; uniform int has_tex; uniform int mode; uniform float thr; uniform vec4 matcol; uniform int use_vc;
uniform int lm; uniform vec3 camfwd; uniform vec3 amb; uniform vec3 sunc; uniform vec3 sund;
out vec4 o;
void main(){
  vec4 t = vec4(1.0);
  if (has_tex != 0) t = texture(tex, vuv);
  if (mode == 1 && (t.a * 255.0 < max(thr, 1.0))) discard;
  if (ol == 2) {
    if ((mode == 2 || mode == 6) && t.a < 0.12) discard;
    o = vec4(vt, 0.40); return;
  }
  if (ol == 1) { o = vec4(0.25, 0.55, 1.0, 1.0); return; }
  // скрытый слой с подсветкой: полупрозрачно (через пиксель)
  if (hl > 1.5 && mod(floor(gl_FragCoord.x) + floor(gl_FragCoord.y), 2.0) < 0.5) discard;
  vec3 n = normalize(vn);
  if (!gl_FrontFacing) n = -n;
  float l = 1.0;
  if (lm == 0) l = 0.55 + 0.45 * max(dot(n, -camfwd), 0.0) + 0.08 * max(n.z, 0.0);
  vec3 lit = vec3(l);
  if (lm != 0) {
    lit = amb + sunc * max(dot(n, -sund), 0.0);
    for (int i = 0; i < nl; i++) {
      vec3 d = lpos[i].xyz - vw; float dist = length(d);
      if (dist < lpos[i].w) {
        float f = 1.0 - dist / lpos[i].w;
        float facing = max(dot(n, d / max(dist, 1.0)), 0.0);
        lit += lcol[i] * f * (0.35 + 0.65 * facing);
      }
    }
    lit = min(lit, vec3(1.6));
  }
  vec3 albedo = t.rgb;
  if (has_detail != 0) albedo = min(albedo * texture(detail_tex, vdetail_uv).rgb * 2.0, vec3(1.0));
  if (has_decal != 0) {
    vec4 decal = texture(decal_tex, vdecal_uv);
    albedo = mix(albedo, decal.rgb, clamp(decal.a * va, 0.0, 1.0));
  }
  vec3 base = albedo * matcol.rgb;
  if (use_vc != 0) base *= vc;
  // Self-illumination sets a floor so Bright Light preserves the fixture's texture.
  vec3 ambient_color = material_ambient * (lm == 0 ? vec3(1.0) : clamp(lit, vec3(0.12), vec3(1.0)));
  vec3 c = unlit != 0 ? base : max(base * lit, albedo * max(emissive, ambient_color));
  // светящийся слой не зависит от света
  if (has_glow != 0) c += texture(glow_tex, vglow_uv).rgb;
  // подсветка слоя: цвет слоя с яркостью текстуры, как материал CSSE
  if (vt.x + vt.y + vt.z > 0.0) { float lum = dot(albedo * (use_vc != 0 ? vc : vec3(1.0)), vec3(0.3, 0.59, 0.11)); c = vt * (0.45 + 0.75 * lum) * (unlit != 0 ? vec3(1.0) : clamp(lit, vec3(0.6), vec3(1.3))); }
  // NiTextureEffect: RG displaces the sphere map and B masks its intensity.
  if (has_env != 0) {
    vec3 r = reflect(normalize(vw - campos), n);
    float mm = 2.0 * length(vec3(r.xy, r.z + 1.0));
    vec3 bump = texture(bump_tex, vbump_uv).rgb;
    vec2 uv_env = r.xy / max(mm, 1e-4) + vec2(0.5) + bump.rg * bump_matrix;
    float amount = clamp(bump.b * bump_luma.x + bump_luma.y, 0.0, 1.0);
    c += texture(envt, uv_env).rgb * amount;
  }
  if (fogon != 0) { float d = length(vw - campos); float f = clamp((d - fogp.x) / max(fogp.y - fogp.x, 1.0), 0.0, 1.0); c = mix(c, fogc, f * fogp.z); }
  float a = 1.0;
  if (mode == 3) a = va;
  if (mode == 2 || mode == 6) a = (has_tex != 0 ? t.a : 1.0) * matcol.a * (use_vc != 0 ? va : 1.0);
  o = vec4(c, a);
}"#;

const LVS: &str = r#"#version 330 core
layout(location=0) in vec3 pos;
layout(location=1) in vec4 col;
uniform mat4 vp;
out vec4 c;
void main(){ gl_Position = vp * vec4(pos,1.0); c = col; }"#;
const LFS: &str = r#"#version 330 core
in vec4 c; out vec4 o;
void main(){ o = c; }"#;

unsafe fn compile(gl: &glow::Context, vs: &str, fs: &str) -> Result<glow::Program, String> {
    unsafe {
        let p = gl.create_program()?;
        let mut shaders = Vec::new();
        let result = (|| {
            for (kind, source) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
                let shader = gl.create_shader(kind)?;
                shaders.push(shader);
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) { return Err(gl.get_shader_info_log(shader)); }
                gl.attach_shader(p, shader);
            }
            gl.link_program(p);
            if !gl.get_program_link_status(p) { return Err(gl.get_program_info_log(p)); }
            Ok(p)
        })();
        if result.is_err() { gl.delete_program(p); }
        for shader in shaders {
            if result.is_ok() { gl.detach_shader(p, shader); }
            gl.delete_shader(shader);
        }
        result
    }
}

impl GlRes {
    unsafe fn new(gl: &glow::Context) -> Result<GlRes, String> {
        unsafe {
            let v = gl.version();
            if v.is_embedded || v.major < 3 || (v.major == 3 && v.minor < 3) { return Err((if super::i18n::is_ru() { format!("нужен OpenGL 3.3, найден {}.{}", v.major, v.minor) } else { format!("OpenGL 3.3 is required, found {}.{}", v.major, v.minor) })); }
            let prog = compile(gl, VS, FS)?;
            let lprog = match compile(gl, LVS, LFS) {
                Ok(program) => program,
                Err(err) => { gl.delete_program(prog); return Err(err); }
            };
            let mut u = HashMap::new();
            for n in ["vp", "tex", "envt", "has_env", "has_tex", "detail_tex", "has_detail", "decal_tex", "has_decal", "glow_tex", "has_glow", "emissive", "material_ambient", "bump_tex", "bump_luma", "bump_matrix", "mode", "thr", "matcol", "use_vc", "lm", "camfwd", "amb", "sunc", "sund", "nl", "bb", "unlit", "crt", "cup", "ol", "ooff", "fogon", "fogp", "fogc", "campos"] { u.insert(n, gl.get_uniform_location(prog, n)); }
            let lu_vp = gl.get_uniform_location(lprog, "vp");
            let mut ss = vec![];
            let mut buffers = vec![];
            let mut line_array = None;
            let result = (|| {
            for i in 0..4 {
                let s = gl.create_sampler()?;
                gl.sampler_parameter_i32(s, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
                gl.sampler_parameter_i32(s, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                // clamp: 0 = clamp/clamp, 1 = clamp S/wrap T, 2 = wrap S/clamp T, 3 = wrap/wrap
                let ws = if i == 2 || i == 3 { glow::REPEAT } else { glow::CLAMP_TO_EDGE };
                let wt = if i == 1 || i == 3 { glow::REPEAT } else { glow::CLAMP_TO_EDGE };
                gl.sampler_parameter_i32(s, glow::TEXTURE_WRAP_S, ws as i32);
                gl.sampler_parameter_i32(s, glow::TEXTURE_WRAP_T, wt as i32);
                gl.sampler_parameter_f32(s, 0x84FE, 8.0); // TEXTURE_MAX_ANISOTROPY, если есть
                ss.push(s);
            }
            let _ = gl.get_error();
            let inst_vbo = gl.create_buffer()?;
            buffers.push(inst_vbo);
            let line_vao = gl.create_vertex_array()?;
            line_array = Some(line_vao);
            let line_vbo = gl.create_buffer()?;
            Ok(GlRes { prog, lprog, parts: HashMap::new(), texs: HashMap::new(), samplers: [ss[0], ss[1], ss[2], ss[3]], inst_vbo, line_vao, line_vbo, u, lu_vp })
            })();
            if result.is_err() {
                for sampler in ss { gl.delete_sampler(sampler); }
                for buffer in buffers { gl.delete_buffer(buffer); }
                if let Some(array) = line_array { gl.delete_vertex_array(array); }
                gl.delete_program(prog);
                gl.delete_program(lprog);
            }
            result
        }
    }

    unsafe fn remove_part(&mut self, gl: &glow::Context, id: usize) {
        if let Some(old) = self.parts.remove(&id) {
            unsafe {
                gl.delete_vertex_array(old.vao);
                gl.delete_buffer(old.vbo);
                gl.delete_buffer(old.ebo);
            }
        }
    }

    unsafe fn add_part(&mut self, gl: &glow::Context, id: usize, p: PartData) {
        unsafe {
            self.remove_part(gl, id);
            let Ok(vao) = gl.create_vertex_array() else { return };
            let Ok(vbo) = gl.create_buffer() else { gl.delete_vertex_array(vao); return };
            let Ok(ebo) = gl.create_buffer() else {
                gl.delete_vertex_array(vao);
                gl.delete_buffer(vbo);
                return;
            };
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes_of_f32(&p.verts), glow::STATIC_DRAW);
            let st = (VSTRIDE * 4) as i32;
            for (loc, n, off) in [(0u32, 3, 0), (1, 3, 12), (2, 2, 24), (3, 4, 32), (9, 2, 48), (10, 2, 56), (11, 2, 64), (12, 2, 72)] {
                gl.enable_vertex_attrib_array(loc);
                gl.vertex_attrib_pointer_f32(loc, n, glow::FLOAT, false, st, off);
            }
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes_of_u32(&p.idx), glow::STATIC_DRAW);
            gl.bind_vertex_array(None);
            self.parts.insert(id, GpuPart { vao, vbo, ebo, n: p.idx.len() as i32, env: p.env, detail: p.detail, decal: p.decal, glow: p.glow, bump: p.bump, material_ambient: p.material_ambient, emissive: p.emissive, tex: p.tex, mode: p.mode, thr: p.thr, two: p.two, col: p.col, clamp: p.clamp, kind: p.kind });
        }
    }

    unsafe fn add_tex(&mut self, gl: &glow::Context, id: usize, t: TexData) {
        unsafe {
            let Ok(tx) = gl.create_texture() else { return };
            gl.bind_texture(glow::TEXTURE_2D, Some(tx));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, t.w as i32, t.h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&t.rgba)));
            gl.generate_mipmap(glow::TEXTURE_2D);
            // тот же номер текстуры пришёл повторно: старую освобождаем, иначе видеопамять утекает
            if let Some(old) = self.texs.insert(id, tx) { gl.delete_texture(old); }
        }
    }

    unsafe fn clear_all(&mut self, gl: &glow::Context) {
        unsafe {
            for (_, p) in self.parts.drain() { gl.delete_vertex_array(p.vao); gl.delete_buffer(p.vbo); gl.delete_buffer(p.ebo); }
            for (_, t) in self.texs.drain() { gl.delete_texture(t); }
        }
    }
}

fn bytes_of_f32(v: &[f32]) -> &[u8] { unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) } }
fn bytes_of_u32(v: &[u32]) -> &[u8] { unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) } }

pub fn paint(shared: &Arc<Mutex<Shared>>, info: &eframe::egui::PaintCallbackInfo, painter: &eframe::egui_glow::Painter) {
    let gl: &glow::Context = painter.gl();
    let Ok(mut guard) = shared.lock() else { return };
    let sh = &mut *guard;
    unsafe {
        if sh.gl.is_none() && sh.err.is_none() {
            match GlRes::new(gl) { Ok(r) => sh.gl = Some(r), Err(e) => sh.err = Some(e) }
        }
        let textures = sh.take_tex();
        let Some(res) = sh.gl.as_mut() else { return };
        if sh.clear { res.clear_all(gl); sh.clear = false; }
        for (id, p) in sh.parts_new.drain(..) { res.add_part(gl, id, p); }
        for id in sh.parts_remove.drain(..) { res.remove_part(gl, id); }
        for (id, t) in textures { res.add_tex(gl, id, t); }

        let c = info.clip_rect_in_pixels();
        // egui обрезает viewport по экрану, и сцена сжимается, когда окно частично за краем: ставим viewport по полному прямоугольнику окна
        {
            let (ppp, vp) = (info.pixels_per_point, info.viewport);
            let l = (vp.min.x * ppp).round() as i32;
            let w = (vp.width() * ppp).round() as i32;
            let h = (vp.height() * ppp).round() as i32;
            let bottom = info.screen_size_px[1] as i32 - (vp.max.y * ppp).round() as i32;
            gl.viewport(l, bottom, w.max(1), h.max(1));
        }
        gl.scissor(c.left_px, c.from_bottom_px, c.width_px, c.height_px);
        let f = &sh.frame;
        gl.clear_color(f.bg[0], f.bg[1], f.bg[2], 1.0);
        gl.clear_depth(1.0);
        gl.depth_mask(true);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        gl.enable(glow::DEPTH_TEST);
        gl.depth_func(glow::LEQUAL);
        gl.enable(glow::CULL_FACE);
        gl.cull_face(glow::BACK);
        gl.front_face(glow::CCW);
        gl.disable(glow::BLEND);

        let mut calls = 0u32;
        let mut tris = 0u64;
        if !sh.insts.is_empty() && !f.batches.is_empty() {
            gl.use_program(Some(res.prog));
            let ul = |n: &str| res.u.get(n).and_then(|x| x.as_ref());
            gl.uniform_matrix_4_f32_slice(ul("vp"), false, &f.vp);
            gl.uniform_1_i32(ul("tex"), 0); gl.uniform_1_i32(ul("envt"), 1); gl.uniform_1_i32(ul("detail_tex"), 2); gl.uniform_1_i32(ul("bump_tex"), 3); gl.uniform_1_i32(ul("decal_tex"), 4); gl.uniform_1_i32(ul("glow_tex"), 5);
            gl.uniform_1_i32(ul("lm"), if f.bright { 0 } else { 1 });
            gl.uniform_3_f32_slice(ul("camfwd"), &f.fwd);
            gl.uniform_3_f32_slice(ul("crt"), &f.right);
            gl.uniform_3_f32_slice(ul("cup"), &f.up);
            gl.uniform_1_i32(ul("ol"), 0);
            gl.uniform_1_i32(ul("fogon"), (f.fog[2] > 0.0) as i32);
            gl.uniform_4_f32_slice(ul("fogp"), &f.fog);
            gl.uniform_3_f32_slice(ul("fogc"), &f.fogc);
            gl.uniform_3_f32_slice(ul("campos"), &f.cam);
            gl.uniform_3_f32_slice(ul("amb"), &f.ambient);
            gl.uniform_3_f32_slice(ul("sunc"), &f.sun);
            gl.uniform_3_f32_slice(ul("sund"), &f.sun_dir);
            let nl = f.lights.len().min(64);
            gl.uniform_1_i32(ul("nl"), nl as i32);
            for (i, lt) in f.lights.iter().take(nl).enumerate() {
                let p = gl.get_uniform_location(res.prog, &format!("lpos[{i}]"));
                let c = gl.get_uniform_location(res.prog, &format!("lcol[{i}]"));
                gl.uniform_4_f32(p.as_ref(), lt[0], lt[1], lt[2], lt[3]);
                gl.uniform_3_f32(c.as_ref(), lt[4], lt[5], lt[6]);
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(res.inst_vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes_of_f32(&sh.insts), glow::STREAM_DRAW);
            gl.active_texture(glow::TEXTURE0);
            // проходы: 0 непрозрачное, 1 смешиваемое, 2 силуэт выбранных (сдвинутые копии), 3 выбранные поверх силуэта
            let any_sel = !f.sel_batches.is_empty();
            let offs: [[f32; 2]; 8] = { let k = 2.0f32; let d = std::f32::consts::FRAC_1_SQRT_2 * k; [[k, 0.], [d, d], [0., k], [-d, d], [-k, 0.], [-d, -d], [0., -k], [d, -d]] };
            let mut passes: Vec<(u8, usize)> = vec![(4, 0), (0, 0), (1, 0)];
            if !f.ownership_batches.is_empty() { passes.push((6, 0)); }
            if any_sel && std::env::var_os("MFRCS_NOOL").is_none() { passes.push((5, 0)); for i in 0..8 { passes.push((2, i)); } }
            for (pass, oi) in passes {
                match pass {
                    0 => { gl.disable(glow::BLEND); gl.depth_mask(true); }
                    4 => { gl.enable(glow::BLEND); gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ZERO, glow::ONE); gl.depth_mask(true); }
                    1 => { gl.enable(glow::BLEND); gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ZERO, glow::ONE); gl.depth_mask(false); }
                    6 => {
                        gl.disable(glow::DEPTH_TEST);
                        gl.depth_mask(false);
                        gl.enable(glow::BLEND);
                        gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ZERO, glow::ONE);
                        gl.stencil_mask(0xFF);
                        gl.clear_stencil(0);
                        gl.clear(glow::STENCIL_BUFFER_BIT);
                        gl.enable(glow::STENCIL_TEST);
                        gl.stencil_func(glow::EQUAL, 0, 0xFF);
                        gl.stencil_op(glow::KEEP, glow::KEEP, glow::INCR);
                        gl.uniform_1_i32(ul("ol"), 2);
                    }
                    5 => { gl.disable(glow::BLEND); gl.depth_mask(false); gl.color_mask(false, false, false, false); gl.stencil_mask(0xFF); gl.clear_stencil(0); gl.clear(glow::STENCIL_BUFFER_BIT); gl.enable(glow::STENCIL_TEST); gl.stencil_func(glow::ALWAYS, 1, 0xFF); gl.stencil_op(glow::KEEP, glow::KEEP, glow::REPLACE); }
                    2 => { gl.color_mask(true, true, true, true); gl.stencil_func(glow::NOTEQUAL, 1, 0xFF); gl.stencil_op(glow::KEEP, glow::KEEP, glow::KEEP); gl.disable(glow::BLEND); gl.depth_mask(false); gl.uniform_1_i32(ul("ol"), 1); gl.uniform_1_i32(ul("fogon"), 0); gl.uniform_2_f32(ul("ooff"), offs[oi][0] * f.vps[0], offs[oi][1] * f.vps[1]); }
                    _ => { gl.disable(glow::STENCIL_TEST); gl.disable(glow::BLEND); gl.depth_mask(true); gl.uniform_1_i32(ul("ol"), 0); gl.uniform_1_i32(ul("fogon"), (f.fog[2] > 0.0) as i32); }
                }
                let sel_pass = pass == 2 || pass == 3 || pass == 5;
                let blist = if pass == 6 { &f.ownership_batches } else if sel_pass { &f.sel_batches } else { &f.batches };
                for b in blist {
                    let Some(p) = res.parts.get(&b.part) else { continue };
                    let coll = p.kind == KIND_COLL;
                    if coll && !f.show_coll { continue; }
                    if (p.kind == KIND_LAND && f.hide_land) || (p.kind == KIND_WATER && f.hide_water) { continue; }
                    let blended = p.mode == 2 || p.mode == 6 || p.kind == KIND_WATER;
                    let is_land = p.kind == KIND_LAND;
                    if sel_pass && (p.kind != KIND_MODEL || (pass == 3 && blended)) { continue; }
                    if pass == 6 { if p.kind != KIND_MODEL { continue; } }
                    else if pass == 4 { if !is_land { continue; } }
                    else if !sel_pass && (is_land || (pass == 1) != blended) { continue; }
                    gl.bind_vertex_array(Some(p.vao));
                    gl.bind_buffer(glow::ARRAY_BUFFER, Some(res.inst_vbo));
                    let base = (b.first as usize * ISTRIDE * 4) as i32;
                    for k in 0..4u32 {
                        gl.enable_vertex_attrib_array(4 + k);
                        gl.vertex_attrib_pointer_f32(4 + k, 4, glow::FLOAT, false, (ISTRIDE * 4) as i32, base + (k * 16) as i32);
                        gl.vertex_attrib_divisor(4 + k, 1);
                    }
                    gl.enable_vertex_attrib_array(8);
                    gl.vertex_attrib_pointer_f32(8, 4, glow::FLOAT, false, (ISTRIDE * 4) as i32, base + 64);
                    gl.vertex_attrib_divisor(8, 1);
                    let tex = p.tex.and_then(|t| res.texs.get(&t).copied());
                    gl.uniform_1_i32(ul("has_tex"), tex.is_some() as i32);
                    gl.uniform_1_i32(ul("bb"), match p.kind { KIND_BILL => 1, KIND_FACE => 2, KIND_POLE => 3, _ => 0 });
                    gl.uniform_1_i32(ul("unlit"), (p.kind == KIND_BILL) as i32);
                    if let Some(t) = tex { gl.bind_texture(glow::TEXTURE_2D, Some(t)); gl.bind_sampler(0, Some(res.samplers[(p.clamp & 3) as usize])); }
                    let envt = if sel_pass { None } else { p.env.and_then(|t| res.texs.get(&t).copied()) };
                    let bump = p.bump.and_then(|b| res.texs.get(&b.id).map(|&tex| (tex, b)));
                    gl.uniform_1_i32(ul("has_env"), (envt.is_some() && bump.is_some()) as i32);
                    if let (Some(env), Some((tex, bump))) = (envt, bump) {
                        gl.active_texture(glow::TEXTURE1);
                        gl.bind_texture(glow::TEXTURE_2D, Some(env));
                        gl.bind_sampler(1, Some(res.samplers[0]));
                        gl.active_texture(glow::TEXTURE3);
                        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                        gl.bind_sampler(3, Some(res.samplers[(bump.clamp & 3) as usize]));
                        gl.active_texture(glow::TEXTURE0);
                        gl.uniform_2_f32_slice(ul("bump_luma"), &bump.luma);
                        gl.uniform_matrix_2_f32_slice(ul("bump_matrix"), false, &bump.matrix);
                    }
                    let detail = p.detail.and_then(|(id, clamp)| res.texs.get(&id).map(|&tex| (tex, clamp)));
                    gl.uniform_1_i32(ul("has_detail"), detail.is_some() as i32);
                    if let Some((tex, clamp)) = detail {
                        gl.active_texture(glow::TEXTURE2);
                        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                        gl.bind_sampler(2, Some(res.samplers[(clamp & 3) as usize]));
                        gl.active_texture(glow::TEXTURE0);
                    }
                    let decal = p.decal.and_then(|(id, clamp)| res.texs.get(&id).map(|&tex| (tex, clamp)));
                    gl.uniform_1_i32(ul("has_decal"), decal.is_some() as i32);
                    if let Some((tex, clamp)) = decal {
                        gl.active_texture(glow::TEXTURE4);
                        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                        gl.bind_sampler(4, Some(res.samplers[(clamp & 3) as usize]));
                        gl.active_texture(glow::TEXTURE0);
                    }
                    let glow = if coll { None } else { p.glow.and_then(|(id, clamp)| res.texs.get(&id).map(|&tex| (tex, clamp))) };
                    gl.uniform_1_i32(ul("has_glow"), glow.is_some() as i32);
                    if let Some((tex, clamp)) = glow {
                        gl.active_texture(glow::TEXTURE5);
                        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                        gl.bind_sampler(5, Some(res.samplers[(clamp & 3) as usize]));
                        gl.active_texture(glow::TEXTURE0);
                    }
                    gl.uniform_3_f32_slice(ul("material_ambient"), if coll { &[0.0; 3] } else { &p.material_ambient });
                    gl.uniform_3_f32_slice(ul("emissive"), if coll { &[0.0; 3] } else { &p.emissive });
                    let mode = if p.kind == KIND_WATER { 2 } else { p.mode };
                    gl.uniform_1_i32(ul("mode"), mode as i32);
                    if pass == 1 { if mode == 6 { gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE, glow::ZERO, glow::ONE); } else { gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ZERO, glow::ONE); } }
                    gl.uniform_1_f32(ul("thr"), p.thr as f32);
                    let col = if coll { [0.3, 1.0, 0.5, 1.0] } else { p.col };
                    gl.uniform_4_f32_slice(ul("matcol"), &col);
                    gl.uniform_1_i32(ul("use_vc"), matches!(p.kind, KIND_MODEL | KIND_LAND | KIND_FACE | KIND_POLE) as i32);
                    if p.two || coll || p.kind == KIND_WATER { gl.disable(glow::CULL_FACE); } else { gl.enable(glow::CULL_FACE); }
                    if (f.wire || coll) && !sel_pass { gl.polygon_mode(glow::FRONT_AND_BACK, glow::LINE); }
                    let dome = pass == 1 && f.domes.contains(&b.part);
                    if dome { gl.enable(glow::DEPTH_CLAMP); }
                    gl.draw_elements_instanced(glow::TRIANGLES, p.n, glow::UNSIGNED_INT, 0, b.count as i32);
                    if dome { gl.disable(glow::DEPTH_CLAMP); }
                    if (f.wire || coll) && !sel_pass { gl.polygon_mode(glow::FRONT_AND_BACK, glow::FILL); }
                    calls += 1;
                    tris += (p.n / 3) as u64 * b.count as u64;
                    for k in 0..5u32 { gl.vertex_attrib_divisor(4 + k, 0); gl.disable_vertex_attrib_array(4 + k); }
                }
                if pass == 6 {
                    gl.enable(glow::DEPTH_TEST);
                    gl.disable(glow::STENCIL_TEST);
                    gl.uniform_1_i32(ul("ol"), 0);
                }
            }
            gl.uniform_1_i32(ul("ol"), 0);
            gl.disable(glow::STENCIL_TEST);
            gl.disable(glow::BLEND);
            gl.depth_mask(true);
            gl.bind_sampler(0, None);
            gl.bind_sampler(1, None);
            gl.bind_sampler(2, None);
            gl.bind_sampler(3, None);
            gl.bind_sampler(4, None);
        }

        // Линии с проверкой глубины (границы ячеек и рамки) и поверх сцены (оси).
        for (top, lines, fill) in [(false, &f.tris_depth, true), (false, &f.lines_depth, false), (true, &f.lines_top, false)] {
            if lines.is_empty() { continue; }
            gl.use_program(Some(res.lprog));
            gl.uniform_matrix_4_f32_slice(res.lu_vp.as_ref(), false, &f.vp);
            let mut buf: Vec<f32> = Vec::with_capacity(lines.len() * 7);
            for v in lines.iter() { buf.extend_from_slice(&v.p); buf.extend_from_slice(&v.c); }
            gl.bind_vertex_array(Some(res.line_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(res.line_vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes_of_f32(&buf), glow::STREAM_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 28, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, 28, 12);
            gl.disable(glow::CULL_FACE);
            if top { gl.disable(glow::DEPTH_TEST); } else { gl.enable(glow::DEPTH_TEST); }
            gl.enable(glow::BLEND);
            gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ZERO, glow::ONE);
            gl.draw_arrays(if fill { glow::TRIANGLES } else { glow::LINES }, 0, lines.len() as i32);
            calls += 1;
        }
        gl.bind_vertex_array(None);
        gl.disable(glow::DEPTH_TEST);
        gl.disable(glow::CULL_FACE);
        gl.use_program(None);
        sh.draw_calls = calls;
        sh.tris = tris;
    }
}

