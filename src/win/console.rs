use super::*;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, mpsc};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Console::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::UI::Shell::*;
use windows::core::{BOOL, PWSTR};

unsafe extern "system" fn on_ctrl(kind: u32) -> BOOL {
    // 0: Ctrl+C, 1: Ctrl+Break. Pencere kapatılırsa Windows'un kararına bırak.
    if kind <= 1 {
        stop();
    }
    BOOL((kind <= 1) as i32)
}

pub fn setup() {
    unsafe {
        let _ = SetConsoleOutputCP(65001);
        let _ = SetConsoleCtrlHandler(Some(on_ctrl), true);
        let mut m = CONSOLE_MODE::default();
        if let Ok(h) = GetStdHandle(STD_OUTPUT_HANDLE)
            && GetConsoleMode(h, &mut m).is_ok()
        {
            let _ = SetConsoleMode(h, m | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
        // Pencereye yanlışlıkla tıklamak programı dondurmasın (hızlı düzenleme kapalı; yalnızca bu pencere)
        if let Ok(h) = GetStdHandle(STD_INPUT_HANDLE)
            && GetConsoleMode(h, &mut m).is_ok()
        {
            let _ = SetConsoleMode(h, (m & !ENABLE_QUICK_EDIT_MODE) | ENABLE_EXTENDED_FLAGS);
        }
    }
}

/// Klavyeyi tek yerden okur; böylece "Enter ile bitir" ile son soru çakışmaz.
fn keys() -> &'static Mutex<mpsc::Receiver<String>> {
    static K: OnceLock<Mutex<mpsc::Receiver<String>>> = OnceLock::new();
    K.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut s = String::new();
            while std::io::stdin().read_line(&mut s).is_ok_and(|n| n > 0) {
                if tx.send(std::mem::take(&mut s)).is_err() {
                    break;
                }
            }
        });
        Mutex::new(rx)
    })
}

pub fn ask() -> Option<String> {
    keys().lock().unwrap().recv().ok().map(|s| s.trim().to_string())
}
pub fn enter_pressed() -> bool {
    keys().lock().unwrap().try_recv().is_ok()
}

/// Windows'un görüntü dili Türkçe mi? (0x1F: Türkçe)
pub fn windows_is_turkish() -> bool {
    unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() & 0x3FF == 0x1F }
}

pub fn status(s: &str) {
    print!("\r\x1b[2K{s}");
    let _ = std::io::stdout().flush();
}

/// Raporun yazılacağı masaüstü. Program başka bir yönetici hesabıyla açıldıysa (firma bilgisayarı)
/// o hesabın değil, ekranda oturan kişinin de göreceği ortak masaüstü seçilir.
pub fn desktop() -> Option<PathBuf> {
    let id = match session_user() {
        Some(u) if !u.eq_ignore_ascii_case(&std::env::var("USERNAME").unwrap_or_default()) => &FOLDERID_PublicDesktop,
        _ => &FOLDERID_Desktop,
    };
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s.map(PathBuf::from).filter(|p| p.is_dir())
    }
}

fn session_user() -> Option<String> {
    unsafe {
        let (mut p, mut n) = (PWSTR::null(), 0u32);
        WTSQuerySessionInformationW(None, u32::MAX, WTSUserName, &mut p, &mut n).ok()?;
        let s = p.to_string().ok().filter(|s| !s.is_empty());
        WTSFreeMemory(p.0.cast());
        s
    }
}
