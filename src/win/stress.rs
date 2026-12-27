//! Yük testleri. Yalnızca hesap yapar ve kendi ayırdığı belleğe dokunur.
use super::stopped;
use crate::model::{CpuTest, RamTest};
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

const N: usize = 48;

#[inline(always)]
fn matrix(mut a: [[f64; N]; N]) -> u64 {
    let mut b = a;
    for round in 0..8 {
        let mut c = [[0.0; N]; N];
        for i in 0..N {
            for k in 0..N {
                let x = a[i][k];
                for j in 0..N {
                    c[i][j] += x * b[k][j];
                }
            }
        }
        for (i, row) in c.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = *v / N as f64 + ((i * 7 + j * 3 + round) % 11) as f64 * 0.01;
            }
        }
        b = a;
        a = c;
    }
    a.iter().flatten().fold(0xcbf2_9ce4_8422_2325u64, |h, v| (h ^ v.to_bits()).wrapping_mul(0x100_0000_01b3))
}

#[target_feature(enable = "avx2")]
fn matrix_avx2(a: [[f64; N]; N]) -> u64 {
    matrix(a)
}

/// Sonucu hep aynı olması gereken iş: farklı çıkarsa donanım yanlış hesaplamıştır.
fn work() -> u64 {
    let mut a = [[0.0; N]; N];
    for (i, row) in a.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = ((i * 31 + j * 17) % 97) as f64 / 97.0;
        }
    }
    let a = black_box(a);
    if is_x86_feature_detected!("avx2") { unsafe { matrix_avx2(a) } } else { matrix(a) }
}

pub fn cpu(seconds: u32, tick: &mut dyn FnMut(f64)) -> CpuTest {
    // Referans üç denemenin ortak sonucudur
    let r = [work(), work(), work()];
    let expected = if r[0] == r[1] { r[0] } else { r[2] };
    let (done, wrong, quit) = (AtomicU64::new(0), AtomicU64::new(0), AtomicBool::new(false));
    let mut t = CpuTest { seconds: 0, rate: vec![], wrong_results: 0 };
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                // Düşük öncelik: test sürerken bilgisayar kullanılabilir kalsın
                let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
                while !quit.load(Relaxed) {
                    if work() != expected {
                        wrong.fetch_add(1, Relaxed);
                    }
                    done.fetch_add(1, Relaxed);
                }
            });
        }
        let (mut last, mut at) = (0, Instant::now());
        for i in 0..seconds {
            std::thread::sleep(Duration::from_secs(1));
            let (n, now) = (done.load(Relaxed), Instant::now());
            t.rate.push((n - last) as f64 / (now - at).as_secs_f64());
            (last, at) = (n, now);
            t.seconds = i + 1;
            tick((i + 1) as f64 / seconds as f64);
            if stopped() {
                break;
            }
        }
        quit.store(true, Relaxed);
    });
    t.wrong_results = wrong.load(Relaxed);
    t
}

/// Boş belleğin yarısına (en çok 4 GB) desen yazıp geri okur.
pub fn ram(free_mb: u64, tick: &mut dyn FnMut(f64)) -> RamTest {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
    let mb = (free_mb / 2).min(4096);
    let words = (mb as usize * (1 << 20) / 8) / threads;
    if mb < 256 {
        return RamTest::default();
    }
    let mut blocks: Vec<Vec<u64>> = vec![];
    for _ in 0..threads {
        let mut v = Vec::new();
        if v.try_reserve_exact(words).is_err() {
            break;
        }
        v.resize(words, 0);
        blocks.push(v);
    }
    let errors = AtomicU64::new(0);
    let start = Instant::now();
    let pattern = |p: usize, i: usize| -> u64 {
        match p {
            0 => 0x5555_5555_5555_5555,
            1 => 0xAAAA_AAAA_AAAA_AAAA,
            2 => i as u64,
            3 => !(i as u64),
            _ => (i as u64 ^ p as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23),
        }
    };
    let passes = 6;
    let mut ran = 0;
    for p in 0..passes {
        if stopped() || (p > 0 && start.elapsed() > Duration::from_secs(35)) {
            break;
        }
        std::thread::scope(|s| {
            for b in &mut blocks {
                let errors = &errors;
                s.spawn(move || {
                    // volatile: derleyici yazıp okumayı atlayamasın
                    for (i, w) in b.iter_mut().enumerate() {
                        unsafe { std::ptr::write_volatile(w, pattern(p, i)) }
                    }
                    let bad = b.iter().enumerate().filter(|(i, w)| unsafe { std::ptr::read_volatile(*w) } != pattern(p, *i)).count();
                    errors.fetch_add(bad as u64, Relaxed);
                });
            }
        });
        ran += 1;
        tick(ran as f64 / passes as f64);
    }
    if ran == 0 {
        return RamTest::default();
    }
    RamTest { tested_mb: ((blocks.len() * words * 8) >> 20) as u64, errors: errors.load(Relaxed) }
}
