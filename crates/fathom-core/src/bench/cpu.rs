//! Processor benchmarks. Each runs on one core and then on every logical CPU
//! (one independent copy per thread), reporting work per second.
//!
//!   queens   integer, branch-heavy: N-Queens search (like AIDA64's CPU Queen)
//!   fp32/64  floating point: Mandelbrot set, vectorized, in GFLOPS
//!   aes      AES-256-CTR encryption (AES-NI when present), GB/s
//!   sha256   SHA-256 hashing (SHA extensions when present), GB/s
//!   deflate  zlib-style compression (level 6), MB/s of input

use std::hint::black_box;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use super::sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kernel {
    Queens,
    Fp32,
    Fp64,
    Aes,
    Sha256,
    Deflate,
}

impl Kernel {
    pub const ALL: [Kernel; 6] = [
        Kernel::Queens,
        Kernel::Fp32,
        Kernel::Fp64,
        Kernel::Aes,
        Kernel::Sha256,
        Kernel::Deflate,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Kernel::Queens => "queens",
            Kernel::Fp32 => "fp32",
            Kernel::Fp64 => "fp64",
            Kernel::Aes => "aes",
            Kernel::Sha256 => "sha256",
            Kernel::Deflate => "deflate",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Kernel::Queens => "Integer (Queens)",
            Kernel::Fp32 => "Floating point, single precision",
            Kernel::Fp64 => "Floating point, double precision",
            Kernel::Aes => "AES-256 encryption",
            Kernel::Sha256 => "SHA-256 hashing",
            Kernel::Deflate => "Compression",
        }
    }
    pub fn unit(self) -> &'static str {
        match self {
            Kernel::Queens => "M positions/s",
            Kernel::Fp32 | Kernel::Fp64 => "GFLOPS",
            Kernel::Aes | Kernel::Sha256 => "GB/s",
            Kernel::Deflate => "MB/s",
        }
    }
}

/// Per-thread state, built before timing starts.
struct Work {
    kernel: Kernel,
    data: Vec<u8>,
    out: Vec<u8>,
}

impl Work {
    fn new(kernel: Kernel) -> Work {
        let data = match kernel {
            Kernel::Aes | Kernel::Sha256 => vec![0x5a; 1 << 20],
            // Text-like data: compresses about 3:1, like documents or logs.
            Kernel::Deflate => sample_text(4 << 20),
            _ => Vec::new(),
        };
        Work {
            kernel,
            out: vec![0; data.len()],
            data,
        }
    }

    /// Do one unit of work; returns how much was done in the kernel's unit
    /// (before dividing by time and scaling).
    fn step(&mut self) -> f64 {
        match self.kernel {
            Kernel::Queens => queens(11) as f64,
            Kernel::Fp32 => mandel_f32().0 as f64,
            Kernel::Fp64 => mandel_f64().0 as f64,
            Kernel::Aes => {
                use aes::cipher::{KeyIvInit, StreamCipher};
                let mut c = ctr::Ctr128BE::<aes::Aes256>::new(&[7u8; 32].into(), &[3u8; 16].into());
                self.out.copy_from_slice(&self.data);
                c.apply_keystream(&mut self.out);
                black_box(&self.out);
                self.data.len() as f64
            }
            Kernel::Sha256 => {
                use sha2::Digest;
                black_box(sha2::Sha256::digest(black_box(&self.data)));
                self.data.len() as f64
            }
            Kernel::Deflate => {
                black_box(miniz_oxide::deflate::compress_to_vec_zlib(
                    black_box(&self.data),
                    6,
                ));
                self.data.len() as f64
            }
        }
    }

    /// Convert work/second into the display unit.
    fn scale(&self, per_sec: f64) -> f64 {
        match self.kernel {
            Kernel::Queens => per_sec / 1e6,
            Kernel::Fp32 | Kernel::Fp64 => per_sec * FLOPS_PER_ITER / 1e9,
            Kernel::Aes | Kernel::Sha256 => per_sec / 1e9,
            Kernel::Deflate => per_sec / 1e6,
        }
    }
}

/// Run `kernel` on each CPU in `cpus` for about `dur`; returns the total rate.
pub fn run(kernel: Kernel, cpus: &[usize], dur: Duration) -> f64 {
    let barrier = Arc::new(Barrier::new(cpus.len().max(1)));
    let handles: Vec<_> = cpus
        .iter()
        .copied()
        .map(|cpu| {
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                sys::pin_to_cpu(cpu);
                let mut w = Work::new(kernel);
                w.step(); // warm-up
                barrier.wait();
                let start = Instant::now();
                let mut done = 0.0;
                while start.elapsed() < dur {
                    done += w.step();
                }
                w.scale(done / start.elapsed().as_secs_f64())
            })
        })
        .collect();
    handles
        .into_iter()
        .map(|h| h.join().expect("benchmark thread panicked"))
        .sum()
}

// --- Queens -----------------------------------------------------------------

/// Positions examined while finding every solution for an n×n board.
pub fn queens(n: u32) -> u64 {
    queens_count(n).0
}

/// Bitmask backtracking search: (positions examined, solutions).
pub fn queens_count(n: u32) -> (u64, u64) {
    fn go(all: u32, cols: u32, d1: u32, d2: u32, nodes: &mut u64, sols: &mut u64) {
        if cols == all {
            *sols += 1;
            return;
        }
        let mut free = !(cols | d1 | d2) & all;
        while free != 0 {
            let bit = free & free.wrapping_neg();
            free ^= bit;
            *nodes += 1;
            go(
                all,
                cols | bit,
                (d1 | bit) << 1,
                (d2 | bit) >> 1,
                nodes,
                sols,
            );
        }
    }
    let (mut nodes, mut sols) = (0, 0);
    go((1 << black_box(n)) - 1, 0, 0, 0, &mut nodes, &mut sols);
    (nodes, sols)
}

// --- Mandelbrot ---------------------------------------------------------------

/// Floating-point operations per inner iteration: zr², zi², zr·zi, ×2,
/// zr²−zi²+cr (2), +ci, |z|² (1) = 8.
const FLOPS_PER_ITER: f64 = 8.0;
const MAX_ITER: u32 = 256;
const SIDE: usize = 128;

macro_rules! mandel {
    ($name:ident, $body:ident, $t:ty, $lanes:expr) => {
        /// Mandelbrot over a 128×128 grid, a row block of pixels at a time
        /// with branch-free lanes. The block is four 512-bit vectors wide, so
        /// four independent chains hide FMA latency (one vector alone was
        /// latency-bound). Returns (lane-iterations executed, each
        /// FLOPS_PER_ITER; checksum of every final z), the checksum being
        /// what the stability test compares between cores and rounds.
        #[inline(always)]
        fn $body() -> (u64, u64) {
            const LANES: usize = $lanes;
            let mut iters = 0u64;
            let mut chk = 0u64;
            for y in 0..SIDE {
                let ci = black_box(-1.2 + 2.4 * y as $t / SIDE as $t);
                for x0 in (0..SIDE).step_by(LANES) {
                    let mut cr = [0 as $t; LANES];
                    for (l, c) in cr.iter_mut().enumerate() {
                        *c = -2.0 + 2.6 * (x0 + l) as $t / SIDE as $t;
                    }
                    let (mut zr, mut zi) = ([0 as $t; LANES], [0 as $t; LANES]);
                    let mut alive = [1 as $t; LANES];
                    for _ in 0..MAX_ITER {
                        for l in 0..LANES {
                            let (r2, i2) = (zr[l] * zr[l], zi[l] * zi[l]);
                            let inside = if r2 + i2 <= 4.0 { 1.0 } else { 0.0 };
                            alive[l] *= inside;
                            zi[l] = (2.0 * zr[l] * zi[l] + ci) * alive[l];
                            zr[l] = (r2 - i2 + cr[l]) * alive[l];
                        }
                        iters += LANES as u64;
                        // OR of the bit patterns: integer ORs can be done as a
                        // vector tree. A float sum or max is an ordered scalar
                        // chain and made this check cost more than the math.
                        if alive.iter().fold(0, |m, a| m | a.to_bits()) == 0 {
                            break;
                        }
                    }
                    for l in 0..LANES {
                        chk = chk.rotate_left(5)
                            ^ (zr[l].to_bits() as u64)
                            ^ ((zi[l].to_bits() as u64) << 1);
                    }
                }
            }
            (iters, chk)
        }
        pub fn $name() -> (u64, u64) {
            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx512f")]
                unsafe fn v512() -> (u64, u64) {
                    $body()
                }
                #[target_feature(enable = "avx2,fma")]
                unsafe fn v256() -> (u64, u64) {
                    $body()
                }
                if std::arch::is_x86_feature_detected!("avx512f") {
                    // SAFETY: feature checked at runtime.
                    return unsafe { v512() };
                }
                if std::arch::is_x86_feature_detected!("avx2")
                    && std::arch::is_x86_feature_detected!("fma")
                {
                    // SAFETY: features checked at runtime.
                    return unsafe { v256() };
                }
            }
            $body()
        }
    };
}
mandel!(mandel_f32, mandel_f32_body, f32, 64);
mandel!(mandel_f64, mandel_f64_body, f64, 32);

// --- Data -------------------------------------------------------------------

/// Deterministic text-like bytes: words from a small vocabulary with digits.
pub fn sample_text(len: usize) -> Vec<u8> {
    const WORDS: [&str; 16] = [
        "memory", "cache", "drive", "sensor", "fathom", "the", "and", "of", "error", "voltage",
        "fan", "core", "thread", "speed", "board", "report",
    ];
    let mut out = Vec::with_capacity(len + 16);
    let mut x = 0x2545_F491_4F6C_DD1Du64;
    while out.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend_from_slice(WORDS[(x % 16) as usize].as_bytes());
        out.push(if x.is_multiple_of(9) { b'\n' } else { b' ' });
        if x.is_multiple_of(5) {
            out.extend_from_slice((x % 10_000).to_string().as_bytes());
            out.push(b' ');
        }
    }
    out.truncate(len);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queens_finds_every_solution() {
        // Known answers: 92 solutions on 8×8, 2680 on 11×11 (the benchmark size).
        assert_eq!(queens_count(8).1, 92);
        assert_eq!(queens_count(11).1, 2680);
    }

    #[test]
    fn every_kernel_reports_a_rate() {
        for k in Kernel::ALL {
            let r = run(k, &[0], Duration::from_millis(40));
            assert!(r > 0.0, "{} gave {r}", k.key());
        }
    }

    #[test]
    fn sample_text_compresses_like_text() {
        let t = sample_text(1 << 20);
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&t, 6);
        let ratio = t.len() as f64 / z.len() as f64;
        assert!((2.0..8.0).contains(&ratio), "ratio {ratio}");
    }
}
