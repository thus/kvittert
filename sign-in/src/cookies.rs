//! The cookies of sessions and of sign-ins under way, and their tokens.

use anyhow::{Context, Result};
use axum::http::{HeaderMap, HeaderValue, header};
use openidconnect::CsrfToken;
use sha2::{Digest, Sha256};

/// 256 random bits, for a cookie or a secret address.
#[must_use]
pub fn random_token() -> String {
    CsrfToken::new_random_len(32).into_secret()
}

/// What to keep of a token: it has enough entropy for a plain hash.
#[must_use]
pub fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

/// The cookies of one application, whose names start with its own.
#[derive(Debug)]
pub(crate) struct Cookies {
    app: String,
    secure: bool,
}

impl Cookies {
    pub(crate) fn new(app: &str, secure: bool) -> Self {
        Self {
            app: app.to_owned(),
            secure,
        }
    }

    pub(crate) fn session(&self) -> String {
        self.name("session")
    }

    /// The cookie of the sign-in with `state`: each has its own, so that
    /// some at once, in several tabs, do not undo each other.
    pub(crate) fn login(&self, state: &str) -> String {
        self.name(&format!("login_{state}"))
    }

    /// Over HTTPS, the `__Host-` prefix keeps other hosts of the domain
    /// from setting the cookie.
    fn name(&self, name: &str) -> String {
        let host = if self.secure { "__Host-" } else { "" };
        format!("{host}{}_{name}", self.app)
    }

    /// A `Set-Cookie` value; a `max_age` of 0 clears the cookie.
    pub(crate) fn set(&self, name: &str, value: &str, max_age: i64) -> Result<HeaderValue> {
        let secure = if self.secure { "; Secure" } else { "" };
        let cookie =
            format!("{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}");
        HeaderValue::from_str(&cookie).context("a cookie is not a valid header")
    }
}

pub(crate) fn read<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(key, value)| (key == name && !value.is_empty()).then_some(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_are_of_this_host_alone_over_https() {
        let cookies = Cookies::new("app", true);
        assert_eq!(cookies.session(), "__Host-app_session");
        let set = cookies.set(&cookies.login("s"), "v", 5).unwrap();
        assert_eq!(
            set,
            "__Host-app_login_s=v; Path=/; HttpOnly; SameSite=Lax; Max-Age=5; Secure"
        );
        let plain = Cookies::new("app", false);
        assert_eq!(plain.session(), "app_session");
        assert!(plain.set("a", "b\n", 5).is_err());
    }

    #[test]
    fn a_cookie_is_read_by_its_whole_name() {
        let mut headers = HeaderMap::new();
        headers.append(
            header::COOKIE,
            "a=1; app_session=; xapp_session=2".parse().unwrap(),
        );
        assert_eq!(read(&headers, "app_session"), None);
        headers.append(header::COOKIE, "app_session=3".parse().unwrap());
        assert_eq!(read(&headers, "app_session"), Some("3"));
    }
}
