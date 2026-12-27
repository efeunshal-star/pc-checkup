//! Uydurma verilerle örnek rapor üretir: cargo run --example ornek_rapor [-- en] > rapor.html
use pc_checkup::{model::*, report, rules};

fn main() {
    let en = std::env::args().any(|a| a == "en");
    pc_checkup::lang::set_english(en);
    let say = |tr: &str, e: &str| String::from(if en { e } else { tr });
    let d = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d);
    let dev = |name: &str, class: &str, id: &str, code, drv: Option<(&str, Option<chrono::NaiveDate>, &str)>| Device {
        name: name.into(), class: class.into(), id: id.into(), hw_ids: vec![id.into()], error_code: code, service: String::new(),
        driver: drv.map(|(v, date, p)| Driver { version: v.into(), date, provider: p.into(), inf: String::new() }),
    };
    let s = Snapshot {
        computer: Computer { name: say("ORNEK-PC", "SAMPLE-PC"), maker: say("Örnek", "Sample"), model: say("Masaüstü (uydurma veri)", "Desktop (made-up data)"), board: "B550".into(), bios: "2.40".into(), bios_date: d(2022, 5, 1), os: "Windows 11 Pro".into(), build: 26200, uptime_hours: 260.0, ..Default::default() },
        devices: vec![
            dev("NVIDIA GeForce RTX 3060", "Display", "PCI\\VEN_10DE&DEV_2503", 0, Some(("31.0.15.3623", d(2023, 6, 8), "NVIDIA"))),
            dev("", "", "PCI\\VEN_1022&DEV_1487&CC_0403", 28, None),
            dev("Realtek PCIe GbE", "Net", "PCI\\VEN_10EC&DEV_8168", 0, Some(("10.68.815.2023", d(2023, 8, 15), "Realtek"))),
            dev("AMD Ryzen 5 5600X", "Processor", "ACPI\\AUTHENTICAMD", 0, None),
        ],
        cpu: Cpu { name: "AMD Ryzen 5 5600X".into(), cores: 6, threads: 12, base_mhz: 3700 },
        ram: Ram { total_mb: 8100, slots: Some(4), modules: vec![RamModule { size_mb: 8192, rated_mhz: 3200, running_mhz: 2400, ddr: Some(4), maker: "Kingston".into(), part: "KF3200".into(), slot: "DIMM_A2".into() }] },
        gpus: vec![Gpu { name: "NVIDIA GeForce RTX 3060".into(), luid: 1, vram_mb: 12288, ..Default::default() }],
        displays: vec![Display { name: String::new(), gpu: "NVIDIA GeForce RTX 3060".into(), width: 1920, height: 1080, hz: 60, max_hz: 144 }],
        disks: vec![
            Disk { model: say("Örnek HDD 1TB", "Sample HDD 1TB"), kind: DiskKind::Hdd, size_gb: 1000, system: true, bus: "SATA".into(), health: Some(Health { temp_c: Some(38), hours: Some(31200), pending: Some(8), reallocated: Some(24), ..Default::default() }), ..Default::default() },
            Disk { index: 1, model: say("Örnek NVMe", "Sample NVMe"), kind: DiskKind::Nvme, size_gb: 500, bus: "NVMe".into(), health: Some(Health { life_left_pct: Some(94), temp_c: Some(41), hours: Some(4100), written_tb: Some(18.2), ..Default::default() }), test: Some(DiskTest { seq_mbps: 2900.0, random_ms: 0.08, worst_ms: 2.0, points: 400, read_errors: 0 }), ..Default::default() },
        ],
        volumes: vec![Volume { letter: "C:".into(), total_gb: 930.0, free_gb: 41.0, system: true }],
        events_read: true,
        events: vec![EventGroup { kind: EventKind::DiskTimeout, count: 14, last: say("26.12.2026 22:41", "26 Dec 2026 22:41"), details: vec!["disk: \\Device\\Harddisk0\\DR0".into()] }],
        cpu_test: Some(CpuTest { seconds: 60, rate: vec![100.0; 60], wrong_results: 0 }),
        today: d(2026, 12, 27).unwrap(),
        ..Default::default()
    };
    let w: Vec<Sample> = (0..300).map(|i| {
        let test = i >= 180;
        let busy = !test && (60..75).contains(&i);
        Sample {
            t: i as f64, clock: format!("21:{:02}:{:02}", i / 60, i % 60),
            phase: if test { Phase::CpuTest } else { Phase::Watch },
            cpu: Some(if test && i < 240 { 100.0 } else { 18.0 + (i % 7) as f64 * 3.0 }), cpu_speed_pct: Some(118.0),
            ram_used_pct: Some(78.0 + (i % 40) as f64 / 8.0), ram_free_mb: Some(1500.0),
            disks: vec![DiskSample { index: 0, busy: if busy || i > 240 { 100.0 } else { 9.0 + (i % 5) as f64 * 4.0 }, latency_ms: if busy { 210.0 } else { 8.0 }, mbps: 12.0 }],
            gpus: vec![GpuSample { luid: 1, load: 30.0 + (i % 11) as f64, temp_c: Some(61.0), ..Default::default() }],
            stall_ms: Some(if busy && i % 3 == 0 { 480.0 } else { 4.0 }), top_disk: Some(("OneDrive.exe".into(), 9.0)), foreground: Some(say("oyun.exe", "game.exe")),
            ..Default::default()
        }
    }).collect();
    let f = rules::run(&s, &w);
    eprintln!("{}", report::text::render(&f));
    print!("{}", report::html::render(&s, &f, &w, &report::Meta { mode: if en { "Full check-up" } else { "Tam check-up" }, when: say("27.12.2026 21:05", "27 Dec 2026 21:05"), minutes: 6.0 }));
}
