use super::{date, num};
use crate::model::*;

pub fn power(s: &Snapshot) -> Vec<Finding> {
    let mut out = vec![];
    if s.power.saver_plan {
        out.push(
            Finding::new(Area::Power, Level::Warning, "Güç tasarrufu planı açık")
                .ev(format!("Etkin plan: {}", s.power.plan))
                .fix("Denetim Masası > Güç Seçenekleri'nden \"Dengeli\"yi seç.")
                .lag(45),
        );
    }
    if s.power.on_battery {
        out.push(
            Finding::new(Area::Power, Level::Info, "Bilgisayar pilde çalışıyor")
                .ev("Laptoplar pildeyken işlemciyi ve ekran kartını yavaşlatır.")
                .fix("Şarja takıp check-up'ı tekrarla.")
                .lag(30),
        );
    }
    if let Some(b) = &s.battery {
        let cycles = b.cycles.filter(|&c| c > 0).map(|c| format!("{c} şarj döngüsü"));
        out.push(match (b.design_mwh, b.full_mwh) {
            (Some(d @ 1..), Some(f)) => {
                let pct = (f as f64 / d as f64 * 100.0).min(100.0);
                let ev = format!("Fabrika kapasitesi {} Wh, şu an en çok {} Wh", num(d as f64 / 1000.0, 1), num(f as f64 / 1000.0, 1));
                let t = format!("Pil kapasitesi %{}", num(pct, 0));
                if pct < 50.0 {
                    Finding::new(Area::Power, Level::Problem, t).fix("Pili değiştir. Şişme varsa hemen kullanmayı bırak.")
                } else if pct < 70.0 {
                    Finding::new(Area::Power, Level::Warning, t).fix("Pil yıpranmış, yakında değişmesi gerekebilir.")
                } else {
                    Finding::new(Area::Power, Level::Good, t)
                }
                .ev(ev)
                .evs(cycles)
            }
            _ => Finding::new(Area::Power, Level::Unknown, "Pil sağlığı okunamadı").evs(cycles),
        });
    }
    out
}

pub fn check(s: &Snapshot) -> Vec<Finding> {
    let c = &s.computer;
    let mut out = vec![];
    let mut id = Finding::new(Area::System, Level::Info, format!("{} {}", c.maker, c.model).trim().to_string())
        .ev(format!("{} (yapı {})", c.os, c.build))
        .ev(format!("Anakart: {}", c.board))
        .ev(format!("BIOS: {}{}", c.bios, c.bios_date.map(|d| format!(", {}", date(d))).unwrap_or_default()));
    if id.title.is_empty() {
        id.title = "Bilgisayar kimliği".into();
    }
    out.push(id);
    if c.virtual_machine {
        out.push(Finding::new(Area::System, Level::Info, "Bu bir sanal makine").ev("Donanım sonuçları gerçek bilgisayarı yansıtmaz."));
    }
    if c.uptime_hours > 24.0 * 7.0 {
        out.push(
            Finding::new(Area::System, Level::Warning, format!("{} gündür yeniden başlatılmamış", num(c.uptime_hours / 24.0, 0)))
                .ev("\"Kapat\" demek yetmeyebilir: Hızlı Başlatma açıkken Windows tam kapanmaz.")
                .fix("Başlat > Güç > Yeniden başlat.")
                .lag(25),
        );
    }
    if (10240..22000).contains(&c.build) && !c.os.contains("Server") && !c.os.contains("LTSC") {
        out.push(
            Finding::new(Area::System, Level::Warning, "Windows 10'un ücretsiz desteği bitti")
                .ev(format!("{}, yapı {}. Genel destek 14.10.2025'te sona erdi.", c.os, c.build))
                .fix("Donanım uygunsa Windows 11'e geç. Firma bilgisayarıysa uzatılmış destek (ESU) olup olmadığını kontrol et."),
        );
    }
    let third: Vec<_> = s.antivirus.iter().filter(|a| !a.to_lowercase().contains("defender")).cloned().collect();
    if third.len() > 1 {
        out.push(
            Finding::new(Area::System, Level::Warning, "Birden fazla antivirüs kurulu")
                .evs(third)
                .fix("Birini kaldır; aynı dosyayı ikisi birden tarayınca bilgisayar yavaşlar.")
                .lag(40),
        );
    }
    let n = s.startup.len();
    let list = s.startup.iter().take(20).map(|x| x.name.clone()).collect::<Vec<_>>().join(", ");
    out.push(match n {
        0..=7 => Finding::new(Area::System, Level::Good, format!("Açılışta {n} program başlıyor")).evs((n > 0).then_some(list)),
        8..=14 => Finding::new(Area::System, Level::Info, format!("Açılışta {n} program başlıyor")).ev(list).lag(10),
        _ => Finding::new(Area::System, Level::Warning, format!("Açılışta {n} program başlıyor"))
            .ev(list)
            .fix("Görev Yöneticisi > Başlangıç uygulamaları'ndan gereksizleri kapat.")
            .lag(25),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pil_sinirlari_ve_okunamayan_pil() {
        let lvl = |d, f| {
            let s = Snapshot { battery: Some(Battery { design_mwh: d, full_mwh: f, cycles: None }), ..Default::default() };
            power(&s)[0].level
        };
        assert_eq!(lvl(Some(50000), Some(20000)), Level::Problem);
        assert_eq!(lvl(Some(50000), Some(33000)), Level::Warning);
        assert_eq!(lvl(Some(50000), Some(48000)), Level::Good);
        assert_eq!(lvl(None, Some(48000)), Level::Unknown);
        assert_eq!(lvl(Some(0), Some(0)), Level::Unknown);
    }

    #[test]
    fn defender_ikinci_antivirus_sayilmaz() {
        let s = |v: &[&str]| Snapshot { antivirus: v.iter().map(|x| x.to_string()).collect(), ..Default::default() };
        let has = |s: Snapshot| check(&s).iter().any(|f| f.title.contains("antivirüs"));
        assert!(!has(s(&["Windows Defender", "ESET"])));
        assert!(has(s(&["McAfee", "ESET"])));
    }
}
