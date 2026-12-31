//! What the board views read: pull/merge requests and issues through gh or glab (their own
//! login), tasks from Jira, ClickUp or Trello over HTTPS. Read only.
use crate::data;
use crate::herdr::{list, text};
use crate::proc;
use serde_json::Value;
use std::collections::HashMap;
use std::process::Command;
use std::time::Duration;

const LIMIT: usize = 100;
const CLOSED_SHOWN: usize = 15;
const MAX_PAGES: usize = 5;

#[derive(Debug, Default, Clone)]
pub struct Fail {
    pub message: String,
    pub setup: bool,
    pub offline: bool,
}

impl From<String> for Fail {
    fn from(message: String) -> Self {
        Fail { message, ..Fail::default() }
    }
}

impl From<&str> for Fail {
    fn from(message: &str) -> Self {
        Fail::from(message.to_string())
    }
}

fn setup(message: &str) -> Fail {
    Fail { message: message.into(), setup: true, offline: false }
}

/// Both at once; the first failure wins.
fn both<A: Send, B>(a: impl FnOnce() -> Result<A, Fail> + Send, b: impl FnOnce() -> Result<B, Fail>) -> Result<(A, B), Fail> {
    std::thread::scope(|s| {
        let a = s.spawn(a);
        let b = b();
        Ok((a.join().map_err(|_| Fail::from("panic"))??, b?))
    })
}

fn cli(program: &str, args: &[&str], login: &str) -> Result<String, Fail> {
    let mut command = proc::command(program);
    command.args(args).env("GH_PROMPT_DISABLED", "1");
    let out = proc::output(&mut command, b"", Duration::from_secs(30)).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => Fail::from(t!("error.notInstalled", command = program)),
        _ => Fail::from(t!("error.commandFailed", command = program, why = error)),
    })?;
    if out.ok {
        return Ok(out.stdout);
    }
    let why = out.stderr;
    let lower = why.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if out.timed_out || has(&["no such host", "dial tcp", "timeout", "etimedout", "error connecting"]) {
        return Err(Fail { message: t!("error.unreachable").into(), setup: false, offline: true });
    }
    if has(&["401", "not logged", "auth login", "authentication", "gh_token"]) {
        return Err(t!("error.login", hint = login).into());
    }
    Err(t!("error.commandFailed", command = program, why = why.trim().rsplit('\n').next().unwrap_or("")).into())
}

fn json_of(program: &str, args: &[&str], login: &str) -> Result<Value, Fail> {
    serde_json::from_str(&cli(program, args, login)?).map_err(|e| t!("error.commandFailed", command = program, why = e).into())
}

#[derive(Debug, Default, Clone)]
pub struct Item {
    /// Short reference such as "repo#12".
    pub id: String,
    pub title: String,
    pub url: String,
    pub state: String,
    pub draft: bool,
    pub project: String,
}

pub struct Waiting {
    pub kind: String,
    pub title: String,
    pub url: String,
    pub project: String,
}

/// One entry per URL, in first-seen order.
fn unique(lists: Vec<Vec<Item>>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    for item in lists.into_iter().flatten() {
        match out.iter_mut().find(|o| o.url == item.url) {
            Some(seen) => *seen = item,
            None => out.push(item),
        }
    }
    out
}

#[derive(Clone)]
pub enum Forge {
    Github,
    Gitlab(String),
}

pub fn forge(choice: &str) -> Result<Forge, Fail> {
    match choice {
        "gh" => Ok(Forge::Github),
        "glab" => Ok(Forge::Gitlab(data::config().gitlab_host)),
        _ => Err(setup(t!("error.noForge"))),
    }
}

impl Forge {
    pub fn pull(&self) -> &'static str {
        match self {
            Forge::Github => "PR",
            Forge::Gitlab(_) => "MR",
        }
    }

    fn gitlab(host: &str, endpoint: &str) -> Result<Value, Fail> {
        let mut args = vec!["api"];
        let mut login = "glab auth login".to_string();
        if !host.is_empty() {
            args.extend(["--hostname", host]);
            login = format!("{login} --hostname {host}");
        }
        args.push(endpoint);
        json_of("glab", &args, &login)
    }

    fn gitlab_list(host: &str, kind: &str, query: &str, scopes: &[&str]) -> Result<Vec<Item>, Fail> {
        let one = |scope: &str| -> Result<Vec<Item>, Fail> {
            let reply = Self::gitlab(host, &format!("{kind}?scope={scope}&{query}"))?;
            Ok(list(&reply)
                .iter()
                .map(|m| Item {
                    id: m["references"]["full"].as_str().and_then(|f| f.rsplit('/').next()).map_or_else(|| format!("#{}", m["iid"]), String::from),
                    title: text(&m["title"]).into(),
                    url: text(&m["web_url"]).into(),
                    draft: m["draft"].as_bool().unwrap_or(false),
                    state: text(&m["state"]).into(),
                    project: String::new(),
                })
                .collect())
        };
        match scopes {
            [a, b] => both(|| one(a), || one(b)).map(|(a, b)| unique(vec![a, b])),
            _ => Ok(unique(scopes.iter().map(|s| one(s)).collect::<Result<_, _>>()?)),
        }
    }

    fn github_search(kind: &str, extra: &[&str]) -> Result<Vec<Item>, Fail> {
        let fields = if kind == "prs" { "number,title,url,repository,state,labels,isDraft" } else { "number,title,url,repository,state,labels" };
        let mut args = vec!["search", kind];
        args.extend(extra);
        args.extend(["--json", fields]);
        let reply = json_of("gh", &args, "gh auth login")?;
        Ok(list(&reply)
            .iter()
            .map(|i| {
                let project = text(&i["repository"]["name"]);
                Item {
                    id: format!("{project}#{}", i["number"]),
                    title: text(&i["title"]).into(),
                    url: text(&i["url"]).into(),
                    draft: i["isDraft"].as_bool().unwrap_or(false),
                    state: text(&i["state"]).into(),
                    project: project.into(),
                }
            })
            .collect())
    }

    fn github_mine(kind: &str, extra: &[&str]) -> Result<Vec<Item>, Fail> {
        let one = |who: &'static str| {
            let mut args = vec![who];
            args.extend(extra);
            Self::github_search(kind, &args)
        };
        both(|| one("--author=@me"), || one("--assignee=@me")).map(|(a, b)| unique(vec![a, b]))
    }

    pub fn check(&self) -> Result<String, Fail> {
        match self {
            Forge::Github => Ok(cli("gh", &["api", "user", "--jq", ".login"], "gh auth login")?.trim().into()),
            Forge::Gitlab(host) => Ok(text(&Self::gitlab(host, "user")?["username"]).into()),
        }
    }

    pub fn pulls(&self) -> Result<Vec<Item>, Fail> {
        match self {
            Forge::Github => Self::github_mine("prs", &["--state=open", &format!("--limit={LIMIT}")]),
            Forge::Gitlab(host) => {
                Self::gitlab_list(host, "merge_requests", &format!("state=opened&order_by=updated_at&per_page={LIMIT}"), &["assigned_to_me", "created_by_me"])
            }
        }
    }

    /// Open issues, or the most recently closed ones.
    pub fn issues(&self, closed: bool) -> Result<Vec<Item>, Fail> {
        let limit = if closed { CLOSED_SHOWN } else { LIMIT };
        match self {
            Forge::Github => Self::github_mine("issues", &[if closed { "--state=closed" } else { "--state=open" }, &format!("--limit={limit}"), "--sort=updated"]),
            Forge::Gitlab(host) => {
                let state = if closed { "closed" } else { "opened" };
                Self::gitlab_list(host, "issues", &format!("state={state}&order_by=updated_at&per_page={limit}"), &["assigned_to_me", "created_by_me"])
            }
        }
    }

    /// `since` is an ISO time in UTC.
    pub fn created_since(&self, since: &str) -> Result<Vec<Item>, Fail> {
        match self {
            Forge::Github => Self::github_search("prs", &["--author=@me", &format!("--created=>={}Z", &since[..19]), &format!("--limit={LIMIT}")]),
            Forge::Gitlab(host) => Self::gitlab_list(host, "merge_requests", &format!("state=all&created_after={since}&per_page={LIMIT}"), &["created_by_me"]),
        }
    }

    pub fn waiting(&self) -> Result<Vec<Waiting>, Fail> {
        match self {
            Forge::Github => Ok(Self::github_search("prs", &["--review-requested=@me", "--state=open", &format!("--limit={LIMIT}")])?
                .into_iter()
                .map(|p| Waiting { kind: "review_requested".into(), title: p.title, url: p.url, project: p.project })
                .collect()),
            Forge::Gitlab(host) => {
                let reply = Self::gitlab(host, &format!("todos?state=pending&per_page={LIMIT}"))?;
                Ok(list(&reply)
                    .iter()
                    .map(|t| Waiting {
                        kind: text(&t["action_name"]).into(),
                        title: t["target"]["title"].as_str().unwrap_or_else(|| text(&t["body"])).into(),
                        url: text(&t["target_url"]).into(),
                        project: text(&t["project"]["path"]).into(),
                    })
                    .collect())
            }
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Task {
    /// The ticket key, or ClickUp's custom or internal id.
    pub id: String,
    pub description: String,
    pub name: String,
    pub url: String,
    pub list: String,
    pub priority: String,
    pub status: String,
    pub kind: String,
    pub order: f64,
    pub due: Option<i64>,
    pub done: Option<i64>,
    pub updated: Option<i64>,
}

impl Task {
    pub fn finished(&self) -> bool {
        self.kind == "done" || self.kind == "closed"
    }
}

/// GET over curl.exe (Windows TLS). URL and token travel on stdin, never on the command line.
fn get(url: &str, authorization: &str, unreachable: Fail) -> Result<(u16, Value), Fail> {
    let quote = |s: &str| format!("\"{}\"", s.replace(['\r', '\n'], "").replace('\\', "\\\\").replace('"', "\\\""));
    let config = format!(
        "url = {}\nheader = {}\nheader = \"Accept: application/json\"\ngloboff\nlocation\nproto = \"=https\"\nmax-time = 20\nsilent\nwrite-out = \"\\n%{{http_code}}\"\n",
        quote(url),
        quote(&format!("Authorization: {authorization}")),
    );
    let out = proc::output(&mut curl(), config.as_bytes(), Duration::from_secs(25)).map_err(|_| unreachable.clone())?;
    let Some((body, code)) = out.stdout.rsplit_once('\n').filter(|_| out.ok) else { return Err(unreachable) };
    Ok((code.trim().parse().unwrap_or(0), serde_json::from_str(body).unwrap_or(Value::Null)))
}

/// Windows' own curl, reading its settings from stdin. "-q" must come first: without it a
/// .curlrc could log the token or turn certificate checks off.
fn curl() -> Command {
    let path = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\curl.exe");
    let mut command = Command::new(path);
    command.args(["-q", "--config", "-"]);
    command
}

struct Jira {
    base: String,
    cloud: bool,
    authorization: String,
}

pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

fn jira() -> Result<Jira, Fail> {
    let config = data::config();
    let base = config.jira_url.trim_end_matches('/').to_string();
    if base.is_empty() {
        return Err(setup(t!("jira.noUrl")));
    }
    // The token travels in a header, so never send it over plain HTTP.
    if !base.to_lowercase().starts_with("https://") {
        return Err(setup(t!("jira.https")));
    }
    let token = data::secret("JIRA_API_TOKEN").ok_or_else(|| Fail::from(t!("jira.noToken", file = data::env_file().display())))?;
    let cloud = !config.jira_email.is_empty();
    let authorization = if cloud { format!("Basic {}", base64(format!("{}:{token}", config.jira_email).as_bytes())) } else { format!("Bearer {token}") };
    Ok(Jira { base, cloud, authorization })
}

impl Jira {
    fn get(&self, endpoint: &str) -> Result<Value, Fail> {
        let unreachable = Fail { message: t!("jira.unreachable").into(), setup: false, offline: true };
        match get(&format!("{}{endpoint}", self.base), &self.authorization, unreachable)? {
            (code @ (401 | 403), _) => Err(t!("jira.denied", status = code, file = data::env_file().display()).into()),
            (200..300, reply) => Ok(reply),
            (code, _) => Err(t!("jira.failed", status = code).into()),
        }
    }
}

fn url_encode(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn jira_task(base: &str, issue: &Value) -> Task {
    let fields = &issue["fields"];
    let key = text(&issue["key"]);
    let time = |v: &Value| v.as_str().and_then(crate::time::parse_ms);
    Task {
        id: key.into(),
        // Not asked for: a board has no use for it.
        description: String::new(),
        name: format!("{key} {}", text(&fields["summary"])),
        url: format!("{base}/browse/{key}"),
        list: text(&fields["project"]["name"]).into(),
        priority: text(&fields["priority"]["name"]).into(),
        status: text(&fields["status"]["name"]).into(),
        kind: match text(&fields["status"]["statusCategory"]["key"]) {
            "new" => "open",
            "done" => "done",
            _ => "custom",
        }
        .into(),
        order: 0.0,
        due: time(&fields["duedate"]),
        done: time(&fields["resolutiondate"]),
        updated: time(&fields["updated"]),
    }
}

fn jira_tasks() -> Result<Vec<Task>, Fail> {
    let jira = jira()?;
    // Finished work older than this never reaches the board.
    let jql = "assignee = currentUser() AND (statusCategory != Done OR resolved >= -30d) ORDER BY updated DESC";
    let query = format!("jql={}&fields=summary,status,priority,project,duedate,resolutiondate,updated&maxResults=100", url_encode(jql));
    let mut issues: Vec<Value> = Vec::new();
    let mut cursor = String::new();
    for _ in 0..MAX_PAGES {
        // Cloud pages by token; Server still pages by offset.
        let reply = if jira.cloud {
            jira.get(&format!("/rest/api/3/search/jql?{query}{cursor}"))?
        } else {
            jira.get(&format!("/rest/api/2/search?{query}&startAt={}", issues.len()))?
        };
        let page = list(&reply["issues"]);
        issues.extend_from_slice(page);
        if jira.cloud {
            let Some(token) = reply["nextPageToken"].as_str().filter(|t| !t.is_empty()) else { break };
            cursor = format!("&nextPageToken={}", url_encode(token));
        } else if page.is_empty() || issues.len() as u64 >= reply["total"].as_u64().unwrap_or(0) {
            break;
        }
    }
    Ok(issues.iter().map(|i| jira_task(&jira.base, i)).collect())
}

fn clickup_token() -> Result<String, Fail> {
    data::secret("CLICKUP_API_KEY")
        .filter(|t| t.starts_with("pk_"))
        .ok_or_else(|| t!("clickup.noToken", file = data::env_file().display()).into())
}

fn clickup_get(endpoint: &str, key: &str) -> Result<Value, Fail> {
    match get(&format!("https://api.clickup.com/api/v2{endpoint}"), key, t!("clickup.unreachable").into())? {
        (401, _) => Err(t!("clickup.denied", file = data::env_file().display()).into()),
        (200..300, reply) => Ok(reply),
        (code, _) => Err(t!("clickup.failed", status = code).into()),
    }
}

fn clickup_task(t: &Value) -> Task {
    // ClickUp sends numbers as strings.
    let number = |v: &Value| v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64());
    let time = |v: &Value| number(v).map(|n| n as i64);
    let first = |keys: [&str; 2]| keys.iter().map(|key| text(&t[*key])).find(|v| !v.is_empty()).unwrap_or("").to_string();
    Task {
        id: first(["custom_id", "id"]),
        description: first(["text_content", "description"]),
        name: text(&t["name"]).into(),
        url: text(&t["url"]).into(),
        list: text(&t["list"]["name"]).into(),
        priority: text(&t["priority"]["priority"]).into(),
        status: text(&t["status"]["status"]).into(),
        kind: text(&t["status"]["type"]).into(),
        order: number(&t["status"]["orderindex"]).unwrap_or(0.0),
        due: time(&t["due_date"]),
        done: time(&t["date_done"]).or_else(|| time(&t["date_closed"])),
        updated: time(&t["date_updated"]),
    }
}

fn clickup_tasks() -> Result<Vec<Task>, Fail> {
    let key = clickup_token()?;
    let (user, teams) = both(|| clickup_get("/user", &key), || clickup_get("/team", &key))?;
    let user = user["user"]["id"].to_string();
    std::thread::scope(|s| {
        let jobs: Vec<_> = list(&teams["teams"])
            .iter()
            .map(|team| {
                let (user, key) = (&user, &key);
                s.spawn(move || -> Result<Vec<Task>, Fail> {
                    let mut tasks = Vec::new();
                    for page in 0..MAX_PAGES {
                        let team = text(&team["id"]);
                        let reply = clickup_get(&format!("/team/{team}/task?assignees[]={user}&subtasks=true&include_closed=true&order_by=updated&page={page}"), key)?;
                        tasks.extend(list(&reply["tasks"]).iter().map(clickup_task));
                        if reply["last_page"].as_bool() != Some(false) {
                            break;
                        }
                    }
                    Ok(tasks)
                })
            })
            .collect();
        let mut all = Vec::new();
        for job in jobs {
            all.extend(job.join().map_err(|_| Fail::from("panic"))??);
        }
        Ok(all)
    })
}

/// The key and token travel as a header, never in the address.
fn trello_authorization() -> Result<String, Fail> {
    let secret = |name: &str| data::secret(name).ok_or_else(|| Fail::from(t!("trello.noToken", file = data::env_file().display())));
    Ok(format!("OAuth oauth_consumer_key=\"{}\", oauth_token=\"{}\"", secret("TRELLO_API_KEY")?, secret("TRELLO_TOKEN")?))
}

fn trello_get(endpoint: &str, authorization: &str) -> Result<Value, Fail> {
    match get(&format!("https://api.trello.com/1{endpoint}"), authorization, t!("trello.unreachable").into())? {
        (401, _) => Err(t!("trello.denied", file = data::env_file().display()).into()),
        (200..300, reply) => Ok(reply),
        (code, _) => Err(t!("trello.failed", status = code).into()),
    }
}

/// Cards as tasks, newest activity first. Trello has no workflow states: the list a card is in is
/// its status, and it is done when its due date is ticked or the list is named so.
fn trello_board(boards: &Value, cards: &Value) -> Vec<Task> {
    // List id -> (board, list, place on the board).
    let lists: HashMap<&str, (&str, &str, usize)> = list(boards)
        .iter()
        .flat_map(|board| list(&board["lists"]).iter().enumerate().map(move |(at, l)| (text(&l["id"]), (text(&board["name"]), text(&l["name"]), at))))
        .collect();
    let time = |v: &Value| v.as_str().and_then(crate::time::parse_ms);
    let mut tasks: Vec<Task> = list(cards)
        .iter()
        .filter_map(|card| {
            // A card of a closed board has no list here.
            let &(board, column, at) = lists.get(text(&card["idList"]))?;
            let name = column.to_lowercase();
            let done = card["dueComplete"].as_bool() == Some(true) || ["done", "selesai", "complete"].iter().any(|w| name.starts_with(w));
            let updated = time(&card["dateLastActivity"]);
            Some(Task {
                id: text(&card["shortLink"]).into(),
                description: text(&card["desc"]).into(),
                name: text(&card["name"]).into(),
                url: text(&card["url"]).into(),
                list: board.into(),
                priority: String::new(),
                status: column.into(),
                kind: if done { "done" } else if at == 0 { "open" } else { "custom" }.into(),
                order: at as f64,
                due: time(&card["due"]),
                done: updated.filter(|_| done),
                updated,
            })
        })
        .collect();
    tasks.sort_by_key(|t| std::cmp::Reverse(t.updated));
    tasks
}

fn trello_tasks() -> Result<Vec<Task>, Fail> {
    let key = trello_authorization()?;
    let (boards, cards) = both(
        || trello_get("/members/me/boards?filter=open&fields=name&lists=open", &key),
        || trello_get("/members/me/cards?filter=visible&fields=name,desc,shortLink,url,idList,due,dueComplete,dateLastActivity", &key),
    )?;
    Ok(trello_board(&boards, &cards))
}

#[derive(Clone, Copy)]
pub enum Tracker {
    Jira,
    Clickup,
    Trello,
}

impl Tracker {
    pub fn named(choice: &str) -> Option<Tracker> {
        match choice {
            "jira" => Some(Tracker::Jira),
            "clickup" => Some(Tracker::Clickup),
            "trello" => Some(Tracker::Trello),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tracker::Jira => "Jira",
            Tracker::Clickup => "ClickUp",
            Tracker::Trello => "Trello",
        }
    }

    pub fn tasks(self) -> Result<Vec<Task>, Fail> {
        match self {
            Tracker::Jira => jira_tasks(),
            Tracker::Clickup => clickup_tasks(),
            Tracker::Trello => trello_tasks(),
        }
    }

    pub fn whoami(self) -> Result<String, Fail> {
        match self {
            Tracker::Jira => {
                let jira = jira()?;
                Ok(text(&jira.get(&format!("/rest/api/{}/myself", if jira.cloud { 3 } else { 2 }))?["displayName"]).into())
            }
            Tracker::Clickup => Ok(text(&clickup_get("/user", &clickup_token()?)?["user"]["username"]).into()),
            Tracker::Trello => Ok(text(&trello_get("/members/me?fields=username", &trello_authorization()?)?["username"]).into()),
        }
    }
}

/// `None` when the person chose not to use one.
pub fn tracker() -> Result<Option<Tracker>, Fail> {
    let choice = data::config().kanban;
    if choice == "none" {
        return Ok(None);
    }
    Tracker::named(&choice).map(Some).ok_or_else(|| setup(t!("error.noKanban")))
}

/// (status, tasks) in workflow order: open first, done and closed last and cut to the newest few.
pub fn board(tasks: Vec<Task>) -> Vec<(String, Vec<Task>)> {
    let mut columns: Vec<(String, Vec<Task>)> = Vec::new();
    for task in tasks {
        let name = task.status.to_uppercase();
        match columns.iter_mut().find(|c| c.0 == name) {
            Some(column) => column.1.push(task),
            None => columns.push((name, vec![task])),
        }
    }
    // A column is a finished one only when all in it is: one ticked Trello card does not make its
    // list Done.
    let place = |tasks: &[Task]| {
        let first = tasks.iter().find(|t| !t.finished()).unwrap_or(&tasks[0]);
        let base = if first.finished() { 1000.0 } else if first.kind == "open" { 0.0 } else { 500.0 };
        base + first.order
    };
    columns.sort_by(|a, b| place(&a.1).total_cmp(&place(&b.1)));
    for (_, tasks) in &mut columns {
        if tasks.iter().all(Task::finished) {
            tasks.truncate(10);
        }
    }
    columns
}

#[cfg(test)]
mod curl_tests {
    use super::*;

    #[test]
    fn trello_lists_become_columns_in_board_order() {
        let boards = serde_json::json!([{ "name": "App", "lists": [{ "id": "a", "name": "To Do" }, { "id": "b", "name": "Doing" }, { "id": "c", "name": "Selesai" }] }]);
        let card = |name: &str, list: &str, ticked: bool| serde_json::json!({ "name": name, "idList": list, "dueComplete": ticked, "dateLastActivity": "2026-12-01T00:00:00.000Z" });
        let cards = serde_json::json!([card("shipped", "c", false), card("new", "a", false), card("now", "b", false), card("ticked", "b", true), card("closed board", "z", false)]);
        let tasks = trello_board(&boards, &cards);
        let done: Vec<_> = tasks.iter().filter(|t| t.finished()).map(|t| t.name.as_str()).collect();
        assert_eq!(done, ["shipped", "ticked"]);
        assert!(tasks.iter().filter(|t| t.finished()).all(|t| t.done.is_some()));
        let columns: Vec<String> = board(tasks.into_iter().filter(|t| !t.finished()).collect()).into_iter().map(|c| c.0).collect();
        assert_eq!(columns, ["TO DO", "DOING"]);
    }

    #[test]
    fn one_ticked_card_does_not_finish_its_list() {
        let boards = serde_json::json!([{ "name": "App", "lists": [{ "id": "a", "name": "To Do" }, { "id": "b", "name": "Doing" }, { "id": "c", "name": "Later" }] }]);
        let card = |i: usize, list: &str, ticked: bool| serde_json::json!({ "name": format!("c{i}"), "idList": list, "dueComplete": ticked, "dateLastActivity": format!("2026-12-{:02}T00:00:00.000Z", 28 - i) });
        // The ticked card is the newest, so it comes first.
        let cards: Vec<_> = (0..13).map(|i| card(i, "b", i == 0)).chain([card(20, "c", false)]).collect();
        let columns = board(trello_board(&boards, &serde_json::json!(cards)));
        let seen: Vec<_> = columns.iter().map(|(name, tasks)| (name.as_str(), tasks.len())).collect();
        assert_eq!(seen, [("DOING", 13), ("LATER", 1)]);
    }

    #[test]
    fn ignores_a_personal_curlrc() {
        let home = std::env::temp_dir().join(format!("hme-curl-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let trace = home.join("trace.txt");
        std::fs::write(home.join(".curlrc"), format!("trace-ascii = \"{}\"\n", trace.display().to_string().replace('\\', "/"))).unwrap();
        // Nothing listens on port 9, so no request leaves this machine.
        let config = b"url = \"https://127.0.0.1:9/\"\nmax-time = 3\nsilent\n";
        proc::output(curl().env("CURL_HOME", &home), config, Duration::from_secs(10)).unwrap();
        assert!(!trace.exists(), "the .curlrc was read");
        std::fs::remove_dir_all(home).unwrap();
    }
}
