//! The OIDC client, of the organization's provider, Google or Microsoft:
//! discovery, the authorization request, and the exchange of its code for a
//! verified identity.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use openidconnect::{
    AdditionalClaims, AsyncHttpClient, AuthenticationFlow, AuthorizationCode,
    ClaimsVerificationError, Client, ClientId, ClientSecret, CsrfToken, EmptyExtraTokenFields,
    EndpointMaybeSet, EndpointNotSet, EndpointSet, HttpClientError, HttpRequest, IdToken,
    IdTokenClaims, IdTokenFields, IssuerUrl, JsonWebKeySet, LogoutRequest, Nonce,
    OAuth2TokenResponse, PkceCodeChallenge, PkceCodeVerifier, PostLogoutRedirectUrl,
    ProviderMetadataWithLogout, RedirectUrl, Scope, StandardErrorResponse, StandardTokenResponse,
    TokenResponse, UserInfoClaims,
    core::{
        CoreAuthDisplay, CoreAuthPrompt, CoreErrorResponseType, CoreGenderClaim, CoreJsonWebKey,
        CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm, CoreResponseType,
        CoreRevocableToken, CoreRevocationErrorResponse, CoreTokenIntrospectionResponse,
        CoreTokenType,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::sync::Mutex;
use url::Url;

use crate::{
    Identity, Provider, Started,
    config::{ClientConfig, OidcConfig, Secret},
};

/// Every claim past the standard ones, as the groups' claim is configured.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ExtraClaims {
    #[serde(flatten)]
    claims: Map<String, Value>,
}

impl AdditionalClaims for ExtraClaims {}

type TokenFields = IdTokenFields<
    ExtraClaims,
    EmptyExtraTokenFields,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJwsSigningAlgorithm,
>;

type OidcIdToken = IdToken<
    ExtraClaims,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJwsSigningAlgorithm,
>;

type OidcClient = Client<
    ExtraClaims,
    CoreAuthDisplay,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJsonWebKey,
    CoreAuthPrompt,
    StandardErrorResponse<CoreErrorResponseType>,
    StandardTokenResponse<TokenFields, CoreTokenType>,
    CoreTokenIntrospectionResponse,
    CoreRevocableToken,
    CoreRevocationErrorResponse,
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

/// How long what the provider's discovery said, with its keys, is used. A
/// token signed by a key it did not have has it asked again sooner.
const METADATA_AGE: Duration = Duration::from_hours(1);
/// How seldom the provider is asked again for keys it may have since, for
/// tokens by a key not had: the most a stream of tokens that are not its
/// own makes it be asked.
const REDISCOVERY: Duration = Duration::from_secs(30);

/// The domains whose emails Google makes accounts of, and so vouches for
/// as an administrator's. Of any other, a Google account may have been made
/// by who once could read its mail, unless the token's `hd` says the
/// domain's own Google Workspace has it.
const GOOGLE_DOMAINS: &[&str] = &["gmail.com", "googlemail.com"];
/// The same of Microsoft's personal accounts.
const MICROSOFT_DOMAINS: &[&str] = &["outlook.com", "hotmail.com", "live.com", "msn.com"];

/// The tenant of Microsoft's personal accounts, whose emails Microsoft
/// vouches for.
const MICROSOFT_CONSUMERS: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

/// Which provider a client is of, for what each says differently.
#[derive(Debug)]
enum Kind {
    Organization {
        /// None if the application has no use for groups.
        groups_claim: Option<String>,
    },
    Google,
    /// Of every tenant, whose ID tokens each have the issuer of their own.
    Microsoft {
        authority: String,
    },
}

#[derive(Debug)]
pub(crate) struct Oidc {
    kind: Kind,
    provider: Provider,
    issuer: IssuerUrl,
    client_id: String,
    client_secret: Secret,
    scopes: Vec<String>,
    redirect_url: RedirectUrl,
    signed_out_url: Url,
    http: Http,
    /// Never held as the provider is asked.
    discovered: std::sync::Mutex<Option<Discovered>>,
    /// Held by who asks the provider, so that one asks at once, and who
    /// waits takes what it was told.
    discovering: Mutex<()>,
    /// When keys were last asked for, for a token by a key not had.
    asked_for_keys: std::sync::Mutex<Option<Instant>>,
}

/// How the server reaches a provider: at the URLs it tells, or for the
/// organization's, by another way to the same, as on the server's own
/// network.
#[derive(Debug)]
struct Http {
    client: reqwest::Client,
    internal: Option<Internal>,
}

/// The issuer's URL, and the internal one that stands for it.
#[derive(Debug)]
struct Internal {
    issuer: String,
    internal: String,
}

impl Internal {
    /// `url` by the internal URL, if it is one of the issuer's.
    fn rewrite(&self, url: &str) -> Option<String> {
        let rest = url.strip_prefix(&self.issuer)?;
        (rest.is_empty() || rest.starts_with(['/', '?']))
            .then(|| format!("{}{rest}", self.internal))
    }
}

impl<'c> AsyncHttpClient<'c> for Http {
    type Error = HttpClientError<reqwest::Error>;
    type Future = <reqwest::Client as AsyncHttpClient<'c>>::Future;

    fn call(&'c self, mut request: HttpRequest) -> Self::Future {
        let internal = self.internal.as_ref().and_then(|internal| {
            let url = internal.rewrite(&request.uri().to_string())?;
            url.parse().ok()
        });
        if let Some(url) = internal {
            *request.uri_mut() = url;
        }
        self.client.call(request)
    }
}

/// What the provider's discovery said, with its keys.
#[derive(Clone, Debug)]
struct Discovered {
    at: Instant,
    metadata: Arc<ProviderMetadataWithLogout>,
}

impl Oidc {
    pub(crate) fn organization(config: &OidcConfig, public_url: &Url) -> Result<Self> {
        Self::new(
            Kind::Organization {
                groups_claim: config.groups_claim.clone(),
            },
            Provider::Oidc,
            IssuerUrl::new(config.issuer.clone())
                .context("the issuer of the organization's provider is not a URL")?,
            (&config.client_id, &config.client_secret, &config.scopes),
            public_url,
            config.internal_url.as_ref(),
        )
    }

    pub(crate) fn google(config: &ClientConfig, public_url: &Url) -> Result<Self> {
        let issuer = config.url.as_str().trim_end_matches('/').to_owned();
        Self::new(
            Kind::Google,
            Provider::Google,
            IssuerUrl::new(issuer)?,
            (&config.client_id, &config.client_secret, &profile()),
            public_url,
            None,
        )
    }

    pub(crate) fn microsoft(config: &ClientConfig, public_url: &Url) -> Result<Self> {
        let authority = config.url.as_str().trim_end_matches('/').to_owned();
        Self::new(
            Kind::Microsoft {
                authority: authority.clone(),
            },
            Provider::Microsoft,
            // Both work and personal accounts.
            IssuerUrl::new(format!("{authority}/common/v2.0"))?,
            (&config.client_id, &config.client_secret, &profile()),
            public_url,
            None,
        )
    }

    /// Does not contact the provider, which may start after this server.
    fn new(
        kind: Kind,
        provider: Provider,
        issuer: IssuerUrl,
        (client_id, client_secret, scopes): (&String, &Secret, &Vec<String>),
        public_url: &Url,
        internal_url: Option<&Url>,
    ) -> Result<Self> {
        let internal = internal_url.map(|internal| Internal {
            issuer: issuer.as_str().trim_end_matches('/').to_owned(),
            internal: internal.as_str().trim_end_matches('/').to_owned(),
        });
        Ok(Self {
            kind,
            provider,
            issuer,
            client_id: client_id.clone(),
            client_secret: client_secret.clone(),
            scopes: scopes.clone(),
            redirect_url: RedirectUrl::from_url(public_url.join("/auth/callback")?),
            signed_out_url: public_url.join("/signed-out")?,
            http: Http {
                client: reqwest::Client::builder()
                    // A redirect could lead requests with credentials elsewhere.
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(10))
                    .build()?,
                internal,
            },
            discovered: std::sync::Mutex::new(None),
            discovering: Mutex::new(()),
            asked_for_keys: std::sync::Mutex::new(None),
        })
    }

    fn discovered(&self) -> Option<Discovered> {
        self.discovered
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// What the provider's discovery said, lately.
    async fn metadata(&self) -> Result<Arc<ProviderMetadataWithLogout>> {
        let fresh = || {
            self.discovered()
                .filter(|discovered| discovered.at.elapsed() < METADATA_AGE)
        };
        if let Some(discovered) = fresh() {
            return Ok(discovered.metadata);
        }
        let _turn = self.discovering.lock().await;
        // Unless another asked meanwhile.
        match fresh() {
            Some(discovered) => Ok(discovered.metadata),
            None => self.ask().await,
        }
    }

    /// Newer keys than those of `used`: as another asked for them
    /// meanwhile, or by asking, unless they were asked for just now; else
    /// None.
    async fn newer_keys(
        &self,
        used: &Arc<ProviderMetadataWithLogout>,
    ) -> Result<Option<Arc<ProviderMetadataWithLogout>>> {
        let _turn = self.discovering.lock().await;
        if let Some(discovered) = self.discovered()
            && !Arc::ptr_eq(&discovered.metadata, used)
        {
            return Ok(Some(discovered.metadata));
        }
        {
            let mut asked = self
                .asked_for_keys
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if asked.is_some_and(|at| at.elapsed() < REDISCOVERY) {
                return Ok(None);
            }
            *asked = Some(Instant::now());
        }
        Ok(Some(self.ask().await?))
    }

    /// Asks the provider, by who has the turn to.
    async fn ask(&self) -> Result<Arc<ProviderMetadataWithLogout>> {
        let metadata = Arc::new(self.discover().await?);
        *self
            .discovered
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Discovered {
            at: Instant::now(),
            metadata: Arc::clone(&metadata),
        });
        Ok(metadata)
    }

    async fn discover(&self) -> Result<ProviderMetadataWithLogout> {
        let metadata = match self.kind {
            Kind::Microsoft { .. } => self.discover_of_any_issuer().await,
            _ => ProviderMetadataWithLogout::discover_async(self.issuer.clone(), &self.http)
                .await
                .map_err(anyhow::Error::new),
        }
        .with_context(|| format!("discovery at {} failed", self.issuer.as_str()))?;
        Ok(metadata)
    }

    /// Discovery that takes the issuer it is told, which for Microsoft's
    /// tenants together is a pattern, `{tenantid}`. Each ID token's issuer
    /// is checked by its tenant instead (`microsoft_issuer`).
    async fn discover_of_any_issuer(&self) -> Result<ProviderMetadataWithLogout> {
        let url = format!(
            "{}/.well-known/openid-configuration",
            self.issuer.as_str().trim_end_matches('/')
        );
        let body = self
            .http
            .client
            .get(url)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let metadata: ProviderMetadataWithLogout = serde_json::from_slice(&body)?;
        let jwks =
            JsonWebKeySet::<CoreJsonWebKey>::fetch_async(metadata.jwks_uri(), &self.http).await?;
        Ok(metadata.set_jwks(jwks))
    }

    fn client(&self, metadata: &ProviderMetadataWithLogout) -> OidcClient {
        Client::from_provider_metadata(
            metadata.clone(),
            ClientId::new(self.client_id.clone()),
            Some(ClientSecret::new(self.client_secret.0.clone())),
        )
        .set_redirect_uri(self.redirect_url.clone())
    }

    pub(crate) async fn start(&self, switch_account: bool) -> Result<Started> {
        let client = self.client(&*self.metadata().await?);
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let mut request = client.authorize_url(
            AuthenticationFlow::<CoreResponseType>::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        );
        if switch_account {
            request = request.add_prompt(CoreAuthPrompt::SelectAccount);
        }
        let (url, csrf_state, nonce) = request
            // The library adds openid itself.
            .add_scopes(
                self.scopes
                    .iter()
                    .filter(|scope| *scope != "openid")
                    .cloned()
                    .map(Scope::new),
            )
            .set_pkce_challenge(challenge)
            .url();
        Ok(Started {
            url,
            csrf_state: csrf_state.into_secret(),
            nonce: nonce.secret().clone(),
            pkce_verifier: verifier.into_secret(),
        })
    }

    pub(crate) async fn finish(
        &self,
        code: String,
        nonce: String,
        pkce_verifier: String,
    ) -> Result<Identity> {
        let metadata = self.metadata().await?;
        let client = self.client(&metadata);
        let tokens = client
            .exchange_code(AuthorizationCode::new(code))
            .context("the provider has no token endpoint")?
            .set_pkce_verifier(PkceCodeVerifier::new(pkce_verifier))
            .request_async(&self.http)
            .await
            .context("the code exchange failed")?;
        let id_token = tokens
            .id_token()
            .context("the provider returned no ID token")?;
        let (claims, client) = self
            .verified(metadata, client, id_token, &Nonce::new(nonce))
            .await?;
        let extra = &claims.additional_claims().claims;

        let groups_claim = match &self.kind {
            Kind::Organization { groups_claim } => groups_claim.as_deref(),
            _ => None,
        };
        let mut groups = groups_claim.and_then(|claim| groups(extra, claim));
        let mut name = claims.name().and_then(|name| name.get(None)).cloned();
        let mut email = claims
            .email()
            .map(|email| (email.to_string(), claims.email_verified()));
        // Some providers keep the ID token small and leave these to the
        // userinfo endpoint. Microsoft's is of Microsoft Graph, and has the
        // ID token's claims.
        let more =
            (groups_claim.is_some() && groups.is_none()) || name.is_none() || email.is_none();
        if more
            && !matches!(self.kind, Kind::Microsoft { .. })
            && let Ok(request) = client.user_info(
                tokens.access_token().clone(),
                Some(claims.subject().clone()),
            )
        {
            match request.request_async(&self.http).await {
                Ok(info) => {
                    let info: UserInfoClaims<ExtraClaims, CoreGenderClaim> = info;
                    if let Some(claim) = groups_claim {
                        groups = groups
                            .or_else(|| self::groups(&info.additional_claims().claims, claim));
                    }
                    name = name.or_else(|| info.name().and_then(|name| name.get(None)).cloned());
                    email = email.or_else(|| {
                        info.email()
                            .map(|email| (email.to_string(), info.email_verified()))
                    });
                }
                // Which says nothing of whether there are groups that give access.
                Err(error) if groups_claim.is_some() && groups.is_none() => {
                    return Err(anyhow::Error::new(error).context("the userinfo request failed"));
                }
                Err(error) => {
                    let error = anyhow::Error::new(error);
                    tracing::warn!("the userinfo request failed: {error:#}");
                }
            }
        }
        if let Some(claim) = groups_claim
            && groups.is_none()
        {
            // Entra ID leaves groups out, naming them here, for members of
            // more than 200.
            let overage = extra.contains_key("_claim_names");
            tracing::warn!(
                claim,
                overage,
                "the provider sent no groups claim; see the README on groups"
            );
        }

        let (email, email_verified, verified_emails) = emails(&self.kind, email, extra);
        let name = name
            .map(|name| name.to_string())
            .or_else(|| claims.preferred_username().map(|name| name.to_string()))
            .filter(|name| !name.trim().is_empty())
            .or_else(|| email.clone())
            .unwrap_or_else(|| claims.subject().to_string());
        Ok(Identity {
            provider: self.provider,
            issuer: claims.issuer().to_string(),
            subject: claims.subject().to_string(),
            name,
            email,
            email_verified,
            verified_emails,
            groups: groups.unwrap_or_default(),
        })
    }

    /// The claims of `id_token`, as its signature, issuer, audience, expiry
    /// and nonce are checked; with the client of the keys that checked it.
    async fn verified<'t>(
        &self,
        metadata: Arc<ProviderMetadataWithLogout>,
        mut client: OidcClient,
        id_token: &'t OidcIdToken,
        nonce: &Nonce,
    ) -> Result<(&'t IdTokenClaims<ExtraClaims, CoreGenderClaim>, OidcClient)> {
        // For Microsoft, the issuer is checked below.
        let verify = |client: &OidcClient| {
            let verifier = client.id_token_verifier();
            let verifier = match self.kind {
                Kind::Microsoft { .. } => verifier.require_issuer_match(false),
                _ => verifier,
            };
            id_token.claims(&verifier, nonce)
        };
        let claims = match verify(&client) {
            // Maybe by a key the provider has had since it was asked.
            Err(ClaimsVerificationError::SignatureVerification(error)) => {
                match self.newer_keys(&metadata).await? {
                    Some(newer) => {
                        client = self.client(&newer);
                        verify(&client)
                    }
                    None => Err(ClaimsVerificationError::SignatureVerification(error)),
                }
            }
            verified => verified,
        }
        .context("the ID token is not valid")?;
        if let Kind::Microsoft { authority } = &self.kind {
            let tenant = claims
                .additional_claims()
                .claims
                .get("tid")
                .and_then(Value::as_str);
            ensure!(
                microsoft_issuer(authority, claims.issuer().as_str(), tenant),
                "the ID token's issuer {} is not that of its tenant",
                claims.issuer().as_str()
            );
        }
        Ok((claims, client))
    }

    /// The provider's sign-out, which leads back here, if it has one.
    pub(crate) async fn logout_url(&self) -> Result<Option<Url>> {
        let metadata = self.metadata().await?;
        Ok(metadata
            .additional_metadata()
            .end_session_endpoint
            .clone()
            .map(|endpoint| {
                LogoutRequest::from(endpoint)
                    .set_client_id(ClientId::new(self.client_id.clone()))
                    .set_post_logout_redirect_uri(PostLogoutRedirectUrl::from_url(
                        self.signed_out_url.clone(),
                    ))
                    .http_get_url()
            }))
    }
}

/// What Google and Microsoft are asked for.
fn profile() -> Vec<String> {
    ["openid", "profile", "email"].map(str::to_owned).to_vec()
}

/// Whether `issuer` is that of Microsoft's `tenant`, which the token names.
fn microsoft_issuer(authority: &str, issuer: &str, tenant: Option<&str>) -> bool {
    tenant.is_some_and(|tenant| {
        !tenant.is_empty()
            && tenant
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
            && issuer == format!("{authority}/{tenant}/v2.0")
    })
}

/// The email, whether it is theirs, and those that make an administrator.
fn emails(
    kind: &Kind,
    email: Option<(String, Option<bool>)>,
    claims: &Map<String, Value>,
) -> (Option<String>, bool, Vec<String>) {
    let Some((email, verified)) = email else {
        return (None, false, Vec::new());
    };
    let admin = belongs(kind, verified, claims, true)
        && !email.trim().is_empty()
        && owns_domain(kind, &email, claims);
    let vouched = if admin {
        vec![email.clone()]
    } else {
        Vec::new()
    };
    (Some(email), belongs(kind, verified, claims, false), vouched)
}

/// Whether the email is theirs, as the provider tells: by the claim of
/// OpenID Connect, or for Microsoft, always for personal accounts, and for
/// those of work only as the optional claim `xms_edov` says the owner of
/// the email's domain has been verified. The organization's own provider
/// is trusted unless it says otherwise, as many leave the claim out; but
/// not `to_be_admin`, which only an email it vouches for makes one.
fn belongs(
    kind: &Kind,
    verified: Option<bool>,
    claims: &Map<String, Value>,
    to_be_admin: bool,
) -> bool {
    match kind {
        Kind::Organization { .. } if !to_be_admin => verified != Some(false),
        Kind::Organization { .. } | Kind::Google => verified == Some(true),
        Kind::Microsoft { .. } => {
            let tenant = claims.get("tid").and_then(Value::as_str);
            tenant == Some(MICROSOFT_CONSUMERS)
                || match claims.get("xms_edov") {
                    Some(Value::Bool(verified)) => *verified,
                    Some(Value::String(verified)) => matches!(verified.as_str(), "true" | "1"),
                    _ => false,
                }
        }
    }
}

/// Whether the provider owns the domain of `email`, enough to vouch that it
/// is an administrator's: Google that of Gmail, or the domain of the Google
/// Workspace of the account (`hd`); Microsoft, of personal accounts, those of
/// Outlook.com. Their accounts can be of any email, made by who could once
/// read its mail. Microsoft's work accounts are as `belongs` says, and the
/// organization's provider is its own.
fn owns_domain(kind: &Kind, email: &str, claims: &Map<String, Value>) -> bool {
    let domain = || {
        let (_, domain) = email.trim().rsplit_once('@')?;
        Some(domain.to_lowercase())
    };
    let listed = |domains: &[&str]| domain().is_some_and(|domain| domains.contains(&&*domain));
    match kind {
        Kind::Organization { .. } => true,
        Kind::Google => {
            listed(GOOGLE_DOMAINS)
                || claims
                    .get("hd")
                    .and_then(Value::as_str)
                    .zip(domain())
                    .is_some_and(|(hd, domain)| hd.eq_ignore_ascii_case(&domain))
        }
        Kind::Microsoft { .. } => {
            claims.get("tid").and_then(Value::as_str) != Some(MICROSOFT_CONSUMERS)
                || listed(MICROSOFT_DOMAINS)
        }
    }
}

/// The groups `claim` lists: a claim of that very name, or else a dotted
/// path, such as Keycloak's `realm_access.roles`. None if there is none.
fn groups(claims: &Map<String, Value>, claim: &str) -> Option<Vec<String>> {
    let value = claims.get(claim).or_else(|| {
        let mut parts = claim.split('.');
        let first = claims.get(parts.next()?)?;
        parts.try_fold(first, |value, part| value.get(part))
    })?;
    match value {
        Value::String(group) => Some(vec![group.clone()]),
        Value::Array(groups) => Some(
            groups
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn groups_are_found_by_name_or_path() {
        let Some(claims) = json!({
            "groups": ["a", "b", 3],
            "https://example.test/groups": ["c"],
            "realm_access": { "roles": ["d"] },
            "single": "e",
            "number": 1,
        })
        .as_object()
        .cloned() else {
            unreachable!()
        };
        let found = |claim| groups(&claims, claim).map(|groups| groups.join(","));
        assert_eq!(found("groups").as_deref(), Some("a,b"));
        assert_eq!(found("https://example.test/groups").as_deref(), Some("c"));
        assert_eq!(found("realm_access.roles").as_deref(), Some("d"));
        assert_eq!(found("single").as_deref(), Some("e"));
        assert_eq!(found("number"), None);
        assert_eq!(found("absent"), None);
        assert_eq!(found("realm_access.absent"), None);
    }

    #[test]
    fn a_microsoft_token_has_the_issuer_of_its_tenant() {
        let authority = "https://login.microsoftonline.com";
        let tenant = "72f988bf-86f1-41af-91ab-2d7cd011db47";
        let issuer = format!("{authority}/{tenant}/v2.0");
        assert!(microsoft_issuer(authority, &issuer, Some(tenant)));
        let consumers = format!("{authority}/{MICROSOFT_CONSUMERS}/v2.0");
        assert!(microsoft_issuer(
            authority,
            &consumers,
            Some(MICROSOFT_CONSUMERS)
        ));
        // Of another tenant, or of none, or with one that is not a name.
        assert!(!microsoft_issuer(authority, &consumers, Some(tenant)));
        assert!(!microsoft_issuer(authority, &issuer, None));
        assert!(!microsoft_issuer(
            authority,
            &format!("{authority}//v2.0"),
            Some("")
        ));
        let sneaky = format!("{authority}/a/b/v2.0");
        assert!(!microsoft_issuer(authority, &sneaky, Some("a/b")));
        assert!(!microsoft_issuer(
            authority,
            &format!("https://evil.test/{tenant}/v2.0"),
            Some(tenant)
        ));
        assert!(!microsoft_issuer(
            authority,
            &format!("{authority}/{{tenantid}}/v2.0"),
            Some("{tenantid}")
        ));
    }

    #[test]
    fn emails_count_only_as_the_provider_vouches_for_them() {
        let organization = Kind::Organization {
            groups_claim: Some("groups".to_owned()),
        };
        let microsoft = Kind::Microsoft {
            authority: "https://login.microsoftonline.com".to_owned(),
        };
        let claims = |value: Value| value.as_object().cloned().unwrap();
        let none = claims(json!({}));
        let vouched = |kind: &Kind, verified: Option<bool>, claims: &Map<String, Value>| {
            let admin = belongs(kind, verified, claims, true);
            // Who may be an administrator by it has it verified.
            assert!(!admin || belongs(kind, verified, claims, false));
            admin
        };
        for kind in [&organization, &Kind::Google] {
            assert!(vouched(kind, Some(true), &none));
            assert!(!vouched(kind, Some(false), &none));
            assert!(!vouched(kind, None, &none));
        }
        // The organization's own is trusted to tell, unless it says not.
        assert!(belongs(&organization, None, &none, false));
        assert!(!belongs(&organization, Some(false), &none, false));
        assert!(!belongs(&Kind::Google, None, &none, false));
        // Microsoft says nothing of it, but of personal accounts, and of
        // work accounts by the optional claim.
        let personal = claims(json!({"tid": MICROSOFT_CONSUMERS}));
        assert!(vouched(&microsoft, None, &personal));
        let work = |edov: Value| claims(json!({"tid": "72f988bf", "xms_edov": edov}));
        assert!(vouched(&microsoft, None, &work(json!(true))));
        assert!(vouched(&microsoft, None, &work(json!("1"))));
        assert!(!vouched(&microsoft, None, &work(json!(false))));
        assert!(!vouched(&microsoft, None, &work(Value::Null)));
        let unclaimed = claims(json!({"tid": "72f988bf"}));
        assert!(!vouched(&microsoft, Some(true), &unclaimed));
        assert!(!belongs(&microsoft, Some(true), &unclaimed, false));
    }

    #[test]
    fn administrators_are_of_domains_their_provider_owns() {
        let claims = |value: Value| value.as_object().cloned().unwrap();
        let admins = |kind: &Kind, email: &str, claims: &Map<String, Value>| {
            let email = Some((email.to_owned(), Some(true)));
            !emails(kind, email, claims).2.is_empty()
        };
        let none = claims(json!({}));
        // Google: Gmail, or the domain of the account's own Workspace.
        assert!(admins(&Kind::Google, "pat@gmail.com", &none));
        assert!(admins(&Kind::Google, "Pat@GoogleMail.com", &none));
        assert!(!admins(&Kind::Google, "pat@example.test", &none));
        let workspace = claims(json!({"hd": "Example.test"}));
        assert!(admins(&Kind::Google, "pat@example.test", &workspace));
        assert!(!admins(&Kind::Google, "pat@other.test", &workspace));
        assert!(!admins(&Kind::Google, "pat@sub.example.test", &workspace));
        assert!(!admins(&Kind::Google, "example.test", &workspace));
        assert!(!admins(&Kind::Google, "", &workspace));

        // Microsoft: of personal accounts, Outlook.com's; of work accounts,
        // as the owner of the domain is verified.
        let microsoft = Kind::Microsoft {
            authority: "https://login.microsoftonline.com".to_owned(),
        };
        let personal = claims(json!({"tid": MICROSOFT_CONSUMERS}));
        for email in [
            "pat@outlook.com",
            "pat@hotmail.com",
            "pat@live.com",
            "pat@MSN.com",
        ] {
            assert!(admins(&microsoft, email, &personal), "{email}");
        }
        assert!(!admins(&microsoft, "pat@gmail.com", &personal));
        assert!(!admins(&microsoft, "pat@example.test", &personal));
        let work = claims(json!({"tid": "72f988bf", "xms_edov": true}));
        assert!(admins(&microsoft, "pat@example.test", &work));
        assert!(!admins(&microsoft, "", &work));

        // The organization's own provider is its own.
        let organization = Kind::Organization {
            groups_claim: Some("groups".to_owned()),
        };
        assert!(admins(&organization, "pat@example.test", &none));
        assert!(admins(&organization, "pat", &none));
        assert!(!admins(&organization, " ", &none));
    }

    #[test]
    fn the_internal_url_stands_for_the_issuers_own() {
        let internal = Internal {
            issuer: "https://id.example.test/dex".to_owned(),
            internal: "http://dex:5556/dex".to_owned(),
        };
        let rewritten = |url| internal.rewrite(url);
        assert_eq!(
            rewritten("https://id.example.test/dex/.well-known/openid-configuration").as_deref(),
            Some("http://dex:5556/dex/.well-known/openid-configuration")
        );
        assert_eq!(
            rewritten("https://id.example.test/dex/token?a=1").as_deref(),
            Some("http://dex:5556/dex/token?a=1")
        );
        assert_eq!(
            rewritten("https://id.example.test/dex").as_deref(),
            Some("http://dex:5556/dex")
        );
        // Of no other site, nor another path that only starts the same.
        assert_eq!(rewritten("https://id.example.test/dexter/keys"), None);
        assert_eq!(rewritten("https://id.example.test/other"), None);
        assert_eq!(rewritten("https://evil.test/dex/keys"), None);
        assert_eq!(
            rewritten("https://id.example.test.evil.test/dex/keys"),
            None
        );
    }
}
