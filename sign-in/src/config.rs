//! Configuration from environment variables that start with the
//! application's own prefix, and that of the providers.

use std::{collections::HashMap, env, fmt, fs, str::FromStr};

use anyhow::{Context, Result, bail, ensure};
use url::Url;

/// A value that must not reach logs.
#[derive(Clone)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

type Read = Box<dyn Fn(&str) -> Result<Option<String>>>;

/// Where the configuration is read from, by names without the prefix:
/// `PUBLIC_URL` is `KVITTERT_PUBLIC_URL` of an application with `KVITTERT`.
pub struct Vars {
    prefix: String,
    read: Read,
}

impl fmt::Debug for Vars {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Vars")
            .field("prefix", &self.prefix)
            .finish_non_exhaustive()
    }
}

impl Vars {
    /// From the environment, or the files that variables ending in `_FILE`
    /// name, as orchestrators mount secrets.
    #[must_use]
    pub fn from_env(prefix: &str) -> Self {
        Self {
            prefix: prefix.to_owned(),
            read: Box::new(from_env_or_file),
        }
    }

    /// From a map by whole names, for tests.
    #[must_use]
    pub fn from_map(prefix: &str, map: HashMap<String, String>) -> Self {
        Self {
            prefix: prefix.to_owned(),
            read: Box::new(move |name| Ok(map.get(name).cloned())),
        }
    }

    /// The whole name of `name`, for messages.
    #[must_use]
    pub fn name(&self, name: &str) -> String {
        format!("{}_{name}", self.prefix)
    }

    pub fn optional(&self, name: &str) -> Result<Option<String>> {
        (self.read)(&self.name(name))
    }

    pub fn required(&self, name: &str) -> Result<String> {
        self.optional(name)?
            .with_context(|| format!("{} is not set", self.name(name)))
    }

    pub fn parsed<T>(&self, name: &str, default: T) -> Result<T>
    where
        T: FromStr,
        T::Err: std::error::Error + Send + Sync + 'static,
    {
        match self.optional(name)? {
            Some(value) => value
                .parse()
                .with_context(|| format!("{} has an invalid value", self.name(name))),
            None => Ok(default),
        }
    }

    /// Of values between commas.
    pub fn list(&self, name: &str) -> Result<Vec<String>> {
        Ok(self
            .optional(name)?
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// Where browsers reach the application: a URL without a path.
    pub fn public_url(&self, name: &str) -> Result<Url> {
        let url: Url = self
            .required(name)?
            .parse()
            .with_context(|| format!("{} is not a URL", self.name(name)))?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none(),
            "{} must be http(s)://host[:port], without a path",
            self.name(name)
        );
        Ok(url)
    }

    /// `{of}_CLIENT_ID` and `{of}_CLIENT_SECRET`, both or neither.
    fn client(&self, of: &str) -> Result<Option<(String, Secret)>> {
        let (id, secret) = (format!("{of}_CLIENT_ID"), format!("{of}_CLIENT_SECRET"));
        match (self.optional(&id)?, self.optional(&secret)?) {
            (Some(client_id), Some(client_secret)) => Ok(Some((client_id, Secret(client_secret)))),
            (None, None) => Ok(None),
            (Some(_), None) => bail!(
                "{} is not set, though {} is",
                self.name(&secret),
                self.name(&id)
            ),
            (None, Some(_)) => bail!(
                "{} is not set, though {} is",
                self.name(&id),
                self.name(&secret)
            ),
        }
    }
}

/// The variable `name`, or the contents of the file `name`_FILE names. An
/// empty value is an unset one.
fn from_env_or_file(name: &str) -> Result<Option<String>> {
    let file_name = format!("{name}_FILE");
    let value = match (env::var(name), env::var(&file_name)) {
        (Ok(_), Ok(_)) => bail!("both {name} and {file_name} are set"),
        (Ok(value), _) => value,
        (_, Ok(path)) => fs::read_to_string(&path)
            .with_context(|| format!("cannot read {path}, which {file_name} names"))?,
        _ => return Ok(None),
    };
    let value = value.trim();
    Ok((!value.is_empty()).then(|| value.to_owned()))
}

/// The providers one can sign in with: at least one.
#[derive(Clone, Debug, Default)]
pub struct Providers {
    /// The organization's own.
    pub oidc: Option<OidcConfig>,
    pub google: Option<ClientConfig>,
    pub microsoft: Option<ClientConfig>,
    pub github: Option<GithubConfig>,
}

#[derive(Clone, Debug)]
pub struct OidcConfig {
    pub issuer: String,
    /// Where the server reaches the provider, if not at the issuer's URL,
    /// such as on the server's own network: the URLs of the issuer that the
    /// server asks for are of this one instead, while browsers go to the
    /// issuer's, and tokens are checked by it.
    pub internal_url: Option<Url>,
    pub client_id: String,
    pub client_secret: Secret,
    pub scopes: Vec<String>,
    /// The claim that lists groups, its name or a dotted path to it, for an
    /// application that has a use for them.
    pub groups_claim: Option<String>,
    /// What its button says, if more than one provider is configured.
    pub name: Option<String>,
    /// What sort of accounts it has, for the UI to name it by, unless it
    /// is named.
    pub kind: OidcKind,
}

/// What sort of accounts the organization's provider has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OidcKind {
    /// The organization's own accounts.
    #[default]
    Organization,
    /// Usernames and passwords, as at Dex on the server.
    Password,
}

/// A client at Google or Microsoft. `url` is where the provider is, which
/// only tests change: Google's issuer, or Microsoft's authority without
/// its tenant.
#[derive(Clone, Debug)]
pub struct ClientConfig {
    pub client_id: String,
    pub client_secret: Secret,
    pub url: Url,
}

/// A client at GitHub, which signs in with plain OAuth 2. Only tests change
/// the URLs.
#[derive(Clone, Debug)]
pub struct GithubConfig {
    pub client_id: String,
    pub client_secret: Secret,
    pub web_url: Url,
    pub api_url: Url,
}

const GOOGLE_ISSUER: &str = "https://accounts.google.com";
const MICROSOFT_URL: &str = "https://login.microsoftonline.com";
const GITHUB_URL: &str = "https://github.com";
const GITHUB_API_URL: &str = "https://api.github.com";

/// Whether an application has a use for the groups of the organization's
/// provider, which are asked for only then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Groups {
    Used,
    Unused,
}

impl Providers {
    pub fn from_vars(vars: &Vars, groups: Groups) -> Result<Self> {
        let fixed = |url: &str| Url::parse(url).context("a provider's URL");
        let client = |of: &str, url: &str| -> Result<Option<ClientConfig>> {
            Ok(match vars.client(of)? {
                Some((client_id, client_secret)) => Some(ClientConfig {
                    client_id,
                    client_secret,
                    url: fixed(url)?,
                }),
                None => None,
            })
        };
        let providers = Self {
            oidc: OidcConfig::from_vars(vars, groups)?,
            google: client("GOOGLE", GOOGLE_ISSUER)?,
            microsoft: client("MICROSOFT", MICROSOFT_URL)?,
            github: match vars.client("GITHUB")? {
                Some((client_id, client_secret)) => Some(GithubConfig {
                    client_id,
                    client_secret,
                    web_url: fixed(GITHUB_URL)?,
                    api_url: fixed(GITHUB_API_URL)?,
                }),
                None => None,
            },
        };
        ensure!(
            providers.oidc.is_some()
                || providers.google.is_some()
                || providers.microsoft.is_some()
                || providers.github.is_some(),
            "no provider to sign in with is configured: set {}, or the client of Google, \
             Microsoft or GitHub (see the README)",
            vars.name("OIDC_ISSUER")
        );
        Ok(providers)
    }

    /// The emails that `name` lists, which are given rights as their
    /// provider vouches for them (`Identity::listed`): through any
    /// provider, or with a provider's name before it, as
    /// `google:ada@gmail.com`, through that one alone. In lower case.
    pub fn emails(&self, vars: &Vars, name: &str) -> Result<Vec<String>> {
        let entries = vars.list(name)?;
        let name = vars.name(name);
        entries
            .iter()
            .map(|entry| self.email(&name, entry))
            .collect()
    }

    fn email(&self, name: &str, entry: &str) -> Result<String> {
        let entry = entry.to_lowercase();
        let Some((provider, email)) = entry.split_once(':') else {
            return Ok(entry);
        };
        let configured = match provider {
            "oidc" => self.oidc.is_some(),
            "google" => self.google.is_some(),
            "microsoft" => self.microsoft.is_some(),
            "github" => self.github.is_some(),
            _ => bail!(
                "{name} has {entry}, but only oidc:, google:, microsoft: and github: can be \
                 before an email"
            ),
        };
        ensure!(
            configured,
            "{name} has {entry}, but the provider {provider} is not configured"
        );
        ensure!(
            !email.trim().is_empty(),
            "{name} has {entry}, without an email"
        );
        Ok(format!("{provider}:{}", email.trim()))
    }
}

impl OidcConfig {
    fn from_vars(vars: &Vars, groups: Groups) -> Result<Option<Self>> {
        let Some(issuer) = vars.optional("OIDC_ISSUER")? else {
            for name in ["OIDC_INTERNAL_URL", "OIDC_CLIENT_ID", "OIDC_CLIENT_SECRET"] {
                ensure!(
                    vars.optional(name)?.is_none(),
                    "{} is set, but {} is not",
                    vars.name(name),
                    vars.name("OIDC_ISSUER")
                );
            }
            return Ok(None);
        };
        let (client_id, client_secret) = vars
            .client("OIDC")?
            .with_context(|| format!("{} is not set", vars.name("OIDC_CLIENT_ID")))?;
        let scopes = match groups {
            Groups::Used => "openid profile email groups",
            Groups::Unused => "openid profile email",
        };
        Ok(Some(Self {
            issuer,
            internal_url: internal_url(vars)?,
            client_id,
            client_secret,
            scopes: vars
                .optional("OIDC_SCOPES")?
                .unwrap_or_else(|| scopes.to_owned())
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
            groups_claim: match groups {
                Groups::Used => Some(
                    vars.optional("OIDC_GROUPS_CLAIM")?
                        .unwrap_or_else(|| "groups".to_owned()),
                ),
                Groups::Unused => None,
            },
            name: vars.optional("OIDC_NAME")?,
            kind: match vars.optional("OIDC_KIND")?.as_deref() {
                None | Some("organization") => OidcKind::Organization,
                Some("password") => OidcKind::Password,
                Some(_) => bail!(
                    "{} must be organization or password",
                    vars.name("OIDC_KIND")
                ),
            },
        }))
    }
}

/// `OIDC_INTERNAL_URL`: of HTTP too, as it is within the server's own
/// network.
fn internal_url(vars: &Vars) -> Result<Option<Url>> {
    let Some(value) = vars.optional("OIDC_INTERNAL_URL")? else {
        return Ok(None);
    };
    let name = vars.name("OIDC_INTERNAL_URL");
    let url: Url = value
        .parse()
        .with_context(|| format!("{name} is not a URL"))?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.query().is_none()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none(),
        "{name} must be http(s)://host[:port][/path]"
    );
    Ok(Some(url))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(set: &[(&str, &str)]) -> Vars {
        let map = set
            .iter()
            .map(|(name, value)| (format!("APP_{name}"), (*value).to_owned()));
        Vars::from_map("APP", map.collect())
    }

    fn providers(set: &[(&str, &str)]) -> Result<Providers> {
        Providers::from_vars(&vars(set), Groups::Used)
    }

    #[track_caller]
    fn refused<T: fmt::Debug>(result: Result<T>, why: &str) {
        let error = format!("{:#}", result.expect_err("it was accepted"));
        assert!(error.contains(why), "{error}");
    }

    const GOOGLE: [(&str, &str); 2] = [
        ("GOOGLE_CLIENT_ID", "id"),
        ("GOOGLE_CLIENT_SECRET", "secret"),
    ];
    const OIDC: [(&str, &str); 3] = [
        ("OIDC_ISSUER", "https://id.app.test"),
        ("OIDC_CLIENT_ID", "id"),
        ("OIDC_CLIENT_SECRET", "secret"),
    ];

    #[test]
    fn some_provider_is_required_with_its_whole_client() {
        refused(providers(&[]), "no provider to sign in with");
        refused(
            providers(&[("GITHUB_CLIENT_ID", "id")]),
            "APP_GITHUB_CLIENT_SECRET is not set",
        );
        refused(
            providers(&[("MICROSOFT_CLIENT_SECRET", "secret")]),
            "APP_MICROSOFT_CLIENT_ID is not set",
        );
        refused(providers(&OIDC[..1]), "APP_OIDC_CLIENT_ID is not set");
        refused(providers(&OIDC[1..]), "APP_OIDC_ISSUER is not");
        let google = providers(&GOOGLE).unwrap();
        assert!(google.oidc.is_none() && google.github.is_none());
        assert_eq!(
            google.google.unwrap().url.as_str(),
            "https://accounts.google.com/"
        );
    }

    #[test]
    fn groups_are_asked_for_only_where_they_are_used() {
        let of = |groups| {
            Providers::from_vars(&vars(&OIDC), groups)
                .unwrap()
                .oidc
                .unwrap()
        };
        let used = of(Groups::Used);
        assert_eq!(used.groups_claim.as_deref(), Some("groups"));
        assert!(used.scopes.contains(&"groups".to_owned()));
        let unused = of(Groups::Unused);
        assert_eq!(unused.groups_claim, None);
        assert_eq!(unused.scopes, ["openid", "profile", "email"]);
    }

    #[test]
    fn emails_may_be_of_one_provider() {
        let emails = |set: &[(&str, &str)], list: &str| {
            let mut set = set.to_vec();
            set.push(("ADMINS", list));
            let vars = vars(&set);
            Providers::from_vars(&vars, Groups::Unused)?.emails(&vars, "ADMINS")
        };
        assert_eq!(
            emails(&GOOGLE, " Google:Ada@Gmail.com, ,Bo@Example.TEST").unwrap(),
            ["google:ada@gmail.com", "bo@example.test"]
        );
        assert_eq!(
            emails(&OIDC, "oidc:ada@app.test").unwrap(),
            ["oidc:ada@app.test"]
        );
        assert_eq!(emails(&OIDC, "").unwrap(), Vec::<String>::new());
        refused(
            emails(&GOOGLE, "dex:ada@app.test"),
            "APP_ADMINS has dex:ada@app.test, but only oidc:",
        );
        refused(
            emails(&GOOGLE, "github:ada@app.test"),
            "the provider github is not configured",
        );
        refused(emails(&GOOGLE, "google:"), "without an email");
    }

    #[test]
    fn the_organizations_provider_may_be_reached_by_an_internal_url() {
        let internal = |url| {
            let mut set = OIDC.to_vec();
            set.push(("OIDC_INTERNAL_URL", url));
            providers(&set).map(|providers| providers.oidc.unwrap().internal_url.unwrap())
        };
        assert_eq!(
            internal("http://dex:5556/dex").unwrap().as_str(),
            "http://dex:5556/dex"
        );
        for wrong in [
            "dex:5556",
            "ftp://dex/dex",
            "http://dex/dex?a=1",
            "http://u:p@dex/",
        ] {
            assert!(internal(wrong).is_err(), "{wrong}");
        }
        refused(
            providers(&[
                GOOGLE[0],
                GOOGLE[1],
                ("OIDC_INTERNAL_URL", "http://dex:5556/dex"),
            ]),
            "APP_OIDC_ISSUER is not",
        );
    }

    #[test]
    fn the_organizations_provider_is_of_its_own_accounts_unless_of_passwords() {
        let kind = |kind: Option<&'static str>| {
            let mut set = OIDC.to_vec();
            set.extend(kind.map(|kind| ("OIDC_KIND", kind)));
            providers(&set).map(|providers| providers.oidc.unwrap().kind)
        };
        assert_eq!(kind(None).unwrap(), OidcKind::Organization);
        assert_eq!(kind(Some("organization")).unwrap(), OidcKind::Organization);
        assert_eq!(kind(Some("password")).unwrap(), OidcKind::Password);
        refused(
            kind(Some("dex")),
            "APP_OIDC_KIND must be organization or password",
        );
    }

    #[test]
    fn a_public_url_has_no_path() {
        let url = |url| vars(&[("PUBLIC_URL", url)]).public_url("PUBLIC_URL");
        assert_eq!(
            url("https://app.test").unwrap().as_str(),
            "https://app.test/"
        );
        for wrong in [
            "app.test",
            "https://app.test/a",
            "https://app.test/?a",
            "ftp://app.test",
        ] {
            assert!(url(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn secrets_are_not_printed() {
        assert_eq!(format!("{:?}", Secret("hunter2".to_owned())), "[redacted]");
    }
}
