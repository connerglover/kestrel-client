//! From Microsoft's code to a Minecraft session.
use crate::{
    Account, CLIENT, Problem, Result,
    browser::{Attempt, SCOPE},
    now,
    web::{Body, MICROSOFT, MINECRAFT, PROFILE, Reply, Web, XBOX, XSTS},
};
use serde_json::{Value, json};

/// What Microsoft gives for a code.
pub struct Grant {
    access: String,
    refresh: String,
}

fn other<T>(text: impl Into<String>) -> Result<T> {
    Err(Problem::Other(text.into()))
}

/// A secret from a server. It later becomes part of a command or a header.
fn secret(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    let plain = text.bytes().all(|b| b.is_ascii_graphic() && b != b'"');
    (plain && !text.is_empty() && !text.starts_with('-') && text.len() < 32 << 10)
        .then(|| text.into())
}

/// Problems that any of the servers can have.
fn trouble(reply: &Reply, who: &str) -> Problem {
    match reply.status {
        429 => Problem::Other(
            "You signed in too many times in a row. Wait a few minutes and try again.".into(),
        ),
        500.. => Problem::Offline(format!("{who} is having problems. Try again later.")),
        status => Problem::Other(format!(
            "{who} didn't accept the sign-in. It answered with code {status}."
        )),
    }
}

fn grant(reply: Reply) -> Result<Grant> {
    let access = secret(&reply.json["access_token"]);
    match (reply.status, access, secret(&reply.json["refresh_token"])) {
        (200, Some(access), Some(refresh)) => Ok(Grant { access, refresh }),
        _ => Err(trouble(&reply, "Microsoft")),
    }
}

pub fn redeem(web: &dyn Web, attempt: &Attempt, code: &str) -> Result<Grant> {
    let back = attempt.address();
    grant(web.send(
        MICROSOFT,
        Body::Form(&[
            ("client_id", CLIENT),
            ("grant_type", "authorization_code"),
            ("scope", SCOPE),
            ("redirect_uri", &back),
            ("code", code),
            ("code_verifier", attempt.verifier()),
        ]),
    )?)
}

pub fn refresh(web: &dyn Web, token: &str) -> Result<Grant> {
    let reply = web.send(
        MICROSOFT,
        Body::Form(&[
            ("client_id", CLIENT),
            ("grant_type", "refresh_token"),
            ("scope", SCOPE),
            ("refresh_token", token),
        ]),
    )?;
    if reply.json["error"] == "invalid_grant" {
        return Err(Problem::Ended(
            "Your Microsoft sign-in has ended. Sign in again to play.".into(),
        ));
    }
    grant(reply)
}

/// Xbox's reasons for refusing an account.
fn refused(code: u64) -> Option<&'static str> {
    Some(match code {
        2148916227 => "Xbox has suspended this account.",
        2148916229 | 2148916238 => {
            "This is a child account. A parent has to add it to a Microsoft family and allow online play at account.microsoft.com/family."
        }
        2148916233 => {
            "This Microsoft account has no Xbox profile yet. Sign in once at minecraft.net to make one, then try again."
        }
        2148916234 => "Accept Xbox's terms by signing in once at xbox.com, then try again.",
        2148916235 => "Xbox isn't available in this account's country.",
        2148916236 | 2148916237 => {
            "This account needs an age check. Sign in at xbox.com to do it, then try again."
        }
        _ => return None,
    })
}

/// Go through Xbox to Minecraft and see who this is.
pub fn enter(web: &dyn Web, grant: Grant) -> Result<Account> {
    let reply = web.send(
        XBOX,
        Body::Json(json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={}", grant.access),
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT",
        })),
    )?;
    let Some(token) = secret(&reply.json["Token"]).filter(|_| reply.status == 200) else {
        return Err(trouble(&reply, "Xbox"));
    };

    let reply = web.send(
        XSTS,
        Body::Json(json!({
            "Properties": {"SandboxId": "RETAIL", "UserTokens": [token]},
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT",
        })),
    )?;
    if let Some(why) = reply.json["XErr"].as_u64().and_then(refused) {
        return other(why);
    }
    let token = secret(&reply.json["Token"]);
    let user = secret(&reply.json["DisplayClaims"]["xui"][0]["uhs"]);
    let (200, Some(token), Some(user)) = (reply.status, token, user) else {
        return Err(trouble(&reply, "Xbox"));
    };

    let identity = format!("XBL3.0 x={user};{token}");
    let reply = web.send(MINECRAFT, Body::Json(json!({"identityToken": identity})))?;
    if reply.status == 403 {
        return other(
            "Microsoft signed you in, but Mojang hasn't approved Kestrel yet. It works once they do.",
        );
    }
    let started = now();
    let Some(session) = secret(&reply.json["access_token"]).filter(|_| reply.status == 200) else {
        return Err(trouble(&reply, "Minecraft"));
    };
    let lasts = reply.json["expires_in"].as_u64().unwrap_or(0);

    let reply = web.send(PROFILE, Body::Session(&session))?;
    if reply.status == 404 {
        return other(
            "This account doesn't have Minecraft: Java Edition, or has no player name yet. Check at minecraft.net.",
        );
    }
    let text = |key: &str| reply.json[key].as_str().unwrap_or_default().to_string();
    let (name, id) = (text("name"), text("id"));
    let named = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    if reply.status != 200
        || !(1..=16).contains(&name.len())
        || !name.bytes().all(named)
        || id.len() != 32
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(trouble(&reply, "Minecraft"));
    }
    Ok(Account {
        name,
        id,
        session,
        until: started.saturating_add(lasts),
        refresh: grant.refresh,
        skin: skin(&reply.json).unwrap_or_default(),
    })
}

/// The address of the skin in use, if it is where Mojang keeps them.
fn skin(profile: &Value) -> Option<String> {
    let all = profile["skins"].as_array()?;
    let used = all.iter().find(|s| s["state"] == "ACTIVE")?;
    let (_, name) = used["url"]
        .as_str()?
        .split_once("://textures.minecraft.net/texture/")?;
    let plain = (1..=128).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_hexdigit());
    plain.then(|| format!("{}{name}", crate::web::SKINS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Plays all four servers. One of them can answer differently.
    struct Fake {
        seen: RefCell<Vec<String>>,
        odd: Option<(&'static str, u16, Value)>,
    }
    impl Fake {
        fn new(odd: Option<(&'static str, u16, Value)>) -> Self {
            Self {
                seen: Default::default(),
                odd,
            }
        }
    }
    impl Web for Fake {
        fn send(&self, url: &'static str, body: Body) -> Result<Reply> {
            self.seen.borrow_mut().push(match body {
                Body::Form(f) => crate::web::encode(f),
                Body::Json(j) => j.to_string(),
                Body::Session(t) => t.into(),
            });
            if let Some((_, status, json)) = self.odd.as_ref().filter(|o| o.0 == url) {
                return Ok(Reply {
                    status: *status,
                    json: json.clone(),
                });
            }
            let json = match url {
                MICROSOFT => json!({"access_token": "ms-1", "refresh_token": "again-2"}),
                XBOX => json!({"Token": "xbl-1"}),
                XSTS => json!({"Token": "xsts-1", "DisplayClaims": {"xui": [{"uhs": "77"}]}}),
                MINECRAFT => json!({"access_token": "mc-1", "expires_in": 86400}),
                _ => json!({"name": "Robin_1", "id": "0123456789abcdef0123456789abcdef"}),
            };
            Ok(Reply { status: 200, json })
        }
    }
    fn renew(odd: Option<(&'static str, u16, Value)>) -> Result<Account> {
        let web = Fake::new(odd);
        enter(&web, refresh(&web, "again-1")?)
    }

    #[test]
    fn each_step_hands_its_answer_to_the_next() {
        let web = Fake::new(None);
        let a = enter(&web, refresh(&web, "again-1").unwrap()).unwrap();
        let seen = web.seen.borrow();
        assert!(seen[0].contains("grant_type=refresh_token"));
        assert!(seen[0].ends_with("refresh_token=again-1"));
        assert!(seen[1].contains("\"d=ms-1\""));
        assert!(seen[2].contains("[\"xbl-1\"]"));
        assert!(seen[3].contains("XBL3.0 x=77;xsts-1"));
        assert_eq!(seen[4], "mc-1");
        assert_eq!((a.name(), a.session()), ("Robin_1", "mc-1"));
        assert_eq!(a.refresh, "again-2");
        assert!(!a.stale());
        assert_eq!(format!("{a:?}"), "Account(Robin_1)");
    }

    #[test]
    fn every_refusal_says_what_to_do() {
        let says = |odd, text: &str| {
            let problem = renew(Some(odd)).unwrap_err();
            assert!(problem.to_string().contains(text), "{problem}");
            problem
        };
        let ended = says(
            (MICROSOFT, 400, json!({"error": "invalid_grant"})),
            "Sign in again",
        );
        assert!(matches!(ended, Problem::Ended(_)));
        says(
            (XSTS, 401, json!({"XErr": 2148916233_u64})),
            "minecraft.net",
        );
        says(
            (XSTS, 401, json!({"XErr": 2148916238_u64})),
            "child account",
        );
        says((XSTS, 401, json!({"XErr": 1})), "code 401");
        says((MINECRAFT, 403, json!({})), "hasn't approved Kestrel");
        says((MINECRAFT, 429, json!({})), "Wait a few minutes");
        says((PROFILE, 404, json!({})), "Java Edition");
        let down = says((XBOX, 503, json!({})), "having problems");
        assert!(matches!(down, Problem::Offline(_)));
    }

    /// Asks Microsoft's real server, so it only runs when named.
    #[test]
    #[ignore = "needs the internet"]
    fn microsoft_understands_the_request() {
        let made_up = refresh(&crate::Online, "not-a-real-token").err().unwrap();
        assert!(matches!(made_up, Problem::Ended(_)), "{made_up:?}");
    }

    #[test]
    fn skins_only_come_from_mojang() {
        let of = |url: &str| {
            let old = json!({"state": "INACTIVE", "url": "x"});
            skin(&json!({"skins": [old, {"state": "ACTIVE", "url": url}]}))
        };
        let mine = of("http://textures.minecraft.net/texture/1a2b");
        assert_eq!(
            mine.as_deref(),
            Some("https://textures.minecraft.net/texture/1a2b")
        );
        for bad in [
            "https://example.com/texture/1a2b",
            "http://textures.minecraft.net/texture/../1a",
            "",
        ] {
            assert_eq!(of(bad), None, "{bad}");
        }
        assert_eq!(skin(&json!({})), None);
    }

    #[test]
    fn answers_that_could_become_options_are_refused() {
        let id = "0123456789abcdef0123456789abcdef";
        for (url, json) in [
            (MINECRAFT, json!({"access_token": "--demo"})),
            (MINECRAFT, json!({"access_token": "a b"})),
            (PROFILE, json!({"name": "--demo", "id": id})),
            (PROFILE, json!({"name": "", "id": id})),
            (PROFILE, json!({"name": "Robin", "id": "short"})),
        ] {
            assert!(renew(Some((url, 200, json))).is_err());
        }
    }
}
