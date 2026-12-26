//! Passwords from a CSV file another browser or password manager wrote, put into WebView2's own store.

use std::ffi::{CString, c_char, c_int, c_void};
use std::path::Path;
use std::time::{Duration, Instant};

const MAX_FILE: u64 = 20 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub struct Login {
    pub site: String,
    pub user: String,
    pub pass: String,
}

pub fn from_file(path: &Path) -> Option<Vec<Login>> {
    if std::fs::metadata(path).ok()?.len() > MAX_FILE {
        return None;
    }
    let list = parse(&String::from_utf8_lossy(&std::fs::read(path).ok()?));
    (!list.is_empty()).then_some(list)
}

fn rows(text: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut it = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = it.next() {
        match (quoted, c) {
            (true, '"') if it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            (true, '"') => quoted = false,
            (true, _) => cell.push(c),
            (false, '"') if cell.is_empty() => quoted = true,
            (false, ',') => row.push(std::mem::take(&mut cell)),
            (false, '\r') if it.peek() == Some(&'\n') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut cell));
                out.push(std::mem::take(&mut row));
            }
            (false, _) => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        out.push(row);
    }
    out
}

fn parse(text: &str) -> Vec<Login> {
    let mut rows = rows(text).into_iter();
    let Some(head) = rows.next() else { return Vec::new() };
    let head: Vec<String> = head.iter().map(|h| h.trim().to_lowercase()).collect();
    let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let (Some(url), Some(user), Some(pass)) = (
        col(&["url", "login_uri", "website", "web site"]),
        col(&["username", "login_username", "user name", "login name"]),
        col(&["password", "login_password"]),
    ) else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    rows.filter_map(|r| {
        let (user, pass) = (r.get(user)?.clone(), r.get(pass)?.clone());
        let site = site(r.get(url)?)?;
        (!pass.is_empty() && seen.insert((site.clone(), user.clone()))).then_some(Login { site, user, pass })
    })
    .collect()
}

/// `https://example.com/`, the way WebView2 names a site. Not a web page, or a name not in ASCII: None.
fn site(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let port = match scheme.as_str() {
        "https" => ":443",
        "http" => ":80",
        _ => return None,
    };
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.to_ascii_lowercase();
    let host = host.strip_suffix(port).unwrap_or(&host);
    let plain = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._:[]".contains(&b));
    plain.then(|| format!("{scheme}://{host}/"))
}

/// How many were new. `root` is the EBWebView folder; its browser must be closed or closing.
pub fn add(root: &Path, list: &[Login], wait: Duration) -> Result<usize, String> {
    let end = Instant::now() + wait;
    while root.join("lockfile").exists() {
        if Instant::now() >= end {
            return Err("The pages did not close in time. Nothing was changed.".into());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let file = root.join("Default").join("Login Data");
    let key = key(root).filter(|_| file.exists()).ok_or("Open any website once, then import again.")?;
    let sealed: Option<Vec<Vec<u8>>> = list.iter().map(|l| seal(&key, l.pass.as_bytes())).collect();
    let sealed = sealed.ok_or("Windows could not encrypt the passwords.")?;
    write(&file, list, &sealed).ok_or_else(|| "WebView2's password file would not take them. Nothing was changed.".into())
}

fn key(root: &Path) -> Option<Vec<u8>> {
    use base64::Engine as _;
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData};
    let state: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("Local State")).ok()?).ok()?;
    let raw = base64::engine::general_purpose::STANDARD.decode(state["os_crypt"]["encrypted_key"].as_str()?).ok()?;
    let raw = raw.strip_prefix(b"DPAPI")?;
    let from = CRYPT_INTEGER_BLOB { cbData: raw.len() as u32, pbData: raw.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB::default();
    let key = unsafe {
        CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?;
        let key = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData as *mut c_void)));
        key
    };
    (key.len() == 32).then_some(key)
}

/// AES-256-GCM as Chromium stores it: "v10", 12 bytes of nonce, the text, 16 bytes of tag.
fn seal(key: &[u8], text: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Security::Cryptography::*;
    let (mut nonce, mut tag, mut out) = ([0u8; 12], [0u8; 16], vec![0u8; text.len()]);
    unsafe {
        BCryptGenRandom(None, &mut nonce, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().ok()?;
        let mut k = BCRYPT_KEY_HANDLE::default();
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut k, None, key, 0).ok().ok()?;
        let mode = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_mut_ptr(),
            cbNonce: nonce.len() as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: tag.len() as u32,
            ..Default::default()
        };
        let mut n = 0;
        let done = BCryptEncrypt(k, Some(text), Some(&mode as *const _ as *const c_void), None, Some(&mut out), &mut n, BCRYPT_FLAGS(0));
        let _ = BCryptDestroyKey(k);
        done.ok().ok()?;
    }
    Some([b"v10".as_slice(), &nonce, &out, &tag].concat())
}

const INSERT: &str = "INSERT OR IGNORE INTO logins (origin_url, action_url, username_element, username_value, \
    password_element, password_value, submit_element, signon_realm, date_created, blacklisted_by_user, scheme, \
    password_type, times_used, form_data, display_name, icon_url, federation_url, skip_zero_click, \
    generation_upload_status, possible_username_pairs, date_password_modified) \
    SELECT ?1, '', '', ?2, '', ?3, '', ?1, ?4, 0, 0, 0, 0, x'', '', '', '', 0, 0, x'', ?4 \
    WHERE NOT EXISTS (SELECT 1 FROM logins WHERE signon_realm = ?1 AND username_value = ?2 AND blacklisted_by_user = 0)";

type Handle = *mut c_void;
type Free = Option<unsafe extern "C" fn(*mut c_void)>;

/// Windows' own SQLite. All or nothing: one transaction, and a failure leaves the file as it was.
fn write(file: &Path, list: &[Login], sealed: &[Vec<u8>]) -> Option<usize> {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows::core::{s, w};
    let path = CString::new(file.to_str()?).ok()?;
    let sql = CString::new(INSERT).ok()?;
    let since_1601 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_micros() as i64 + 11_644_473_600_000_000;
    unsafe {
        let lib = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        macro_rules! sqlite {
            ($name:literal, $kind:ty) => {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $kind>(GetProcAddress(lib, s!($name))?)
            };
        }
        let open = sqlite!("sqlite3_open_v2", unsafe extern "C" fn(*const c_char, *mut Handle, c_int, *const c_char) -> c_int);
        let close = sqlite!("sqlite3_close_v2", unsafe extern "C" fn(Handle) -> c_int);
        let exec = sqlite!("sqlite3_exec", unsafe extern "C" fn(Handle, *const c_char, *mut c_void, *mut c_void, *mut c_void) -> c_int);
        let prepare = sqlite!("sqlite3_prepare_v2", unsafe extern "C" fn(Handle, *const c_char, c_int, *mut Handle, *mut c_void) -> c_int);
        let text = sqlite!("sqlite3_bind_text", unsafe extern "C" fn(Handle, c_int, *const u8, c_int, Free) -> c_int);
        let blob = sqlite!("sqlite3_bind_blob", unsafe extern "C" fn(Handle, c_int, *const u8, c_int, Free) -> c_int);
        let int = sqlite!("sqlite3_bind_int64", unsafe extern "C" fn(Handle, c_int, i64) -> c_int);
        let step = sqlite!("sqlite3_step", unsafe extern "C" fn(Handle) -> c_int);
        let reset = sqlite!("sqlite3_reset", unsafe extern "C" fn(Handle) -> c_int);
        let finalize = sqlite!("sqlite3_finalize", unsafe extern "C" fn(Handle) -> c_int);
        let changes = sqlite!("sqlite3_changes", unsafe extern "C" fn(Handle) -> c_int);
        const READ_WRITE: c_int = 2;
        const DONE: c_int = 101;
        let run = |db: Handle, what: &std::ffi::CStr| exec(db, what.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) == 0;

        let mut db: Handle = std::ptr::null_mut();
        let mut added = None;
        if open(path.as_ptr(), &mut db, READ_WRITE, std::ptr::null()) == 0 && run(db, c"BEGIN IMMEDIATE") {
            let mut st: Handle = std::ptr::null_mut();
            if prepare(db, sql.as_ptr(), -1, &mut st, std::ptr::null_mut()) == 0 {
                added = list.iter().zip(sealed).try_fold(0, |n, (l, p)| {
                    let bound = text(st, 1, l.site.as_ptr(), l.site.len() as c_int, None) == 0
                        && text(st, 2, l.user.as_ptr(), l.user.len() as c_int, None) == 0
                        && blob(st, 3, p.as_ptr(), p.len() as c_int, None) == 0
                        && int(st, 4, since_1601) == 0;
                    let ok = bound && step(st) == DONE;
                    let new = changes(db) as usize;
                    reset(st);
                    ok.then_some(n + new)
                });
                finalize(st);
            }
            if added.is_none() || !run(db, c"COMMIT") {
                run(db, c"ROLLBACK");
                added = None;
            }
        }
        close(db);
        added
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short(text: &str) -> Vec<(String, String, String)> {
        parse(text).into_iter().map(|l| (l.site, l.user, l.pass)).collect()
    }

    fn row(a: &str, b: &str, c: &str) -> (String, String, String) {
        (a.into(), b.into(), c.into())
    }

    #[test]
    fn a_browsers_export_is_read() {
        let csv = "\u{feff}name,url,username,password,note\r\nx,https://Example.com:443/login?a=1,ann,\"p,\"\"q\",\r\n\
            y,http://localhost:8080/,,\"two\nlines\",\r\n";
        assert_eq!(short(csv), [row("https://example.com/", "ann", "p,\"q"), row("http://localhost:8080/", "", "two\nlines")]);
    }

    #[test]
    fn a_password_managers_export_is_read() {
        assert_eq!(short("folder,login_uri,login_username,login_password\n,https://a.example,u,p"), [row("https://a.example/", "u", "p")]);
        assert_eq!(short("\"Account\",\"Login Name\",\"Password\",\"Web Site\"\n\"A\",\"u\",\"p\",\"https://a.example\""), [row("https://a.example/", "u", "p")]);
    }

    #[test]
    fn what_no_page_can_use_is_left_out() {
        let csv = "url,username,password\nandroid://k@com.app/,a,p\nhttps://a.example/,a,\nnot a url,a,p\nhttps://a.example/1,a,p\nhttps://a.example/2,a,other\n";
        assert_eq!(short(csv), [row("https://a.example/", "a", "p")]);
        for no in ["", "<html></html>", "url,title\nhttps://a.example,x"] {
            assert!(parse(no).is_empty(), "{no}");
        }
    }

    #[test]
    fn a_site_is_scheme_host_and_port() {
        assert_eq!(site("https://user:x@a.example/p").as_deref(), Some("https://a.example/"));
        assert_eq!(site("https://a.example:8443").as_deref(), Some("https://a.example:8443/"));
        assert_eq!(site("https://a'b.example/"), None);
        assert_eq!(site("https:///x"), None);
    }

    #[test]
    fn the_seal_is_new_every_time() {
        let a = seal(&[7; 32], b"secret").expect("aes");
        assert!(a.starts_with(b"v10") && a.len() == 3 + 12 + 6 + 16);
        assert_ne!(a, seal(&[7; 32], b"secret").expect("aes"));
    }

    #[test]
    fn a_file_that_is_not_a_password_store_is_left_alone() {
        let f = std::env::temp_dir().join(format!("lumen-pw-{}", std::process::id()));
        std::fs::write(&f, "not a database, and long enough to be read as one").expect("write");
        let l = [Login { site: "https://a.example/".into(), user: "u".into(), pass: "p".into() }];
        assert_eq!(write(&f, &l, &[vec![1]]), None);
        assert_eq!(std::fs::read_to_string(&f).expect("read"), "not a database, and long enough to be read as one");
        let _ = std::fs::remove_file(f);
    }
}
