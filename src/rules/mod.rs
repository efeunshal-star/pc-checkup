//! Teşhis kuralları: ham veri girer, kanıtlı bulgular çıkar. Hepsi saf fonksiyon.
pub mod devices;
pub mod events;
pub mod hardware;
pub mod storage;
pub mod system;
pub mod watch;

use crate::lang::english;
use crate::model::*;

pub fn run(s: &Snapshot, samples: &[Sample]) -> Vec<Finding> {
    let mut f = devices::check(s);
    f.extend(hardware::cpu(s, samples));
    f.extend(hardware::ram(s));
    f.extend(hardware::gpu(s, samples));
    f.extend(storage::check(s, samples));
    f.extend(system::power(s));
    f.extend(system::check(s));
    f.extend(events::check(s));
    f.extend(watch::check(s, samples));
    for u in &s.unread {
        f.push(Finding::new(Area::System, Level::Unknown, u.clone()));
    }
    f.sort_by_key(|x| (x.level, std::cmp::Reverse(x.lag)));
    f
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Kasmanın güçlü bir sebebi var
    Lagging,
    /// Zaman zaman kasma yapabilecek şeyler var
    Possible,
    Healthy,
}

/// Kasma sorusunun cevabı: sebepler (en olası ilk sırada) ya da neden iyi olduğu.
pub fn verdict(findings: &[Finding]) -> (Verdict, Vec<&Finding>) {
    let mut lag: Vec<&Finding> = findings.iter().filter(|f| f.lag >= 20 && f.level != Level::Good).collect();
    lag.sort_by_key(|f| std::cmp::Reverse(f.lag));
    match lag.first() {
        Some(f) if f.lag >= 50 => (Verdict::Lagging, lag),
        Some(_) => (Verdict::Possible, lag),
        None => {
            let areas = [Area::Watch, Area::Cpu, Area::Ram, Area::Disk, Area::Gpu, Area::Drivers];
            let good = findings.iter().filter(|f| f.level == Level::Good && areas.contains(&f.area)).collect();
            (Verdict::Healthy, good)
        }
    }
}

/// Dile göre ondalık: "5,3" / "5.3"
pub fn num(v: f64, digits: usize) -> String {
    let n = format!("{v:.digits$}");
    if english() { n } else { n.replace('.', ",") }
}

/// Dile göre yüzde: "%42" / "42%"
pub fn pct(v: f64) -> String {
    crate::t!("%{}", "{}%", num(v, 0))
}

/// 27.12.2026 / 27 Dec 2026: İngilizcede gün-ay karışmasın diye ay adıyla
pub fn date_format() -> &'static str {
    crate::s!("%d.%m.%Y", "%d %b %Y")
}

pub fn date(d: chrono::NaiveDate) -> String {
    d.format(date_format()).to_string()
}

pub(crate) fn avg(it: impl Iterator<Item = f64>) -> Option<f64> {
    let (mut n, mut t) = (0u32, 0.0);
    for v in it {
        n += 1;
        t += v;
    }
    (n > 0).then(|| t / n as f64)
}

pub(crate) fn max(it: impl Iterator<Item = f64>) -> Option<f64> {
    it.reduce(f64::max)
}
