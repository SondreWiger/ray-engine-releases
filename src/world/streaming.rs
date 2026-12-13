//! Quadtree streaming: near the camera tiles are small and detailed, further away they double in
//! size each step. Tiles are built on background threads, uploaded under a per-frame budget,
//! cached, and evicted when unused. Missing tiles fall back to a loaded parent or children.
use super::gpu::{self, GpuChunk, View};
use super::terrain::{self, tile_size, ChunkData, MAX_LEVEL};
use crate::math::Vec3;
use eframe::wgpu;
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Arc};

pub struct Settings {
    pub view_km: f32,
    pub detail: f32,     // split a tile when closer than size * detail
    pub res: usize,      // cells per tile side
    pub uploads_per_frame: usize,
    pub max_jobs: usize,
    pub max_tiles: usize, // cache size
}

impl Default for Settings {
    fn default() -> Self { Self { view_km: 8.0, detail: 2.0, res: 32, uploads_per_frame: 8, max_jobs: 16, max_tiles: 4000 } }
}

#[derive(Default, Clone, Copy)]
pub struct Stats { pub loaded: usize, pub pending: usize, pub drawn: usize, pub tris: u64, pub trees: u64, pub mem_mb: f32, pub wanted: usize }

type Key = (usize, i32, i32); // level, tile x, tile z

struct Slot { gpu: Arc<GpuChunk>, min_y: f32, max_y: f32, bytes: usize, last_used: u64 }

pub struct Streamer {
    pub s: Settings,
    pub seed: u32,
    generation: u32,
    built_res: usize,
    tiles: HashMap<Key, Slot>,
    pending: HashSet<Key>,
    tx: mpsc::Sender<(u32, ChunkData)>,
    rx: mpsc::Receiver<(u32, ChunkData)>,
    ready: Vec<ChunkData>,
    frame: u64,
    pub stats: Stats,
}

fn rect_dist(px: f32, pz: f32, x0: f32, z0: f32, size: f32) -> f32 {
    let dx = (x0 - px).max(0.0).max(px - (x0 + size));
    let dz = (z0 - pz).max(0.0).max(pz - (z0 + size));
    (dx * dx + dz * dz).sqrt()
}

impl Streamer {
    pub fn new(seed: u32) -> Self {
        let (tx, rx) = mpsc::channel();
        Self { s: Settings::default(), seed, generation: 0, built_res: 32, tiles: HashMap::new(),
               pending: HashSet::new(), tx, rx, ready: Vec::new(), frame: 0, stats: Stats::default() }
    }

    pub fn reset(&mut self, seed: u32) {
        self.seed = seed;
        self.generation += 1;
        self.tiles.clear();
        self.pending.clear();
        self.ready.clear();
    }

    fn tile_dist(key: Key, pos: Vec3) -> f32 {
        let size = tile_size(key.0);
        let d = rect_dist(pos.x, pos.z, key.1 as f32 * size, key.2 as f32 * size, size);
        let h = (pos.y - 60.0).max(0.0); // high up, everything counts as further away
        (d * d + h * h).sqrt()
    }

    /// Which tiles should exist right now (the quadtree leaves), with distances
    fn select(&self, pos: Vec3) -> Vec<(Key, f32)> {
        let r = self.s.view_km * 1000.0;
        let t = tile_size(MAX_LEVEL);
        let mut stack = Vec::new();
        for tz in ((pos.z - r) / t).floor() as i32..=((pos.z + r) / t).floor() as i32 {
            for tx in ((pos.x - r) / t).floor() as i32..=((pos.x + r) / t).floor() as i32 {
                stack.push((MAX_LEVEL, tx, tz));
            }
        }
        let mut out = Vec::new();
        while let Some(key) = stack.pop() {
            let (l, tx, tz) = key;
            let size = tile_size(l);
            if rect_dist(pos.x, pos.z, tx as f32 * size, tz as f32 * size, size) > r { continue; }
            let d = Self::tile_dist(key, pos);
            if l > 0 && d < size * self.s.detail {
                for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] { stack.push((l - 1, tx * 2 + i, tz * 2 + j)); }
            } else {
                out.push((key, d));
            }
        }
        out
    }

    pub fn update(&mut self, device: &wgpu::Device, view: &View, aspect: f32) -> Vec<Arc<GpuChunk>> {
        self.frame += 1;
        if self.s.res != self.built_res { self.built_res = self.s.res; let s = self.seed; self.reset(s); }
        let pos = view.pos;

        while let Ok((g, d)) = self.rx.try_recv() {
            if g != self.generation { continue; }
            self.pending.remove(&(d.lod, d.cx, d.cz));
            self.ready.push(d);
        }

        // Upload nearest finished tiles first, within the per-frame budget
        self.ready.sort_by(|a, b| {
            let da = Self::tile_dist((a.lod, a.cx, a.cz), pos);
            let db = Self::tile_dist((b.lod, b.cx, b.cz), pos);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });
        let n = self.s.uploads_per_frame.max(1).min(self.ready.len());
        let batch: Vec<ChunkData> = self.ready.drain(..n).collect();
        for d in batch {
            let bytes = d.verts.len() * 36 + d.indices.len() * 4 + (d.trees.len() + d.rocks.len()) * 32;
            let g = Arc::new(gpu::upload(device, &d));
            self.tiles.insert((d.lod, d.cx, d.cz), Slot { gpu: g, min_y: d.min_y, max_y: d.max_y, bytes, last_used: self.frame });
        }

        let mut wanted = self.select(pos);
        wanted.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

        // Request missing tiles, nearest first
        let mut free = self.s.max_jobs.saturating_sub(self.pending.len());
        for &(key, _) in &wanted {
            if free == 0 { break; }
            if self.tiles.contains_key(&key) || self.pending.contains(&key) { continue; }
            self.pending.insert(key);
            free -= 1;
            let tx = self.tx.clone();
            let (seed, g, res) = (self.seed, self.generation, self.s.res);
            rayon::spawn(move || {
                let d = terrain::build_chunk(key.1, key.2, key.0, res, seed);
                let _ = tx.send((g, d));
            });
        }

        // Decide what to draw: the wanted tile, or a loaded parent, or its loaded children
        let mut draw: HashSet<Key> = HashSet::new();
        for &(key, _) in &wanted {
            if self.tiles.contains_key(&key) { draw.insert(key); continue; }
            let mut k = key;
            let mut found = false;
            while k.0 < MAX_LEVEL {
                k = (k.0 + 1, k.1.div_euclid(2), k.2.div_euclid(2));
                if self.tiles.contains_key(&k) { draw.insert(k); found = true; break; }
            }
            if !found && key.0 > 0 {
                for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let c = (key.0 - 1, key.1 * 2 + i, key.2 * 2 + j);
                    if self.tiles.contains_key(&c) { draw.insert(c); }
                }
            }
        }

        let mut out: Vec<(f32, Arc<GpuChunk>)> = Vec::new();
        let (mut tris, mut trees, mut mem) = (0u64, 0u64, 0usize);
        for key in &draw {
            let d = Self::tile_dist(*key, pos);
            if let Some(s) = self.tiles.get_mut(key) {
                s.last_used = self.frame;
                let size = tile_size(key.0);
                let lo = Vec3::new(key.1 as f32 * size, s.min_y, key.2 as f32 * size);
                let hi = Vec3::new(lo.x + size, s.max_y + 12.0, lo.z + size);
                if view.visible(aspect, lo, hi) {
                    tris += s.gpu.tris as u64;
                    trees += s.gpu.trees.as_ref().map(|t| t.1 as u64).unwrap_or(0);
                    out.push((d, s.gpu.clone()));
                }
            }
        }

        // Evict tiles nobody has used for a while once the cache is full
        if self.tiles.len() > self.s.max_tiles {
            let mut old: Vec<(u64, Key)> = self.tiles.iter().map(|(k, s)| (s.last_used, *k)).collect();
            old.sort();
            let extra = self.tiles.len() - self.s.max_tiles;
            for (used, k) in old.into_iter().take(extra) {
                if used + 2 < self.frame { self.tiles.remove(&k); }
            }
        }
        for s in self.tiles.values() { mem += s.bytes; }

        out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        self.stats = Stats { loaded: self.tiles.len(), pending: self.pending.len(), drawn: out.len(), tris, trees,
                             mem_mb: mem as f32 / 1_048_576.0, wanted: wanted.len() };
        out.into_iter().map(|(_, c)| c).collect()
    }
}
