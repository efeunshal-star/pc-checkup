use super::*;
use crate::model::{Display, Gpu, GpuSample, Pcie};
use crate::parse::is_integrated;
use nvml_wrapper::{Nvml, bitmasks::device::ThrottleReasons, enum_wrappers::device::TemperatureSensor};
use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;

fn luid(l: LUID) -> u64 {
    (l.HighPart as u32 as u64) << 32 | l.LowPart as u64
}

pub fn list() -> Vec<Gpu> {
    let mut out: Vec<Gpu> = vec![];
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return out };
        for i in 0..16 {
            let Ok(a) = f.EnumAdapters1(i) else { break };
            let Ok(d) = a.GetDesc1() else { continue };
            // 2: yazılımsal çizici; 0x1414: Microsoft'un sanal kartı
            if d.Flags & 2 != 0 || d.VendorId == 0x1414 {
                continue;
            }
            let (name, vram) = (from_wide(&d.Description), (d.DedicatedVideoMemory >> 20) as u64);
            out.push(Gpu { integrated: is_integrated(&name, d.VendorId, vram), name, luid: luid(d.AdapterLuid), vram_mb: vram, pcie: None });
        }
    }
    if let Ok(n) = Nvml::init() {
        for i in 0..n.device_count().unwrap_or(0) {
            let Ok(d) = n.device_by_index(i) else { continue };
            let Ok(name) = d.name() else { continue };
            if let (Some(g), Ok(w), Ok(m)) = (out.iter_mut().find(|g| same(&g.name, &name)), d.current_pcie_link_width(), d.max_pcie_link_width()) {
                g.pcie = Some(Pcie { width: w, max_width: m });
            }
        }
    }
    out
}

fn same(a: &str, b: &str) -> bool {
    let n = |s: &str| s.to_lowercase().replace("nvidia", "").trim().to_string();
    n(a) == n(b)
}

/// Ekranların gerçek adları: ("\\\\.\\DISPLAY1", "PHL 243V5"). EnumDisplayDevices çoğu zaman yalnızca "Generic PnP Monitor" der.
fn monitor_names() -> Vec<(String, String)> {
    let mut out = vec![];
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).0 != 0 {
            return out;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).0 != 0 {
            return out;
        }
        for p in paths.iter().take(np as usize) {
            let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            src.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of_val(&src) as u32, adapterId: p.sourceInfo.adapterId, id: p.sourceInfo.id };
            let mut dst = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            dst.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size: size_of_val(&dst) as u32, adapterId: p.targetInfo.adapterId, id: p.targetInfo.id };
            if DisplayConfigGetDeviceInfo(&mut src.header) != 0 || DisplayConfigGetDeviceInfo(&mut dst.header) != 0 {
                continue;
            }
            let mut name = from_wide(&dst.monitorFriendlyDeviceName);
            // 0x80000000: dahili, 11: gömülü DisplayPort, 6: LVDS
            if name.is_empty() && matches!(dst.outputTechnology.0 as u32, 0x8000_0000 | 11 | 6) {
                name = crate::s!("Laptopun kendi ekranı", "Built-in laptop screen").into();
            }
            if !name.is_empty() {
                out.push((from_wide(&src.viewGdiDeviceName), name));
            }
        }
    }
    out
}

pub fn displays() -> Vec<Display> {
    let mut out = vec![];
    let names = monitor_names();
    unsafe {
        for i in 0..32 {
            let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            if !EnumDisplayDevicesW(PCWSTR::null(), i, &mut d, 0).as_bool() {
                break;
            }
            let gpu = from_wide(&d.DeviceString);
            // 1: masaüstüne bağlı. Uzak masaüstü ekranı gerçek monitör değildir.
            if d.StateFlags.0 & 1 == 0 || gpu.contains("Remote") {
                continue;
            }
            let mode = |n: u32| {
                let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
                EnumDisplaySettingsW(PCWSTR(d.DeviceName.as_ptr()), ENUM_DISPLAY_SETTINGS_MODE(n), &mut m).as_bool().then_some(m)
            };
            let Some(cur) = mode(u32::MAX) else { continue };
            if cur.dmDisplayFrequency < 20 {
                continue;
            }
            let best = (0..).map_while(mode).filter(|m| m.dmPelsWidth == cur.dmPelsWidth && m.dmPelsHeight == cur.dmPelsHeight).map(|m| m.dmDisplayFrequency).max();
            let mut m = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            let device = from_wide(&d.DeviceName);
            let name = if let Some((_, n)) = names.iter().find(|n| n.0 == device) {
                n.clone()
            } else if EnumDisplayDevicesW(PCWSTR(d.DeviceName.as_ptr()), 0, &mut m, 0).as_bool() { from_wide(&m.DeviceString) } else { String::new() };
            out.push(Display { name, gpu, width: cur.dmPelsWidth, height: cur.dmPelsHeight, hz: cur.dmDisplayFrequency, max_hz: best.unwrap_or(0).max(cur.dmDisplayFrequency) });
        }
    }
    out
}

/// Sıcaklık okuyucu. Görev Yöneticisi'nin kullandığı Windows arayüzü, NVIDIA'da ek olarak kendi kütüphanesi.
pub struct Sensors {
    adapters: Vec<(u32, u64)>,
    nvml: Option<Nvml>,
    names: Vec<(String, u64)>,
}

impl Sensors {
    pub fn new(gpus: &[Gpu]) -> Self {
        let mut adapters = vec![];
        if gpus.is_empty() {
            return Sensors { adapters, nvml: None, names: vec![] };
        }
        unsafe {
            let mut e = D3DKMT_ENUMADAPTERS2::default();
            if D3DKMTEnumAdapters2(&mut e).is_ok() && e.NumAdapters > 0 {
                let mut v = vec![D3DKMT_ADAPTERINFO::default(); e.NumAdapters as usize];
                e.pAdapters = v.as_mut_ptr();
                if D3DKMTEnumAdapters2(&mut e).is_ok() {
                    adapters = v.iter().take(e.NumAdapters as usize).map(|a| (a.hAdapter, luid(a.AdapterLuid))).collect();
                }
            }
        }
        Sensors { adapters, nvml: Nvml::init().ok(), names: gpus.iter().map(|g| (g.name.clone(), g.luid)).collect() }
    }

    pub fn fill(&self, s: &mut GpuSample) {
        if let Some((h, _)) = self.adapters.iter().find(|a| a.1 == s.luid) {
            let mut p = D3DKMT_ADAPTER_PERFDATA::default();
            let mut q = D3DKMT_QUERYADAPTERINFO {
                hAdapter: *h,
                Type: KMTQAITYPE_ADAPTERPERFDATA,
                pPrivateDriverData: (&raw mut p).cast(),
                PrivateDriverDataSize: size_of_val(&p) as u32,
            };
            // Birim: 0,1 derece
            if unsafe { D3DKMTQueryAdapterInfo(&mut q) }.is_ok() && (50..1300).contains(&p.Temperature) {
                s.temp_c = Some(p.Temperature as f64 / 10.0);
            }
        }
        let (Some(n), Some((name, _))) = (&self.nvml, self.names.iter().find(|x| x.1 == s.luid)) else { return };
        for i in 0..n.device_count().unwrap_or(0) {
            let Ok(d) = n.device_by_index(i) else { continue };
            if !d.name().is_ok_and(|x| same(&x, name)) {
                continue;
            }
            if let Ok(t) = d.temperature(TemperatureSensor::Gpu) {
                s.temp_c = Some(t as f64);
            }
            if let Ok(r) = d.current_throttle_reasons() {
                s.thermal_throttle = Some(r.intersects(ThrottleReasons::HW_THERMAL_SLOWDOWN | ThrottleReasons::SW_THERMAL_SLOWDOWN));
            }
        }
    }
}

impl Drop for Sensors {
    fn drop(&mut self) {
        for (h, _) in &self.adapters {
            unsafe {
                let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: *h });
            }
        }
    }
}
