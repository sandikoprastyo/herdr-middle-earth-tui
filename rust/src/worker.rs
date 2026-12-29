//! The Worker view: every agent, with a click to jump to it.
use crate::herdr::{api, list, text};
use std::collections::HashMap;

pub struct Worker {
    pub pane: String,
    pub status: String,
    pub name: String,
    pub state: String,
    pub space: String,
    pub info: String,
    pub title: String,
}

/// Names and rare names of src/lore.ts, to offer "Siapa dia?" for a known character.
const HEROES: &[&str] = &[
    "Gandalf", "Gandalf the White", "Aragorn", "King Elessar", "Frodo", "Frodo Elf-friend", "Sam", "Samwise the Gardener",
    "Legolas", "Prince Legolas", "Gimli", "Gimli of Helm's Deep", "Sauron", "Annatar", "Boromir", "Merry", "Pippin", "Arwen",
    "Éowyn", "Théoden", "Éomer", "Bilbo", "Saruman", "Gollum", "Elrond", "Galadriel", "Faramir", "Treebeard",
];

pub fn is_hero(label: &str) -> bool {
    HEROES.iter().any(|name| label.ends_with(name))
}

pub fn load() -> Result<Vec<Worker>, String> {
    let agents = api(&["agent", "list"])?;
    let workspaces = api(&["workspace", "list"])?;
    let spaces: HashMap<&str, &str> = list(&workspaces["workspaces"]).iter().map(|w| (text(&w["workspace_id"]), text(&w["label"]))).collect();
    Ok(list(&agents["agents"])
        .iter()
        .map(|a| {
            let tokens = &a["tokens"];
            let status = text(&a["agent_status"]);
            let space = text(&a["workspace_id"]);
            Worker {
                pane: text(&a["pane_id"]).into(),
                status: status.into(),
                name: a["display_agent"].as_str().unwrap_or_else(|| text(&a["agent"])).into(),
                state: tokens["status"].as_str().unwrap_or(status).into(),
                space: spaces.get(space).copied().unwrap_or(space).into(),
                info: [&a["agent"], &tokens["model"], &tokens["ctx"]].map(text).into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
                title: a["terminal_title_stripped"].as_str().unwrap_or_else(|| text(&a["cwd"])).into(),
            }
        })
        .collect())
}
