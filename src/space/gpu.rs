//! GPU renderer for the space demo: one full-screen shader pass per camera screen.
//!
//! Nothing here uses meshes. Each pixel casts a ray and works out what it sees:
//! stars and the Sun, the Moon, and Earth with land, oceans, clouds and city lights.
//! On top of that, the atmosphere is ray-marched as a real volume (Rayleigh and Mie
//! single scattering with its own shadow rays), so sunsets, the blue limb and the
//! terminator glow fall out of the physics instead of being painted on.
//!
//! Every screen gets its own uniform slot, so any number of cameras (and pop-out
//! windows) can draw in the same frame.
use bytemuck::{Pod, Zeroable};
use eframe::egui;
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor};
use eframe::wgpu;

pub const SLOTS: usize = 16;

const SPACE_WGSL: &str = r#"
struct U {
  cam_f: vec4<f32>,
  cam_r: vec4<f32>,
  cam_u: vec4<f32>,
  earth: vec4<f32>,   // centre relative to camera (km), radius (km)
  moon: vec4<f32>,
  sun: vec4<f32>,     // direction, intensity
  spin: vec4<f32>,    // cos, sin of Earth's rotation, time (s), exposure
  params: vec4<f32>,  // atmosphere on, clouds on, city lights on, atmosphere density
};
@group(0) @binding(0) var<uniform> u: U;

const ATMO: f32 = 100.0;   // atmosphere thickness (km)
const PI: f32 = 3.14159265;

struct VO { @builtin(position) p: vec4<f32>, @location(0) ndc: vec2<f32> };

@vertex fn vs(@builtin(vertex_index) i: u32) -> VO {
  let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  var o: VO;
  o.p = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
  o.ndc = uv * 2.0 - 1.0;
  return o;
}

fn hash3(p: vec3<f32>) -> f32 {
  var q = fract(p * 0.1031);
  q = q + dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}

fn vnoise(p: vec3<f32>) -> f32 {
  let i = floor(p);
  let f = fract(p);
  let w = f * f * (3.0 - 2.0 * f);
  let a = mix(mix(hash3(i), hash3(i + vec3<f32>(1.0, 0.0, 0.0)), w.x),
              mix(hash3(i + vec3<f32>(0.0, 1.0, 0.0)), hash3(i + vec3<f32>(1.0, 1.0, 0.0)), w.x), w.y);
  let b = mix(mix(hash3(i + vec3<f32>(0.0, 0.0, 1.0)), hash3(i + vec3<f32>(1.0, 0.0, 1.0)), w.x),
              mix(hash3(i + vec3<f32>(0.0, 1.0, 1.0)), hash3(i + vec3<f32>(1.0, 1.0, 1.0)), w.x), w.y);
  return mix(a, b, w.z);
}

fn fbm(p0: vec3<f32>, oct: i32) -> f32 {
  var p = p0;
  var s = 0.0;
  var a = 0.5;
  for (var k = 0; k < oct; k = k + 1) {
    s = s + vnoise(p) * a;
    p = p * 2.03 + vec3<f32>(1.7, 9.2, 3.1);
    a = a * 0.5;
  }
  return s;
}

// Distances along the ray to where it enters and leaves a sphere; x > y means a miss
fn sphere(ro: vec3<f32>, rd: vec3<f32>, c: vec3<f32>, r: f32) -> vec2<f32> {
  let oc = ro - c;
  let b = dot(oc, rd);
  let cc = dot(oc, oc) - r * r;
  let h = b * b - cc;
  if (h < 0.0) { return vec2<f32>(1.0, -1.0); }
  let s = sqrt(h);
  return vec2<f32>(-b - s, -b + s);
}

fn stars(d: vec3<f32>) -> vec3<f32> {
  var c = vec3<f32>(0.0);
  for (var l = 0; l < 2; l = l + 1) {
    let scale = 180.0 + f32(l) * 260.0;
    let p = d * scale;
    let cell = floor(p);
    let h = hash3(cell + f32(l) * 17.0);
    if (h > 0.93) {
      let jitter = vec3<f32>(hash3(cell + 1.3), hash3(cell + 7.1), hash3(cell + 3.7)) * 0.6 + 0.2;
      let dist = length(p - (cell + jitter));
      let b = pow(max(1.0 - dist * 2.2, 0.0), 6.0) * (h - 0.93) * 40.0;
      let tint = mix(vec3<f32>(0.7, 0.8, 1.0), vec3<f32>(1.0, 0.85, 0.7), hash3(cell + 5.0));
      c = c + tint * b;
    }
  }
  // Faint band of the galaxy
  let band = exp(-pow(dot(d, normalize(vec3<f32>(0.3, 0.9, -0.3))) * 4.0, 2.0));
  c = c + vec3<f32>(0.05, 0.05, 0.07) * band * fbm(d * 6.0, 4);
  return c;
}

fn earth_fixed(n: vec3<f32>) -> vec3<f32> {
  // rotate the world-space normal into Earth's spinning frame (around +Y)
  let c = u.spin.x;
  let s = u.spin.y;
  return vec3<f32>(c * n.x + s * n.z, n.y, -s * n.x + c * n.z);
}

fn earth_surface(n: vec3<f32>, view: vec3<f32>) -> vec3<f32> {
  let q = earth_fixed(n);
  let sun = u.sun.xyz;
  let ndl = dot(n, sun);
  let h = fbm(q * 3.0, 8);
  let lat = abs(q.y);
  var land = smoothstep(0.535, 0.545, h);
  var col = mix(vec3<f32>(0.01, 0.04, 0.12), vec3<f32>(0.02, 0.09, 0.2), smoothstep(0.35, 0.5, h));
  let green = mix(vec3<f32>(0.05, 0.13, 0.04), vec3<f32>(0.25, 0.2, 0.1), smoothstep(0.56, 0.7, h));
  let desert = vec3<f32>(0.45, 0.36, 0.22);
  let dry = smoothstep(0.1, 0.35, lat) * (1.0 - smoothstep(0.4, 0.55, lat)) * fbm(q * 5.0 + 4.0, 3);
  col = mix(col, mix(green, desert, smoothstep(0.25, 0.45, dry)), land);
  let ice = smoothstep(0.82, 0.9, lat + (fbm(q * 8.0, 3) - 0.5) * 0.1);
  col = mix(col, vec3<f32>(0.8, 0.85, 0.9), ice);

  var lit = col * max(ndl, 0.0);
  // Sun glint on water
  let hv = normalize(sun - view);
  lit = lit + vec3<f32>(1.0, 0.9, 0.7) * pow(max(dot(n, hv), 0.0), 120.0) * (1.0 - land) * (1.0 - ice) * 0.8 * step(0.0, ndl);

  // Clouds drift slowly over the surface and cast a soft shadow
  if (u.params.y > 0.5) {
    let cq = q * 3.0 + vec3<f32>(u.spin.z * 0.0004, 0.0, 0.0);
    let cl = smoothstep(0.5, 0.75, fbm(cq + fbm(cq * 2.0, 3), 5));
    lit = lit * (1.0 - cl * 0.5);
    lit = mix(lit, vec3<f32>(0.9) * max(ndl + 0.1, 0.0), cl * 0.85);
    land = land * (1.0 - cl);
  }
  // City lights on the night side
  if (u.params.z > 0.5) {
    let night = smoothstep(0.05, -0.15, ndl);
    let city = smoothstep(0.62, 0.8, fbm(q * 40.0, 3)) * smoothstep(0.5, 0.6, h) * (1.0 - ice);
    lit = lit + vec3<f32>(1.0, 0.65, 0.3) * city * night * land * 0.5;
  }
  return lit;
}

fn moon_surface(n: vec3<f32>) -> vec3<f32> {
  let g = fbm(n * 5.0, 5);
  let craters = smoothstep(0.55, 0.7, fbm(n * 14.0 + 3.0, 3));
  let base = mix(vec3<f32>(0.28), vec3<f32>(0.5), g) * (1.0 - craters * 0.3);
  return base * max(dot(n, u.sun.xyz), 0.0);
}

// ---- atmosphere: single scattering, ray-marched ----
const BETA_R: vec3<f32> = vec3<f32>(5.8e-3, 13.5e-3, 33.1e-3);
const BETA_M: f32 = 21e-3;
const H_R: f32 = 8.0;
const H_M: f32 = 1.2;

fn densities(p: vec3<f32>) -> vec2<f32> {
  let h = max(length(p - u.earth.xyz) - u.earth.w, 0.0);
  return vec2<f32>(exp(-h / H_R), exp(-h / H_M)) * u.params.w;
}

// Optical depth from p towards the sun, or a huge number if Earth is in the way
fn sun_depth(p: vec3<f32>) -> vec2<f32> {
  let sd = u.sun.xyz;
  let g = sphere(p, sd, u.earth.xyz, u.earth.w);
  if (g.x <= g.y && g.x > 0.0) { return vec2<f32>(1e9); }
  let a = sphere(p, sd, u.earth.xyz, u.earth.w + ATMO);
  let len = max(a.y, 0.0);
  let steps = 6;
  let ds = len / f32(steps);
  var od = vec2<f32>(0.0);
  for (var k = 0; k < steps; k = k + 1) {
    od = od + densities(p + sd * ((f32(k) + 0.5) * ds)) * ds;
  }
  return od;
}

struct Scatter { light: vec3<f32>, trans: vec3<f32> };

fn atmosphere(ro: vec3<f32>, rd: vec3<f32>, t_end: f32) -> Scatter {
  var s: Scatter;
  s.light = vec3<f32>(0.0);
  s.trans = vec3<f32>(1.0);
  let a = sphere(ro, rd, u.earth.xyz, u.earth.w + ATMO);
  if (a.x > a.y || a.y < 0.0) { return s; }
  let t0 = max(a.x, 0.0);
  let t1 = min(a.y, t_end);
  if (t1 <= t0) { return s; }
  let steps = 16;
  let ds = (t1 - t0) / f32(steps);
  var od = vec2<f32>(0.0);
  var sum_r = vec3<f32>(0.0);
  var sum_m = vec3<f32>(0.0);
  for (var k = 0; k < steps; k = k + 1) {
    let p = ro + rd * (t0 + (f32(k) + 0.5) * ds);
    let d = densities(p) * ds;
    od = od + d;
    let ls = sun_depth(p);
    if (ls.x < 1e8) {
      let tau = BETA_R * (od.x + ls.x) + BETA_M * 1.1 * (od.y + ls.y);
      let att = exp(-tau);
      sum_r = sum_r + att * d.x;
      sum_m = sum_m + att * d.y;
    }
  }
  let mu = dot(rd, u.sun.xyz);
  let pr = 3.0 / (16.0 * PI) * (1.0 + mu * mu);
  let g = 0.76;
  let pm = 3.0 / (8.0 * PI) * ((1.0 - g * g) * (1.0 + mu * mu)) / ((2.0 + g * g) * pow(1.0 + g * g - 2.0 * g * mu, 1.5));
  s.light = (sum_r * BETA_R * pr + sum_m * BETA_M * pm) * u.sun.w;
  s.trans = exp(-(BETA_R * od.x + BETA_M * 1.1 * od.y));
  return s;
}

fn aces(x: vec3<f32>) -> vec3<f32> {
  return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment fn fs(i: VO) -> @location(0) vec4<f32> {
  let rd = normalize(u.cam_f.xyz + u.cam_r.xyz * i.ndc.x + u.cam_u.xyz * i.ndc.y);
  let ro = vec3<f32>(0.0);

  var col = stars(rd);
  let sdot = dot(rd, u.sun.xyz);
  col = col + vec3<f32>(1.0, 0.95, 0.85) * (smoothstep(0.99996, 0.99999, sdot) * 60.0 + pow(max(sdot, 0.0), 6000.0) * 2.0);

  var t_hit = 1e9;
  let m = sphere(ro, rd, u.moon.xyz, u.moon.w);
  if (m.x <= m.y && m.x > 0.0) {
    t_hit = m.x;
    col = moon_surface(normalize(rd * m.x - u.moon.xyz)) * u.sun.w * 0.3183;
  }
  let e = sphere(ro, rd, u.earth.xyz, u.earth.w);
  if (e.x <= e.y && e.x > 0.0 && e.x < t_hit) {
    t_hit = e.x;
    col = earth_surface(normalize(rd * e.x - u.earth.xyz), rd) * u.sun.w * 0.3183;
  }
  if (u.params.x > 0.5) {
    let sc = atmosphere(ro, rd, t_hit);
    col = col * sc.trans + sc.light;
  }
  var c = aces(col * u.spin.w);
  if (GAMMA_OUT) { c = pow(c, vec3<f32>(1.0 / 2.2)); }
  return vec4<f32>(c, 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default, Debug)]
pub struct Uniforms {
    pub cam_f: [f32; 4],
    pub cam_r: [f32; 4],
    pub cam_u: [f32; 4],
    pub earth: [f32; 4],
    pub moon: [f32; 4],
    pub sun: [f32; 4],
    pub spin: [f32; 4],
    pub params: [f32; 4],
}

struct Resources {
    pipeline: wgpu::RenderPipeline,
    slots: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
}

/// Call once with eframe's GPU state before drawing any screen
pub fn init(rs: &egui_wgpu::RenderState) {
    if rs.renderer.read().callback_resources.get::<Resources>().is_some() { return; }
    let device = &rs.device;
    let gamma = if rs.target_format.is_srgb() { "false" } else { "true" };
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("space"), source: wgpu::ShaderSource::Wgsl(SPACE_WGSL.replace("GAMMA_OUT", gamma).into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("space uniforms"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let slots = (0..SLOTS).map(|_| {
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("space slot"), size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("space slot"), layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }],
        });
        (buf, bind)
    }).collect();
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("space"), bind_group_layouts: &[&layout], push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("space"),
        layout: Some(&pl),
        vertex: wgpu::VertexState { module: &module, entry_point: "vs", buffers: &[], compilation_options: Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: &module, entry_point: "fs", compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: rs.target_format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });
    rs.renderer.write().callback_resources.insert(Resources { pipeline, slots });
}

/// One camera screen to draw this frame
pub struct View { pub slot: usize, pub uniforms: Uniforms }

impl CallbackTrait for View {
    fn prepare(&self, _device: &wgpu::Device, queue: &wgpu::Queue, _sd: &ScreenDescriptor,
               _encoder: &mut wgpu::CommandEncoder, resources: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        if let Some(r) = resources.get::<Resources>() {
            queue.write_buffer(&r.slots[self.slot % SLOTS].0, 0, bytemuck::bytes_of(&self.uniforms));
        }
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, rp: &mut wgpu::RenderPass<'static>, resources: &CallbackResources) {
        let Some(r) = resources.get::<Resources>() else { return };
        rp.set_pipeline(&r.pipeline);
        rp.set_bind_group(0, &r.slots[self.slot % SLOTS].1, &[]);
        rp.draw(0..3, 0..1);
    }
}

pub fn draw(ui: &egui::Ui, rect: egui::Rect, view: View) {
    ui.painter().add(egui_wgpu::Callback::new_paint_callback(rect, view));
}
