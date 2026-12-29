//! `menu` draws the rail; `menu --toggle` and `menu --ensure` open or close it.
mod console;
mod herdr;
mod ui;
mod worker;

fn main() {
    let result = match std::env::args().nth(1).as_deref() {
        Some("--toggle") => herdr::toggle(),
        Some("--ensure") => herdr::open_rail(),
        _ => {
            ui::run();
            Ok(())
        }
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
