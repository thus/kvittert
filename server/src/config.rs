//! Configuration, from `KVITTERT_*` environment variables.

use std::{net::SocketAddr, path::PathBuf, time::Duration};

use anyhow::{Result, ensure};
use sign_in::config::{Groups, Providers, Secret, Vars};
use url::Url;

/// What the names of the variables start with.
pub const PREFIX: &str = "KVITTERT";

#[derive(Clone, Debug)]
pub struct Config {
    pub listen: SocketAddr,
    /// Where browsers reach the application, without a path.
    pub public_url: Url,
    pub database_url: Secret,
    /// The most connections to the database this instance opens.
    pub database_max_connections: u32,
    /// The built UI.
    pub ui_dir: PathBuf,
    pub session_lifetime: Duration,
    pub providers: Providers,
    /// Whose email, as their provider vouches for it, lets them make
    /// organizations (`Providers::emails`).
    pub operator_emails: Vec<String>,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Self::from_vars(&Vars::from_env(PREFIX))
    }

    fn from_vars(vars: &Vars) -> Result<Self> {
        let session_hours: u64 = vars.parsed("SESSION_HOURS", 8)?;
        ensure!(
            (1..=24 * 7).contains(&session_hours),
            "KVITTERT_SESSION_HOURS must be from 1 to 168"
        );
        let database_max_connections: u32 = vars.parsed("DATABASE_MAX_CONNECTIONS", 16)?;
        ensure!(
            (1..=1000).contains(&database_max_connections),
            "KVITTERT_DATABASE_MAX_CONNECTIONS must be from 1 to 1000"
        );
        let providers = Providers::from_vars(vars, Groups::Unused)?;
        let operator_emails = providers.emails(vars, "OPERATOR_EMAILS")?;
        ensure!(
            !operator_emails.is_empty(),
            "KVITTERT_OPERATOR_EMAILS names nobody, so there would be nobody to make \
             organizations and invite others"
        );
        Ok(Self {
            listen: vars.parsed("LISTEN", SocketAddr::from(([127, 0, 0, 1], 8080)))?,
            public_url: vars.public_url("PUBLIC_URL")?,
            database_url: Secret(vars.required("DATABASE_URL")?),
            database_max_connections,
            ui_dir: vars.parsed("UI_DIR", PathBuf::from("ui/dist"))?,
            session_lifetime: Duration::from_secs(session_hours * 3600),
            providers,
            operator_emails,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(set: &[(&str, &str)]) -> Result<Config> {
        let map = [
            ("PUBLIC_URL", "https://kvittert.test"),
            ("DATABASE_URL", "postgres://kvittert.test/kvittert"),
            ("GOOGLE_CLIENT_ID", "id"),
            ("GOOGLE_CLIENT_SECRET", "secret"),
        ]
        .iter()
        .chain(set)
        .map(|(name, value)| (format!("{PREFIX}_{name}"), (*value).to_owned()));
        Config::from_vars(&Vars::from_map(PREFIX, map.collect()))
    }

    #[test]
    fn someone_is_to_make_the_organization() {
        let error = config(&[]).unwrap_err().to_string();
        assert!(error.contains("KVITTERT_OPERATOR_EMAILS"), "{error}");
        let config = config(&[("OPERATOR_EMAILS", "google:Ada@Gmail.com")]).unwrap();
        assert_eq!(config.operator_emails, ["google:ada@gmail.com"]);
        assert_eq!(config.session_lifetime, Duration::from_hours(8));
    }

    #[test]
    fn numbers_are_within_reason() {
        let emails = ("OPERATOR_EMAILS", "ada@kvittert.test");
        for wrong in [
            ("SESSION_HOURS", "0"),
            ("SESSION_HOURS", "169"),
            ("SESSION_HOURS", "many"),
            ("DATABASE_MAX_CONNECTIONS", "0"),
        ] {
            assert!(config(&[emails, wrong]).is_err(), "{wrong:?}");
        }
    }
}
