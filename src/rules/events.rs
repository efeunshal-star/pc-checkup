use crate::model::*;

pub const DAYS: u32 = 30;

/// Mavi ekran kodunun insanca karşılığı ve en olası suçlu.
pub fn bugcheck(code: u32) -> &'static str {
    match code {
        0x0A | 0xD1 => "bir driver belleğe yanlış erişti",
        0x1A | 0x4E | 0x50 => "bellek hatası; RAM ya da driver",
        0x1E | 0x3B | 0x7E | 0x8E => "bir driver ya da sistem dosyası çöktü",
        0x7A | 0x77 => "diskten veri okunamadı; disk ya da kablo",
        0x7B => "açılış diski bulunamadı",
        0x9F => "bir driver uykuya geçişte takıldı",
        0xEF | 0xF4 => "kritik bir Windows süreci durdu; disk olabilir",
        0x101 => "bir işlemci çekirdeği cevap vermedi",
        0x116 | 0x117 | 0x119 | 0x141 => "ekran kartı ya da driver'ı cevap vermedi",
        0x124 => "donanım hatası; işlemci, RAM, güç ya da ısınma",
        0x133 => "bir driver sistemi çok uzun bekletti",
        0x139 => "çekirdek veri yapısı bozuldu; driver ya da RAM",
        0x154 => "bellek sıkıştırma hatası; disk ya da RAM",
        _ => "sebebi bu koddan anlaşılmıyor",
    }
}

pub fn check(s: &Snapshot) -> Vec<Finding> {
    let mut out: Vec<Finding> = s.events.iter().filter(|g| g.count > 0).map(one).collect();
    if !s.events_read {
        out.push(Finding::new(Area::System, Level::Unknown, "Windows hata kayıtlarının tamamı okunamadı").ev("Bu yüzden \"hata yok\" denemez."));
    } else if !out.iter().any(|f| matches!(f.level, Level::Problem | Level::Warning)) {
        out.push(Finding::new(Area::System, Level::Good, format!("Son {DAYS} günde mavi ekran ya da donanım hatası yok")));
    }
    out
}

fn one(g: &EventGroup) -> Finding {
    use EventKind::*;
    let n = g.count;
    let many = |k: usize| if n >= k { Level::Problem } else { Level::Warning };
    let f = |a, l, t: String| Finding::new(a, l, t);
    let r = match g.kind {
        BlueScreen => f(Area::System, Level::Problem, format!("{n} kez mavi ekran"))
            .fix("Aynı kod tekrar ediyorsa önce koddaki şüpheliye bak: driver'ı güncelle, RAM'i ve diski test et.")
            .lag(20),
        UnexpectedShutdown => f(Area::System, many(3), format!("{n} kez aniden kapanmış"))
            .fix("Elektrik kesintisi ya da güç tuşuna basılı tutma değilse güç kaynağına, ısınmaya ve RAM'e bak."),
        HardwareError => f(Area::Cpu, Level::Problem, format!("Windows {n} donanım hatası kaydetmiş (WHEA)"))
            .fix("Overclock/XMP'yi kapat, BIOS'u güncelle. Sürerse işlemci, RAM, ekran kartı ve güç kaynağı sırayla denenmeli.")
            .lag(40),
        DiskBadBlock => f(Area::Disk, Level::Problem, format!("Diskte {n} bozuk blok hatası kaydedilmiş"))
            .fix("Önce yedek al, sonra diski değiştir.")
            .lag(70),
        DiskTimeout => f(Area::Disk, many(10), format!("Disk {n} kez zamanında cevap vermemiş"))
            .fix("Disk kablosunu/yuvasını kontrol et, disk firmware'ini güncelle. Bu hata sırasında bilgisayar saniyelerce donar.")
            .lag(if n >= 10 { 70 } else { 40 }),
        FileSystem => f(Area::Disk, Level::Warning, format!("Dosya sisteminde {n} hata kaydedilmiş"))
            .fix("Yönetici komut satırında \"chkdsk C: /scan\" çalıştır."),
        GpuReset => f(Area::Gpu, many(3), format!("Ekran kartı driver'ı {n} kez çökmüş"))
            .fix("Driver'ı temiz kur. Overclock/undervolt varsa kaldır. Sürerse ısınma, güç kablosu ya da kart arızası olabilir.")
            .lag(55),
        CpuFirmwareLimit => f(Area::Cpu, if n >= 20 { Level::Warning } else { Level::Info }, format!("BIOS {n} kez işlemciyi yavaşlatmış"))
            .fix("Isınma ya da laptop adaptörünün gücü yetersiz olabilir. Orijinal adaptörü kullan, fanı temizle.")
            .lag(if n >= 20 { 45 } else { 15 }),
        MemoryDiag => f(Area::Ram, Level::Problem, "Windows Bellek Tanılama RAM hatası bulmuş".into())
            .fix("Modülleri tek tek deneyip bozuk olanı değiştir.")
            .lag(50),
        AppCrash => f(Area::System, if n >= 20 { Level::Warning } else { Level::Info }, format!("Programlar {n} kez çökmüş"))
            .fix("Hep aynı program çöküyorsa onu yeniden kur; farklı farklı programlarsa RAM'den şüphelen."),
        AppHang => f(Area::System, Level::Info, format!("Programlar {n} kez \"yanıt vermiyor\" olmuş")).lag(10),
    };
    r.ev(format!("Son {DAYS} gün, en son: {}", g.last)).evs(g.details.iter().take(6).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kayit_okunamadiysa_hata_yok_denmez() {
        let f = check(&Snapshot::default());
        assert_eq!((f.len(), f[0].level), (1, Level::Unknown));
        // Bir kısmı okunduysa bulunanlar yine gösterilir
        let g = EventGroup { kind: EventKind::DiskBadBlock, count: 1, last: "x".into(), details: vec![] };
        let f = check(&Snapshot { events: vec![g], ..Default::default() });
        assert_eq!(f.iter().map(|f| f.level).collect::<Vec<_>>(), [Level::Problem, Level::Unknown]);
    }

    #[test]
    fn temiz_kayit_ve_mavi_ekran() {
        let mut s = Snapshot { events_read: true, ..Default::default() };
        assert_eq!(check(&s)[0].level, Level::Good);
        s.events.push(EventGroup { kind: EventKind::BlueScreen, count: 2, last: "x".into(), details: vec![] });
        let f = check(&s);
        assert!(f.len() == 1 && f[0].level == Level::Problem);
    }
}
