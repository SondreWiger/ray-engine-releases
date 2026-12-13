//! Bounding volume hierarchy: lets each ray skip most objects,
//! so scenes with hundreds or thousands of objects stay fast.
use crate::math::{Ray, Vec3};
use crate::scene::{Hit, Object};

#[derive(Clone, Copy)]
struct Node { lo: Vec3, hi: Vec3, start: u32, count: u32, left: u32 }
// leaf: count > 0, items[start..start+count]; interior: count == 0, children = left and start

type Prim = (u32, Vec3, Vec3, Vec3); // object index, min, max, centre

pub struct Bvh { nodes: Vec<Node>, items: Vec<u32>, planes: Vec<u32> }

fn vmin(a: Vec3, b: Vec3) -> Vec3 { Vec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)) }
fn vmax(a: Vec3, b: Vec3) -> Vec3 { Vec3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)) }
fn axis(v: Vec3, i: usize) -> f32 { match i { 0 => v.x, 1 => v.y, _ => v.z } }

fn slab(n: &Node, o: Vec3, inv: Vec3, t_max: f32) -> bool {
    let (ax, bx) = ((n.lo.x - o.x) * inv.x, (n.hi.x - o.x) * inv.x);
    let (ay, by) = ((n.lo.y - o.y) * inv.y, (n.hi.y - o.y) * inv.y);
    let (az, bz) = ((n.lo.z - o.z) * inv.z, (n.hi.z - o.z) * inv.z);
    let tmin = ax.min(bx).max(ay.min(by)).max(az.min(bz));
    let tmax = ax.max(bx).min(ay.max(by)).min(az.max(bz));
    tmax >= tmin.max(0.0) && tmin < t_max
}

impl Bvh {
    pub fn build(objects: &[Object]) -> Self {
        let mut planes = Vec::new();
        let mut prims: Vec<Prim> = Vec::new();
        for (i, o) in objects.iter().enumerate().filter(|(_, o)| o.active) {
            match o.bounds() {
                Some((lo, hi)) => prims.push((i as u32, lo, hi, (lo + hi) * 0.5)),
                None => planes.push(i as u32),
            }
        }
        let mut bvh = Bvh { nodes: Vec::with_capacity(prims.len() * 2 + 1), items: Vec::new(), planes };
        if !prims.is_empty() { bvh.split(&mut prims[..], 0); }
        bvh.items = prims.iter().map(|p| p.0).collect();
        bvh
    }

    fn split(&mut self, prims: &mut [Prim], start: usize) -> u32 {
        let big = Vec3::new(f32::MAX, f32::MAX, f32::MAX);
        let (mut lo, mut hi, mut clo, mut chi) = (big, -big, big, -big);
        for p in prims.iter() {
            lo = vmin(lo, p.1); hi = vmax(hi, p.2);
            clo = vmin(clo, p.3); chi = vmax(chi, p.3);
        }
        let idx = self.nodes.len() as u32;
        self.nodes.push(Node { lo, hi, start: start as u32, count: prims.len() as u32, left: 0 });
        if prims.len() <= 4 { return idx; }

        let ext = chi - clo;
        let ax = if ext.x >= ext.y && ext.x >= ext.z { 0 } else if ext.y >= ext.z { 1 } else { 2 };
        let mid = prims.len() / 2;
        prims.select_nth_unstable_by(mid, |a, b| {
            axis(a.3, ax).partial_cmp(&axis(b.3, ax)).unwrap_or(std::cmp::Ordering::Equal)
        });
        let (l, r) = prims.split_at_mut(mid);
        let left = self.split(l, start);
        let right = self.split(r, start + mid);
        let n = &mut self.nodes[idx as usize];
        n.count = 0;
        n.left = left;
        n.start = right;
        idx
    }

    fn walk(&self, objects: &[Object], ray: &Ray, t_min: f32, t_max: f32, any: bool) -> Option<(f32, usize, Vec3)> {
        let mut best = t_max;
        let mut hit = None;
        for &i in &self.planes {
            if let Some((t, n)) = objects[i as usize].intersect(ray, t_min, best) {
                best = t;
                hit = Some((t, i as usize, n));
                if any { return hit; }
            }
        }
        if self.nodes.is_empty() { return hit; }
        let inv = Vec3::new(1.0 / ray.dir.x, 1.0 / ray.dir.y, 1.0 / ray.dir.z);
        let mut stack = [0u32; 64];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let node = self.nodes[stack[sp] as usize];
            if !slab(&node, ray.origin, inv, best) { continue; }
            if node.count > 0 {
                for k in node.start..node.start + node.count {
                    let oi = self.items[k as usize] as usize;
                    if let Some((t, n)) = objects[oi].intersect(ray, t_min, best) {
                        best = t;
                        hit = Some((t, oi, n));
                        if any { return hit; }
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.left;
                stack[sp + 1] = node.start;
                sp += 2;
            }
        }
        hit
    }

    pub fn intersect(&self, objects: &[Object], ray: &Ray, t_min: f32, t_max: f32) -> Option<Hit> {
        self.walk(objects, ray, t_min, t_max, false)
            .map(|(t, i, n)| Hit { index: i, point: ray.at(t), normal: n, material: objects[i].material })
    }

    pub fn any_hit(&self, objects: &[Object], ray: &Ray, t_min: f32, t_max: f32) -> bool {
        self.walk(objects, ray, t_min, t_max, true).is_some()
    }
}
