use super::{avg, max, num};
use crate::model::*;

pub fn cpu(s: &Snapshot, samples: &[Sample]) -> Vec<Finding> {
    let mut out = vec![];
    let c = &s.cpu;
    if c.name.is_empty() {
        out.push(Finding::new(Area::Cpu, Level::Unknown, "İşlemci bilgisi okunamadı"));
    } else {
        let ev = format!("{}: {} çekirdek, {} iş parçacığı, temel hız {} GHz", c.name, c.cores, c.threads, num(c.base_mhz as f64 / 1000.0, 1));
        out.push(if (1..4).contains(&c.threads) {
            Finding::new(Area::Cpu, Level::Warning, "İşlemci günümüz programları için zayıf").ev(ev).fix("Yeni oyunlar en az 4-6 çekirdek ister.").lag(35)
        } else {
            Finding::new(Area::Cpu, Level::Info, format!("İşlemci: {}", c.name)).ev(ev)
        });
    }
    if let Some(t) = &s.cpu_test {
        out.push(cpu_test(s, t, samples));
    }
    out.push(
        Finding::new(Area::Cpu, Level::Unknown, "İşlemci sıcaklığı ölçülmedi")
            .ev("Windows bunu güvenilir biçimde vermiyor; okumak için oyunların anti-cheat'ine takılan özel bir sürücü gerekir.")
            .ev("Aşırı ısınma, yük testindeki yavaşlamadan dolaylı olarak anlaşılır."),
    );
    out
}

fn cpu_test(s: &Snapshot, t: &CpuTest, samples: &[Sample]) -> Finding {
    if t.wrong_results > 0 {
        return Finding::new(Area::Cpu, Level::Problem, "İşlemci yük altında yanlış hesap yapıyor")
            .ev(format!("{} saniyelik testte {} hesap yanlış çıktı. Sağlam bir bilgisayarda bu sayı sıfırdır.", t.seconds, t.wrong_results))
            .fix("Overclock, undervolt ve XMP/EXPO'yu kapatıp tekrar dene. Sürerse soğutma, RAM ve işlemciye bakılmalı.")
            .lag(50);
    }
    // İlk saniye ısınma, son saniye yarım kalabilir
    let r = t.rate.get(1..t.rate.len().saturating_sub(1)).unwrap_or(&[]);
    if r.len() < 20 {
        return Finding::new(Area::Cpu, Level::Unknown, "İşlemci testi yarım kaldı").ev(format!("{} saniye ölçüldü.", t.rate.len()));
    }
    let n = 8;
    let (first, last) = (avg(r[..n].iter().copied()).unwrap(), avg(r[r.len() - n..].iter().copied()).unwrap());
    let drop = if first > 0.0 { ((1.0 - last / first) * 100.0).max(0.0) } else { 0.0 };
    let speed: Vec<f64> = samples.iter().filter(|x| x.phase == Phase::CpuTest && x.cpu.unwrap_or(0.0) > 80.0).filter_map(|x| x.cpu_speed_pct).collect();
    let tail = avg(speed.iter().rev().take(15).copied());
    let mut ev = vec![
        format!("{} saniye tam yükte çalıştı, bütün hesaplar doğru çıktı", t.seconds),
        format!("Testin sonunda hız başa göre %{} düştü", num(drop, 0)),
    ];
    if let Some(p) = tail {
        ev.push(format!("Son saniyelerde temel hıza göre hızı %{}", num(p, 0)));
    }
    if s.power.on_battery || s.power.saver_plan {
        ev.push("Test pildeyken ya da güç tasarrufu açıkken yapıldı; sonucu düşürmüş olabilir.".into());
    }
    let slow = tail.is_some_and(|p| p < 80.0) && !s.computer.virtual_machine;
    if slow || drop > 30.0 {
        Finding::new(Area::Cpu, if slow { Level::Problem } else { Level::Warning }, "İşlemci yük altında kendini yavaşlatıyor")
            .evs(ev)
            .fix("En sık sebep ısınma: fanı ve petekleri temizle, termal macunu yenile. Laptopta güç sınırı da olabilir; şarja takıp tekrar dene.")
            .lag(if slow { 65 } else { 45 })
    } else {
        Finding::new(Area::Cpu, Level::Good, "İşlemci yük testini geçti").evs(ev)
    }
}

pub fn ram(s: &Snapshot) -> Vec<Finding> {
    let mut out = vec![];
    let r = &s.ram;
    let installed: u64 = r.modules.iter().map(|m| m.size_mb).sum();
    let mb = if installed > 0 { installed } else { r.total_mb };
    if mb == 0 {
        return vec![Finding::new(Area::Ram, Level::Unknown, "RAM bilgisi okunamadı")];
    }
    let gb = mb as f64 / 1024.0;
    let ev: Vec<String> = r
        .modules
        .iter()
        .map(|m| {
            let ddr = m.ddr.map(|d| format!(" DDR{d}")).unwrap_or_default();
            format!("{}: {} GB{ddr}, {} MHz, {} {}", m.slot, num(m.size_mb as f64 / 1024.0, 0), if m.running_mhz > 0 { m.running_mhz } else { m.rated_mhz }, m.maker, m.part)
        })
        .collect();
    let title = |t: &str| format!("RAM {} GB: {t}", num(gb, 0));
    out.push(
        if gb < 7.5 {
            Finding::new(Area::Ram, Level::Problem, title("günümüz için yetersiz")).fix("En az 16 GB'a çıkar.").lag(60)
        } else if gb < 12.0 {
            Finding::new(Area::Ram, Level::Warning, title("ofis için yeter, oyun için sınırda")).fix("Oyun oynanıyorsa 16 GB'a çıkar.").lag(30)
        } else {
            Finding::new(Area::Ram, Level::Good, title("yeterli"))
        }
        .evs(ev),
    );
    if r.modules.len() == 1 && r.slots.unwrap_or(2) > 1 {
        out.push(
            Finding::new(Area::Ram, Level::Warning, "Tek RAM modülü takılı")
                .ev(format!("{} yuvadan 1'i dolu. Tek modül tek kanal çalışır; bellek hızı yarıya iner.", r.slots.unwrap_or(2)))
                .fix(if s.gpus.iter().any(|g| !g.integrated) {
                    "Aynısından ikinci bir modül ekle. Oyunlarda en çok işlemcinin zorlandığı sahnelerde ve ani FPS düşüşlerinde fark eder; ofis işinde pek hissedilmez."
                } else {
                    "Aynısından ikinci bir modül ekle. Dahili ekran kartı da bu belleği kullandığı için fark büyük olur."
                })
                .lag(25),
        );
    }
    let slow = r.modules.iter().find(|m| m.running_mhz > 0 && m.rated_mhz > m.running_mhz + 100);
    let jedec = r.modules.iter().find(|m| matches!((m.ddr, m.running_mhz), (Some(4), 1..=2400) | (Some(5), 1..=4800)));
    if let Some(m) = slow {
        out.push(
            Finding::new(Area::Ram, Level::Warning, "RAM olması gerekenden yavaş çalışıyor")
                .ev(format!("Modül {} MHz destekliyor, {} MHz'de çalışıyor.", m.rated_mhz, m.running_mhz))
                .fix("Masaüstünde BIOS'tan XMP/EXPO profilini aç. Laptopta genelde değiştirilemez, işlemcinin sınırı olabilir.")
                .lag(20),
        );
    } else if let (Some(m), false) = (jedec, s.computer.laptop) {
        out.push(
            Finding::new(Area::Ram, Level::Info, "XMP/EXPO kapalı olabilir")
                .ev(format!("RAM {} MHz'de, yani türünün standart hızında çalışıyor. Modül daha hızlıysa Windows bunu göstermez.", m.running_mhz))
                .fix("Modülün etiketindeki hıza bak. Daha yüksekse BIOS'tan XMP/EXPO'yu aç.")
                .lag(10),
        );
    }
    if let Some(t) = &s.ram_test {
        out.push(if t.errors > 0 {
            Finding::new(Area::Ram, Level::Problem, "RAM arızalı")
                .ev(format!("{} MB denendi, {} yerde yazılan veri yanlış geri okundu.", t.tested_mb, t.errors))
                .fix("XMP/EXPO'yu kapatıp tekrar dene. Sürerse modülleri tek tek takıp hangisinin bozuk olduğunu bul.")
                .lag(50)
        } else if t.tested_mb == 0 {
            Finding::new(Area::Ram, Level::Unknown, "RAM testi yapılamadı").ev("Test için yeterli boş bellek yoktu.")
        } else {
            Finding::new(Area::Ram, Level::Good, "RAM testinde hata çıkmadı")
                .ev(format!("{} MB denendi. Kullanımdaki bellek denenemez; kesin sonuç için \"Windows Bellek Tanılama\"yı çalıştır.", t.tested_mb))
        });
    }
    out
}

pub fn gpu(s: &Snapshot, samples: &[Sample]) -> Vec<Finding> {
    let mut out = vec![];
    if s.gpus.is_empty() {
        out.push(Finding::new(Area::Gpu, Level::Unknown, "Ekran kartı bilgisi okunamadı"));
    }
    let discrete = s.gpus.iter().find(|g| !g.integrated);
    for g in &s.gpus {
        let kind = if g.integrated { "dahili" } else { "harici" };
        let mut f = Finding::new(Area::Gpu, Level::Info, format!("Ekran kartı: {} ({kind})", g.name)).ev(format!("Kendi belleği {} GB", num(g.vram_mb as f64 / 1024.0, 1)));
        let temps = || samples.iter().flat_map(|x| &x.gpus).filter(|x| x.luid == g.luid);
        match max(temps().filter_map(|x| x.temp_c)) {
            Some(t) => f = f.ev(format!("Ölçülen en yüksek sıcaklık {}°C", num(t, 0))),
            None if !g.integrated && !samples.is_empty() => f = f.ev("Sıcaklığı okunamadı"),
            None => {}
        }
        out.push(f);
        if let Some(p) = &g.pcie
            && p.width < p.max_width
            && !s.computer.laptop
        {
            out.push(
                Finding::new(Area::Gpu, Level::Warning, "Ekran kartı yuvasına tam oturmamış olabilir")
                    .ev(format!("PCIe bağlantısı x{} çalışıyor, x{} olması gerekir.", p.width, p.max_width))
                    .fix("Kartı söküp yuvaya tam oturt; anakartın en üst uzun yuvasında olduğundan emin ol.")
                    .lag(25),
            );
        }
    }
    if discrete.is_none() && !s.gpus.is_empty() && !s.computer.virtual_machine {
        out.push(Finding::new(Area::Gpu, Level::Info, "Harici ekran kartı yok").ev("Ofis işleri için yeterli; yeni oyunlar düşük ayarda bile zorlanabilir.").lag(10));
    }
    for d in &s.displays {
        let on_igpu = s.gpus.iter().any(|g| g.integrated && g.name == d.gpu);
        if let (true, Some(g), false) = (on_igpu, discrete, s.computer.laptop) {
            out.push(
                Finding::new(Area::Gpu, Level::Problem, "Monitör yanlış yere takılı")
                    .ev(format!("Görüntü dahili ekran kartından ({}) çıkıyor, {} boşta duruyor.", d.gpu, g.name))
                    .fix("Monitör kablosunu anakarttan çıkarıp ekran kartının üzerindeki çıkışa tak.")
                    .lag(80),
            );
        }
        let ev = format!("{}{}x{}, şu an {} Hz, desteklenen en yüksek {} Hz", if d.name.is_empty() { String::new() } else { format!("{}: ", d.name) }, d.width, d.height, d.hz, d.max_hz);
        out.push(if d.max_hz >= d.hz + 15 {
            Finding::new(Area::Gpu, Level::Warning, format!("Monitör {} Hz yerine {} Hz çalışıyor", d.max_hz, d.hz))
                .ev(ev)
                .fix("Ayarlar > Sistem > Ekran > Gelişmiş ekran'dan yenileme hızını yükselt.")
                .lag(35)
        } else {
            Finding::new(Area::Gpu, Level::Good, format!("Monitör en yüksek hızında: {} Hz", d.hz)).ev(ev)
        });
    }
    let hz = |f: fn(u32, u32) -> u32| s.displays.iter().map(|d| d.max_hz).reduce(f).unwrap_or(0);
    let (low, high) = (hz(u32::min), hz(u32::max));
    if high >= low + 30 {
        out.push(
            Finding::new(Area::Gpu, Level::Info, format!("Monitörlerden biri {high} Hz, diğeri {low} Hz"))
                .ev(format!("Oyun {low} Hz monitörde açılırsa ekran saniyede en çok {low} kare gösterir, FPS sayacı ne derse desin."))
                .fix(format!("Oyunu {high} Hz olan monitörde aç."))
                .lag(15),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test(rate: Vec<f64>) -> CpuTest {
        CpuTest { seconds: rate.len() as u32, rate, wrong_results: 0 }
    }

    #[test]
    fn isinip_yavaslayan_islemci() {
        let s = Snapshot::default();
        let falling = (0..60).map(|i| if i < 20 { 100.0 } else { 60.0 }).collect();
        assert_eq!(cpu_test(&s, &test(falling), &[]).level, Level::Warning);
        assert_eq!(cpu_test(&s, &test(vec![100.0; 60]), &[]).level, Level::Good);
        assert_eq!(cpu_test(&s, &test(vec![100.0; 5]), &[]).level, Level::Unknown);
    }

    #[test]
    fn temel_hizin_altina_dusen_islemci() {
        let sm: Vec<Sample> = (0..30).map(|_| Sample { phase: Phase::CpuTest, cpu: Some(99.0), cpu_speed_pct: Some(55.0), ..Default::default() }).collect();
        assert_eq!(cpu_test(&Snapshot::default(), &test(vec![100.0; 60]), &sm).level, Level::Problem);
    }

    #[test]
    fn yanlis_hesap_her_seyden_onemli() {
        let mut t = test(vec![1.0; 3]);
        t.wrong_results = 1;
        assert_eq!(cpu_test(&Snapshot::default(), &t, &[]).level, Level::Problem);
    }

    fn rams(n: usize, gb: u64, rated: u32, run: u32) -> Snapshot {
        let m = RamModule { size_mb: gb * 1024, rated_mhz: rated, running_mhz: run, ddr: Some(4), ..Default::default() };
        Snapshot { ram: Ram { total_mb: 0, modules: vec![m; n], slots: Some(4) }, ..Default::default() }
    }

    #[test]
    fn ram_kurallari() {
        let t = |s: Snapshot| ram(&s).into_iter().map(|f| f.title).collect::<Vec<_>>().join("|");
        assert!(t(rams(1, 8, 3200, 3200)).contains("Tek RAM"));
        assert!(t(rams(2, 8, 3200, 2133)).contains("yavaş çalışıyor"));
        assert!(t(rams(2, 8, 2133, 2133)).contains("XMP"));
        assert_eq!(t(rams(2, 8, 3200, 3200)), "RAM 16 GB: yeterli");
    }

    #[test]
    fn monitor_hizi_ve_yanlis_kablo() {
        let g = |n: &str, i| Gpu { name: n.into(), integrated: i, ..Default::default() };
        let mut s = Snapshot {
            gpus: vec![g("Intel UHD", true), g("RTX 4070", false)],
            displays: vec![Display { gpu: "Intel UHD".into(), hz: 60, max_hz: 144, ..Default::default() }],
            ..Default::default()
        };
        let has = |s: &Snapshot, t: &str| gpu(s, &[]).iter().any(|f| f.title.contains(t));
        assert!(has(&s, "yanlış yere") && has(&s, "144 Hz yerine 60"));
        assert!(!has(&s, "Monitörlerden biri"));
        s.displays.push(Display { hz: 60, max_hz: 60, ..Default::default() });
        assert!(has(&s, "Monitörlerden biri 144 Hz, diğeri 60 Hz"));
        s.computer.laptop = true; // Laptoplarda ekran dahili karta bağlıdır, normaldir
        assert!(!has(&s, "yanlış yere"));
    }
}
