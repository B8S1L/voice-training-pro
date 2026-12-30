//! Pictures, video frames and 3D backdrops for the clip game.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, TryRecvError};
use std::sync::OnceLock;

use serde_json::Value;

use crate::clips::{quiet, FFMPEG_FORMATS};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

fn decode(reader: image::ImageReader<impl std::io::BufRead + std::io::Seek>, max: u32) -> Option<Picture> {
    let mut reader = reader.with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let mut img = reader.decode().ok()?;
    if img.width() > max || img.height() > max {
        img = img.thumbnail(max, max);
    }
    let img = img.into_rgba8();
    Some(Picture { width: img.width() as usize, height: img.height() as usize, rgba: img.into_raw() })
}

pub fn load_picture(path: &Path, max: u32) -> Option<Picture> {
    decode(image::ImageReader::open(path).ok()?, max)
}

// ------------------------------------------------------------------ video

/// Whether FFmpeg is installed, which video playback needs.
pub fn has_ffmpeg() -> bool {
    static HAS: OnceLock<bool> = OnceLock::new();
    *HAS.get_or_init(|| quiet(&mut Command::new("ffmpeg")).arg("-version").stdout(Stdio::null()).status().is_ok_and(|s| s.success()))
}

pub const VIDEO_SIZE: (usize, usize) = (640, 360);
pub const VIDEO_FPS: f64 = 24.0;

/// Streams frames from FFmpeg. The pipe holds FFmpeg back until frames are wanted.
pub struct Video {
    pub path: PathBuf,
    pub start: f64,
    pub looping: bool,
    child: Child,
    frames: Receiver<Vec<u8>>,
    shown: u64,
    pub ended: bool,
}

impl Video {
    pub fn open(path: &Path, start: f64, looping: bool) -> Option<Video> {
        if !has_ffmpeg() {
            return None;
        }
        let (w, h) = VIDEO_SIZE;
        let input = format!("file:{}", path.to_str()?);
        let filter = format!("fps={VIDEO_FPS},scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2");
        let mut cmd = Command::new("ffmpeg");
        quiet(&mut cmd).args(["-v", "error", "-nostdin", "-protocol_whitelist", "file", "-format_whitelist", FFMPEG_FORMATS]);
        if looping {
            cmd.args(["-stream_loop", "-1"]);
        }
        if start > 0.0 {
            cmd.args(["-ss", &format!("{start:.3}")]);
        }
        let mut child = cmd
            .args(["-i", &input, "-an", "-sn", "-vf", &filter, "-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1"])
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let mut out = child.stdout.take()?;
        let (tx, frames) = sync_channel(6);
        std::thread::Builder::new()
            .name("video".into())
            .spawn(move || loop {
                let mut buf = vec![0u8; w * h * 4];
                if out.read_exact(&mut buf).is_err() || tx.send(buf).is_err() {
                    return;
                }
            })
            .ok()?;
        Some(Video { path: path.to_path_buf(), start, looping, child, frames, shown: 0, ended: false })
    }

    /// The newest frame due `elapsed` seconds after the start, if it changed.
    pub fn frame(&mut self, elapsed: f64) -> Option<Vec<u8>> {
        let due = ((elapsed.max(0.0) * VIDEO_FPS) as u64).saturating_add(1);
        let mut latest = None;
        while self.shown < due {
            match self.frames.try_recv() {
                Ok(f) => {
                    latest = Some(f);
                    self.shown += 1;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.ended = true;
                    break;
                }
            }
        }
        latest
    }

    /// True when `at` is too far from what is showing to catch up smoothly.
    pub fn needs_seek(&self, at: f64) -> bool {
        let now = self.start + self.shown as f64 / VIDEO_FPS;
        at < now - 0.3 || at > now + 2.0
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ------------------------------------------------------------------ 3D models

type V3 = [f32; 3];
type M4 = [f32; 16];
const IDENTITY: M4 = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

fn mul(a: &M4, b: &M4) -> M4 {
    std::array::from_fn(|i| (0..4).map(|k| a[k * 4 + i % 4] * b[(i / 4) * 4 + k]).sum())
}
fn apply(m: &M4, v: V3) -> V3 {
    std::array::from_fn(|i| m[i] * v[0] + m[4 + i] * v[1] + m[8 + i] * v[2] + m[12 + i])
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt().max(1e-12);
    a.map(|v| v / l)
}

fn floats<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let a = v.as_array()?;
    (a.len() >= N).then(|| std::array::from_fn(|i| a[i].as_f64().unwrap_or(0.0) as f32))
}

fn node_matrix(n: &Value) -> M4 {
    if let Some(m) = floats::<16>(&n["matrix"]) {
        return m;
    }
    let t = floats::<3>(&n["translation"]).unwrap_or([0.0; 3]);
    let s = floats::<3>(&n["scale"]).unwrap_or([1.0; 3]);
    let [x, y, z, w] = floats::<4>(&n["rotation"]).unwrap_or([0., 0., 0., 1.]);
    [
        (1. - 2. * (y * y + z * z)) * s[0], (2. * (x * y + z * w)) * s[0], (2. * (x * z - y * w)) * s[0], 0.,
        (2. * (x * y - z * w)) * s[1], (1. - 2. * (x * x + z * z)) * s[1], (2. * (y * z + x * w)) * s[1], 0.,
        (2. * (x * z + y * w)) * s[2], (2. * (y * z - x * w)) * s[2], (1. - 2. * (x * x + y * y)) * s[2], 0.,
        t[0], t[1], t[2], 1.,
    ]
}

fn base64(s: &str) -> Vec<u8> {
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

const MAX_MODEL_BYTES: u64 = 200 << 20;

/// Parse a model's description unless it is unreasonably large.
fn parse_model(json: &[u8]) -> Option<Value> {
    let small = json.len() <= 64 << 20 && (json.len() < 1 << 20 || json.iter().filter(|&&b| b == b',').count() < 2_000_000);
    small.then(|| serde_json::from_slice(json).ok()).flatten()
}
const MAX_TRIS: usize = 1_500_000;

fn unescape(u: &str) -> String {
    let b = u.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| u.get(i + 1..i + 3)).flatten().filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()));
        if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| u.to_string())
}

/// The path a model refers to, when it stays inside the model's folder.
fn beside(u: &str) -> Option<PathBuf> {
    let rel = PathBuf::from(unescape(u));
    (!rel.as_os_str().is_empty() && rel.components().all(|c| matches!(c, std::path::Component::Normal(_)))).then_some(rel)
}

/// Files a `.gltf` model keeps beside itself, relative to its folder.
pub fn model_files(path: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if crate::clips::extension(path) != "gltf" || !std::fs::metadata(path).is_ok_and(|m| m.len() <= 64 << 20) {
        return out;
    }
    let (Some(dir), Some(doc)) = (path.parent(), std::fs::read(path).ok().and_then(|b| parse_model(&b))) else { return out };
    let mut left = MAX_MODEL_BYTES * 2;
    for (list, max) in [("buffers", 256), ("images", 64)] {
        for u in doc[list].as_array().into_iter().flatten().take(max).filter_map(|v| v["uri"].as_str()) {
            let Some(rel) = beside(u).filter(|_| !u.starts_with("data:")) else { continue };
            let usable = crate::clips::extension(&rel) == "bin" || crate::packs::is_image(&rel);
            let Some(meta) = std::fs::symlink_metadata(dir.join(&rel)).ok().filter(|m| usable && m.is_file() && m.len() <= left) else { continue };
            if !out.contains(&rel) {
                left -= meta.len();
                out.push(rel);
            }
        }
    }
    out
}

/// Read a file a model refers to, charging it against `budget`.
fn uri(dir: &Path, u: &str, budget: &mut u64) -> Option<Vec<u8>> {
    let data = if let Some(rest) = u.strip_prefix("data:") {
        let b = rest.split_once(";base64,")?.1;
        *budget = budget.checked_sub(b.len() as u64)?;
        return Some(base64(b));
    } else {
        dir.join(beside(u)?)
    };
    let meta = std::fs::symlink_metadata(&data).ok()?;
    if !meta.is_file() {
        return None;
    }
    *budget = budget.checked_sub(meta.len())?;
    std::fs::read(data).ok()
}

struct Gltf {
    doc: Value,
    buffers: Vec<Vec<u8>>,
}

fn idx(v: &Value) -> Option<usize> {
    v.as_u64().map(|i| i as usize)
}

impl Gltf {
    fn view(&self, i: usize) -> Option<(&[u8], usize)> {
        let v = self.doc["bufferViews"].get(i)?;
        let buf = self.buffers.get(idx(&v["buffer"])?)?;
        let off = idx(&v["byteOffset"]).unwrap_or(0);
        Some((buf.get(off..off.checked_add(idx(&v["byteLength"])?)?)?, idx(&v["byteStride"]).unwrap_or(0)))
    }

    /// Read up to `most` elements of an accessor as `n` floats each.
    fn read(&self, i: usize, n: usize, most: usize) -> Option<Vec<f32>> {
        let a = self.doc["accessors"].get(i)?;
        let (data, stride) = self.view(idx(&a["bufferView"])?)?;
        let count = idx(&a["count"])?.min(3_000_000).min(most);
        let kind = idx(&a["componentType"])?;
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return None,
        };
        let comps = match a["type"].as_str()? {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            _ => return None,
        };
        let normalized = a["normalized"].as_bool().unwrap_or(false);
        let stride = if stride == 0 { size * comps } else { stride };
        let off = idx(&a["byteOffset"]).unwrap_or(0);
        if count > 0 && off.checked_add((count - 1).checked_mul(stride)?)?.checked_add(size * comps)? > data.len() {
            return None;
        }
        let mut out = Vec::with_capacity(count * n);
        for e in 0..count {
            for c in 0..n {
                if c >= comps {
                    out.push(1.0);
                    continue;
                }
                let at = off.checked_add(e.checked_mul(stride)?)?.checked_add(c * size)?;
                let b = data.get(at..at.checked_add(size)?)?;
                let (v, max) = match kind {
                    5120 => (b[0] as i8 as f32, 127.0),
                    5121 => (b[0] as f32, 255.0),
                    5122 => (i16::from_le_bytes([b[0], b[1]]) as f32, 32767.0),
                    5123 => (u16::from_le_bytes([b[0], b[1]]) as f32, 65535.0),
                    5125 => (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32, 1.0),
                    _ => (f32::from_le_bytes([b[0], b[1], b[2], b[3]]), 1.0),
                };
                out.push(if normalized { v / max } else { v });
            }
        }
        Some(out)
    }
}

struct Tri {
    p: [V3; 3],
    uv: [[f32; 2]; 3],
    color: [f32; 3],
    tex: Option<usize>,
}

type Piece = ([V3; 3], [[f32; 2]; 3]);

/// Cut away the part of a triangle behind the near plane.
fn clip_near(c: [V3; 3], uv: [[f32; 2]; 3], near: f32) -> [Option<Piece>; 2] {
    let inside = c.map(|v| v[2] >= near);
    if inside.iter().all(|&i| i) {
        return [Some((c, uv)), None];
    }
    let mut poly: Vec<(V3, [f32; 2])> = Vec::with_capacity(4);
    for i in 0..3 {
        let j = (i + 1) % 3;
        if inside[i] {
            poly.push((c[i], uv[i]));
        }
        if inside[i] != inside[j] {
            let k = (near - c[i][2]) / (c[j][2] - c[i][2]);
            let mix = |a: f32, b: f32| a + (b - a) * k;
            poly.push(([mix(c[i][0], c[j][0]), mix(c[i][1], c[j][1]), near], [mix(uv[i][0], uv[j][0]), mix(uv[i][1], uv[j][1])]));
        }
    }
    let piece = |a: usize, b: usize, d: usize| (d < poly.len()).then(|| ([a, b, d].map(|i| poly[i].0), [a, b, d].map(|i| poly[i].1)));
    [piece(0, 1, 2), piece(0, 2, 3)]
}

/// Render a glTF or GLB scene from the front into a picture.
pub fn render_model(path: &Path, width: usize, height: usize, turn: f32, zoom: f32, lighting: bool) -> Option<Picture> {
    if std::fs::metadata(path).ok()?.len() > MAX_MODEL_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let dir = path.parent()?;
    let (json, mut bin): (&[u8], Option<Vec<u8>>) = if bytes.starts_with(b"glTF") {
        let word = |i: usize| Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?) as usize);
        let len = word(12)?;
        let json = bytes.get(20..20usize.checked_add(len)?)?;
        let next = 20 + len;
        let bin = word(next).and_then(|l| bytes.get(next + 8..(next + 8).checked_add(l)?)).map(<[u8]>::to_vec);
        (json, bin)
    } else {
        (&bytes, None)
    };
    let doc = parse_model(json)?;
    let mut budget = MAX_MODEL_BYTES * 2;
    let buffers = doc["buffers"].as_array()?.iter().take(256).map(|b| match b["uri"].as_str() {
        Some(u) => uri(dir, u, &mut budget).unwrap_or_default(),
        None => bin.take().unwrap_or_default(),
    }).collect();
    let g = Gltf { doc, buffers };
    let doc = &g.doc;

    let textures: Vec<Option<Picture>> = doc["images"].as_array().map(|imgs| imgs.iter().take(64).map(|im| {
        let data = match (idx(&im["bufferView"]), im["uri"].as_str()) {
            (Some(v), _) => {
                let d = g.view(v)?.0;
                budget = budget.checked_sub(d.len() as u64)?;
                d.to_vec()
            }
            (_, Some(u)) => uri(dir, u, &mut budget)?,
            _ => return None,
        };
        decode(image::ImageReader::new(std::io::Cursor::new(data)), 512)
    }).collect()).unwrap_or_default();

    let scene = &doc["scenes"][idx(&doc["scene"]).unwrap_or(0)];
    let nodes = doc["nodes"].as_array()?;
    let roots: Vec<usize> = match scene["nodes"].as_array() {
        Some(r) => r.iter().filter_map(idx).collect(),
        None => (0..nodes.len()).collect(),
    };
    // A glTF node has one parent, so visiting each once also breaks cycles.
    let mut seen = vec![false; nodes.len()];
    let mut stack: Vec<(usize, M4, usize)> = Vec::new();
    let mut push = |stack: &mut Vec<(usize, M4, usize)>, i: usize, m: M4, d: usize| {
        if i < seen.len() && !seen[i] {
            seen[i] = true;
            stack.push((i, m, d));
        }
    };
    for r in roots {
        push(&mut stack, r, IDENTITY, 0);
    }
    let mut tris: Vec<Tri> = Vec::new();
    let mut camera: Option<M4> = None;
    let mut visited = 0;
    let mut work = 0usize;
    while let Some((i, parent, depth)) = stack.pop() {
        visited += 1;
        if visited > 20000 || tris.len() >= MAX_TRIS || work > 20_000_000 {
            break;
        }
        if depth > 32 {
            continue;
        }
        let n = &nodes[i];
        let m = mul(&parent, &node_matrix(n));
        if n.get("camera").is_some() && camera.is_none() {
            camera = Some(m);
        }
        for c in n["children"].as_array().into_iter().flatten().filter_map(idx) {
            work += 1;
            push(&mut stack, c, m, depth + 1);
        }
        let Some(mesh) = idx(&n["mesh"]) else { continue };
        for prim in doc["meshes"][mesh]["primitives"].as_array().into_iter().flatten() {
            if tris.len() >= MAX_TRIS || work > 20_000_000 {
                break;
            }
            work += 100;
            if idx(&prim["mode"]).unwrap_or(4) != 4 {
                continue;
            }
            let Some(pos) = idx(&prim["attributes"]["POSITION"]).and_then(|a| g.read(a, 3, usize::MAX)) else { continue };
            let count = pos.len() / 3;
            work += count;
            if count < 3 {
                continue;
            }
            let uv = idx(&prim["attributes"]["TEXCOORD_0"]).and_then(|a| g.read(a, 2, count)).unwrap_or_default();
            let vc = idx(&prim["attributes"]["COLOR_0"]).and_then(|a| g.read(a, 3, count)).unwrap_or_default();
            let order: Vec<usize> = match idx(&prim["indices"]) {
                Some(a) => g.read(a, 1, usize::MAX).unwrap_or_default().into_iter().map(|v| v as usize).collect(),
                None => (0..count).collect(),
            };
            let mat = idx(&prim["material"]).map(|i| &doc["materials"][i]["pbrMetallicRoughness"]).unwrap_or(&Value::Null);
            let base = floats::<3>(&mat["baseColorFactor"]).unwrap_or(if mat.is_null() { [0.7; 3] } else { [1.0; 3] });
            let tex = idx(&mat["baseColorTexture"]["index"]).and_then(|t| idx(&doc["textures"][t]["source"])).filter(|&t| t < textures.len() && textures[t].is_some());
            work += order.len();
            for t in order.chunks_exact(3) {
                if t.iter().any(|&k| k >= count) || tris.len() >= MAX_TRIS {
                    break;
                }
                let mut color = base;
                if vc.len() >= count * 3 {
                    for c in 0..3 {
                        color[c] *= (vc[t[0] * 3 + c] + vc[t[1] * 3 + c] + vc[t[2] * 3 + c]) / 3.0;
                    }
                }
                tris.push(Tri {
                    p: [0, 1, 2].map(|k| apply(&m, [pos[t[k] * 3], pos[t[k] * 3 + 1], pos[t[k] * 3 + 2]])),
                    uv: [0, 1, 2].map(|k| if uv.len() >= count * 2 { [uv[t[k] * 2], uv[t[k] * 2 + 1]] } else { [0.0; 2] }),
                    color,
                    tex,
                });
            }
        }
    }
    if tris.is_empty() {
        return None;
    }

    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in tris.iter().flat_map(|t| t.p) {
        for c in 0..3 {
            lo[c] = lo[c].min(v[c]);
            hi[c] = hi[c].max(v[c]);
        }
    }
    let centre: V3 = std::array::from_fn(|c| (lo[c] + hi[c]) / 2.0);
    let size = sub(hi, lo);
    let radius = (dot(size, size).sqrt() / 2.0).max(1e-3);
    let (eye, fwd) = match camera {
        Some(c) if turn == 0.0 => ([c[12], c[13], c[14]], norm([-c[8], -c[9], -c[10]])),
        _ => {
            let a = turn.to_radians();
            let back = norm([a.sin(), 0.25, a.cos()]);
            let d = radius * 1.5 / zoom.clamp(0.3, 3.0);
            (std::array::from_fn(|c| centre[c] + back[c] * d), back.map(|v| -v))
        }
    };
    let right = norm(cross(fwd, [0.0, 1.0, 0.0]));
    let up = cross(right, fwd);
    let focal = height as f32 * 1.1 * if camera.is_some() && turn == 0.0 { zoom } else { 1.0 };
    let near = radius * 0.01;
    let light = norm([0.4, 0.8, 0.5]);

    let mut depth = vec![f32::INFINITY; width * height];
    let mut rgba = vec![0u8; width * height * 4];
    let gamma = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
    let mut pixels = 0usize;
    for t in &tris {
        if pixels > 150_000_000 {
            break;
        }
        let whole = t.p.map(|v| {
            let d = sub(v, eye);
            [dot(d, right), dot(d, up), dot(d, fwd)]
        });
        for (cam, uvs) in clip_near(whole, t.uv, near).into_iter().flatten() {
            let s = cam.map(|c| [width as f32 / 2.0 + c[0] / c[2] * focal, height as f32 / 2.0 - c[1] / c[2] * focal, 1.0 / c[2]]);
            let area = (s[1][0] - s[0][0]) * (s[2][1] - s[0][1]) - (s[2][0] - s[0][0]) * (s[1][1] - s[0][1]);
            if area.abs() < 1e-6 || !area.is_finite() {
                continue;
            }
            let bound = |k: usize, max: usize| {
                let a = s.iter().map(|v| v[k]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
                let b = (s.iter().map(|v| v[k]).fold(f32::MIN, f32::max).ceil().max(0.0) as usize).min(max);
                a..b
            };
            let n = norm(cross(sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0])));
            let shade = if lighting { 0.35 + 0.65 * dot(n, light).abs() } else { 1.0 };
            let tex = t.tex.and_then(|i| textures[i].as_ref());
            let flat = t.color.map(|c| gamma(c * shade));
            let xs = bound(0, width);
            let ys = bound(1, height);
            pixels += xs.len() * ys.len();
            for y in ys {
                for x in xs.clone() {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((s[1][0] - px) * (s[2][1] - py) - (s[2][0] - px) * (s[1][1] - py)) / area;
                    let w1 = ((s[2][0] - px) * (s[0][1] - py) - (s[0][0] - px) * (s[2][1] - py)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let q = [w0 * s[0][2], w1 * s[1][2], w2 * s[2][2]];
                    let iz = q[0] + q[1] + q[2];
                    let z = 1.0 / iz;
                    let o = y * width + x;
                    if z >= depth[o] {
                        continue;
                    }
                    let c = match tex {
                        Some(img) => {
                            let uv = |k: usize| (q[0] * uvs[0][k] + q[1] * uvs[1][k] + q[2] * uvs[2][k]) * z;
                            let tx = ((uv(0).rem_euclid(1.0) * img.width as f32) as usize).min(img.width - 1);
                            let ty = ((uv(1).rem_euclid(1.0) * img.height as f32) as usize).min(img.height - 1);
                            let px = &img.rgba[(ty * img.width + tx) * 4..][..4];
                            if px[3] < 128 {
                                continue;
                            }
                            [0, 1, 2].map(|k| (px[k] as f32 * flat[k] as f32 / 255.0) as u8)
                        }
                        None => flat,
                    };
                    depth[o] = z;
                    rgba[o * 4..o * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
        }
    }
    Some(Picture { width, height, rgba })
}
