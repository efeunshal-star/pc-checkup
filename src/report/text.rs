use crate::t;
use super::*;
use crate::rules::verdict;

fn paint(l: Level, s: &str) -> String {
    let c = match l {
        Level::Problem => "91",
        Level::Warning => "93",
        Level::Good => "92",
        Level::Unknown => "90",
        Level::Info => "96",
    };
    format!("\x1b[{c}m{s}\x1b[0m")
}

pub fn render(f: &[Finding]) -> String {
    let mut o = t!("\n\x1b[1mGENEL DURUM: {}\x1b[0m\n", "\n\x1b[1mOVERALL: {}\x1b[0m\n", headline(f));
    for x in f.iter().filter(|x| matches!(x.level, Level::Problem | Level::Warning)) {
        o += &format!("\n{} {}\n", paint(x.level, &format!("[{}]", x.level.label())), x.title);
        for e in x.evidence.iter().take(3) {
            o += &format!("        {e}\n");
        }
        if let Some(c) = &x.fix {
            o += &t!("        Çözüm: {c}\n", "        Fix: {c}\n");
        }
    }
    o += "\n";
    for x in f.iter().filter(|x| matches!(x.level, Level::Good | Level::Unknown)) {
        o += &format!("{} {}\n", paint(x.level, &format!("[{}]", x.level.label())), x.title);
    }
    let (v, why) = verdict(f);
    o += &format!("\n\x1b[1m{}\x1b[0m\n", verdict_title(v));
    for (i, x) in why.iter().take(6).enumerate() {
        o += &format!("  {}. {}\n", i + 1, x.title);
    }
    o
}
