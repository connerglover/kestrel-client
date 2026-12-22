//! Successful token responses for the session-only authorization code flow.
//! <https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow#successful-response>
use super::{Failure, pkce::SCOPE};
use serde::{Deserialize, Deserializer};
use std::time::{Duration, Instant};

const MAX_BODY: usize = 64 * 1024;
const MAX_ACCESS: usize = 16 * 1024;

/// Borrow the opaque token from the caller's short-lived response buffer.
pub(super) struct Grant<'a> {
    pub access: &'a str,
    pub expires: Instant,
}

#[derive(Deserialize)]
struct Response<'a> {
    token_type: &'a str,
    access_token: &'a str,
    expires_in: u64,
    // Require explicit confirmation even though Microsoft permits omission.
    scope: &'a str,
    // Ignore unrelated metadata, but reject these fields even if null.
    #[serde(
        default,
        rename = "refresh_token",
        alias = "id_token",
        alias = "error",
        deserialize_with = "reject"
    )]
    _unexpected: (),
}

fn reject<'de, D: Deserializer<'de>>(_: D) -> Result<(), D::Error> {
    Err(serde::de::Error::custom("unexpected token response field"))
}

// RFC 6750 §2.1 bearer syntax. Leave the contents opaque.
fn valid_access(token: &str) -> bool {
    let value = token.trim_end_matches('=');
    token.len() <= MAX_ACCESS
        && !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/".contains(&b))
}

pub(super) fn parse(body: &[u8], start: Instant) -> Result<Grant<'_>, Failure> {
    // Derived structs also accept positional arrays. Require a JSON object.
    if body.len() > MAX_BODY || !body.trim_ascii_start().starts_with(b"{") {
        return Err(Failure::Denied);
    }
    let json = std::str::from_utf8(body).map_err(|_| Failure::Denied)?;
    let response: Response<'_> = serde_json::from_str(json).map_err(|_| Failure::Denied)?;
    if !response.token_type.eq_ignore_ascii_case("Bearer")
        || !response.scope.eq_ignore_ascii_case(SCOPE)
        || !valid_access(response.access_token)
        || response.expires_in == 0
    {
        return Err(Failure::Denied);
    }
    let expires = start
        .checked_add(Duration::from_secs(response.expires_in))
        .ok_or(Failure::Denied)?;
    Ok(Grant {
        access: response.access_token,
        expires,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{"token_type":"Bearer","scope":"XboxLive.signin","expires_in":60,"access_token":"fixture"}"#;

    #[test]
    fn borrows_the_token_and_counts_seconds_from_request_start() {
        let body = br#" {"access_token":"opaque-._~+/==","token_type":"bearer",
            "scope":"XBOXLive.SignIn","expires_in":60,"ext_expires_in":180}"#;
        let start = Instant::now();
        let grant = parse(body, start).unwrap();
        assert_eq!(grant.access, "opaque-._~+/==");
        assert!(body.as_ptr_range().contains(&grant.access.as_ptr()));
        assert_eq!(grant.expires, start + Duration::from_secs(60));
    }

    #[test]
    fn rejects_duplicate_mixed_and_ambiguous_responses() {
        let start = Instant::now();
        for extra in [
            r#""token_type":"Bearer""#,
            r#""access\u005ftoken":"fixture""#,
            r#""expires_in":60"#,
            r#""scope":"XboxLive.signin""#,
            r#""refresh_token":"other""#,
            r#""id_token":null"#,
            r#""error":"invalid_grant""#,
        ] {
            let body = VALID.replace('{', &format!("{{{extra},"));
            assert_eq!(parse(body.as_bytes(), start).err(), Some(Failure::Denied));
        }
        for (from, to) in [
            ("Bearer", "Basic"),
            (r#""scope":"XboxLive.signin","#, ""),
            ("XboxLive.signin", "XboxLive.signin offline_access"),
            ("60", "0"),
            ("60", "-1"),
            ("60", "1.5"),
            ("60", r#""60""#),
            ("60", "18446744073709551615"),
            ("fixture", ""),
            ("fixture", "a=b"),
            ("fixture", "a b"),
            ("fixture", "é"),
        ] {
            let body = VALID.replace(from, to);
            assert_eq!(parse(body.as_bytes(), start).err(), Some(Failure::Denied));
        }
        let array = br#"["Bearer","fixture",60,"XboxLive.signin"]"#;
        assert_eq!(parse(array, start).err(), Some(Failure::Denied));
    }

    #[test]
    fn bounds_the_response_and_opaque_token_separately() {
        let start = Instant::now();
        let mut body = VALID.replace("fixture", &"a".repeat(MAX_ACCESS));
        assert!(parse(body.as_bytes(), start).is_ok());
        body.insert(body.len() - 2, 'a');
        assert_eq!(parse(body.as_bytes(), start).err(), Some(Failure::Denied));
        let mut padded = VALID.as_bytes().to_vec();
        padded.resize(MAX_BODY, b' ');
        assert!(parse(&padded, start).is_ok());
        padded.push(b' ');
        assert_eq!(parse(&padded, start).err(), Some(Failure::Denied));
    }
}
