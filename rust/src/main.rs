//! `hme-tui` draws the rail; `hme-tui --toggle` and `hme-tui --ensure` open or close it;
//! `hme-tui status` is Herdr's status line; `hme-tui wiki <key>` is a page in its own tab;
//! `hme-tui gandalf|review|daily|eye <note>` are the background jobs that answer a note;
//! `hme-tui tasks` lists the open tracker tasks and `hme-tui claude-status` is Claude Code's status line;
//! `hme-tui report <json>` writes the note about a finished turn; `hme-tui doctor` checks the setup;
//! `hme-tui install` and `hme-tui uninstall` set it all up or take it away;
//! `hme-tui apply-update <exe>` installs a release the menu downloaded and verified;
//! `hme-tui faramir <kind>` starts the researcher with his tools and folders locked.
//! `hme-tui pet` is the buddy's own little window over the terminal.
#[macro_use]
mod text;
mod brain;
mod console;
mod data;
mod doctor;
mod eye;
mod faramir;
mod fellowship;
mod figcraft;
mod font;
mod herdr;
mod install;
mod merge;
mod music;
mod needs;
mod notes;
mod pet;
mod petart;
mod petfloor;
mod petmove;
mod proc;
mod report;
mod screen;
mod secrets;
mod sessions;
mod songs;
mod sources;
mod sprite;
mod status;
mod tasks;
mod time;
mod ui;
mod update;
mod voice;
mod width;
mod wiki;
mod wizard;
mod work;
mod worker;

fn main() {
    // The relays of a brain call, before anything that reads files: see `proc::output_apart`.
    let mut relay = std::env::args_os().skip(1);
    match relay.next().as_deref().and_then(std::ffi::OsStr::to_str) {
        Some(proc::APART) => std::process::exit(i32::from(proc::apart(relay).is_err())),
        Some(proc::APART_RUN) => return proc::apart_run(relay),
        _ => {}
    }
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
        Some("faramir") => faramir::run(args),
        Some("apply-update") => update::apply(std::path::Path::new(&args.next().unwrap_or_default())),
        Some("tasks") => {
            tasks::print();
            Ok(())
        }
        Some("claude-status") => status::claude_line(),
        Some("pet") => match args.next().as_deref() {
            Some("--voices") => voice::audition(&args.next().map_or_else(voice::dir, Into::into)),
            Some("--frames") => pet::frames(args.next().as_deref().unwrap_or("."), args.next().and_then(|height| height.parse().ok()).unwrap_or(112)),
            _ => pet::run(),
        },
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
            notes::hold(&note, std::time::Duration::from_secs(60));
            match job {
                "gandalf" => notes::answer(&note),
                "review" => work::review(&note),
                "eye" => eye::review(&note),
                _ => work::daily(&note),
            }
            Ok(())
        }
        // Opening the menu for `--help` or a typo would leave a screen no key closes.
        Some(other) => Err(t!("cli.unknown", argument = other)),
        None if install::not_installed() => install::welcome(),
        None => {
            ui::run();
            Ok(())
        }
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
