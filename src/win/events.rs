use super::*;
use crate::model::{EventGroup, EventKind};
use crate::parse;
use crate::rules::events::DAYS;
use windows::Win32::System::EventLog::*;

const LIMIT: usize = 500;

/// Sorgu dili Windows'un dilinden bağımsızdır: sağlayıcı adı ve olay numarasıyla aranır.
fn queries() -> [(EventKind, &'static str, &'static str); 11] {
    use EventKind::*;
    [
        (BlueScreen, "System", "Provider[@Name='Microsoft-Windows-WER-SystemErrorReporting'] and EventID=1001"),
        (UnexpectedShutdown, "System", "Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID=41"),
        (HardwareError, "System", "Provider[@Name='Microsoft-Windows-WHEA-Logger'] and (Level=1 or Level=2 or EventID=18 or EventID=19 or EventID=20 or EventID=47)"),
        (DiskBadBlock, "System", "Provider[@Name='disk'] and EventID=7"),
        (DiskTimeout, "System", "(Provider[@Name='disk'] and EventID=153) or ((Provider[@Name='storahci'] or Provider[@Name='stornvme'] or Provider[@Name='iaStorAC'] or Provider[@Name='iaStorVD'] or Provider[@Name='iaStorA']) and EventID=129)"),
        (FileSystem, "System", "(Provider[@Name='Ntfs'] or Provider[@Name='Microsoft-Windows-Ntfs']) and EventID=55"),
        (GpuReset, "System", "(Provider[@Name='Display'] and EventID=4101) or (Provider[@Name='nvlddmkm'] and EventID=153)"),
        (CpuFirmwareLimit, "System", "Provider[@Name='Microsoft-Windows-Kernel-Processor-Power'] and EventID=37"),
        (MemoryDiag, "System", "Provider[@Name='Microsoft-Windows-MemoryDiagnostics-Results'] and (EventID=1102 or EventID=1202)"),
        (AppCrash, "Application", "Provider[@Name='Application Error'] and EventID=1000"),
        (AppHang, "Application", "Provider[@Name='Application Hang'] and EventID=1002"),
    ]
}

/// Bulunan olaylar ve sorguların hepsinin başarılı olup olmadığı.
pub fn collect() -> (Vec<EventGroup>, bool) {
    let (mut out, mut all_ok) = (vec![], true);
    for (kind, log, filter) in queries() {
        match read(log, filter) {
            Some(list) => out.extend(parse::group(kind, list.iter().filter_map(|x| parse::event(x)).collect())),
            None => all_ok = false,
        }
    }
    (out, all_ok)
}

fn read(log: &str, filter: &str) -> Option<Vec<String>> {
    let ms = DAYS as u64 * 86_400_000;
    let q = wide(&format!("*[System[({filter}) and TimeCreated[timediff(@SystemTime) <= {ms}]]]"));
    let l = wide(log);
    let mut out = vec![];
    unsafe {
        // 1: kanal adı, 0x200: en yeniden eskiye
        let h = EvtQuery(None, pcw(&l), pcw(&q), 0x201).ok()?;
        let mut batch = [0isize; 32];
        let mut n = 0u32;
        while out.len() < LIMIT && EvtNext(h, &mut batch, 5000, 0, &mut n).is_ok() && n > 0 {
            for &e in &batch[..n as usize] {
                let e = EVT_HANDLE(e as _);
                out.extend(render(e));
                let _ = EvtClose(e);
            }
        }
        let _ = EvtClose(h);
    }
    Some(out)
}

unsafe fn render(e: EVT_HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 8 * 1024];
    let (mut used, mut props) = (0u32, 0u32);
    for _ in 0..2 {
        // 1: XML
        let r = unsafe { EvtRender(None, e, 1, (buf.len() * 2) as u32, Some(buf.as_mut_ptr().cast()), &mut used, &mut props) };
        if r.is_ok() {
            return Some(from_wide(&buf));
        }
        if used as usize <= buf.len() * 2 {
            return None;
        }
        buf.resize(used as usize / 2 + 1, 0);
    }
    None
}
