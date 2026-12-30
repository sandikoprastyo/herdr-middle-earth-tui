//! `menu` draws the rail; `menu --toggle` and `menu --ensure` open or close it;
//! `menu status` is Herdr's status line; `menu wiki <key>` is a page in its own tab;
//! `menu gandalf|review|daily|eye <note>` are the background jobs that answer a note;
//! `menu tasks` lists the open tracker tasks and `menu claude-status` is Claude Code's status line;
//! `menu report <json>` writes the note about a finished turn; `menu doctor` checks the setup;
//! `menu install` and `menu uninstall` set it all up or take it away.
#[macro_use]
mod text;
mod brain;
mod console;
mod data;
mod doctor;
mod eye;
mod fellowship;
mod font;
mod herdr;
mod install;
mod merge;
mod music;
mod needs;
mod notes;
mod proc;
mod report;
mod secrets;
mod sessions;
mod songs;
mod sources;
mod sprite;
mod status;
mod tasks;
mod time;
mod ui;
mod wiki;
mod work;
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
        Some(command @ ("install" | "uninstall")) => install::run(command == "uninstall", args),
        Some("tasks") => {
            tasks::print();
            Ok(())
        }
        Some("claude-status") => status::claude_line(),
        Some("report") => report::run(&args.next().unwrap_or_default()),
        Some("doctor") => {
            if !doctor::check() {
                std::process::exit(1);
            }
            Ok(())
        }
        Some("wiki") => {
            wiki::run(args.next(), args.next().as_deref() == Some("rare"));
            Ok(())
        }
        Some(job @ ("gandalf" | "review" | "daily" | "eye")) => {
            let Some(note) = args.next().map(std::path::PathBuf::from) else { std::process::exit(2) };
            match job {
                "gandalf" => notes::answer(&note),
                "review" => work::review(&note),
                "eye" => eye::review(&note),
                _ => work::daily(&note),
            }
            Ok(())
        }
        _ if install::not_installed() => install::welcome(),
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
