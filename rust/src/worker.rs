//! The Worker view: every agent, with a click to jump to it.
use crate::fellowship::{self, Card, Conflict};
use crate::herdr::{self, list, text};
use crate::needs::{self, Need};
use crate::{sessions, status};
use std::collections::HashMap;

pub struct Worker {
    pub pane: String,
    pub program: String,
    pub status: String,
    pub name: String,
    pub state: String,
    pub space: String,
    pub info: String,
    pub card: Card,
    /// Why this one waits on the person, if it does.
    pub needs: Option<Need>,
}

#[derive(Default)]
pub struct Board {
    pub workers: Vec<Worker>,
    pub clashes: Vec<Conflict>,
}

pub fn load() -> Result<Board, String> {
    let agents = herdr::agents()?;
    let workspaces = herdr::workspaces()?;
    let spaces: HashMap<&str, &str> = list(&workspaces["workspaces"]).iter().map(|w| (text(&w["workspace_id"]), text(&w["label"]))).collect();
    let seen: Vec<_> = list(&agents["agents"])
        .iter()
        .map(|a| (a, a["display_agent"].as_str().unwrap_or_else(|| text(&a["agent"])).to_string(), sessions::read(a)))
        .collect();
    let (cast, now) = (fellowship::members(), status::now());
    let clashes = fellowship::conflicts(&seen, now);
    // Every screen at once; a pane that just closed reads as empty.
    let waiting: Vec<Option<Need>> = std::thread::scope(|s| {
        let jobs: Vec<_> = seen
            .iter()
            .map(|(a, ..)| {
                s.spawn(move || {
                    let screen = herdr::screen_ansi(text(&a["pane_id"])).unwrap_or_default();
                    needs::of(text(&a["agent"]), text(&a["agent_status"]), &screen, fellowship::asking)
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().expect("screen")).collect()
    });
    let workers = seen
        .into_iter()
        .zip(waiting)
        .map(|((a, name, session), needs)| {
            let tokens = &a["tokens"];
            let status = text(&a["agent_status"]);
            let space = text(&a["workspace_id"]);
            Worker {
                pane: text(&a["pane_id"]).into(),
                program: text(&a["agent"]).into(),
                status: status.into(),
                name,
                state: tokens["status"].as_str().unwrap_or(status).into(),
                space: spaces.get(space).copied().unwrap_or(space).into(),
                info: [&a["agent"], &tokens["model"], &tokens["ctx"]].map(text).into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
                card: fellowship::card(a, session.as_ref(), fellowship::member_of(&cast, a), now),
                needs,
            }
        })
        .collect();
    Ok(Board { workers, clashes })
}
