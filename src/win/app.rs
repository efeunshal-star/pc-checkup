use super::monitor::Monitor;
use super::*;
use crate::model::*;
use crate::report::{Meta, html, text};
use crate::rules::{self, num};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

const HELP: &str = "\
PC Check-up

  pc-checkup.exe                 Menüyü açar
  pc-checkup.exe --tam           Tam check-up: tarama, izleme ve testler
  pc-checkup.exe --izle          İzleme modu: Enter'a basana kadar ölçer
  pc-checkup.exe --hizli         Yalnızca tarama, izleme ve test yok

  --dakika N       İzleme süresi (tam check-up'ta varsayılan 3)
  --cikti KLASOR   Raporu masaüstü yerine buraya kaydeder
  --sessiz         Sonunda soru sormadan kapanır";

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
            "--tam" => a.mode = Some(Mode::Full),
            "--izle" => a.mode = Some(Mode::Watch),
            "--hizli" => a.mode = Some(Mode::Quick),
            "--dakika" => {
                let v = it.next().and_then(|v| v.replace(',', ".").parse::<f64>().ok()).filter(|v| *v > 0.0 && *v <= 1440.0);
                a.minutes = Some(v.ok_or("--dakika 0 ile 1440 arasında bir sayı ister")?);
            }
            "--cikti" => a.out = Some(it.next().ok_or("--cikti bir klasör ister")?.into()),
            "--sessiz" => a.quiet = true,
            "--yardim" | "--help" | "-h" | "/?" => return Err(String::new()),
            _ => return Err(format!("Bilinmeyen seçenek: {x}")),
        }
    }
    Ok(a)
}

fn menu() -> Option<Mode> {
    println!("\x1b[1mPC CHECK-UP\x1b[0m");
    println!("Hiçbir ayarı değiştirmez, internete bağlanmaz.\n");
    println!("  1  Tam check-up   Tarama, 3 dakika izleme, işlemci/RAM/disk testi. Yaklaşık 6-7 dakika.");
    println!("  2  İzleme modu    Sen oynarken ya da çalışırken ölçer, kasma anını yakalar.");
    println!("  3  Hızlı tarama   Yalnızca driver, donanım ve hata kayıtları. Yaklaşık 1 dakika.\n");
    loop {
        console::status("Seçimin (Enter = 1): ");
        match console::ask()?.as_str() {
            "" | "1" => return Some(Mode::Full),
            "2" => return Some(Mode::Watch),
            "3" => return Some(Mode::Quick),
            _ => println!("1, 2 ya da 3 yaz."),
        }
    }
}

pub fn run() -> i32 {
    console::setup();
    let a = match args() {
        Ok(a) => a,
        Err(e) => {
            println!("{}{HELP}", if e.is_empty() { String::new() } else { format!("{e}\n\n") });
            return if e.is_empty() { 0 } else { 2 };
        }
    };
    let Some(mode) = a.mode.or_else(menu) else { return 2 };
    // Yalnızca program açıkken bilgisayar kendiliğinden uyumasın; kapanınca biter
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };

    let started = chrono::Local::now();
    let clock = Instant::now();
    console::status("Donanım, driver'lar ve hata kayıtları taranıyor (1 dakikayı bulabilir)...");
    let mut s = inventory::collect();
    console::status("");
    println!("Tarama bitti: {} aygıt, {} disk.", s.devices.len(), s.disks.len());

    let samples = if mode == Mode::Quick || stopped() { vec![] } else { measure(&mut s, mode, a.minutes) };

    let findings = rules::run(&s, &samples);
    println!("{}", text::render(&findings));
    let meta = Meta {
        mode: match mode {
            Mode::Full => "Tam check-up",
            Mode::Watch => "İzleme",
            Mode::Quick => "Hızlı tarama",
        },
        when: started.format("%d.%m.%Y %H:%M").to_string(),
        minutes: (clock.elapsed().as_secs_f64() / 60.0).ceil(),
    };
    let page = html::render(&s, &findings, &samples, &meta);
    let safe: String = s.computer.name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let file = format!("Checkup_{safe}_{}.html", started.format("%Y-%m-%d_%H%M%S"));
    let saved = save(a.out, &file, &page);
    match &saved {
        Some(p) => println!("Rapor kaydedildi: {}", p.display()),
        None => println!("Rapor hiçbir klasöre kaydedilemedi. --cikti ile yazılabilir bir klasör ver."),
    }
    if !a.quiet {
        match &saved {
            Some(p) => {
                println!("\nRaporu açmak için Enter'a bas, kapatmak için pencereyi kapat.");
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
    println!("\n\x1b[1mİzleme\x1b[0m  Bilgisayarı normal kullan; kasıyorsa kastığı işi yap.");
    println!("Kasma hissettiğin an Ctrl+F8'e bas. Erken bitirmek için bu pencerede Enter.");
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
        println!("\n\x1b[1mTestler\x1b[0m  Yaklaşık 2 dakika. Fan sesinin artması normaldir. Durdurmak için Ctrl+C.");
        m.phase(Phase::CpuTest);
        s.cpu_test = Some(stress::cpu(60, &mut |p| console::status(&format!("İşlemci  {}", bar(p)))));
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
            console::status(&format!("Diskler  {}  {}", bar(i as f64 / n as f64), d.model));
            d.test = disk::read_test(d.index);
        }
        console::status(&format!("Diskler  {}", bar(1.0)));
        println!();
    }
    m.finish()
}

fn bar(p: f64) -> String {
    let n = (p.clamp(0.0, 1.0) * 20.0).round() as usize;
    format!("[{}{}] %{}", "#".repeat(n), ".".repeat(20 - n), num(p * 100.0, 0))
}

fn live(at: Duration, total: Option<Duration>, x: &Sample) -> String {
    let mmss = |d: Duration| format!("{:02}:{:02}", d.as_secs() / 60, d.as_secs() % 60);
    let pct = |v: Option<f64>| v.map(|v| format!("%{:<3}", num(v, 0))).unwrap_or_else(|| "?   ".into());
    let peak = |it: &mut dyn Iterator<Item = f64>| it.reduce(f64::max);
    let time = match total {
        Some(t) => format!("{} / {}", mmss(at.min(t)), mmss(t)),
        None => mmss(at),
    };
    let temp = peak(&mut x.gpus.iter().filter_map(|g| g.temp_c)).map(|t| format!("{}°C", num(t, 0))).unwrap_or_default();
    format!(
        "{time}  İşlemci {} RAM {} Disk {} Ekran kartı {} {temp}",
        pct(x.cpu),
        pct(x.ram_used_pct),
        pct(peak(&mut x.disks.iter().map(|d| d.busy))),
        pct(peak(&mut x.gpus.iter().map(|g| g.load))),
    )
}
