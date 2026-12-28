# PC Check-up

### Find out why your PC lags. With proof.

[Türkçe](README.tr.md)

Stutters in games? Slow for no clear reason? PC Check-up examines your drivers, tests your hardware and catches the moment your PC lags. Then it gives you one plain report: **what is wrong, and the measurement behind it.**

### [⬇ Download for Windows](https://github.com/efeunshal-star/pc-checkup/releases/latest/download/pc-checkup.zip)

Free. Windows 10/11, 64-bit. No installation.

- **Answers, not just numbers.** "Windows is installed on a slow HDD" instead of a wall of graphs.
- **Catches lag as it happens.** Play or work as usual and press **Ctrl+F8** when it stutters.
- **Leaves your PC alone.** It changes no settings, installs no drivers and never goes online. The only thing it writes is its report.

![Sample report](docs/images/report.png)

*Sample report with made-up data.*

## How to use it

1. Extract the zip and double-click `pc-checkup.exe`.
2. Accept the administrator prompt. Disk health and error logs cannot be read without it.
3. Pick a mode. The report is saved to your desktop as a single HTML file.

| Mode | What it does | Time |
|---|---|---|
| **Full check-up** | Scan, 3 minutes of monitoring, then CPU, RAM and disk tests | 6-7 min |
| **Monitor mode** | Measures while you play or work. Press **Ctrl+F8** the moment it lags | Until you stop it |
| **Quick scan** | Drivers, hardware and error logs only | About 1 min |

The program opens in Turkish on a Turkish Windows and in English everywhere else. You can switch from the menu.

Windows may say "Windows protected your PC" because the program is not code-signed. Choose **More info > Run anyway**, or build it yourself from this source.

## What it checks

- **Drivers:** missing, broken or disabled ones. Devices without a name are identified from their hardware ID.
- **Disks:** health data (SMART), remaining life, temperature, bad sectors, speed and free space.
- **CPU:** a load test that verifies every calculation and detects throttling.
- **RAM:** amount, speed, single-channel setups, and a pattern test of free memory.
- **Graphics:** temperature, video memory, PCIe link, monitors running below their refresh rate or plugged into the motherboard.
- **Windows:** blue screens, hardware errors, disk timeouts and driver crashes from the last 30 days, with stop codes explained.
- **Laptop battery:** remaining capacity compared to new.
- **While monitoring:** CPU, RAM, disk, graphics card, driver latency and the connection to your router, once a second. When the system stutters, it records what hit its limit and which program was responsible.

Anything that cannot be read is reported as unreadable, never guessed.

## Command line

    pc-checkup.exe --full | --watch | --quick
                   --minutes N       monitoring time
                   --out FOLDER      where to save the report
                   --quiet           do not ask anything at the end
                   --lang en|tr

If you run it with a different administrator account, as is common on company computers, the report goes to the shared desktop (`C:\Users\Public\Desktop`) so the person at the screen can see it.

## Limits

- CPU temperature is not measured. That needs a kernel driver, which anti-cheat and antivirus software often block.
- There is no graphics load test. Use monitor mode while playing.
- The RAM test covers half of the free memory, up to 4 GB.
- Most USB enclosures do not pass on disk health data.
- Being offline, it can show how old a driver is but not whether a newer one exists.

The report contains disk serial numbers, program names and your computer's name. Look it over before sharing it.

## Building

    cargo build --release
    cargo test
    cargo run --example ornek_rapor -- en > sample.html

On Linux, install `gcc-mingw-w64-x86-64` and build with `--target x86_64-pc-windows-gnu`.

The diagnosis rules are in `src/rules/` and run on any system. The code that reads from Windows is in `src/win/`. Every message is written in both languages side by side. Code comments are in Turkish.

Every push is built, tested and run on a real Windows machine by GitHub Actions. Changing `version` in `Cargo.toml` publishes a new release.
