use super::date;
use crate::model::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Display,
    Audio,
    Network,
    Bluetooth,
    Chipset,
    Storage,
    Usb,
    Processor,
    Other,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Display => "Ekran kartı",
            Kind::Audio => "Ses kartı",
            Kind::Network => "Ağ kartı (Ethernet/Wi-Fi)",
            Kind::Bluetooth => "Bluetooth",
            Kind::Chipset => "Anakart yonga seti",
            Kind::Storage => "Disk denetleyicisi",
            Kind::Usb => "USB",
            Kind::Processor => "İşlemci",
            Kind::Other => "Tanınmayan aygıt",
        }
    }
}

/// Driver'ı olmayan aygıtın adı da sınıfı da boş gelir; donanım kimliğindeki PCI sınıf koduna bakılır.
pub fn classify(d: &Device) -> Kind {
    match d.class.to_ascii_uppercase().as_str() {
        "DISPLAY" => return Kind::Display,
        "MEDIA" => return Kind::Audio,
        "NET" => return Kind::Network,
        "BLUETOOTH" => return Kind::Bluetooth,
        "PROCESSOR" => return Kind::Processor,
        "HDC" | "SCSIADAPTER" => return Kind::Storage,
        "USB" => return Kind::Usb,
        _ => {}
    }
    let ids = || d.hw_ids.iter().map(|s| s.to_ascii_uppercase()).chain([d.id.to_ascii_uppercase()]);
    for id in ids() {
        if id.starts_with("HDAUDIO\\") {
            return Kind::Audio;
        }
        if id.starts_with("USB\\CLASS_E0") {
            return Kind::Bluetooth;
        }
        if id.starts_with("USB\\CLASS_01") {
            return Kind::Audio;
        }
        if let Some(cc) = id.split("CC_").nth(1).and_then(|c| c.get(..4)) {
            let k = match (&cc[..2], &cc[2..]) {
                ("03", _) => Kind::Display,
                ("04", "01" | "03") => Kind::Audio,
                ("02", _) => Kind::Network,
                ("01", _) => Kind::Storage,
                ("0C", "03") => Kind::Usb,
                ("0C", "05") | ("05" | "06" | "07" | "08" | "10" | "11", _) => Kind::Chipset,
                _ => Kind::Other,
            };
            if k != Kind::Other {
                return k;
            }
        }
    }
    if d.class.is_empty() && ids().any(|i| i.starts_with("ACPI\\")) { Kind::Chipset } else { Kind::Other }
}

pub fn vendor(d: &Device) -> Option<&'static str> {
    let id = d.hw_ids.first().unwrap_or(&d.id).to_ascii_uppercase();
    let ven = id.split("VEN_").nth(1)?.get(..4)?;
    Some(match ven {
        "10DE" => "NVIDIA",
        "1002" | "1022" => "AMD",
        "8086" | "INTC" => "Intel",
        "10EC" => "Realtek",
        "14E4" => "Broadcom",
        "168C" | "17CB" => "Qualcomm",
        "14C3" => "MediaTek",
        "1B21" => "ASMedia",
        "1106" => "VIA",
        "144D" => "Samsung",
        _ => return None,
    })
}

fn physical(d: &Device) -> bool {
    let id = d.id.to_ascii_uppercase();
    ["PCI\\", "USB\\", "HDAUDIO\\", "INTELAUDIO\\", "SOUNDWIRE\\", "SDIO\\", "SD\\", "ACPI\\"].iter().any(|p| id.starts_with(p))
}

fn is_basic_display(d: &Device) -> bool {
    let s = d.service.to_ascii_lowercase();
    s == "basicdisplay" || d.driver.as_ref().is_some_and(|x| x.inf.eq_ignore_ascii_case("basicdisplay.inf") || x.inf.eq_ignore_ascii_case("display.inf"))
}

/// Windows'un "32.0.15.6094" sürümünü NVIDIA'nın kullandığı "560.94" biçimine çevirir.
pub fn nvidia_version(v: &str) -> Option<String> {
    let p: Vec<&str> = v.split('.').collect();
    if p.len() != 4 {
        return None;
    }
    let digits = format!("{}{:0>4}", p[2], p[3]);
    let tail = digits.get(digits.len().checked_sub(5)?..)?;
    Some(format!("{}.{}", &tail[..3], &tail[3..]))
}

fn code_text(c: u32) -> &'static str {
    match c {
        1 => "aygıt doğru yapılandırılmamış",
        3 => "driver bozuk ya da bellek yetersiz",
        10 => "aygıt başlatılamıyor",
        12 => "aygıt için yeterli kaynak yok",
        14 => "bilgisayarın yeniden başlatılması gerekiyor",
        18 => "driver yeniden kurulmalı",
        19 => "kayıt defteri bilgisi bozuk",
        21 => "aygıt kaldırılıyor",
        22 => "aygıt elle devre dışı bırakılmış",
        24 => "aygıt yok ya da düzgün çalışmıyor",
        28 => "driver kurulu değil",
        29 => "aygıt BIOS'tan kapatılmış",
        31 | 32 => "Windows gerekli driver'ı yükleyemiyor",
        37 | 39 => "driver bozuk ya da eksik",
        38 => "driver'ın eski kopyası hâlâ bellekte",
        40 | 41 => "driver yüklendi ama aygıtı bulamadı",
        43 => "aygıt sorun bildirdiği için Windows onu durdurdu",
        48 => "driver Windows tarafından engellendi",
        52 => "driver'ın dijital imzası doğrulanamadı",
        _ => "aygıt düzgün çalışmıyor",
    }
}

fn how_to_install(kind: Kind, vendor: Option<&str>, laptop: bool) -> String {
    let maker = if laptop { "laptop üreticisinin destek sayfasından" } else { "anakart üreticisinin destek sayfasından" };
    match (kind, vendor) {
        (Kind::Display, Some(v @ ("NVIDIA" | "AMD" | "Intel"))) => {
            format!("{v}'nin resmi sitesinden ekran kartı modeline uygun driver'ı indirip kur, sonra yeniden başlat.")
        }
        (Kind::Network, _) => format!(
            "Bu bilgisayarda internet olmayabilir: ağ driver'ını başka bir cihazda {maker} indirip USB ile taşı."
        ),
        (Kind::Chipset, _) => format!("Yonga seti (chipset) driver paketini {maker} indirip kur."),
        _ => format!("Driver'ı {maker} indirip kur. Windows Update > İsteğe bağlı güncelleştirmeler de işe yarayabilir."),
    }
}

fn describe(d: &Device, kind: Kind) -> String {
    let who = vendor(d).map(|v| format!("{v} ")).unwrap_or_default();
    if d.name.trim().is_empty() { format!("{who}{}", kind.label().to_lowercase()) } else { d.name.clone() }
}

pub fn check(s: &Snapshot) -> Vec<Finding> {
    let mut out = vec![];
    if s.devices.is_empty() {
        return vec![Finding::new(Area::Drivers, Level::Unknown, "Aygıt listesi okunamadı")];
    }
    for d in &s.devices {
        let kind = classify(d);
        let id = d.hw_ids.first().unwrap_or(&d.id);
        if kind == Kind::Display && is_basic_display(d) && !s.computer.virtual_machine {
            out.push(
                Finding::new(Area::Drivers, Level::Problem, "Ekran kartı driver'ı yok")
                    .ev(format!("Windows geçici temel sürücüyle çalışıyor: {}", describe(d, kind)))
                    .ev(format!("Donanım kimliği: {id}"))
                    .fix(how_to_install(kind, vendor(d), s.computer.laptop))
                    .lag(95),
            );
            continue;
        }
        // 45: aygıt şu an takılı değil
        if matches!(d.error_code, 0 | 45) {
            continue;
        }
        let name = describe(d, kind);
        let f = match d.error_code {
            28 => Finding::new(Area::Drivers, Level::Problem, format!("{} driver'ı yok", kind.label()))
                .fix(how_to_install(kind, vendor(d), s.computer.laptop)),
            22 | 29 => Finding::new(
                Area::Drivers,
                if kind == Kind::Display { Level::Warning } else { Level::Info },
                format!("{} kapatılmış: {name}", kind.label()),
            )
            .fix("Bilerek kapatmadıysan Aygıt Yöneticisi'nden etkinleştir."),
            14 => Finding::new(Area::Drivers, Level::Warning, format!("{name}: yeniden başlatma bekliyor"))
                .fix("Bilgisayarı yeniden başlat."),
            43 => Finding::new(Area::Drivers, Level::Problem, format!("{} hata veriyor: {name}", kind.label())).fix(
                "Driver'ı kaldırıp yeniden kur. Hata sürerse aygıtı başka yuva/port ya da başka bilgisayarda dene; donanım arızası olabilir.",
            ),
            _ => Finding::new(Area::Drivers, Level::Problem, format!("{} driver'ı çalışmıyor: {name}", kind.label()))
                .fix(how_to_install(kind, vendor(d), s.computer.laptop)),
        };
        let lag = match (kind, d.error_code) {
            (_, 14 | 29) => 0,
            (Kind::Display, 22) => 40,
            (_, 22) => 0,
            (Kind::Display, _) => 90,
            (Kind::Chipset | Kind::Storage, _) => 25,
            _ => 0,
        };
        out.push(
            f.ev(format!("Aygıt: {name}"))
                .ev(format!("Aygıt Yöneticisi hata kodu {}: {}", d.error_code, code_text(d.error_code)))
                .ev(format!("Donanım kimliği: {id}"))
                .lag(lag),
        );
    }

    // Aygıt hiç görünmüyorsa hata kodu da olmaz.
    // Sanal ağ/ses aygıtları her Windows'ta vardır, onlar sayılmaz. Sanal makinede fiziksel kart olmaz.
    let has = |k: Kind| s.computer.virtual_machine || s.devices.iter().any(|d| classify(d) == k && physical(d));
    if !has(Kind::Audio) {
        out.push(
            Finding::new(Area::Drivers, Level::Warning, "Ses kartı hiç görünmüyor")
                .ev("Aygıt listesinde ses aygıtı yok (driver'sız olanlar dahil).")
                .fix("BIOS'ta dahili sesin (HD Audio) açık olduğunu kontrol et."),
        );
    }
    if !has(Kind::Network) {
        out.push(
            Finding::new(Area::Drivers, Level::Warning, "Ağ kartı hiç görünmüyor")
                .ev("Aygıt listesinde Ethernet ya da Wi-Fi kartı yok.")
                .fix("BIOS'ta ağ kartının açık olduğunu kontrol et; Wi-Fi kartı yerinden oynamış olabilir."),
        );
    }

    for d in &s.devices {
        let kind = classify(d);
        let Some(drv) = &d.driver else { continue };
        if d.error_code != 0 || !physical(d) || is_basic_display(d) {
            continue;
        }
        match kind {
            Kind::Display => out.push(display_driver(d, drv, s.today)),
            // Ses denetleyicisi (sınıfı System) ses kartının kendisi değildir, iki kez sayılmasın
            Kind::Audio | Kind::Network if !d.class.eq_ignore_ascii_case("system") => out.push(
                Finding::new(Area::Drivers, Level::Good, format!("{} driver'ı kurulu: {}", kind.label(), d.name))
                    .ev(driver_line(drv)),
            ),
            _ => {}
        }
    }
    let cpus: Vec<_> = s.devices.iter().filter(|d| classify(d) == Kind::Processor).collect();
    if !cpus.is_empty() && cpus.iter().all(|d| d.error_code == 0) {
        out.push(
            Finding::new(Area::Drivers, Level::Good, "İşlemci driver'ı kurulu")
                .ev("İşlemciler Windows'un kendi sürücüsünü kullanır; ayrıca kurulması gerekmez."),
        );
    }
    if !s.computer.virtual_machine {
        out.push(chipset(s));
    }
    let bad = s.devices.iter().filter(|d| !matches!(d.error_code, 0 | 22 | 29 | 45)).count();
    if bad == 0 {
        out.push(Finding::new(Area::Drivers, Level::Good, format!("{} aygıtın hiçbiri hata bildirmiyor", s.devices.len())));
    }
    out
}

fn chipset(s: &Snapshot) -> Finding {
    let v = s.devices.iter().find(|d| {
        d.class.eq_ignore_ascii_case("system")
            && d.id.to_ascii_uppercase().starts_with("PCI\\")
            && d.driver.as_ref().is_some_and(|x| {
                let p = x.provider.to_ascii_lowercase();
                p.contains("intel") || p.contains("advanced micro") || p.contains("amd")
            })
    });
    match v {
        Some(d) => Finding::new(Area::Drivers, Level::Good, "Yonga seti (chipset) driver'ı kurulu")
            .ev(format!("{}: {}", d.name, driver_line(d.driver.as_ref().unwrap()))),
        None => Finding::new(Area::Drivers, Level::Info, "Yonga seti Windows'un genel sürücüsüyle çalışıyor")
            .ev("Intel ya da AMD imzalı yonga seti driver'ı bulunamadı.")
            .fix("Çoğu zaman sorun çıkarmaz. Uyku, USB ya da güç sorunu varsa üreticinin chipset paketini kur."),
    }
}

fn driver_line(d: &Driver) -> String {
    let when = d.date.map(date).unwrap_or_else(|| "tarih yok".into());
    format!("Sürüm {}, {}, sağlayan: {}", d.version, when, d.provider)
}

fn display_driver(d: &Device, drv: &Driver, today: chrono::NaiveDate) -> Finding {
    let nvidia = vendor(d) == Some("NVIDIA");
    let ver = nvidia.then(|| nvidia_version(&drv.version)).flatten().unwrap_or(drv.version.clone());
    let months = drv.date.map(|x| (today - x).num_days() / 30);
    match months {
        Some(m) if m > 12 => Finding::new(Area::Drivers, Level::Warning, format!("Ekran kartı driver'ı {m} aylık: {}", d.name))
            .ev(format!("Kurulu sürüm {ver}. {}", driver_line(drv)))
            .ev("Program internete çıkmadığı için daha yenisi olup olmadığını kontrol edemez.")
            .fix("Üreticinin sitesinden yenisi var mı bak. Çok eski kartlara artık yeni sürüm çıkmayabilir.")
            .lag(20),
        _ => Finding::new(Area::Drivers, Level::Good, format!("Ekran kartı driver'ı kurulu: {} ({ver})", d.name)).ev(driver_line(drv)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn dev(name: &str, class: &str, hw: &str, code: u32) -> Device {
        Device { name: name.into(), class: class.into(), id: hw.into(), hw_ids: vec![hw.into()], error_code: code, ..Default::default() }
    }
    fn snap(devices: Vec<Device>) -> Snapshot {
        Snapshot { devices, today: NaiveDate::from_ymd_opt(2026, 12, 27).unwrap(), ..Default::default() }
    }
    fn titles(s: &Snapshot, l: Level) -> Vec<String> {
        check(s).into_iter().filter(|f| f.level == l).map(|f| f.title).collect()
    }

    #[test]
    fn isimsiz_aygitin_turu_pci_sinif_kodundan_bulunur() {
        for (hw, want) in [
            ("PCI\\VEN_10DE&DEV_2684&CC_0300", "Ekran kartı driver'ı yok"),
            ("PCI\\VEN_8086&DEV_7AD0&CC_0403", "Ses kartı driver'ı yok"),
            ("PCI\\VEN_8086&DEV_2725&CC_0280", "Ağ kartı (Ethernet/Wi-Fi) driver'ı yok"),
            ("PCI\\VEN_8086&DEV_7AA3&CC_0C0500", "Anakart yonga seti driver'ı yok"),
            ("HDAUDIO\\FUNC_01&VEN_10EC&DEV_0897", "Ses kartı driver'ı yok"),
            ("XYZ\\1234", "Tanınmayan aygıt driver'ı yok"),
        ] {
            assert_eq!(titles(&snap(vec![dev("", "", hw, 28)]), Level::Problem), [want], "{hw}");
        }
    }

    #[test]
    fn temel_ekran_surucusu_driver_yok_demektir() {
        let mut d = dev("Microsoft Temel Görüntü Bağdaştırıcısı", "Display", "PCI\\VEN_10DE&DEV_1", 0);
        d.service = "BasicDisplay".into();
        let f = check(&snap(vec![d]));
        let p = f.iter().find(|f| f.level == Level::Problem).unwrap();
        assert_eq!(p.title, "Ekran kartı driver'ı yok");
        assert!(p.fix.as_ref().unwrap().contains("NVIDIA"));
    }

    #[test]
    fn her_windowsta_olan_sanal_aygitlar_yaniltmaz() {
        let mut basic = dev("Microsoft Basic Display Driver", "System", "ROOT\\BASICDISPLAY\\0000", 0);
        basic.service = "BasicDisplay".into();
        let s = snap(vec![basic, dev("WAN Miniport (IP)", "Net", "SWD\\MSRRAS\\MS_NDISWANIP", 0)]);
        assert!(titles(&s, Level::Problem).is_empty());
        assert!(titles(&s, Level::Warning).iter().any(|t| t == "Ağ kartı hiç görünmüyor"));
    }

    #[test]
    fn ses_denetleyicisi_ses_karti_sayilmaz() {
        let drv = Some(Driver::default());
        let mut a = dev("High Definition Audio Denetleyicisi", "System", "PCI\\VEN_1022&CC_0403", 0);
        let mut b = dev("Realtek(R) Audio", "MEDIA", "HDAUDIO\\FUNC_01", 0);
        (a.driver, b.driver) = (drv.clone(), drv);
        let t = titles(&snap(vec![a, b]), Level::Good);
        assert_eq!(t.iter().filter(|t| t.starts_with("Ses kartı")).count(), 1, "{t:?}");
    }

    #[test]
    fn takili_olmayan_ve_kapali_aygit_sorun_degil() {
        let s = snap(vec![dev("Eski fare", "Mouse", "USB\\VID_1", 45), dev("Kamera", "Camera", "USB\\VID_2", 22)]);
        assert!(titles(&s, Level::Problem).is_empty());
    }

    #[test]
    fn nvidia_surum_cevirisi() {
        assert_eq!(nvidia_version("32.0.15.6094").as_deref(), Some("560.94"));
        assert_eq!(nvidia_version("31.0.15.0302").as_deref(), Some("503.02"));
        assert_eq!(nvidia_version("bozuk"), None);
    }

    #[test]
    fn eski_ekran_karti_driveri_uyari_verir() {
        let mut d = dev("GeForce RTX 3060", "Display", "PCI\\VEN_10DE&DEV_2503", 0);
        d.driver = Some(Driver { version: "31.0.15.3623".into(), date: NaiveDate::from_ymd_opt(2023, 6, 8), provider: "NVIDIA".into(), ..Default::default() });
        assert!(titles(&snap(vec![d]), Level::Warning).iter().any(|t| t.contains("aylık")));
    }

    #[test]
    fn aygit_listesi_bossa_saglam_denmez() {
        let f = check(&snap(vec![]));
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].level, Level::Unknown);
    }
}
