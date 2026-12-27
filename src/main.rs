#[cfg(windows)]
fn main() {
    std::process::exit(pc_checkup::win::app::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("{}", pc_checkup::t!("Bu program Windows içindir.", "This program is for Windows."));
    std::process::exit(1);
}
