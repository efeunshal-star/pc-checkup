use crate::{s, t};
use super::monitor::Monitor;
use super::*;
use crate::lang;
use crate::model::*;
use crate::report::{Meta, html, text};
use crate::rules::{self, num, pct as percent};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

fn help() -> &'static str {
    s!(
        "\
PC Check-up

  pc-checkup.exe                 Menüyü açar
  pc-checkup.exe --tam           Tam check-up: tarama, izleme ve testler
  pc-checkup.exe --izle          İzleme modu: Enter'a basana kadar ölçer
  pc-checkup.exe --hizli         Yalnızca tarama, izleme ve test yok

  --dakika N       İzleme süresi (tam check-up'ta varsayılan 3)
  --cikti KLASOR   Raporu masaüstü yerine buraya kaydeder
  --sessiz         Sonunda soru sormadan kapanır
  --dil tr|en      Program ve rapor dili (varsayılan: Windows'un dili)",
        "\
PC Check-up

  pc-checkup.exe                 Opens the menu
  pc-checkup.exe --full          Full check-up: scan, monitoring and tests
  pc-checkup.exe --watch         Monitor mode: measures until you press Enter
  pc-checkup.exe --quick         Scan only, no monitoring or tests

  --minutes N      Monitoring time (3 by default in a full check-up)
  --out FOLDER     Saves the report here instead of the desktop
  --quiet          Closes at the end without asking anything
  --lang tr|en     Program and report language (default: the Windows language)"
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Full,
    Watch,
    Quick,
}

struct Args {
    mode: Option<Mode>,
    minutes: Option<f64>,
    out: Option<PathBuf>,
    quiet: bool,
}

fn args() -> Result<Args, String> {
    let mut a = Args { mode: None, minutes: None, out: None, quiet: false };
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--tam" | "--full" => a.mode = Some(Mode::Full),
            "--izle" | "--watch" => a.mode = Some(Mode::Watch),
            "--hizli" | "--quick" => a.mode = Some(Mode::Quick),
            "--dakika" | "--minutes" => {
                let v = it.next().and_then(|v| v.replace(',', ".").parse::<f64>().ok()).filter(|v| *v > 0.0 && *v <= 1440.0);
                a.minutes = Some(v.ok_or(s!("--dakika 0 ile 1440 arasında bir sayı ister", "--minutes needs a number between 0 and 1440"))?);
            }
            "--cikti" | "--out" => a.out = Some(it.next().ok_or(s!("--cikti bir klasör ister", "--out needs a folder"))?.into()),
            "--sessiz" | "--quiet" => a.quiet = true,
            "--dil" | "--lang" => match it.next().as_deref() {
                Some("tr") => lang::set_english(false),
                Some("en") => lang::set_english(true),
                _ => return Err(s!("--dil tr ya da en ister", "--lang needs tr or en").into()),
            },
            "--yardim" | "--help" | "-h" | "/?" => return Err(String::new()),
            _ => return Err(t!("Bilinmeyen seçenek: {x}", "Unknown option: {x}")),
        }
    }
    Ok(a)
}

fn menu() -> Option<Mode> {
    loop {
        if let Some(m) = choose()? {
            return Some(m);
        }
    }
}

/// `Some(None)`: dil değişti, menüyü yeniden göster.
fn choose() -> Option<Option<Mode>> {
    println!("\x1b[1mPC CHECK-UP {}\x1b[0m", env!("CARGO_PKG_VERSION"));
    println!("{}", t!("Hiçbir ayarı değiştirmez, internete bağlanmaz.\n", "Changes no settings and never goes online.\n"));
    println!("{}", t!("  1  Tam check-up   Tarama, 3 dakika izleme, işlemci/RAM/disk testi. Yaklaşık 6-7 dakika.", "  1  Full check-up  Scan, 3 minutes of monitoring, CPU/RAM/disk tests. About 6-7 minutes."));
    println!("{}", t!("  2  İzleme modu    Sen oynarken ya da çalışırken ölçer, kasma anını yakalar.", "  2  Monitor mode   Measures while you play or work and catches the moment it lags."));
    println!("{}", s!(
        "  3  Hızlı tarama   Yalnızca driver, donanım ve hata kayıtları. Yaklaşık 1 dakika.",
        "  3  Quick scan     Drivers, hardware and error logs only. About 1 minute."
    ));
    println!("{}", s!("  4  English\n", "  4  Türkçe\n"));
    loop {
        console::status(s!("Seçimin (Enter = 1): ", "Your choice (Enter = 1): "));
        match console::ask()?.as_str() {
            "" | "1" => return Some(Some(Mode::Full)),
            "2" => return Some(Some(Mode::Watch)),
            "3" => return Some(Some(Mode::Quick)),
            "4" => {
                lang::set_english(!lang::english());
                println!();
                return Some(None);
            }
            _ => println!("{}", s!("1, 2, 3 ya da 4 yaz.", "Type 1, 2, 3 or 4.")),
        }
    }
}

pub fn run() -> i32 {
    console::setup();
    lang::set_english(!console::windows_is_turkish());
    let a = match args() {
        Ok(a) => a,
        Err(e) => {
            println!("{}{}", if e.is_empty() { String::new() } else { format!("{e}\n\n") }, help());
            return if e.is_empty() { 0 } else { 2 };
        }
    };
    let Some(mode) = a.mode.or_else(menu) else { return 2 };
    // Yalnızca program açıkken bilgisayar kendiliğinden uyumasın; kapanınca biter
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };

    let started = chrono::Local::now();
    let clock = Instant::now();
    console::status(s!("Donanım, driver'lar ve hata kayıtları taranıyor (1 dakikayı bulabilir)...", "Scanning hardware, drivers and error logs (can take up to a minute)..."));
    let mut s = inventory::collect();
    console::status("");
    println!("{}", t!("Tarama bitti: {} aygıt, {} disk.", "Scan finished. Devices: {}, disks: {}.", s.devices.len(), s.disks.len()));

    let samples = if mode == Mode::Quick || stopped() { vec![] } else { measure(&mut s, mode, a.minutes) };

    let findings = rules::run(&s, &samples);
    println!("{}", text::render(&findings));
    let meta = Meta {
        mode: match mode {
            Mode::Full => s!("Tam check-up", "Full check-up"),
            Mode::Watch => s!("İzleme", "Monitoring"),
            Mode::Quick => s!("Hızlı tarama", "Quick scan"),
        },
        when: started.format(&format!("{} %H:%M", rules::date_format())).to_string(),
        minutes: (clock.elapsed().as_secs_f64() / 60.0).ceil(),
    };
    let page = html::render(&s, &findings, &samples, &meta);
    let safe: String = s.computer.name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let file = format!("Checkup_{safe}_{}.html", started.format("%Y-%m-%d_%H%M%S"));
    let saved = save(a.out, &file, &page);
    match &saved {
        Some(p) => println!("{}", t!("Rapor kaydedildi: {}", "Report saved: {}", p.display())),
        None => println!("{}", t!("Rapor hiçbir klasöre kaydedilemedi. --cikti ile yazılabilir bir klasör ver.", "The report could not be saved to any folder. Give a writable folder with --out.")),
    }
    if !a.quiet {
        match &saved {
            Some(p) => {
                println!("{}", t!("\nRaporu açmak için Enter'a bas, kapatmak için pencereyi kapat.", "\nPress Enter to open the report, or close this window."));
                if console::ask().is_some() {
                    // Explorer üzerinden: tarayıcı yönetici yetkisiyle açılmasın
                    let _ = std::process::Command::new("explorer.exe").arg(p).spawn();
                }
            }
            None => {
                console::ask();
            }
        }
    }
    if saved.is_some() { 0 } else { 1 }
}

fn save(out: Option<PathBuf>, file: &str, page: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from));
    let places = match out {
        Some(p) => vec![Some(p)],
        None => vec![console::desktop(), exe, Some(std::env::temp_dir())],
    };
    places.into_iter().flatten().map(|d| d.join(file)).find(|p| std::fs::write(p, page).is_ok())
}

fn measure(s: &mut Snapshot, mode: Mode, minutes: Option<f64>) -> Vec<Sample> {
    let m = Monitor::start(s.gpus.clone(), s.ram.total_mb);
    let limit = match mode {
        Mode::Full => Some(minutes.unwrap_or(3.0)),
        _ => minutes,
    };
    println!("{}", t!("\n\x1b[1mİzleme\x1b[0m  Bilgisayarı normal kullan; kasıyorsa kastığı işi yap.", "\n\x1b[1mMonitoring\x1b[0m  Use the computer as usual; if something makes it lag, do that."));
    println!("{}", t!("Kasma hissettiğin an Ctrl+F8'e bas. Erken bitirmek için bu pencerede Enter.", "Press Ctrl+F8 the moment you feel lag. Press Enter in this window to finish early."));
    let start = Instant::now();
    let total = limit.map(|l| Duration::from_secs_f64(l * 60.0));
    while total.is_none_or(|t| start.elapsed() < t) && !stopped() && !console::enter_pressed() {
        std::thread::sleep(Duration::from_millis(500));
        if let Some(x) = m.last() {
            console::status(&live(start.elapsed(), total, &x));
        }
    }
    println!();

    if mode == Mode::Full && !stopped() {
        println!("{}", t!("\n\x1b[1mTestler\x1b[0m  Yaklaşık 2 dakika. Fan sesinin artması normaldir. Durdurmak için Ctrl+C.", "\n\x1b[1mTests\x1b[0m  About 2 minutes. Louder fans are normal. Press Ctrl+C to stop."));
        m.phase(Phase::CpuTest);
        s.cpu_test = Some(stress::cpu(60, &mut |p| console::status(&t!("İşlemci  {}", "CPU      {}", bar(p)))));
        println!();
        if !stopped() {
            m.phase(Phase::RamTest);
            let free = super::monitor::free_ram_mb().unwrap_or(0.0) as u64;
            console::status(&format!("RAM      {}", bar(0.0)));
            s.ram_test = Some(stress::ram(free, &mut |p| console::status(&format!("RAM      {}", bar(p)))));
            println!();
        }
        m.phase(Phase::DiskTest);
        let n = s.disks.len();
        for (i, d) in s.disks.iter_mut().enumerate() {
            if stopped() {
                break;
            }
            console::status(&t!("Diskler  {}  {}", "Disks    {}  {}", bar(i as f64 / n as f64), d.model));
            d.test = disk::read_test(d.index, if d.kind == DiskKind::Hdd { 1 } else { 8 });
        }
        console::status(&t!("Diskler  {}", "Disks    {}", bar(1.0)));
        println!();
    }
    m.finish()
}

fn bar(p: f64) -> String {
    let n = (p.clamp(0.0, 1.0) * 20.0).round() as usize;
    format!("[{}{}] {}", "#".repeat(n), ".".repeat(20 - n), percent(p * 100.0))
}

fn live(at: Duration, total: Option<Duration>, x: &Sample) -> String {
    let mmss = |d: Duration| format!("{:02}:{:02}", d.as_secs() / 60, d.as_secs() % 60);
    let pct = |v: Option<f64>| v.map(|v| format!("{:<4}", percent(v))).unwrap_or_else(|| "?   ".into());
    let peak = |it: &mut dyn Iterator<Item = f64>| it.reduce(f64::max);
    let time = match total {
        Some(t) => format!("{} / {}", mmss(at.min(t)), mmss(t)),
        None => mmss(at),
    };
    let temp = peak(&mut x.gpus.iter().filter_map(|g| g.temp_c)).map(|t| format!("{}°C", num(t, 0))).unwrap_or_default();
    t!("{time}  İşlemci {} RAM {} Disk {} Ekran kartı {} {temp}", "{time}  CPU {} RAM {} Disk {} GPU {} {temp}",
        pct(x.cpu),
        pct(x.ram_used_pct),
        pct(peak(&mut x.disks.iter().map(|d| d.busy))),
        pct(peak(&mut x.gpus.iter().map(|g| g.load))),
    )
}
