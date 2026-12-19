use mogu_core::LoadError::{self, *};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::{
    Agent, Body,
    http::{HeaderMap, HeaderValue, Request, Response, header},
};
use zeroize::Zeroizing;

const MAX_BYTES: u64 = 4 * 1024 * 1024;
pub(super) type Transport =
    Box<dyn Fn(Request<Vec<u8>>) -> Result<Response<Body>, LoadError> + Send + Sync>;

pub(super) fn http() -> Transport {
    let agent: Agent = Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    Box::new(move |request| agent.run(request).map_err(|_| Network))
}

pub(super) fn execute(
    send: &Transport,
    key: &str,
    bearer: bool,
    payload: Value,
) -> Result<Value, LoadError> {
    if key.is_empty() || !key.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(Unauthorized);
    }
    let authorization;
    let value = if bearer {
        authorization = Zeroizing::new(format!("Bearer {key}"));
        authorization.as_str()
    } else {
        key
    };
    let mut auth = HeaderValue::from_str(value).map_err(|_| Unauthorized)?;
    auth.set_sensitive(true);
    let request = Request::post("https://api.linear.app/graphql")
        .header(header::AUTHORIZATION, auth)
        .header(header::CONTENT_TYPE, "application/json")
        .body(serde_json::to_vec(&payload).map_err(|_| InvalidResponse)?)
        .map_err(|_| InvalidResponse)?;
    let mut response = send(request)?;
    let status = response.status().as_u16();
    let limited = RateLimited {
        retry_after_seconds: delay(response.headers(), SystemTime::now()),
    };
    match status {
        401 => return Err(Unauthorized),
        403 => return Err(Forbidden),
        429 => return Err(limited),
        408 | 500..=599 => return Err(Network),
        200 | 400 => {}
        _ => return Err(InvalidResponse),
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|error| match error {
            ureq::Error::BodyExceedsLimit(_) => InvalidResponse,
            _ => Network,
        })?;
    let mut envelope: Value = serde_json::from_slice(&bytes).map_err(|_| InvalidResponse)?;
    if let Some(errors) = envelope.get("errors") {
        let errors = errors.as_array().ok_or(InvalidResponse)?;
        // A resolver for a nested response field can fail *after* a write.
        // Treat partial results as uncertain even for a field-level denial.
        if payload["query"]
            .as_str()
            .is_some_and(|q| q.trim_start().starts_with("mutation "))
            && (!envelope["data"].is_null()
                || errors
                    .iter()
                    .any(|e| e["path"].as_array().is_some_and(|path| path.len() > 1)))
        {
            return Err(InvalidResponse);
        }
        let mut failure = InvalidResponse;
        for error in errors {
            let ext = &error["extensions"];
            for label in [&ext["code"], &ext["type"]] {
                match label.as_str() {
                    Some("UNAUTHENTICATED" | "AUTHENTICATION_ERROR" | "authentication error") => {
                        return Err(Unauthorized);
                    }
                    Some("FORBIDDEN" | "forbidden") => failure = Forbidden,
                    Some("RATELIMITED" | "ratelimited") if failure != Forbidden => {
                        failure = limited
                    }
                    _ => {}
                }
            }
        }
        return Err(failure);
    }
    if status != 200 || !envelope["data"].is_object() {
        return Err(InvalidResponse);
    }
    Ok(envelope["data"].take())
}

fn delay(headers: &HeaderMap, now: SystemTime) -> Option<u64> {
    let number = |name: &str| headers.get(name)?.to_str().ok()?.parse::<u64>().ok();
    if let Some(seconds) = number("retry-after") {
        return Some(seconds);
    }
    let now = u64::try_from(now.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()?;
    // Linear reports independent windows in epoch milliseconds. Only exhausted
    // budgets constrain the next attempt.
    [
        "requests",
        "endpoint-requests",
        "complexity",
        "endpoint-complexity",
    ]
    .into_iter()
    .filter(|kind| number(&format!("x-ratelimit-{kind}-remaining")) == Some(0))
    .filter_map(|kind| number(&format!("x-ratelimit-{kind}-reset")))
    .map(|reset| reset.saturating_sub(now).div_ceil(1000))
    .max()
}

#[test]
fn retry_delay_uses_the_latest_exhausted_window_and_rounds_up() {
    let mut headers = HeaderMap::new();
    let now = UNIX_EPOCH + Duration::from_secs(10);
    headers.insert("x-ratelimit-requests-reset", "15001".parse().unwrap());
    assert_eq!(delay(&headers, now), None);
    headers.insert("x-ratelimit-requests-remaining", "0".parse().unwrap());
    headers.insert("x-ratelimit-complexity-remaining", "0".parse().unwrap());
    headers.insert("x-ratelimit-complexity-reset", "11000".parse().unwrap());
    assert_eq!(delay(&headers, now), Some(6));
    headers.insert("retry-after", "9".parse().unwrap());
    assert_eq!(delay(&headers, now), Some(9));
}
