use crate::{s, t};
use crate::model::*;

pub const DAYS: u32 = 30;

/// Mavi ekran kodunun insanca karşılığı ve en olası suçlu.
pub fn bugcheck(code: u32) -> &'static str {
    match code {
        0x0A | 0xD1 => s!("bir driver belleğe yanlış erişti", "a driver accessed memory incorrectly"),
        0x1A | 0x4E | 0x50 => s!("bellek hatası; RAM ya da driver", "memory error; RAM or a driver"),
        0x1E | 0x3B | 0x7E | 0x8E => s!("bir driver ya da sistem dosyası çöktü", "a driver or system file crashed"),
        0x7A | 0x77 => s!("diskten veri okunamadı; disk ya da kablo", "data could not be read from disk; disk or cable"),
        0x7B => s!("açılış diski bulunamadı", "the boot disk was not found"),
        0x9F => s!("bir driver uykuya geçişte takıldı", "a driver got stuck while going to sleep"),
        0xEF | 0xF4 => s!("kritik bir Windows süreci durdu; disk olabilir", "a critical Windows process stopped; may be the disk"),
        0x101 => s!("bir işlemci çekirdeği cevap vermedi", "a CPU core stopped responding"),
        0x116 | 0x117 | 0x119 | 0x141 => s!("ekran kartı ya da driver'ı cevap vermedi", "the graphics card or its driver stopped responding"),
        0x124 => s!("donanım hatası; işlemci, RAM, güç ya da ısınma", "hardware error; CPU, RAM, power or overheating"),
        0x133 => s!("bir driver sistemi çok uzun bekletti", "a driver kept the system waiting too long"),
        0x139 => s!("çekirdek veri yapısı bozuldu; driver ya da RAM", "a kernel data structure was corrupted; a driver or RAM"),
        0x154 => s!("bellek sıkıştırma hatası; disk ya da RAM", "memory compression error; disk or RAM"),
        _ => s!("sebebi bu koddan anlaşılmıyor", "the cause cannot be told from this code"),
    }
}

pub fn check(s: &Snapshot) -> Vec<Finding> {
    let mut out: Vec<Finding> = s.events.iter().filter(|g| g.count > 0).map(one).collect();
    if !s.events_read {
        out.push(Finding::new(Area::System, Level::Unknown, s!("Windows hata kayıtlarının tamamı okunamadı", "Some of the Windows error logs could not be read")).ev(s!("Bu yüzden \"hata yok\" denemez.", "So it cannot be said that there are no errors.")));
    } else if !out.iter().any(|f| matches!(f.level, Level::Problem | Level::Warning)) {
        out.push(Finding::new(Area::System, Level::Good, t!("Son {DAYS} günde mavi ekran ya da donanım hatası yok", "No blue screens or hardware errors in the last {DAYS} days")));
    }
    out
}

fn one(g: &EventGroup) -> Finding {
    use EventKind::*;
    let n = g.count;
    let many = |k: usize| if n >= k { Level::Problem } else { Level::Warning };
    let f = |a, l, t: String| Finding::new(a, l, t);
    let r = match g.kind {
        BlueScreen => f(Area::System, Level::Problem, t!("{n} kez mavi ekran", "Blue screens: {n}"))
            .fix(s!("Aynı kod tekrar ediyorsa önce koddaki şüpheliye bak: driver'ı güncelle, RAM'i ve diski test et.", "If the same code repeats, start with the suspect it names: update the driver, test the RAM and the disk."))
            .lag(20),
        UnexpectedShutdown => f(Area::System, many(3), t!("{n} kez aniden kapanmış", "Sudden shutdowns: {n}"))
            .fix(s!("Elektrik kesintisi ya da güç tuşuna basılı tutma değilse güç kaynağına, ısınmaya ve RAM'e bak.", "If it was not a power cut or someone holding the power button, check the power supply, overheating and the RAM.")),
        HardwareError => f(Area::Cpu, Level::Problem, t!("Windows {n} donanım hatası kaydetmiş (WHEA)", "Hardware errors logged by Windows (WHEA): {n}"))
            .fix(s!("Overclock/XMP'yi kapat, BIOS'u güncelle. Sürerse işlemci, RAM, ekran kartı ve güç kaynağı sırayla denenmeli.", "Turn off overclocking/XMP and update the BIOS. If it continues, test the CPU, RAM, graphics card and power supply one by one."))
            .lag(40),
        DiskBadBlock => f(Area::Disk, Level::Problem, t!("Diskte {n} bozuk blok hatası kaydedilmiş", "Bad block errors logged for the disk: {n}"))
            .fix(s!("Önce yedek al, sonra diski değiştir.", "Back up first, then replace the disk."))
            .lag(70),
        DiskTimeout => f(Area::Disk, many(10), t!("Disk {n} kez zamanında cevap vermemiş", "Times the disk did not respond in time: {n}"))
            .fix(s!("Disk kablosunu/yuvasını kontrol et, disk firmware'ini güncelle. Bu hata sırasında bilgisayar saniyelerce donar.", "Check the disk's cable/slot and update its firmware. The computer freezes for seconds while this happens."))
            .lag(if n >= 10 { 70 } else { 40 }),
        FileSystem => f(Area::Disk, Level::Warning, t!("Dosya sisteminde {n} hata kaydedilmiş", "File system errors logged: {n}"))
            .fix(s!("Yönetici komut satırında \"chkdsk C: /scan\" çalıştır.", "Run \"chkdsk C: /scan\" in an administrator command prompt.")),
        GpuReset => f(Area::Gpu, many(3), t!("Ekran kartı driver'ı {n} kez çökmüş", "Graphics card driver crashes: {n}"))
            .fix(s!("Driver'ı temiz kur. Overclock/undervolt varsa kaldır. Sürerse ısınma, güç kablosu ya da kart arızası olabilir.", "Do a clean install of the driver. Remove any overclock/undervolt. If it continues, it may be overheating, the power cable or a faulty card."))
            .lag(55),
        CpuFirmwareLimit => f(Area::Cpu, if n >= 20 { Level::Warning } else { Level::Info }, t!("BIOS {n} kez işlemciyi yavaşlatmış", "Times the BIOS slowed down the CPU: {n}"))
            .fix(s!("Isınma ya da laptop adaptörünün gücü yetersiz olabilir. Orijinal adaptörü kullan, fanı temizle.", "It may be overheating or a laptop charger that is too weak. Use the original charger and clean the fan."))
            .lag(if n >= 20 { 45 } else { 15 }),
        MemoryDiag => f(Area::Ram, Level::Problem, s!("Windows Bellek Tanılama RAM hatası bulmuş", "Windows Memory Diagnostic found RAM errors").into())
            .fix(s!("Modülleri tek tek deneyip bozuk olanı değiştir.", "Test the modules one by one and replace the bad one."))
            .lag(50),
        AppCrash => f(Area::System, if n >= 20 { Level::Warning } else { Level::Info }, t!("Programlar {n} kez çökmüş", "Program crashes: {n}"))
            .fix(s!("Hep aynı program çöküyorsa onu yeniden kur; farklı farklı programlarsa RAM'den şüphelen.", "If it is always the same program, reinstall it; if it is many different ones, suspect the RAM.")),
        AppHang => f(Area::System, Level::Info, t!("Programlar {n} kez \"yanıt vermiyor\" olmuş", "Times programs stopped responding: {n}")).lag(10),
    };
    r.ev(t!("Son {DAYS} gün, en son: {}", "Last {DAYS} days, most recent: {}", g.last)).evs(g.details.iter().take(6).cloned())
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
