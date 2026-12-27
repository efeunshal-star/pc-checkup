use crate::{s, t};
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
            Kind::Display => s!("Ekran kartı", "Graphics card"),
            Kind::Audio => s!("Ses kartı", "Sound card"),
            Kind::Network => s!("Ağ kartı (Ethernet/Wi-Fi)", "Network card (Ethernet/Wi-Fi)"),
            Kind::Bluetooth => "Bluetooth",
            Kind::Chipset => s!("Anakart yonga seti", "Motherboard chipset"),
            Kind::Storage => s!("Disk denetleyicisi", "Disk controller"),
            Kind::Usb => "USB",
            Kind::Processor => s!("İşlemci", "CPU"),
            Kind::Other => s!("Tanınmayan aygıt", "Unrecognized device"),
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
        1 => s!("aygıt doğru yapılandırılmamış", "the device is not configured correctly"),
        3 => s!("driver bozuk ya da bellek yetersiz", "the driver is corrupted or memory is low"),
        10 => s!("aygıt başlatılamıyor", "the device cannot start"),
        12 => s!("aygıt için yeterli kaynak yok", "not enough resources for the device"),
        14 => s!("bilgisayarın yeniden başlatılması gerekiyor", "the computer needs a restart"),
        18 => s!("driver yeniden kurulmalı", "the driver must be reinstalled"),
        19 => s!("kayıt defteri bilgisi bozuk", "its registry information is damaged"),
        21 => s!("aygıt kaldırılıyor", "the device is being removed"),
        22 => s!("aygıt elle devre dışı bırakılmış", "the device was disabled by hand"),
        24 => s!("aygıt yok ya da düzgün çalışmıyor", "the device is absent or not working properly"),
        28 => s!("driver kurulu değil", "no driver is installed"),
        29 => s!("aygıt BIOS'tan kapatılmış", "the device is turned off in the BIOS"),
        31 | 32 => s!("Windows gerekli driver'ı yükleyemiyor", "Windows cannot load the required driver"),
        37 | 39 => s!("driver bozuk ya da eksik", "the driver is corrupted or missing"),
        38 => s!("driver'ın eski kopyası hâlâ bellekte", "an old copy of the driver is still in memory"),
        40 | 41 => s!("driver yüklendi ama aygıtı bulamadı", "the driver loaded but could not find the device"),
        43 => s!("aygıt sorun bildirdiği için Windows onu durdurdu", "Windows stopped the device because it reported problems"),
        48 => s!("driver Windows tarafından engellendi", "the driver was blocked by Windows"),
        52 => s!("driver'ın dijital imzası doğrulanamadı", "the driver's digital signature could not be verified"),
        _ => s!("aygıt düzgün çalışmıyor", "the device is not working properly"),
    }
}

fn how_to_install(kind: Kind, vendor: Option<&str>, laptop: bool) -> String {
    let maker = if laptop { s!("laptop üreticisinin destek sayfasından", "the laptop maker's support page") } else { s!("anakart üreticisinin destek sayfasından", "the motherboard maker's support page") };
    match (kind, vendor) {
        (Kind::Display, Some(v @ ("NVIDIA" | "AMD" | "Intel"))) => {
            t!("{v}'nin resmi sitesinden ekran kartı modeline uygun driver'ı indirip kur, sonra yeniden başlat.", "Download the driver for your graphics card model from the official {v} site, install it, then restart.")
        }
        (Kind::Network, _) => t!("Bu bilgisayarda internet olmayabilir: ağ driver'ını başka bir cihazda {maker} indirip USB ile taşı.", "This computer may have no internet: on another device, download the network driver from {maker} and bring it over on a USB stick."
        ),
        (Kind::Chipset, _) => t!("Yonga seti (chipset) driver paketini {maker} indirip kur.", "Download and install the chipset driver package from {maker}."),
        _ => t!("Driver'ı {maker} indirip kur. Windows Update > İsteğe bağlı güncelleştirmeler de işe yarayabilir.", "Download and install the driver from {maker}. Windows Update > Optional updates may also have it."),
    }
}

fn describe(d: &Device, kind: Kind) -> String {
    let who = vendor(d).map(|v| format!("{v} ")).unwrap_or_default();
    if d.name.trim().is_empty() { format!("{who}{}", kind.label().to_lowercase()) } else { d.name.clone() }
}

pub fn check(s: &Snapshot) -> Vec<Finding> {
    let mut out = vec![];
    if s.devices.is_empty() {
        return vec![Finding::new(Area::Drivers, Level::Unknown, s!("Aygıt listesi okunamadı", "The device list could not be read"))];
    }
    for d in &s.devices {
        let kind = classify(d);
        let id = d.hw_ids.first().unwrap_or(&d.id);
        if kind == Kind::Display && is_basic_display(d) && !s.computer.virtual_machine {
            out.push(
                Finding::new(Area::Drivers, Level::Problem, s!("Ekran kartı driver'ı yok", "Graphics card driver is missing"))
                    .ev(t!("Windows geçici temel sürücüyle çalışıyor: {}", "Windows is using its temporary basic driver: {}", describe(d, kind)))
                    .ev(t!("Donanım kimliği: {id}", "Hardware ID: {id}"))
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
            28 => Finding::new(Area::Drivers, Level::Problem, t!("{} driver'ı yok", "{} driver is missing", kind.label()))
                .fix(how_to_install(kind, vendor(d), s.computer.laptop)),
            22 | 29 => Finding::new(
                Area::Drivers,
                if kind == Kind::Display { Level::Warning } else { Level::Info },
                t!("{} kapatılmış: {name}", "{} is disabled: {name}", kind.label()),
            )
            .fix(s!("Bilerek kapatmadıysan Aygıt Yöneticisi'nden etkinleştir.", "If you did not disable it on purpose, enable it in Device Manager.")),
            14 => Finding::new(Area::Drivers, Level::Warning, t!("{name}: yeniden başlatma bekliyor", "{name}: waiting for a restart"))
                .fix(s!("Bilgisayarı yeniden başlat.", "Restart the computer.")),
            43 => Finding::new(Area::Drivers, Level::Problem, t!("{} hata veriyor: {name}", "{} is reporting an error: {name}", kind.label())).fix(
                s!("Driver'ı kaldırıp yeniden kur. Hata sürerse aygıtı başka yuva/port ya da başka bilgisayarda dene; donanım arızası olabilir.", "Remove and reinstall the driver. If the error stays, try the device in another slot/port or another computer; it may be faulty."),
            ),
            _ => Finding::new(Area::Drivers, Level::Problem, t!("{} driver'ı çalışmıyor: {name}", "{} driver is not working: {name}", kind.label()))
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
            f.ev(t!("Aygıt: {name}", "Device: {name}"))
                .ev(t!("Aygıt Yöneticisi hata kodu {}: {}", "Device Manager error code {}: {}", d.error_code, code_text(d.error_code)))
                .ev(t!("Donanım kimliği: {id}", "Hardware ID: {id}"))
                .lag(lag),
        );
    }

    // Aygıt hiç görünmüyorsa hata kodu da olmaz.
    // Sanal ağ/ses aygıtları her Windows'ta vardır, onlar sayılmaz. Sanal makinede fiziksel kart olmaz.
    let has = |k: Kind| s.computer.virtual_machine || s.devices.iter().any(|d| classify(d) == k && physical(d));
    if !has(Kind::Audio) {
        out.push(
            Finding::new(Area::Drivers, Level::Warning, s!("Ses kartı hiç görünmüyor", "No sound card is visible"))
                .ev(s!("Aygıt listesinde ses aygıtı yok (driver'sız olanlar dahil).", "The device list has no audio device (including ones without a driver)."))
                .fix(s!("BIOS'ta dahili sesin (HD Audio) açık olduğunu kontrol et.", "Check that onboard audio (HD Audio) is enabled in the BIOS.")),
        );
    }
    if !has(Kind::Network) {
        out.push(
            Finding::new(Area::Drivers, Level::Warning, s!("Ağ kartı hiç görünmüyor", "No network card is visible"))
                .ev(s!("Aygıt listesinde Ethernet ya da Wi-Fi kartı yok.", "The device list has no Ethernet or Wi-Fi card."))
                .fix(s!("BIOS'ta ağ kartının açık olduğunu kontrol et; Wi-Fi kartı yerinden oynamış olabilir.", "Check that the network card is enabled in the BIOS; the Wi-Fi card may have come loose.")),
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
                Finding::new(Area::Drivers, Level::Good, t!("{} driver'ı kurulu: {}", "{} driver is installed: {}", kind.label(), d.name))
                    .ev(driver_line(drv)),
            ),
            _ => {}
        }
    }
    let cpus: Vec<_> = s.devices.iter().filter(|d| classify(d) == Kind::Processor).collect();
    if !cpus.is_empty() && cpus.iter().all(|d| d.error_code == 0) {
        out.push(
            Finding::new(Area::Drivers, Level::Good, s!("İşlemci driver'ı kurulu", "CPU driver is installed"))
                .ev(s!("İşlemciler Windows'un kendi sürücüsünü kullanır; ayrıca kurulması gerekmez.", "CPUs use the driver built into Windows; nothing extra needs to be installed.")),
        );
    }
    if !s.computer.virtual_machine {
        out.push(chipset(s));
    }
    let bad = s.devices.iter().filter(|d| !matches!(d.error_code, 0 | 22 | 29 | 45)).count();
    if bad == 0 {
        out.push(Finding::new(Area::Drivers, Level::Good, t!("{} aygıtın hiçbiri hata bildirmiyor", "None of the {} devices reports an error", s.devices.len())));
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
        Some(d) => Finding::new(Area::Drivers, Level::Good, s!("Yonga seti (chipset) driver'ı kurulu", "Chipset driver is installed"))
            .ev(format!("{}: {}", d.name, driver_line(d.driver.as_ref().unwrap()))),
        None => Finding::new(Area::Drivers, Level::Info, s!("Yonga seti Windows'un genel sürücüsüyle çalışıyor", "The chipset is running on the generic Windows driver"))
            .ev(s!("Intel ya da AMD imzalı yonga seti driver'ı bulunamadı.", "No chipset driver from Intel or AMD was found."))
            .fix(s!("Çoğu zaman sorun çıkarmaz. Uyku, USB ya da güç sorunu varsa üreticinin chipset paketini kur.", "This is usually fine. If you have sleep, USB or power problems, install the maker's chipset package.")),
    }
}

fn driver_line(d: &Driver) -> String {
    let when = d.date.map(date).unwrap_or_else(|| s!("tarih yok", "no date").into());
    t!("Sürüm {}, {}, sağlayan: {}", "Version {}, {}, provider: {}", d.version, when, d.provider)
}

fn display_driver(d: &Device, drv: &Driver, today: chrono::NaiveDate) -> Finding {
    let nvidia = vendor(d) == Some("NVIDIA");
    let ver = nvidia.then(|| nvidia_version(&drv.version)).flatten().unwrap_or(drv.version.clone());
    let months = drv.date.map(|x| (today - x).num_days() / 30);
    match months {
        Some(m) if m > 12 => Finding::new(Area::Drivers, Level::Warning, t!("Ekran kartı driver'ı {m} aylık: {}", "Graphics card driver is {m} months old: {}", d.name))
            .ev(t!("Kurulu sürüm {ver}. {}", "Installed version {ver}. {}", driver_line(drv)))
            .ev(s!("Program internete çıkmadığı için daha yenisi olup olmadığını kontrol edemez.", "The program does not go online, so it cannot check whether a newer one exists."))
            .fix(s!("Üreticinin sitesinden yenisi var mı bak. Çok eski kartlara artık yeni sürüm çıkmayabilir.", "Check the maker's site for a newer one. Very old cards may no longer get new versions."))
            .lag(20),
        _ => Finding::new(Area::Drivers, Level::Good, t!("Ekran kartı driver'ı kurulu: {} ({ver})", "Graphics card driver is installed: {} ({ver})", d.name)).ev(driver_line(drv)),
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
