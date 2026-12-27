use crate::{s, t};
use super::{date, num};
use crate::model::*;

pub fn power(s: &Snapshot) -> Vec<Finding> {
    let mut out = vec![];
    if s.power.saver_plan {
        out.push(
            Finding::new(Area::Power, Level::Warning, s!("Güç tasarrufu planı açık", "The power saver plan is on"))
                .ev(t!("Etkin plan: {}", "Active plan: {}", s.power.plan))
                .fix(s!("Denetim Masası > Güç Seçenekleri'nden \"Dengeli\"yi seç.", "Choose \"Balanced\" in Control Panel > Power Options."))
                .lag(45),
        );
    }
    if s.power.on_battery {
        out.push(
            Finding::new(Area::Power, Level::Info, s!("Bilgisayar pilde çalışıyor", "The computer is running on battery"))
                .ev(s!("Laptoplar pildeyken işlemciyi ve ekran kartını yavaşlatır.", "Laptops slow down the CPU and graphics card on battery."))
                .fix(s!("Şarja takıp check-up'ı tekrarla.", "Plug it in and repeat the check-up."))
                .lag(30),
        );
    }
    if let Some(b) = &s.battery {
        let cycles = b.cycles.filter(|&c| c > 0).map(|c| t!("{c} şarj döngüsü", "Charge cycles: {c}"));
        out.push(match (b.design_mwh, b.full_mwh) {
            (Some(d @ 1..), Some(f)) => {
                let pct = (f as f64 / d as f64 * 100.0).min(100.0);
                let ev = t!("Fabrika kapasitesi {} Wh, şu an en çok {} Wh", "Factory capacity {} Wh, now at most {} Wh", num(d as f64 / 1000.0, 1), num(f as f64 / 1000.0, 1));
                let t = t!("Pil kapasitesi %{}", "Battery capacity {}%", num(pct, 0));
                if pct < 50.0 {
                    Finding::new(Area::Power, Level::Problem, t).fix(s!("Pili değiştir. Şişme varsa hemen kullanmayı bırak.", "Replace the battery. If it is swollen, stop using it right away."))
                } else if pct < 70.0 {
                    Finding::new(Area::Power, Level::Warning, t).fix(s!("Pil yıpranmış, yakında değişmesi gerekebilir.", "The battery is worn and may need replacing soon."))
                } else {
                    Finding::new(Area::Power, Level::Good, t)
                }
                .ev(ev)
                .evs(cycles)
            }
            _ => Finding::new(Area::Power, Level::Unknown, s!("Pil sağlığı okunamadı", "Battery health could not be read")).evs(cycles),
        });
    }
    out
}

pub fn check(s: &Snapshot) -> Vec<Finding> {
    let c = &s.computer;
    let mut out = vec![];
    let mut id = Finding::new(Area::System, Level::Info, format!("{} {}", c.maker, c.model).trim().to_string())
        .ev(t!("{} (yapı {})", "{} (build {})", c.os, c.build))
        .ev(t!("Anakart: {}", "Motherboard: {}", c.board))
        .ev(format!("BIOS: {}{}", c.bios, c.bios_date.map(|d| format!(", {}", date(d))).unwrap_or_default()));
    if id.title.is_empty() {
        id.title = s!("Bilgisayar kimliği", "Computer details").into();
    }
    out.push(id);
    if c.virtual_machine {
        out.push(Finding::new(Area::System, Level::Info, s!("Bu bir sanal makine", "This is a virtual machine")).ev(s!("Donanım sonuçları gerçek bilgisayarı yansıtmaz.", "The hardware results do not reflect the real computer.")));
    }
    if c.uptime_hours > 24.0 * 7.0 {
        out.push(
            Finding::new(Area::System, Level::Warning, t!("{} gündür yeniden başlatılmamış", "Not restarted for {} days", num(c.uptime_hours / 24.0, 0)))
                .ev(s!("\"Kapat\" demek yetmeyebilir: Hızlı Başlatma açıkken Windows tam kapanmaz.", "\"Shut down\" may not be enough: with Fast Startup on, Windows does not shut down fully."))
                .fix(s!("Başlat > Güç > Yeniden başlat.", "Start > Power > Restart."))
                .lag(25),
        );
    }
    if (10240..22000).contains(&c.build) && !c.os.contains("Server") && !c.os.contains("LTSC") {
        out.push(
            Finding::new(Area::System, Level::Warning, s!("Windows 10'un ücretsiz desteği bitti", "Free support for Windows 10 has ended"))
                .ev(t!("{}, yapı {}. Genel destek 14.10.2025'te sona erdi.", "{}, build {}. General support ended on 14 Oct 2025.", c.os, c.build))
                .fix(s!("Donanım uygunsa Windows 11'e geç. Firma bilgisayarıysa uzatılmış destek (ESU) olup olmadığını kontrol et.", "If the hardware allows, move to Windows 11. For a company computer, check whether it has extended support (ESU).")),
        );
    }
    let third: Vec<_> = s.antivirus.iter().filter(|a| !a.to_lowercase().contains("defender")).cloned().collect();
    if third.len() > 1 {
        out.push(
            Finding::new(Area::System, Level::Warning, s!("Birden fazla antivirüs kurulu", "More than one antivirus is installed"))
                .evs(third)
                .fix(s!("Birini kaldır; aynı dosyayı ikisi birden tarayınca bilgisayar yavaşlar.", "Remove one; the computer slows down when both scan the same file."))
                .lag(40),
        );
    }
    let n = s.startup.len();
    let list = s.startup.iter().take(20).map(|x| x.name.clone()).collect::<Vec<_>>().join(", ");
    out.push(match n {
        0..=7 => Finding::new(Area::System, Level::Good, t!("Açılışta {n} program başlıyor", "Programs that start with Windows: {n}")).evs((n > 0).then_some(list)),
        8..=14 => Finding::new(Area::System, Level::Info, t!("Açılışta {n} program başlıyor", "Programs that start with Windows: {n}")).ev(list).lag(10),
        _ => Finding::new(Area::System, Level::Warning, t!("Açılışta {n} program başlıyor", "Programs that start with Windows: {n}"))
            .ev(list)
            .fix(s!("Görev Yöneticisi > Başlangıç uygulamaları'ndan gereksizleri kapat.", "Turn off the ones you do not need in Task Manager > Startup apps."))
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
