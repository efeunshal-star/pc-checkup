use crate::{s, t};
use super::{avg, num};
use crate::model::*;

fn backup() -> &'static str {
    s!("Önce önemli dosyalarını hemen yedekle, sonra diski değiştir.", "Back up your important files right away, then replace the disk.")
}

pub fn check(s: &Snapshot, samples: &[Sample]) -> Vec<Finding> {
    let load = avg(samples.iter().filter(|x| x.phase == Phase::DiskTest).filter_map(|x| x.cpu)).filter(|v| *v >= 40.0);
    let mut out = vec![];
    if s.disks.is_empty() {
        out.push(Finding::new(Area::Disk, Level::Unknown, s!("Diskler okunamadı", "Disks could not be read")).ev(s!("Program yönetici olarak çalışmamış olabilir.", "The program may not have run as administrator.")));
    }
    for d in &s.disks {
        disk(d, load, &mut out);
    }
    for v in &s.volumes {
        out.extend(volume(v));
    }
    out
}

pub fn kind_label(k: DiskKind) -> &'static str {
    match k {
        DiskKind::Hdd => "HDD",
        DiskKind::Ssd => "SSD",
        DiskKind::Nvme => "NVMe SSD",
        DiskKind::Unknown => "Disk",
    }
}

/// `load`: disk testi sırasında bilgisayar başka işle meşgulse işlemci kullanımı
fn disk(d: &Disk, load: Option<f64>, out: &mut Vec<Finding>) {
    let name = format!("{} ({}, {} GB)", d.model, kind_label(d.kind), d.size_gb);
    let mut bad: Vec<String> = vec![];
    let mut warn: Vec<String> = vec![];

    if let Some(h) = &d.health {
        for (bit, text) in [
            (0, s!("yedek alan tükeniyor", "spare area is running out")),
            (2, s!("güvenilirliği düştü", "reliability has degraded")),
            (3, s!("salt okunur moda geçti", "switched to read-only mode")),
            (4, s!("önbellek koruması arızalı", "cache protection has failed")),
        ] {
            if h.critical_bits & (1 << bit) != 0 {
                bad.push(t!("Diskin kendi alarmı: {text}", "The disk's own alarm: {text}"));
            }
        }
        if h.spare_low && h.critical_bits & 1 == 0 {
            bad.push(s!("Yedek alan üreticinin sınırının altında", "Spare area is below the maker's limit").into());
        }
        match h.life_left_pct {
            Some(l) if l <= 10 => bad.push(t!("Kalan ömür %{l}", "{l}% of its life left")),
            Some(l) if l <= 25 => warn.push(t!("Kalan ömür %{l}", "{l}% of its life left")),
            _ => {}
        }
        if let Some(n @ 1..) = h.pending {
            bad.push(t!("{n} sektör okunamıyor ve onarılmayı bekliyor", "Unreadable sectors waiting for repair: {n}"));
        }
        if let Some(n @ 1..) = h.uncorrectable {
            bad.push(t!("{n} sektör kurtarılamadı", "Sectors that could not be recovered: {n}"));
        }
        match h.reallocated {
            Some(n @ 50..) => bad.push(t!("{n} bozuk sektör yedeğiyle değiştirilmiş", "Bad sectors replaced with spares: {n}")),
            Some(n @ 1..) => warn.push(t!("{n} bozuk sektör yedeğiyle değiştirilmiş", "Bad sectors replaced with spares: {n}")),
            _ => {}
        }
        if let Some(n @ 1..) = h.media_errors {
            warn.push(t!("{n} veri bütünlüğü hatası kayıtlı", "Data integrity errors logged: {n}"));
        }
    }
    match d.windows_health {
        Some(2) => bad.push(s!("Windows bu diski \"sağlıksız\" olarak işaretlemiş", "Windows has marked this disk as \"unhealthy\"").into()),
        Some(1) => warn.push(s!("Windows bu disk için uyarı veriyor", "Windows shows a warning for this disk").into()),
        _ => {}
    }
    if let Some(t) = &d.test
        && t.read_errors > 0
    {
        bad.push(t!("Okuma testinde {} noktanın {} tanesi okunamadı", "In the read test of {} points, {} could not be read", t.points, t.read_errors));
    }

    let summary = summary(d);
    if !bad.is_empty() {
        out.push(Finding::new(Area::Disk, Level::Problem, t!("Disk arızalanıyor: {name}", "The disk is failing: {name}")).evs(bad).evs(warn).evs(summary).fix(backup()).lag(70));
    } else if !warn.is_empty() {
        out.push(
            Finding::new(Area::Disk, Level::Warning, t!("Disk yıpranmış: {name}", "The disk is worn: {name}"))
                .evs(warn)
                .evs(summary)
                .fix(s!("Yedeğini güncel tut ve birkaç hafta sonra tekrar ölç. Sayılar artıyorsa diski değiştir.", "Keep your backup current and measure again in a few weeks. If the numbers grow, replace the disk."))
                .lag(15),
        );
    } else if d.health.is_some() {
        let life = d.health.as_ref().and_then(|h| h.life_left_pct).map(|l| t!(", kalan ömür %{l}", ", {l}% life left")).unwrap_or_default();
        out.push(Finding::new(Area::Disk, Level::Good, t!("Disk sağlıklı: {name}{life}", "The disk is healthy: {name}{life}")).evs(summary));
    } else {
        let why = if d.usb { s!("USB kutusu diskin sağlık kaydını aktarmıyor olabilir.", "The USB enclosure may not pass on the disk's health data.") } else { s!("Disk ya da denetleyicisi sağlık kaydını vermedi.", "The disk or its controller did not provide health data.") };
        out.push(Finding::new(Area::Disk, Level::Unknown, t!("Sağlık kaydı okunamadı: {name}", "Health data could not be read: {name}")).ev(why).evs(summary));
    }

    if let Some(n @ 100..) = d.health.as_ref().and_then(|h| h.crc_errors) {
        out.push(
            Finding::new(Area::Disk, Level::Warning, t!("SATA kablosu sorunlu olabilir: {}", "The SATA cable may be bad: {}", d.model))
                .ev(t!("{n} aktarım (CRC) hatası kayıtlı. Bu sayaç hiç sıfırlanmaz, eski bir sorundan kalmış olabilir.", "Transfer (CRC) errors logged: {n}. This counter never resets, so it may be from an old problem."))
                .fix(s!("SATA kablosunu çıkarıp tak ya da değiştir. Sayı artmaya devam ediyorsa sorun sürüyordur.", "Reseat or replace the SATA cable. If the number keeps growing, the problem is still there."))
                .lag(20),
        );
    }
    let limit = match d.kind {
        DiskKind::Nvme => 75,
        DiskKind::Ssd => 65,
        _ => 55,
    };
    if let Some(t) = d.health.as_ref().and_then(|h| h.temp_c)
        && t >= limit
    {
        out.push(
            Finding::new(Area::Disk, Level::Warning, t!("Disk çok sıcak: {} {t}°C", "The disk is too hot: {} {t}°C", d.model))
                .ev(t!("Bu disk türü için sınır {limit}°C.", "The limit for this type of disk is {limit}°C."))
                .fix(s!("Kasa hava akışını düzelt; NVMe ise soğutucu tak. Isınan SSD kendini yavaşlatır.", "Improve the case airflow; for NVMe, add a heatsink. A hot SSD slows itself down."))
                .lag(35),
        );
    }
    if d.system && d.kind == DiskKind::Hdd {
        out.push(
            Finding::new(Area::Disk, Level::Problem, s!("Windows yavaş bir HDD'de kurulu", "Windows is installed on a slow HDD"))
                .ev(name.clone())
                .ev(s!("HDD'de rastgele okuma SSD'ye göre yaklaşık 100 kat yavaştır; açılış, güncelleme ve oyun yüklemelerinde bilgisayar kilitlenir gibi olur.", "Random reads on an HDD are about 100 times slower than on an SSD; the computer seems to lock up while booting, updating and loading games."))
                .fix(s!("Windows'u bir SSD'ye taşı. Bu bilgisayarda en çok fark yaratacak değişiklik budur.", "Move Windows to an SSD. No other change will make a bigger difference on this computer."))
                .lag(85),
        );
    }
    if let Some(t) = &d.test
        && t.worst_ms >= 1000.0
    {
        out.push(
            Finding::new(Area::Disk, Level::Warning, t!("Disk testte {} saniye dondu: {}", "The disk froze for {} seconds in the test: {}", num(t.worst_ms / 1000.0, 1), d.model))
                .ev(t!("Tek bir okuma {} ms sürdü; normalde birkaç ms sürer. Bu diskteki oyun ya da program o sırada donar.", "A single read took {} ms; it normally takes a few. A game or program on this disk freezes meanwhile.", num(t.worst_ms, 0)))
                .fix(if d.usb {
                    s!("Önemli dosyalarını yedekle. Diski başka kabloyla, hub kullanmadan başka bir USB portuna tak ve testi tekrarla. Sürerse kutu ya da disk arızalı olabilir.", "Back up your important files. Connect the disk with another cable to another USB port, without a hub, and repeat the test. If it continues, the enclosure or the disk may be faulty.")
                } else {
                    s!("Önemli dosyalarını yedekle ve testi tekrarla. Sürerse disk ya da kablosu arızalı olabilir.", "Back up your important files and repeat the test. If it continues, the disk or its cable may be faulty.")
                })
                .lag(45),
        );
    }
    if let Some(t) = &d.test
        && !d.usb
        && t.points > 0
    {
        let (min_mbps, max_ms) = match d.kind {
            DiskKind::Nvme => (700.0, 2.0),
            DiskKind::Ssd => (150.0, 3.0),
            DiskKind::Hdd => (50.0, 35.0),
            DiskKind::Unknown => (0.0, f64::MAX),
        };
        if t.seq_mbps < min_mbps || t.random_ms > max_ms {
            let mut f = Finding::new(Area::Disk, if load.is_some() { Level::Info } else { Level::Warning }, t!("Disk beklenenden yavaş: {}", "The disk is slower than expected: {}", d.model));
            if t.seq_mbps < min_mbps {
                f = f.ev(t!("Sıralı okuma {} MB/s (beklenen en az {})", "Sequential read {} MB/s (expected at least {})", num(t.seq_mbps, 0), num(min_mbps, 0)));
            }
            if t.random_ms > max_ms {
                f = f.ev(t!("Rastgele okuma {} ms (beklenen en çok {})", "Random read {} ms (expected at most {})", num(t.random_ms, 2), num(max_ms, 0)));
            }
            if let Some(l) = load {
                f = f.ev(t!("Test sırasında işlemci %{} doluydu, sonuç bu yüzden düşük çıkmış olabilir.", "The CPU was {}% busy during the test, which may have lowered the result.", num(l, 0)));
            }
            out.push(
                f.fix(s!("Başka program diski kullanırken ölçülmüş olabilir, testi tekrarla. Sürerse kablo/yuva, doluluk ve ısınmaya bak.", "Another program may have been using the disk; repeat the test. If it stays slow, check the cable/slot, free space and temperature."))
                    .lag(if load.is_some() { 0 } else if d.system { 45 } else { 20 }),
            );
        }
    }
}

fn summary(d: &Disk) -> Vec<String> {
    let mut v = vec![];
    if let Some(h) = &d.health {
        let mut p = vec![];
        if let Some(t) = h.temp_c {
            p.push(format!("{t}°C"));
        }
        if let Some(x) = h.hours {
            p.push(t!("{x} saat çalışmış", "{x} hours in use"));
        }
        if let Some(w) = h.written_tb {
            p.push(t!("{} TB yazılmış", "{} TB written", num(w, 1)));
        }
        if let Some(u) = h.unsafe_shutdowns {
            p.push(t!("{u} ani kapanma", "unsafe shutdowns: {u}"));
        }
        if !p.is_empty() {
            v.push(p.join(", "));
        }
    }
    if let Some(t) = &d.test
        && t.points > 0
    {
        v.push(t!("Okuma testi: {} MB/s, rastgele okuma {} ms, en uzun bekleme {} ms, {} nokta denendi", "Read test: {} MB/s, random read {} ms, longest wait {} ms, {} points tested",
            num(t.seq_mbps, 0), num(t.random_ms, 2), num(t.worst_ms, 0), t.points
        ));
    }
    v
}

fn volume(v: &Volume) -> Option<Finding> {
    if v.total_gb < 20.0 {
        return None;
    }
    let pct = v.free_gb / v.total_gb * 100.0;
    let ev = t!("{} GB boş / {} GB toplam (%{} boş)", "{} GB free / {} GB total ({}% free)", num(v.free_gb, 1), num(v.total_gb, 0), num(pct, 0));
    let fix = s!("Ayarlar > Sistem > Depolama'dan geçici dosyaları temizle, büyük oyun ve dosyaları başka diske taşı.", "Clear temporary files in Settings > System > Storage and move large games and files to another disk.");
    let title = t!("{} sürücüsü", "Drive {}", v.letter);
    Some(match (v.system, v.free_gb, pct) {
        (true, f, _) if f < 5.0 => Finding::new(Area::Disk, Level::Problem, t!("{title} dolmuş", "{title} is full")).ev(ev).fix(fix).lag(60),
        (true, f, p) if f < 20.0 || p < 10.0 => Finding::new(Area::Disk, Level::Warning, t!("{title} dolmak üzere", "{title} is almost full")).ev(ev).fix(fix).lag(30),
        (false, _, p) if p < 5.0 => Finding::new(Area::Disk, Level::Info, t!("{title} neredeyse dolu", "{title} is nearly full")).ev(ev),
        _ => Finding::new(Area::Disk, Level::Good, t!("{title} yeterince boş", "{title} has enough free space")).ev(ev),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ssd(h: Option<Health>) -> Snapshot {
        Snapshot { disks: vec![Disk { model: "X".into(), kind: DiskKind::Nvme, health: h, ..Default::default() }], ..Default::default() }
    }

    #[test]
    fn saglik_kaydi_yoksa_saglikli_denmez() {
        let f = check(&ssd(None), &[]);
        assert_eq!(f[0].level, Level::Unknown);
        assert!(f.iter().all(|x| x.level != Level::Good));
    }

    #[test]
    fn bekleyen_sektor_yedekle_der() {
        let f = check(&ssd(Some(Health { pending: Some(3), ..Default::default() })), &[]);
        assert_eq!(f[0].level, Level::Problem);
        assert!(f[0].fix.as_ref().unwrap().contains("yedekle"));
    }

    #[test]
    fn omur_sinirlari() {
        for (l, want) in [(94, Level::Good), (25, Level::Warning), (10, Level::Problem)] {
            assert_eq!(check(&ssd(Some(Health { life_left_pct: Some(l), ..Default::default() })), &[])[0].level, want);
        }
    }

    #[test]
    fn hdd_yalnizca_windows_uzerindeyse_kasma_sebebi() {
        for (system, n) in [(true, 1), (false, 0)] {
            let s = Snapshot { disks: vec![Disk { kind: DiskKind::Hdd, system, ..Default::default() }], ..Default::default() };
            assert_eq!(check(&s, &[]).iter().filter(|f| f.lag >= 80).count(), n);
        }
    }

    #[test]
    fn dolu_c_surucusu() {
        let v = |free| volume(&Volume { letter: "C:".into(), total_gb: 500.0, free_gb: free, system: true }).unwrap().level;
        assert_eq!((v(3.0), v(30.0), v(200.0)), (Level::Problem, Level::Warning, Level::Good));
    }

    #[test]
    fn usb_disk_donmasi_soylenir() {
        let t = DiskTest { seq_mbps: 236.0, random_ms: 26.7, worst_ms: 7922.0, points: 310, read_errors: 0 };
        let f = check(&Snapshot { disks: vec![Disk { usb: true, kind: DiskKind::Ssd, test: Some(t), ..Default::default() }], ..Default::default() }, &[]);
        let x = f.iter().find(|f| f.title.contains("7,9 saniye dondu")).unwrap();
        assert!(x.level == Level::Warning && x.fix.as_ref().unwrap().contains("USB"));
    }

    #[test]
    fn mesgul_bilgisayarda_yavas_disk_suclanmaz() {
        let t = DiskTest { seq_mbps: 425.0, random_ms: 0.48, worst_ms: 6.0, points: 400, read_errors: 0 };
        let s = Snapshot { disks: vec![Disk { kind: DiskKind::Nvme, system: true, test: Some(t), ..Default::default() }], ..Default::default() };
        let slow = |cpu| {
            let w = vec![Sample { phase: Phase::DiskTest, cpu: Some(cpu), ..Default::default() }; 5];
            check(&s, &w).into_iter().find(|f| f.title.contains("yavaş")).unwrap()
        };
        assert_eq!((slow(5.0).level, slow(5.0).evidence.len()), (Level::Warning, 1));
        assert_eq!((slow(60.0).level, slow(60.0).lag), (Level::Info, 0));
    }
}
