//! Renders Wallpaper Engine scene packages (`scene.pkg`) into animated frames:
//! image objects composited from textures, plus a lightweight particle system.
use crate::scene::{ScenePackage, SceneTexture};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// One texture layer on screen.
struct ImageObject {
    texture: SceneTexture,
    origin: [f32; 2],
    size: [f32; 2],
    visible: bool,
    tint: [f32; 3],
    alpha: f32,
}

/// A configured particle emitter.
struct ParticleEmitter {
    _max_count: usize,
    spawn_per_sec: f32,
    lifetime: (f32, f32),
    size: (f32, f32),
    colors: ([f32; 3], [f32; 3]),
    velocity: (f32, f32),
    gravity: [f32; 3],
    fade_in: f32,
    fade_out: f32,
    turbulence: f32,
    _texture: Option<SceneTexture>,
    origin: [f32; 2],
    radius: f32,
}

#[derive(Clone)]
struct Particle {
    pos: [f32; 2],
    vel: [f32; 2],
    age: f32,
    life: f32,
    size: f32,
    color: [f32; 3],
    seed: f32,
}

pub struct SceneRenderer {
    width: u32,
    height: u32,
    images: Vec<ImageObject>,
    emitters: Vec<ParticleEmitter>,
    particles: Vec<Particle>,
    rng: u64,
    time: f32,
    spawn_accum: Vec<f32>,
    background: [u8; 4],
}

fn parse_vec2(s: &str) -> [f32; 2] {
    let mut it = s.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
    [it.next().unwrap_or(0.0), it.next().unwrap_or(0.0)]
}

fn parse_vec3(s: &str) -> [f32; 3] {
    let mut it = s.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
    [
        it.next().unwrap_or(0.0),
        it.next().unwrap_or(0.0),
        it.next().unwrap_or(0.0),
    ]
}

fn parse_visible(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Object(o) => o.get("value").and_then(|x| x.as_bool()).unwrap_or(true),
        _ => true,
    }
}

fn parse_color(s: &str) -> [f32; 3] {
    let v = parse_vec3(s);
    [v[0].clamp(0.0, 1.0), v[1].clamp(0.0, 1.0), v[2].clamp(0.0, 1.0)]
}

impl SceneRenderer {
    pub fn open(path: &Path, width: u32, height: u32) -> std::io::Result<Self> {
        let pkg = ScenePackage::open(path)?;
        Ok(Self::from_package(&pkg, width, height))
    }

    pub fn from_package(pkg: &ScenePackage, width: u32, height: u32) -> Self {
        let scene = pkg.get_json("scene.json").unwrap_or(Value::Null);
        let mut images = Vec::new();
        let mut emitters = Vec::new();
        // Cache textures by name.
        let mut tex_cache: HashMap<String, Option<SceneTexture>> = HashMap::new();
        let mut load_tex = |name: &str| -> Option<SceneTexture> {
            if let Some(t) = tex_cache.get(name) {
                return t.clone();
            }
            let decoded = pkg
                .get(name)
                .and_then(SceneTexture::parse)
                .map(|t| t);
            tex_cache.insert(name.to_string(), decoded.clone());
            decoded
        };

        let canvas_w = scene
            .pointer("/general/orthogonalprojection/width")
            .and_then(|v| v.as_f64())
            .unwrap_or(1920.0) as f32;
        let canvas_h = scene
            .pointer("/general/orthogonalprojection/height")
            .and_then(|v| v.as_f64())
            .unwrap_or(1080.0) as f32;
        let sx = width as f32 / canvas_w;
        let sy = height as f32 / canvas_h;

        if let Some(objects) = scene.get("objects").and_then(|o| o.as_array()) {
            for obj in objects {
                let origin = obj
                    .get("origin")
                    .and_then(|v| v.as_str())
                    .map(parse_vec2)
                    .unwrap_or([0.0, 0.0]);
                let size = obj
                    .get("size")
                    .and_then(|v| v.as_str())
                    .map(parse_vec2)
                    .unwrap_or([canvas_w, canvas_h]);
                let visible = obj
                    .get("visible")
                    .map(parse_visible)
                    .unwrap_or(true);
                let tint = obj
                    .get("color")
                    .and_then(|v| v.as_str())
                    .map(parse_color)
                    .unwrap_or([1.0, 1.0, 1.0]);
                let alpha = obj.get("alpha").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                let scale = obj
                    .get("scale")
                    .and_then(|v| v.as_str())
                    .map(parse_vec2)
                    .unwrap_or([1.0, 1.0]);
                // image object: model json -> material json -> textures list
                if let Some(model_name) = obj.get("image").and_then(|v| v.as_str()) {
                    let model = pkg.get_json(model_name).unwrap_or(Value::Null);
                    if let Some(mat_name) = model.get("material").and_then(|m| m.as_str()) {
                        let mat = pkg.get_json(mat_name).unwrap_or(Value::Null);
                        let tex_names: Vec<String> = mat
                            .get("passes")
                            .and_then(|p| p.as_array())
                            .and_then(|passes| passes.first())
                            .and_then(|pass| pass.get("textures"))
                            .and_then(|t| t.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|n| n.as_str().map(|s| s.to_string()))
                                    .collect()
                            })
                            .unwrap_or_default();
                        if tex_names.is_empty() {
                            // solid colour layer: no texture, paint the tint colour
                            let mut rgba = vec![0u8; 4];
                            rgba[0] = (tint[0] * 255.0) as u8;
                            rgba[1] = (tint[1] * 255.0) as u8;
                            rgba[2] = (tint[2] * 255.0) as u8;
                            rgba[3] = 255;
                            images.push(ImageObject {
                                texture: SceneTexture { width: 1, height: 1, rgba },
                                origin: [origin[0] * sx, origin[1] * sy],
                                size: [size[0] * scale[0] * sx, size[1] * scale[1] * sy],
                                visible,
                                tint: [1.0, 1.0, 1.0],
                                alpha,
                            });
                        }
                        for tn in tex_names {
                            // texture name is a material-local name like "F (17)":
                            // resolve it under materials/<name>.tex
                            let candidates = [
                                format!("materials/{tn}.tex"),
                                format!("{tn}.tex"),
                                tn.clone(),
                            ];
                            let mut found = None;
                            for c in &candidates {
                                if let Some(t) = load_tex(c) {
                                    found = Some(t);
                                    break;
                                }
                            }
                            if found.is_none() {
                                // fall back to any package entry whose stem matches
                                if let Some(name) = pkg.list().into_iter().find(|n| {
                                    n.ends_with(".tex")
                                        && n.rsplit('/').next().map(|f| f.trim_end_matches(".tex")) == Some(tn.as_str())
                                }) {
                                    found = load_tex(name);
                                }
                            }
                            if let Some(texture) = found {
                                images.push(ImageObject {
                                    texture,
                                    origin: [origin[0] * sx, origin[1] * sy],
                                    size: [size[0] * scale[0] * sx, size[1] * scale[1] * sy],
                                    visible,
                                    tint,
                                    alpha,
                                });
                            }
                        }
                    }
                }
                // particle object
                if let Some(particle_name) = obj.get("particle").and_then(|v| v.as_str()) {
                    if let Some(em) =
                        build_emitter(pkg, particle_name, [origin[0] * sx, origin[1] * sy], &mut load_tex)
                    {
                        emitters.push(em);
                    }
                }
            }
        }

        // background colour
        let bg = scene
            .pointer("/general/clearcolor")
            .and_then(|v| v.as_str())
            .map(parse_color)
            .map(|c| {
                [
                    (c[0] * 255.0) as u8,
                    (c[1] * 255.0) as u8,
                    (c[2] * 255.0) as u8,
                    255,
                ]
            })
            .unwrap_or([0, 0, 0, 255]);

        let n_em = emitters.len();
        Self {
            width,
            height,
            images,
            emitters,
            particles: Vec::new(),
            rng: 0x9E3779B97F4A7C15,
            time: 0.0,
            spawn_accum: vec![0.0; n_em],
            background: bg,
        }
    }

    fn rand(&mut self) -> f32 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let v = self.rng.wrapping_mul(0x2545F4914F6CDD1D);
        ((v >> 40) as f32) / ((1u64 << 24) as f32)
    }

    fn rand_range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.rand()
    }

    /// Advance the simulation by `dt` seconds and return the frame as RGBA.
    pub fn render(&mut self, dt: f32) -> Vec<u8> {
        self.time += dt;
        let w = self.width as usize;
        let h = self.height as usize;
        let mut buf = vec![0u8; w * h * 4];
        // background
        for px in buf.chunks_exact_mut(4) {
            px.copy_from_slice(&self.background);
        }

        // images (painter's order: first drawn bottom)
        for img in &self.images {
            if !img.visible {
                continue;
            }
            blit_texture(&mut buf, w, h, img);
        }

        // particles
        for i in 0..self.emitters.len() {
            self.spawn_accum[i] += dt;
            let interval = 1.0 / self.emitters[i].spawn_per_sec.max(0.1);
            while self.spawn_accum[i] >= interval {
                self.spawn_accum[i] -= interval;
                if self.particles.len() < 4000 {
                    self.spawn(i);
                }
            }
        }
        // update + draw particles
        let (g, turb, fade_in, fade_out) = match self.emitters.first() {
            Some(e) => (e.gravity, e.turbulence, e.fade_in, e.fade_out),
            None => ([0.0; 3], 0.0, 0.1, 0.5),
        };
        let mut alive = Vec::with_capacity(self.particles.len());
        let mut to_draw = Vec::new();
        for mut p in self.particles.drain(..) {
            p.age += dt;
            if p.age >= p.life {
                continue;
            }
            p.vel[0] += g[0] * dt;
            p.vel[1] += g[1] * dt;
            if turb > 0.0 {
                p.seed += dt * 2.0;
                p.vel[0] += (p.seed * 3.1).sin() * turb * dt * 60.0;
                p.vel[1] += (p.seed * 2.3).cos() * turb * dt * 60.0;
            }
            p.pos[0] += p.vel[0] * dt;
            p.pos[1] += p.vel[1] * dt;
            to_draw.push(p.clone());
            alive.push(p);
        }
        self.particles = alive;

        // draw in age order is fine for additive sprites
        for p in &to_draw {
            let t = p.age / p.life;
            let mut alpha = 1.0;
            if p.age < fade_in {
                alpha = p.age / fade_in.max(0.01);
            }
            let tail = p.life - fade_out.max(0.0);
            if p.age > tail {
                alpha = ((p.life - p.age) / fade_out.max(0.01)).clamp(0.0, 1.0);
            }
            let _ = t;
            let size = p.size;
            // soft round sprite
            let r = size.max(1.0);
            let cx = p.pos[0];
            let cy = p.pos[1];
            let x0 = (cx - r).max(0.0) as usize;
            let x1 = ((cx + r) as usize).min(w.saturating_sub(1));
            let y0 = (cy - r).max(0.0) as usize;
            let y1 = ((cy + r) as usize).min(h.saturating_sub(1));
            for py in y0..=y1 {
                for px in x0..=x1 {
                    let dx = px as f32 - cx;
                    let dy = py as f32 - cy;
                    let d = (dx * dx + dy * dy).sqrt() / r;
                    if d > 1.0 {
                        continue;
                    }
                    let fall = (1.0 - d).powf(1.5) * alpha;
                    let o = (py * w + px) * 4;
                    let a = fall.clamp(0.0, 1.0);
                    let sr = (p.color[0] * 255.0) as u8;
                    let sg = (p.color[1] * 255.0) as u8;
                    let sb = (p.color[2] * 255.0) as u8;
                    // additive
                    buf[o] = (buf[o] as f32 + sr as f32 * a).min(255.0) as u8;
                    buf[o + 1] = (buf[o + 1] as f32 + sg as f32 * a).min(255.0) as u8;
                    buf[o + 2] = (buf[o + 2] as f32 + sb as f32 * a).min(255.0) as u8;
                    buf[o + 3] = 255;
                }
            }
        }

        // ensure opaque background
        for px in buf.chunks_exact_mut(4) {
            px[3] = 255;
        }
        buf
    }

    fn spawn(&mut self, emitter_idx: usize) {
        let (origin, radius, lifetime, size, c0, c1, velocity) = {
            let em = &self.emitters[emitter_idx];
            (em.origin, em.radius, em.lifetime, em.size, em.colors.0, em.colors.1, em.velocity)
        };
        let angle = self.rand() * std::f32::consts::TAU;
        let dist = self.rand().sqrt();
        let ox = origin[0] + angle.cos() * dist * radius;
        let oy = origin[1] + angle.sin() * dist * radius;
        let life = self.rand_range(lifetime.0, lifetime.1);
        let size = self.rand_range(size.0, size.1);
        let ct = self.rand();
        let color = [
            c0[0] + (c1[0] - c0[0]) * ct,
            c0[1] + (c1[1] - c0[1]) * ct,
            c0[2] + (c1[2] - c0[2]) * ct,
        ];
        let speed = self.rand_range(velocity.0, velocity.1);
        let va = self.rand() * std::f32::consts::TAU;
        let vel = [va.cos() * speed, va.sin() * speed];
        let seed = self.rand() * 100.0;
        self.particles.push(Particle {
            pos: [ox, oy],
            vel,
            age: 0.0,
            life,
            size,
            color,
            seed,
        });
    }
}

fn blit_texture(buf: &mut [u8], w: usize, h: usize, img: &ImageObject) {
    let tw = img.texture.width as usize;
    let th = img.texture.height as usize;
    if tw == 0 || th == 0 {
        return;
    }
    let ox = img.origin[0] as i64;
    let oy = img.origin[1] as i64;
    let dw = img.size[0].max(1.0);
    let dh = img.size[1].max(1.0);
    let x0 = ox.max(0) as usize;
    let y0 = oy.max(0) as usize;
    let x1 = ((ox + dw as i64) as usize).min(w);
    let y1 = ((oy + dh as i64) as usize).min(h);
    for py in y0..y1 {
        for px in x0..x1 {
            let u = ((px as i64 - ox) as f32 / dw * tw as f32) as usize;
            let v = ((py as i64 - oy) as f32 / dh * th as f32) as usize;
            if u >= tw || v >= th {
                continue;
            }
            let s = (v * tw + u) * 4;
            let d = (py * w + px) * 4;
            if s + 3 >= img.texture.rgba.len() || d + 3 >= buf.len() {
                continue;
            }
            let a = (img.texture.rgba[s + 3] as f32 / 255.0) * img.alpha;
            if a <= 0.0 {
                continue;
            }
            for c in 0..3 {
                let src = img.texture.rgba[s + c] as f32 * img.tint[c];
                let dst = buf[d + c] as f32;
                buf[d + c] = (src * a + dst * (1.0 - a)) as u8;
            }
            buf[d + 3] = 255;
        }
    }
}

fn build_emitter(
    pkg: &ScenePackage,
    particle_name: &str,
    origin: [f32; 2],
    load_tex: &mut impl FnMut(&str) -> Option<SceneTexture>,
) -> Option<ParticleEmitter> {
    let preset = pkg.get_json(particle_name)?;
    let max_count = preset.get("maxcount").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
    let mut lifetime = (1.0f32, 2.0f32);
    let mut size = (8.0f32, 16.0f32);
    let mut colors = ([1.0f32, 1.0, 1.0], [1.0, 1.0, 1.0]);
    let mut velocity = (20.0f32, 60.0f32);
    let mut radius = 16.0f32;
    if let Some(inits) = preset.get("initializer").and_then(|v| v.as_array()) {
        for init in inits {
            let name = init.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let min = init.get("min");
            let max = init.get("max");
            match name {
                "lifetimerandom" => {
                    lifetime = (
                        min.and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        max.and_then(|v| v.as_f64()).unwrap_or(2.0) as f32,
                    )
                }
                "sizerandom" => {
                    size = (
                        min.and_then(|v| v.as_f64()).unwrap_or(8.0) as f32,
                        max.and_then(|v| v.as_f64()).unwrap_or(16.0) as f32,
                    )
                }
                "colorrandom" => {
                    if let Some(c) = min.and_then(|v| v.as_str()) {
                        colors.0 = parse_color(c);
                    }
                    if let Some(c) = max.and_then(|v| v.as_str()) {
                        colors.1 = parse_color(c);
                    }
                }
                "turbulentvelocityrandom" | "velocityrandom" => {
                    velocity = (
                        init.get("speedmin").and_then(|v| v.as_f64()).unwrap_or(20.0) as f32,
                        init.get("speedmax").and_then(|v| v.as_f64()).unwrap_or(60.0) as f32,
                    )
                }
                _ => {}
            }
        }
    }
    if let Some(emitters) = preset.get("emitter").and_then(|v| v.as_array()) {
        for e in emitters {
            if let Some(d) = e.get("distancemax").and_then(|v| v.as_f64()) {
                radius = d as f32;
            }
        }
    }
    let mut gravity = [0.0f32; 3];
    let mut fade_in = 0.1f32;
    let mut fade_out = 1.0f32;
    let mut turbulence = 0.0f32;
    if let Some(ops) = preset.get("operator").and_then(|v| v.as_array()) {
        for op in ops {
            match op.get("name").and_then(|n| n.as_str()).unwrap_or("") {
                "movement" => {
                    if let Some(g) = op.get("gravity").and_then(|v| v.as_str()) {
                        gravity = parse_vec3(g);
                    }
                }
                "alphafade" => {
                    fade_in = op.get("fadeintime").and_then(|v| v.as_f64()).unwrap_or(0.1)
                        as f32;
                    fade_out = op.get("fadeouttime").and_then(|v| v.as_f64()).unwrap_or(1.0)
                        as f32;
                }
                "turbulence" => {
                    turbulence = op.get("scale").and_then(|v| v.as_f64()).unwrap_or(0.0)
                        as f32
                        * 1000.0;
                }
                _ => {}
            }
        }
    }
    // material -> texture
    let texture = preset
        .get("material")
        .and_then(|m| m.as_str())
        .and_then(|mat| pkg.get_json(mat))
        .and_then(|mat| {
            mat.get("passes")
                .and_then(|p| p.as_array())
                .and_then(|p| p.first())
                .and_then(|p| p.get("textures"))
                .and_then(|t| t.as_array())
                .and_then(|a| a.first())
                .and_then(|n| n.as_str())
                .map(|s| s.to_string())
        })
        .and_then(|name| {
            let candidates = [
                format!("materials/{name}.tex"),
                format!("{name}.tex"),
                name.clone(),
            ];
            for c in &candidates {
                if let Some(t) = load_tex(c) {
                    return Some(t);
                }
            }
            None
        });

    Some(ParticleEmitter {
        _max_count: max_count,
        spawn_per_sec: (max_count as f32 / lifetime.1.max(0.5)).max(2.0),
        lifetime,
        size,
        colors,
        velocity,
        gravity,
        fade_in,
        fade_out,
        turbulence,
        _texture: texture,
        origin,
        radius,
    })
}
