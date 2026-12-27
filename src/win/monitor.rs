//! Saniyede bir ölçüm alan izleyici.
use super::gpu::Sensors;
use super::*;
use crate::model::*;
use crate::parse::{disk_instance, gpu_instance};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::System::Performance::*;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, RegisterHotKey};
use windows::Win32::UI::WindowsAndMessaging::*;

struct Pdh {
    query: PDH_HQUERY,
}
struct Counter(Option<PDH_HCOUNTER>);

impl Pdh {
    fn new() -> Self {
        let mut query = PDH_HQUERY::default();
        unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        Pdh { query }
    }
    /// İngilizce ad kullanılır; böylece Türkçe Windows'ta da çalışır.
    fn add(&self, path: &str) -> Counter {
        let w = wide(path);
        let mut c = PDH_HCOUNTER::default();
        Counter((unsafe { PdhAddEnglishCounterW(self.query, pcw(&w), 0, &mut c) } == 0).then_some(c))
    }
    fn collect(&self) {
        unsafe { PdhCollectQueryData(self.query) };
    }
}

// 0x200 = ondalık, 0x8000 = 100'ü aşabilir (turbo)
const FORMAT: PDH_FMT = PDH_FMT(0x8200);

impl Counter {
    fn one(&self) -> Option<f64> {
        let mut v = PDH_FMT_COUNTERVALUE::default();
        let ok = unsafe { PdhGetFormattedCounterValue(self.0?, FORMAT, None, &mut v) } == 0 && v.CStatus <= 1;
        ok.then_some(unsafe { v.Anonymous.doubleValue })
    }
    fn all(&self) -> Vec<(String, f64)> {
        let Some(c) = self.0 else { return vec![] };
        let (mut bytes, mut n) = (0u32, 0u32);
        unsafe {
            PdhGetFormattedCounterArrayW(c, FORMAT, &mut bytes, &mut n, None);
            if bytes == 0 {
                return vec![];
            }
            // İki çağrı arasında yeni program açılabilir: biraz fazla yer ayır
            bytes += 8192;
            let mut buf = vec![0u64; bytes as usize / 8 + 1];
            let p = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(c, FORMAT, &mut bytes, &mut n, Some(p)) != 0 {
                return vec![];
            }
            std::slice::from_raw_parts(p, n as usize)
                .iter()
                .filter(|i| i.FmtValue.CStatus <= 1)
                .map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue))
                .collect()
        }
    }
}

pub struct Monitor {
    pub samples: Arc<Mutex<Vec<Sample>>>,
    phase: Arc<AtomicU8>,
    quit: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Monitor {
    pub fn start(gpus: Vec<Gpu>, ram_mb: u64) -> Self {
        let samples = Arc::new(Mutex::new(vec![]));
        let (phase, quit) = (Arc::new(AtomicU8::new(0)), Arc::new(AtomicBool::new(false)));
        let (s, p, q) = (samples.clone(), phase.clone(), quit.clone());
        let thread = std::thread::spawn(move || run(gpus, ram_mb, &s, &p, &q));
        Monitor { samples, phase, quit, thread: Some(thread) }
    }
    pub fn phase(&self, p: Phase) {
        self.phase.store(p as u8, Relaxed);
    }
    pub fn last(&self) -> Option<Sample> {
        self.samples.lock().unwrap_or_else(|e| e.into_inner()).last().cloned()
    }
    pub fn finish(mut self) -> Vec<Sample> {
        self.quit.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        std::mem::take(&mut *self.samples.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

fn run(gpus: Vec<Gpu>, ram_mb: u64, out: &Mutex<Vec<Sample>>, phase: &AtomicU8, quit: &Arc<AtomicBool>) {
    unsafe { timeBeginPeriod(1) };
    let pdh = Pdh::new();
    let cpu = pdh.add("\\Processor Information(_Total)\\% Processor Time");
    let cores = pdh.add("\\Processor Information(*)\\% Processor Time");
    let speed = pdh.add("\\Processor Information(_Total)\\% Processor Performance");
    let dpc = pdh.add("\\Processor Information(_Total)\\% DPC Time");
    let irq = pdh.add("\\Processor Information(_Total)\\% Interrupt Time");
    let faults = pdh.add("\\Memory\\Pages Input/sec");
    let idle = pdh.add("\\PhysicalDisk(*)\\% Idle Time");
    let lat = pdh.add("\\PhysicalDisk(*)\\Avg. Disk sec/Transfer");
    let rate = pdh.add("\\PhysicalDisk(*)\\Disk Bytes/sec");
    let engines = pdh.add("\\GPU Engine(*)\\Utilization Percentage");
    let vram = pdh.add("\\GPU Adapter Memory(*)\\Dedicated Usage");
    pdh.collect();

    let sensors = Sensors::new(&gpus);
    let stall = Arc::new(AtomicU64::new(0));
    let mark = Arc::new(AtomicBool::new(false));
    // u64::MAX: henüz sonuç yok, MAX-1: cevap gelmedi
    let ping = Arc::new(AtomicU64::new(u64::MAX));
    spawn_stall_probe(stall.clone(), quit.clone());
    spawn_hotkey(mark.clone(), quit.clone());
    spawn_ping(ping.clone(), quit.clone());

    // Açılamazsa program adları boş kalır, diğer ölçümler sürer
    let mut sys = System::new().ok();
    let kind = ProcessRefreshKind::nothing().with_cpu().with_memory().with_disk_usage();
    let refresh = |s: &mut Option<System>| {
        if let Some(s) = s {
            s.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        }
    };
    refresh(&mut sys);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
    let me = std::process::id();
    let start = Instant::now();
    let (mut next, mut prev) = (start + Duration::from_secs(1), start);
    stall.store(0, Relaxed);

    while !quit.load(Relaxed) {
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
        let now = Instant::now();
        let dt = (now - prev).as_secs_f64();
        prev = now;
        next = (next + Duration::from_secs(1)).max(now + Duration::from_millis(500));
        // Uyku/hazırda bekletme sonrası ilk ölçüm anlamsızdır
        let slept = dt > 30.0;
        pdh.collect();
        refresh(&mut sys);
        let stalled = stall.swap(0, Relaxed);
        if slept {
            continue;
        }

        let mut disks: HashMap<u32, DiskSample> = HashMap::new();
        for (n, v) in idle.all() {
            if let Some(i) = disk_instance(&n) {
                disks.insert(i, DiskSample { index: i, busy: (100.0 - v).clamp(0.0, 100.0), ..Default::default() });
            }
        }
        for (n, v) in lat.all() {
            if let Some(d) = disk_instance(&n).and_then(|i| disks.get_mut(&i)) {
                d.latency_ms = v * 1000.0;
            }
        }
        for (n, v) in rate.all() {
            if let Some(d) = disk_instance(&n).and_then(|i| disks.get_mut(&i)) {
                d.mbps = v / 1e6;
            }
        }

        // Görev Yöneticisi gibi: programlar motor başına toplanır, kartın yükü en dolu motordur
        let mut load: HashMap<(u64, String), f64> = HashMap::new();
        for (n, v) in engines.all() {
            if let Some((l, e)) = gpu_instance(&n) {
                *load.entry((l, e.to_string())).or_default() += v;
            }
        }
        let used: HashMap<u64, f64> = vram.all().into_iter().filter_map(|(n, v)| Some((gpu_instance(&n)?.0, v / 1048576.0))).collect();
        let g = gpus
            .iter()
            .filter(|_| engines.0.is_some())
            .map(|g| {
                let l = load.iter().filter(|(k, _)| k.0 == g.luid).map(|(_, v)| *v).fold(0.0, f64::max);
                let mut s = GpuSample { luid: g.luid, load: l.min(100.0), vram_used_mb: used.get(&g.luid).copied(), ..Default::default() };
                sensors.fill(&mut s);
                s
            })
            .collect();

        // Aynı programın süreçleri birlikte sayılır (ör. Chrome sekmeleri)
        let (mut pc, mut pm, mut pd) = (HashMap::<String, f64>::new(), HashMap::<String, f64>::new(), HashMap::<String, f64>::new());
        for (pid, p) in sys.iter().flat_map(|s| s.processes()) {
            if matches!(pid.as_u32(), 0) || pid.as_u32() == me {
                continue;
            }
            let n = p.name().to_string_lossy().into_owned();
            let d = p.disk_usage();
            *pc.entry(n.clone()).or_default() += p.cpu_usage() as f64 / threads;
            *pm.entry(n.clone()).or_default() += p.memory() as f64 / 1048576.0;
            *pd.entry(n).or_default() += (d.read_bytes + d.written_bytes) as f64 / 1e6 / dt.max(0.1);
        }
        let top = |m: HashMap<String, f64>, min: f64| m.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).filter(|x| x.1 >= min);

        let mut cpu_by: Vec<(String, f64)> = pc.iter().filter(|x| *x.1 >= 1.0).map(|(n, v)| (n.clone(), *v)).collect();
        cpu_by.sort_by(|a, b| b.1.total_cmp(&a.1));
        cpu_by.truncate(5);

        let free_mb = free_ram_mb();
        let sample = Sample {
            t: (now - start).as_secs_f64(),
            clock: chrono::Local::now().format("%H:%M:%S").to_string(),
            phase: match phase.load(Relaxed) {
                1 => Phase::CpuTest,
                2 => Phase::RamTest,
                3 => Phase::DiskTest,
                _ => Phase::Watch,
            },
            cpu: cpu.one(),
            cpu_max_core: cores.all().into_iter().filter(|(n, _)| !n.contains("_Total")).map(|(_, v)| v).reduce(f64::max),
            cpu_speed_pct: speed.one().filter(|v| *v > 0.0),
            dpc: dpc.one().zip(irq.one()).map(|(a, b)| a + b),
            ram_used_pct: free_mb.filter(|_| ram_mb > 0).map(|f| (100.0 - f / ram_mb as f64 * 100.0).clamp(0.0, 100.0)),
            ram_free_mb: free_mb,
            hard_faults: faults.one(),
            disks: disks.into_values().collect(),
            gpus: g,
            stall_ms: Some(stalled as f64 / 1000.0),
            ping_ms: match ping.load(Relaxed) {
                u64::MAX => None,
                v if v == u64::MAX - 1 => Some(None),
                v => Some(Some(v as f64)),
            },
            top_cpu: top(pc, 1.0),
            cpu_by,
            top_ram: top(pm, 1.0),
            top_disk: top(pd, 0.1),
            foreground: sys.as_ref().and_then(foreground),
            user_mark: mark.swap(false, Relaxed),
        };
        out.lock().unwrap_or_else(|e| e.into_inner()).push(sample);
    }
    unsafe { PdhCloseQuery(pdh.query) };
}

/// Performans sayaçları bozuk olsa da çalışır.
pub fn free_ram_mb() -> Option<f64> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    Some(m.ullAvailPhys as f64 / 1048576.0)
}

fn foreground(sys: &System) -> Option<String> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    Some(sys.process(Pid::from_u32(pid))?.name().to_string_lossy().into_owned())
}

/// 10 ms uyuyup ne kadar geç uyandığına bakar. Yüksek öncelikli olduğu halde gecikiyorsa sistem donmuştur.
fn spawn_stall_probe(worst: Arc<AtomicU64>, quit: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
        let nap = Duration::from_millis(10);
        while !quit.load(Relaxed) {
            let t = Instant::now();
            std::thread::sleep(nap);
            worst.fetch_max(t.elapsed().saturating_sub(nap).as_micros() as u64, Relaxed);
        }
    });
}

/// Ctrl+F8: "şu an kasıyor". Oyun tam ekranken de çalışır.
fn spawn_hotkey(mark: Arc<AtomicBool>, quit: Arc<AtomicBool>) {
    std::thread::spawn(move || unsafe {
        // Ctrl | basılı tutunca tekrarlama
        if RegisterHotKey(None, 1, HOT_KEY_MODIFIERS(0x4002), 0x77).is_err() {
            return;
        }
        while !quit.load(Relaxed) {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_HOTKEY {
                    mark.store(true, Relaxed);
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
}

/// Yalnızca yerel ağdaki modeme (varsayılan ağ geçidi) ping atar; internete paket çıkmaz.
fn spawn_ping(out: Arc<AtomicU64>, quit: Arc<AtomicBool>) {
    std::thread::spawn(move || unsafe {
        let Some(gw) = gateway() else { return };
        let Ok(h) = IcmpCreateFile() else { return };
        let data = [0u8; 32];
        let mut reply = [0u64; 32];
        while !quit.load(Relaxed) {
            let n = IcmpSendEcho(h, gw, data.as_ptr() as *const c_void, 32, None, reply.as_mut_ptr().cast(), 256, 500);
            let r = &*reply.as_ptr().cast::<ICMP_ECHO_REPLY>();
            out.store(if n > 0 && r.Status == 0 { r.RoundTripTime as u64 } else { u64::MAX - 1 }, Relaxed);
            std::thread::sleep(Duration::from_millis(900));
        }
        let _ = IcmpCloseHandle(h);
    });
}

unsafe fn gateway() -> Option<u32> {
    let mut size = 0u32;
    unsafe { GetIpForwardTable(None, &mut size, false) };
    let mut buf = vec![0u32; size as usize / 4 + 64];
    size = (buf.len() * 4) as u32;
    let t = buf.as_mut_ptr().cast::<MIB_IPFORWARDTABLE>();
    if unsafe { GetIpForwardTable(Some(t), &mut size, false) } != 0 {
        return None;
    }
    let rows = unsafe { std::slice::from_raw_parts((&raw const (*t).table).cast::<MIB_IPFORWARDROW>(), (*t).dwNumEntries as usize) };
    rows.iter().filter(|r| r.dwForwardDest == 0 && r.dwForwardNextHop != 0).min_by_key(|r| r.dwForwardMetric1).map(|r| r.dwForwardNextHop)
}
