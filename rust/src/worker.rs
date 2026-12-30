//! The Worker view: every agent, with a click to jump to it.
use crate::fellowship::{self, Card, Conflict};
use crate::herdr::{self, list, text};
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
    let workers = seen
        .into_iter()
        .map(|(a, name, session)| {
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
            }
        })
        .collect();
    Ok(Board { workers, clashes })
}
