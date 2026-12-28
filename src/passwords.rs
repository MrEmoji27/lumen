//! Passwords from elsewhere: the CSV file another browser or password manager wrote, and what WebView2 saved.

use std::ffi::{CString, c_char, c_int, c_void};
use std::path::Path;

use crate::logins::Secret;

const MAX_FILE: u64 = 20 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub struct Login {
    pub site: String,
    pub user: String,
    pub pass: Secret,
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
        (!pass.is_empty() && seen.insert((site.clone(), user.clone()))).then_some(Login { site, user, pass: Secret::new(pass) })
    })
    .collect()
}

/// `https://example.com/`. Not a web page, or a name not in ASCII: None.
pub fn site(url: &str) -> Option<String> {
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

/// Chromium's AES-256-GCM: "v10", 12 bytes of nonce, the text, 16 bytes of tag.
fn unlock(key: &[u8], sealed: &[u8]) -> Option<Secret> {
    use windows::Win32::Security::Cryptography::*;
    let body = sealed.strip_prefix(b"v10")?;
    let (nonce, rest) = body.split_at_checked(12)?;
    let (text, tag) = rest.split_at_checked(rest.len().checked_sub(16)?)?;
    let mut out = vec![0u8; text.len()];
    unsafe {
        let mut k = BCRYPT_KEY_HANDLE::default();
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut k, None, key, 0).ok().ok()?;
        let mode = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_ptr() as *mut u8,
            cbNonce: nonce.len() as u32,
            pbTag: tag.as_ptr() as *mut u8,
            cbTag: tag.len() as u32,
            ..Default::default()
        };
        let mut n = 0;
        let done = BCryptDecrypt(k, Some(text), Some(&mode as *const _ as *const c_void), None, Some(&mut out), &mut n, BCRYPT_FLAGS(0));
        let _ = BCryptDestroyKey(k);
        done.ok().ok()?;
    }
    String::from_utf8(out).ok().map(Secret::new)
}

#[derive(Debug, Default)]
pub struct Old {
    pub logins: Vec<Login>,
    /// Sites WebView2 was told never to ask about.
    pub never: Vec<String>,
    /// There, but not to be opened.
    pub lost: usize,
}

/// What WebView2 saved, from the EBWebView folder. Its files are read from a copy and stay as they are.
pub fn from_webview(root: &Path) -> Option<Old> {
    let file = root.join("Default").join("Login Data");
    if !file.exists() {
        return Some(Old::default());
    }
    let key = key(root)?;
    let copy = std::env::temp_dir().join(format!("lumen-{}.tmp", std::process::id()));
    std::fs::copy(&file, &copy).ok()?;
    let rows = read(&copy);
    let _ = std::fs::remove_file(&copy);
    let mut old = Old::default();
    for (url, user, sealed, never) in rows? {
        let Some(site) = site(&url) else { continue };
        match unlock(&key, &sealed) {
            _ if never => old.never.push(site),
            Some(pass) if !pass.is_empty() => old.logins.push(Login { site, user, pass }),
            _ => old.lost += 1,
        }
    }
    Some(old)
}

type Row = (String, String, Vec<u8>, bool);
type Handle = *mut c_void;

/// Windows' own SQLite.
fn read(file: &Path) -> Option<Vec<Row>> {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows::core::{s, w};
    let path = CString::new(file.to_str()?).ok()?;
    let sql = c"SELECT origin_url, username_value, password_value, blacklisted_by_user FROM logins WHERE scheme = 0 ORDER BY date_last_used DESC";
    unsafe {
        let lib = LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        macro_rules! sqlite {
            ($name:literal, $kind:ty) => {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $kind>(GetProcAddress(lib, s!($name))?)
            };
        }
        let open = sqlite!("sqlite3_open_v2", unsafe extern "C" fn(*const c_char, *mut Handle, c_int, *const c_char) -> c_int);
        let close = sqlite!("sqlite3_close_v2", unsafe extern "C" fn(Handle) -> c_int);
        let prepare = sqlite!("sqlite3_prepare_v2", unsafe extern "C" fn(Handle, *const c_char, c_int, *mut Handle, *mut c_void) -> c_int);
        let step = sqlite!("sqlite3_step", unsafe extern "C" fn(Handle) -> c_int);
        let blob = sqlite!("sqlite3_column_blob", unsafe extern "C" fn(Handle, c_int) -> *const u8);
        let size = sqlite!("sqlite3_column_bytes", unsafe extern "C" fn(Handle, c_int) -> c_int);
        let int = sqlite!("sqlite3_column_int64", unsafe extern "C" fn(Handle, c_int) -> i64);
        let finalize = sqlite!("sqlite3_finalize", unsafe extern "C" fn(Handle) -> c_int);
        const READ_ONLY: c_int = 1;
        const ROW: c_int = 100;
        const DONE: c_int = 101;
        let mut db: Handle = std::ptr::null_mut();
        let mut rows = None;
        if open(path.as_ptr(), &mut db, READ_ONLY, std::ptr::null()) == 0 {
            let mut st: Handle = std::ptr::null_mut();
            if prepare(db, sql.as_ptr(), -1, &mut st, std::ptr::null_mut()) == 0 {
                let cell = |n: c_int| {
                    let (at, len) = (blob(st, n), size(st, n).max(0) as usize);
                    if at.is_null() { Vec::new() } else { std::slice::from_raw_parts(at, len).to_vec() }
                };
                let text = |n: c_int| String::from_utf8_lossy(&cell(n)).into_owned();
                let mut list = Vec::new();
                let end = loop {
                    match step(st) {
                        ROW => list.push((text(0), text(1), cell(2), int(st, 3) != 0)),
                        end => break end,
                    }
                };
                finalize(st);
                rows = (end == DONE).then_some(list);
            }
        }
        close(db);
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short(text: &str) -> Vec<(String, String, String)> {
        parse(text).into_iter().map(|l| (l.site, l.user, l.pass.show().to_string())).collect()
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
    fn what_is_not_chromiums_seal_does_not_open() {
        for bad in [b"".as_slice(), b"v10", b"v10short", b"v20aaaaaaaaaaaabbbbbbbbbbbbbbbbcc", &[b'v', b'1', b'0', 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 1, 2]] {
            assert!(unlock(&[7; 32], bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_file_that_is_not_a_password_store_gives_nothing() {
        let f = std::env::temp_dir().join(format!("lumen-pw-{}", std::process::id()));
        std::fs::write(&f, "not a database, and long enough to be read as one").expect("write");
        assert!(read(&f).is_none());
        let _ = std::fs::remove_file(f);
    }
}
