//! The agent door, end to end: real (headless) Lumens, real HTTP.

use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

const LUMEN: &str = env!("CARGO_BIN_EXE_lumen");
const LUMEN_AGENT: &str = env!("CARGO_BIN_EXE_lumen-agent");

fn say(s: &str) {
    eprintln!("  {s}");
}

fn head(s: &str) {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    eprintln!("[{:>4} s] {s}", START.get_or_init(Instant::now).elapsed().as_secs());
}

fn poll(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        if f() {
            return;
        }
        thread::sleep(Duration::from_millis(400));
    }
    panic!("gave up waiting for {what} after {secs} s");
}

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lumen-door-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn bridge_stamp() -> String {
    static S: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        let dir = tmp("stamp");
        let out = Command::new(LUMEN_AGENT).arg("--version").env("LUMEN_DATA", &dir).output().expect("lumen-agent --version");
        let _ = std::fs::remove_dir_all(&dir);
        String::from_utf8_lossy(&out.stdout).trim().trim_start_matches("lumen-agent ").to_string()
    })
    .clone()
}

struct Resp {
    code: u16,
    headers: HashMap<String, String>,
    body: String,
}

impl Resp {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
}

fn http(port: u16, head: &str, body: &str, declared_len: Option<usize>) -> Resp {
    let t0 = Instant::now();
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("the door is not listening");
    s.set_read_timeout(Some(Duration::from_secs(120))).ok();
    let t1 = Instant::now();
    let len = declared_len.unwrap_or(body.len());
    let req = format!("{head}Content-Length: {len}\r\nConnection: close\r\n\r\n{body}");
    s.write_all(req.as_bytes()).unwrap();
    let t2 = Instant::now();
    let mut raw = Vec::new();
    let out = s.read_to_end(&mut raw);
    let t3 = Instant::now();
    if t3 - t0 > Duration::from_secs(2) {
        eprintln!("  (http: connect {:?}, write {:?}, read {:?} -> {out:?}, {} bytes)", t1 - t0, t2 - t1, t3 - t2, raw.len());
    }
    let text = String::from_utf8_lossy(&raw).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let mut lines = head.lines();
    let code = lines.next().and_then(|l| l.split_whitespace().nth(1)).and_then(|c| c.parse().ok()).unwrap_or(0);
    let headers = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    Resp { code, headers, body: body.to_string() }
}

#[derive(Clone)]
struct Door {
    port: u16,
    token: String,
}

impl Door {
    fn head(&self, method: &str, path: &str, host: &str, auth: Option<&str>, origin: Option<&str>, sid: Option<&str>) -> String {
        let mut h = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\n");
        if let Some(a) = auth {
            h += &format!("Authorization: {a}\r\n");
        }
        if let Some(o) = origin {
            h += &format!("Origin: {o}\r\n");
        }
        if let Some(s) = sid {
            h += &format!("Mcp-Session-Id: {s}\r\n");
        }
        h
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    fn auth(&self) -> String {
        format!("Bearer {}", self.token)
    }

    fn post(&self, sid: Option<&str>, body: &Value) -> Resp {
        let head = self.head("POST", "/mcp", &self.host(), Some(&self.auth()), None, sid);
        http(self.port, &head, &body.to_string(), None)
    }

    fn rpc(&self, sid: Option<&str>, method: &str, params: Value) -> Resp {
        self.post(sid, &json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
    }

    fn init(&self, label: &str) -> String {
        let r = self.rpc(
            None,
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": label, "version": "1"},
                   "_meta": {"lumen": {"bridge": bridge_stamp()}}}),
        );
        assert_eq!(r.code, 200, "initialize: {}", r.body);
        r.headers.get("mcp-session-id").cloned().expect("initialize gave no Mcp-Session-Id")
    }

    fn tool(&self, sid: &str, name: &str, args: Value) -> Result<String, String> {
        let began = Instant::now();
        let r = self.rpc(Some(sid), "tools/call", json!({"name": name, "arguments": args}));
        if began.elapsed() > Duration::from_secs(8) {
            eprintln!("  (slow: {name} took {} s)", began.elapsed().as_secs());
        }
        assert_eq!(r.code, 200, "{name} answered HTTP {}: {}", r.code, r.body);
        let v = r.json();
        let text: String = v["result"]["content"].as_array().map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
        if v["result"]["isError"] == true { Err(text) } else { Ok(text) }
    }

    fn ping(&self, sid: &str) -> u16 {
        self.rpc(Some(sid), "ping", json!({})).code
    }

    fn open(&self, sid: &str, url: &str) -> u64 {
        let t = self.tool(sid, "browser_open", json!({"url": url, "background": true})).unwrap_or_else(|e| panic!("open {url}: {e}"));
        t.lines().next().and_then(|l| l.strip_prefix("tab ")).and_then(|n| n.trim().parse().ok()).unwrap_or_else(|| panic!("no tab id in: {t}"))
    }

    fn tabs(&self, sid: &str) -> Vec<Value> {
        let t = self.tool(sid, "browser_tabs", json!({})).expect("browser_tabs");
        serde_json::from_str::<Value>(&t).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
    }

    fn has_tab(&self, sid: &str, tab: u64) -> bool {
        self.tabs(sid).iter().any(|t| t["tab"] == tab)
    }

    fn state(&self, sid: &str) -> Vec<Value> {
        let t = self.tool(sid, "browser_test_state", json!({})).expect("browser_test_state");
        serde_json::from_str::<Value>(&t).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
    }
}

struct Lumen {
    child: Child,
    dir: PathBuf,
    downloads: PathBuf,
    env: Vec<(String, String)>,
    aria_seeded: bool,
    door: Door,
}

impl Lumen {
    fn start(name: &str, port: u16, mut settings: Value, tabs: &[String], env: &[(&str, &str)], seed_aria: bool) -> Lumen {
        let dir = tmp(name);
        let downloads = dir.join("dl");
        std::fs::create_dir_all(&downloads).unwrap();
        let mut aria_seeded = false;
        if seed_aria && let Some(exe) = dirs::data_dir().map(|p| p.join("Lumen").join("aria2").join("aria2c.exe")).filter(|p| p.is_file()) {
            let to = dir.join("aria2");
            aria_seeded = std::fs::create_dir_all(&to).is_ok() && std::fs::copy(&exe, to.join("aria2c.exe")).is_ok();
        }
        settings["agent_port"] = json!(port);
        std::fs::write(dir.join("settings.json"), settings.to_string()).unwrap();
        std::fs::create_dir_all(dir.join("userscripts")).unwrap();
        std::fs::write(
            dir.join("userscripts").join("mark.user.js"),
            "// ==UserScript==\n// @name Mark\n// @match *://127.0.0.1/*\n// ==/UserScript==\nconst b=document.createElement('button');b.textContent='Userscript ran';document.body.append(b);\n",
        )
        .unwrap();
        if !tabs.is_empty() {
            let saved: Vec<Value> = tabs.iter().map(|u| json!({"url": u, "title": "", "favicon": "", "pinned": false})).collect();
            std::fs::write(dir.join("session.json"), json!({"tabs": saved, "active": 0, "width": 1000.0, "height": 700.0}).to_string()).unwrap();
        }
        let mut cmd = Command::new(LUMEN);
        cmd.arg("--headless")
            .env("LUMEN_HEADLESS", "1")
            .env("LUMEN_DATA", &dir)
            .env("LUMEN_DOWNLOADS", &downloads)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let saved_env: Vec<(String, String)> = env.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect();
        let child = cmd.spawn().expect("could not start lumen.exe");
        let mut l = Lumen { child, dir, downloads, env: saved_env, aria_seeded, door: Door { port, token: String::new() } };
        l.wait_for_door();
        l
    }

    fn relaunch(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        thread::sleep(Duration::from_millis(1500));
        let mut cmd = Command::new(LUMEN);
        cmd.arg("--headless")
            .env("LUMEN_HEADLESS", "1")
            .env("LUMEN_DATA", &self.dir)
            .env("LUMEN_DOWNLOADS", &self.downloads)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        self.child = cmd.spawn().expect("could not start lumen.exe again");
        self.wait_for_door();
    }

    fn wait_for_door(&mut self) {
        let start = Instant::now();
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!("lumen.exe exited early: {status}");
            }
            if let Ok(t) = std::fs::read_to_string(self.dir.join("agent_token")) {
                self.door.token = t.trim().to_string();
            }
            if !self.door.token.is_empty() && TcpStream::connect(("127.0.0.1", self.door.port)).is_ok() {
                let r = self.door.rpc(None, "ping", json!({}));
                if r.code == 200 || r.code == 503 {
                    return;
                }
            }
            assert!(start.elapsed() < Duration::from_secs(90), "the door did not open in 90 s");
            thread::sleep(Duration::from_millis(300));
        }
    }

    fn state_file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

impl Drop for Lumen {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        thread::sleep(Duration::from_millis(1500));
        if std::env::var_os("DOOR_KEEP").is_some() {
            eprintln!("  kept {}", self.dir.display());
        } else {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

type Probes = Arc<Mutex<Vec<(String, String)>>>;

fn site() -> (u16, u16, Probes) {
    let probes: Probes = Arc::new(Mutex::new(Vec::new()));
    let mut ports = Vec::new();
    for _ in 0..2 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        ports.push(listener.local_addr().unwrap().port());
        let probes = probes.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let probes = probes.clone();
                thread::spawn(move || serve_page(stream, &probes));
            }
        });
    }
    (ports[0], ports[1], probes)
}

fn serve_page(mut s: TcpStream, probes: &Probes) {
    s.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut buf = [0u8; 8192];
    let n = s.read(&mut buf).unwrap_or(0);
    let req = String::from_utf8_lossy(&buf[..n]).to_string();
    let target = req.split_whitespace().nth(1).unwrap_or("/").to_string();
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let role = query.split('&').find_map(|kv| kv.strip_prefix("role=").or_else(|| kv.strip_prefix("from="))).unwrap_or("").to_string();
    let cookie = req.lines().find_map(|l| l.strip_prefix("Cookie: ").or_else(|| l.strip_prefix("cookie: "))).unwrap_or("").trim().to_string();
    let mut extra = String::new();
    let (ctype, body): (&str, Vec<u8>) = match path {
        "/page" => {
            match role.as_str() {
                "normal" => extra += "Set-Cookie: n=1; Path=/\r\n",
                "agent" => extra += "Set-Cookie: a=1; Path=/\r\n",
                _ if !role.is_empty() => extra += &format!("Set-Cookie: {role}=1; Path=/\r\n"),
                _ => {}
            }
            (
                "text/html",
                format!("<title>Page {role}</title><h1>Page {role}</h1><script>setInterval(()=>fetch('/probe?from={role}',{{credentials:'include'}}),400)</script>").into_bytes(),
            )
        }
        "/probe" => {
            probes.lock().unwrap().push((role, cookie));
            ("text/plain", b"ok".to_vec())
        }
        "/enter" => ("text/html", b"<title>Enter</title><h1>Welcome back</h1><form action=/code><input name=user><input type=password name=pw><button>Go</button></form>".to_vec()),
        "/code" => ("text/html", b"<title>One more step</title><h1>Enter the code we sent you</h1><form action=/home><input autocomplete=one-time-code><button>Go</button></form>".to_vec()),
        "/home" => ("text/html", b"<title>Your home</title><h1>Hello Ada</h1>".to_vec()),
        "/plain" => ("text/html", b"<title>Plain page</title><h1>Hello</h1><button>Go</button>".to_vec()),
        "/frames" => {
            let other: u16 = query.split('&').find_map(|kv| kv.strip_prefix("other=")).and_then(|v| v.parse().ok()).unwrap_or(0);
            (
                "text/html",
                format!(
                    "<title>Frames page</title><h1>Outer</h1><iframe src=\"/inner\"></iframe>\
                     <iframe src=\"http://127.0.0.1:{other}/inner?tag=cross\"></iframe>"
                )
                .into_bytes(),
            )
        }
        "/inner" => (
            "text/html",
            b"<title>Inner</title><input aria-label=\"Card number\" id=\"card\"><button id=\"pay\" onclick=\"localStorage.setItem('clicked','yes')\">Pay</button>".to_vec(),
        ),
        "/popup" => ("text/html", b"<title>Popup page</title><button onclick=\"window.open('/plain','_blank')\">Open one</button>".to_vec()),
        "/fetch" => ("text/html", b"<title>Fetch page</title><script>fetch('/api').then(r=>r.text())</script>".to_vec()),
        "/api" => ("application/json", br#"{"ok":true,"items":[1,2,3]}"#.to_vec()),
        "/state" => {
            extra += "Set-Cookie: s=1; Path=/\r\n";
            ("text/html", b"<title>State page</title><script>localStorage.setItem('who','agent')</script>".to_vec())
        }
        "/upload" => ("text/html", b"<title>Upload page</title><input type=file id=f name=f aria-label=Pick><div id=out></div>".to_vec()),
        "/steps" => (
            "text/html",
            b"<title>Steps</title><h1>Steps</h1>\
              <button data-n=\"0\" onclick=\"this.dataset.n=+this.dataset.n+1;this.textContent='Step '+this.dataset.n\">Step 0</button>\
              <button onclick=\"const b=document.createElement('button');b.textContent='Extra';document.body.append(b)\">Add</button>\
              <a href=\"/plain\">Away</a>"
                .to_vec(),
        ),
        "/file.bin" => {
            extra += "Content-Disposition: attachment; filename=\"file.bin\"\r\n";
            ("application/octet-stream", vec![7u8; 4096])
        }
        "/list" => (
            "text/html",
            b"<title>Products</title><h1>Products</h1><ul>\
              <li class=p><a href=\"/item/1\">Kettle One</a><span class=price>20.99</span></li>\
              <li class=p><a href=\"/item/2\">Kettle Two</a><span class=price>21.99</span></li>\
              <li class=p><a href=\"/item/3\">Kettle Three</a><span class=price>22.99</span></li>\
              </ul>"
                .to_vec(),
        ),
        _ => ("text/plain", b"not found".to_vec()),
    };
    let code = if matches!(
        path,
        "/page" | "/probe" | "/plain" | "/enter" | "/code" | "/home" | "/upload" | "/file.bin" | "/frames" | "/inner" | "/popup" | "/fetch" | "/api" | "/state" | "/steps" | "/list"
    ) {
        "200 OK"
    } else {
        "404 Not Found"
    };
    let head = format!("HTTP/1.1 {code}\r\nContent-Type: {ctype}\r\n{extra}Cache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = s.write_all(head.as_bytes());
    let _ = s.write_all(&body);
}

fn random_hex48() -> String {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    format!("{n:024x}{:024x}", n.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

#[test]
#[ignore = "starts real headless Lumens; run with --ignored"]
fn the_agent_door() {
    let (p1, p2, probes) = site();
    let page = |port: u16, path: &str| format!("http://127.0.0.1:{port}{path}");

    head("1. agent switch off");
    {
        let off = Lumen::start("off", 47631, json!({"agent": true}), &[], &[("LUMEN_TEST_AGENT_OFF", "1")], false);
        let d = &off.door;
        let init = d.rpc(None, "initialize", json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": "x"}}));
        assert_eq!(init.code, 503, "initialize with the door shut");
        assert_eq!(d.rpc(Some("whatever"), "tools/list", json!({})).code, 503, "tools/list with the door shut");
        assert_eq!(d.rpc(Some("whatever"), "tools/call", json!({"name": "browser_tabs", "arguments": {}})).code, 503, "tools/call with the door shut");
        assert_eq!(d.rpc(None, "ping", json!({})).code, 503);
        say("initialize, tools/list, tools/call and ping all get 503");
        let head = d.head("POST", "/mcp", &d.host(), Some("Bearer nope"), None, None);
        assert_eq!(http(d.port, &head, "{}", None).code, 503);
    }

    let normal_tab = page(p1, "/page?role=normal");
    let lumen = Lumen::start("main", 47632, json!({"agent": true}), &[normal_tab], &[("LUMEN_AGENT_SESSION_SECS", "10")], true);
    let d = lumen.door.clone();

    head("2. the door: token, host, origin");
    {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string();
        let none = http(d.port, &d.head("POST", "/mcp", &d.host(), None, None, None), &body, None);
        assert_eq!(none.code, 401, "no token");
        let wrong = http(d.port, &d.head("POST", "/mcp", &d.host(), Some(&format!("Bearer {}", "0".repeat(d.token.len()))), None, None), &body, None);
        assert_eq!(wrong.code, 401, "wrong token, same length");
        let short = http(d.port, &d.head("POST", "/mcp", &d.host(), Some("Bearer x"), None, None), &body, None);
        assert_eq!(short.code, 401, "wrong token, short");
        let basic = http(d.port, &d.head("POST", "/mcp", &d.host(), Some(&d.token), None, None), &body, None);
        assert_eq!(basic.code, 401, "the token without 'Bearer'");
        say("missing or wrong token: 401");
        for host in ["evil.example", &format!("evil.example:{}", d.port), "127.0.0.1", &format!("127.0.0.1:{}.evil.example", d.port), "localhost"] {
            let r = http(d.port, &d.head("POST", "/mcp", host, Some(&d.auth()), None, None), &body, None);
            assert_eq!(r.code, 403, "Host {host}");
        }
        for origin in ["http://evil.example", "null", &format!("http://evil-127.0.0.1:{}", d.port), &format!("https://127.0.0.1:{}", d.port)] {
            let r = http(d.port, &d.head("POST", "/mcp", &d.host(), Some(&d.auth()), Some(origin), None), &body, None);
            assert_eq!(r.code, 403, "Origin {origin}");
        }
        let own_origin = format!("http://127.0.0.1:{}", d.port);
        let r = http(d.port, &d.head("POST", "/mcp", &d.host(), Some(&d.auth()), Some(&own_origin), None), &body, None);
        assert_eq!(r.code, 200, "the door's own origin is fine");
        say("bad Host or Origin: 403 (even with the right token)");
        assert_eq!(http(d.port, &d.head("POST", "/elsewhere", &d.host(), Some(&d.auth()), None, None), &body, None).code, 404);
        assert_eq!(http(d.port, &d.head("GET", "/mcp", &d.host(), Some(&d.auth()), None, None), "", None).code, 405);
        assert_eq!(http(d.port, &d.head("POST", "/mcp", &d.host(), Some(&d.auth()), None, None), "", Some(2_000_000)).code, 413);
        assert_eq!(http(d.port, &d.head("POST", "/mcp", &d.host(), Some(&d.auth()), None, None), "{not json", None).code, 400);
    }

    head("3. sessions are Lumen's to hand out");
    let a = d.init("claude-code");
    let b = d.init("claude-code");
    let alive = Alive::new(&d);
    alive.add(&a);
    alive.add(&b);
    {
        assert_ne!(a, b, "same label, two sessions");
        for id in [&a, &b] {
            assert!(id.len() >= 32 && id.chars().all(|c| c.is_ascii_hexdigit()), "session id {id}");
        }
        let no_header = d.rpc(None, "tools/list", json!({}));
        assert_eq!(no_header.code, 400, "{}", no_header.body);
        assert_eq!(d.rpc(None, "ping", json!({})).code, 200, "ping needs no session");
        for fake in ["claude-code", "default", "cli", "cli-t1", &random_hex48(), &a[..a.len() - 1]] {
            let r = d.rpc(Some(fake), "tools/list", json!({}));
            assert_eq!(r.code, 404, "session {fake:?}: {}", r.body);
            assert!(r.json()["error"]["message"].as_str().unwrap_or("").contains("session"), "an MCP error body: {}", r.body);
            assert_eq!(d.rpc(Some(fake), "tools/call", json!({"name": "browser_tabs", "arguments": {}})).code, 404);
            assert_eq!(d.rpc(Some(fake), "ping", json!({})).code, 404);
            let head = d.head("DELETE", "/mcp", &d.host(), Some(&d.auth()), None, Some(fake));
            assert_eq!(http(d.port, &head, "", None).code, 404, "DELETE {fake:?}");
        }
        say("unknown session ids: 404 with an MCP error (tools/list, tools/call, ping, DELETE)");
        let t = d.rpc(Some(&a), "tools/list", json!({}));
        assert_eq!(t.code, 200);
        assert!(t.json()["result"]["tools"].as_array().is_some_and(|t| t.len() >= 30));
    }

    head("3b. a userscript the person put in runs in their page, never in an agent's tab");
    {
        let state = d.state(&a);
        let person = state.iter().find(|t| t["agent"] == false && t["url"].as_str().unwrap_or("").contains("role=normal")).expect("the person's tab").clone();
        let person_tab = person["id"].as_u64().unwrap();
        d.tool(&a, "browser_test_grant", json!({"tab": person_tab})).unwrap();
        let snap = d.tool(&a, "browser_snapshot", json!({"tab": person_tab})).expect("the person's page");
        assert!(snap.contains("Userscript ran"), "the userscript did not run in the person's page:\n{snap}");
        let mine = d.open(&a, &page(p1, "/page?role=normal"));
        let snap = d.tool(&a, "browser_snapshot", json!({"tab": mine})).unwrap();
        assert!(!snap.contains("Userscript ran"), "a userscript ran in an agent's tab:\n{snap}");
        say("the script marked the person's page, and stayed out of the agent's tab");
        d.tool(&a, "browser_close", json!({"tab": mine})).unwrap();
        d.tool(&a, "browser_test_grant", json!({"tab": person_tab})).unwrap();
    }

    head("4. one agent cannot reach another's tabs");
    let a_tab = d.open(&a, &page(p1, "/plain"));
    {
        assert!(d.has_tab(&a, a_tab));
        assert!(!d.has_tab(&b, a_tab), "B lists A's tab");
        assert_eq!(d.tabs(&b).len(), 0);
        let own: Value = serde_json::from_str(&d.tool(&a, "browser_status", json!({})).unwrap()).unwrap();
        assert_eq!(own["tabs"].as_array().map(|t| t.iter().map(|t| t["tab"].clone()).collect::<Vec<_>>()), Some(vec![json!(a_tab)]), "{own}");
        let other: Value = serde_json::from_str(&d.tool(&b, "browser_status", json!({})).unwrap()).unwrap();
        assert_eq!(other, json!({"tabs": [], "handoff": null, "downloads": []}), "B's status shows only B's things");
        for (tool, args) in [
            ("browser_snapshot", json!({"tab": a_tab})),
            ("browser_read", json!({"tab": a_tab})),
            ("browser_click", json!({"tab": a_tab, "ref": "e1"})),
            ("browser_type", json!({"tab": a_tab, "ref": "e1", "text": "x"})),
            ("browser_navigate", json!({"tab": a_tab, "url": "https://example.com"})),
            ("browser_eval", json!({"tab": a_tab, "script": "return 1"})),
            ("browser_screenshot", json!({"tab": a_tab})),
            ("browser_console", json!({"tab": a_tab})),
            ("browser_show", json!({"tab": a_tab})),
            ("browser_handoff", json!({"tab": a_tab, "message": "hi"})),
            ("browser_close", json!({"tab": a_tab})),
        ] {
            let e = d.tool(&b, tool, args).expect_err(&format!("B must not {tool} A's tab"));
            assert!(e.contains("no tab"), "{tool}: {e}");
        }
        let still = d.tool(&a, "browser_snapshot", json!({"tab": a_tab})).expect("A still has its tab");
        assert!(still.contains("Plain page"), "{still}");
        let head = d.head("POST", "/mcp", &d.host(), Some(&d.auth()), None, Some(&a));
        let init = http(d.port, &head, &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"clientInfo": {"name": "claude-code"}}}).to_string(), None);
        let c = init.headers.get("mcp-session-id").cloned().unwrap();
        assert_ne!(c, a, "an initialize that names a session still gets a new one");
        assert!(!d.has_tab(&c, a_tab));
        say("B (and a client that named A's session) cannot list, read, click, type, navigate, eval, show, hand off or close A's tab");
    }

    head("5. eval: own tabs of the isolated profile only");
    {
        let t = d.tool(&a, "browser_eval", json!({"tab": a_tab, "script": "return document.title"})).expect("eval in own tab");
        assert!(t.contains("Plain page"), "{t}");
        let state = d.state(&a);
        let people: Vec<&Value> = state.iter().filter(|t| t["agent"] == false).collect();
        assert!(!people.is_empty(), "the restored tab of the person is there: {state:?}");
        for t in people {
            let e = d.tool(&a, "browser_eval", json!({"tab": t["id"], "script": "return document.cookie"})).expect_err("eval in the person's tab");
            assert!(e.contains("no tab") && e.contains("Let agents use this tab"), "{e}");
        }
        say("eval in a tab that is not the agent's: refused, and the error says how the person allows tabs");
    }

    head("6. upload is off by default; file: pages and magnets are not for agents");
    {
        let up = d.open(&a, &page(p1, "/upload"));
        let snap = d.tool(&a, "browser_snapshot", json!({"tab": up})).unwrap();
        let line = snap.lines().find(|l| l.contains("file") && l.contains("[ref=")).unwrap_or_else(|| panic!("no file input in: {snap}"));
        let file_ref = line.split("[ref=").nth(1).unwrap().trim_end_matches(']').to_string();
        let secret = lumen.dir.join("secret.txt");
        std::fs::write(&secret, "do not send").unwrap();
        let e = d.tool(&a, "browser_upload", json!({"tab": up, "ref": file_ref, "paths": [secret.display().to_string()]})).expect_err("upload while off");
        assert!(e.contains("agent_upload") && e.contains("Let agents upload files"), "{e}");
        say("browser_upload while off: refused, names the setting");
        for url in ["file:///C:/Windows/win.ini", "edge://settings", "about:config", "magnet:?xt=urn:btih:abc"] {
            let e = d.tool(&a, "browser_open", json!({"url": url})).expect_err(url);
            assert!(e.contains("does not open"), "{url}: {e}");
            let e = d.tool(&a, "browser_navigate", json!({"tab": up, "url": url})).expect_err(url);
            assert!(e.contains("does not open"), "{url}: {e}");
        }
        for url in ["magnet:?xt=urn:btih:abc", "file:///C:/Windows/win.ini", "ftp://example.com/x"] {
            let e = d.tool(&a, "browser_download", json!({"url": url})).expect_err(url);
            assert!(e.contains("http(s)"), "{url}: {e}");
        }
        say("file:, edge:, about:, magnet: pages and non-http downloads: refused");
        d.tool(&a, "browser_close", json!({"tab": up})).unwrap();
    }

    head("7. profile isolation: cookies do not cross");
    {
        poll("the person's page to ask /probe", 60, || probes.lock().unwrap().iter().any(|(who, c)| who == "normal" && c.contains("n=1")));
        let before = probes.lock().unwrap().len();
        let tab = d.open(&a, &page(p1, "/page?role=agent"));
        poll("the agent's page to ask /probe", 45, || probes.lock().unwrap().iter().filter(|(who, _)| who == "agent").count() >= 3);
        let seen = probes.lock().unwrap().len();
        poll("the person's page to ask again", 40, || {
            d.ping(&a);
            probes.lock().unwrap().iter().skip(seen).filter(|(who, _)| who == "normal").count() >= 2
        });
        let log = probes.lock().unwrap().clone();
        assert!(before > 0);
        let agent: Vec<_> = log.iter().filter(|(w, _)| w == "agent").collect();
        let person: Vec<_> = log.iter().filter(|(w, _)| w == "normal").collect();
        assert!(agent.iter().all(|(_, c)| c.contains("a=1") && !c.contains("n=1")), "an agent tab carried the person's cookie: {agent:?}");
        assert!(person.iter().all(|(_, c)| c.contains("n=1") && !c.contains("a=1")), "the person's tab carried the agent's cookie: {person:?}");
        let js = d.tool(&a, "browser_eval", json!({"tab": tab, "script": "return document.cookie"})).unwrap();
        assert!(js.contains("a=1") && !js.contains("n=1"), "document.cookie in the agent tab: {js}");
        say(&format!("{} agent probes carried a=1 only; {} person probes carried n=1 only", agent.len(), person.len()));
        d.tool(&a, "browser_close", json!({"tab": tab})).unwrap();
    }

    head("7b. one profile per agent: its own cookies, its own folder, gone when the session ends");
    {
        let one = d.init("agent-one");
        let two = d.init("agent-two");
        alive.add(&one);
        alive.add(&two);
        let t1 = d.open(&one, &page(p1, "/page?role=one"));
        let t2 = d.open(&two, &page(p1, "/page?role=two"));
        let cookie = |sid: &str, tab: u64| d.tool(sid, "browser_eval", json!({"tab": tab, "script": "return document.cookie"})).unwrap_or_default();
        poll("agent one's cookie", 30, || cookie(&one, t1).contains("one=1"));
        poll("agent two's cookie", 30, || cookie(&two, t2).contains("two=1"));
        assert!(!cookie(&one, t1).contains("two=1"), "one carries two's cookie: {}", cookie(&one, t1));
        assert!(!cookie(&two, t2).contains("one=1"), "two carries one's cookie: {}", cookie(&two, t2));
        poll("both agents' probes", 45, || {
            let log = probes.lock().unwrap();
            log.iter().any(|(w, c)| w == "one" && c.contains("one=1")) && log.iter().any(|(w, c)| w == "two" && c.contains("two=1"))
        });
        let log = probes.lock().unwrap().clone();
        let mine: Vec<&(String, String)> = log.iter().filter(|(w, _)| w == "one" || w == "two").collect();
        for (who, c) in &mine {
            let other = if who == "one" { "two=1" } else { "one=1" };
            assert!(!c.contains(other), "{who} carried {other}: {c}");
        }
        say(&format!("{} probes: two agents, two cookie jars, no cookie of the other's", mine.len()));
        let pdf = |sid: &str, tab: u64| -> String {
            let out = d.tool(sid, "browser_pdf", json!({"tab": tab})).expect("pdf");
            out.strip_prefix("saved ").and_then(|s| s.rsplit_once(" (")).map(|(p, _)| p.to_string()).unwrap_or_else(|| panic!("{out}"))
        };
        let f1 = pdf(&one, t1);
        let f2 = pdf(&two, t2);
        let root = lumen.downloads.join("Agent downloads");
        assert!(Path::new(&f1).starts_with(&root), "{f1} is not under {}", root.display());
        assert!(Path::new(&f2).starts_with(&root), "{f2} is not under {}", root.display());
        assert_ne!(Path::new(&f1).parent(), Path::new(&f2).parent(), "two agents, two folders: {f1} and {f2}");
        say(&format!("pdfs went to {} and {} — one folder each", Path::new(&f1).parent().unwrap().display(), Path::new(&f2).parent().unwrap().display()));
        let prof = d.tool(&two, "browser_test_profile", json!({"tab": t2})).expect("profile");
        let prof: Value = serde_json::from_str(&prof).unwrap_or(Value::Null);
        let path = prof["path"].as_str().unwrap_or_default().to_string();
        assert!(path.contains("WebView2") && path.contains(&lumen.dir.display().to_string()), "the profile lives in this test's own data folder: {prof}");
        let head = d.head("DELETE", "/mcp", &d.host(), Some(&d.auth()), None, Some(&two));
        assert_eq!(http(d.port, &head, "", None).code, 200, "goodbye");
        assert_eq!(d.ping(&two), 404, "an ended session is unknown");
        let key = &two[..12];
        poll("the ended profile to be queued for deletion", 20, || {
            std::fs::read_to_string(lumen.state_file("agent_purge.json")).map(|t| t.contains(key)).unwrap_or(false)
        });
        assert!(!d.tabs(&a).is_empty(), "the other agent is untouched");
        say(&format!("ending agent two wiped its profile data now and queued {path} for deletion at the next start"));
        assert!(cookie(&one, t1).contains("one=1"), "agent one lost its cookie with agent two's folder");
        assert!(Path::new(&f1).exists());
        let run = |args: &[&str]| -> (i32, String) {
            let out = Command::new(LUMEN_AGENT).args(args).env("LUMEN_DATA", &lumen.dir).stdin(Stdio::null()).output().expect("lumen-agent");
            (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr))
        };
        let tab_of = |out: &str| -> u64 { out.lines().next().and_then(|l| l.strip_prefix("tab ")).and_then(|n| n.trim().parse().ok()).unwrap_or_else(|| panic!("{out}")) };
        let (code, out) = run(&["--session", "kept", "open", &format!("url={}", page(p1, "/page?role=keep")), "background=true"]);
        assert_eq!(code, 0, "{out}");
        let kt = tab_of(&out);
        let (_, seen) = run(&["--session", "kept", "eval", &format!("tab={kt}"), "script=return document.cookie"]);
        assert!(seen.contains("keep=1"), "the kept session logged in: {seen}");
        let id_file = lumen.state_file("agent_sessions").join("kept.id");
        let kept_id = std::fs::read_to_string(&id_file).expect("the named session's id file").trim().to_string();
        let head = d.head("DELETE", "/mcp", &d.host(), Some(&d.auth()), None, Some(&kept_id));
        assert_eq!(http(d.port, &head, "", None).code, 200);
        thread::sleep(Duration::from_millis(600));
        let (code, out) = run(&["--session", "kept", "open", &format!("url={}", page(p1, "/page?role=keep")), "background=true"]);
        assert_eq!(code, 0, "{out}");
        let kt2 = tab_of(&out);
        poll("the kept profile's cookie", 30, || {
            let (_, c) = run(&["--session", "kept", "eval", &format!("tab={kt2}"), "script=return document.cookie"]);
            c.contains("keep=1")
        });
        say("a named session (--session NAME) kept its profile: the next run started logged in");
        let _ = run(&["--session", "kept", "close", &format!("tab={kt2}")]);
        d.tool(&one, "browser_close", json!({"tab": t1})).unwrap();
    }

    head("7c. frames, response bodies, saved state, popups, records, pause");
    {
        let f = d.open(&a, &format!("{}?other={p2}", page(p1, "/frames")));
        let snap = d.tool(&a, "browser_snapshot", json!({"tab": f})).expect("snapshot with frames");
        assert!(snap.contains("Frame 1:") && snap.contains("Frame 2:"), "both frames are in it:\n{snap}");
        assert!(snap.contains("Card number"), "{snap}");
        let mine = snap
            .lines()
            .find(|l| l.starts_with("Frame ") && l.contains(&format!(":{p1}/inner")))
            .unwrap_or_else(|| panic!("no frame of {p1} in:\n{snap}"));
        let num = mine.trim_start_matches("Frame ").split(':').next().unwrap_or("1").trim();
        let line = snap
            .lines()
            .find(|l| l.contains(&format!("[ref=f{num}e")) && l.contains("Card number"))
            .unwrap_or_else(|| panic!("no Card number field in frame {num}:\n{snap}"));
        let fref = line.split("[ref=").nth(1).unwrap().trim_end_matches(']').to_string();
        assert!(fref.starts_with(&format!("f{num}e")), "a frame ref wears its frame number: {fref}");
        d.tool(&a, "browser_type", json!({"tab": f, "ref": fref, "text": "4242"})).expect("type into a frame");
        let again = d.tool(&a, "browser_snapshot", json!({"tab": f})).expect("snapshot again");
        assert!(again.contains("value=\"4242\""), "the frame's field holds it:\n{again}");
        let pay = again
            .lines()
            .find(|l| l.contains("button \"Pay\"") && l.contains(&format!("[ref=f{num}e")))
            .unwrap_or_else(|| panic!("no Pay button in frame {num}:\n{again}"));
        let pref = pay.split("[ref=").nth(1).unwrap().trim_end_matches(']').to_string();
        d.tool(&a, "browser_click", json!({"tab": f, "ref": pref})).expect("click in a frame");
        let clicked = d.tool(&a, "browser_eval", json!({"tab": f, "script": "return localStorage.getItem('clicked')"})).unwrap_or_default();
        assert!(clicked.contains("yes"), "the frame's button ran: {clicked}");
        say("the snapshot entered a same-origin and a cross-origin iframe; typing and clicking by a frame ref worked");
        d.tool(&a, "browser_close", json!({"tab": f})).unwrap();

        let fetch = d.open(&a, &page(p1, "/fetch"));
        poll("the fetch to be recorded", 20, || {
            d.tool(&a, "browser_network", json!({"tab": fetch})).unwrap_or_default().contains("/api")
        });
        let list = d.tool(&a, "browser_network", json!({"tab": fetch})).unwrap();
        let num: u64 = list
            .lines()
            .find(|l| l.contains("/api"))
            .and_then(|l| l.trim_start().strip_prefix('#'))
            .and_then(|r| r.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("no #number for /api in:\n{list}"));
        let body = d.tool(&a, "browser_network_body", json!({"tab": fetch, "index": num})).expect("response body");
        assert!(body.contains("\"ok\":true") && body.contains("json"), "{body}");
        let e = d.tool(&a, "browser_network_body", json!({"tab": fetch, "url": "nothing-like-this"})).expect_err("no such request");
        assert!(e.contains("no such request"), "{e}");
        say(&format!("browser_network_body #{num}: {}", body.lines().next().unwrap_or("")));
        d.tool(&a, "browser_close", json!({"tab": fetch})).unwrap();

        let st = d.open(&a, &page(p1, "/state"));
        let saved = d.tool(&a, "browser_state_save", json!({"tab": st, "name": "logged-in"})).expect("save state");
        assert!(saved.contains("cookies") && saved.contains("storage"), "{saved}");
        let loader = d.init("state-loader");
        alive.add(&loader);
        let st2 = d.open(&loader, &page(p1, "/state"));
        poll("the loader to have its own cookie", 20, || {
            d.tool(&loader, "browser_eval", json!({"tab": st2, "script": "return document.cookie"})).unwrap_or_default().contains("s=1")
        });
        d.tool(&loader, "browser_eval", json!({"tab": st2, "script": "document.cookie='s=; Max-Age=0; path=/'; localStorage.clear(); return 1"})).unwrap();
        let loaded = d.tool(&loader, "browser_state_load", json!({"tab": st2, "name": "logged-in"})).expect("load state");
        assert!(loaded.contains("cookies loaded") && loaded.contains("storage keys"), "{loaded}");
        poll("the loaded cookie", 20, || {
            d.tool(&loader, "browser_eval", json!({"tab": st2, "script": "return document.cookie"})).unwrap_or_default().contains("s=1")
        });
        let stored = d.tool(&loader, "browser_eval", json!({"tab": st2, "script": "return localStorage.getItem('who')"})).unwrap_or_default();
        assert!(stored.contains("agent"), "the storage key came too: {stored}");
        say("a state saved by one agent loaded into another session's own profile");
        d.tool(&loader, "browser_close", json!({"tab": st2})).unwrap();
        d.tool(&a, "browser_close", json!({"tab": st})).unwrap();

        let pop = d.open(&a, &page(p1, "/popup"));
        let snap = d.tool(&a, "browser_snapshot", json!({"tab": pop})).unwrap();
        let bref = snap.lines().find(|l| l.contains("Open one")).and_then(|l| l.split("[ref=").nth(1)).map(|r| r.trim_end_matches(']').to_string()).unwrap_or_else(|| panic!("{snap}"));
        let clicked = d.tool(&a, "browser_click", json!({"tab": pop, "ref": bref})).expect("the popup button");
        assert!(clicked.contains("new tab"), "the popup is reported: {clicked}");
        let new_tab: u64 = clicked
            .lines()
            .find_map(|l| l.strip_prefix("new tab "))
            .and_then(|r| r.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("no tab id in: {clicked}"));
        assert!(d.has_tab(&a, new_tab), "the popup is this agent's tab");
        assert!(d.tool(&a, "browser_snapshot", json!({"tab": new_tab})).unwrap().contains("Plain page"));
        say(&format!("the click opened tab {new_tab}: reported in the answer and owned by the same session"));
        d.tool(&a, "browser_close", json!({"tab": new_tab})).unwrap();
        d.tool(&a, "browser_close", json!({"tab": pop})).unwrap();

        d.tool(&a, "browser_record_start", json!({"name": "checkout"})).expect("record");
        let rec_tab = d.open(&a, &page(p1, "/plain"));
        let snap = d.tool(&a, "browser_snapshot", json!({"tab": rec_tab})).unwrap();
        let gref = snap.lines().find(|l| l.contains("Go")).and_then(|l| l.split("[ref=").nth(1)).map(|r| r.trim_end_matches(']').to_string()).unwrap_or_else(|| panic!("{snap}"));
        d.tool(&a, "browser_click", json!({"tab": rec_tab, "ref": gref})).expect("click in the recording");
        let stopp = d.tool(&a, "browser_record_stop", json!({})).expect("stop");
        assert!(stopp.contains("checkout.json") && stopp.contains("3 steps"), "{stopp}");
        let replayed = d.tool(&a, "browser_replay", json!({"name": "checkout"})).expect("replay");
        assert!(replayed.contains("replayed 3 steps"), "{replayed}");
        assert!(d.tabs(&a).len() >= 2, "the replay's tab is here");
        say("three recorded calls replayed onto a tab the replay opened itself");
        for t in d.tabs(&a) {
            let id = t["tab"].as_u64().unwrap_or(0);
            if id != rec_tab {
                let _ = d.tool(&a, "browser_close", json!({"tab": id}));
            }
        }

        let pz = d.init("paused-run");
        alive.add(&pz);
        let pt = d.open(&pz, &page(p1, "/plain"));
        d.tool(&pz, "browser_test_pause", json!({"paused": true})).expect("pause");
        for (tool, args) in [("browser_snapshot", json!({"tab": pt})), ("browser_click", json!({"tab": pt, "x": 1, "y": 1})), ("browser_eval", json!({"tab": pt, "script": "return 1"}))] {
            let e = d.tool(&pz, tool, args).expect_err(tool);
            assert!(e.contains("paused") && e.contains("browser_handoff"), "{tool}: {e}");
        }
        let waiter = {
            let (d, pz) = (d.clone(), pz.clone());
            thread::spawn(move || d.tool(&pz, "browser_handoff", json!({"tab": pt, "message": "may I have it back?"})))
        };
        poll("the paused run's handoff to be waiting", 20, || d.tool(&b, "browser_test_done", json!({})).is_ok());
        assert!(waiter.join().unwrap().is_ok(), "handoff from a paused run");
        d.tool(&pz, "browser_test_pause", json!({"paused": false})).expect("resume");
        assert!(d.tool(&pz, "browser_snapshot", json!({"tab": pt})).is_ok());
        say("a paused run got drive_paused on everything but browser_handoff, and went on after Done");
        d.tool(&pz, "browser_close", json!({"tab": pt})).unwrap();
    }

    head("7d. snapshots: a diff says what a click changed, and a ref outlives its snapshot");
    {
        let tab = d.open(&a, &page(p1, "/steps"));
        let snap = d.tool(&a, "browser_snapshot", json!({"tab": tab, "interactive": true})).expect("snapshot");
        let ref_of = |snap: &str, words: &[&str]| -> String {
            let line = snap.lines().find(|l| words.iter().all(|w| l.contains(w)) && l.contains("[ref=")).unwrap_or_else(|| panic!("no {words:?} in:\n{snap}"));
            line.split("[ref=").nth(1).unwrap().trim_end_matches(']').to_string()
        };
        let step = ref_of(&snap, &["button \"Step 0\""]);
        let add = ref_of(&snap, &["button \"Add\""]);
        d.tool(&a, "browser_click", json!({"tab": tab, "ref": step})).expect("click");
        let diff = d.tool(&a, "browser_snapshot", json!({"tab": tab, "interactive": true, "diff": true})).expect("diff");
        assert!(diff.contains("1 removed, 1 added"), "{diff}");
        assert!(diff.contains(&format!("- button \"Step 0\" [ref={step}]")), "{diff}");
        assert!(diff.contains(&format!("+ button \"Step 1\" [ref={step}]")), "the change keeps the same ref: {diff}");
        assert!(diff.contains("lines unchanged") && !diff.contains("Title:"), "only the change comes back: {diff}");
        say(&format!("one click, one line: {diff:?}"));
        d.tool(&a, "browser_click", json!({"tab": tab, "ref": step})).expect("the same ref again");
        let diff = d.tool(&a, "browser_snapshot", json!({"tab": tab, "interactive": true, "diff": true})).expect("diff again");
        assert!(diff.contains("+ button \"Step 2\""), "{diff}");
        d.tool(&a, "browser_click", json!({"tab": tab, "ref": add})).expect("add a button");
        let added = d.tool(&a, "browser_snapshot", json!({"tab": tab, "interactive": true, "diff": true})).expect("diff after adding");
        assert!(added.contains("0 removed, 1 added") && added.contains("+ button \"Extra\""), "{added}");
        assert!(!added.contains(&format!("button \"Extra\" [ref={step}]")), "a new element took an old ref: {added}");
        say("an added button got a number no snapshot had used");
        d.tool(&a, "browser_navigate", json!({"tab": tab, "url": page(p1, "/plain")})).expect("navigate");
        let moved = d.tool(&a, "browser_snapshot", json!({"tab": tab, "diff": true})).expect("diff after a navigation");
        assert!(moved.contains("full snapshot") && moved.contains("Plain page"), "{moved}");
        say("the page navigated; the diff came back as the whole page and said so");
        d.tool(&a, "browser_close", json!({"tab": tab})).unwrap();
    }

    head("7e. browser_extract: a list as JSON, one object without items, refused arguments");
    {
        let tab = d.open(&a, &page(p1, "/list"));
        let out = d.tool(
            &a,
            "browser_extract",
            json!({"tab": tab, "items": "li.p", "fields": {"name": "a", "price": ".price", "href": {"selector": "a", "attr": "href"}}}),
        )
        .expect("extract");
        assert!(out.starts_with("3 items"), "{out}");
        assert!(out.contains("\"name\":\"Kettle Two\"") && out.contains("\"price\":\"21.99\""), "{out}");
        assert!(out.contains(&format!("\"href\":\"http://127.0.0.1:{p1}/item/2\"")), "href comes back absolute: {out}");
        say(&format!("three items as JSON: {}", out.lines().next().unwrap_or("")));
        let one = d.tool(&a, "browser_extract", json!({"tab": tab, "fields": {"heading": "h1", "names": {"selector": "a", "all": true}, "none": ".nope"}})).expect("one object");
        assert!(one.contains("\"heading\":\"Products\""), "{one}");
        assert!(one.contains("\"names\":[\"Kettle One\",\"Kettle Two\",\"Kettle Three\"]"), "{one}");
        assert!(one.contains("\"none\":null"), "{one}");
        say("without items: one object; all=true lists every match, a miss is null");
        for bad in [json!({"tab": tab}), json!({"tab": tab, "fields": {}}), json!({"tab": tab, "fields": {"x": {"attr": "href"}}})] {
            let e = d.tool(&a, "browser_extract", bad).expect_err("bad extract");
            assert!(e.contains("fields") || e.contains("selector"), "{e}");
        }
        say("no fields, and a field without a selector: refused");
        d.tool(&a, "browser_close", json!({"tab": tab})).unwrap();
    }

    head("8. the person's tab: nothing until granted, then steering but never scripting");
    {
        let state = d.state(&a);
        let person = state.iter().find(|t| t["agent"] == false && t["url"].as_str().unwrap_or("").contains("role=normal")).expect("the person's tab").clone();
        let n = person["id"].as_u64().unwrap();
        let e = d.tool(&a, "browser_snapshot", json!({"tab": n})).expect_err("not granted yet");
        assert!(e.contains("no tab"), "{e}");
        assert!(!d.tool(&a, "browser_status", json!({})).unwrap().contains("role=normal"), "the person's tab shows in an agent's status");
        let g = d.tool(&a, "browser_test_grant", json!({"tab": n})).expect("grant");
        assert!(g.contains("\"granted\":true"), "{g}");
        let snap = d.tool(&a, "browser_snapshot", json!({"tab": n})).expect("a granted tab can be read");
        assert!(snap.contains("Page normal"), "{snap}");
        assert!(d.tabs(&a).iter().any(|t| t["tab"] == n && t["yours"] == false), "a granted tab shows up in browser_tabs, marked not yours");
        for (tool, args, want) in [
            ("browser_eval", json!({"tab": n, "script": "return document.cookie"}), "never in the person's tab"),
            ("browser_upload", json!({"tab": n, "ref": "e1", "paths": ["x"]}), "never in the person's tab"),
            ("browser_close", json!({"tab": n}), "never in the person's tab"),
            ("browser_resize", json!({"tab": n, "device": "mobile"}), "never in the person's tab"),
        ] {
            let e = d.tool(&a, tool, args).expect_err(tool);
            assert!(e.contains(want), "{tool}: {e}");
        }
        assert!(d.tool(&a, "browser_find", json!({"tab": n, "text": "Page"})).is_ok());
        say("granted tab: snapshot and find work; eval, upload, close, resize are refused");
        let _ = d.tool(&a, "browser_navigate", json!({"tab": n, "url": page(p2, "/plain")}));
        poll("the grant to end", 20, || d.state(&a).iter().any(|t| t["id"] == n && t["granted"] == false && t["url"].as_str().unwrap_or("").contains(&p2.to_string())));
        let e = d.tool(&a, "browser_snapshot", json!({"tab": n})).expect_err("the grant ended with the site");
        assert!(e.contains("no tab"), "{e}");
        say("moving the tab to another site ended the grant");
        d.tool(&a, "browser_test_grant", json!({"tab": n})).unwrap();
        assert!(d.tool(&a, "browser_snapshot", json!({"tab": n})).is_ok());
        d.tool(&a, "browser_test_grant", json!({"tab": n})).unwrap();
        assert!(d.tool(&a, "browser_snapshot", json!({"tab": n})).is_err());
    }

    head("9. handoff returns the same tab");
    {
        let h = d.init("handoff");
        let tab = d.open(&h, &page(p1, "/plain"));
        let waiter = {
            let (d, h) = (d.clone(), h.clone());
            thread::spawn(move || d.tool(&h, "browser_handoff", json!({"tab": tab, "message": "log in please"})))
        };
        poll("the handoff to be waiting", 20, || d.tool(&b, "browser_test_done", json!({})).is_ok());
        let got = waiter.join().unwrap().expect("handoff");
        assert!(got.contains("the person pressed Done") && got.contains("Plain page") && got.contains(&format!(":{p1}/plain")), "{got}");
        assert!(d.has_tab(&h, tab));
        say("handoff waited, Done was pressed, the snapshot came from the same tab");

        let card = || !serde_json::from_str::<Value>(&d.tool(&h, "browser_status", json!({})).unwrap()).unwrap()["handoff"].is_null();
        let hand = |args: Value| {
            let (d, h) = (d.clone(), h.clone());
            thread::spawn(move || d.tool(&h, "browser_handoff", args))
        };
        let go = |path: &str| d.tool(&h, "browser_navigate", json!({"tab": tab, "url": page(p1, path)})).unwrap();
        go("/enter");
        let waiter = hand(json!({"tab": tab, "message": "log in please", "reason": "login", "timeout_ms": 60000}));
        poll("the login's card", 20, card);
        thread::sleep(Duration::from_secs(4));
        assert!(!waiter.is_finished(), "the password box is still there");
        go("/code");
        thread::sleep(Duration::from_secs(5));
        assert!(!waiter.is_finished(), "a code to type is still the login");
        go("/home");
        let got = waiter.join().unwrap().expect("the login ends by itself");
        assert!(got.contains("the login looks finished") && got.contains("Hello Ada") && !got.contains("pressed Done\n"), "{got}");
        assert!(!card(), "the card went with it");
        say("a login waited through the password and the code, then ended without Done");

        let e = d.tool(&h, "browser_handoff", json!({"tab": tab, "message": "pay", "reason": "confirmation", "until_text": "Thank you"})).unwrap_err();
        assert!(e.contains("reason=login"), "{e}");
        go("/enter");
        let waiter = hand(json!({"tab": tab, "message": "confirm please", "reason": "confirmation", "timeout_ms": 7000}));
        poll("the question's card", 20, card);
        go("/home");
        assert!(waiter.join().unwrap().unwrap_err().contains("did not press Done"), "only a login ends by itself");
        assert!(!card(), "a handoff that ran out of time must not block the next one");
        say("a confirmation waits for Done, and one that ran out of time leaves nothing behind");
        d.tool(&h, "browser_close", json!({"tab": tab})).unwrap();
    }

    head("10. a crashed renderer is reported and recovers on reload");
    {
        let tab = d.open(&a, &page(p1, "/plain"));
        d.tool(&a, "browser_test_crash", json!({"tab": tab})).expect("crash hook");
        poll("the tab to report crashed", 20, || d.tabs(&a).iter().any(|t| t["tab"] == tab && t["crashed"] == true));
        let e = d.tool(&a, "browser_snapshot", json!({"tab": tab})).expect_err("a dead page has no snapshot");
        assert!(e.contains("crashed"), "{e}");
        let again = d.tool(&a, "browser_reload", json!({"tab": tab})).expect("reload brings it back");
        assert!(again.contains("Plain page"), "{again}");
        assert!(d.tabs(&a).iter().any(|t| t["tab"] == tab && t["crashed"] == false));
        say("Page.crash: reported crashed, snapshot says so, reload recovers the page");
        d.tool(&a, "browser_close", json!({"tab": tab})).unwrap();
    }

    head("11. pdf and downloads go to Agent downloads");
    {
        let tab = d.open(&a, &page(p1, "/plain"));
        let out = d.tool(&a, "browser_pdf", json!({"tab": tab})).expect("pdf");
        let path = out.strip_prefix("saved ").and_then(|s| s.rsplit_once(" (")).map(|(p, _)| p.to_string()).unwrap_or_else(|| panic!("{out}"));
        let want = lumen.downloads.join("Agent downloads");
        assert!(Path::new(&path).starts_with(&want), "{path} is not under {}", want.display());
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"%PDF"), "not a PDF");
        say(&format!("pdf: {path}"));
        d.tool(&a, "browser_close", json!({"tab": tab})).unwrap();
        let url = page(p1, "/file.bin");
        let started = d.tool(&a, "browser_download", json!({"url": url}));
        assert!(started.is_ok(), "{started:?}");
        let mut done = None;
        for _ in 0..80 {
            let list = d.tool(&a, "browser_downloads", json!({})).unwrap();
            let rows: Vec<Value> = serde_json::from_str::<Value>(&list).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
            if let Some(r) = rows.iter().find(|r| r["state"] == "done") {
                done = Some(r["path"].as_str().unwrap_or("").to_string());
                break;
            }
            thread::sleep(Duration::from_millis(500));
        }
        match done {
            Some(p) => {
                assert!(Path::new(&p).starts_with(&want), "{p} is not under {}", want.display());
                say(&format!("download: {p}"));
            }
            None if lumen.aria_seeded => panic!("the download never finished although aria2c.exe was in place"),
            None => say("download: there is no aria2 here (none to copy), so the folder was not checked live; the unit tests cover the decision"),
        }
    }

    head("12. lumen-agent --session NAME keeps tabs without letting a name pick a session");
    {
        let run = |args: &[&str]| -> (i32, String) {
            let out = Command::new(LUMEN_AGENT).args(args).env("LUMEN_DATA", &lumen.dir).stdin(Stdio::null()).output().expect("lumen-agent");
            (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr))
        };
        let (code, out) = run(&["--session", "t1", "open", &format!("url={}", page(p1, "/plain")), "background=true"]);
        assert_eq!(code, 0, "{out}");
        let tab: u64 = out.lines().next().and_then(|l| l.strip_prefix("tab ")).and_then(|n| n.trim().parse().ok()).unwrap_or_else(|| panic!("{out}"));
        let (code, out) = run(&["--session", "t1", "tabs"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(&format!("\"tab\": {tab}")), "the named session finds its tab again: {out}");
        let (_, other) = run(&["--session", "t2", "tabs"]);
        assert!(!other.contains(&format!("\"tab\": {tab}")), "another name must not see it: {other}");
        let file = lumen.state_file("agent_sessions").join("t1.id");
        let id = std::fs::read_to_string(&file).expect("the issued id is kept in a file").trim().to_string();
        assert!(id.len() >= 32 && id.chars().all(|c| c.is_ascii_hexdigit()), "{id}");
        for fake in ["cli-t1", "t1", "cli"] {
            assert_eq!(d.rpc(Some(fake), "tools/list", json!({})).code, 404, "{fake}");
        }
        assert!(d.has_tab(&id, tab));
        say("the CLI session lives in agent_sessions/t1.id; the name alone gets 404");
        let _ = d.tool(&id, "browser_close", json!({"tab": tab}));
    }

    head("13. a bridge that dies without goodbye: the session expires, a handoff in wait does not");
    {
        let x = d.init("killed-bridge");
        let keeper = d.init("keeper");
        alive.add(&keeper);
        let xt = d.open(&x, &page(p1, "/plain"));
        let h = d.init("waiting-handoff");
        let ht = d.open(&h, &page(p1, "/plain"));
        let waiter = {
            let (d, h) = (d.clone(), h.clone());
            thread::spawn(move || d.tool(&h, "browser_handoff", json!({"tab": ht, "message": "waiting"})))
        };
        let mut bridge = Bridge::start(&lumen.dir);
        bridge.ask(1, "initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "bridge-test", "version": "1"}}));
        bridge.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        let opened = bridge.call(2, "browser_open", json!({"url": page(p1, "/plain"), "background": true}));
        let bridge_tab: u64 = opened.lines().next().and_then(|l| l.strip_prefix("tab ")).and_then(|n| n.trim().parse().ok()).unwrap_or_else(|| panic!("{opened}"));
        thread::sleep(Duration::from_millis(1000));
        let tab_ids = |d: &Door| -> Vec<u64> { d.state(&keeper).iter().filter_map(|t| t["id"].as_u64()).collect() };
        assert!(tab_ids(&d).contains(&xt) && tab_ids(&d).contains(&bridge_tab));
        let start = Instant::now();
        poll("the silent session's tab to close", 60, || !tab_ids(&d).contains(&xt));
        let took = start.elapsed();
        assert!(took >= Duration::from_secs(5), "it expired too soon: {took:?}");
        assert_eq!(d.ping(&x), 404, "the expired session is unknown now");
        poll("the quiet bridge's tab to close as well", 30, || !tab_ids(&d).contains(&bridge_tab));
        let after = bridge.call(3, "browser_tabs", json!({}));
        assert_eq!(after.trim(), "[]", "a fresh session has no tabs: {after}");
        let reopened = bridge.call(4, "browser_open", json!({"url": page(p1, "/plain"), "background": true}));
        assert!(reopened.starts_with("tab "), "{reopened}");
        say("a quiet bridge came back to a new session by itself (404, initialize again, retry)");
        drop(bridge);
        say(&format!("the silent session's tab closed after about {} s (limit 10 s in this run)", took.as_secs() + 1));
        thread::sleep(Duration::from_secs(11).saturating_sub(start.elapsed()));
        assert!(tab_ids(&d).contains(&ht), "a session that waits on a handoff must keep its tab");
        assert_eq!(d.ping(&h), 200, "and its session");
        d.tool(&keeper, "browser_test_done", json!({})).expect("Done");
        let got = waiter.join().unwrap().expect("the handoff finished");
        assert!(got.contains("the person pressed Done"), "{got}");
        say("a handoff waiting longer than the limit kept its session and tab");
        poll("the finished session's tab to close", 60, || !tab_ids(&d).contains(&ht));
    }

    head("14. denials are in the journal, without content");
    {
        let dir = lumen.state_file("journal");
        let secret_path = lumen.dir.join("secret.txt").display().to_string();
        poll("the journal to reach the disk", 120, || {
            read_journal(&dir).iter().any(|l| l["f"] == "agent" && l["m"].as_str().unwrap_or("").starts_with("denied browser_upload: upload_off"))
        });
        let lines = read_journal(&dir);
        let denials: Vec<&Value> = lines.iter().filter(|l| l["k"] == "error" && l["f"] == "agent").collect();
        assert!(denials.len() >= 3, "{denials:?}");
        for l in &denials {
            let m = l["m"].as_str().unwrap_or("");
            assert!(m.starts_with("denied browser_"), "{m}");
            assert!(!m.contains("secret") && !m.contains(&secret_path) && !m.contains("127.0.0.1") && !m.contains("win.ini"), "content in the journal: {m}");
        }
        let all: Vec<&str> = denials.iter().filter_map(|l| l["m"].as_str()).collect();
        say(&format!("{} denial lines, e.g. {:?}", all.len(), &all[..all.len().min(3)]));
        for want in ["denied browser_upload: upload_off", "denied browser_open: url_scheme", "denied browser_download: url_scheme"] {
            assert!(all.iter().any(|m| m.starts_with(want)), "{want} missing in {all:?}");
        }
    }
    drop(alive);
    drop(lumen);

    head("15. uploads on, profile shared");
    {
        let root = tmp("up-files");
        let up = root.join("uploads");
        let outside = root.join("outside");
        std::fs::create_dir_all(&up).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(up.join("ok.txt"), "fine").unwrap();
        std::fs::write(outside.join("secret.txt"), "not fine").unwrap();
        let junction = up.join("link");
        let made = Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&junction).arg(&outside).output().map(|o| o.status.success()).unwrap_or(false);
        let settings = json!({"agent": true, "agent_upload": true, "agent_upload_dir": up.display().to_string(), "agent_shared_profile": true});
        let on = Lumen::start("upload", 47633, settings, &[], &[], false);
        let d = &on.door;
        let s = d.init("uploader");
        let tab = d.open(&s, &page(p1, "/upload"));
        let snap = d.tool(&s, "browser_snapshot", json!({"tab": tab})).unwrap();
        let line = snap.lines().find(|l| l.contains("file") && l.contains("[ref=")).unwrap_or_else(|| panic!("no file input in: {snap}"));
        let file_ref = line.split("[ref=").nth(1).unwrap().trim_end_matches(']').to_string();
        let try_upload = |path: String| d.tool(&s, "browser_upload", json!({"tab": tab, "ref": file_ref, "paths": [path]}));
        let outside_file = outside.join("secret.txt").display().to_string();
        let mut refused = vec![
            outside_file.clone(),
            format!("{}\\..\\outside\\secret.txt", up.display()),
            "..\\outside\\secret.txt".to_string(),
            format!("\\\\?\\{}", outside_file),
            "\\\\localhost\\c$\\Windows\\win.ini".to_string(),
            "C:\\Windows\\win.ini".to_string(),
            up.display().to_string(),
        ];
        if made {
            refused.push(format!("{}\\secret.txt", junction.display()));
            refused.push("link\\secret.txt".to_string());
        } else {
            say("could not make a junction here; that case was skipped");
        }
        for p in &refused {
            let e = try_upload(p.clone()).expect_err(p);
            assert!(e.contains("agent_upload_dir") && e.contains("inside"), "{p}: {e}");
        }
        say(&format!("{} paths outside the folder (.., UNC, verbatim, junction, the folder itself): all refused", refused.len()));
        let ok = try_upload(up.join("ok.txt").display().to_string()).expect("a file inside the folder");
        assert!(ok.contains("1 file"), "{ok}");
        let e = d.tool(&s, "browser_eval", json!({"tab": tab, "script": "return 1"})).expect_err("eval with a shared profile");
        assert!(e.contains("agent_shared_profile"), "{e}");
        try_upload("ok.txt".into()).expect("a name inside the folder");
        say("uploaded ok.txt (absolute and by name); eval refused under the shared profile");
        for t in d.state(&s).iter().filter(|t| t["agent"] == false) {
            assert!(d.tool(&s, "browser_snapshot", json!({"tab": t["id"]})).is_err(), "the shared profile must not open the person's tabs");
        }
        say("shared profile: the person's tabs stay shut");
    }

    head("16. strict isolation: an agent gets a browser of its own, and it goes with the session");
    {
        let strict = Lumen::start("strict", 47634, json!({"agent": true, "agent_strict_isolation": true}), &[], &[], false);
        let d = &strict.door;
        let s = d.init("strict-agent");
        let tab = d.open(&s, &page(p1, "/plain"));
        let prof = d.tool(&s, "browser_test_profile", json!({"tab": tab})).expect("profile");
        let prof: Value = serde_json::from_str(&prof).unwrap_or(Value::Null);
        let path = prof["path"].as_str().unwrap_or_default().to_string();
        assert_eq!(prof["profile"].as_str().unwrap_or("x"), "", "an own environment uses its default profile: {prof}");
        let want = strict.dir.join("agent_envs");
        assert!(Path::new(&path).starts_with(&want), "{path} is not under {}", want.display());
        let s2 = d.init("strict-agent-two");
        let tab2 = d.open(&s2, &page(p1, "/page?role=s2"));
        let prof2 = d.tool(&s2, "browser_test_profile", json!({"tab": tab2})).expect("profile");
        let prof2: Value = serde_json::from_str(&prof2).unwrap_or(Value::Null);
        let path2 = prof2["path"].as_str().unwrap_or_default().to_string();
        assert!(Path::new(&path2).starts_with(&want) && path2 != path, "a second environment of its own: {path2}");
        assert!(Path::new(&path).is_dir() && Path::new(&path2).is_dir());
        say(&format!("two strict agents, two user-data folders:\n    {path}\n    {path2}"));
        let cookie = |sid: &str, tab: u64| d.tool(sid, "browser_eval", json!({"tab": tab, "script": "return document.cookie"})).unwrap_or_default();
        poll("the second strict agent's cookie", 30, || cookie(&s2, tab2).contains("s2=1"));
        let c1 = cookie(&s, tab);
        assert!(!c1.contains("s2=1"), "the first strict agent carries the second's cookie: {c1}");
        let head = d.head("DELETE", "/mcp", &d.host(), Some(&d.auth()), None, Some(&s));
        assert_eq!(http(d.port, &head, "", None).code, 200);
        poll("the strict agent's folder to go", 40, || !Path::new(&path).exists());
        assert!(Path::new(&path2).exists(), "the other agent's folder must stay");
        say("ending the session deleted the agent's whole user-data folder; the other's stayed");
    }

    head("17. an ephemeral session's profile folder is gone after the next start");
    {
        let mut purge = Lumen::start("purge", 47635, json!({"agent": true}), &[], &[], false);
        let d = purge.door.clone();
        let s = d.init("gone-soon");
        let tab = d.open(&s, &page(p2, "/page?role=soon"));
        let prof = d.tool(&s, "browser_test_profile", json!({"tab": tab})).expect("profile");
        let prof: Value = serde_json::from_str(&prof).unwrap_or(Value::Null);
        let path = prof["path"].as_str().unwrap_or_default().to_string();
        assert!(Path::new(&path).is_dir(), "{prof}");
        let head = d.head("DELETE", "/mcp", &d.host(), Some(&d.auth()), None, Some(&s));
        assert_eq!(http(d.port, &head, "", None).code, 200);
        poll("the profile to be queued", 20, || {
            std::fs::read_to_string(purge.state_file("agent_purge.json")).map(|t| t.contains(&s[..12])).unwrap_or(false)
        });
        purge.relaunch();
        poll("the queued profile folder to go", 40, || !Path::new(&path).exists());
        say(&format!("an ephemeral profile's folder ({path}) was deleted by the next start"));
    }
}

fn read_journal(dir: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap_or_default();
        out.extend(text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()));
    }
    out
}

struct Bridge {
    child: Child,
    lines: std::sync::mpsc::Receiver<String>,
}

impl Bridge {
    fn start(data: &Path) -> Bridge {
        let mut child = Command::new(LUMEN_AGENT)
            .arg("mcp")
            .env("LUMEN_DATA", data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("lumen-agent mcp");
        let out = child.stdout.take().unwrap();
        let (tx, lines) = std::sync::mpsc::channel();
        thread::spawn(move || {
            for l in std::io::BufRead::lines(std::io::BufReader::new(out)).map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        Bridge { child, lines }
    }

    fn send(&mut self, msg: Value) {
        let stdin = self.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
    }

    fn ask(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let line = self.lines.recv_timeout(Duration::from_secs(90)).unwrap_or_else(|_| panic!("the bridge did not answer {method}"));
        let v: Value = serde_json::from_str(&line).unwrap_or_else(|_| panic!("not JSON: {line}"));
        assert_eq!(v["id"], id, "{line}");
        v
    }

    fn call(&mut self, id: u64, tool: &str, args: Value) -> String {
        let v = self.ask(id, "tools/call", json!({"name": tool, "arguments": args}));
        assert!(v["error"].is_null() && v["result"]["isError"] != true, "{tool}: {v}");
        v["result"]["content"].as_array().map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Alive {
    ids: Arc<Mutex<Vec<String>>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Alive {
    fn new(d: &Door) -> Alive {
        let ids: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (d, list, flag) = (d.clone(), ids.clone(), stop.clone());
        thread::spawn(move || {
            while !flag.load(std::sync::atomic::Ordering::Relaxed) {
                thread::sleep(Duration::from_secs(2));
                if flag.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let now: Vec<String> = list.lock().unwrap().clone();
                for id in now {
                    d.rpc(Some(&id), "ping", json!({}));
                }
            }
        });
        Alive { ids, stop }
    }

    fn add(&self, id: &str) {
        self.ids.lock().unwrap().push(id.to_string());
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
