//! GPU renderer for the open world (Metal on Mac via wgpu).
//! Draws into an offscreen HDR image with depth, then tone-maps it into the egui window.
use super::terrain::{ChunkData, Instance, Vertex};
use crate::math::Vec3;
use bytemuck::{Pod, Zeroable};
use eframe::egui;
use eframe::egui_wgpu::{self, CallbackResources, CallbackTrait, ScreenDescriptor};
use eframe::wgpu::{self, util::DeviceExt};
use std::sync::Arc;

const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

const WORLD_WGSL: &str = r#"
struct U {
  view_proj: mat4x4<f32>,
  cam_pos: vec4<f32>,
  cam_f: vec4<f32>,
  cam_r: vec4<f32>,
  cam_u: vec4<f32>,
  sun_dir: vec4<f32>,
  sun_col: vec4<f32>,
  zenith: vec4<f32>,
  horizon: vec4<f32>,
  params: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;

fn sky(d: vec3<f32>, sun: bool) -> vec3<f32> {
  var c = mix(u.horizon.rgb, u.zenith.rgb, sqrt(clamp(d.y, 0.0, 1.0)));
  if (d.y < 0.0) { c = mix(u.horizon.rgb, u.horizon.rgb * 0.55, clamp(-d.y * 4.0, 0.0, 1.0)); }
  if (sun) {
    let s = max(dot(d, u.sun_dir.xyz), 0.0);
    c = c + u.sun_col.rgb * (pow(s, 900.0) * 18.0 + pow(s, 10.0) * 0.25) * u.sun_dir.w;
  }
  return c;
}

fn light(base: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
  var ndl = max(dot(n, u.sun_dir.xyz), 0.0);
  if (u.params.z > 0.5) { ndl = smoothstep(0.0, 0.06, ndl) * 0.55 + smoothstep(0.45, 0.5, ndl) * 0.45; }
  let hemi = mix(u.horizon.rgb * 0.45, u.zenith.rgb, n.y * 0.5 + 0.5) * u.params.x;
  return base * (hemi + u.sun_col.rgb * ndl * u.sun_dir.w);
}

fn fog(c: vec3<f32>, rel: vec3<f32>) -> vec3<f32> {
  let d = length(rel);
  let f = clamp(1.0 - exp(-d * u.horizon.w), 0.0, 1.0);
  return mix(c, sky(rel / max(d, 0.001), false), f);
}

struct VIn { @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) color: vec3<f32> };
struct VOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) rel: vec3<f32>,
  @location(1) normal: vec3<f32>,
  @location(2) color: vec3<f32>,
};

@vertex fn vs_terrain(v: VIn) -> VOut {
  var o: VOut;
  let rel = v.pos - u.cam_pos.xyz;
  o.clip = u.view_proj * vec4<f32>(rel, 1.0);
  o.rel = rel;
  o.normal = v.normal;
  o.color = v.color;
  return o;
}

@fragment fn fs_lit(i: VOut) -> @location(0) vec4<f32> {
  let c = light(i.color, normalize(i.normal));
  return vec4<f32>(fog(c, i.rel), 1.0);
}

struct IIn { @location(3) ipos: vec3<f32>, @location(4) scale: f32, @location(5) icol: vec3<f32>, @location(6) rot: f32 };

@vertex fn vs_inst(v: VIn, inst: IIn) -> VOut {
  let cr = cos(inst.rot);
  let sr = sin(inst.rot);
  let p = vec3<f32>(v.pos.x * cr - v.pos.z * sr, v.pos.y, v.pos.x * sr + v.pos.z * cr) * inst.scale;
  let n = vec3<f32>(v.normal.x * cr - v.normal.z * sr, v.normal.y, v.normal.x * sr + v.normal.z * cr);
  let sway = sin(u.cam_pos.w * 1.3 + inst.ipos.x * 0.3 + inst.ipos.z * 0.2) * 0.04 * max(v.pos.y, 0.0);
  let world = inst.ipos + p + vec3<f32>(sway, 0.0, 0.0);
  var col = v.color;
  if (v.color.x < 0.0) { col = inst.icol * v.color.y; }
  var o: VOut;
  let rel = world - u.cam_pos.xyz;
  o.clip = u.view_proj * vec4<f32>(rel, 1.0);
  o.rel = rel;
  o.normal = n;
  o.color = col;
  return o;
}

struct SOut { @builtin(position) clip: vec4<f32>, @location(0) ndc: vec2<f32> };

@vertex fn vs_sky(@builtin(vertex_index) i: u32) -> SOut {
  let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  let p = uv * 2.0 - 1.0;
  var o: SOut;
  o.clip = vec4<f32>(p, 0.0, 1.0);
  o.ndc = p;
  return o;
}

@fragment fn fs_sky(i: SOut) -> @location(0) vec4<f32> {
  let d = normalize(u.cam_f.xyz + u.cam_r.xyz * i.ndc.x + u.cam_u.xyz * i.ndc.y);
  return vec4<f32>(sky(d, true), 1.0);
}

@vertex fn vs_water(@builtin(vertex_index) i: u32) -> VOut {
  var corners = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
  let k = corners[i] * 80000.0;
  let world = vec3<f32>(u.cam_pos.x + k.x, u.params.y, u.cam_pos.z + k.y);
  var o: VOut;
  let rel = world - u.cam_pos.xyz;
  o.clip = u.view_proj * vec4<f32>(rel, 1.0);
  o.rel = rel;
  o.normal = vec3<f32>(0.0, 1.0, 0.0);
  o.color = vec3<f32>(0.03, 0.16, 0.22);
  return o;
}

@fragment fn fs_water(i: VOut) -> @location(0) vec4<f32> {
  let t = u.cam_pos.w;
  let wp = i.rel + u.cam_pos.xyz;
  let n = normalize(vec3<f32>(sin(wp.x * 0.15 + t) * 0.04 + sin(wp.z * 0.23 + t * 1.3) * 0.03, 1.0,
                              cos(wp.z * 0.17 - t) * 0.04));
  let v = normalize(i.rel);
  let r = reflect(v, n);
  let fres = 0.04 + 0.96 * pow(1.0 - max(dot(-v, n), 0.0), 5.0);
  let deep = light(i.color, n);
  let c = mix(deep, sky(vec3<f32>(r.x, abs(r.y), r.z), true), fres);
  return vec4<f32>(fog(c, i.rel), 1.0);
}
"#;

const BLIT_WGSL: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
struct VO { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex fn vs(@builtin(vertex_index) i: u32) -> VO {
  let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  var o: VO;
  o.p = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
  o.uv = vec2<f32>(uv.x, 1.0 - uv.y);
  return o;
}

fn aces(x: vec3<f32>) -> vec3<f32> {
  return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment fn fs(i: VO) -> @location(0) vec4<f32> {
  var c = aces(textureSample(tex, samp, i.uv).rgb);
  let d = i.uv - vec2<f32>(0.5, 0.5);
  c = c * (1.0 - dot(d, d) * 0.45);
  if (GAMMA_OUT) { c = pow(c, vec3<f32>(1.0 / 2.2)); }
  return vec4<f32>(c, 1.0);
}
"#;

// ---------- small math helpers ----------
type Mat4 = [[f32; 4]; 4]; // column-major

fn mat_mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut m = [[0.0; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            m[c][r] = (0..4).map(|k| a[k][r] * b[c][k]).sum();
        }
    }
    m
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 { a * (1.0 - t) + b * t }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Uniforms {
    view_proj: Mat4,
    cam_pos: [f32; 4],
    cam_f: [f32; 4],
    cam_r: [f32; 4],
    cam_u: [f32; 4],
    sun_dir: [f32; 4],
    sun_col: [f32; 4],
    zenith: [f32; 4],
    horizon: [f32; 4],
    params: [f32; 4],
}

/// Camera and look settings for one frame
#[derive(Clone, Copy)]
pub struct View {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov: f32,
    pub time: f32,
    pub sun_elevation: f32, // degrees
    pub sun_azimuth: f32,   // degrees
    pub fog: f32,           // fog density per metre
    pub ambient: f32,
    pub toon: bool,
}

fn v4(v: Vec3, w: f32) -> [f32; 4] { [v.x, v.y, v.z, w] }

impl View {
    pub fn forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), -self.yaw.cos() * self.pitch.cos())
    }
    pub fn flat_forward(&self) -> Vec3 { Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos()) }
    pub fn flat_right(&self) -> Vec3 { Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()) }

    pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let f = self.forward();
        let r = f.cross(Vec3::new(0.0, 1.0, 0.0)).normalize();
        (f, r, r.cross(f))
    }

    pub fn sun_dir(&self) -> Vec3 {
        let (el, az) = (self.sun_elevation.to_radians(), self.sun_azimuth.to_radians());
        Vec3::new(el.cos() * az.sin(), el.sin(), -el.cos() * az.cos())
    }

    /// Is a box (in world space) at least partly inside the camera's view?
    pub fn visible(&self, aspect: f32, lo: Vec3, hi: Vec3) -> bool {
        let (f, r, u) = self.basis();
        let tv = (self.fov * 0.5).tan() * 1.1;
        let th = tv * aspect;
        let planes = [f * th - r, f * th + r, f * tv - u, f * tv + u, f];
        for n in planes {
            let pv = Vec3::new(if n.x >= 0.0 { hi.x } else { lo.x },
                               if n.y >= 0.0 { hi.y } else { lo.y },
                               if n.z >= 0.0 { hi.z } else { lo.z });
            if (pv - self.pos).dot(n) < -1.0 { return false; }
        }
        true
    }

    pub fn uniforms(&self, aspect: f32) -> Uniforms {
        let (f, r, u) = self.basis();
        // Rotation-only view matrix (positions are sent relative to the camera)
        let view: Mat4 = [[r.x, u.x, -f.x, 0.0], [r.y, u.y, -f.y, 0.0], [r.z, u.z, -f.z, 0.0], [0.0, 0.0, 0.0, 1.0]];
        // Reversed-Z infinite perspective: near = 1, infinity = 0 (great precision far away)
        let near = 0.1;
        let fl = 1.0 / (self.fov * 0.5).tan();
        let proj: Mat4 = [[fl / aspect, 0.0, 0.0, 0.0], [0.0, fl, 0.0, 0.0], [0.0, 0.0, 0.0, -1.0], [0.0, 0.0, near, 0.0]];

        let sun = self.sun_dir();
        let s = sun.y;
        let day = smooth(-0.15, 0.25, s);
        let dusk = (1.0 - (s.abs() * 4.0).min(1.0)) * smooth(-0.3, 0.0, s);
        let zenith = lerp(Vec3::new(0.01, 0.015, 0.04), Vec3::new(0.22, 0.45, 0.95), day);
        let horizon = lerp(lerp(Vec3::new(0.02, 0.03, 0.07), Vec3::new(0.75, 0.84, 0.98), day),
                           Vec3::new(1.0, 0.45, 0.15), dusk * 0.8);
        let sun_col = lerp(Vec3::new(1.0, 0.95, 0.85), Vec3::new(1.0, 0.55, 0.25), dusk);
        let sun_vis = smooth(-0.05, 0.08, s);
        let tan = (self.fov * 0.5).tan();

        Uniforms {
            view_proj: mat_mul(&proj, &view),
            cam_pos: v4(self.pos, self.time),
            cam_f: v4(f, 0.0),
            cam_r: v4(r * (tan * aspect), 0.0),
            cam_u: v4(u * tan, 0.0),
            sun_dir: v4(sun, 1.6 * sun_vis),
            sun_col: v4(sun_col, 0.0),
            zenith: v4(zenith, 0.0),
            horizon: v4(horizon, self.fog),
            params: [self.ambient, super::terrain::WATER, if self.toon { 1.0 } else { 0.0 }, 0.0],
        }
    }
}

// ---------- meshes for instanced objects ----------
fn push_tri(v: &mut Vec<Vertex>, a: Vec3, b: Vec3, c: Vec3, col: [f32; 3], center: Vec3) {
    let mut n = (b - a).cross(c - a).normalize();
    let mid = (a + b + c) * (1.0 / 3.0);
    let (b, c) = if n.dot(mid - center) < 0.0 { n = -n; (c, b) } else { (b, c) };
    for p in [a, b, c] { v.push(Vertex { pos: [p.x, p.y, p.z], normal: [n.x, n.y, n.z], color: col }); }
}

fn cone(v: &mut Vec<Vertex>, y0: f32, h: f32, r: f32, sides: usize, col: [f32; 3]) {
    let apex = Vec3::new(0.0, y0 + h, 0.0);
    let center = Vec3::new(0.0, y0 + h * 0.3, 0.0);
    for k in 0..sides {
        let (a0, a1) = (k as f32 / sides as f32 * 6.283, (k + 1) as f32 / sides as f32 * 6.283);
        let p0 = Vec3::new(a0.cos() * r, y0, a0.sin() * r);
        let p1 = Vec3::new(a1.cos() * r, y0, a1.sin() * r);
        push_tri(v, p0, apex, p1, col, center);
        push_tri(v, p0, p1, Vec3::new(0.0, y0, 0.0), col, apex); // underside
    }
}

fn tree_mesh() -> Vec<Vertex> {
    let mut v = Vec::new();
    let bark = [0.40, 0.27, 0.15];
    let (sides, r, h) = (6, 0.22, 2.2);
    let center = Vec3::new(0.0, h * 0.5, 0.0);
    for k in 0..sides {
        let (a0, a1) = (k as f32 / sides as f32 * 6.283, (k + 1) as f32 / sides as f32 * 6.283);
        let (b0, b1) = (Vec3::new(a0.cos() * r, 0.0, a0.sin() * r), Vec3::new(a1.cos() * r, 0.0, a1.sin() * r));
        let (t0, t1) = (b0 + Vec3::new(0.0, h, 0.0), b1 + Vec3::new(0.0, h, 0.0));
        push_tri(&mut v, b0, t0, b1, bark, center);
        push_tri(&mut v, b1, t0, t1, bark, center);
    }
    // x < 0 means "use the instance colour", y is a brightness multiplier
    cone(&mut v, 1.6, 3.2, 1.9, 8, [-1.0, 0.85, 0.0]);
    cone(&mut v, 3.2, 2.8, 1.4, 8, [-1.0, 1.0, 0.0]);
    cone(&mut v, 4.6, 2.0, 0.9, 8, [-1.0, 1.15, 0.0]);
    v
}

fn rock_mesh() -> Vec<Vertex> {
    let mut v = Vec::new();
    let col = [-1.0, 1.0, 0.0];
    let top = Vec3::new(0.1, 0.7, 0.0);
    let bottom = Vec3::new(0.0, -0.3, 0.0);
    let radii = [1.0, 0.8, 1.1, 0.9, 0.95, 0.85];
    let ring: Vec<Vec3> = radii.iter().enumerate().map(|(k, r)| {
        let a = k as f32 / radii.len() as f32 * 6.283;
        Vec3::new(a.cos() * r, 0.1 + (k % 2) as f32 * 0.12, a.sin() * r)
    }).collect();
    let center = Vec3::new(0.0, 0.15, 0.0);
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        push_tri(&mut v, a, top, b, col, center);
        push_tri(&mut v, a, b, bottom, col, center);
    }
    v
}

// ---------- GPU resources ----------
/// One terrain chunk on the GPU
pub struct GpuChunk {
    pub vbuf: wgpu::Buffer,
    pub ibuf: wgpu::Buffer,
    pub count: u32,
    pub trees: Option<(wgpu::Buffer, u32)>,
    pub rocks: Option<(wgpu::Buffer, u32)>,
    pub lod: usize,
    pub tris: u32,
}

fn inst_buf(device: &wgpu::Device, data: &[Instance]) -> Option<(wgpu::Buffer, u32)> {
    if data.is_empty() { return None; }
    let b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("instances"), contents: bytemuck::cast_slice(data), usage: wgpu::BufferUsages::VERTEX,
    });
    Some((b, data.len() as u32))
}

pub fn upload(device: &wgpu::Device, d: &ChunkData) -> GpuChunk {
    let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("chunk verts"), contents: bytemuck::cast_slice(&d.verts), usage: wgpu::BufferUsages::VERTEX,
    });
    let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("chunk indices"), contents: bytemuck::cast_slice(&d.indices), usage: wgpu::BufferUsages::INDEX,
    });
    GpuChunk { vbuf, ibuf, count: d.indices.len() as u32, trees: inst_buf(device, &d.trees),
               rocks: inst_buf(device, &d.rocks), lod: d.lod, tris: d.indices.len() as u32 / 3 }
}

struct Targets { size: [u32; 2], color: wgpu::TextureView, depth: wgpu::TextureView, blit_bind: wgpu::BindGroup }

struct Resources {
    sky: wgpu::RenderPipeline,
    terrain: wgpu::RenderPipeline,
    inst: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
    blit: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    ubind: wgpu::BindGroup,
    blit_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    tree: (wgpu::Buffer, u32),
    rock: (wgpu::Buffer, u32),
    targets: Option<Targets>,
}

const V_ATTR: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3];
const I_ATTR: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![3 => Float32x3, 4 => Float32, 5 => Float32x3, 6 => Float32];

fn vert_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout { array_stride: 36, step_mode: wgpu::VertexStepMode::Vertex, attributes: &V_ATTR }
}
fn inst_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout { array_stride: 32, step_mode: wgpu::VertexStepMode::Instance, attributes: &I_ATTR }
}

#[allow(clippy::too_many_arguments)]
fn pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, module: &wgpu::ShaderModule, vs: &str, fs: &str,
            buffers: &[wgpu::VertexBufferLayout], format: wgpu::TextureFormat,
            depth: Option<(bool, wgpu::CompareFunction)>) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(vs),
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: vs, buffers, compilation_options: Default::default() },
        fragment: Some(wgpu::FragmentState {
            module, entry_point: fs, compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
        depth_stencil: depth.map(|(write, cmp)| wgpu::DepthStencilState {
            format: DEPTH, depth_write_enabled: write, depth_compare: cmp,
            stencil: Default::default(), bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

/// Call once at startup with eframe's GPU state
pub fn init(rs: &egui_wgpu::RenderState) {
    let device = &rs.device;
    let world = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("world"), source: wgpu::ShaderSource::Wgsl(WORLD_WGSL.into()),
    });
    let gamma = if rs.target_format.is_srgb() { "false" } else { "true" };
    let blit_src = BLIT_WGSL.replace("GAMMA_OUT", gamma);
    let blit_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("blit"), source: wgpu::ShaderSource::Wgsl(blit_src.into()),
    });

    let ulayout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("uniforms"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("uniforms"), size: std::mem::size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
    });
    let ubind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("uniforms"), layout: &ulayout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
    });
    let wlayout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("world"), bind_group_layouts: &[&ulayout], push_constant_ranges: &[],
    });

    let gt = wgpu::CompareFunction::Greater; // reversed-Z
    let sky = pipeline(device, &wlayout, &world, "vs_sky", "fs_sky", &[], HDR, Some((false, wgpu::CompareFunction::Always)));
    let terrain = pipeline(device, &wlayout, &world, "vs_terrain", "fs_lit", &[vert_layout()], HDR, Some((true, gt)));
    let inst = pipeline(device, &wlayout, &world, "vs_inst", "fs_lit", &[vert_layout(), inst_layout()], HDR, Some((true, gt)));
    let water = pipeline(device, &wlayout, &world, "vs_water", "fs_water", &[], HDR, Some((true, gt)));

    let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("blit"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0, visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2, multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1, visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None,
            },
        ],
    });
    let blayout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("blit"), bind_group_layouts: &[&blit_layout], push_constant_ranges: &[],
    });
    let blit = pipeline(device, &blayout, &blit_mod, "vs", "fs", &[], rs.target_format, None);
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default()
    });

    let mk = |v: Vec<Vertex>| {
        let n = v.len() as u32;
        (device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh"), contents: bytemuck::cast_slice(&v), usage: wgpu::BufferUsages::VERTEX,
        }), n)
    };
    let res = Resources {
        sky, terrain, inst, water, blit, ubuf, ubind, blit_layout, sampler,
        tree: mk(tree_mesh()), rock: mk(rock_mesh()), targets: None,
    };
    rs.renderer.write().callback_resources.insert(res);
}

fn make_targets(device: &wgpu::Device, r: &Resources, size: [u32; 2]) -> Targets {
    let ext = wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 };
    let tex = |format, usage| device.create_texture(&wgpu::TextureDescriptor {
        label: Some("world target"), size: ext, mip_level_count: 1, sample_count: 1,
        dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[],
    }).create_view(&Default::default());
    let color = tex(HDR, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
    let depth = tex(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let blit_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("blit"), layout: &r.blit_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&color) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&r.sampler) },
        ],
    });
    Targets { size, color, depth, blit_bind }
}

/// Everything needed to draw one frame
pub struct Frame {
    pub uniforms: Uniforms,
    pub chunks: Vec<Arc<GpuChunk>>,
    pub size: [u32; 2], // render resolution in pixels
    pub vegetation: bool,
}

impl CallbackTrait for Frame {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue, _sd: &ScreenDescriptor,
               encoder: &mut wgpu::CommandEncoder, resources: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let Some(r) = resources.get_mut::<Resources>() else { return Vec::new(); };
        let size = [self.size[0].max(1), self.size[1].max(1)];
        if r.targets.as_ref().map(|t| t.size != size).unwrap_or(true) {
            let t = make_targets(device, r, size);
            r.targets = Some(t);
        }
        queue.write_buffer(&r.ubuf, 0, bytemuck::bytes_of(&self.uniforms));
        let t = r.targets.as_ref().unwrap();

        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("world"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &t.color, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &t.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rp.set_bind_group(0, &r.ubind, &[]);
        rp.set_pipeline(&r.sky);
        rp.draw(0..3, 0..1);

        rp.set_pipeline(&r.terrain);
        for c in &self.chunks {
            rp.set_vertex_buffer(0, c.vbuf.slice(..));
            rp.set_index_buffer(c.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..c.count, 0, 0..1);
        }

        if self.vegetation {
            rp.set_pipeline(&r.inst);
            rp.set_vertex_buffer(0, r.tree.0.slice(..));
            for c in &self.chunks {
                if let Some((b, n)) = &c.trees { rp.set_vertex_buffer(1, b.slice(..)); rp.draw(0..r.tree.1, 0..*n); }
            }
            rp.set_vertex_buffer(0, r.rock.0.slice(..));
            for c in &self.chunks {
                if let Some((b, n)) = &c.rocks { rp.set_vertex_buffer(1, b.slice(..)); rp.draw(0..r.rock.1, 0..*n); }
            }
        }

        rp.set_pipeline(&r.water);
        rp.draw(0..6, 0..1);
        drop(rp);
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, render_pass: &mut wgpu::RenderPass<'static>, resources: &CallbackResources) {
        let Some(r) = resources.get::<Resources>() else { return; };
        if let Some(t) = &r.targets {
            render_pass.set_pipeline(&r.blit);
            render_pass.set_bind_group(0, &t.blit_bind, &[]);
            render_pass.draw(0..3, 0..1);
        }
    }
}

/// Queue the world for drawing inside `rect`
pub fn draw(ui: &egui::Ui, rect: egui::Rect, frame: Frame) {
    ui.painter().add(egui_wgpu::Callback::new_paint_callback(rect, frame));
}
