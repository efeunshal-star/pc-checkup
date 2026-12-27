//! İzleme ölçümlerinden "neden kasıyor" sorusunun cevabını çıkarır.
use super::{avg, max, num};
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
        Cause::CpuFull => x.cpu.filter(|&v| v >= 90.0).map(|v| format!("işlemci %{}{}", num(v, 0), who(&x.top_cpu, "%"))),
        Cause::CpuSlowed => match (x.cpu, x.cpu_speed_pct) {
            (Some(l), Some(p)) if l >= 60.0 && p < 75.0 && !ctx.s.computer.virtual_machine => Some(format!("işlemcinin hızı yük altında temel hıza göre %{}", num(p, 0))),
            _ => None,
        },
        Cause::RamFull => match (x.ram_used_pct, x.ram_free_mb) {
            (Some(p), Some(f)) if p >= 93.0 || f < 800.0 => {
                Some(format!("RAM %{} dolu, {} MB boş{}", num(p, 0), num(f, 0), who(&x.top_ram, " MB")))
            }
            _ => None,
        },
        Cause::DiskFull => x
            .disks
            .iter()
            .filter(|d| d.busy >= 90.0 && d.latency_ms >= 20.0)
            .max_by(|a, b| a.latency_ms.total_cmp(&b.latency_ms))
            .map(|d| format!("disk {} %{} meşgul, bekleme {} ms{}", d.index, num(d.busy, 0), num(d.latency_ms, 0), who(&x.top_disk, " MB/s"))),
        Cause::VramFull => gpu_find(x, ctx, |g, info| {
            let used = g.vram_used_mb?;
            (!info.integrated && info.vram_mb > 0 && used >= info.vram_mb as f64 * 0.95)
                .then(|| format!("ekran kartı belleği dolu: {} / {} MB", num(used, 0), info.vram_mb))
        }),
        Cause::GpuHot => gpu_find(x, ctx, |g, _| {
            if g.thermal_throttle == Some(true) {
                Some(format!("ekran kartı ısındığı için yavaşladı{}", g.temp_c.map(|t| format!(" ({}°C)", num(t, 0))).unwrap_or_default()))
            } else {
                g.temp_c.filter(|&t| t >= 87.0).map(|t| format!("ekran kartı {}°C", num(t, 0)))
            }
        }),
        Cause::GpuFull => gpu_find(x, ctx, |g, i| (g.load >= 95.0).then(|| format!("{} %{}", i.name, num(g.load, 0)))),
        Cause::DriverLatency => x.dpc.filter(|&v| v >= 8.0).map(|v| format!("işlemci zamanının %{} kadarı driver'larda geçti", num(v, 0))),
        Cause::Network => match x.ping_ms {
            Some(None) if ctx.gateway_ok => Some("modem cevap vermedi".into()),
            Some(Some(p)) if p >= 80.0 => Some(format!("modeme ping {} ms", num(p, 0))),
            _ => None,
        },
        Cause::SingleCore => match (x.cpu, x.cpu_max_core) {
            (Some(a), Some(m)) if m >= 97.0 && a < 70.0 => Some(format!("bir çekirdek %{}, toplam %{}", num(m, 0), num(a, 0))),
            _ => None,
        },
    }
}

fn gpu_find(x: &Sample, ctx: &Ctx, f: impl Fn(&GpuSample, &Gpu) -> Option<String>) -> Option<String> {
    x.gpus.iter().find_map(|g| f(g, ctx.s.gpus.iter().find(|i| i.luid == g.luid)?))
}

fn text(c: Cause) -> (&'static str, &'static str, u8) {
    match c {
        Cause::CpuFull => ("İşlemci sınıra dayandı", "Kanıttaki program arka plandaysa kapat. Oyunun kendisiyse işlemci bu oyun için yetersiz kalıyor demektir; fizik, görüş mesafesi ve kalabalık ayarlarını düşür.", 60),
        Cause::CpuSlowed => ("İşlemci yük altında yavaşlatılıyor", "Isınma ya da güç sınırı. Fanı temizle, laptopu şarja tak, güç planını kontrol et.", 65),
        Cause::RamFull => ("RAM doldu", "Kanıttaki programı ve gereksiz sekmeleri kapat. Sık oluyorsa RAM ekle.", 70),
        Cause::DiskFull => ("Disk isteklere yetişemedi", "Kanıttaki program ne yapıyor bak (güncelleme, tarama, yedekleme). Disk HDD ise SSD'ye geç; SSD ise sağlığını kontrol et.", 75),
        Cause::VramFull => ("Ekran kartının belleği doldu", "Oyunda doku (texture) kalitesini ve çözünürlüğü düşür.", 55),
        Cause::GpuHot => ("Ekran kartı çok ısındı", "Kartın fanlarını temizle, kasa hava akışını düzelt.", 60),
        Cause::DriverLatency => ("Driver'lar işlemciyi oyalıyor", "Ağ, ses ve ekran kartı driver'larını güncelle. Sorunlu olanı bulmak için LatencyMon programı kullanılabilir.", 65),
        Cause::Network => ("Yerel ağ bağlantısı takılıyor", "Sorun internet sağlayıcında değil, modemle bilgisayar arasında. Kablo kullan, Wi-Fi ise 5 GHz'e geç ya da modeme yaklaş.", 40),
        Cause::GpuFull => ("Ekran kartı tam kapasite çalıştı", "Oyunda bu normaldir. FPS düşükse grafik ayarlarını düşür; oyun açık değilken oluyorsa hangi programın kullandığına bak.", 25),
        Cause::SingleCore => ("Tek çekirdek sınıra dayandı", "Program işini çekirdeklere bölemiyor. Oyunda FPS'i belirleyen bu olabilir.", 15),
    }
}

pub fn check(s: &Snapshot, samples: &[Sample]) -> Vec<Finding> {
    let w: Vec<&Sample> = samples.iter().filter(|x| x.phase == Phase::Watch).collect();
    if samples.is_empty() {
        return vec![]; // Hızlı tarama: izleme istenmedi
    }
    if w.len() < 10 {
        return vec![Finding::new(Area::Watch, Level::Unknown, "İzleme çok kısa sürdü").ev(format!("{} ölçüm alındı, en az 10 gerekir.", w.len()))];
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
            .ev(format!("{} ölçümün {} tanesinde (%{})", w.len(), hits.len(), num(share * 100.0, 0)))
            .fix(fix)
            .lag(lag.min(100.0) as u8);
        if during > 0 {
            f = f.ev(format!("{during} tanesi takılma anına denk geldi"));
        }
        // Zaman içine yayılmış üç örnek
        let step = (hits.len() / 3).max(1);
        f = f.evs(hits.iter().step_by(step).take(3).map(|(i, e)| format!("{}{}: {e}", w[*i].clock, app(w[*i]))));
        out.push(f);
    }

    let moments: Vec<(usize, &&Sample)> = w.iter().enumerate().filter(|(_, x)| trouble(x)).collect();
    if !moments.is_empty() {
        let worst = max(moments.iter().filter_map(|(_, x)| x.stall_ms)).unwrap_or(0.0);
        let marks = moments.iter().filter(|(_, x)| x.user_mark).count();
        let unexplained = moments.iter().filter(|(i, _)| why(&w, *i, &ctx).is_empty()).count();
        let mut f = Finding::new(Area::Watch, if moments.len() >= 3 || worst >= 1000.0 { Level::Problem } else { Level::Warning }, format!("{} takılma anı yakalandı", moments.len()))
            .lag(if worst >= 1000.0 || moments.len() >= 3 { 55 } else { 30 });
        if marks > 0 {
            f = f.ev(format!("{marks} tanesini sen işaretledin"));
        }
        if worst >= STALL_MS {
            f = f.ev(format!("En uzunu {} ms: sistem bu süre boyunca hiçbir işe cevap vermedi", num(worst, 0)));
        }
        f = f.evs(moments.iter().take(8).map(|(i, x)| {
            let e = why(&w, *i, &ctx);
            let e = if e.is_empty() { "ölçülen değerler normaldi".to_string() } else { e.join(", ") };
            format!("{}{}: {e}", x.clock, app(x))
        }));
        if unexplained * 2 > moments.len() {
            f = f.fix("Takılmaların çoğunda donanım boştaydı. Sorun oyunun ya da programın kendisi, sunucusu ya da bir driver olabilir.");
        }
        out.push(f);
    } else if !blocked {
        out.push(Finding::new(Area::Watch, Level::Good, "İzleme boyunca hiçbir şey tıkanmadı").evs(averages(&w)));
    }
    if w.iter().all(|x| x.cpu.is_none()) {
        out.retain(|f| f.level != Level::Good);
        out.push(Finding::new(Area::Watch, Level::Unknown, "İşlemci kullanımı izlenemedi").ev("Windows performans sayaçları bozuk olabilir. Onarmak için: lodctr /R"));
    }
    out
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
            v.push(format!("{name}: ortalama %{}, en yüksek %{}", num(a, 0), num(m, 0)));
        }
    };
    let gpu = |x: &&Sample| max(x.gpus.iter().map(|g| g.load));
    let disk = |x: &&Sample| max(x.disks.iter().map(|d| d.busy));
    add("İşlemci", avg(w.iter().filter_map(|x| x.cpu)), max(w.iter().filter_map(|x| x.cpu)));
    add("RAM", avg(w.iter().filter_map(|x| x.ram_used_pct)), max(w.iter().filter_map(|x| x.ram_used_pct)));
    add("Disk", avg(w.iter().filter_map(disk)), max(w.iter().filter_map(disk)));
    add("Ekran kartı", avg(w.iter().filter_map(gpu)), max(w.iter().filter_map(gpu)));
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
    fn sayaclar_bozuksa_iyi_denmez() {
        assert!(titles(&Snapshot::default(), &vec![Sample::default(); 60]).iter().all(|t| t.0 == Level::Unknown));
    }
}
