//! The only servers that signing in talks to.
use crate::{Problem, Result};
use std::{io::Read, sync::OnceLock, time::Duration};

pub const MICROSOFT: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
pub const XBOX: &str = "https://user.auth.xboxlive.com/user/authenticate";
pub const XSTS: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
pub const MINECRAFT: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
pub const PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";
pub const SKINS: &str = "https://textures.minecraft.net/texture/";
const MOST: u64 = 256 << 10;

pub enum Body<'a> {
    Form(&'a [(&'a str, &'a str)]),
    Json(serde_json::Value),
    /// Read a page as the owner of this session.
    Session(&'a str),
}

pub struct Reply {
    pub status: u16,
    pub json: serde_json::Value,
}

/// Tests answer in place of the real servers.
pub trait Web {
    fn send(&self, url: &'static str, body: Body) -> Result<Reply>;
}

pub fn encode(fields: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (name, value) in fields {
        if !out.is_empty() {
            out.push('&');
        }
        out.push_str(name);
        out.push('=');
        for b in value.bytes() {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                out.push(b.into());
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

pub struct Online;
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent("kestrel-launcher")
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into()
    })
}
/// One of Mojang's pictures of a skin.
pub fn picture(url: &str) -> Option<Vec<u8>> {
    let mut answer = url
        .starts_with(SKINS)
        .then(|| agent().get(url).call())?
        .ok()?;
    let mut bytes = Vec::new();
    let read = answer.body_mut().as_reader().take(MOST);
    { read }.read_to_end(&mut bytes).ok()?;
    (answer.status().as_u16() == 200).then_some(bytes)
}
/// Where players and their skins are looked up.
const PEOPLE: [&str; 3] = [
    "https://api.mojang.com/users/profiles/minecraft/",
    "https://sessionserver.mojang.com/session/minecraft/profile/",
    SKINS,
];
fn no_answer(_: impl std::fmt::Debug) -> Problem {
    Problem::Offline("Mojang couldn't be reached.".into())
}
/// What Mojang says about a player, or nothing if there is nobody.
pub fn look_up(url: &str) -> Result<Option<Vec<u8>>> {
    if !PEOPLE.iter().any(|p| url.starts_with(p)) {
        return Err(Problem::Other("That isn't an address of Mojang's.".into()));
    }
    let mut answer = agent().get(url).call().map_err(no_answer)?;
    match answer.status().as_u16() {
        200 => {}
        204 | 404 => return Ok(None),
        code => return Err(Problem::Other(format!("Mojang answered {code}."))),
    }
    let mut bytes = Vec::new();
    let read = answer.body_mut().as_reader().take(MOST);
    { read }.read_to_end(&mut bytes).map_err(no_answer)?;
    Ok(Some(bytes))
}
/// Give the owner of this session another skin. Answers with Mojang's number for how it went.
pub fn wear(session: &str, slim: bool, file: &[u8]) -> Result<u16> {
    const LINE: &str = "kestrel-7c1f0e52a94d";
    let shape = if slim { "slim" } else { "classic" };
    let mut body = format!(
        "--{LINE}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{shape}\r\n\
         --{LINE}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\n\
         Content-Type: image/png\r\n\r\n"
    )
    .into_bytes();
    body.extend(file);
    body.extend(format!("\r\n--{LINE}--\r\n").bytes());
    let ask = agent()
        .post("https://api.minecraftservices.com/minecraft/profile/skins")
        .header("Authorization", format!("Bearer {session}"))
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={LINE}"),
        );
    Ok(ask.send(&body[..]).map_err(no_answer)?.status().as_u16())
}
impl Web for Online {
    fn send(&self, url: &'static str, body: Body) -> Result<Reply> {
        let agent = agent();
        let host = url.split('/').nth(2).unwrap_or(url);
        let failed = |_| {
            Problem::Offline(format!(
                "{host} didn't answer. Check your internet connection and try again."
            ))
        };
        let post = |kind: &str| {
            let ask = agent.post(url).header("Content-Type", kind);
            ask.header("Accept", "application/json")
        };
        let answer = match body {
            Body::Form(fields) => {
                post("application/x-www-form-urlencoded").send(encode(fields).as_str())
            }
            Body::Json(json) => post("application/json").send(json.to_string().as_str()),
            Body::Session(token) => agent
                .get(url)
                .header("Accept", "application/json")
                .header("Authorization", format!("Bearer {token}"))
                .call(),
        };
        let mut answer = answer.map_err(failed)?;
        let mut bytes = Vec::new();
        let read = answer.body_mut().as_reader().take(MOST);
        { read }
            .read_to_end(&mut bytes)
            .map_err(|_| failed(ureq::Error::ConnectionFailed))?;
        Ok(Reply {
            status: answer.status().as_u16(),
            json: serde_json::from_slice(&bytes).unwrap_or_default(),
        })
    }
}
