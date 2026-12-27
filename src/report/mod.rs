pub mod html;
pub mod text;

use crate::model::*;
use crate::rules::Verdict;

pub struct Meta {
    pub mode: &'static str,
    pub when: String,
    pub minutes: f64,
}

pub fn count(f: &[Finding], l: Level) -> usize {
    f.iter().filter(|x| x.level == l).count()
}

pub fn headline(f: &[Finding]) -> String {
    match (count(f, Level::Problem), count(f, Level::Warning)) {
        (0, 0) => "Sorun bulunamadı".into(),
        (0, w) => format!("{w} uyarı"),
        (p, 0) => format!("{p} sorun"),
        (p, w) => format!("{p} sorun, {w} uyarı"),
    }
}

pub fn verdict_title(v: Verdict) -> &'static str {
    match v {
        Verdict::Lagging => "Neden kasıyor?",
        Verdict::Possible => "Ağır bir sebep yok, ama bunlar kasma yapabilir",
        Verdict::Healthy => "Neden kasmıyor?",
    }
}
