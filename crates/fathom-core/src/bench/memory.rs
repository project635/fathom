//! Memory and cache bandwidth (read, write, copy) and latency kernels.
//!
//! Bandwidth: every worker thread streams over its own buffer, pinned to one
//! CPU; the figure is total bytes moved / wall time of the slowest thread.
//! "Copy" counts bytes read plus bytes written, as STREAM and AIDA64 do, so
//! all three compare with the same hardware peak.
//! Latency: one thread follows a random chain of pointers, one per cache
//! line, so every load waits for the previous one.

use std::hint::black_box;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use super::sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Read,
    Write,
    Copy,
}

/// A page-aligned, zeroed allocation backed by transparent huge pages where
/// the kernel allows (fewer TLB misses, steadier numbers).
pub struct Buf {
    ptr: *mut u64,
    words: usize,
}

// The buffer is owned by one thread at a time (moved into it).
unsafe impl Send for Buf {}

impl Buf {
    pub fn new(bytes: usize) -> Buf {
        Buf::try_new(bytes).unwrap_or_else(|| panic!("out of memory allocating {bytes} bytes"))
    }

    /// None when the memory cannot be mapped.
    pub fn try_new(bytes: usize) -> Option<Buf> {
        let words = (bytes / 64).max(1) * 8; // whole cache lines
        let len = words * 8;
        // SAFETY: anonymous private mapping; checked for MAP_FAILED below.
        let p = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if p == libc::MAP_FAILED {
            return None;
        }
        // SAFETY: p/len is the mapping we just made. Hints only; errors ignored.
        unsafe {
            libc::madvise(p, len, libc::MADV_HUGEPAGE);
        }
        let mut b = Buf {
            ptr: p as *mut u64,
            words,
        };
        // Touch every page so page faults are not timed.
        b.slice_mut().fill(1);
        Some(b)
    }
    pub fn slice(&self) -> &[u64] {
        // SAFETY: ptr/words describe our live mapping.
        unsafe { std::slice::from_raw_parts(self.ptr, self.words) }
    }
    pub fn slice_mut(&mut self) -> &mut [u64] {
        // SAFETY: as above, and &mut self guarantees exclusive access.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.words) }
    }
    pub fn bytes(&self) -> usize {
        self.words * 8
    }
}

impl Drop for Buf {
    fn drop(&mut self) {
        // SAFETY: unmapping exactly what new() mapped.
        unsafe {
            libc::munmap(self.ptr as *mut libc::c_void, self.words * 8);
        }
    }
}

/// Portable sum with 8 independent accumulators (no long add chain).
#[inline(always)]
fn sum_body(s: &[u64]) -> u64 {
    let mut acc = [0u64; 8];
    let (chunks, rest) = s.as_chunks::<8>();
    let tail = rest.iter().fold(0u64, |a, b| a.wrapping_add(*b));
    for c in chunks {
        for i in 0..8 {
            acc[i] = acc[i].wrapping_add(c[i]);
        }
    }
    acc.iter().fold(tail, |a, b| a.wrapping_add(*b))
}

// Explicit vector loads: left to itself the compiler vectorized the sum
// across chunks with gathers, which measures the wrong thing. Four
// accumulators hide add latency; each loop step reads 4 vectors.

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f")]
unsafe fn sum_avx512(s: &[u64]) -> u64 {
    use std::arch::x86_64::*;
    let n = s.len() / 32 * 32; // 32 words = 4 × 512-bit vectors
    let p = s.as_ptr() as *const __m512i;
    let (mut a, mut b, mut c, mut d) = (
        _mm512_setzero_si512(),
        _mm512_setzero_si512(),
        _mm512_setzero_si512(),
        _mm512_setzero_si512(),
    );
    let mut i = 0;
    while i < n / 8 {
        a = _mm512_add_epi64(a, _mm512_loadu_si512(p.add(i)));
        b = _mm512_add_epi64(b, _mm512_loadu_si512(p.add(i + 1)));
        c = _mm512_add_epi64(c, _mm512_loadu_si512(p.add(i + 2)));
        d = _mm512_add_epi64(d, _mm512_loadu_si512(p.add(i + 3)));
        i += 4;
    }
    let v = _mm512_add_epi64(_mm512_add_epi64(a, b), _mm512_add_epi64(c, d));
    (_mm512_reduce_add_epi64(v) as u64).wrapping_add(sum_body(&s[n..]))
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn sum_avx2(s: &[u64]) -> u64 {
    use std::arch::x86_64::*;
    let n = s.len() / 16 * 16; // 16 words = 4 × 256-bit vectors
    let p = s.as_ptr() as *const __m256i;
    let (mut a, mut b, mut c, mut d) = (
        _mm256_setzero_si256(),
        _mm256_setzero_si256(),
        _mm256_setzero_si256(),
        _mm256_setzero_si256(),
    );
    let mut i = 0;
    while i < n / 4 {
        a = _mm256_add_epi64(a, _mm256_loadu_si256(p.add(i)));
        b = _mm256_add_epi64(b, _mm256_loadu_si256(p.add(i + 1)));
        c = _mm256_add_epi64(c, _mm256_loadu_si256(p.add(i + 2)));
        d = _mm256_add_epi64(d, _mm256_loadu_si256(p.add(i + 3)));
        i += 4;
    }
    let v = _mm256_add_epi64(_mm256_add_epi64(a, b), _mm256_add_epi64(c, d));
    let mut lanes = [0u64; 4];
    _mm256_storeu_si256(lanes.as_mut_ptr() as *mut __m256i, v);
    lanes
        .iter()
        .fold(sum_body(&s[n..]), |x, y| x.wrapping_add(*y))
}

/// Read every word of `s` using the widest vector loads this CPU has.
pub fn read_sum(s: &[u64]) -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx512f") {
            // SAFETY: feature checked at runtime; loads stay within `s`.
            return unsafe { sum_avx512(s) };
        }
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: feature checked at runtime; loads stay within `s`.
            return unsafe { sum_avx2(s) };
        }
    }
    sum_body(s)
}

/// One pass of `op` over the buffer; returns bytes moved.
fn pass(op: Op, buf: &mut Buf, round: u64) -> usize {
    match op {
        Op::Read => {
            black_box(read_sum(black_box(buf.slice())));
            buf.bytes()
        }
        Op::Write => {
            // glibc's memset (behind fill) switches to non-temporal stores
            // for large buffers, as dedicated memory benchmarks do.
            buf.slice_mut().fill(black_box(round));
            black_box(buf.slice());
            buf.bytes()
        }
        Op::Copy => {
            let s = buf.slice_mut();
            let half = s.len() / 2;
            let (a, b) = s.split_at_mut(half);
            // Alternate direction so both halves stay hot in the same way.
            if round.is_multiple_of(2) {
                b.copy_from_slice(a)
            } else {
                a.copy_from_slice(b)
            }
            black_box(&*s);
            half * 8 * 2 // read + written
        }
    }
}

/// Aggregate bandwidth in GB/s (10^9 bytes/s): `cpus.len()` threads, each
/// pinned to one CPU with its own `bytes_per_thread` buffer, for about `dur`.
pub fn bandwidth(op: Op, cpus: &[usize], bytes_per_thread: usize, dur: Duration) -> f64 {
    let n = cpus.len().max(1);
    let barrier = Arc::new(Barrier::new(n));
    let handles: Vec<_> = cpus
        .iter()
        .copied()
        .map(|cpu| {
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                sys::pin_to_cpu(cpu);
                let mut buf = Buf::new(bytes_per_thread);
                pass(op, &mut buf, 0); // warm caches / TLB
                barrier.wait();
                let start = Instant::now();
                let (mut moved, mut round) = (0usize, 1u64);
                // Fixed number of passes per thread would let fast threads idle;
                // a fixed time keeps every core busy for the whole window.
                while start.elapsed() < dur {
                    moved += pass(op, &mut buf, round);
                    round += 1;
                }
                (moved, start.elapsed())
            })
        })
        .collect();
    let mut total = 0usize;
    let mut longest = Duration::ZERO;
    for h in handles {
        let (m, t) = h.join().expect("benchmark thread panicked");
        total += m;
        longest = longest.max(t);
    }
    total as f64 / longest.as_secs_f64() / 1e9
}

/// Average load-to-use latency in nanoseconds for a random walk over
/// `bytes` (one pointer per 64-byte line), measured on `cpu`.
pub fn latency(cpu: usize, bytes: usize, dur: Duration) -> f64 {
    std::thread::spawn(move || {
        sys::pin_to_cpu(cpu);
        let mut buf = Buf::new(bytes);
        let lines = buf.bytes() / 64;
        // Random cyclic order of lines (Sattolo's algorithm) defeats prefetchers.
        let mut order: Vec<usize> = (0..lines).collect();
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        for i in (1..lines).rev() {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let j = (rng % i as u64) as usize;
            order.swap(i, j);
        }
        let s = buf.slice_mut();
        for w in 0..lines {
            // Each line's first word holds the index of the next line's word.
            s[order[w] * 8] = (order[(w + 1) % lines] * 8) as u64;
        }
        let s = buf.slice();
        let mut i = 0usize;
        for _ in 0..lines {
            i = s[i] as usize; // warm-up lap
        }
        let start = Instant::now();
        let mut loads = 0u64;
        while start.elapsed() < dur {
            for _ in 0..4096 {
                i = s[i] as usize;
            }
            loads += 4096;
        }
        black_box(i);
        start.elapsed().as_nanos() as f64 / loads as f64
    })
    .join()
    .expect("latency thread panicked")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_sum_matches_plain_sum() {
        let v: Vec<u64> = (0..1000).collect();
        for n in [0, 7, 16, 31, 32, 992, 1000] {
            assert_eq!(read_sum(&v[..n]), (0..n as u64).sum::<u64>(), "n = {n}");
        }
    }

    #[test]
    fn bandwidth_and_latency_are_sane() {
        let ms = Duration::from_millis(60);
        // Sanity bounds only: other tests (the stability test) may be loading
        // memory at the same time, so the floor is deliberately low.
        let bw = bandwidth(Op::Read, &[0], 8 << 20, ms);
        assert!(bw > 0.05 && bw < 2000.0, "read {bw} GB/s");
        for op in [Op::Write, Op::Copy] {
            assert!(bandwidth(op, &[0], 8 << 20, ms) > 0.1);
        }
        let l1 = latency(0, 16 << 10, ms);
        let mem = latency(0, 64 << 20, ms);
        assert!(l1 > 0.1 && l1 < mem, "L1 {l1} ns vs memory {mem} ns");
    }
}
