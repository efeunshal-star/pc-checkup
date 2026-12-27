#[cfg(windows)]
fn main() {
    std::process::exit(pc_checkup::win::app::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Bu program Windows içindir.");
    std::process::exit(1);
}
