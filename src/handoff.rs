//! A login handed to the person: when it looks finished, so nobody has to press Done.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

pub const LOOK: Duration = Duration::from_millis(1500);
/// Looks in a row that must agree: a login walks through pages that look finished for a moment.
const SURE: u8 = 2;

/// What one look at the page says. The page's words and what is typed never leave the page.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Seen {
    pub url: String,
    pub ready: bool,
    pub password: bool,
    pub step: bool,
    pub text: bool,
}

#[derive(Debug, PartialEq)]
enum Until {
    Url(String),
    Text(String),
    Login,
}

#[derive(Debug)]
pub struct Watch {
    until: Until,
    home: String,
    login: bool,
    good: u8,
}

impl Watch {
    /// None: only the person ends this one.
    pub fn from_args(args: &Value) -> Result<Option<Watch>, String> {
        let word = |k: &str| args[k].as_str().map(str::trim).filter(|s| !s.is_empty());
        let until = match (word("until_url"), word("until_text")) {
            (Some(_), Some(_)) => return Err("give until_url or until_text, not both".into()),
            (Some(u), None) => Until::Url(u.to_lowercase()),
            (None, Some(t)) => Until::Text(t.to_string()),
            (None, None) => Until::Login,
        };
        if args["reason"].as_str() != Some("login") {
            return match until {
                Until::Login => Ok(None),
                _ => Err("until_url and until_text are for reason=login; everything else ends when the person presses Done".into()),
            };
        }
        if matches!(&until, Until::Url(s) | Until::Text(s) if s.chars().count() < 3) {
            return Err("until_url and until_text need at least 3 characters".into());
        }
        Ok(Some(Watch { until, home: String::new(), login: false, good: 0 }))
    }

    pub fn js(&self) -> String {
        let want = if let Until::Text(t) = &self.until { json!(t) } else { Value::Null };
        format!("({LOOK_JS})({want})")
    }

    /// The look before the card is shown: where the login starts.
    pub fn start(&mut self, s: &Seen) -> Result<(), String> {
        self.home = s.url.clone();
        if self.until != Until::Login && self.there(s) {
            return Err("the page already fits until_url or until_text; name something that is only there after the login".into());
        }
        self.look(s);
        self.good = 0;
        Ok(())
    }

    pub fn look(&mut self, s: &Seen) -> bool {
        self.login |= s.password || login_address(&s.url);
        self.good = if s.ready && self.there(s) { self.good + 1 } else { 0 };
        self.good >= SURE
    }

    fn there(&self, s: &Seen) -> bool {
        match &self.until {
            Until::Url(u) => s.url.to_lowercase().contains(u),
            Until::Text(_) => s.text,
            Until::Login => self.login && !s.password && !s.step && !login_address(&s.url) && same_site(&self.home, &s.url),
        }
    }
}

fn same_site(a: &str, b: &str) -> bool {
    crate::popup::same_site(&crate::privacy_stats::host(a), &crate::privacy_stats::host(b))
}

fn login_address(url: &str) -> bool {
    const WORDS: &[&str] = &[
        "login", "logon", "signin", "signon", "sso", "oauth", "oauth2", "authorize", "auth", "accounts", "challenge", "checkpoint", "verify",
        "verification", "2fa", "mfa", "otp", "twofactor", "idp",
    ];
    let place = url.split(['?', '#']).next().unwrap_or("").to_lowercase();
    let place = place.split_once("://").map_or(place.as_str(), |(_, rest)| rest);
    let place = place.replace("log-in", "login").replace("sign-in", "signin").replace("sign_in", "signin").replace("two-factor", "twofactor").replace("two_factor", "twofactor");
    place.split(['/', '.', '-', '_']).any(|w| WORDS.contains(&w))
}

const LOOK_JS: &str = r#"want=>{const vis=e=>{const r=e.getBoundingClientRect(),c=getComputedStyle(e);return r.width>1&&r.height>1&&c.visibility!=='hidden'};
const all=[...document.querySelectorAll('input')].filter(vis),t=document.body?document.body.innerText:'';
const code=all.some(e=>e.autocomplete==='one-time-code'||/otp|totp|2fa|mfa|passcode|verif|one.?time/i.test(e.name+' '+e.id))||all.filter(e=>e.maxLength===1).length>=4;
const ask=/verification code|security code|two.factor|2.step|authenticator|check your (phone|email|inbox)|enter the code|verify (it.?s you|your identity)|approve (the|this) (sign|log)/i.test(t.slice(0,3000));
return {url:location.href,ready:document.readyState==='complete',password:all.some(e=>e.type==='password'),step:code||ask,text:!!want&&t.includes(want)}}"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn at(url: &str) -> Seen {
        Seen { url: url.into(), ready: true, ..Seen::default() }
    }

    fn login(first: &Seen) -> Watch {
        let mut w = Watch::from_args(&json!({"reason": "login"})).unwrap().unwrap();
        w.start(first).unwrap();
        w
    }

    #[test]
    fn a_login_ends_two_looks_after_the_password_box_is_gone() {
        let form = Seen { password: true, ..at("https://shop.example/") };
        let mut w = login(&form);
        assert!(!w.look(&form));
        assert!(!w.look(&at("https://shop.example/account")), "one look is not enough");
        assert!(w.look(&at("https://shop.example/account")));
    }

    #[test]
    fn a_page_without_a_login_never_ends_it() {
        let mut w = login(&at("https://shop.example/"));
        for _ in 0..5 {
            assert!(!w.look(&at("https://shop.example/cart")));
        }
    }

    #[test]
    fn it_waits_through_the_steps_in_between() {
        let mut w = login(&Seen { password: true, ..at("https://shop.example/login") });
        for between in [
            Seen { step: true, ..at("https://shop.example/") },
            at("https://shop.example/login/2fa"),
            at("https://shop.example/two-factor"),
            at("https://login.provider.example/kmsi"),
            at("https://provider.example/welcome"),
            Seen { ready: false, ..at("https://shop.example/account") },
        ] {
            assert!(!w.look(&between) && !w.look(&between), "{between:?}");
        }
        assert!(!w.look(&at("https://shop.example/account")));
        assert!(!w.look(&Seen { step: true, ..at("https://shop.example/account") }), "a step in between starts the count again");
        assert!(!w.look(&at("https://shop.example/account")));
        assert!(w.look(&at("https://www.shop.example/account")));
    }

    #[test]
    fn the_agent_may_say_what_it_waits_for() {
        let mut w = Watch::from_args(&json!({"reason": "login", "until_url": "App.example/Home"})).unwrap().unwrap();
        w.start(&at("https://login.idp.example/")).unwrap();
        assert!(!w.look(&at("https://login.idp.example/next")));
        assert!(!w.look(&at("https://app.example/home?x=1")));
        assert!(w.look(&at("https://app.example/home?x=1")));
        let mut w = Watch::from_args(&json!({"reason": "login", "until_text": "Hello, \"Ada\""})).unwrap().unwrap();
        assert!(w.js().ends_with(r#"("Hello, \"Ada\"")"#));
        assert!(w.start(&Seen { text: true, ..at("https://a.example/") }).is_err(), "true before the login proves nothing");
    }

    #[test]
    fn only_a_login_ends_by_itself() {
        for reason in ["confirmation", "consent", "captcha", "other"] {
            assert!(Watch::from_args(&json!({"reason": reason})).unwrap().is_none(), "{reason}");
            assert!(Watch::from_args(&json!({"reason": reason, "until_text": "Thank you"})).is_err(), "{reason}");
        }
        assert!(Watch::from_args(&json!({})).unwrap().is_none());
        assert!(Watch::from_args(&json!({"reason": "login", "until_url": "/"})).is_err());
    }

    #[test]
    fn a_login_address_is_told_by_whole_words() {
        for yes in ["https://accounts.google.com/x", "https://a.example/sign-in", "https://a.example/users/sign_in?next=/", "https://login.a.example/", "https://a.example/checkpoint/1"] {
            assert!(login_address(yes), "{yes}");
        }
        for no in ["https://a.example/", "https://a.example/author/ada", "https://a.example/blogin", "https://a.example/?next=/login", "https://a.example/account"] {
            assert!(!login_address(no), "{no}");
        }
    }
}
