//! `menu` draws the rail; `menu --toggle` and `menu --ensure` open or close it;
//! `menu status` is Herdr's status line; `menu wiki <key>` is a page in its own tab.
#[macro_use]
mod text;
mod console;
mod data;
mod fellowship;
mod herdr;
mod music;
mod sessions;
mod status;
mod ui;
mod wiki;
mod worker;

fn main() {
    text::reload();
    let mut args = std::env::args().skip(1);
    let result = match args.next().as_deref() {
        Some("--toggle") => herdr::toggle(),
        Some("--ensure") => herdr::open_rail(),
        Some("status") => match args.next().as_deref() {
            Some("--usage") => status::refresh_usage(),
            _ => status::run(),
        },
        Some("wiki") => {
            wiki::run(args.next(), args.next().as_deref() == Some("rare"));
            Ok(())
        }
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
