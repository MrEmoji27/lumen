//! "Never remember this site": whose pages leave no trace. The recorders ask here themselves, so none can forget to.

use std::sync::{PoisonError, RwLock};

use crate::{blocker::site_key, journal::host_only};

static SITES: RwLock<Vec<String>> = RwLock::new(Vec::new());

pub fn set(list: &[String]) {
    *SITES.write().unwrap_or_else(PoisonError::into_inner) = list.to_vec();
}

/// The site itself and everything under it: never the other way round.
pub fn of(site: &str, host: &str) -> bool {
    let h = site_key(host);
    !site.is_empty() && (h == site || h.strip_suffix(site).is_some_and(|rest| rest.ends_with('.')))
}

pub fn url_of(site: &str, url: &str) -> bool {
    of(site, &host_only(url))
}

pub fn host(host: &str) -> bool {
    SITES.read().unwrap_or_else(PoisonError::into_inner).iter().any(|s| of(s, host))
}

pub fn url(url: &str) -> bool {
    host(&host_only(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_covers_what_is_under_it_and_nothing_else() {
        for yes in ["example.com", "www.example.com", "a.b.example.com", "EXAMPLE.com."] {
            assert!(of("example.com", yes), "{yes}");
        }
        for no in ["com", "badexample.com", "example.com.evil.net", ""] {
            assert!(!of("example.com", no), "{no}");
        }
        assert!(!of("news.example.com", "example.com"));
        assert!(!of("", "example.com"));
        assert!(url_of("example.com", "https://me:pw@www.example.com:8443/a?b#c"));
        assert!(!url_of("example.com", "https://other.net/?u=example.com"));
    }
}
