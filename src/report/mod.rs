use crate::{s, t};
pub mod html;
pub mod text;

use crate::model::*;
use crate::rules::Verdict;

pub struct Meta {
    pub mode: &'static str,
    pub when: String,
    pub minutes: f64,
}

pub fn count(f: &[Finding], l: Level) -> usize {
    f.iter().filter(|x| x.level == l).count()
}

pub fn headline(f: &[Finding]) -> String {
    match (count(f, Level::Problem), count(f, Level::Warning)) {
        (0, 0) => s!("Sorun bulunamadı", "No problems found").into(),
        (0, w) => t!("{w} uyarı", "Warnings: {w}"),
        (p, 0) => t!("{p} sorun", "Problems: {p}"),
        (p, w) => t!("{p} sorun, {w} uyarı", "Problems: {p}, warnings: {w}"),
    }
}

pub fn verdict_title(v: Verdict) -> &'static str {
    match v {
        Verdict::Lagging => s!("Neden kasıyor?", "Why is it lagging?"),
        Verdict::Possible => s!("Ağır bir sebep yok, ama bunlar kasma yapabilir", "No major cause, but these can cause lag"),
        Verdict::Healthy => s!("Neden kasmıyor?", "Why is it running well?"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules;
    use chrono::NaiveDate;

    /// Olabildiğince çok bulgu üreten iki uç bilgisayar: biri her şeyi bozuk, diğeri okunamayanlarla dolu.
    fn cases() -> Vec<(Snapshot, Vec<Sample>)> {
        let hw = |cc: &str| format!("PCI\\VEN_10DE&DEV_1&CC_{cc}");
        let mut devices: Vec<Device> = [1, 3, 10, 12, 14, 18, 19, 21, 22, 24, 28, 29, 31, 37, 38, 40, 43, 48, 52, 99]
            .iter()
            .zip(["0300", "0403", "0200", "0C05", "0106", "0C03", "FF00"].iter().cycle())
            .map(|(c, cc)| Device { id: hw(cc), hw_ids: vec![hw(cc)], error_code: *c, ..Default::default() })
            .collect();
        let old = NaiveDate::from_ymd_opt(2020, 5, 1);
        for (class, id) in [("Display", "PCI\\VEN_10DE"), ("MEDIA", "HDAUDIO\\X"), ("System", "PCI\\VEN_8086"), ("Processor", "ACPI\\X")] {
            let d = Driver { version: "31.0.15.3623".into(), date: old, provider: "Intel".into(), inf: String::new() };
            devices.push(Device { name: "Dev".into(), class: class.into(), id: id.into(), driver: Some(d), ..Default::default() });
        }
        use EventKind::*;
        let events = [BlueScreen, UnexpectedShutdown, HardwareError, DiskBadBlock, DiskTimeout, FileSystem, GpuReset, CpuFirmwareLimit, MemoryDiag, AppCrash, AppHang]
            .map(|kind| EventGroup { kind, count: 25, last: "x".into(), details: vec![rules::events::bugcheck(0x124).into()] })
            .to_vec();
        let gpu = |name: &str, luid, integrated| Gpu { name: name.into(), luid, vram_mb: 8000, integrated, pcie: Some(Pcie { width: 4, max_width: 16 }) };
        let bad = Health { life_left_pct: Some(5), temp_c: Some(90), critical_bits: 0xFF, pending: Some(1), uncorrectable: Some(1), reallocated: Some(60), media_errors: Some(2), crc_errors: Some(500), hours: Some(9), written_tb: Some(1.5), unsafe_shutdowns: Some(3), ..Default::default() };
        let worn = Health { life_left_pct: Some(20), reallocated: Some(2), ..Default::default() };
        let test = DiskTest { seq_mbps: 10.0, random_ms: 90.0, worst_ms: 900.0, points: 400, read_errors: 2 };
        let module = RamModule { size_mb: 4096, rated_mhz: 3200, running_mhz: 2133, ddr: Some(4), ..Default::default() };
        let volume = |system, free_gb| Volume { letter: "C:".into(), total_gb: 500.0, free_gb, system };
        let broken = Snapshot {
            computer: Computer { name: "PC".into(), os: "Windows 10 Pro".into(), build: 19045, uptime_hours: 900.0, ..Default::default() },
            devices,
            cpu: Cpu { name: "CPU".into(), cores: 2, threads: 2, base_mhz: 2000 },
            ram: Ram { total_mb: 4096, modules: vec![module], slots: Some(2) },
            gpus: vec![gpu("iGPU", 1, true), gpu("dGPU", 2, false)],
            displays: vec![Display { gpu: "iGPU".into(), hz: 60, max_hz: 144, ..Default::default() }, Display { hz: 60, max_hz: 60, ..Default::default() }],
            disks: vec![
                Disk { kind: DiskKind::Hdd, system: true, health: Some(bad), windows_health: Some(2), test: Some(test), ..Default::default() },
                Disk { kind: DiskKind::Nvme, health: Some(worn), windows_health: Some(1), ..Default::default() },
                Disk { usb: true, ..Default::default() },
            ],
            volumes: vec![volume(true, 1.0), volume(true, 30.0), volume(true, 300.0), volume(false, 5.0)],
            battery: Some(Battery { design_mwh: Some(50000), full_mwh: Some(10000), cycles: Some(900) }),
            power: Power { on_battery: true, saver_plan: true, plan: "x".into() },
            startup: vec![StartupItem::default(); 20],
            antivirus: vec!["A".into(), "B".into()],
            events,
            events_read: true,
            cpu_test: Some(CpuTest { seconds: 60, rate: (0..60).map(|i| 100.0 - i as f64).collect(), wrong_results: 0 }),
            ram_test: Some(RamTest { tested_mb: 1000, errors: 4 }),
            today: NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(),
            ..Default::default()
        };
        let load = |i: usize| Sample {
            phase: if i > 90 { Phase::CpuTest } else { Phase::Watch },
            cpu: Some(if i % 2 == 0 { 99.0 } else { 40.0 }),
            cpu_max_core: Some(100.0),
            cpu_by: vec![("a.exe".into(), 20.0)],
            cpu_speed_pct: Some(50.0),
            dpc: Some(20.0),
            ram_used_pct: Some(97.0),
            ram_free_mb: Some(200.0),
            disks: vec![DiskSample { index: 0, busy: 100.0, latency_ms: 200.0, mbps: 1.0 }],
            gpus: vec![GpuSample { luid: 2, load: 100.0, vram_used_mb: Some(7990.0), temp_c: Some(95.0), thermal_throttle: Some(i % 3 == 0) }],
            stall_ms: Some(if i % 9 == 0 { 1200.0 } else { 1.0 }),
            ping_ms: Some((i % 4 != 0).then_some(200.0)),
            top_cpu: Some(("a.exe".into(), 50.0)),
            top_ram: Some(("a.exe".into(), 50.0)),
            top_disk: Some(("a.exe".into(), 50.0)),
            user_mark: i == 50,
            ..Default::default()
        };
        let mut wrong = Snapshot { cpu_test: Some(CpuTest { seconds: 5, rate: vec![], wrong_results: 3 }), battery: Some(Battery::default()), ..Default::default() };
        wrong.computer.virtual_machine = true;
        let calm = Sample { cpu: Some(5.0), user_mark: false, ..Default::default() };
        let marked = Sample { user_mark: true, ..calm.clone() };
        let ok = Snapshot {
            cpu_test: Some(CpuTest { seconds: 60, rate: vec![1.0; 60], wrong_results: 0 }),
            ram_test: Some(RamTest { tested_mb: 100, errors: 0 }),
            ram: Ram { total_mb: 16384, ..Default::default() },
            devices: vec![Device::default()],
            events_read: true,
            ..Default::default()
        };
        let short = Snapshot { cpu_test: Some(CpuTest::default()), ram_test: Some(RamTest::default()), ram: Ram { total_mb: 8192, ..Default::default() }, ..Default::default() };
        vec![
            (broken, (0..160).map(load).collect()),
            (wrong, vec![Sample::default(); 30]),
            (ok.clone(), vec![calm; 30]),
            (ok, [vec![marked], vec![Sample { cpu: Some(5.0), ..Default::default() }; 30]].concat()),
            (short, vec![Sample::default(); 3]),
            (Snapshot::default(), vec![]),
        ]
    }

    fn pages() -> Vec<String> {
        cases()
            .into_iter()
            .map(|(s, w)| {
                let f = rules::run(&s, &w);
                text::render(&f) + &html::render(&s, &f, &w, &Meta { mode: "x", when: "x".into(), minutes: 1.0 })
            })
            .collect()
    }

    #[test]
    fn ingilizce_raporda_turkce_kalmaz() {
        crate::lang::set_english(true);
        for p in pages() {
            for line in p.split(['\n', '>']) {
                assert!(!line.contains(|c| "ÇĞİÖŞÜçğıöşü".contains(c)), "Türkçe kaldı: {line}");
                for w in [" ve ", " bir ", " yok", " ile ", "RAM doldu", "disk arı"] {
                    assert!(!line.contains(w), "Türkçe kaldı: {line}");
                }
            }
        }
        assert!(pages()[0].contains("Why is it lagging?") && pages()[0].contains("lang=en"));
    }

    #[test]
    fn varsayilan_dil_turkce() {
        assert!(pages()[0].contains("Neden kasıyor?") && pages()[0].contains("lang=tr"));
    }
}
