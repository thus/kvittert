//! Signing in with GitHub, which has OAuth 2 but not OpenID Connect: who
//! signed in is whom the API says the token is of.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use openidconnect::{CsrfToken, PkceCodeChallenge};
use serde::{Deserialize, de::DeserializeOwned};
use url::Url;

use crate::{Identity, Provider, Started, config::GithubConfig};

/// What people from GitHub are known by, with their numeric ID.
const ISSUER: &str = "https://github.com";

#[derive(Debug)]
pub(crate) struct Github {
    config: GithubConfig,
    redirect_url: Url,
    http: reqwest::Client,
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Deserialize)]
struct User {
    id: u64,
    login: String,
    name: Option<String>,
    /// The public one, if any.
    email: Option<String>,
}

#[derive(Deserialize)]
struct Email {
    #[serde(rename = "email")]
    address: String,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    verified: bool,
}

impl Github {
    pub(crate) fn new(config: &GithubConfig, public_url: &Url, app: &str) -> Result<Self> {
        Ok(Self {
            config: config.clone(),
            redirect_url: public_url.join("/auth/callback")?,
            http: reqwest::Client::builder()
                // A redirect could lead requests with credentials elsewhere.
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(10))
                // Which GitHub's API requires.
                .user_agent(app)
                .build()?,
        })
    }

    fn url(base: &Url, path: &str) -> Result<Url> {
        Ok(Url::parse(&format!(
            "{}/{path}",
            base.as_str().trim_end_matches('/')
        ))?)
    }

    pub(crate) fn start(&self, switch_account: bool) -> Result<Started> {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let csrf_state = CsrfToken::new_random().into_secret();
        let mut url = Self::url(&self.config.web_url, "login/oauth/authorize")?;
        url.query_pairs_mut()
            .append_pair("client_id", &self.config.client_id)
            .append_pair("redirect_uri", self.redirect_url.as_str())
            .append_pair("scope", "read:user user:email")
            .append_pair("state", &csrf_state)
            .append_pair("code_challenge", challenge.as_str())
            .append_pair("code_challenge_method", "S256");
        if switch_account {
            url.query_pairs_mut()
                .append_pair("prompt", "select_account");
        }
        Ok(Started {
            url,
            csrf_state,
            // OAuth 2 has none.
            nonce: String::new(),
            pkce_verifier: verifier.into_secret(),
        })
    }

    pub(crate) async fn finish(&self, code: String, pkce_verifier: String) -> Result<Identity> {
        let answer = self
            .http
            .post(Self::url(&self.config.web_url, "login/oauth/access_token")?)
            .header(reqwest::header::ACCEPT, "application/json")
            .form(&[
                ("client_id", self.config.client_id.as_str()),
                ("client_secret", self.config.client_secret.0.as_str()),
                ("code", code.as_str()),
                ("redirect_uri", self.redirect_url.as_str()),
                ("code_verifier", pkce_verifier.as_str()),
            ])
            .send()
            .await
            .context("the code exchange failed")?
            .error_for_status()
            .context("the code exchange failed")?
            .bytes()
            .await?;
        let answer: TokenAnswer =
            serde_json::from_slice(&answer).context("the code exchange gave no token")?;
        let Some(token) = answer.access_token else {
            bail!(
                "the code exchange failed: {} {}",
                answer.error.unwrap_or_default(),
                answer.error_description.unwrap_or_default()
            );
        };
        let user: User = self.get(&token, "user").await?;
        let listed: Vec<Email> = self.get(&token, "user/emails").await?;
        let (email, email_verified, verified_emails) = emails(&listed, user.email.as_deref());
        let name = user
            .name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(user.login);
        Ok(Identity {
            provider: Provider::Github,
            issuer: ISSUER.to_owned(),
            subject: user.id.to_string(),
            name,
            email,
            email_verified,
            verified_emails,
            groups: Vec::new(),
        })
    }

    async fn get<T: DeserializeOwned>(&self, token: &str, path: &str) -> Result<T> {
        let body = self
            .http
            .get(Self::url(&self.config.api_url, path)?)
            .bearer_auth(token)
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .send()
            .await
            .with_context(|| format!("GET /{path} failed"))?
            .error_for_status()
            .with_context(|| format!("GET /{path} failed"))?
            .bytes()
            .await?;
        serde_json::from_slice(&body).with_context(|| format!("GET /{path} gave what is not JSON"))
    }
}

/// The email to keep: the primary one if it is verified, else another that
/// is, else the public one or the primary, unverified. Whether it is
/// verified, and those that GitHub vouches for.
fn emails(listed: &[Email], public: Option<&str>) -> (Option<String>, bool, Vec<String>) {
    let verified: Vec<&Email> = listed.iter().filter(|each| each.verified).collect();
    let kept = verified
        .iter()
        .find(|each| each.primary)
        .or_else(|| verified.first())
        .map(|each| (each.address.clone(), true))
        .or_else(|| {
            public
                .or_else(|| {
                    let primary = listed.iter().find(|each| each.primary);
                    primary.map(|each| each.address.as_str())
                })
                .map(|address| (address.to_owned(), false))
        });
    let verified = verified
        .into_iter()
        .map(|each| each.address.clone())
        .collect();
    match kept {
        Some((email, kept_verified)) => (Some(email), kept_verified, verified),
        None => (None, false, verified),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn email(email: &str, primary: bool, verified: bool) -> Email {
        Email {
            address: email.to_owned(),
            primary,
            verified,
        }
    }

    #[test]
    fn only_verified_emails_are_vouched_for() {
        let listed = [
            email("old@example.test", false, false),
            email("work@example.test", false, true),
            email("home@example.test", true, true),
        ];
        let (kept, kept_verified, verified) = emails(&listed, Some("public@example.test"));
        assert_eq!(
            (kept.as_deref(), kept_verified),
            (Some("home@example.test"), true)
        );
        assert_eq!(verified, ["work@example.test", "home@example.test"]);

        // A primary one that is not verified is not kept before one that is.
        let listed = [
            email("new@example.test", true, false),
            email("work@example.test", false, true),
        ];
        let (kept, kept_verified, verified) = emails(&listed, None);
        assert_eq!(
            (kept.as_deref(), kept_verified),
            (Some("work@example.test"), true)
        );
        assert_eq!(verified, ["work@example.test"]);

        // But kept, as not verified, if there is none that is.
        let listed = [email("new@example.test", true, false)];
        let (kept, kept_verified, verified) = emails(&listed, Some("public@example.test"));
        assert_eq!(
            (kept.as_deref(), kept_verified),
            (Some("public@example.test"), false)
        );
        assert_eq!(verified, Vec::<String>::new());
        let (kept, kept_verified, _) = emails(&listed, None);
        assert_eq!(
            (kept.as_deref(), kept_verified),
            (Some("new@example.test"), false)
        );
        assert_eq!(emails(&[], None), (None, false, Vec::new()));
    }
}
