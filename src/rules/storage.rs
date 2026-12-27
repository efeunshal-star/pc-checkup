use super::num;
use crate::model::*;

const BACKUP: &str = "Önce önemli dosyalarını hemen yedekle, sonra diski değiştir.";

pub fn check(s: &Snapshot) -> Vec<Finding> {
    let mut out = vec![];
    if s.disks.is_empty() {
        out.push(Finding::new(Area::Disk, Level::Unknown, "Diskler okunamadı").ev("Program yönetici olarak çalışmamış olabilir."));
    }
    for d in &s.disks {
        disk(d, &mut out);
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

fn disk(d: &Disk, out: &mut Vec<Finding>) {
    let name = format!("{} ({}, {} GB)", d.model, kind_label(d.kind), d.size_gb);
    let mut bad: Vec<String> = vec![];
    let mut warn: Vec<String> = vec![];

    if let Some(h) = &d.health {
        for (bit, text) in [
            (0, "yedek alan tükeniyor"),
            (2, "güvenilirliği düştü"),
            (3, "salt okunur moda geçti"),
            (4, "önbellek koruması arızalı"),
        ] {
            if h.critical_bits & (1 << bit) != 0 {
                bad.push(format!("Diskin kendi alarmı: {text}"));
            }
        }
        if h.spare_low && h.critical_bits & 1 == 0 {
            bad.push("Yedek alan üreticinin sınırının altında".into());
        }
        match h.life_left_pct {
            Some(l) if l <= 10 => bad.push(format!("Kalan ömür %{l}")),
            Some(l) if l <= 25 => warn.push(format!("Kalan ömür %{l}")),
            _ => {}
        }
        if let Some(n @ 1..) = h.pending {
            bad.push(format!("{n} sektör okunamıyor ve onarılmayı bekliyor"));
        }
        if let Some(n @ 1..) = h.uncorrectable {
            bad.push(format!("{n} sektör kurtarılamadı"));
        }
        match h.reallocated {
            Some(n @ 50..) => bad.push(format!("{n} bozuk sektör yedeğiyle değiştirilmiş")),
            Some(n @ 1..) => warn.push(format!("{n} bozuk sektör yedeğiyle değiştirilmiş")),
            _ => {}
        }
        if let Some(n @ 1..) = h.media_errors {
            warn.push(format!("{n} veri bütünlüğü hatası kayıtlı"));
        }
    }
    match d.windows_health {
        Some(2) => bad.push("Windows bu diski \"sağlıksız\" olarak işaretlemiş".into()),
        Some(1) => warn.push("Windows bu disk için uyarı veriyor".into()),
        _ => {}
    }
    if let Some(t) = &d.test
        && t.read_errors > 0
    {
        bad.push(format!("Okuma testinde {} noktanın {} tanesi okunamadı", t.points, t.read_errors));
    }

    let summary = summary(d);
    if !bad.is_empty() {
        out.push(Finding::new(Area::Disk, Level::Problem, format!("Disk arızalanıyor: {name}")).evs(bad).evs(warn).evs(summary).fix(BACKUP).lag(70));
    } else if !warn.is_empty() {
        out.push(
            Finding::new(Area::Disk, Level::Warning, format!("Disk yıpranmış: {name}"))
                .evs(warn)
                .evs(summary)
                .fix("Yedeğini güncel tut ve birkaç hafta sonra tekrar ölç. Sayılar artıyorsa diski değiştir.")
                .lag(15),
        );
    } else if d.health.is_some() {
        let life = d.health.as_ref().and_then(|h| h.life_left_pct).map(|l| format!(", kalan ömür %{l}")).unwrap_or_default();
        out.push(Finding::new(Area::Disk, Level::Good, format!("Disk sağlıklı: {name}{life}")).evs(summary));
    } else {
        let why = if d.usb { "USB kutusu diskin sağlık kaydını aktarmıyor olabilir." } else { "Disk ya da denetleyicisi sağlık kaydını vermedi." };
        out.push(Finding::new(Area::Disk, Level::Unknown, format!("Sağlık kaydı okunamadı: {name}")).ev(why).evs(summary));
    }

    if let Some(n @ 100..) = d.health.as_ref().and_then(|h| h.crc_errors) {
        out.push(
            Finding::new(Area::Disk, Level::Warning, format!("SATA kablosu sorunlu olabilir: {}", d.model))
                .ev(format!("{n} aktarım (CRC) hatası kayıtlı. Bu sayaç hiç sıfırlanmaz, eski bir sorundan kalmış olabilir."))
                .fix("SATA kablosunu çıkarıp tak ya da değiştir. Sayı artmaya devam ediyorsa sorun sürüyordur.")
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
            Finding::new(Area::Disk, Level::Warning, format!("Disk çok sıcak: {} {t}°C", d.model))
                .ev(format!("Bu disk türü için sınır {limit}°C."))
                .fix("Kasa hava akışını düzelt; NVMe ise soğutucu tak. Isınan SSD kendini yavaşlatır.")
                .lag(35),
        );
    }
    if d.system && d.kind == DiskKind::Hdd {
        out.push(
            Finding::new(Area::Disk, Level::Problem, "Windows yavaş bir HDD'de kurulu")
                .ev(name.clone())
                .ev("HDD'de rastgele okuma SSD'ye göre yaklaşık 100 kat yavaştır; açılış, güncelleme ve oyun yüklemelerinde bilgisayar kilitlenir gibi olur.")
                .fix("Windows'u bir SSD'ye taşı. Bu bilgisayarda en çok fark yaratacak değişiklik budur.")
                .lag(85),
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
            out.push(
                Finding::new(Area::Disk, Level::Warning, format!("Disk beklenenden yavaş: {}", d.model))
                    .ev(format!("Sıralı okuma {} MB/s (beklenen en az {})", num(t.seq_mbps, 0), num(min_mbps, 0)))
                    .ev(format!("Rastgele okuma {} ms (beklenen en çok {})", num(t.random_ms, 2), num(max_ms, 0)))
                    .fix("Başka program diski kullanırken ölçülmüş olabilir, testi tekrarla. Sürerse kablo/yuva, doluluk ve ısınmaya bak.")
                    .lag(if d.system { 45 } else { 20 }),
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
            p.push(format!("{x} saat çalışmış"));
        }
        if let Some(w) = h.written_tb {
            p.push(format!("{} TB yazılmış", num(w, 1)));
        }
        if let Some(u) = h.unsafe_shutdowns {
            p.push(format!("{u} ani kapanma"));
        }
        if !p.is_empty() {
            v.push(p.join(", "));
        }
    }
    if let Some(t) = &d.test
        && t.points > 0
    {
        v.push(format!(
            "Okuma testi: {} MB/s, rastgele okuma {} ms, en uzun bekleme {} ms, {} nokta denendi",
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
    let ev = format!("{} GB boş / {} GB toplam (%{} boş)", num(v.free_gb, 1), num(v.total_gb, 0), num(pct, 0));
    let fix = "Ayarlar > Sistem > Depolama'dan geçici dosyaları temizle, büyük oyun ve dosyaları başka diske taşı.";
    let title = format!("{} sürücüsü", v.letter);
    Some(match (v.system, v.free_gb, pct) {
        (true, f, _) if f < 5.0 => Finding::new(Area::Disk, Level::Problem, format!("{title} dolmuş")).ev(ev).fix(fix).lag(60),
        (true, f, p) if f < 20.0 || p < 10.0 => Finding::new(Area::Disk, Level::Warning, format!("{title} dolmak üzere")).ev(ev).fix(fix).lag(30),
        (false, _, p) if p < 5.0 => Finding::new(Area::Disk, Level::Info, format!("{title} neredeyse dolu")).ev(ev),
        _ => Finding::new(Area::Disk, Level::Good, format!("{title} yeterince boş")).ev(ev),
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
        let f = check(&ssd(None));
        assert_eq!(f[0].level, Level::Unknown);
        assert!(f.iter().all(|x| x.level != Level::Good));
    }

    #[test]
    fn bekleyen_sektor_yedekle_der() {
        let f = check(&ssd(Some(Health { pending: Some(3), ..Default::default() })));
        assert_eq!(f[0].level, Level::Problem);
        assert!(f[0].fix.as_ref().unwrap().contains("yedekle"));
    }

    #[test]
    fn omur_sinirlari() {
        for (l, want) in [(94, Level::Good), (25, Level::Warning), (10, Level::Problem)] {
            assert_eq!(check(&ssd(Some(Health { life_left_pct: Some(l), ..Default::default() })))[0].level, want);
        }
    }

    #[test]
    fn hdd_yalnizca_windows_uzerindeyse_kasma_sebebi() {
        for (system, n) in [(true, 1), (false, 0)] {
            let s = Snapshot { disks: vec![Disk { kind: DiskKind::Hdd, system, ..Default::default() }], ..Default::default() };
            assert_eq!(check(&s).iter().filter(|f| f.lag >= 80).count(), n);
        }
    }

    #[test]
    fn dolu_c_surucusu() {
        let v = |free| volume(&Volume { letter: "C:".into(), total_gb: 500.0, free_gb: free, system: true }).unwrap().level;
        assert_eq!((v(3.0), v(30.0), v(200.0)), (Level::Problem, Level::Warning, Level::Good));
    }
}
