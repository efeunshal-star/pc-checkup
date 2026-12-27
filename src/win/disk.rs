//! Diskler: kimlik, SMART ve salt okunur hız testi. Bu dosyada yazma çağrısı yoktur.
use crate::s;
use super::wmiq::Wmi;
use super::*;
use crate::model::*;
use crate::smart::{parse_ata, parse_nvme};
use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::*;

const READ: u32 = 0x8000_0000;
const WRITE: u32 = 0x4000_0000;

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn open(path: &str, access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Option<Handle> {
    let w = wide(path);
    unsafe { CreateFileW(pcw(&w), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, flags, None) }.ok().map(Handle)
}

fn ioctl(h: &Handle, code: u32, input: &[u8], out_len: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; out_len];
    let mut n = 0u32;
    let inp = (!input.is_empty()).then_some(input.as_ptr().cast());
    unsafe { DeviceIoControl(h.0, code, inp, input.len() as u32, Some(out.as_mut_ptr().cast()), out_len as u32, Some(&mut n), None) }.ok()?;
    out.truncate(n as usize);
    Some(out)
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).unwrap_or(0)
}

fn query(h: &Handle, property: u32, extra: &[u8], out: usize) -> Option<Vec<u8>> {
    // STORAGE_PROPERTY_QUERY: PropertyId, QueryType = 0 (standart), ek parametreler
    let mut q = property.to_le_bytes().to_vec();
    q.extend([0; 4]);
    q.extend(if extra.is_empty() { &[0u8; 4][..] } else { extra });
    ioctl(h, IOCTL_STORAGE_QUERY_PROPERTY, &q, out)
}

pub fn list() -> Vec<Disk> {
    let sys = open(&format!("\\\\.\\{}", super::inventory::system_drive()), 0, Default::default())
        .and_then(|h| ioctl(&h, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], 12))
        .map(|b| u32_at(&b, 4));
    (0..32).filter_map(|i| one(i, sys)).collect()
}

fn one(index: u32, sys: Option<u32>) -> Option<Disk> {
    let path = format!("\\\\.\\PhysicalDrive{index}");
    let h = open(&path, READ, Default::default()).or_else(|| open(&path, 0, Default::default()))?;
    let d = query(&h, 0, &[], 1024)?;
    if d.len() < 36 || d[10] != 0 {
        return None; // Çıkarılabilir: kart okuyucu, USB bellek
    }
    let text = |o: usize| {
        let at = u32_at(&d, o) as usize;
        if at == 0 { return String::new() }
        let s = d.get(at..).unwrap_or(&[]).split(|&b| b == 0).next().unwrap_or(&[]);
        String::from_utf8_lossy(s).trim().to_string()
    };
    let bus = u32_at(&d, 28);
    let seek = query(&h, 7, &[], 12).filter(|b| b.len() >= 9).map(|b| b[8] != 0);
    let kind = match (bus, seek) {
        (17, _) => DiskKind::Nvme,
        (3 | 8 | 10 | 11, Some(true)) => DiskKind::Hdd,
        (3 | 8 | 10 | 11, Some(false)) => DiskKind::Ssd,
        _ => DiskKind::Unknown,
    };
    let size = ioctl(&h, IOCTL_DISK_GET_LENGTH_INFO, &[], 8).filter(|b| b.len() == 8).map(|b| u64::from_le_bytes(b.try_into().unwrap())).unwrap_or(0);
    let health = match bus {
        17 => nvme(&h),
        8 => nvme(&h).or_else(|| ata(&path, index, kind != DiskKind::Hdd)),
        3 | 11 => ata(&path, index, kind == DiskKind::Ssd),
        _ => None,
    };
    let model = [text(12), text(16)].join(" ").trim().to_string();
    Some(Disk {
        index,
        model: if model.is_empty() { format!("Disk {index}") } else { model },
        firmware: text(20),
        serial: text(24).trim_end_matches('.').to_string(),
        kind,
        bus: match bus {
            1 => "SCSI", 3 => "ATA", 7 => "USB", 8 => "RAID", 10 => "SAS", 11 => "SATA", 12 => "SD", 13 => "eMMC", 14 | 15 => s!("Sanal", "Virtual"), 17 => "NVMe", _ => s!("Bilinmiyor", "Unknown"),
        }
        .into(),
        usb: bus == 7,
        size_gb: size / 1_000_000_000,
        system: sys == Some(index),
        health,
        ..Default::default()
    })
}

/// NVMe sağlık kaydı (log 02h), Windows'un standart sorgusuyla.
fn nvme(h: &Handle) -> Option<Health> {
    // STORAGE_PROTOCOL_SPECIFIC_DATA: NVMe, LogPage, 02h, 0, veri ofseti 40, uzunluk 512
    let mut p: Vec<u8> = [3u32, 2, 2, 0, 40, 512, 0, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
    p.resize(40 + 512, 0);
    let out = query(h, 50, &p, 8 + 40 + 512)?;
    let at = 8 + u32_at(&out, 8 + 16) as usize;
    parse_nvme(out.get(at..at + 512)?)
}

/// SATA SMART. Windows bu okuma komutu için yazma yetkili tutamaç ister; diske bir şey yazılmaz.
fn ata(path: &str, index: u32, ssd: bool) -> Option<Health> {
    let h = open(path, READ | WRITE, Default::default())?;
    // SENDCMDINPARAMS: 512 bayt, SMART READ DATA (B0h / D0h)
    let mut q = 512u32.to_le_bytes().to_vec();
    q.extend([0xD0, 1, 1, 0x4F, 0xC2, 0xA0, 0xB0, 0, index as u8]);
    q.resize(33, 0);
    let out = ioctl(&h, SMART_RCV_DRIVE_DATA, &q, 16 + 512)?;
    parse_ata(out.get(16..)?, ssd)
}

pub struct View {
    id: u32,
    health: Option<u16>,
    media: u64,
    temp: Option<i32>,
    wear: Option<u8>,
    hours: Option<u64>,
}

pub fn windows_view(w: &Wmi) -> Result<Vec<View>, String> {
    let rel = w.rows("SELECT * FROM MSFT_StorageReliabilityCounter");
    Ok(w.query("SELECT DeviceId, HealthStatus, MediaType FROM MSFT_PhysicalDisk")?
        .iter()
        .filter_map(|r| {
            let c = rel.iter().find(|c| c.str("DeviceId") == r.str("DeviceId"));
            Some(View {
                id: r.str("DeviceId").parse().ok()?,
                health: r.num("HealthStatus").map(|n| n as u16),
                media: r.num("MediaType").unwrap_or(0),
                temp: c.and_then(|c| c.num("Temperature")).filter(|t| (1..=120).contains(t)).map(|t| t as i32),
                wear: c.and_then(|c| c.num("Wear")).filter(|w| (1..=100).contains(w)).map(|w| w as u8),
                hours: c.and_then(|c| c.num("PowerOnHours")).filter(|&h| h > 0),
            })
        })
        .collect())
}

/// Diskten doğrudan alınamayan bilgiyi Windows'un kaydıyla tamamlar.
pub fn merge(disks: &mut [Disk], view: Vec<View>) {
    for v in view {
        let Some(d) = disks.iter_mut().find(|d| d.index == v.id) else { continue };
        d.windows_health = v.health.filter(|h| *h <= 2);
        if d.kind == DiskKind::Unknown {
            d.kind = match v.media {
                3 => DiskKind::Hdd,
                4 => DiskKind::Ssd,
                _ => DiskKind::Unknown,
            };
        }
        if d.health.is_none() && (v.temp.is_some() || v.wear.is_some() || v.hours.is_some()) {
            d.health = Some(Health {
                temp_c: v.temp,
                hours: v.hours,
                life_left_pct: v.wear.filter(|_| d.kind != DiskKind::Hdd).map(|w| 100 - w),
                ..Default::default()
            });
        }
    }
}

struct Buffer(*mut u8, Layout);
impl Buffer {
    fn new(n: usize) -> Self {
        let l = Layout::from_size_align(n, 4096).unwrap();
        let p = unsafe { alloc_zeroed(l) };
        assert!(!p.is_null());
        Buffer(p, l)
    }
    fn slice(&mut self, n: usize) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.0, n.min(self.1.size())) }
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { dealloc(self.0, self.1) }
    }
}

/// Önbelleği atlayıp doğrudan diskten okur: 4 bölgede sıralı, yüzeye yayılmış 400 noktada rastgele. En çok ~11 saniye.
pub fn read_test(index: u32) -> Option<DiskTest> {
    let h = open(&format!("\\\\.\\PhysicalDrive{index}"), READ, FILE_FLAG_NO_BUFFERING)?;
    let size = u64::from_le_bytes(ioctl(&h, IOCTL_DISK_GET_LENGTH_INFO, &[], 8)?.try_into().ok()?);
    const MB: usize = 1 << 20;
    if size < (1 << 30) {
        return None;
    }
    let mut buf = Buffer::new(MB);
    let mut t = DiskTest::default();
    let mut read = |at: u64, n: usize| -> Result<f64, u32> {
        let start = Instant::now();
        let mut got = 0u32;
        unsafe { SetFilePointerEx(h.0, (at & !4095) as i64, None, FILE_BEGIN).and_then(|_| ReadFile(h.0, Some(buf.slice(n)), Some(&mut got), None)) }
            .map_err(|e| (e.code().0 & 0xFFFF) as u32)?;
        Ok(start.elapsed().as_secs_f64())
    };
    // CRC, sektör bulunamadı, G/Ç hatası: disk yüzeyi okunamıyor. Diğerleri (ör. disk çıkarıldı) testi bitirir.
    let surface = |e: u32| matches!(e, 23 | 27 | 1117);

    // Bölgelerin en hızlısı alınır: diskin uyanması ya da araya giren bir program sonucu düşürmesin
    let start = Instant::now();
    'seq: for region in 0..4u64 {
        let base = size / 4 * region;
        let (mut bytes, mut secs) = (0usize, 0.0);
        for i in 0..96u64 {
            if stopped() {
                break 'seq;
            }
            if start.elapsed() > Duration::from_secs(5) {
                break;
            }
            match read(base + i * MB as u64, MB) {
                Ok(s) => {
                    bytes += MB;
                    secs += s;
                }
                Err(e) if surface(e) => t.read_errors += 1,
                Err(_) => break 'seq,
            }
        }
        if secs > 0.0 {
            t.seq_mbps = t.seq_mbps.max(bytes as f64 / 1e6 / secs);
        }
    }

    let points = 400u64;
    let (mut total, start) = (0.0, Instant::now());
    for i in 0..points {
        if stopped() || start.elapsed() > Duration::from_secs(6) {
            break;
        }
        // 400 ile aralarında asal adım: sıra karışık, noktalar yüzeye eşit yayılmış
        let at = (size / points) * (i * 157 % points);
        t.points += 1;
        match read(at, 4096) {
            Ok(s) => {
                total += s * 1000.0;
                t.worst_ms = t.worst_ms.max(s * 1000.0);
            }
            Err(e) if surface(e) => t.read_errors += 1,
            Err(_) => {
                t.points -= 1;
                break;
            }
        }
    }
    if t.points > t.read_errors {
        t.random_ms = total / (t.points - t.read_errors) as f64;
    }
    (t.points > 0).then_some(t)
}
