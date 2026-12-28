//! What an agent's tab has that a person's tab does not.

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

use serde_json::{Value, json};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler, Microsoft::Web::WebView2::Win32::*,
    ScriptDialogOpeningEventHandler,
};
use windows::{
    Win32::System::Com::CoTaskMemFree,
    core::{HSTRING, Interface, PWSTR},
};
use wry::{WebView, WebViewExtWindows};

const KEEP: usize = 300;

#[derive(Default)]
pub struct Log {
    pub console: VecDeque<String>,
    pub net: VecDeque<Net>,
    pub accept: bool,
    pub prompt_text: Option<String>,
    pub last_net: Option<std::time::Instant>,
    pub contexts: HashMap<String, u64>,
    pub drag: Option<Value>,
    pub hooks: u64,
}

impl Log {
    /// How long until the network has been quiet for `quiet`; None while a request is out.
    pub fn quiet_in(&self, quiet: std::time::Duration) -> Option<std::time::Duration> {
        let pending = self.net.iter().any(|n| n.status == 0 && n.failed.is_empty());
        (!pending).then(|| self.last_net.map_or(std::time::Duration::ZERO, |t| quiet.saturating_sub(t.elapsed())))
    }
}

#[derive(Clone, Debug)]
pub struct Net {
    pub id: String,
    pub method: String,
    pub url: String,
    pub kind: String,
    pub status: u32,
    pub failed: String,
    pub mime: String,
}

pub type Logs = Rc<RefCell<HashMap<u64, Log>>>;

fn take(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s
}

fn push<T>(q: &mut VecDeque<T>, v: T) {
    if q.len() >= KEEP {
        q.pop_front();
    }
    q.push_back(v);
}

pub fn cdp(wv: &WebView, method: &str, params: &Value, done: impl FnOnce(Result<Value, String>) + 'static) {
    cdp_on(&wv.webview(), method, params, done);
}

pub fn cdp_on(core: &ICoreWebView2, method: &str, params: &Value, done: impl FnOnce(Result<Value, String>) + 'static) {
    let done = Rc::new(RefCell::new(Some(done)));
    let d2 = done.clone();
    let r = unsafe {
        core.CallDevToolsProtocolMethod(
            &HSTRING::from(method),
            &HSTRING::from(params.to_string()),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, out| {
                let v = serde_json::from_str::<Value>(&out).unwrap_or(Value::String(out));
                let res = if hr.is_ok() { Ok(v) } else { Err(v["message"].as_str().map(str::to_string).unwrap_or_else(|| v.to_string())) };
                if let Some(f) = d2.borrow_mut().take() {
                    f(res);
                }
                Ok(())
            })),
        )
    };
    if let Err(e) = r
        && let Some(f) = done.borrow_mut().take()
    {
        f(Err(e.to_string()));
    }
}

pub fn cdp_session(wv: &WebView, session: &str, method: &str, params: &Value, done: impl FnOnce(Result<Value, String>) + 'static) {
    let done = Rc::new(RefCell::new(Some(done)));
    let d2 = done.clone();
    let r = unsafe {
        wv.webview()
            .cast::<ICoreWebView2_11>()
            .and_then(|core| {
                core.CallDevToolsProtocolMethodForSession(
                    &HSTRING::from(session),
                    &HSTRING::from(method),
                    &HSTRING::from(params.to_string()),
                    &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |hr, out| {
                        let v = serde_json::from_str::<Value>(&out).unwrap_or(Value::String(out));
                        let res = if hr.is_ok() { Ok(v) } else { Err(v["message"].as_str().map(str::to_string).unwrap_or_else(|| v.to_string())) };
                        if let Some(f) = d2.borrow_mut().take() {
                            f(res);
                        }
                        Ok(())
                    })),
                )
            })
    };
    let err = match r {
        Ok(()) => None,
        Err(e) => Some(format!("this build of WebView2 cannot talk to a frame of its own: {e}")),
    };
    if let Some(e) = err
        && let Some(f) = done.borrow_mut().take()
    {
        f(Err(e));
    }
}

fn fire(wv: &WebView, method: &str) {
    cdp(wv, method, &json!({}), |_| {});
}

fn on_event(wv: &WebView, name: &str, f: impl Fn(Value) + 'static) {
    unsafe {
        let Ok(recv) = wv.webview().GetDevToolsProtocolEventReceiver(&HSTRING::from(name)) else { return };
        let mut token = 0i64;
        let _ = recv.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut p = PWSTR::null();
                    if args.ParameterObjectAsJson(&mut p).is_ok()
                        && let Ok(v) = serde_json::from_str::<Value>(&take(p))
                    {
                        f(v);
                    }
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

fn arg_text(a: &Value) -> String {
    match &a["value"] {
        Value::String(s) => s.clone(),
        Value::Null => a["description"].as_str().or(a["unserializableValue"].as_str()).unwrap_or(a["type"].as_str().unwrap_or("")).to_string(),
        v => v.to_string(),
    }
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}

static HOOKS: AtomicU64 = AtomicU64::new(1);

fn with_log(l: &Logs, tab: u64, hooks: u64, f: impl FnOnce(&mut Log)) {
    if let Some(log) = l.borrow_mut().get_mut(&tab).filter(|log| log.hooks == hooks) {
        f(log);
    }
}

pub fn record(wv: &WebView, tab: u64, logs: &Logs, console: bool) -> u64 {
    let hooks = HOOKS.fetch_add(1, Ordering::Relaxed);
    logs.borrow_mut().entry(tab).or_default().hooks = hooks;
    fire(wv, "Log.enable");
    if console {
        fire(wv, "Runtime.enable");
    }
    cdp(wv, "Network.enable", &json!({"maxTotalBufferSize": 32 * 1024 * 1024, "maxResourceBufferSize": 4 * 1024 * 1024, "maxPostDataSize": 65536}), |_| {});
    if console {
        let l = logs.clone();
        on_event(wv, "Runtime.consoleAPICalled", move |v| {
            let args: Vec<String> = v["args"].as_array().map(|a| a.iter().map(arg_text).collect()).unwrap_or_default();
            let line = format!("[{}] {}", v["type"].as_str().unwrap_or("log"), clip(&args.join(" "), 600));
            with_log(&l, tab, hooks, |log| push(&mut log.console, line));
        });
        let l = logs.clone();
        on_event(wv, "Runtime.exceptionThrown", move |v| {
            let d = &v["exceptionDetails"];
            let what = d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("exception");
            let at = d["url"].as_str().map(|u| format!(" ({u}:{})", d["lineNumber"].as_u64().unwrap_or(0) + 1)).unwrap_or_default();
            with_log(&l, tab, hooks, |log| push(&mut log.console, format!("[uncaught] {}{at}", clip(what, 600))));
        });
    }
    let l = logs.clone();
    on_event(wv, "Log.entryAdded", move |v| {
        let e = &v["entry"];
        let line = format!("[{} {}] {}", e["source"].as_str().unwrap_or(""), e["level"].as_str().unwrap_or(""), clip(e["text"].as_str().unwrap_or(""), 600));
        with_log(&l, tab, hooks, |log| push(&mut log.console, line));
    });
    let l = logs.clone();
    on_event(wv, "Network.requestWillBeSent", move |v| {
        let n = Net {
            id: v["requestId"].as_str().unwrap_or("").into(),
            method: v["request"]["method"].as_str().unwrap_or("").into(),
            url: v["request"]["url"].as_str().unwrap_or("").into(),
            kind: v["type"].as_str().unwrap_or("").into(),
            status: 0,
            failed: String::new(),
            mime: String::new(),
        };
        if n.url.starts_with("data:") {
            return;
        }
        with_log(&l, tab, hooks, |log| {
            log.last_net = Some(Instant::now());
            push(&mut log.net, n);
        });
    });
    let l = logs.clone();
    on_event(wv, "Network.responseReceived", move |v| {
        let id = v["requestId"].as_str().unwrap_or("");
        with_log(&l, tab, hooks, |log| {
            log.last_net = Some(Instant::now());
            if let Some(n) = log.net.iter_mut().rev().find(|n| n.id == id) {
                n.status = v["response"]["status"].as_u64().unwrap_or(0) as u32;
                n.mime = v["response"]["mimeType"].as_str().unwrap_or("").to_string();
            }
        });
    });
    let l = logs.clone();
    on_event(wv, "Network.loadingFailed", move |v| {
        let id = v["requestId"].as_str().unwrap_or("");
        with_log(&l, tab, hooks, |log| {
            log.last_net = Some(Instant::now());
            if let Some(n) = log.net.iter_mut().rev().find(|n| n.id == id) {
                n.failed = v["blockedReason"].as_str().or(v["errorText"].as_str()).unwrap_or("failed").into();
            }
        });
    });
    hooks
}

pub fn stop(wv: Option<&WebView>, tab: u64, logs: &Logs, keep_net: bool) {
    logs.borrow_mut().remove(&tab);
    let Some(wv) = wv else { return };
    fire(wv, "Log.disable");
    if keep_net {
        cdp(wv, "Network.enable", &json!({"maxTotalBufferSize": 0, "maxResourceBufferSize": 0}), |_| {});
    } else {
        fire(wv, "Network.disable");
    }
}

pub fn watch(wv: &WebView, tab: u64, logs: &Logs) {
    let fresh = !logs.borrow().contains_key(&tab);
    let hooks = record(wv, tab, logs, true);
    if fresh && let Some(log) = logs.borrow_mut().get_mut(&tab) {
        log.accept = true;
    }
    let l = logs.clone();
    on_event(wv, "Runtime.executionContextCreated", move |v| {
        let c = &v["context"];
        let (Some(frame), Some(id)) = (c["auxData"]["frameId"].as_str(), c["id"].as_u64()) else { return };
        with_log(&l, tab, hooks, |log| {
            log.contexts.insert(frame.to_string(), id);
        });
    });
    let l = logs.clone();
    on_event(wv, "Runtime.executionContextDestroyed", move |v| {
        let Some(id) = v["executionContextId"].as_u64() else { return };
        with_log(&l, tab, hooks, |log| log.contexts.retain(|_, c| *c != id));
    });
    let l = logs.clone();
    on_event(wv, "Input.dragIntercepted", move |v| {
        with_log(&l, tab, hooks, |log| log.drag = Some(v["data"].clone()));
    });
    unsafe {
        if let Ok(s) = wv.webview().Settings() {
            let _ = s.SetAreDefaultScriptDialogsEnabled(false);
        }
        let l = logs.clone();
        let mut token = 0i64;
        let _ = wv.webview().add_ScriptDialogOpening(
            &ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
                args.Kind(&mut kind)?;
                let mut m = PWSTR::null();
                args.Message(&mut m)?;
                let msg = take(m);
                let name = match kind {
                    COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT => "alert",
                    COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => "confirm",
                    COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT => "prompt",
                    _ => "beforeunload",
                };
                let mut logs = l.borrow_mut();
                let log = logs.entry(tab).or_default();
                if log.accept {
                    if let (COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT, Some(t)) = (kind, &log.prompt_text) {
                        args.SetResultText(&HSTRING::from(t.as_str()))?;
                    }
                    args.Accept()?;
                }
                let answer = if log.accept { "accepted" } else { "dismissed" };
                push(&mut log.console, format!("[dialog {name}] {} -> {answer}", clip(&msg, 400)));
                Ok(())
            })),
            &mut token,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_args_read_like_devtools() {
        assert_eq!(arg_text(&json!({"type": "string", "value": "hi"})), "hi");
        assert_eq!(arg_text(&json!({"type": "number", "value": 3})), "3");
        assert_eq!(arg_text(&json!({"type": "object", "description": "Object"})), "Object");
        assert_eq!(arg_text(&json!({"type": "number", "unserializableValue": "NaN"})), "NaN");
        assert_eq!(clip("abcdef", 3), "abc…");
    }

    #[test]
    fn old_hooks_record_nothing() {
        let logs: Logs = Rc::default();
        logs.borrow_mut().insert(7, Log { hooks: 2, ..Default::default() });
        with_log(&logs, 7, 1, |log| push(&mut log.console, "stale".into()));
        with_log(&logs, 7, 2, |log| push(&mut log.console, "live".into()));
        with_log(&logs, 8, 2, |log| push(&mut log.console, "other tab".into()));
        let logs = logs.borrow();
        assert_eq!(logs[&7].console.iter().collect::<Vec<_>>(), ["live"]);
        assert!(!logs.contains_key(&8));
    }

    #[test]
    fn taking_a_tab_back_forgets_its_record() {
        let logs: Logs = Rc::default();
        logs.borrow_mut().insert(7, Log { hooks: 3, ..Default::default() });
        stop(None, 7, &logs, false);
        assert!(logs.borrow().is_empty());
        with_log(&logs, 7, 3, |log| push(&mut log.console, "after".into()));
        assert!(logs.borrow().is_empty());
    }
}
