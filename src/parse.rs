//! Windows'tan gelen metinleri yapıya çeviren saf fonksiyonlar.
use crate::{s, t};
use crate::model::*;
use crate::rules::events::bugcheck;
use chrono::{DateTime, Local, NaiveDate};
use std::collections::BTreeMap;

/// WMI tarihi: "20240813000000.000000+000"
pub fn cim_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.get(..8)?, "%Y%m%d").ok()
}

/// "0 C: D:" -> 0
pub fn disk_instance(s: &str) -> Option<u32> {
    s.split(' ').next()?.parse().ok()
}

/// "pid_12_luid_0x00000000_0x0000D2C5_phys_0_eng_0_engtype_3D" -> (luid, motor)
pub fn gpu_instance(s: &str) -> Option<(u64, &str)> {
    let mut p = s.split("luid_0x").nth(1)?.split('_');
    let hi = u64::from_str_radix(p.next()?, 16).ok()?;
    let lo = u64::from_str_radix(p.next()?.strip_prefix("0x")?, 16).ok()?;
    let engine = s.find("_phys_").map(|i| s[i..].split("_engtype").next().unwrap_or("")).unwrap_or("");
    Some((hi << 32 | lo, engine))
}

/// Dahili ekran kartı mı? Intel'de Arc harici sayılır; AMD'nin dahilileri "... Graphics" diye biter.
pub fn is_integrated(name: &str, vendor: u32, vram_mb: u64) -> bool {
    let n = name.trim().to_lowercase();
    match vendor {
        0x10DE => false,
        0x8086 => !(n.contains("arc") && vram_mb >= 3000),
        0x1002 | 0x1022 => n.ends_with("graphics") || n.ends_with("graphics)"),
        _ => vram_mb < 1024,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Event {
    pub time: String,
    pub provider: String,
    pub data: Vec<(String, String)>,
}

impl Event {
    fn get(&self, k: &str) -> Option<&str> {
        self.data.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
}

pub fn event(xml: &str) -> Option<Event> {
    let d = roxmltree::Document::parse(xml).ok()?;
    let find = |t: &str| d.descendants().find(|n| n.tag_name().name() == t);
    let time = find("TimeCreated")?.attribute("SystemTime")?;
    let time = DateTime::parse_from_rfc3339(time).ok()?.with_timezone(&Local).format(&format!("{} %H:%M", crate::rules::date_format())).to_string();
    Some(Event {
        time,
        provider: find("Provider")?.attribute("Name").unwrap_or("").to_string(),
        data: d
            .descendants()
            .filter(|n| n.tag_name().name() == "Data")
            .map(|n| (n.attribute("Name").unwrap_or("").to_string(), n.text().unwrap_or("").trim().to_string()))
            .collect(),
    })
}

/// Aynı türden olayları tek grupta toplar. Girdi en yeniden en eskiye sıralı.
pub fn group(kind: EventKind, mut ev: Vec<Event>) -> Option<EventGroup> {
    use EventKind::*;
    match kind {
        // Mavi ekranla bitenler ayrıca BlueScreen olarak sayılıyor
        UnexpectedShutdown => ev.retain(|e| matches!(e.get("BugcheckCode"), None | Some("0" | ""))),
        // Her çekirdek ayrı kayıt yazar; aynı dakikadakiler tek olaydır
        CpuFirmwareLimit => ev.dedup_by(|a, b| a.time == b.time),
        _ => {}
    }
    let last = ev.first()?.time.clone();
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    for e in &ev {
        let first = e.data.first().map(|(_, v)| v.as_str()).unwrap_or("");
        let d = match kind {
            BlueScreen => {
                let code = first.split_whitespace().next().and_then(|c| u32::from_str_radix(c.trim_start_matches("0x"), 16).ok());
                code.map(|c| t!("Kod 0x{c:X}: {}", "Code 0x{c:X}: {}", bugcheck(c))).unwrap_or_else(|| s!("Kod okunamadı", "Code could not be read").into())
            }
            UnexpectedShutdown => match e.get("PowerButtonTimestamp") {
                Some(t) if t != "0" && !t.is_empty() => s!("Güç tuşuna basılı tutularak kapatılmış", "Turned off by holding the power button").into(),
                _ => s!("Elektrik kesilmiş ya da sistem donmuş", "Power was lost or the system froze").into(),
            },
            AppCrash | AppHang | DiskBadBlock => first.to_string(),
            _ => e.provider.clone(),
        };
        if !d.is_empty() {
            *tally.entry(d).or_default() += 1;
        }
    }
    let mut t: Vec<_> = tally.into_iter().collect();
    t.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    Some(EventGroup { kind, count: ev.len(), last, details: t.into_iter().map(|(d, n)| t!("{d} ({n} kez)", "{d} ({n}x)")).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xml(data: &str) -> String {
        format!("<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='P'/><EventID>1</EventID><TimeCreated SystemTime='2026-12-20T10:15:30.1234567Z'/></System><EventData>{data}</EventData></Event>")
    }

    #[test]
    fn mavi_ekran_kodu_aciklanir() {
        let e = event(&xml("<Data Name='param1'>0x00000124 (0x0000000000000000, 0x1)</Data>")).unwrap();
        let g = group(EventKind::BlueScreen, vec![e.clone(), e]).unwrap();
        assert_eq!(g.count, 2);
        assert!(g.details[0].starts_with("Kod 0x124: donanım hatası") && g.details[0].ends_with("(2 kez)"), "{g:?}");
    }

    #[test]
    fn mavi_ekranli_kapanma_iki_kez_sayilmaz() {
        let e = |c: &str| event(&xml(&format!("<Data Name='BugcheckCode'>{c}</Data><Data Name='PowerButtonTimestamp'>0</Data>"))).unwrap();
        assert_eq!(group(EventKind::UnexpectedShutdown, vec![e("0"), e("159")]).unwrap().count, 1);
        assert!(group(EventKind::UnexpectedShutdown, vec![e("159")]).is_none());
    }

    #[test]
    fn bozuk_xml_programi_durdurmaz() {
        assert_eq!(event("<Event"), None);
        assert_eq!(event("<Event/>"), None);
    }

    #[test]
    fn sayac_adlari() {
        assert_eq!(gpu_instance("pid_12_luid_0x00000001_0x0000D2C5_phys_0_eng_3_engtype_3D"), Some(((1 << 32) + 0xD2C5, "_phys_0_eng_3")));
        assert_eq!(gpu_instance("luid_0x00000000_0x0000D2C5_phys_0"), Some((0xD2C5, "_phys_0")));
        assert_eq!(gpu_instance("çöp"), None);
        assert_eq!((disk_instance("0 C: D:"), disk_instance("_Total")), (Some(0), None));
        assert_eq!(cim_date("20240813000000.000000+000"), NaiveDate::from_ymd_opt(2024, 8, 13));
        assert_eq!(cim_date("ğ"), None);
    }

    #[test]
    fn dahili_harici_ayrimi() {
        for (n, v, mb, want) in [
            ("Intel(R) UHD Graphics 770", 0x8086, 128, true),
            ("Intel(R) Arc(TM) A750 Graphics", 0x8086, 8000, false),
            ("AMD Radeon(TM) Graphics", 0x1002, 512, true),
            ("AMD Radeon 780M Graphics", 0x1002, 4096, true),
            ("AMD Radeon RX 6700 XT", 0x1002, 12000, false),
            ("NVIDIA GeForce RTX 3060", 0x10DE, 12000, false),
        ] {
            assert_eq!(is_integrated(n, v, mb), want, "{n}");
        }
    }
}
