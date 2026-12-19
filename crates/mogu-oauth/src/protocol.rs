use super::*;
use std::time::Duration;
use ureq::{
    Agent, Body,
    http::{HeaderValue, Request, Response, header},
};

const TOKEN: &str = "https://api.linear.app/oauth/token";
const REVOKE: &str = "https://api.linear.app/oauth/revoke";
const GRAPHQL: &str = "https://api.linear.app/graphql";

pub(super) type Http = Arc<dyn Fn(Request<&[u8]>) -> Result<Response<Body>> + Send + Sync>;

pub(super) fn https() -> Http {
    let agent: Agent = Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    Arc::new(move |request| agent.run(request).map_err(|_| Error::Network))
}

fn send(http: &Http, request: Request<&[u8]>) -> Result<Zeroizing<Vec<u8>>> {
    let mut response = http(request)?;
    match response.status().as_u16() {
        200 => {}
        400 | 401 | 403 => return Err(Error::Reauthorize),
        429 => return Err(Error::RateLimited),
        408 | 500..=599 => return Err(Error::Network),
        _ => return Err(Error::InvalidResponse),
    }
    response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_vec()
        .map(Zeroizing::new)
        .map_err(|e| match e {
            ureq::Error::BodyExceedsLimit(_) => Error::InvalidResponse,
            _ => Error::Network,
        })
}

fn form(
    http: &Http,
    endpoint: &'static str,
    fields: &[(&str, &str)],
) -> Result<Zeroizing<Vec<u8>>> {
    let body = Zeroizing::new(
        url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields.iter().copied())
            .finish(),
    );
    let request = Request::post(endpoint)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(body.as_bytes())
        .map_err(|_| Error::InvalidResponse)?;
    send(http, request)
}

pub(super) fn revoke(http: &Http, refresh: &str) -> Result<()> {
    form(
        http,
        REVOKE,
        &[("token", refresh), ("token_type_hint", "refresh_token")],
    )
    .map(drop)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Grant {
    Text(String),
    Legacy(Vec<String>),
}

impl Grant {
    fn matches(&self, requested: Scope) -> bool {
        let parts: Vec<_> = match self {
            Self::Text(s) => s.split_ascii_whitespace().collect(),
            Self::Legacy(v) => v.iter().map(String::as_str).collect(),
        };
        match requested {
            Scope::Read => parts == ["read"],
            Scope::Edit => parts == ["read", "issues:create"] || parts == ["issues:create", "read"],
        }
    }
}

#[derive(Deserialize)]
struct Tokens {
    access_token: Secret,
    refresh_token: Secret,
    expires_in: u64,
    token_type: String,
    scope: Grant,
}

fn identity(http: &Http, token: &str) -> Result<Account> {
    let bearer = Zeroizing::new(format!("Bearer {token}"));
    let mut auth = HeaderValue::from_str(&bearer).map_err(|_| Error::InvalidResponse)?;
    auth.set_sensitive(true);
    let request = Request::post(GRAPHQL)
        .header(header::AUTHORIZATION, auth)
        .header(header::CONTENT_TYPE, "application/json")
        .body(br#"{"query":"query Identity { viewer { id } organization { id } }"}"#.as_slice())
        .map_err(|_| Error::InvalidResponse)?;
    let data: serde_json::Value =
        serde_json::from_slice(&send(http, request)?).map_err(|_| Error::InvalidResponse)?;
    if data.get("errors").is_some() {
        return Err(Error::InvalidResponse);
    }
    let id = |field: &str| {
        data["data"][field]["id"]
            .as_str()
            .ok_or(Error::InvalidResponse)
            .map(str::to_owned)
    };
    let account = Account {
        user_id: id("viewer")?,
        workspace_id: id("organization")?,
    };
    if !account.valid() {
        return Err(Error::InvalidResponse);
    }
    Ok(account)
}

impl Session {
    pub(super) fn exchange(
        &self,
        grant: &[(&str, &str)],
        scope: Scope,
        expected: Option<&Account>,
    ) -> Result<Credentials> {
        let issued = now()?;
        let mut fields = grant.to_vec();
        fields.push(("client_id", &self.client_id));
        let bytes = form(&self.http, TOKEN, &fields)?;
        let tokens: Tokens = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidResponse)?;
        if !tokens.token_type.eq_ignore_ascii_case("bearer")
            || !tokens.scope.matches(scope)
            || !(1..=REFRESH_LIFETIME).contains(&tokens.expires_in)
            || !valid_token(&tokens.access_token)
            || !valid_token(&tokens.refresh_token)
        {
            return Err(Error::InvalidResponse);
        }
        let account = identity(&self.http, &tokens.access_token)?;
        if expected.is_some_and(|old| old != &account) {
            return Err(Error::AccountMismatch);
        }
        Ok(Credentials {
            version: 1,
            client_id: self.client_id.clone(),
            scope,
            account,
            issued,
            expires: issued.checked_add(tokens.expires_in).ok_or(Error::Clock)?,
            access: tokens.access_token,
            refresh: tokens.refresh_token,
        })
    }
}
