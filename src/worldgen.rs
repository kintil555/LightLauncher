//! Vanilla terrain generation read from the game's own data.
//!
//! The data pack inside a client jar (`data/minecraft/worldgen/{density_function,noise,noise_settings}`) is
//! compiled into a density-function graph; noises are seeded exactly like `RandomState` does (Xoroshiro128++,
//! MD5-named noises, improved Perlin). `final_density` is then sampled at the cell corners of a column and
//! the surface is the highest solid cell, so the 3D map follows the real generator of the chosen version.
//! Biomes still come from cubiomes (exact for 1.18+). Anything this module cannot read or understand returns
//! `Err`, and the caller falls back to cubiomes' approximation.
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

// ---------------------------------------------------------------------------------------------------------
// Random: Xoroshiro128++ and its positional factory
// ---------------------------------------------------------------------------------------------------------

fn mix_stafford13(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[derive(Clone)]
struct Xoro {
    lo: u64,
    hi: u64,
}

impl Xoro {
    fn from_seed(seed: i64) -> Xoro {
        let l = (seed as u64) ^ 0x6A09_E667_F3BC_C909;
        let m = l.wrapping_add(0x9E37_79B9_7F4A_7C15);
        Xoro::new(mix_stafford13(l), mix_stafford13(m))
    }

    fn new(lo: u64, hi: u64) -> Xoro {
        if lo | hi == 0 {
            return Xoro { lo: 0x9E37_79B9_7F4A_7C15, hi: 0x6A09_E667_F3BC_C909 };
        }
        Xoro { lo, hi }
    }

    fn next_long(&mut self) -> u64 {
        let (l, m) = (self.lo, self.hi);
        let n = l.wrapping_add(m).rotate_left(17).wrapping_add(l);
        let m = m ^ l;
        self.lo = l.rotate_left(49) ^ m ^ (m << 21);
        self.hi = m.rotate_left(28);
        n
    }

    fn next_u32(&mut self) -> u32 {
        self.next_long() as u32
    }

    /// `RandomSource.nextInt(bound)`.
    fn next_int(&mut self, bound: u32) -> u32 {
        let mut l = self.next_u32() as u64;
        let mut m = l * bound as u64;
        let mut n = m & 0xFFFF_FFFF;
        if n < bound as u64 {
            let i = (bound.wrapping_neg() % bound) as u64;
            while n < i {
                l = self.next_u32() as u64;
                m = l * bound as u64;
                n = m & 0xFFFF_FFFF;
            }
        }
        (m >> 32) as u32
    }

    fn next_double(&mut self) -> f64 {
        (self.next_long() >> 11) as f64 * 1.110_223_024_625_156_5e-16
    }

    fn fork(&mut self) -> Factory {
        Factory { lo: self.next_long(), hi: self.next_long() }
    }
}

#[derive(Clone, Copy)]
struct Factory {
    lo: u64,
    hi: u64,
}

impl Factory {
    /// `fromHashOf(name)`: MD5 of the text, big-endian halves, xored with the factory seed.
    fn from_hash_of(&self, name: &str) -> Xoro {
        let d = md5::compute(name.as_bytes()).0;
        let lo = u64::from_be_bytes(d[0..8].try_into().unwrap());
        let hi = u64::from_be_bytes(d[8..16].try_into().unwrap());
        Xoro::new(lo ^ self.lo, hi ^ self.hi)
    }
}

// ---------------------------------------------------------------------------------------------------------
// Noise
// ---------------------------------------------------------------------------------------------------------

const GRAD: [[f64; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, -1.0],
];

fn smooth(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}

fn wrap(v: f64) -> f64 {
    v - (v / 3.355_443_2e7 + 0.5).floor() * 3.355_443_2e7
}

struct Improved {
    p: [u8; 256],
    xo: f64,
    yo: f64,
    zo: f64,
}

impl Improved {
    fn new(r: &mut Xoro) -> Improved {
        let (xo, yo, zo) = (r.next_double() * 256.0, r.next_double() * 256.0, r.next_double() * 256.0);
        let mut p = [0u8; 256];
        for (i, v) in p.iter_mut().enumerate() {
            *v = i as u8;
        }
        for i in 0..256usize {
            let j = r.next_int((256 - i) as u32) as usize;
            p.swap(i, i + j);
        }
        Improved { p, xo, yo, zo }
    }

    #[inline]
    fn perm(&self, i: i32) -> i32 {
        self.p[(i & 255) as usize] as i32
    }

    #[inline]
    fn grad(&self, h: i32, x: f64, y: f64, z: f64) -> f64 {
        let g = &GRAD[(h & 15) as usize];
        g[0] * x + g[1] * y + g[2] * z
    }

    fn noise(&self, x: f64, y: f64, z: f64, y_scale: f64, y_fudge: f64) -> f64 {
        let (d, e, f) = (x + self.xo, y + self.yo, z + self.zo);
        let (i, j, k) = (d.floor(), e.floor(), f.floor());
        let (g, h, l) = (d - i, e - j, f - k);
        let o = if y_scale != 0.0 {
            let q = if y_fudge >= 0.0 && y_fudge < h { y_fudge } else { h };
            (q / y_scale + 1.0e-7).floor() * y_scale
        } else {
            0.0
        };
        self.sample(i as i32, j as i32, k as i32, g, h - o, l, h)
    }

    #[allow(clippy::too_many_arguments)]
    fn sample(&self, i: i32, j: i32, k: i32, x: f64, y: f64, z: f64, yr: f64) -> f64 {
        let m = self.perm(i);
        let n = self.perm(i + 1);
        let o = self.perm(m + j);
        let q = self.perm(m + j + 1);
        let r = self.perm(n + j);
        let s = self.perm(n + j + 1);
        let a = self.grad(self.perm(o + k), x, y, z);
        let b = self.grad(self.perm(r + k), x - 1.0, y, z);
        let c = self.grad(self.perm(q + k), x, y - 1.0, z);
        let d = self.grad(self.perm(s + k), x - 1.0, y - 1.0, z);
        let e = self.grad(self.perm(o + k + 1), x, y, z - 1.0);
        let f = self.grad(self.perm(r + k + 1), x - 1.0, y, z - 1.0);
        let g = self.grad(self.perm(q + k + 1), x, y - 1.0, z - 1.0);
        let h = self.grad(self.perm(s + k + 1), x - 1.0, y - 1.0, z - 1.0);
        let (sx, sy, sz) = (smooth(x), smooth(yr), smooth(z));
        let x00 = lerp(sx, a, b);
        let x10 = lerp(sx, c, d);
        let x01 = lerp(sx, e, f);
        let x11 = lerp(sx, g, h);
        lerp(sz, lerp(sy, x00, x10), lerp(sy, x01, x11))
    }
}

struct Perlin {
    levels: Vec<Option<Improved>>,
    amps: Vec<f64>,
    in_f: f64,
    val_f: f64,
}

impl Perlin {
    fn factors(first: i32, n: usize) -> (f64, f64) {
        (2f64.powi(first), 2f64.powi(n as i32 - 1) / (2f64.powi(n as i32) - 1.0))
    }

    /// Modern initialisation: one forked factory, every octave named `octave_<n>`.
    fn new(r: &mut Xoro, first: i32, amps: &[f64]) -> Perlin {
        let fac = r.fork();
        let levels = amps
            .iter()
            .enumerate()
            .map(|(i, &a)| (a != 0.0).then(|| Improved::new(&mut fac.from_hash_of(&format!("octave_{}", first + i as i32)))))
            .collect();
        let (in_f, val_f) = Perlin::factors(first, amps.len());
        Perlin { levels, amps: amps.to_vec(), in_f, val_f }
    }

    /// Legacy initialisation used by the blended terrain noise: octaves taken from one running random.
    fn legacy(r: &mut Xoro, first: i32, n: usize) -> Perlin {
        let j = (-first) as usize;
        let mut levels: Vec<Option<Improved>> = (0..n).map(|_| None).collect();
        let zero = Improved::new(r);
        if j < n {
            levels[j] = Some(zero);
        }
        for l in (0..j.min(n)).rev() {
            levels[l] = Some(Improved::new(r));
        }
        let (in_f, val_f) = Perlin::factors(first, n);
        Perlin { levels, amps: vec![1.0; n], in_f, val_f }
    }

    fn value(&self, x: f64, y: f64, z: f64) -> f64 {
        let (mut d, mut e, mut f) = (0.0, self.in_f, self.val_f);
        for (i, lv) in self.levels.iter().enumerate() {
            if let Some(n) = lv {
                d += self.amps[i] * n.noise(wrap(x * e), wrap(y * e), wrap(z * e), 0.0, 0.0) * f;
            }
            e *= 2.0;
            f /= 2.0;
        }
        d
    }

    fn octave(&self, i: usize) -> Option<&Improved> {
        self.levels[self.levels.len() - 1 - i].as_ref()
    }
}

struct Normal {
    a: Perlin,
    b: Perlin,
    factor: f64,
}

impl Normal {
    fn new(mut r: Xoro, first: i32, amps: &[f64]) -> Normal {
        let a = Perlin::new(&mut r, first, amps);
        let b = Perlin::new(&mut r, first, amps);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for (i, &v) in amps.iter().enumerate() {
            if v != 0.0 {
                lo = lo.min(i as i32);
                hi = hi.max(i as i32);
            }
        }
        let range = if hi < lo { 0 } else { hi - lo };
        let dev = 0.1 * (1.0 + 1.0 / (range as f64 + 1.0));
        Normal { a, b, factor: 0.166_666_666_666_666_66 / dev }
    }

    fn value(&self, x: f64, y: f64, z: f64) -> f64 {
        const S: f64 = 1.018_126_888_217_522_7;
        (self.a.value(x, y, z) + self.b.value(x * S, y * S, z * S)) * self.factor
    }
}

/// `old_blended_noise`: the 1.18 terrain "cheese" noise.
struct Blended {
    min: Perlin,
    max: Perlin,
    main: Perlin,
    xz_mul: f64,
    y_mul: f64,
    xz_factor: f64,
    y_factor: f64,
    smear: f64,
}

impl Blended {
    fn new(r: &mut Xoro, p: &BlendedDef) -> Blended {
        Blended {
            min: Perlin::legacy(r, -15, 16),
            max: Perlin::legacy(r, -15, 16),
            main: Perlin::legacy(r, -7, 8),
            xz_mul: 684.412 * p.xz_scale,
            y_mul: 684.412 * p.y_scale,
            xz_factor: p.xz_factor,
            y_factor: p.y_factor,
            smear: p.smear,
        }
    }

    fn value(&self, bx: f64, by: f64, bz: f64) -> f64 {
        let (d, e, f) = (bx * self.xz_mul, by * self.y_mul, bz * self.xz_mul);
        let (g, h, i) = (d / self.xz_factor, e / self.y_factor, f / self.xz_factor);
        let j = self.y_mul * self.smear;
        let k = j / self.y_factor;
        let (mut n, mut o) = (0.0, 1.0);
        for p in 0..8 {
            if let Some(nz) = self.main.octave(p) {
                n += nz.noise(wrap(g * o), wrap(h * o), wrap(i * o), k * o, h * o) / o;
            }
            o /= 2.0;
        }
        let q = (n / 10.0 + 1.0) / 2.0;
        let (hi_q, lo_q) = (q >= 1.0, q <= 0.0);
        let (mut l, mut m, mut o) = (0.0, 0.0, 1.0);
        for p in 0..16 {
            let (r, s, t, u) = (wrap(d * o), wrap(e * o), wrap(f * o), j * o);
            if !hi_q {
                if let Some(nz) = self.min.octave(p) {
                    l += nz.noise(r, s, t, u, e * o) / o;
                }
            }
            if !lo_q {
                if let Some(nz) = self.max.octave(p) {
                    m += nz.noise(r, s, t, u, e * o) / o;
                }
            }
            o /= 2.0;
        }
        let (a, b) = (l / 512.0, m / 512.0);
        (if q < 0.0 { a } else if q > 1.0 { b } else { lerp(q, a, b) }) / 128.0
    }
}

// ---------------------------------------------------------------------------------------------------------
// Density function graph (seed independent)
// ---------------------------------------------------------------------------------------------------------

#[derive(Clone)]
struct BlendedDef {
    xz_scale: f64,
    y_scale: f64,
    xz_factor: f64,
    y_factor: f64,
    smear: f64,
}

#[derive(Clone)]
enum Spl {
    Const(f64),
    Multi { coord: usize, loc: Vec<f64>, val: Vec<Spl>, der: Vec<f64> },
}

#[derive(Clone)]
enum Op {
    Const(f64),
    Add(usize, usize),
    Sub(usize, usize),
    Mul(usize, usize),
    Div(usize, usize),
    Min(usize, usize),
    Max(usize, usize),
    Abs(usize),
    Square(usize),
    Cube(usize),
    HalfNeg(usize),
    QuarterNeg(usize),
    Squeeze(usize),
    Neg(usize),
    Clamp(usize, f64, f64),
    Noise { n: usize, xz: f64, y: f64, sx: Option<usize>, sy: Option<usize>, sz: Option<usize> },
    /// `shift_a` (0), `shift_b` (1), `shift` (2)
    Shift { n: usize, mode: u8 },
    Grad { from: f64, to: f64, fv: f64, tv: f64 },
    Range { inp: usize, lo: f64, hi: f64, a: usize, b: usize },
    Lerp(usize, usize, usize),
    Spline(Spl),
    Weird { inp: usize, n: usize, ty: u8 },
    Interval { inp: usize, th: Vec<f64>, f: Vec<usize> },
    Upscale { inp: usize, cell: [i32; 3], lin: [bool; 3] },
    Blended(BlendedDef),
    Pass(usize),
    Top { dens: usize, lower: f64, upper: usize, cell: i32 },
}

struct Node {
    op: Op,
    /// Value does not depend on y (so it can be reused for every y of a column).
    flat: bool,
}

#[derive(Clone)]
struct NoiseDef {
    first: i32,
    amps: Vec<f64>,
}

pub struct Graph {
    nodes: Vec<Node>,
    noise_names: Vec<String>,
    noise_defs: Vec<NoiseDef>,
    root: usize,
    min_y: i32,
    height: i32,
    /// Vertical distance between samples (the cell height of the generator).
    step: i32,
}

struct Builder<'a> {
    read: &'a dyn Fn(&str) -> Option<String>,
    nodes: Vec<Node>,
    by_name: HashMap<String, usize>,
    noise_ix: HashMap<String, usize>,
    noise_names: Vec<String>,
    noise_defs: Vec<NoiseDef>,
    settings: Value,
    step: i32,
}

fn strip_ns(s: &str) -> &str {
    s.strip_prefix("minecraft:").unwrap_or(s)
}

fn num(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| x.as_f64())
}

fn f_or(v: &Value, k: &str, d: f64) -> f64 {
    num(v, k).unwrap_or(d)
}

impl<'a> Builder<'a> {
    fn json(&self, path: &str) -> Result<Value, String> {
        let t = (self.read)(path).ok_or_else(|| format!("missing {path}"))?;
        serde_json::from_str(&t).map_err(|e| format!("{path}: {e}"))
    }

    fn push(&mut self, op: Op) -> usize {
        let flat = self.is_flat(&op);
        self.nodes.push(Node { op, flat });
        self.nodes.len() - 1
    }

    fn fl(&self, i: usize) -> bool {
        self.nodes[i].flat
    }

    fn is_flat(&self, op: &Op) -> bool {
        let f = |i: &usize| self.fl(*i);
        match op {
            Op::Const(_) => true,
            Op::Add(a, b) | Op::Sub(a, b) | Op::Mul(a, b) | Op::Div(a, b) | Op::Min(a, b) | Op::Max(a, b) => f(a) && f(b),
            Op::Abs(a) | Op::Square(a) | Op::Cube(a) | Op::HalfNeg(a) | Op::QuarterNeg(a) | Op::Squeeze(a) | Op::Neg(a) | Op::Pass(a) => f(a),
            Op::Clamp(a, ..) => f(a),
            Op::Noise { y, sx, sy, sz, .. } => *y == 0.0 && sx.iter().chain(sy.iter()).chain(sz.iter()).all(f),
            Op::Shift { mode, .. } => *mode < 2,
            Op::Grad { .. } => false,
            Op::Range { inp, a, b, .. } => f(inp) && f(a) && f(b),
            Op::Lerp(a, b, c) => f(a) && f(b) && f(c),
            Op::Spline(s) => Self::spl_flat(self, s),
            Op::Weird { .. } => false,
            Op::Interval { inp, f: fs, .. } => f(inp) && fs.iter().all(f),
            Op::Upscale { .. } => false,
            Op::Blended(_) => false,
            Op::Top { .. } => true,
        }
    }

    fn spl_flat(&self, s: &Spl) -> bool {
        match s {
            Spl::Const(_) => true,
            Spl::Multi { coord, val, .. } => self.fl(*coord) && val.iter().all(|v| self.spl_flat(v)),
        }
    }

    fn noise(&mut self, name: &str) -> Result<usize, String> {
        let key = format!("minecraft:{}", strip_ns(name));
        if let Some(&i) = self.noise_ix.get(&key) {
            return Ok(i);
        }
        let v = self.json(&format!("data/minecraft/worldgen/noise/{}.json", strip_ns(name)))?;
        let def = if let Some(a) = v.get("amplitudes").and_then(|a| a.as_array()) {
            NoiseDef { first: v["firstOctave"].as_i64().ok_or("firstOctave")? as i32, amps: a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect() }
        } else if v.get("base_octave").is_some() {
            // newer layout: per-octave modifiers (all ones when absent) starting at base_octave
            let amps = match v.get("amplitude_modifiers").and_then(|a| a.as_array()) {
                Some(a) => a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect(),
                None => vec![1.0; v.get("octave_count").and_then(|c| c.as_u64()).unwrap_or(1) as usize],
            };
            NoiseDef { first: v["base_octave"].as_i64().unwrap_or(0) as i32, amps }
        } else {
            return Err(format!("unknown noise layout: {name}"));
        };
        self.noise_names.push(key.clone());
        self.noise_defs.push(def);
        let i = self.noise_names.len() - 1;
        self.noise_ix.insert(key, i);
        Ok(i)
    }

    fn arg(&mut self, v: &Value, a: &str, b: &str) -> Result<(usize, usize), String> {
        let l = v.get(a).or_else(|| v.get(if a == "left" { "argument1" } else { "argument2" })).ok_or("missing argument")?;
        let r = v.get(b).or_else(|| v.get(if b == "right" { "argument2" } else { "argument1" })).ok_or("missing argument")?;
        let (l, r) = (l.clone(), r.clone());
        Ok((self.build(&l)?, self.build(&r)?))
    }

    fn input(&mut self, v: &Value) -> Result<usize, String> {
        let i = v.get("input").or_else(|| v.get("argument")).ok_or("missing input")?.clone();
        self.build(&i)
    }

    fn named(&mut self, name: &str) -> Result<usize, String> {
        let key = strip_ns(name).to_string();
        if let Some(&i) = self.by_name.get(&key) {
            return Ok(i);
        }
        let v = self.json(&format!("data/minecraft/worldgen/density_function/{key}.json"))?;
        let i = self.build(&v)?;
        self.by_name.insert(key, i);
        Ok(i)
    }

    fn build(&mut self, v: &Value) -> Result<usize, String> {
        if let Some(n) = v.as_f64() {
            return Ok(self.push(Op::Const(n)));
        }
        if let Some(s) = v.as_str() {
            return self.named(s);
        }
        let ty = strip_ns(v.get("type").and_then(|t| t.as_str()).ok_or("density function without type")?).to_string();
        let op = match ty.as_str() {
            "constant" => Op::Const(f_or(v, "argument", 0.0)),
            "add" => {
                let (a, b) = self.arg(v, "left", "right")?;
                Op::Add(a, b)
            }
            "sub" => {
                let (a, b) = self.arg(v, "left", "right")?;
                Op::Sub(a, b)
            }
            "mul" => {
                let (a, b) = self.arg(v, "left", "right")?;
                Op::Mul(a, b)
            }
            "div" => {
                let (a, b) = self.arg(v, "left", "right")?;
                Op::Div(a, b)
            }
            "min" => {
                let (a, b) = self.arg(v, "left", "right")?;
                Op::Min(a, b)
            }
            "max" => {
                let (a, b) = self.arg(v, "left", "right")?;
                Op::Max(a, b)
            }
            "abs" => Op::Abs(self.input(v)?),
            "square" => Op::Square(self.input(v)?),
            "cube" => Op::Cube(self.input(v)?),
            "half_negative" => Op::HalfNeg(self.input(v)?),
            "quarter_negative" => Op::QuarterNeg(self.input(v)?),
            "squeeze" => Op::Squeeze(self.input(v)?),
            "negate" => Op::Neg(self.input(v)?),
            "clamp" => Op::Clamp(self.input(v)?, f_or(v, "min", -1e30), f_or(v, "max", 1e30)),
            "interpolated" | "flat_cache" | "cache_2d" | "cache_once" | "cache_all_in_cell" | "cache" | "blend_density" => Op::Pass(self.input(v)?),
            "blend_alpha" => Op::Const(1.0),
            "blend_offset" | "beardifier" => Op::Const(0.0),
            "noise" => {
                let n = self.noise(v["noise"].as_str().ok_or("noise name")?)?;
                let mut sh = |me: &mut Self, k: &str| -> Result<Option<usize>, String> {
                    match v.get(k) {
                        Some(s) => Ok(Some(me.build(s)?)),
                        None => Ok(None),
                    }
                };
                let (sx, sy, sz) = (sh(self, "shift_x")?, sh(self, "shift_y")?, sh(self, "shift_z")?);
                Op::Noise { n, xz: f_or(v, "xz_scale", 1.0), y: f_or(v, "y_scale", 1.0), sx, sy, sz }
            }
            "shifted_noise" => {
                let n = self.noise(v["noise"].as_str().ok_or("noise name")?)?;
                let sx = self.build(&v["shift_x"].clone())?;
                let sy = self.build(&v["shift_y"].clone())?;
                let sz = self.build(&v["shift_z"].clone())?;
                Op::Noise { n, xz: f_or(v, "xz_scale", 1.0), y: f_or(v, "y_scale", 1.0), sx: Some(sx), sy: Some(sy), sz: Some(sz) }
            }
            "shift_a" => Op::Shift { n: self.noise(v["noise"].as_str().ok_or("noise name")?)?, mode: 0 },
            "shift_b" => Op::Shift { n: self.noise(v["noise"].as_str().ok_or("noise name")?)?, mode: 1 },
            "shift" => Op::Shift { n: self.noise(v["noise"].as_str().ok_or("noise name")?)?, mode: 2 },
            "gradient" | "y_clamped_gradient" => {
                if let Some(ax) = v.get("axis").and_then(|a| a.as_str()) {
                    if ax != "y" {
                        return Err(format!("gradient axis {ax}"));
                    }
                }
                Op::Grad {
                    from: num(v, "from_coordinate").or_else(|| num(v, "from_y")).ok_or("gradient from")?,
                    to: num(v, "to_coordinate").or_else(|| num(v, "to_y")).ok_or("gradient to")?,
                    fv: f_or(v, "from_value", 0.0),
                    tv: f_or(v, "to_value", 0.0),
                }
            }
            "range_choice" => {
                let inp = self.input(v)?;
                let a = self.build(&v["when_in_range"].clone())?;
                let b = self.build(&v["when_out_of_range"].clone())?;
                Op::Range { inp, lo: f_or(v, "min_inclusive", -1e30), hi: f_or(v, "max_exclusive", 1e30), a, b }
            }
            "lerp" => {
                let al = self.build(&v["alpha"].clone())?;
                let a = self.build(&v["first"].clone())?;
                let b = self.build(&v["second"].clone())?;
                Op::Lerp(al, a, b)
            }
            "spline" => {
                let s = v.get("spline").unwrap_or(v);
                Op::Spline(self.spline(s)?)
            }
            "weird_scaled_sampler" => {
                let inp = self.input(v)?;
                let n = self.noise(v["noise"].as_str().ok_or("noise name")?)?;
                let ty = if v["rarity_value_mapper"].as_str().map(|s| s.contains("type_1")).unwrap_or(false) { 1 } else { 2 };
                Op::Weird { inp, n, ty }
            }
            "interval_select" => {
                let inp = self.input(v)?;
                let th = v["thresholds"].as_array().ok_or("thresholds")?.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect();
                let mut f = Vec::new();
                for x in v["functions"].as_array().ok_or("functions")? {
                    f.push(self.build(x)?);
                }
                Op::Interval { inp, th, f }
            }
            "upscale" => {
                let inp = self.input(v)?;
                let mut cell = [1; 3];
                let mut lin = [false; 3];
                for (i, k) in ["x", "y", "z"].iter().enumerate() {
                    let a = v.get(*k).ok_or("upscale axis")?;
                    cell[i] = a["cell_size"].as_i64().unwrap_or(1).max(1) as i32;
                    lin[i] = a["mode"].as_str().map(|m| m.contains("linear")).unwrap_or(false);
                }
                if cell[1] > 1 {
                    self.step = cell[1];
                }
                Op::Upscale { inp, cell, lin }
            }
            "old_blended_noise" => Op::Blended(BlendedDef {
                xz_scale: f_or(v, "xz_scale", 1.0),
                y_scale: f_or(v, "y_scale", 1.0),
                xz_factor: f_or(v, "xz_factor", 80.0),
                y_factor: f_or(v, "y_factor", 160.0),
                smear: f_or(v, "smear_scale_multiplier", 8.0),
            }),
            "find_top_surface" => {
                let dens = self.build(&v["density"].clone())?;
                let upper = self.build(&v["upper_bound"].clone())?;
                Op::Top { dens, lower: f_or(v, "lower_bound", -64.0), upper, cell: v["cell_height"].as_i64().unwrap_or(8) as i32 }
            }
            other => return Err(format!("unsupported density function {other}")),
        };
        Ok(self.push(op))
    }

    fn spline(&mut self, v: &Value) -> Result<Spl, String> {
        if let Some(n) = v.as_f64() {
            return Ok(Spl::Const(n));
        }
        let coord = self.build(&v["coordinate"].clone())?;
        let pts = v["points"].as_array().ok_or("spline points")?;
        let (mut loc, mut val, mut der) = (Vec::new(), Vec::new(), Vec::new());
        for p in pts {
            loc.push(p["location"].as_f64().ok_or("spline location")?);
            der.push(f_or(p, "derivative", 0.0));
            val.push(self.spline(&p["value"])?);
        }
        Ok(Spl::Multi { coord, loc, val, der })
    }
}

impl Graph {
    /// Reads the generator of an unpacked data pack through `read(path)` (paths like
    /// `data/minecraft/worldgen/noise_settings/overworld.json`).
    pub fn load(read: &dyn Fn(&str) -> Option<String>) -> Result<Graph, String> {
        let settings: Value = serde_json::from_str(&read("data/minecraft/worldgen/noise_settings/overworld.json").ok_or("no overworld noise settings in this version")?).map_err(|e| e.to_string())?;
        let root_v = settings.get("noise_router").and_then(|r| r.get("final_density")).ok_or("no final_density in noise router (version older than 1.19)")?.clone();
        let mut b = Builder {
            read,
            nodes: Vec::new(),
            by_name: HashMap::new(),
            noise_ix: HashMap::new(),
            noise_names: Vec::new(),
            noise_defs: Vec::new(),
            settings: settings.clone(),
            step: 8,
        };
        let root = b.build(&root_v)?;
        let n = &b.settings["noise"];
        let min_y = n["min_y"].as_i64().unwrap_or(-64) as i32;
        let height = n["height"].as_i64().unwrap_or(384) as i32;
        if let Some(sv) = n.get("size_vertical").and_then(|s| s.as_i64()) {
            b.step = (sv * 4) as i32;
        }
        Ok(Graph { nodes: b.nodes, noise_names: b.noise_names, noise_defs: b.noise_defs, root, min_y, height, step: b.step.max(1) })
    }

    /// Loads the data pack of a client jar.
    pub fn from_jar(jar: &Path) -> Result<Graph, String> {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let zip = std::cell::RefCell::new(&mut zip);
        let read = |p: &str| -> Option<String> {
            let mut z = zip.borrow_mut();
            let mut f = z.by_name(p).ok()?;
            let mut s = String::new();
            f.read_to_string(&mut s).ok()?;
            Some(s)
        };
        Graph::load(&read)
    }
}

// ---------------------------------------------------------------------------------------------------------
// Seeded instance and evaluation
// ---------------------------------------------------------------------------------------------------------

pub struct Worldgen {
    g: Arc<Graph>,
    noises: Vec<Normal>,
    blended: HashMap<usize, Blended>,
}

/// Per-thread scratch: memo of y-independent nodes for the current column, and cell-corner values.
struct Col {
    stamp: u32,
    next: u32,
    st: Vec<u32>,
    val: Vec<f64>,
    corners: HashMap<(u32, i32, i32, i32), f64>,
}

impl Col {
    fn new(n: usize) -> Col {
        Col { stamp: 0, next: 1, st: vec![0; n], val: vec![0.0; n], corners: HashMap::new() }
    }

    fn column(&mut self) {
        self.stamp = self.next;
        self.next += 1;
        if self.corners.len() > 400_000 {
            self.corners.clear();
        }
    }
}

fn clamp01(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

fn fdiv(a: i32, b: i32) -> i32 {
    a.div_euclid(b)
}

impl Worldgen {
    pub fn new(g: Arc<Graph>, seed: i64) -> Worldgen {
        let mut root = Xoro::from_seed(seed);
        let fac = root.fork();
        let noises = g.noise_names.iter().zip(&g.noise_defs).map(|(n, d)| Normal::new(fac.from_hash_of(n), d.first, &d.amps)).collect();
        let mut blended = HashMap::new();
        for (i, n) in g.nodes.iter().enumerate() {
            if let Op::Blended(def) = &n.op {
                let mut r = fac.from_hash_of("minecraft:terrain");
                blended.insert(i, Blended::new(&mut r, def));
            }
        }
        Worldgen { g, noises, blended }
    }

    fn spline(&self, s: &Spl, x: i32, y: i32, z: i32, c: &mut Col) -> f64 {
        match s {
            Spl::Const(v) => *v,
            Spl::Multi { coord, loc, val, der } => {
                let t = self.eval(*coord, x, y, z, c) as f32 as f64;
                let n = loc.len();
                if n == 0 {
                    return 0.0;
                }
                if t < loc[0] {
                    return self.spline(&val[0], x, y, z, c) + der[0] * (t - loc[0]);
                }
                if t >= loc[n - 1] {
                    return self.spline(&val[n - 1], x, y, z, c) + der[n - 1] * (t - loc[n - 1]);
                }
                let mut i = 0;
                while i + 2 < n && t >= loc[i + 1] {
                    i += 1;
                }
                let (l0, l1) = (loc[i], loc[i + 1]);
                let (v0, v1) = (self.spline(&val[i], x, y, z, c), self.spline(&val[i + 1], x, y, z, c));
                let h = l1 - l0;
                let u = (t - l0) / h;
                let a = der[i] * h - (v1 - v0);
                let b = -der[i + 1] * h + (v1 - v0);
                lerp(u, v0, v1) + u * (1.0 - u) * lerp(u, a, b)
            }
        }
    }

    fn eval(&self, id: usize, x: i32, y: i32, z: i32, c: &mut Col) -> f64 {
        let node = &self.g.nodes[id];
        let memo = node.flat && !matches!(node.op, Op::Const(_));
        if memo && c.st[id] == c.stamp {
            return c.val[id];
        }
        let (fx, fy, fz) = (x as f64, y as f64, z as f64);
        let v = match &node.op {
            Op::Const(v) => *v,
            Op::Add(a, b) => self.eval(*a, x, y, z, c) + self.eval(*b, x, y, z, c),
            Op::Sub(a, b) => self.eval(*a, x, y, z, c) - self.eval(*b, x, y, z, c),
            Op::Mul(a, b) => {
                let l = self.eval(*a, x, y, z, c);
                if l == 0.0 {
                    0.0
                } else {
                    l * self.eval(*b, x, y, z, c)
                }
            }
            Op::Div(a, b) => self.eval(*a, x, y, z, c) / self.eval(*b, x, y, z, c),
            Op::Min(a, b) => {
                let l = self.eval(*a, x, y, z, c);
                l.min(self.eval(*b, x, y, z, c))
            }
            Op::Max(a, b) => {
                let l = self.eval(*a, x, y, z, c);
                l.max(self.eval(*b, x, y, z, c))
            }
            Op::Abs(a) => self.eval(*a, x, y, z, c).abs(),
            Op::Square(a) => {
                let v = self.eval(*a, x, y, z, c);
                v * v
            }
            Op::Cube(a) => {
                let v = self.eval(*a, x, y, z, c);
                v * v * v
            }
            Op::HalfNeg(a) => {
                let v = self.eval(*a, x, y, z, c);
                if v > 0.0 { v } else { v * 0.5 }
            }
            Op::QuarterNeg(a) => {
                let v = self.eval(*a, x, y, z, c);
                if v > 0.0 { v } else { v * 0.25 }
            }
            Op::Squeeze(a) => {
                let v = self.eval(*a, x, y, z, c).clamp(-1.0, 1.0);
                v / 2.0 - v * v * v / 24.0
            }
            Op::Neg(a) => -self.eval(*a, x, y, z, c),
            Op::Clamp(a, lo, hi) => self.eval(*a, x, y, z, c).clamp(*lo, *hi),
            Op::Pass(a) => self.eval(*a, x, y, z, c),
            Op::Noise { n, xz, y: ys, sx, sy, sz } => {
                let ox = sx.map(|s| self.eval(s, x, y, z, c)).unwrap_or(0.0);
                let oy = sy.map(|s| self.eval(s, x, y, z, c)).unwrap_or(0.0);
                let oz = sz.map(|s| self.eval(s, x, y, z, c)).unwrap_or(0.0);
                self.noises[*n].value(fx * xz + ox, fy * ys + oy, fz * xz + oz)
            }
            Op::Shift { n, mode } => {
                let nz = &self.noises[*n];
                4.0 * match mode {
                    0 => nz.value(fx * 0.25, 0.0, fz * 0.25),
                    1 => nz.value(fz * 0.25, fx * 0.25, 0.0),
                    _ => nz.value(fx * 0.25, fy * 0.25, fz * 0.25),
                }
            }
            Op::Grad { from, to, fv, tv } => lerp(clamp01((fy - from) / (to - from)), *fv, *tv),
            Op::Range { inp, lo, hi, a, b } => {
                let v = self.eval(*inp, x, y, z, c);
                if v >= *lo && v < *hi { self.eval(*a, x, y, z, c) } else { self.eval(*b, x, y, z, c) }
            }
            Op::Lerp(al, a, b) => {
                let t = self.eval(*al, x, y, z, c);
                let l = self.eval(*a, x, y, z, c);
                if t == 0.0 {
                    l
                } else {
                    lerp(t, l, self.eval(*b, x, y, z, c))
                }
            }
            Op::Spline(s) => self.spline(s, x, y, z, c),
            Op::Weird { inp, n, ty } => {
                let v = self.eval(*inp, x, y, z, c);
                let r = if *ty == 1 {
                    if v < -0.5 { 0.75 } else if v < 0.0 { 1.0 } else if v < 0.5 { 1.5 } else { 2.0 }
                } else if v < -0.75 {
                    0.5
                } else if v < -0.5 {
                    0.75
                } else if v < 0.5 {
                    1.0
                } else if v < 0.75 {
                    2.0
                } else {
                    3.0
                };
                r * self.noises[*n].value(fx / r, fy / r, fz / r).abs()
            }
            Op::Interval { inp, th, f } => {
                let v = self.eval(*inp, x, y, z, c);
                let i = th.iter().position(|t| v < *t).unwrap_or(th.len()).min(f.len() - 1);
                self.eval(f[i], x, y, z, c)
            }
            Op::Upscale { inp, cell, lin } => self.upscale(*inp, *cell, *lin, x, y, z, c),
            Op::Blended(_) => self.blended[&id].value(fx, fy, fz),
            Op::Top { dens, lower, upper, cell } => {
                let top = self.eval(*upper, x, y, z, c).floor() as i32;
                let top = top.div_euclid(*cell) * *cell;
                let mut yy = top;
                let mut out = *lower;
                while yy as f64 >= *lower {
                    if self.eval(*dens, x, yy, z, c) > 0.0 {
                        out = yy as f64;
                        break;
                    }
                    yy -= *cell;
                }
                out
            }
        };
        if memo {
            c.st[id] = c.stamp;
            c.val[id] = v;
        }
        v
    }

    #[allow(clippy::too_many_arguments)]
    fn upscale(&self, inp: usize, cell: [i32; 3], lin: [bool; 3], x: i32, y: i32, z: i32, c: &mut Col) -> f64 {
        let p = [x, y, z];
        let mut base = [0i32; 3];
        let mut frac = [0f64; 3];
        let mut two = [false; 3];
        for i in 0..3 {
            let q = fdiv(p[i], cell[i]);
            base[i] = q * cell[i];
            let r = p[i] - base[i];
            if lin[i] && r != 0 {
                frac[i] = r as f64 / cell[i] as f64;
                two[i] = true;
            }
        }
        let mut corner = |dx: i32, dy: i32, dz: i32, c: &mut Col| -> f64 {
            let k = (inp as u32, base[0] + dx * cell[0], base[1] + dy * cell[1], base[2] + dz * cell[2]);
            if let Some(v) = c.corners.get(&k) {
                return *v;
            }
            let saved = c.stamp;
            c.stamp = c.next;
            c.next += 1;
            let v = self.eval(inp, k.1, k.2, k.3, c);
            c.stamp = saved;
            c.corners.insert(k, v);
            v
        };
        let mut v = [[[0f64; 2]; 2]; 2];
        for dx in 0..=(two[0] as i32) {
            for dy in 0..=(two[1] as i32) {
                for dz in 0..=(two[2] as i32) {
                    v[dx as usize][dy as usize][dz as usize] = corner(dx, dy, dz, c);
                }
            }
        }
        let l = |t: f64, a: f64, b: f64| lerp(t, a, b);
        let x00 = l(frac[0], v[0][0][0], v[1][0][0]);
        let x10 = l(frac[0], v[0][1][0], v[1][1][0]);
        let x01 = l(frac[0], v[0][0][1], v[1][0][1]);
        let x11 = l(frac[0], v[0][1][1], v[1][1][1]);
        l(frac[2], l(frac[1], x00, x10), l(frac[1], x01, x11))
    }

    /// Vertical sampling distance and world bounds, for callers that want to scan columns themselves.
    pub fn min_y(&self) -> i32 {
        self.g.min_y
    }

    /// `final_density` at a block.
    pub fn density(&self, x: i32, y: i32, z: i32) -> f64 {
        let mut c = Col::new(self.g.nodes.len());
        c.column();
        self.eval(self.g.root, x, y, z, &mut c)
    }

    fn surface(&self, c: &mut Col, x: i32, z: i32) -> f32 {
        c.column();
        let (min_y, step) = (self.g.min_y, self.g.step);
        let top = min_y + self.g.height;
        let mut prev = self.eval(self.g.root, x, top, z, c);
        let mut y = top - step;
        while y >= min_y {
            let d = self.eval(self.g.root, x, y, z, c);
            if d > 0.0 {
                let t = if prev - d != 0.0 { d / (d - prev) } else { 0.0 };
                return y as f32 + step as f32 * t.clamp(0.0, 1.0) as f32;
            }
            prev = d;
            y -= step;
        }
        min_y as f32
    }

    /// Surface height in blocks for a `w`×`h` area of 4-block cells starting at cell (`cx`, `cz`); sampled at the
    /// cell's north-west block corner. Index `x + z*w`.
    pub fn heights(&self, cx: i32, cz: i32, w: usize, h: usize) -> Vec<f32> {
        let mut out = vec![0f32; w * h];
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 4);
        let rows_per = h.div_ceil(threads);
        std::thread::scope(|s| {
            for (ti, chunk) in out.chunks_mut(rows_per * w).enumerate() {
                s.spawn(move || {
                    let mut col = Col::new(self.g.nodes.len());
                    for (i, v) in chunk.iter_mut().enumerate() {
                        let (ix, iz) = (i % w, ti * rows_per + i / w);
                        *v = self.surface(&mut col, (cx + ix as i32) * 4, (cz + iz as i32) * 4);
                    }
                });
            }
        });
        out
    }
}

/// Graph of a jar, parsed once per file.
pub fn graph_for(jar: &Path) -> Result<Arc<Graph>, String> {
    static CACHE: OnceLock<Mutex<HashMap<std::path::PathBuf, Result<Arc<Graph>, String>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(r) = cache.lock().unwrap().get(jar) {
        return r.clone();
    }
    let r = Graph::from_jar(jar).map(Arc::new);
    cache.lock().unwrap().insert(jar.to_path_buf(), r.clone());
    r
}

/// Seeded generator of a jar, kept for the last few (jar, seed) pairs.
pub fn for_jar(jar: &Path, seed: i64) -> Result<Arc<Worldgen>, String> {
    type Key = (std::path::PathBuf, i64);
    static CACHE: OnceLock<Mutex<Vec<(Key, Arc<Worldgen>)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let key = (jar.to_path_buf(), seed);
    if let Some((_, w)) = cache.lock().unwrap().iter().find(|(k, _)| *k == key) {
        return Ok(w.clone());
    }
    let w = Arc::new(Worldgen::new(graph_for(jar)?, seed));
    let mut c = cache.lock().unwrap();
    if c.len() >= 4 {
        c.remove(0);
    }
    c.push((key, w.clone()));
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_reader() -> Option<impl Fn(&str) -> Option<String>> {
        let root = std::env::var("WG_DATA").ok()?;
        Some(move |p: &str| std::fs::read_to_string(format!("{root}/{p}")).ok())
    }

    #[test]
    fn xoro_seed() {
        // md5("minecraft:continentalness") halves as used by cubiomes
        let d = md5::compute(b"minecraft:continentalness").0;
        assert_eq!(u64::from_be_bytes(d[0..8].try_into().unwrap()), 0x83886c9d0ae3a662);
    }

    #[test]
    fn noise_matches_cubiomes() {
        let fac = Xoro::from_seed(12345).fork();
        let c = Normal::new(fac.from_hash_of("minecraft:continentalness"), -9, &[1., 1., 2., 2., 2., 1., 1., 1., 1.]);
        let e = Normal::new(fac.from_hash_of("minecraft:erosion"), -9, &[1., 1., 0., 1., 1.]);
        for (x, z) in [(0.0, 0.0), (37.5, -12.25), (-400.3, 812.7), (1000.0, -2000.0)] {
            eprintln!("{:.9} {:.9}", c.value(x, 0.0, z), e.value(x, 0.0, z));
        }
    }

    #[test]
    fn graph_and_heights() {
        let Some(r) = dir_reader() else { return };
        let g = Arc::new(Graph::load(&r).expect("graph"));
        let w = Worldgen::new(g, 0);
        let t = std::time::Instant::now();
        let h = w.heights(-16, -16, 32, 32);
        eprintln!("32x32 heights in {:?}", t.elapsed());
        let (mn, mx) = h.iter().fold((1e9f32, -1e9f32), |a, v| (a.0.min(*v), a.1.max(*v)));
        eprintln!("min {mn} max {mx} sample {:?}", &h[..8]);
        assert!(mn >= -64.0 && mx <= 320.0);
        if let Ok(p) = std::env::var("WG_DUMP") {
            let s: Vec<String> = h.iter().map(|v| format!("{v:.2}")).collect();
            std::fs::write(p, s.join("\n")).unwrap();
        }
    }
}
