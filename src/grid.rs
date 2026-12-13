use crate::math::Vec3;
use crate::physics::Body;

const MAX_CELLS: f32 = 1_000_000.0;

pub struct Grid {
    pub min: Vec3,
    pub cell: f32,
    pub dims: [usize; 3],
    start: Vec<u32>,
    items: Vec<u32>,
}

fn vmin(a: Vec3, b: Vec3) -> Vec3 { Vec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)) }
fn vmax(a: Vec3, b: Vec3) -> Vec3 { Vec3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)) }

impl Grid {
    pub fn new(min: Vec3, max: Vec3, cell: f32) -> Self {
        let ext = max - min;
        let mut cell = cell.max(1e-3);
        let count = |c: f32| [(ext.x / c).ceil().max(1.0), (ext.y / c).ceil().max(1.0), (ext.z / c).ceil().max(1.0)];
        for _ in 0..200 {
            let d = count(cell);
            if d[0] * d[1] * d[2] <= MAX_CELLS { break; }
            cell *= 1.25;
        }
        let d = count(cell);
        let dims = [d[0] as usize, d[1] as usize, d[2] as usize];
        Self { min, cell, dims, start: vec![0; dims[0] * dims[1] * dims[2] + 1], items: Vec::new() }
    }

    /// boxes = true: sphere goes in every cell it overlaps (rendering). false: centre only (physics).
    pub fn for_bodies(bodies: &[Body], boxes: bool) -> Self {
        let mut lo = Vec3::new(f32::MAX, f32::MAX, f32::MAX);
        let mut hi = Vec3::new(f32::MIN, f32::MIN, f32::MIN);
        let mut max_r: f32 = 0.05;
        for b in bodies {
            let r = Vec3::new(b.radius, b.radius, b.radius);
            lo = vmin(lo, b.pos - r);
            hi = vmax(hi, b.pos + r);
            max_r = max_r.max(b.radius);
        }
        if bodies.is_empty() { lo = Vec3::default(); hi = Vec3::new(1.0, 1.0, 1.0); }
        let mut g = Grid::new(lo, hi, max_r * 2.0);
        g.build(bodies.len(), |i| {
            let b = &bodies[i];
            if boxes {
                let r = Vec3::new(b.radius, b.radius, b.radius);
                (b.pos - r, b.pos + r)
            } else { (b.pos, b.pos) }
        });
        g
    }

    pub fn max(&self) -> Vec3 {
        self.min + Vec3::new(self.dims[0] as f32 * self.cell, self.dims[1] as f32 * self.cell, self.dims[2] as f32 * self.cell)
    }

    pub fn coord(&self, p: Vec3) -> [usize; 3] {
        let f = |v: f32, m: f32, n: usize| (((v - m) / self.cell).floor().max(0.0) as usize).min(n - 1);
        [f(p.x, self.min.x, self.dims[0]), f(p.y, self.min.y, self.dims[1]), f(p.z, self.min.z, self.dims[2])]
    }

    pub fn index(&self, c: [usize; 3]) -> usize {
        (c[2] * self.dims[1] + c[1]) * self.dims[0] + c[0]
    }

    pub fn cell_items(&self, idx: usize) -> &[u32] {
        &self.items[self.start[idx] as usize..self.start[idx + 1] as usize]
    }

    pub fn build(&mut self, n: usize, range: impl Fn(usize) -> (Vec3, Vec3)) {
        let ncells = self.start.len() - 1;
        let mut counts = vec![0u32; ncells];
        let mut ranges = Vec::with_capacity(n);
        for i in 0..n {
            let (lo, hi) = range(i);
            let (a, b) = (self.coord(lo), self.coord(hi));
            for z in a[2]..=b[2] { for y in a[1]..=b[1] { for x in a[0]..=b[0] {
                counts[self.index([x, y, z])] += 1;
            }}}
            ranges.push((a, b));
        }
        let mut sum = 0u32;
        for c in 0..ncells { self.start[c] = sum; sum += counts[c]; }
        self.start[ncells] = sum;
        self.items.clear();
        self.items.resize(sum as usize, 0);
        let mut fill = self.start.clone();
        for (i, (a, b)) in ranges.iter().enumerate() {
            for z in a[2]..=b[2] { for y in a[1]..=b[1] { for x in a[0]..=b[0] {
                let idx = self.index([x, y, z]);
                self.items[fill[idx] as usize] = i as u32;
                fill[idx] += 1;
            }}}
        }
    }
}
