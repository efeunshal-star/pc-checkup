use crate::s;
use super::wmiq::{self, Wmi};
use super::*;
use crate::model::*;
use crate::parse::cim_date;
use std::collections::HashMap;
use windows::Win32::System::Power::*;
use windows::core::GUID;
use winreg::RegKey;
use winreg::enums::*;

const CIM: &str = "ROOT\\CIMV2";

struct Basics {
    computer: Computer,
    cpu: Cpu,
    ram: Ram,
    volumes: Vec<Volume>,
}

pub fn collect() -> Snapshot {
    let mut s = Snapshot { today: chrono::Local::now().date_naive(), ..Default::default() };
    let u = &mut s.unread;

    let basics = wmiq::start(s!("Bilgisayar bilgileri", "Computer information"), CIM, basics);
    let devices = wmiq::start(s!("Aygıt listesi", "Device list"), CIM, devices);
    let drivers = wmiq::start(s!("Driver sürümleri", "Driver versions"), CIM, drivers);
    let storage = wmiq::start(s!("Windows'un disk değerlendirmesi", "Windows disk assessment"), "ROOT\\Microsoft\\Windows\\Storage", super::disk::windows_view);
    let antivirus = wmiq::start(s!("Antivirüs listesi", "Antivirus list"), "ROOT\\SecurityCenter2", antivirus);
    let battery = wmiq::start(s!("Pil bilgisi", "Battery information"), "ROOT\\WMI", battery);
    let events = std::thread::spawn(super::events::collect);
    let mut disks = super::disk::list();
    s.gpus = super::gpu::list();
    s.displays = super::gpu::displays();
    s.power = power();
    s.startup = startup();

    if let Some(b) = basics.wait(u) {
        s.computer = b.computer;
        s.cpu = b.cpu;
        s.ram = b.ram;
        s.volumes = b.volumes;
    }
    if s.computer.name.is_empty() {
        s.computer.name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| s!("Bilgisayar", "Computer").into());
    }
    s.computer.uptime_hours = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } as f64 / 3.6e6;
    s.devices = devices.wait(u).unwrap_or_default();
    if let Some(mut d) = drivers.wait(u) {
        for x in &mut s.devices {
            x.driver = d.remove(&x.id.to_ascii_uppercase());
        }
    }
    let view = storage.wait(u).unwrap_or_default();
    super::disk::merge(&mut disks, view);
    s.disks = disks;
    // Windows Server'da bu alan yoktur; antivirüs sayısı yalnızca ek bilgidir
    let mut ignore = vec![];
    s.antivirus = antivirus.wait(&mut ignore).unwrap_or_default();
    // Masaüstünde UPS de pil gibi görünür
    let b = battery.wait(&mut ignore);
    if s.computer.laptop {
        s.battery = Some(b.unwrap_or_default());
    }
    (s.events, s.events_read) = events.join().unwrap_or_default();
    s
}

fn basics(w: &Wmi) -> Result<Basics, String> {
    let mut c = Computer::default();
    let mut ram = Ram::default();
    let sys = w.query("SELECT Name, Manufacturer, Model, TotalPhysicalMemory, PCSystemType FROM Win32_ComputerSystem")?;
    if let Some(r) = sys.first() {
        c.name = r.str("Name");
        c.maker = r.str("Manufacturer");
        c.model = r.str("Model");
        ram.total_mb = r.num("TotalPhysicalMemory").unwrap_or(0) >> 20;
        c.laptop = r.num("PCSystemType") == Some(2);
        let id = format!("{} {}", c.maker, c.model).to_lowercase();
        c.virtual_machine = ["virtual", "vmware", "kvm", "qemu", "bochs"].iter().any(|x| id.contains(x));
    }
    for r in w.rows("SELECT ChassisTypes FROM Win32_SystemEnclosure") {
        c.laptop |= r.nums("ChassisTypes").iter().any(|t| matches!(t, 8..=11 | 14 | 30..=32));
    }
    if let Some(r) = w.rows("SELECT Manufacturer, Product FROM Win32_BaseBoard").first() {
        c.board = format!("{} {}", r.str("Manufacturer"), r.str("Product"));
    }
    if let Some(r) = w.rows("SELECT SMBIOSBIOSVersion, ReleaseDate FROM Win32_BIOS").first() {
        c.bios = r.str("SMBIOSBIOSVersion");
        c.bios_date = cim_date(&r.str("ReleaseDate"));
    }
    if let Some(r) = w.rows("SELECT Caption, BuildNumber FROM Win32_OperatingSystem").first() {
        c.os = r.str("Caption").trim_start_matches("Microsoft ").to_string();
        c.build = r.num("BuildNumber").unwrap_or(0) as u32;
    }
    let mut cpu = Cpu::default();
    for r in w.rows("SELECT Name, NumberOfCores, NumberOfLogicalProcessors, MaxClockSpeed FROM Win32_Processor") {
        cpu.name = r.str("Name");
        cpu.cores += r.num("NumberOfCores").unwrap_or(0) as u32;
        cpu.threads += r.num("NumberOfLogicalProcessors").unwrap_or(0) as u32;
        cpu.base_mhz = r.num("MaxClockSpeed").unwrap_or(0) as u32;
    }
    ram.modules = w
        .rows("SELECT Capacity, Speed, ConfiguredClockSpeed, SMBIOSMemoryType, Manufacturer, PartNumber, DeviceLocator FROM Win32_PhysicalMemory")
        .iter()
        .map(|r| RamModule {
            size_mb: r.num("Capacity").unwrap_or(0) >> 20,
            rated_mhz: r.num("Speed").unwrap_or(0) as u32,
            running_mhz: r.num("ConfiguredClockSpeed").unwrap_or(0) as u32,
            ddr: match r.num("SMBIOSMemoryType") {
                Some(24) => Some(3),
                Some(26 | 30) => Some(4),
                Some(34 | 35) => Some(5),
                _ => None,
            },
            maker: r.str("Manufacturer"),
            part: r.str("PartNumber"),
            slot: r.str("DeviceLocator"),
        })
        .filter(|m| m.size_mb > 0)
        .collect();
    ram.slots = w.rows("SELECT MemoryDevices FROM Win32_PhysicalMemoryArray").iter().filter_map(|r| r.num("MemoryDevices")).map(|n| n as u32).reduce(|a, b| a + b);
    let sysdrive = system_drive();
    let gb = |v: Option<u64>| v.unwrap_or(0) as f64 / (1u64 << 30) as f64;
    let volumes = w
        .rows("SELECT DeviceID, Size, FreeSpace FROM Win32_LogicalDisk WHERE DriveType = 3")
        .iter()
        .filter(|r| r.num("Size").is_some())
        .map(|r| Volume { system: r.str("DeviceID").eq_ignore_ascii_case(&sysdrive), letter: r.str("DeviceID"), total_gb: gb(r.num("Size")), free_gb: gb(r.num("FreeSpace")) })
        .collect();
    Ok(Basics { computer: c, cpu, ram, volumes })
}

pub fn system_drive() -> String {
    std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())
}

fn devices(w: &Wmi) -> Result<Vec<Device>, String> {
    Ok(w.query("SELECT * FROM Win32_PnPEntity")?
        .iter()
        .map(|r| {
            let mut hw = r.strs("HardwareID");
            hw.extend(r.strs("CompatibleID"));
            Device {
                name: r.str("Name"),
                id: r.str("DeviceID"),
                class: r.str("PNPClass"),
                hw_ids: hw,
                service: r.str("Service"),
                error_code: r.num("ConfigManagerErrorCode").unwrap_or(0) as u32,
                driver: None,
            }
        })
        .collect())
}

fn drivers(w: &Wmi) -> Result<HashMap<String, Driver>, String> {
    Ok(w.query("SELECT DeviceID, DriverVersion, DriverDate, DriverProviderName, InfName FROM Win32_PnPSignedDriver")?
        .iter()
        .filter(|r| !r.str("DriverVersion").is_empty())
        .map(|r| {
            let d = Driver { version: r.str("DriverVersion"), date: cim_date(&r.str("DriverDate")), provider: r.str("DriverProviderName"), inf: r.str("InfName") };
            (r.str("DeviceID").to_ascii_uppercase(), d)
        })
        .collect())
}

fn antivirus(w: &Wmi) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = w
        .query("SELECT displayName, productState FROM AntiVirusProduct")?
        .iter()
        .filter(|r| r.num("productState").unwrap_or(0) & 0x1000 != 0)
        .map(|r| r.str("displayName"))
        .collect();
    v.sort();
    v.dedup();
    Ok(v)
}

fn battery(w: &Wmi) -> Result<Battery, String> {
    let first = |class: &str, k: &str| w.rows(&format!("SELECT * FROM {class}")).iter().find_map(|r| r.num(k)).filter(|&n| n > 0);
    Ok(Battery {
        design_mwh: first("BatteryStaticData", "DesignedCapacity"),
        full_mwh: first("BatteryFullChargedCapacity", "FullChargedCapacity"),
        cycles: first("BatteryCycleCount", "CycleCount").map(|n| n as u32),
    })
}

fn power() -> Power {
    let mut p = Power::default();
    unsafe {
        let mut st = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut st).is_ok() {
            p.on_battery = st.ACLineStatus == 0;
        }
        let mut g: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut g).0 == 0 && !g.is_null() {
            p.saver_plan = *g == GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);
            let mut buf = [0u16; 256];
            let mut n = 512u32;
            if PowerReadFriendlyName(None, Some(g), None, None, Some(buf.as_mut_ptr().cast()), &mut n).0 == 0 {
                p.plan = from_wide(&buf);
            }
        }
    }
    p
}

/// Kayıt defteri ve Başlangıç klasörleri; Görev Yöneticisi'nden kapatılmış olanlar sayılmaz.
fn startup() -> Vec<StartupItem> {
    const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN32: &str = "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run";
    const APPROVED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved";
    let (hklm, hkcu) = (RegKey::predef(HKEY_LOCAL_MACHINE), RegKey::predef(HKEY_CURRENT_USER));
    let off = |root: &RegKey, sub: &str, name: &str| {
        root.open_subkey(format!("{APPROVED}\\{sub}")).and_then(|k| k.get_raw_value(name)).is_ok_and(|v| v.bytes.first().is_some_and(|b| b & 1 == 1))
    };
    let mut out = vec![];
    for (root, path, sub) in [(&hklm, RUN, "Run"), (&hklm, RUN32, "Run32"), (&hkcu, RUN, "Run")] {
        let Ok(k) = root.open_subkey(path) else { continue };
        for (name, _) in k.enum_values().flatten() {
            if !name.is_empty() && !off(root, sub, &name) {
                out.push(StartupItem { command: k.get_value(&name).unwrap_or_default(), name });
            }
        }
    }
    for (root, var) in [(&hklm, "ProgramData"), (&hkcu, "APPDATA")] {
        let Ok(base) = std::env::var(var) else { continue };
        let Ok(dir) = std::fs::read_dir(format!("{base}\\Microsoft\\Windows\\Start Menu\\Programs\\Startup")) else { continue };
        for e in dir.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.eq_ignore_ascii_case("desktop.ini") && !off(root, "StartupFolder", &name) {
                out.push(StartupItem { command: e.path().display().to_string(), name });
            }
        }
    }
    out
}
