//! Toplanan ham veri. Kurallar yalnızca bu yapılara bakar, Windows'a doğrudan dokunmaz.
use crate::s;
use chrono::NaiveDate;

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub computer: Computer,
    pub devices: Vec<Device>,
    pub cpu: Cpu,
    pub ram: Ram,
    pub gpus: Vec<Gpu>,
    pub displays: Vec<Display>,
    pub disks: Vec<Disk>,
    pub volumes: Vec<Volume>,
    pub battery: Option<Battery>,
    pub power: Power,
    pub startup: Vec<StartupItem>,
    pub antivirus: Vec<String>,
    pub events: Vec<EventGroup>,
    /// Olay kayıtları gerçekten okunabildi mi? Okunamadıysa "hata yok" denmez.
    pub events_read: bool,
    pub cpu_test: Option<CpuTest>,
    pub ram_test: Option<RamTest>,
    /// Okunamayan şeyler: rapora olduğu gibi girer.
    pub unread: Vec<String>,
    pub today: NaiveDate,
}

#[derive(Debug, Clone, Default)]
pub struct Computer {
    pub name: String,
    pub maker: String,
    pub model: String,
    pub board: String,
    pub bios: String,
    pub bios_date: Option<NaiveDate>,
    pub os: String,
    pub build: u32,
    pub uptime_hours: f64,
    pub laptop: bool,
    pub virtual_machine: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Device {
    pub name: String,
    pub id: String,
    pub class: String,
    /// HardwareID + CompatibleID
    pub hw_ids: Vec<String>,
    pub service: String,
    pub error_code: u32,
    pub driver: Option<Driver>,
}

#[derive(Debug, Clone, Default)]
pub struct Driver {
    pub version: String,
    pub date: Option<NaiveDate>,
    pub provider: String,
    pub inf: String,
}

#[derive(Debug, Clone, Default)]
pub struct Cpu {
    pub name: String,
    pub cores: u32,
    pub threads: u32,
    pub base_mhz: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Ram {
    pub total_mb: u64,
    pub modules: Vec<RamModule>,
    pub slots: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct RamModule {
    pub size_mb: u64,
    pub rated_mhz: u32,
    pub running_mhz: u32,
    pub ddr: Option<u8>,
    pub maker: String,
    pub part: String,
    pub slot: String,
}

#[derive(Debug, Clone, Default)]
pub struct Gpu {
    pub name: String,
    pub luid: u64,
    pub vram_mb: u64,
    pub integrated: bool,
    pub pcie: Option<Pcie>,
}

#[derive(Debug, Clone, Default)]
pub struct Pcie {
    pub width: u32,
    pub max_width: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Display {
    pub name: String,
    pub gpu: String,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub max_hz: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiskKind {
    Hdd,
    Ssd,
    Nvme,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Default)]
pub struct Disk {
    pub index: u32,
    pub model: String,
    pub serial: String,
    pub firmware: String,
    pub kind: DiskKind,
    pub bus: String,
    pub usb: bool,
    pub size_gb: u64,
    pub system: bool,
    pub health: Option<Health>,
    /// Windows'un kendi değerlendirmesi: 0 sağlıklı, 1 uyarı, 2 sağlıksız
    pub windows_health: Option<u16>,
    pub test: Option<DiskTest>,
}

/// NVMe ve SATA SMART verisinin ortak hali.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Health {
    pub life_left_pct: Option<u8>,
    pub temp_c: Option<i32>,
    pub hours: Option<u64>,
    pub written_tb: Option<f64>,
    /// NVMe: medya hatası
    pub media_errors: Option<u64>,
    /// NVMe: kritik uyarı bitleri
    pub critical_bits: u8,
    pub spare_low: bool,
    pub unsafe_shutdowns: Option<u64>,
    /// SATA
    pub reallocated: Option<u64>,
    pub pending: Option<u64>,
    pub uncorrectable: Option<u64>,
    pub crc_errors: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct DiskTest {
    pub seq_mbps: f64,
    pub random_ms: f64,
    pub worst_ms: f64,
    pub points: u32,
    pub read_errors: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Volume {
    pub letter: String,
    pub total_gb: f64,
    pub free_gb: f64,
    pub system: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Battery {
    pub design_mwh: Option<u64>,
    pub full_mwh: Option<u64>,
    pub cycles: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct Power {
    pub on_battery: bool,
    pub saver_plan: bool,
    pub plan: String,
}

#[derive(Debug, Clone, Default)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventKind {
    BlueScreen,
    UnexpectedShutdown,
    HardwareError,
    DiskBadBlock,
    DiskTimeout,
    FileSystem,
    GpuReset,
    CpuFirmwareLimit,
    MemoryDiag,
    AppCrash,
    AppHang,
}

#[derive(Debug, Clone)]
pub struct EventGroup {
    pub kind: EventKind,
    pub count: usize,
    pub last: String,
    /// Ayrıntılar: hata kodu, program adı...
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CpuTest {
    pub seconds: u32,
    /// Saniye başına yapılan iş
    pub rate: Vec<f64>,
    pub wrong_results: u64,
}

#[derive(Debug, Clone, Default)]
pub struct RamTest {
    pub tested_mb: u64,
    pub errors: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Watch,
    CpuTest,
    RamTest,
    DiskTest,
}

/// Saniyede bir alınan ölçüm. `None` = okunamadı.
#[derive(Debug, Clone, Default)]
pub struct Sample {
    pub t: f64,
    pub clock: String,
    pub phase: Phase,
    pub cpu: Option<f64>,
    pub cpu_max_core: Option<f64>,
    /// Temel hıza göre yüzde; 100 üstü turbo demektir
    pub cpu_speed_pct: Option<f64>,
    pub dpc: Option<f64>,
    pub ram_used_pct: Option<f64>,
    pub ram_free_mb: Option<f64>,
    pub hard_faults: Option<f64>,
    pub disks: Vec<DiskSample>,
    pub gpus: Vec<GpuSample>,
    /// Zamanlayıcının en uzun gecikmesi: sistemin toptan donduğu süre
    pub stall_ms: Option<f64>,
    /// Modeme ping. Some(None) = cevap gelmedi
    pub ping_ms: Option<Option<f64>>,
    pub top_cpu: Option<(String, f64)>,
    /// İşlemciyi en çok kullanan 5 program (toplam işlemcinin yüzdesi)
    pub cpu_by: Vec<(String, f64)>,
    pub top_ram: Option<(String, f64)>,
    pub top_disk: Option<(String, f64)>,
    pub foreground: Option<String>,
    pub user_mark: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DiskSample {
    pub index: u32,
    pub busy: f64,
    pub latency_ms: f64,
    pub mbps: f64,
}

#[derive(Debug, Clone, Default)]
pub struct GpuSample {
    pub luid: u64,
    pub load: f64,
    pub vram_used_mb: Option<f64>,
    pub temp_c: Option<f64>,
    pub thermal_throttle: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Problem,
    Warning,
    Unknown,
    Info,
    Good,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Problem => s!("SORUN", "PROBLEM"),
            Level::Warning => s!("UYARI", "WARNING"),
            Level::Unknown => s!("OKUNAMADI", "UNREADABLE"),
            Level::Info => s!("BİLGİ", "INFO"),
            Level::Good => s!("İYİ", "GOOD"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Area {
    Drivers,
    Cpu,
    Ram,
    Gpu,
    Disk,
    Power,
    System,
    Watch,
}

impl Area {
    pub const ALL: [Area; 8] = [
        Area::Drivers, Area::Cpu, Area::Ram, Area::Gpu, Area::Disk, Area::Power, Area::System, Area::Watch,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Area::Drivers => s!("Aygıtlar ve driver'lar", "Devices and drivers"),
            Area::Cpu => s!("İşlemci", "CPU"),
            Area::Ram => "RAM",
            Area::Gpu => s!("Ekran kartı ve monitör", "Graphics card and monitor"),
            Area::Disk => s!("Diskler", "Disks"),
            Area::Power => s!("Güç ve pil", "Power and battery"),
            Area::System => s!("Windows ve hata kayıtları", "Windows and error logs"),
            Area::Watch => s!("İzleme", "Monitoring"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Finding {
    pub area: Area,
    pub level: Level,
    pub title: String,
    pub evidence: Vec<String>,
    pub fix: Option<String>,
    /// 0 = kasmayla ilgisi yok, 100 = kasmanın neredeyse kesin sebebi
    pub lag: u8,
}

impl Finding {
    pub fn new(area: Area, level: Level, title: impl Into<String>) -> Self {
        Finding { area, level, title: title.into(), evidence: vec![], fix: None, lag: 0 }
    }
    pub fn ev(mut self, e: impl Into<String>) -> Self {
        self.evidence.push(e.into());
        self
    }
    pub fn evs(mut self, e: impl IntoIterator<Item = String>) -> Self {
        self.evidence.extend(e);
        self
    }
    pub fn fix(mut self, f: impl Into<String>) -> Self {
        self.fix = Some(f.into());
        self
    }
    pub fn lag(mut self, l: u8) -> Self {
        self.lag = l;
        self
    }
}
