//! Terrain tiles: heights, colours, meshes and vegetation.
//! A tile at level L is CHUNK * 2^L metres wide but always has the same number of cells,
//! so far-away land costs about the same to draw as nearby land.
use super::noise::{fbm, hash01, perlin, ridged};
use bytemuck::{Pod, Zeroable};

pub const CHUNK: f32 = 64.0;   // size of the smallest tile in metres
pub const MAX_LEVEL: usize = 9; // largest tile: 64 m * 2^9 = 32 km
pub const WATER: f32 = 0.0;

pub fn tile_size(level: usize) -> f32 { CHUNK * (1u32 << level) as f32 }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex { pub pos: [f32; 3], pub normal: [f32; 3], pub color: [f32; 3] }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Instance { pub pos: [f32; 3], pub scale: f32, pub color: [f32; 3], pub rot: f32 }

/// cx/cz = tile index at this level, lod = level
pub struct ChunkData {
    pub cx: i32,
    pub cz: i32,
    pub lod: usize,
    pub verts: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub trees: Vec<Instance>,
    pub rocks: Vec<Instance>,
    pub min_y: f32,
    pub max_y: f32,
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Ground height in metres at a world position
pub fn height(x: f32, z: f32, seed: u32) -> f32 {
    let c = fbm(x * 0.0006, z * 0.0006, seed, 4);
    let hills = fbm(x * 0.004, z * 0.004, seed.wrapping_add(1), 5) * 18.0;
    let mask = smooth(0.05, 0.45, c);
    let mtn = ridged(x * 0.0018, z * 0.0018, seed.wrapping_add(2), 5) * 260.0 * mask;
    c * 60.0 + hills * (0.4 + mask) + mtn + 8.0
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub fn surface_color(h: f32, ny: f32, x: f32, z: f32, seed: u32) -> [f32; 3] {
    let n = perlin(x * 0.05, z * 0.05, seed.wrapping_add(9));
    let grass = mix([0.26, 0.46, 0.18], [0.36, 0.55, 0.22], n * 0.5 + 0.5);
    let alpine = [0.32, 0.38, 0.24];
    let rock = mix([0.40, 0.38, 0.36], [0.50, 0.47, 0.43], n * 0.5 + 0.5);
    let snow = [0.92, 0.94, 0.97];
    let sand = [0.78, 0.72, 0.52];
    let mut c = mix(grass, alpine, smooth(90.0, 150.0, h));
    c = mix(c, rock, smooth(0.82, 0.68, ny));
    c = mix(c, snow, smooth(175.0, 205.0, h + n * 25.0) * smooth(0.6, 0.8, ny));
    c = mix(c, sand, smooth(WATER + 2.5, WATER + 0.5, h));
    c
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

/// Builds one tile. Runs on background threads.
pub fn build_chunk(tx: i32, tz: i32, level: usize, res: usize, seed: u32) -> ChunkData {
    let res = res.max(4);
    let size = tile_size(level);
    let step = size / res as f32;
    let (ox, oz) = (tx as f32 * size, tz as f32 * size);

    let n = res + 3;
    let mut hs = vec![0.0f32; n * n];
    for j in 0..n {
        for i in 0..n {
            hs[j * n + i] = height(ox + (i as f32 - 1.0) * step, oz + (j as f32 - 1.0) * step, seed);
        }
    }

    let mut verts = Vec::with_capacity((res + 1) * (res + 1) + 4 * res);
    let mut indices = Vec::with_capacity(res * res * 6 + 4 * res * 6);
    let (mut min_y, mut max_y) = (f32::MAX, f32::MIN);
    for j in 0..=res {
        for i in 0..=res {
            let h = hs[(j + 1) * n + i + 1];
            let (hl, hr) = (hs[(j + 1) * n + i], hs[(j + 1) * n + i + 2]);
            let (hd, hu) = (hs[j * n + i + 1], hs[(j + 2) * n + i + 1]);
            let normal = normalize([hl - hr, 2.0 * step, hd - hu]);
            let (x, z) = (ox + i as f32 * step, oz + j as f32 * step);
            min_y = min_y.min(h);
            max_y = max_y.max(h);
            verts.push(Vertex { pos: [x, h, z], normal, color: surface_color(h, normal[1], x, z, seed) });
        }
    }
    let w = (res + 1) as u32;
    for j in 0..res as u32 {
        for i in 0..res as u32 {
            let a = j * w + i;
            let (b, c, d) = (a + 1, a + w, a + w + 1);
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    // Skirts hide gaps between tiles of different sizes
    let mut ring = Vec::with_capacity(4 * res);
    for i in 0..res { ring.push(i); }
    for j in 0..res { ring.push(j * (res + 1) + res); }
    for i in (1..=res).rev() { ring.push(res * (res + 1) + i); }
    for j in (1..=res).rev() { ring.push(j * (res + 1)); }
    let base = verts.len() as u32;
    let drop = 2.0 + step * 2.0;
    for &r in &ring {
        let mut v = verts[r];
        v.pos[1] -= drop;
        verts.push(v);
    }
    let len = ring.len() as u32;
    for k in 0..len {
        let k2 = (k + 1) % len;
        let (a, b) = (ring[k as usize] as u32, ring[k2 as usize] as u32);
        indices.extend_from_slice(&[a, b, base + k, b, base + k2, base + k]);
    }
    min_y -= drop;

    // Vegetation on a world-space 5 m grid, so every level shows the same trees (far levels a subset)
    let (mut trees, mut rocks) = (Vec::new(), Vec::new());
    if level <= 2 {
        let keep = [1.0, 0.45, 0.15][level];
        let grow = [1.0, 1.1, 1.25][level];
        let (gx0, gx1) = ((ox / 5.0).floor() as i32, ((ox + size) / 5.0).floor() as i32);
        let (gz0, gz1) = ((oz / 5.0).floor() as i32, ((oz + size) / 5.0).floor() as i32);
        for gz in gz0..gz1 {
            for gx in gx0..gx1 {
                let r1 = hash01(gx, gz, seed ^ 0xA5A5);
                let r2 = hash01(gx, gz, seed ^ 0x5A5A);
                let r3 = hash01(gx, gz, seed ^ 0x1234);
                if r3 > keep && level > 0 { continue; }
                let x = (gx as f32 + r1) * 5.0;
                let z = (gz as f32 + r2) * 5.0;
                let h = height(x, z, seed);
                if h < WATER + 2.0 || h > 165.0 { continue; }
                let slope = ((height(x + 1.0, z, seed) - h).powi(2) + (height(x, z + 1.0, seed) - h).powi(2)).sqrt();
                if slope > 0.8 { continue; }
                let forest = fbm(x * 0.003, z * 0.003, seed.wrapping_add(5), 3) * 0.5 + 0.5;
                let pick = hash01(gx, gz, seed ^ 0x7777);
                if pick < forest * forest * 0.9 {
                    let g = 0.8 + r2 * 0.4;
                    trees.push(Instance { pos: [x, h - 0.3, z], scale: (0.8 + r1 * 0.7) * grow,
                                          color: [0.16 * g, 0.38 * g, 0.16 * g], rot: r3 * 6.283 });
                } else if level == 0 && pick > 0.985 {
                    let gr = 0.45 + r1 * 0.15;
                    rocks.push(Instance { pos: [x, h - 0.2, z], scale: 0.5 + r2 * 1.5,
                                          color: [gr, gr * 0.97, gr * 0.93], rot: r1 * 6.283 });
                }
            }
        }
    }

    ChunkData { cx: tx, cz: tz, lod: level, verts, indices, trees, rocks, min_y, max_y }
}
