//! İzleme ölçümlerinden "neden kasıyor" sorusunun cevabını çıkarır.
use crate::{s, t};
use super::{avg, max, num, pct};
use crate::model::*;

pub const STALL_MS: f64 = 250.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    CpuFull,
    CpuSlowed,
    RamFull,
    DiskFull,
    VramFull,
    GpuHot,
    DriverLatency,
    Network,
    GpuFull,
    SingleCore,
}

const CAUSES: [Cause; 10] = [
    Cause::DiskFull, Cause::RamFull, Cause::CpuSlowed, Cause::DriverLatency, Cause::CpuFull,
    Cause::GpuHot, Cause::VramFull, Cause::Network, Cause::GpuFull, Cause::SingleCore,
];

struct Ctx<'a> {
    s: &'a Snapshot,
    gateway_ok: bool,
}

/// O saniyede bu sebep var mı? Varsa kısa kanıtını döndürür.
fn evidence(c: Cause, x: &Sample, ctx: &Ctx) -> Option<String> {
    let who = |t: &Option<(String, f64)>, unit: &str| t.as_ref().map(|(n, v)| format!(" ({n} {}{unit})", num(*v, 0))).unwrap_or_default();
    match c {
        Cause::CpuFull => x.cpu.filter(|&v| v >= 90.0).map(|v| t!("işlemci %{}{}", "CPU {}%{}", num(v, 0), who(&x.top_cpu, "%"))),
        Cause::CpuSlowed => match (x.cpu, x.cpu_speed_pct) {
            (Some(l), Some(p)) if l >= 60.0 && p < 75.0 && !ctx.s.computer.virtual_machine => Some(t!("işlemcinin hızı yük altında temel hıza göre %{}", "CPU speed under load was {}% of base speed", num(p, 0))),
            _ => None,
        },
        Cause::RamFull => match (x.ram_used_pct, x.ram_free_mb) {
            (Some(p), Some(f)) if p >= 93.0 || f < 800.0 => {
                Some(t!("RAM %{} dolu, {} MB boş{}", "RAM {}% full, {} MB free{}", num(p, 0), num(f, 0), who(&x.top_ram, " MB")))
            }
            _ => None,
        },
        Cause::DiskFull => x
            .disks
            .iter()
            .filter(|d| d.busy >= 90.0 && d.latency_ms >= 20.0)
            .max_by(|a, b| a.latency_ms.total_cmp(&b.latency_ms))
            .map(|d| t!("disk {} %{} meşgul, bekleme {} ms{}", "disk {} {}% busy, wait {} ms{}", d.index, num(d.busy, 0), num(d.latency_ms, 0), who(&x.top_disk, " MB/s"))),
        Cause::VramFull => gpu_find(x, ctx, |g, info| {
            let used = g.vram_used_mb?;
            (!info.integrated && info.vram_mb > 0 && used >= info.vram_mb as f64 * 0.95)
                .then(|| t!("ekran kartı belleği dolu: {} / {} MB", "graphics card memory full: {} / {} MB", num(used, 0), info.vram_mb))
        }),
        Cause::GpuHot => gpu_find(x, ctx, |g, _| {
            // NVIDIA, laptoplarda serinken de "ısı" sebebi bildirebiliyor; sıcaklık doğrulamıyorsa sayılmaz
            if g.thermal_throttle == Some(true) && g.temp_c.is_none_or(|t| t >= 75.0) {
                Some(t!("ekran kartı ısındığı için yavaşladı{}", "the graphics card slowed down because of heat{}", g.temp_c.map(|t| format!(" ({}°C)", num(t, 0))).unwrap_or_default()))
            } else {
                g.temp_c.filter(|&t| t >= 87.0).map(|t| t!("ekran kartı {}°C", "graphics card {}°C", num(t, 0)))
            }
        }),
        Cause::GpuFull => gpu_find(x, ctx, |g, i| (g.load >= 95.0).then(|| format!("{} %{}", i.name, num(g.load, 0)))),
        Cause::DriverLatency => x.dpc.filter(|&v| v >= 8.0).map(|v| t!("işlemci zamanının %{} kadarı driver'larda geçti", "{}% of CPU time was spent in drivers", num(v, 0))),
        Cause::Network => match x.ping_ms {
            Some(None) if ctx.gateway_ok => Some(s!("modem cevap vermedi", "the router did not respond").into()),
            Some(Some(p)) if p >= 80.0 => Some(t!("modeme ping {} ms", "ping to the router {} ms", num(p, 0))),
            _ => None,
        },
        Cause::SingleCore => match (x.cpu, x.cpu_max_core) {
            (Some(a), Some(m)) if m >= 97.0 && a < 70.0 => Some(t!("bir çekirdek %{}, toplam %{}", "one core {}%, total {}%", num(m, 0), num(a, 0))),
            _ => None,
        },
    }
}

fn gpu_find(x: &Sample, ctx: &Ctx, f: impl Fn(&GpuSample, &Gpu) -> Option<String>) -> Option<String> {
    x.gpus.iter().find_map(|g| f(g, ctx.s.gpus.iter().find(|i| i.luid == g.luid)?))
}

fn text(c: Cause) -> (&'static str, &'static str, u8) {
    match c {
        Cause::CpuFull => (s!("İşlemci sınıra dayandı", "The CPU hit its limit"), s!("Kanıttaki program arka plandaysa kapat. Oyunun kendisiyse işlemci bu oyun için yetersiz kalıyor demektir; fizik, görüş mesafesi ve kalabalık ayarlarını düşür.", "If the program named in the evidence runs in the background, close it. If it is the game itself, the CPU is not fast enough for it; lower physics, view distance and crowd settings."), 60),
        Cause::CpuSlowed => (s!("İşlemci yük altında yavaşlatılıyor", "The CPU is being slowed down under load"), s!("Isınma ya da güç sınırı. Fanı temizle, laptopu şarja tak, güç planını kontrol et.", "Heat or a power limit. Clean the fan, plug in the laptop, check the power plan."), 65),
        Cause::RamFull => (s!("RAM doldu", "RAM filled up"), s!("Kanıttaki programı ve gereksiz sekmeleri kapat. Sık oluyorsa RAM ekle.", "Close the program named in the evidence and tabs you do not need. If it happens often, add RAM."), 70),
        Cause::DiskFull => (s!("Disk isteklere yetişemedi", "The disk could not keep up"), s!("Kanıttaki program ne yapıyor bak (güncelleme, tarama, yedekleme). Disk HDD ise SSD'ye geç; SSD ise sağlığını kontrol et.", "See what the program named in the evidence is doing (updating, scanning, backing up). If the disk is an HDD, move to an SSD; if it is an SSD, check its health."), 75),
        Cause::VramFull => (s!("Ekran kartının belleği doldu", "The graphics card ran out of memory"), s!("Oyunda doku (texture) kalitesini ve çözünürlüğü düşür.", "Lower texture quality and resolution in the game."), 55),
        Cause::GpuHot => (s!("Ekran kartı çok ısındı", "The graphics card got too hot"), s!("Kartın fanlarını temizle, kasa hava akışını düzelt.", "Clean the card's fans and improve the case airflow."), 60),
        Cause::DriverLatency => (s!("Driver'lar işlemciyi oyalıyor", "Drivers are holding up the CPU"), s!("Ağ, ses ve ekran kartı driver'larını güncelle. Sorunlu olanı bulmak için LatencyMon programı kullanılabilir.", "Update the network, sound and graphics drivers. The LatencyMon program can help find the culprit."), 65),
        Cause::Network => (s!("Yerel ağ bağlantısı takılıyor", "The local network connection is stalling"), s!("Sorun internet sağlayıcında değil, modemle bilgisayar arasında. Kablo kullan, Wi-Fi ise 5 GHz'e geç ya da modeme yaklaş.", "The problem is between the router and the computer, not at your internet provider. Use a cable; on Wi-Fi, switch to 5 GHz or move closer to the router."), 40),
        Cause::GpuFull => (s!("Ekran kartı tam kapasite çalıştı", "The graphics card ran at full capacity"), s!("Oyunda bu normaldir. FPS düşükse grafik ayarlarını düşür; oyun açık değilken oluyorsa hangi programın kullandığına bak.", "This is normal in games. If FPS is low, lower the graphics settings; if no game is open, see which program is using it."), 25),
        Cause::SingleCore => (s!("Tek çekirdek sınıra dayandı", "A single core hit its limit"), s!("Program işini çekirdeklere bölemiyor. Oyunda FPS'i belirleyen bu olabilir.", "The program cannot spread its work across cores. In a game this may be what limits FPS."), 15),
    }
}

pub fn check(s: &Snapshot, samples: &[Sample]) -> Vec<Finding> {
    let w: Vec<&Sample> = samples.iter().filter(|x| x.phase == Phase::Watch).collect();
    if samples.is_empty() {
        return vec![]; // Hızlı tarama: izleme istenmedi
    }
    if w.len() < 10 {
        return vec![Finding::new(Area::Watch, Level::Unknown, s!("İzleme çok kısa sürdü", "Monitoring was too short")).ev(t!("{} ölçüm alındı, en az 10 gerekir.", "{} measurements were taken, at least 10 are needed.", w.len()))];
    }
    let pings = w.iter().filter(|x| x.ping_ms.is_some()).count();
    let ctx = Ctx { s, gateway_ok: pings > 0 && w.iter().filter(|x| matches!(x.ping_ms, Some(Some(_)))).count() * 2 > pings };
    let trouble = |x: &Sample| x.user_mark || x.stall_ms.is_some_and(|m| m >= STALL_MS);
    let need = 3.max(w.len() / 50);
    let mut out = vec![];
    let mut blocked = false;

    for c in CAUSES {
        let hits: Vec<(usize, String)> = w.iter().enumerate().filter_map(|(i, x)| evidence(c, x, &ctx).map(|e| (i, e))).collect();
        let during = hits.iter().filter(|(i, _)| near_trouble(&w, *i)).count();
        if hits.len() < need && during == 0 {
            continue;
        }
        let (title, fix, base) = text(c);
        let share = hits.len() as f64 / w.len() as f64;
        let soft = matches!(c, Cause::GpuFull | Cause::SingleCore);
        let mut lag = base as f64 * (0.6 + 0.4 * (share * 4.0).min(1.0));
        if during > 0 && !soft {
            lag += 20.0;
        }
        let level = if soft {
            Level::Info
        } else if share >= 0.2 || during >= 2 {
            Level::Problem
        } else {
            Level::Warning
        };
        blocked |= !soft;
        let mut f = Finding::new(Area::Watch, level, title)
            .ev(t!("{} ölçümün {} tanesinde (%{})", "Out of {} measurements, seen in {} ({}%)", w.len(), hits.len(), num(share * 100.0, 0)))
            .fix(fix)
            .lag(lag.min(100.0) as u8);
        if during > 0 {
            f = f.ev(t!("{during} tanesi takılma anına denk geldi", "Of these, {during} coincided with a stutter"));
        }
        // Zaman içine yayılmış üç örnek
        let step = (hits.len() / 3).max(1);
        f = f.evs(hits.iter().step_by(step).take(3).map(|(i, e)| format!("{}{}: {e}", w[*i].clock, app(w[*i]))));
        out.push(f);
    }

    if let Some(f) = busy(&w) {
        blocked |= f.level != Level::Info;
        out.push(f);
    }

    let moments: Vec<(usize, &&Sample)> = w.iter().enumerate().filter(|(_, x)| trouble(x)).collect();
    if !moments.is_empty() {
        let worst = max(moments.iter().filter_map(|(_, x)| x.stall_ms)).unwrap_or(0.0);
        let marks = moments.iter().filter(|(_, x)| x.user_mark).count();
        let unexplained = moments.iter().filter(|(i, _)| why(&w, *i, &ctx).is_empty()).count();
        let mut f = Finding::new(Area::Watch, if moments.len() >= 3 || worst >= 1000.0 { Level::Problem } else { Level::Warning }, t!("{} takılma anı yakalandı", "Stutters caught: {}", moments.len()))
            .lag(if worst >= 1000.0 || moments.len() >= 3 { 55 } else { 30 });
        if marks > 0 {
            f = f.ev(t!("{marks} tanesini sen işaretledin", "Marked by you: {marks}"));
        }
        if worst >= STALL_MS {
            f = f.ev(t!("En uzunu {} ms: sistem bu süre boyunca hiçbir işe cevap vermedi", "The longest was {} ms: the system responded to nothing during that time", num(worst, 0)));
        }
        f = f.evs(moments.iter().take(8).map(|(i, x)| {
            let e = why(&w, *i, &ctx);
            let e = if e.is_empty() { s!("ölçülen değerler normaldi", "measured values were normal").to_string() } else { e.join(", ") };
            format!("{}{}: {e}", x.clock, app(x))
        }));
        if unexplained * 2 > moments.len() {
            f = f.fix(s!("Takılmaların çoğunda donanım boştaydı. Sorun oyunun ya da programın kendisi, sunucusu ya da bir driver olabilir.", "In most stutters the hardware was not busy. The cause may be the game or program itself, its server, or a driver."));
        }
        out.push(f);
    } else if !blocked {
        out.push(Finding::new(Area::Watch, Level::Good, s!("İzleme boyunca hiçbir şey tıkanmadı", "Nothing hit a limit during monitoring")).evs(averages(&w)));
    }
    if w.iter().all(|x| x.cpu.is_none()) {
        out.retain(|f| f.level != Level::Good);
        out.push(Finding::new(Area::Watch, Level::Unknown, s!("İşlemci kullanımı izlenemedi", "CPU usage could not be monitored")).ev(s!("Windows performans sayaçları bozuk olabilir. Onarmak için: lodctr /R", "Windows performance counters may be damaged. To repair them: lodctr /R")));
    }
    out
}

/// Programların izleme boyunca ortalama işlemci kullanımı, en çoktan aza
fn programs<'a>(w: &[&'a Sample]) -> Vec<(&'a str, f64)> {
    let mut by: Vec<(&str, f64)> = vec![];
    for (n, v) in w.iter().flat_map(|x| &x.cpu_by) {
        match by.iter_mut().find(|b| b.0 == n) {
            Some(b) => b.1 += v,
            None => by.push((n, *v)),
        }
    }
    by.iter_mut().for_each(|b| b.1 /= w.len() as f64);
    by.sort_by(|a, b| b.1.total_cmp(&a.1));
    by
}

/// İşlemci sınıra dayanmasa da izleme boyunca sürekli dolu muydu, kim yüzünden?
fn busy(w: &[&Sample]) -> Option<Finding> {
    let mean = avg(w.iter().filter_map(|x| x.cpu)).filter(|v| *v >= 40.0)?;
    let by = programs(w);
    let known: f64 = by.iter().map(|b| b.1).sum();
    let title = t!("İşlemci izleme boyunca doluydu: ortalama %{}", "The CPU was busy throughout monitoring: {}% on average", num(mean, 0));
    // Yükün çoğu önde açık olan programdansa (oyun gibi) bu beklenen bir durumdur
    let front = by.first().is_some_and(|b| b.1 >= mean / 2.0 && w.iter().filter(|x| x.foreground.as_deref() == Some(b.0)).count() * 2 > w.len());
    let mut f = Finding::new(Area::Watch, if front { Level::Info } else { Level::Warning }, title)
        .evs(by.iter().filter(|b| b.1 >= 1.0).take(4).map(|(n, v)| t!("{n}: ortalama %{}", "{n}: {}% on average", num(*v, 0))));
    if known < mean / 2.0 {
        f = f.ev(s!("Yükün çoğunun hangi programdan geldiği okunamadı.", "It could not be read which program causes most of the load."));
    }
    Some(if front {
        f.ev(s!("Yükün çoğu o sırada kullandığın programdan geliyor; oyunda bu normaldir.", "Most of the load comes from the program you were using; this is normal in games."))
    } else {
        f.fix(s!("Bu programları bilerek çalıştırmıyorsan kapat; oyuna ve diğer programlara daha az işlemci kalıyor.", "If you are not running these programs on purpose, close them; they leave less CPU for games and other programs.")).lag(45)
    })
}

/// i. saniye bir takılma anına denk geliyor mu?
/// Kullanıcı kasmayı hissettikten sonra tuşa basar; o yüzden işaretten önceki 4 saniye de sayılır.
fn near_trouble(w: &[&Sample], i: usize) -> bool {
    (i.saturating_sub(1)..(i + 5).min(w.len())).any(|t| (w[t].stall_ms.is_some_and(|m| m >= STALL_MS) && t <= i + 1) || (w[t].user_mark && t >= i))
}

fn why(w: &[&Sample], i: usize, ctx: &Ctx) -> Vec<String> {
    let back = if w[i].user_mark { 4 } else { 1 };
    CAUSES.iter().filter(|c| **c != Cause::SingleCore).filter_map(|c| w[i.saturating_sub(back)..(i + 2).min(w.len())].iter().find_map(|x| evidence(*c, x, ctx))).collect()
}

fn app(x: &Sample) -> String {
    x.foreground.as_ref().map(|f| format!(" [{f}]")).unwrap_or_default()
}

fn averages(w: &[&Sample]) -> Vec<String> {
    let mut v = vec![];
    let mut add = |name: &str, a: Option<f64>, m: Option<f64>| {
        if let (Some(a), Some(m)) = (a, m) {
            v.push(t!("{name}: ortalama %{}, en yüksek %{}", "{name}: average {}%, highest {}%", num(a, 0), num(m, 0)));
        }
    };
    let gpu = |x: &&Sample| max(x.gpus.iter().map(|g| g.load));
    let disk = |x: &&Sample| max(x.disks.iter().map(|d| d.busy));
    add(s!("İşlemci", "CPU"), avg(w.iter().filter_map(|x| x.cpu)), max(w.iter().filter_map(|x| x.cpu)));
    add("RAM", avg(w.iter().filter_map(|x| x.ram_used_pct)), max(w.iter().filter_map(|x| x.ram_used_pct)));
    add("Disk", avg(w.iter().filter_map(disk)), max(w.iter().filter_map(disk)));
    add(s!("Ekran kartı", "Graphics card"), avg(w.iter().filter_map(gpu)), max(w.iter().filter_map(gpu)));
    let top: Vec<String> = programs(w).iter().filter(|b| b.1 >= 1.0).take(4).map(|(n, p)| format!("{n} {}", pct(*p))).collect();
    if !top.is_empty() {
        v.push(t!("İşlemciyi en çok kullananlar: {}", "Using the CPU most: {}", top.join(", ")));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calm() -> Sample {
        Sample { cpu: Some(12.0), cpu_max_core: Some(30.0), ram_used_pct: Some(50.0), ram_free_mb: Some(8000.0), stall_ms: Some(3.0), ..Default::default() }
    }
    fn titles(s: &Snapshot, w: &[Sample]) -> Vec<(Level, String)> {
        check(s, w).into_iter().map(|f| (f.level, f.title)).collect()
    }

    #[test]
    fn sakin_bilgisayar_iyi() {
        let t = titles(&Snapshot::default(), &vec![calm(); 60]);
        assert_eq!(t, [(Level::Good, "İzleme boyunca hiçbir şey tıkanmadı".to_string())]);
    }

    #[test]
    fn disk_tikanmasi_takilmayla_eslesir() {
        let mut w = vec![calm(); 60];
        for x in &mut w[20..25] {
            x.disks = vec![DiskSample { index: 0, busy: 100.0, latency_ms: 180.0, mbps: 5.0 }];
            x.top_disk = Some(("OneDrive.exe".into(), 4.0));
            x.stall_ms = Some(600.0);
        }
        let f = check(&Snapshot::default(), &w);
        let d = f.iter().find(|f| f.title.contains("Disk")).unwrap();
        assert_eq!(d.level, Level::Problem);
        assert!(d.lag >= 60 && d.evidence.iter().any(|e| e.contains("OneDrive.exe")), "{d:?}");
        assert!(f.iter().any(|f| f.title == "5 takılma anı yakalandı"));
    }

    #[test]
    fn isaretten_onceki_saniyelere_bakilir() {
        let mut w = vec![calm(); 60];
        w[30].cpu = Some(100.0);
        w[33].user_mark = true;
        let f = check(&Snapshot::default(), &w);
        let m = f.iter().find(|f| f.title.contains("takılma")).unwrap();
        assert!(m.evidence.iter().any(|e| e.contains("işlemci %100")), "{m:?}");
        assert!(f.iter().any(|f| f.title.contains("İşlemci sınıra")), "{f:?}");
    }

    #[test]
    fn tek_anlik_sicrama_sebep_sayilmaz() {
        let mut w = vec![calm(); 60];
        w[30].cpu = Some(100.0);
        assert_eq!(titles(&Snapshot::default(), &w).len(), 1);
    }

    #[test]
    fn ping_engelleyen_firma_agi_suclanmaz() {
        let w: Vec<Sample> = (0..60).map(|_| Sample { ping_ms: Some(None), ..calm() }).collect();
        assert_eq!(titles(&Snapshot::default(), &w)[0].0, Level::Good);
    }

    #[test]
    fn oyunda_dolu_ekran_karti_sorun_degil() {
        let s = Snapshot { gpus: vec![Gpu { luid: 7, name: "RTX".into(), ..Default::default() }], ..Default::default() };
        let w: Vec<Sample> = (0..60).map(|_| Sample { gpus: vec![GpuSample { luid: 7, load: 99.0, ..Default::default() }], ..calm() }).collect();
        assert!(titles(&s, &w).iter().all(|t| matches!(t.0, Level::Info | Level::Good)));
    }

    #[test]
    fn test_sirasindaki_yuk_kasma_sayilmaz() {
        let mut w = vec![calm(); 60];
        w.extend((0..60).map(|_| Sample { phase: Phase::CpuTest, cpu: Some(100.0), stall_ms: Some(900.0), ..calm() }));
        assert_eq!(titles(&Snapshot::default(), &w)[0].0, Level::Good);
    }

    #[test]
    fn surekli_yuk_programin_adiyla_soylenir() {
        let x = |front: &str| Sample { cpu: Some(70.0), cpu_by: vec![("a.exe".into(), 55.0), ("b.exe".into(), 5.0)], foreground: Some(front.into()), ..calm() };
        let f = check(&Snapshot::default(), &vec![x("Discord.exe"); 60]);
        assert_eq!((f.len(), f[0].level), (1, Level::Warning));
        assert!(f[0].title.contains("%70") && f[0].evidence[0] == "a.exe: ortalama %55", "{f:?}");
        let f = check(&Snapshot::default(), &vec![x("a.exe"); 60]);
        assert_eq!((f[0].level, f[0].lag), (Level::Info, 0));
        let f = check(&Snapshot::default(), &vec![Sample { cpu_by: vec![], ..x("") }; 60]);
        assert!(f[0].evidence[0].contains("okunamadı"));
    }

    #[test]
    fn serin_kartin_isi_uyarisi_sayilmaz() {
        let s = Snapshot { gpus: vec![Gpu { luid: 7, ..Default::default() }], ..Default::default() };
        let w = |t| vec![Sample { gpus: vec![GpuSample { luid: 7, temp_c: t, thermal_throttle: Some(true), ..Default::default() }], ..calm() }; 60];
        assert_eq!(titles(&s, &w(Some(55.0)))[0].0, Level::Good);
        assert_eq!(titles(&s, &w(Some(84.0)))[0].1, "Ekran kartı çok ısındı");
        assert_eq!(titles(&s, &w(None))[0].1, "Ekran kartı çok ısındı");
    }

    #[test]
    fn sayaclar_bozuksa_iyi_denmez() {
        assert!(titles(&Snapshot::default(), &vec![Sample::default(); 60]).iter().all(|t| t.0 == Level::Unknown));
    }
}
