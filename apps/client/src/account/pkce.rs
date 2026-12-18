use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::{Failure, callback::PATH};

const AUTHORIZE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize?";
pub(super) const SCOPE: &str = "XboxLive.signin";

pub(super) struct Attempt {
    verifier: Zeroizing<String>,
    state: Zeroizing<String>,
}

impl Attempt {
    pub(super) fn new() -> Result<Self, Failure> {
        Ok(Self {
            verifier: random_parameter()?,
            state: random_parameter()?,
        })
    }

    pub(super) fn state(&self) -> &str {
        &self.state
    }

    pub(super) fn authorize_url(&self, client_id: &str, port: u16) -> Zeroizing<String> {
        let redirect_uri = redirect_uri(port);
        let challenge = base64url(&Sha256::digest(self.verifier.as_bytes()));
        encode_fields(
            AUTHORIZE,
            &[
                ("client_id", client_id),
                ("response_type", "code"),
                ("response_mode", "query"),
                ("redirect_uri", &redirect_uri),
                ("scope", SCOPE),
                ("state", self.state()),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                ("prompt", "select_account"),
            ],
        )
    }

    pub(super) fn token_form(self, client_id: &str, port: u16, code: &str) -> Zeroizing<String> {
        let redirect_uri = redirect_uri(port);
        encode_fields(
            "",
            &[
                ("client_id", client_id),
                ("grant_type", "authorization_code"),
                ("redirect_uri", &redirect_uri),
                ("scope", SCOPE),
                ("code", code),
                ("code_verifier", &self.verifier),
            ],
        )
    }
}

fn redirect_uri(port: u16) -> String {
    format!("http://127.0.0.1:{port}{PATH}")
}

fn random_parameter() -> Result<Zeroizing<String>, Failure> {
    let mut random = Zeroizing::new([0_u8; 32]);
    getrandom::fill(&mut random[..]).map_err(|_| Failure::Entropy)?;
    Ok(base64url(&random[..]))
}

fn base64url(bytes: &[u8]) -> Zeroizing<String> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut encoded = Zeroizing::new(String::with_capacity((bytes.len() * 4).div_ceil(3)));
    let mut pending = 0_u16;
    let mut bits = 0;
    for &byte in bytes {
        pending = (pending << 8) | u16::from(byte);
        bits += 8;
        while bits >= 6 {
            bits -= 6;
            encoded.push(char::from(ALPHABET[usize::from(pending >> bits) & 63]));
        }
    }
    if bits > 0 {
        encoded.push(char::from(
            ALPHABET[usize::from(pending << (6 - bits)) & 63],
        ));
    }
    encoded
}

fn encode_fields(prefix: &str, fields: &[(&str, &str)]) -> Zeroizing<String> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    // Reserve the maximum encoded size before writing any sensitive values.
    let field_capacity: usize = fields
        .iter()
        .map(|(key, value)| key.len() + 2 + 3 * value.len())
        .sum();
    let mut encoded = Zeroizing::new(String::with_capacity(prefix.len() + field_capacity));
    encoded.push_str(prefix);
    for (index, &(key, value)) in fields.iter().enumerate() {
        if index != 0 {
            encoded.push('&');
        }
        encoded.push_str(key);
        encoded.push('=');
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                encoded.push(char::from(byte));
            } else {
                encoded.push('%');
                encoded.push(char::from(HEX[usize::from(byte >> 4)]));
                encoded.push(char::from(HEX[usize::from(byte & 15)]));
            }
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 7636 Appendix B verifier and SHA-256 challenge.
    const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

    fn fixture() -> Attempt {
        Attempt {
            verifier: Zeroizing::new(VERIFIER.to_owned()),
            state: Zeroizing::new("fixture+state&prompt=none".to_owned()),
        }
    }

    #[test]
    fn rfc_s256_authorization_query() {
        let attempt = fixture();
        assert_eq!(attempt.state(), "fixture+state&prompt=none");
        let url = attempt.authorize_url("fixture/client", 45123);
        assert_eq!(
            url.as_str(),
            format!(
                concat!(
                    "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize?",
                    "client_id=fixture%2Fclient&response_type=code&response_mode=query",
                    "&redirect_uri=http%3A%2F%2F127.0.0.1%3A45123%2Fkestrel%2Fcallback",
                    "&scope=XboxLive.signin&state=fixture%2Bstate%26prompt%3Dnone",
                    "&code_challenge={}&code_challenge_method=S256&prompt=select_account"
                ),
                CHALLENGE
            )
        );
    }

    #[test]
    fn redemption_form_contains_exact_redirect_and_encoded_values() {
        let form = fixture().token_form("fixture/client", 45123, "a+b &=#/%é");
        assert_eq!(
            form.as_str(),
            format!(
                concat!(
                    "client_id=fixture%2Fclient&grant_type=authorization_code",
                    "&redirect_uri=http%3A%2F%2F127.0.0.1%3A45123%2Fkestrel%2Fcallback",
                    "&scope=XboxLive.signin&code=a%2Bb%20%26%3D%23%2F%25%C3%A9",
                    "&code_verifier={}"
                ),
                VERIFIER
            )
        );
    }

    #[test]
    fn independently_generated_parameters_are_unpadded_base64url() {
        let first = Attempt::new().expect("OS entropy is available");
        let second = Attempt::new().expect("OS entropy is available");
        for parameter in [first.state(), first.verifier.as_str(), second.state()] {
            assert_eq!(parameter.len(), 43);
            assert!(
                parameter
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            );
        }
        assert!(first.state() != first.verifier.as_str());
        assert!(first.state() != second.state());
        assert!(first.verifier.as_str() != second.verifier.as_str());
    }
}
