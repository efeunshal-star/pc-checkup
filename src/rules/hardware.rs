use crate::{s, t};
use super::{avg, max, num};
use crate::model::*;

pub fn cpu(s: &Snapshot, samples: &[Sample]) -> Vec<Finding> {
    let mut out = vec![];
    let c = &s.cpu;
    if c.name.is_empty() {
        out.push(Finding::new(Area::Cpu, Level::Unknown, s!("İşlemci bilgisi okunamadı", "CPU information could not be read")));
    } else {
        let ev = t!("{}: {} çekirdek, {} iş parçacığı, temel hız {} GHz", "{}: {} cores, {} threads, base speed {} GHz", c.name, c.cores, c.threads, num(c.base_mhz as f64 / 1000.0, 1));
        out.push(if (1..4).contains(&c.threads) {
            Finding::new(Area::Cpu, Level::Warning, s!("İşlemci günümüz programları için zayıf", "The CPU is weak for today's programs")).ev(ev).fix(s!("Yeni oyunlar en az 4-6 çekirdek ister.", "New games need at least 4-6 cores.")).lag(35)
        } else {
            Finding::new(Area::Cpu, Level::Info, t!("İşlemci: {}", "CPU: {}", c.name)).ev(ev)
        });
    }
    if let Some(t) = &s.cpu_test {
        out.push(cpu_test(s, t, samples));
    }
    out.push(
        Finding::new(Area::Cpu, Level::Unknown, s!("İşlemci sıcaklığı ölçülmedi", "CPU temperature was not measured"))
            .ev(s!("Windows bunu güvenilir biçimde vermiyor; okumak için oyunların anti-cheat'ine takılan özel bir sürücü gerekir.", "Windows does not report it reliably; reading it needs a special driver that game anti-cheats object to."))
            .ev(s!("Aşırı ısınma, yük testindeki yavaşlamadan dolaylı olarak anlaşılır.", "Overheating shows up indirectly, as a slowdown in the load test.")),
    );
    out
}

fn cpu_test(s: &Snapshot, t: &CpuTest, samples: &[Sample]) -> Finding {
    if t.wrong_results > 0 {
        return Finding::new(Area::Cpu, Level::Problem, s!("İşlemci yük altında yanlış hesap yapıyor", "The CPU makes calculation errors under load"))
            .ev(t!("{} saniyelik testte {} hesap yanlış çıktı. Sağlam bir bilgisayarda bu sayı sıfırdır.", "In a {} second test, {} calculations came out wrong. On a healthy computer this number is zero.", t.seconds, t.wrong_results))
            .fix(s!("Overclock, undervolt ve XMP/EXPO'yu kapatıp tekrar dene. Sürerse soğutma, RAM ve işlemciye bakılmalı.", "Turn off overclocking, undervolting and XMP/EXPO and try again. If it continues, check the cooling, RAM and CPU."))
            .lag(50);
    }
    // İlk saniye ısınma, son saniye yarım kalabilir
    let r = t.rate.get(1..t.rate.len().saturating_sub(1)).unwrap_or(&[]);
    if r.len() < 20 {
        return Finding::new(Area::Cpu, Level::Unknown, s!("İşlemci testi yarım kaldı", "The CPU test was cut short")).ev(t!("{} saniye ölçüldü.", "{} seconds were measured.", t.rate.len()));
    }
    let n = 8;
    let (first, last) = (avg(r[..n].iter().copied()).unwrap(), avg(r[r.len() - n..].iter().copied()).unwrap());
    let drop = if first > 0.0 { ((1.0 - last / first) * 100.0).max(0.0) } else { 0.0 };
    let speed: Vec<f64> = samples.iter().filter(|x| x.phase == Phase::CpuTest && x.cpu.unwrap_or(0.0) > 80.0).filter_map(|x| x.cpu_speed_pct).collect();
    let tail = avg(speed.iter().rev().take(15).copied());
    let mut ev = vec![
        t!("{} saniye tam yükte çalıştı, bütün hesaplar doğru çıktı", "Ran at full load for {} seconds, every calculation was correct", t.seconds),
        t!("Testin sonunda hız başa göre %{} düştü", "Speed dropped {}% from start to end of the test", num(drop, 0)),
    ];
    if let Some(p) = tail {
        ev.push(t!("Son saniyelerde temel hıza göre hızı %{}", "Speed in the last seconds: {}% of base speed", num(p, 0)));
    }
    if s.power.on_battery || s.power.saver_plan {
        ev.push(s!("Test pildeyken ya da güç tasarrufu açıkken yapıldı; sonucu düşürmüş olabilir.", "The test ran on battery or with power saving on, which may have lowered the result.").into());
    }
    let slow = tail.is_some_and(|p| p < 80.0) && !s.computer.virtual_machine;
    if slow || drop > 30.0 {
        Finding::new(Area::Cpu, if slow { Level::Problem } else { Level::Warning }, s!("İşlemci yük altında kendini yavaşlatıyor", "The CPU slows itself down under load"))
            .evs(ev)
            .fix(s!("En sık sebep ısınma: fanı ve petekleri temizle, termal macunu yenile. Laptopta güç sınırı da olabilir; şarja takıp tekrar dene.", "The usual cause is heat: clean the fan and heatsink, renew the thermal paste. On a laptop it can also be a power limit; plug it in and try again."))
            .lag(if slow { 65 } else { 45 })
    } else {
        Finding::new(Area::Cpu, Level::Good, s!("İşlemci yük testini geçti", "The CPU passed the load test")).evs(ev)
    }
}

pub fn ram(s: &Snapshot) -> Vec<Finding> {
    let mut out = vec![];
    let r = &s.ram;
    let installed: u64 = r.modules.iter().map(|m| m.size_mb).sum();
    let mb = if installed > 0 { installed } else { r.total_mb };
    if mb == 0 {
        return vec![Finding::new(Area::Ram, Level::Unknown, s!("RAM bilgisi okunamadı", "RAM information could not be read"))];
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
            Finding::new(Area::Ram, Level::Problem, title(s!("günümüz için yetersiz", "not enough these days"))).fix(s!("En az 16 GB'a çıkar.", "Upgrade to at least 16 GB.")).lag(60)
        } else if gb < 12.0 {
            Finding::new(Area::Ram, Level::Warning, title(s!("ofis için yeter, oyun için sınırda", "fine for office work, borderline for games"))).fix(s!("Oyun oynanıyorsa 16 GB'a çıkar.", "If you play games, upgrade to 16 GB.")).lag(30)
        } else {
            Finding::new(Area::Ram, Level::Good, title(s!("yeterli", "enough")))
        }
        .evs(ev),
    );
    if r.modules.len() == 1 && r.slots.unwrap_or(2) > 1 {
        out.push(
            Finding::new(Area::Ram, Level::Warning, s!("Tek RAM modülü takılı", "Only one RAM module is installed"))
                .ev(t!("{} yuvadan 1'i dolu. Tek modül tek kanal çalışır; bellek hızı yarıya iner.", "1 of {} slots is used. One module runs in single channel, which halves memory bandwidth.", r.slots.unwrap_or(2)))
                .fix(if s.gpus.iter().any(|g| !g.integrated) {
                    s!("Aynısından ikinci bir modül ekle. Oyunlarda en çok işlemcinin zorlandığı sahnelerde ve ani FPS düşüşlerinde fark eder; ofis işinde pek hissedilmez.", "Add a second identical module. In games it helps most in CPU-heavy scenes and with sudden FPS drops; in office work you will hardly notice.")
                } else {
                    s!("Aynısından ikinci bir modül ekle. Dahili ekran kartı da bu belleği kullandığı için fark büyük olur.", "Add a second identical module. The integrated graphics uses this memory too, so the difference is large.")
                })
                .lag(25),
        );
    }
    let slow = r.modules.iter().find(|m| m.running_mhz > 0 && m.rated_mhz > m.running_mhz + 100);
    let jedec = r.modules.iter().find(|m| matches!((m.ddr, m.running_mhz), (Some(4), 1..=2400) | (Some(5), 1..=4800)));
    if let Some(m) = slow {
        out.push(
            Finding::new(Area::Ram, Level::Warning, s!("RAM olması gerekenden yavaş çalışıyor", "RAM is running slower than it should"))
                .ev(t!("Modül {} MHz destekliyor, {} MHz'de çalışıyor.", "The module supports {} MHz but runs at {} MHz.", m.rated_mhz, m.running_mhz))
                .fix(s!("Masaüstünde BIOS'tan XMP/EXPO profilini aç. Laptopta genelde değiştirilemez, işlemcinin sınırı olabilir.", "On a desktop, enable the XMP/EXPO profile in the BIOS. On a laptop it usually cannot be changed and may be a CPU limit."))
                .lag(20),
        );
    } else if let (Some(m), false) = (jedec, s.computer.laptop) {
        out.push(
            Finding::new(Area::Ram, Level::Info, s!("XMP/EXPO kapalı olabilir", "XMP/EXPO may be off"))
                .ev(t!("RAM {} MHz'de, yani türünün standart hızında çalışıyor. Modül daha hızlıysa Windows bunu göstermez.", "RAM runs at {} MHz, the standard speed for its type. If the module is faster, Windows does not show it.", m.running_mhz))
                .fix(s!("Modülün etiketindeki hıza bak. Daha yüksekse BIOS'tan XMP/EXPO'yu aç.", "Check the speed on the module's label. If it is higher, enable XMP/EXPO in the BIOS."))
                .lag(10),
        );
    }
    if let Some(t) = &s.ram_test {
        out.push(if t.errors > 0 {
            Finding::new(Area::Ram, Level::Problem, s!("RAM arızalı", "RAM is faulty"))
                .ev(t!("{} MB denendi, {} yerde yazılan veri yanlış geri okundu.", "{} MB tested; in {} places the data read back was wrong.", t.tested_mb, t.errors))
                .fix(s!("XMP/EXPO'yu kapatıp tekrar dene. Sürerse modülleri tek tek takıp hangisinin bozuk olduğunu bul.", "Turn off XMP/EXPO and try again. If it continues, install the modules one at a time to find the bad one."))
                .lag(50)
        } else if t.tested_mb == 0 {
            Finding::new(Area::Ram, Level::Unknown, s!("RAM testi yapılamadı", "The RAM test could not run")).ev(s!("Test için yeterli boş bellek yoktu.", "There was not enough free memory for the test."))
        } else {
            Finding::new(Area::Ram, Level::Good, s!("RAM testinde hata çıkmadı", "The RAM test found no errors"))
                .ev(t!("{} MB denendi. Kullanımdaki bellek denenemez; kesin sonuç için \"Windows Bellek Tanılama\"yı çalıştır.", "{} MB tested. Memory in use cannot be tested; for a definite result run \"Windows Memory Diagnostic\".", t.tested_mb))
        });
    }
    out
}

pub fn gpu(s: &Snapshot, samples: &[Sample]) -> Vec<Finding> {
    let mut out = vec![];
    if s.gpus.is_empty() {
        out.push(Finding::new(Area::Gpu, Level::Unknown, s!("Ekran kartı bilgisi okunamadı", "Graphics card information could not be read")));
    }
    let discrete = s.gpus.iter().find(|g| !g.integrated);
    for g in &s.gpus {
        let kind = if g.integrated { s!("dahili", "integrated") } else { s!("harici", "dedicated") };
        let mut f = Finding::new(Area::Gpu, Level::Info, t!("Ekran kartı: {} ({kind})", "Graphics card: {} ({kind})", g.name)).ev(t!("Kendi belleği {} GB", "{} GB of its own memory", num(g.vram_mb as f64 / 1024.0, 1)));
        let temps = || samples.iter().flat_map(|x| &x.gpus).filter(|x| x.luid == g.luid);
        match max(temps().filter_map(|x| x.temp_c)) {
            Some(t) => f = f.ev(t!("Ölçülen en yüksek sıcaklık {}°C", "Highest temperature measured: {}°C", num(t, 0))),
            None if !g.integrated && !samples.is_empty() => f = f.ev(s!("Sıcaklığı okunamadı", "Its temperature could not be read")),
            None => {}
        }
        out.push(f);
        if let Some(p) = &g.pcie
            && p.width < p.max_width
            && !s.computer.laptop
        {
            out.push(
                Finding::new(Area::Gpu, Level::Warning, s!("Ekran kartı yuvasına tam oturmamış olabilir", "The graphics card may not be seated properly"))
                    .ev(t!("PCIe bağlantısı x{} çalışıyor, x{} olması gerekir.", "The PCIe link runs at x{}, it should be x{}.", p.width, p.max_width))
                    .fix(s!("Kartı söküp yuvaya tam oturt; anakartın en üst uzun yuvasında olduğundan emin ol.", "Take the card out and reseat it; make sure it is in the topmost long slot of the motherboard."))
                    .lag(25),
            );
        }
    }
    if discrete.is_none() && !s.gpus.is_empty() && !s.computer.virtual_machine {
        out.push(Finding::new(Area::Gpu, Level::Info, s!("Harici ekran kartı yok", "No dedicated graphics card")).ev(s!("Ofis işleri için yeterli; yeni oyunlar düşük ayarda bile zorlanabilir.", "Fine for office work; new games may struggle even on low settings.")).lag(10));
    }
    for d in &s.displays {
        let on_igpu = s.gpus.iter().any(|g| g.integrated && g.name == d.gpu);
        if let (true, Some(g), false) = (on_igpu, discrete, s.computer.laptop) {
            out.push(
                Finding::new(Area::Gpu, Level::Problem, s!("Monitör yanlış yere takılı", "The monitor is plugged into the wrong place"))
                    .ev(t!("Görüntü dahili ekran kartından ({}) çıkıyor, {} boşta duruyor.", "The picture comes from the integrated graphics ({}) while the {} sits idle.", d.gpu, g.name))
                    .fix(s!("Monitör kablosunu anakarttan çıkarıp ekran kartının üzerindeki çıkışa tak.", "Move the monitor cable from the motherboard to an output on the graphics card."))
                    .lag(80),
            );
        }
        let ev = t!("{}{}x{}, şu an {} Hz, desteklenen en yüksek {} Hz", "{}{}x{}, now at {} Hz, highest supported {} Hz", if d.name.is_empty() { String::new() } else { format!("{}: ", d.name) }, d.width, d.height, d.hz, d.max_hz);
        out.push(if d.max_hz >= d.hz + 15 {
            Finding::new(Area::Gpu, Level::Warning, t!("Monitör {} Hz yerine {} Hz çalışıyor", "The monitor could run at {} Hz but runs at {} Hz", d.max_hz, d.hz))
                .ev(ev)
                .fix(s!("Ayarlar > Sistem > Ekran > Gelişmiş ekran'dan yenileme hızını yükselt.", "Raise the refresh rate in Settings > System > Display > Advanced display."))
                .lag(35)
        } else {
            Finding::new(Area::Gpu, Level::Good, t!("Monitör en yüksek hızında: {} Hz", "The monitor runs at its highest speed: {} Hz", d.hz)).ev(ev)
        });
    }
    let hz = |f: fn(u32, u32) -> u32| s.displays.iter().map(|d| d.max_hz).reduce(f).unwrap_or(0);
    let (low, high) = (hz(u32::min), hz(u32::max));
    if high >= low + 30 {
        out.push(
            Finding::new(Area::Gpu, Level::Info, t!("Monitörlerden biri {high} Hz, diğeri {low} Hz", "One monitor is {high} Hz, the other {low} Hz"))
                .ev(t!("Oyun {low} Hz monitörde açılırsa ekran saniyede en çok {low} kare gösterir, FPS sayacı ne derse desin.", "If a game opens on the {low} Hz monitor, the screen shows at most {low} frames per second, whatever the FPS counter says."))
                .fix(t!("Oyunu {high} Hz olan monitörde aç.", "Run games on the {high} Hz monitor."))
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
