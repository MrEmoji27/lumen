//! lumen-agent: any AI agent can drive Lumen through this.

use std::{
    io::{BufRead, Write},
    path::PathBuf,
    process::{Command, ExitCode},
    time::{Duration, Instant},
};

use base64::Engine as _;
use serde_json::{Value, json};

fn data_dir() -> PathBuf {
    std::env::var_os("LUMEN_DATA").map(PathBuf::from).unwrap_or_else(|| dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Lumen"))
}

enum Lost {
    /// Nothing listened: the call never left.
    Unsent(String),
    Midway(String),
}

impl From<Lost> for String {
    fn from(l: Lost) -> String {
        match l {
            Lost::Unsent(e) | Lost::Midway(e) => e,
        }
    }
}

struct Door {
    url: String,
    token: String,
    agent: ureq::Agent,
}

impl Door {
    fn find() -> Result<Door, String> {
        let dir = data_dir();
        let settings: Value = std::fs::read_to_string(dir.join("settings.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        let port = settings["agent_port"].as_u64().unwrap_or(47615);
        let token = std::fs::read_to_string(dir.join("agent_token")).map(|s| s.trim().to_string()).unwrap_or_default();
        let agent = ureq::Agent::new_with_config(
            // Windows takes 2 s to say that a port of its own is closed; an open one answers at once.
            ureq::config::Config::builder()
                .http_status_as_error(false)
                .timeout_connect(Some(Duration::from_millis(300)))
                .timeout_global(Some(Duration::from_secs(16 * 60)))
                .build(),
        );
        Ok(Door { url: format!("http://127.0.0.1:{port}/mcp"), token, agent })
    }

    fn post(&self, msg: &Value, session: &str) -> Result<(u16, String, String), Lost> {
        let mut req = self.agent.post(&self.url).header("Authorization", &format!("Bearer {}", self.token)).header("Content-Type", "application/json");
        if !session.is_empty() {
            req = req.header("Mcp-Session-Id", session);
        }
        let mut res = req.send(msg.to_string()).map_err(|e| match &e {
            ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::ConnectionRefused => Lost::Unsent(e.to_string()),
            ureq::Error::ConnectionFailed | ureq::Error::Timeout(ureq::Timeout::Connect) => Lost::Unsent(e.to_string()),
            _ => Lost::Midway(e.to_string()),
        })?;
        let status = res.status().as_u16();
        let sid = res.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let body = res.body_mut().read_to_string().unwrap_or_default();
        Ok((status, sid, body))
    }

    fn end(&self, session: &str) {
        let _ = self.agent.delete(&self.url).header("Authorization", &format!("Bearer {}", self.token)).header("Mcp-Session-Id", session).call();
    }
}

fn agent_switch_on() -> bool {
    std::fs::read_to_string(data_dir().join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .is_some_and(|v| v["agent"] == true)
}

fn reach() -> Result<Door, String> {
    let door = Door::find()?;
    let ping = json!({"jsonrpc": "2.0", "id": 0, "method": "ping"});
    match door.post(&ping, "") {
        Ok((200, ..)) => return Ok(door),
        Ok((503, ..)) => return Err("Lumen is running but its AI agent switch is off: Settings > AI agent".into()),
        Ok((401, ..)) => return Err("Lumen refused the token (agent_token changed?); restart Lumen".into()),
        Ok((code, ..)) => return Err(format!("Lumen answered {code}")),
        Err(_) => {}
    }
    if !agent_switch_on() {
        return Err(format!(
            "Lumen is not running, and its AI agent switch is off in {} (Settings > AI agent, or \"agent\": true in settings.json)",
            data_dir().display()
        ));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("lumen.exe");
    if !exe.is_file() {
        return Err(format!("Lumen is not running and there is no {} to start", exe.display()));
    }
    start_detached(&exe)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(25) {
        std::thread::sleep(Duration::from_millis(50));
        let door = Door::find()?;
        match door.post(&ping, "") {
            Ok((200, ..)) => return Ok(door),
            Ok((503, ..)) => return Err("Lumen started, but its AI agent switch is off: Settings > AI agent".into()),
            _ => {}
        }
    }
    Err("started Lumen, but it did not answer within 25 s".into())
}

fn start_detached(exe: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use windows::Win32::{
        Foundation::{HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation},
        System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
    };
    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        unsafe {
            if let Ok(h) = GetStdHandle(which) {
                let _ = SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
            }
        }
    }
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    Command::new(exe)
        .arg("--headless")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not start Lumen: {e}"))
}

const VERSION: &str = concat!(env!("LUMEN_VERSION"), " (", env!("LUMEN_BUILD"), ")");

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut session = std::env::var("LUMEN_SESSION").unwrap_or_default();
    if let Some(i) = args.iter().position(|a| a == "--session") {
        args.remove(i);
        if i < args.len() {
            session = args.remove(i);
        }
    }
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => {
            println!("{}", HELP);
            ExitCode::SUCCESS
        }
        Some("--version" | "version") => {
            println!("lumen-agent {}", VERSION);
            ExitCode::SUCCESS
        }
        Some("mcp") => stdio(&session),
        Some("journal") => journal_report(&args[1..]),
        Some("doctor") => doctor(),
        Some(tool) => {
            let tool = tool.to_string();
            once(&tool, &args[1..], &session)
        }
    }
}

const HELP: &str = "lumen-agent: drive the Lumen browser from any AI agent.

  lumen-agent mcp                      MCP over stdio. Add to an agent, e.g.
                                         claude mcp add lumen -- <path>\\lumen-agent.exe mcp
  lumen-agent tools                    list the tools
  lumen-agent doctor                   check this install, agents included, and say what
                                         to fix (no Lumen needed)
  lumen-agent journal [--days N]        read Lumen's local usage journal and print
                                         a plain-text report (no Lumen needed)
  lumen-agent <tool> key=value ...     one call, e.g.
                                         lumen-agent browser_open url=example.com
                                         lumen-agent browser_click tab=3 ref=e5
                                         lumen-agent browser_type tab=3 ref=e2 \"text=hello there\" submit=true
  lumen-agent <tool> '{\"tab\": 3}'      JSON arguments

  --session NAME    CLI calls with the same name share tabs (default: one shared CLI session)

Lumen not running? It is started headless: off-screen, silent, out of your way.";

fn doctor() -> ExitCode {
    let Ok(exe) = std::env::current_exe().map(|e| e.with_file_name("lumen.exe")) else { return ExitCode::FAILURE };
    if !exe.is_file() {
        eprintln!("lumen-agent: there is no lumen.exe next to this bridge to check");
        return ExitCode::FAILURE;
    }
    match Command::new(&exe).arg("--doctor").output() {
        Ok(out) => {
            print!("{}", String::from_utf8_lossy(&out.stdout));
            if out.status.success() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Err(e) => {
            eprintln!("lumen-agent: could not run lumen.exe --doctor: {e}");
            ExitCode::FAILURE
        }
    }
}

fn running() -> Option<Door> {
    let door = Door::find().ok()?;
    matches!(door.post(&json!({"jsonrpc": "2.0", "id": 0, "method": "ping"}), ""), Ok((200, ..))).then_some(door)
}

fn card() -> Option<Value> {
    std::fs::read_to_string(data_dir().join("agent_tools.json")).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn stdio(named: &str) -> ExitCode {
    let mut door = running();
    let card = card();
    if door.is_none() && card.is_none() {
        match reach() {
            Ok(d) => door = Some(d),
            Err(e) => return serve_error(&e),
        }
    }
    let mut link = Link { door, card, session: String::new(), hello: None };
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(mut msg) = serde_json::from_str::<Value>(&line) else { continue };
        let method = msg["method"].as_str().unwrap_or("").to_string();
        if method == "initialize" {
            if let Some(params) = msg["params"].as_object_mut() {
                let mut meta = params.get("_meta").cloned().unwrap_or_else(|| json!({}));
                if !meta.is_object() { meta = json!({}); }
                let lumen = meta.get_mut("lumen").and_then(|x| x.as_object_mut());
                let mut lumen_map = lumen.cloned().unwrap_or_default();
                if !named.trim().is_empty() {
                    lumen_map.insert("profile".into(), json!(clean_name(named)));
                }
                lumen_map.insert("bridge".into(), json!(VERSION));
                meta.as_object_mut().unwrap().insert("lumen".into(), Value::Object(lumen_map));
                params.insert("_meta".into(), meta);
            }
            link.hello = Some(msg.clone());
        }
        let reply = match link.answer(&msg, &method) {
            Some(r) if !r.is_empty() => r,
            _ => continue,
        };
        if writeln!(out, "{}", reply.trim()).is_err() || out.flush().is_err() {
            break;
        }
    }
    if let Some(d) = link.door.as_ref()
        && !link.session.is_empty()
    {
        d.end(&link.session);
    }
    ExitCode::SUCCESS
}

/// One MCP client's line to Lumen, which may start late, close and come back.
struct Link {
    door: Option<Door>,
    card: Option<Value>,
    session: String,
    hello: Option<Value>,
}

impl Link {
    fn answer(&mut self, msg: &Value, method: &str) -> Option<String> {
        let mut again = false;
        loop {
            if self.door.is_none() {
                if let Some(local) = self.without_lumen(msg, method) {
                    return local;
                }
                match reach() {
                    Ok(d) => {
                        self.session = match &self.hello {
                            Some(h) if method != "initialize" => greet(&d, h).unwrap_or_default(),
                            _ => String::new(),
                        };
                        self.door = Some(d);
                    }
                    Err(e) => return Some(error_for(msg, &e)),
                }
                if again && names_a_tab(&msg["params"]["arguments"]) {
                    return Some(tool_error(msg, "Lumen had closed, so the tabs you had are gone. It is running again: call browser_open to start over. Nothing was done by this call."));
                }
            }
            let door = self.door.as_ref()?;
            let mut sent = door.post(msg, &self.session);
            if matches!(sent, Ok((404, ..)))
                && method != "initialize"
                && let Some(sid) = self.hello.as_ref().and_then(|h| greet(door, h))
            {
                self.session = sid;
                sent = door.post(msg, &self.session);
            }
            return match sent {
                Ok((200, sid, body)) => {
                    if !sid.is_empty() {
                        self.session = sid;
                    }
                    Some(body)
                }
                Ok((202, ..)) => None,
                Ok((code, ..)) => Some(error_for(msg, &format!("Lumen answered HTTP {code}"))),
                Err(lost) => {
                    self.door = None;
                    self.session.clear();
                    if matches!(lost, Lost::Unsent(_)) && !again {
                        again = true;
                        continue;
                    }
                    let why = "Lumen closed during this call, so it may or may not have happened. The tabs you had are gone; the next call starts Lumen again.";
                    Some(if method == "tools/call" { tool_error(msg, why) } else { error_for(msg, why) })
                }
            };
        }
    }

    /// What can be said with no Lumen running. Only a tool call is worth starting one for.
    fn without_lumen(&self, msg: &Value, method: &str) -> Option<Option<String>> {
        if method == "tools/call" {
            return None;
        }
        let Some(id) = msg.get("id") else { return Some(None) };
        let result = match (method, &self.card) {
            ("ping", _) => json!({}),
            ("initialize", Some(c)) => json!({
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "lumen", "version": c["version"].as_str().unwrap_or("")},
                "instructions": c["instructions"]}),
            ("tools/list", Some(c)) => json!({"tools": c["tools"]}),
            ("initialize" | "tools/list", None) => return None,
            _ => return Some(Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "method not found"}}).to_string())),
        };
        Some(Some(json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()))
    }
}

fn greet(door: &Door, hello: &Value) -> Option<String> {
    match door.post(hello, "") {
        Ok((200, sid, _)) if !sid.is_empty() => Some(sid),
        _ => None,
    }
}

/// A tab by its number, here or in a batch's steps. "$1" is a tab the batch opens itself.
fn names_a_tab(args: &Value) -> bool {
    args["tab"].is_number() || args["steps"].as_array().is_some_and(|s| s.iter().any(|x| x["args"]["tab"].is_number()))
}

fn tool_error(msg: &Value, why: &str) -> String {
    match msg.get("id") {
        Some(id) => json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": why}], "isError": true}}).to_string(),
        None => String::new(),
    }
}

fn error_for(msg: &Value, why: &str) -> String {
    match msg.get("id") {
        Some(id) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": why}}).to_string(),
        None => String::new(),
    }
}

fn serve_error(why: &str) -> ExitCode {
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = msg.get("id") else { continue };
        let reply = match msg["method"].as_str() {
            Some("initialize") => json!({"jsonrpc": "2.0", "id": id, "result": {"protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "lumen", "version": "offline"}, "instructions": why}}),
            Some("tools/list") => json!({"jsonrpc": "2.0", "id": id, "result": {"tools": []}}),
            _ => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": why}}),
        };
        let _ = writeln!(out, "{reply}");
        let _ = out.flush();
    }
    ExitCode::from(2)
}

fn parse_args(a: &[String]) -> Result<Value, String> {
    if a.len() == 1 && a[0].trim_start().starts_with('{') {
        return serde_json::from_str(&a[0]).map_err(|e| format!("bad JSON: {e}"));
    }
    let mut m = serde_json::Map::new();
    for kv in a {
        let (k, v) = kv.split_once('=').ok_or_else(|| format!("expected key=value, got {kv}"))?;
        let val = match v {
            "true" => json!(true),
            "false" => json!(false),
            _ if (matches!(k, "tab" | "pixels" | "width" | "height" | "x" | "y" | "index" | "limit") || k.ends_with("_ms") || k.starts_with("max")) && v.parse::<f64>().is_ok() => {
                serde_json::from_str(v).unwrap_or(json!(v))
            }
            _ if v.starts_with('[') || v.starts_with('{') => serde_json::from_str(v).unwrap_or(json!(v)),
            _ => json!(v),
        };
        m.insert(k.to_string(), val);
    }
    Ok(Value::Object(m))
}

fn clean_name(name: &str) -> String {
    let n: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c)).take(40).collect();
    if n.is_empty() { "cli".into() } else { n }
}

fn session_dir() -> PathBuf {
    data_dir().join("agent_sessions")
}

fn session_file(name: &str) -> PathBuf {
    session_dir().join(format!("{}.id", clean_name(name)))
}

fn lock_to_user(dir: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let Ok(user) = std::env::var("USERNAME") else { return };
    let _ = Command::new("icacls")
        .arg(dir)
        .args(["/inheritance:r", "/grant:r", &format!("{user}:(OI)(CI)F")])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(0x0800_0000)
        .status();
}

fn save_session(name: &str, id: &str) {
    let dir = session_dir();
    if !dir.is_dir() {
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        lock_to_user(&dir);
    }
    let path = session_file(name);
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, id).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn saved_session(name: &str) -> String {
    let id = std::fs::read_to_string(session_file(name)).map(|s| s.trim().to_string()).unwrap_or_default();
    if id.len() >= 32 && id.chars().all(|c| c.is_ascii_alphanumeric()) { id } else { String::new() }
}

fn open_session(door: &Door, name: &str) -> Result<String, String> {
    let label = if clean_name(name) == "cli" { "cli".to_string() } else { format!("cli-{}", clean_name(name)) };
    let hello = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": label, "version": env!("LUMEN_VERSION")},
        "_meta": {"lumen": {"profile": clean_name(name), "bridge": VERSION}}}});
    match door.post(&hello, "")? {
        (200, sid, _) if !sid.is_empty() => {
            save_session(name, &sid);
            Ok(sid)
        }
        (code, ..) => Err(format!("Lumen answered HTTP {code} to initialize")),
    }
}

fn post_named(door: &Door, msg: &Value, name: &str) -> Result<(u16, String, String), String> {
    let saved = saved_session(name);
    if !saved.is_empty() {
        let sent = door.post(msg, &saved)?;
        if sent.0 != 404 {
            return Ok(sent);
        }
    }
    let id = open_session(door, name)?;
    door.post(msg, &id).map_err(String::from)
}

fn once(tool: &str, rest: &[String], session: &str) -> ExitCode {
    let door = match reach() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("lumen-agent: {e}");
            return ExitCode::from(2);
        }
    };
    let msg = if tool == "tools" {
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
    } else {
        let tool = if tool.starts_with("browser_") { tool.to_string() } else { format!("browser_{tool}") };
        let args = match parse_args(rest) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("lumen-agent: {e}");
                return ExitCode::from(2);
            }
        };
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}})
    };
    let body = match post_named(&door, &msg, session) {
        Ok((200, _, b)) => b,
        Ok((code, _, _)) => {
            eprintln!("lumen-agent: Lumen answered HTTP {code}");
            return ExitCode::from(2);
        }
        Err(e) => {
            eprintln!("lumen-agent: {e}");
            return ExitCode::from(2);
        }
    };
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    if let Some(e) = v["error"]["message"].as_str() {
        eprintln!("lumen-agent: {e}");
        return ExitCode::from(1);
    }
    if tool == "tools" {
        for t in v["result"]["tools"].as_array().into_iter().flatten() {
            println!("{:<20} {}", t["name"].as_str().unwrap_or("").trim_start_matches("browser_"), t["description"].as_str().unwrap_or(""));
        }
        return ExitCode::SUCCESS;
    }
    for c in v["result"]["content"].as_array().into_iter().flatten() {
        match c["type"].as_str() {
            Some("image") => {
                let ext = if c["mimeType"] == "image/png" { "png" } else { "jpg" };
                let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
                let path = std::env::temp_dir().join(format!("lumen-{stamp}.{ext}"));
                match base64::engine::general_purpose::STANDARD.decode(c["data"].as_str().unwrap_or("")).map(|b| std::fs::write(&path, b)) {
                    Ok(Ok(())) => println!("image saved: {}", path.display()),
                    _ => println!("(an image came back but could not be saved)"),
                }
            }
            _ => println!("{}", c["text"].as_str().unwrap_or("")),
        }
    }
    if v["result"]["isError"] == true { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

fn journal_report(args: &[String]) -> ExitCode {
    let mut days = 14i64;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let value = match a.strip_prefix("--days=") {
            Some(v) => Some(v.to_string()),
            None if a == "--days" => it.next().cloned(),
            None => {
                eprintln!("lumen-agent: journal takes --days N");
                return ExitCode::from(1);
            }
        };
        match value.and_then(|v| v.parse::<i64>().ok()) {
            Some(n) => days = n.clamp(1, 3650),
            None => {
                eprintln!("lumen-agent: --days wants a number");
                return ExitCode::from(1);
            }
        }
    }
    let dir = data_dir().join("journal");
    if !dir.is_dir() {
        println!("no journal at {} (Lumen keeps one by default: Settings > Privacy)", dir.display());
        return ExitCode::SUCCESS;
    }
    let days = read_days(&dir, days);
    if days.is_empty() {
        println!("nothing in {}", dir.display());
        return ExitCode::SUCCESS;
    }
    print!("{}", report(&days));
    ExitCode::SUCCESS
}

struct Day {
    date: String,
    lines: Vec<Value>,
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe as i64 * 365 + (yoe / 4) as i64 - (yoe / 100) as i64 + doy as i64;
    era as i64 * 146_097 + doe - 719_468
}

fn day_of(name: &str) -> Option<i64> {
    let (y, rest) = name.split_once('-')?;
    let (m, d) = rest.split_once('-')?;
    let (y, m, d): (i32, u32, u32) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| days_from_civil(y, m, d))
}

fn read_days(dir: &std::path::Path, days: i64) -> Vec<Day> {
    let mut files: Vec<(i64, String, std::path::PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stamp = name.strip_suffix(".jsonl")?;
            let day = day_of(stamp)?;
            Some((day, stamp.to_string(), e.path()))
        })
        .collect();
    files.sort();
    let newest = files.last().map(|(day, ..)| *day).unwrap_or(0);
    files
        .into_iter()
        .filter(|(day, ..)| newest - day < days)
        .map(|(_, date, path)| Day {
            date,
            lines: std::fs::read_to_string(&path)
                .unwrap_or_default()
                .lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .collect(),
        })
        .collect()
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

fn one(v: f64) -> String {
    format!("{v:.1}")
}

fn secs(ms: f64) -> String {
    if ms < 1000.0 {
        format!("{} ms", ms.round() as u64)
    } else if ms < 60_000.0 {
        format!("{} s", one(ms / 1000.0))
    } else {
        format!("{} min", one(ms / 60_000.0))
    }
}

fn duration(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
    }
}

fn report(days: &[Day]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let lines: Vec<&Value> = days.iter().flat_map(|d| d.lines.iter()).collect();
    let of = |name: &str| -> Vec<&Value> { lines.iter().copied().filter(|v| v["k"] == name).collect() };
    let num = |v: &Value, key: &str| v[key].as_f64().unwrap_or(0.0);

    let span = match (days.first(), days.last()) {
        (Some(first), Some(last)) if days.len() > 1 => format!("{} … {}", first.date, last.date),
        (Some(day), _) => day.date.clone(),
        _ => String::new(),
    };
    let _ = writeln!(out, "Lumen journal — {span} ({} day(s), {} lines)", days.len(), lines.len());

    let starts = of("start");
    let exits = of("exit");
    let mut uptimes: Vec<f64> = exits.iter().filter_map(|v| v["uptime"].as_u64()).map(|s| s as f64).collect();
    let total: u64 = uptimes.iter().sum::<f64>() as u64;
    let _ = writeln!(out, "\nSessions");
    let _ = writeln!(out, "  {} runs, {} clean exits, {} never said goodbye", starts.len(), exits.len(), of("unclean_exit").len());
    if !uptimes.is_empty() {
        let _ = writeln!(out, "  uptime {} in all (median {} per run)", duration(total), duration(median(&mut uptimes) as u64));
    }
    let headless = starts.iter().filter(|v| v["headless"] == true).count();
    let version = starts.iter().filter_map(|v| v["v"].as_str()).next().unwrap_or("");
    let _ = writeln!(out, "  version {version}, {headless} of them headless");
    for u in of("unclean_exit") {
        let log = u["log"].as_array().map(|a| a.len()).unwrap_or(0);
        let _ = writeln!(out, "  unclean exit after {} (crash.log had {log} newer line(s))", u["from"].as_str().unwrap_or("?"));
    }

    let crash_lines = of("crash");
    let crashes: Vec<&Value> = crash_lines.iter().copied().filter(|v| v["reload"].is_null()).collect();
    let reloads: Vec<&Value> = crash_lines.iter().copied().filter(|v| v["reload"].is_string()).collect();
    if !crash_lines.is_empty() {
        let count = |kind: &str| crashes.iter().filter(|v| v["kind"] == kind).count();
        let ok = reloads.iter().filter(|v| v["reload"] == "ok").count();
        let _ = writeln!(out, "\nCrashes");
        let _ = writeln!(out, "  {} renderer, {} browser process", count("renderer"), count("browser"));
        if !reloads.is_empty() {
            let _ = writeln!(out, "  reload after the crash: {} ok, {} failed", ok, reloads.len() - ok);
        }
    }

    let samples = of("sample");
    if !samples.is_empty() {
        let _ = writeln!(out, "\nMemory per day (MB: median / max — lumen is Lumen's own process)");
        for day in days {
            let s: Vec<&Value> = day.lines.iter().filter(|v| v["k"] == "sample").collect();
            if s.is_empty() {
                continue;
            }
            let own: Vec<f64> = s.iter().map(|v| num(v, "lumen")).collect();
            let all: Vec<f64> = s.iter().map(|v| num(v, "total")).collect();
            let max = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
            let (own_mid, all_mid) = (median(&mut own.clone()), median(&mut all.clone()));
            let _ = writeln!(
                out,
                "  {}  lumen {}/{}  total {}/{}",
                day.date,
                one(own_mid),
                one(max(&own)),
                one(all_mid),
                one(max(&all))
            );
        }
        let mut cpu: Vec<f64> = samples.iter().map(|v| num(v, "cpu")).collect();
        let idle = median(&mut cpu);
        let busy = cpu.iter().copied().fold(0.0, f64::max);
        let _ = writeln!(out, "  cpu: median {}% of the machine, worst {}%", one(idle), one(busy));
    }

    let navs: Vec<&Value> = lines.iter().copied().filter(|v| matches!(v["k"].as_str(), Some("nav" | "slow_nav"))).collect();
    let host = |v: &Value| v["host"].as_str().unwrap_or("").to_string();
    if !navs.is_empty() {
        let mut by_host: std::collections::BTreeMap<String, Vec<f64>> = Default::default();
        let mut errors: std::collections::BTreeMap<String, Vec<i64>> = Default::default();
        for v in &navs {
            by_host.entry(host(v)).or_default().push(num(v, "ms"));
            if v["ok"] == false {
                errors.entry(host(v)).or_default().push(v["err"].as_i64().unwrap_or(0));
            }
        }
        let mut ranked: Vec<(String, f64, usize)> = by_host
            .iter()
            .map(|(h, v)| {
                let mut v = v.clone();
                (h.clone(), median(&mut v), v.len())
            })
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        let _ = writeln!(out, "\nSlowest hosts (median load time)");
        for (h, ms, loads) in ranked.iter().take(15) {
            let bad = errors.get(h).map_or(0, Vec::len);
            let note = if bad > 0 { format!(", {bad} error(s)") } else { String::new() };
            let _ = writeln!(out, "  {:>9}  {h}  ({loads} load(s){note})", secs(*ms));
        }
        if !errors.is_empty() {
            let _ = writeln!(out, "\nNav errors by host");
            let mut listed: Vec<(&String, &Vec<i64>)> = errors.iter().collect();
            listed.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
            for (h, codes) in listed {
                let mut codes = codes.clone();
                codes.sort();
                let code = codes[codes.len() / 2];
                let _ = writeln!(out, "  {}  {h}  (error {code})", codes.len());
            }
        }
    }

    let errors = of("error");
    let panics = of("panic");
    if !errors.is_empty() || !panics.is_empty() {
        let _ = writeln!(out, "\nErrors and panics");
        let mut grouped: std::collections::BTreeMap<(String, String), usize> = Default::default();
        for v in &errors {
            *grouped.entry((v["f"].as_str().unwrap_or("").to_string(), v["m"].as_str().unwrap_or("").to_string())).or_default() += 1;
        }
        let mut listed: Vec<((String, String), usize)> = grouped.into_iter().collect();
        listed.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for ((feature, msg), n) in listed.iter().take(20) {
            let _ = writeln!(out, "  {n:>4}  {feature}: {msg}");
        }
        let _ = writeln!(out, "  panics: {}", panics.len());
    }

    let slow: Vec<&Value> = of("ui_slow");
    if !slow.is_empty() {
        let frames: f64 = slow.iter().map(|v| num(v, "n")).sum();
        let worst = slow.iter().map(|v| num(v, "worst")).fold(0.0, f64::max);
        let _ = writeln!(out, "\nui_slow: {} frame(s) over 50 ms over {} minute(s), worst {}", frames as u64, slow.len(), secs(worst));
    }

    let features = of("feature");
    if !features.is_empty() {
        let _ = writeln!(out, "\nFeatures");
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for v in &features {
            *counts.entry(v["f"].as_str().unwrap_or("").to_string()).or_default() += 1;
        }
        let mut listed: Vec<(&String, &usize)> = counts.iter().collect();
        listed.sort_by_key(|(name, _)| (*name).clone());
        let mut row: Vec<String> = listed.iter().map(|(name, n)| format!("{name} {n}")).collect();
        row.retain(|r| !r.starts_with("download"));
        let _ = writeln!(out, "  {}", row.join(", "));
        let downloads: Vec<&&Value> = features.iter().filter(|v| v["f"] == "download").collect();
        if !downloads.is_empty() {
            let done = downloads.iter().filter(|v| v["result"] == "done").count();
            let mut avg: Vec<f64> = downloads.iter().filter_map(|v| v["avg"].as_f64()).collect();
            let kind = |k: &str| downloads.iter().filter(|v| v["kind"] == k).count();
            let speed = if avg.is_empty() { String::new() } else { format!(", median {} MB/s", one(median(&mut avg) / 1_048_576.0)) };
            let _ = writeln!(
                out,
                "  download {} ({} done, {} failed; {} file, {} torrent, {} video{speed})",
                downloads.len(),
                done,
                downloads.len() - done,
                kind("file"),
                kind("torrent"),
                kind("video")
            );
        }
    }

    let wakes = of("wake");
    if !wakes.is_empty() {
        let mut per: Vec<f64> = wakes.iter().map(|v| num(v, "n")).collect();
        let worst = per.iter().copied().fold(0.0, f64::max);
        let _ = writeln!(out, "\nWakes: median {} per minute, most {}", median(&mut per), worst as u64);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_args_become_json() {
        let a: Vec<String> = ["tab=3", "ref=e5", "text=hello world", "submit=true", "paths=[\"C:/a.txt\"]", "timeout_ms=500"].iter().map(|s| s.to_string()).collect();
        let v = parse_args(&a).unwrap();
        assert_eq!(v, json!({"tab": 3, "ref": "e5", "text": "hello world", "submit": true, "paths": ["C:/a.txt"], "timeout_ms": 500}));
        assert_eq!(parse_args(&["text=42".into()]).unwrap(), json!({"text": "42"}));
        assert_eq!(parse_args(&["index=2".into(), "limit=5".into()]).unwrap(), json!({"index": 2, "limit": 5}));
        assert_eq!(parse_args(&["{\"tab\": 1}".into()]).unwrap(), json!({"tab": 1}));
        assert!(parse_args(&["oops".into()]).is_err());
    }

    #[test]
    fn a_session_name_cannot_walk_out_of_its_folder() {
        assert_eq!(clean_name("..\\..\\x"), "x");
        assert_eq!(clean_name("a/b:c"), "abc");
        assert_eq!(clean_name(""), "cli");
        assert_eq!(clean_name("...."), "cli");
        assert_eq!(clean_name(&"z".repeat(100)).len(), 40);
        assert!(session_file("../../evil").starts_with(session_dir()));
    }

    #[test]
    fn a_saved_id_must_look_like_one() {
        assert_eq!(saved_session("no-such-name-ever-written"), "");
    }

    fn fixture() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lumen-agent-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let start = r#"{"t":1,"k":"start","v":"0.1.0","headless":true,"theme":"dark","compact":false,"dark_pages":false,"blocker":true,"sleep":5,"discard":30,"restored":2}"#;
        std::fs::write(
            dir.join("2026-01-01.jsonl"),
            format!(
                "{start}\n\
                 {{\"t\":2,\"k\":\"nav\",\"host\":\"slow.example\",\"ms\":9000,\"ok\":true}}\n\
                 {{\"t\":3,\"k\":\"nav\",\"host\":\"slow.example\",\"ms\":11000,\"ok\":true}}\n\
                 {{\"t\":4,\"k\":\"nav\",\"host\":\"bad.example\",\"ms\":300,\"ok\":false,\"err\":6}}\n\
                 {{\"t\":5,\"k\":\"sample\",\"lumen\":80.0,\"total\":400.0,\"cpu\":0.5,\"tabs\":2,\"live\":1,\"asleep\":1,\"discarded\":0,\"ws\":1,\"panel\":\"none\"}}\n\
                 {{\"t\":6,\"k\":\"error\",\"f\":\"download\",\"m\":\"aria2 refused it\"}}\n\
                 {{\"t\":7,\"k\":\"wake\",\"n\":12}}\n\
                 {{\"t\":8,\"k\":\"exit\",\"clean\":true,\"uptime\":3600}}\n"
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("2026-01-02.jsonl"),
            format!(
                "{start}\n\
                 {{\"t\":10,\"k\":\"crash\",\"kind\":\"renderer\",\"host\":\"bad.example\"}}\n\
                 {{\"t\":11,\"k\":\"crash\",\"kind\":\"renderer\",\"host\":\"bad.example\",\"reload\":\"ok\"}}\n\
                 {{\"t\":12,\"k\":\"panic\",\"m\":\"index out of bounds  at chrome/mod.rs:1\"}}\n\
                 {{\"t\":13,\"k\":\"feature\",\"f\":\"reader\"}}\n\
                 {{\"t\":14,\"k\":\"feature\",\"f\":\"download\",\"kind\":\"file\",\"result\":\"done\",\"ms\":12000,\"avg\":1048576}}\n\
                 {{\"t\":15,\"k\":\"nav\",\"host\":\"slow.example\",\"ms\":10000,\"ok\":true}}\n\
                 {{\"t\":16,\"k\":\"ui_slow\",\"n\":3,\"worst\":120.0}}\n\
                 {{\"t\":17,\"k\":\"truncated\n"
            ),
        )
        .unwrap();
        dir
    }

    #[test]
    fn the_report_reads_a_small_fixture() {
        let dir = fixture();
        let days = read_days(&dir, 14);
        assert_eq!(days.len(), 2, "both days are read");
        assert_eq!(days[1].lines.len(), 8, "{:?}", days[1].lines);
        assert_eq!(read_days(&dir, 1).len(), 1);
        let text = report(&days);
        for want in [
            "2 runs",
            "clean exits, 0 never said goodbye",
            "1 renderer, 0 browser",
            "reload after the crash: 1 ok, 0 failed",
            "slow.example",
            "bad.example",
            "error 6",
            "1  download: aria2 refused it",
            "panics: 1",
            "reader 1",
            "download 1 (1 done, 0 failed; 1 file, 0 torrent, 0 video",
            "ui_slow: 3 frame(s)",
            "Wakes: median 12 per minute",
            "total 400.0",
        ] {
            assert!(text.contains(want), "{want:?} is missing from:\n{text}");
        }
        let ranked = text.find("Slowest hosts").unwrap();
        let slow = text[ranked..].find("slow.example").unwrap();
        assert!(slow < text[ranked..].len());
        assert!(text.contains("10.0 s"), "the median of 9 s, 10 s and 11 s: {text}");
    }

    #[test]
    fn a_tab_from_before_is_named_by_its_number() {
        assert!(names_a_tab(&json!({"tab": 3})));
        assert!(names_a_tab(&json!({"steps": [{"tool": "browser_click", "args": {"tab": 3}}]})));
        assert!(!names_a_tab(&json!({"steps": [{"tool": "browser_open", "args": {}}, {"tool": "browser_read", "args": {"tab": "$1"}}]})));
        assert!(!names_a_tab(&json!({"url": "https://example.com/"})));
        assert!(!names_a_tab(&Value::Null));
    }

    #[test]
    fn only_a_tool_call_needs_lumen_running() {
        let link = Link { door: None, card: Some(json!({"tools": [1]})), session: String::new(), hello: None };
        let ask = |m: &str| link.without_lumen(&json!({"id": 7}), m);
        assert!(ask("tools/call").is_none());
        for m in ["initialize", "tools/list", "ping", "prompts/list", "resources/templates/list"] {
            assert!(ask(m).flatten().is_some_and(|r| r.contains("\"id\":7")), "{m}");
        }
        assert_eq!(link.without_lumen(&json!({}), "notifications/initialized"), Some(None));
    }
}
