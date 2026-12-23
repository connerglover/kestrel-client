//! Waits for the browser to come back from Microsoft's page.
use crate::{CLIENT, Problem, Result, web::encode};
use sha2::{Digest, Sha256};
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, Ipv6Addr, TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const PAGE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize?";
pub const SCOPE: &str = "XboxLive.signin offline_access";

/// One try at signing in, with secrets that are never used again.
pub struct Attempt {
    verifier: String,
    state: String,
    listeners: Vec<TcpListener>,
    port: u16,
}

fn failed(e: impl std::fmt::Display) -> Problem {
    Problem::Other(format!("Could not start signing in. {e}"))
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let n = part
            .iter()
            .enumerate()
            .fold(0, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..=part.len() {
            out.push(LETTERS[(n >> (18 - 6 * i)) as usize & 63].into());
        }
    }
    out
}
fn random() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(failed)?;
    Ok(base64(&bytes))
}

impl Attempt {
    pub fn new() -> Result<Self> {
        // Only this computer can reach these. Browsers may try either address.
        let first = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(failed)?;
        let port = first.local_addr().map_err(failed)?.port();
        let mut listeners = vec![first];
        listeners.extend(TcpListener::bind((Ipv6Addr::LOCALHOST, port)).ok());
        for l in &listeners {
            l.set_nonblocking(true).map_err(failed)?;
        }
        Ok(Self {
            verifier: random()?,
            state: random()?,
            listeners,
            port,
        })
    }
    pub fn verifier(&self) -> &str {
        &self.verifier
    }
    /// Where Microsoft sends the browser. It has to match the registration.
    pub fn address(&self) -> String {
        format!("http://localhost:{}", self.port)
    }
    fn page(&self) -> String {
        let challenge = base64(&Sha256::digest(self.verifier.as_bytes()));
        let fields = [
            ("client_id", CLIENT),
            ("response_type", "code"),
            ("response_mode", "query"),
            ("redirect_uri", &self.address()),
            ("scope", SCOPE),
            ("state", &self.state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ];
        format!("{PAGE}{}", encode(&fields))
    }

    /// Show Microsoft's page and wait for its code.
    pub fn ask(
        &self,
        open: impl FnOnce(&str) -> io::Result<()>,
        stop: &AtomicBool,
        patience: Duration,
    ) -> Result<String> {
        open(&self.page())
            .map_err(|e| Problem::Other(format!("Could not open your browser. {e}")))?;
        let until = Instant::now() + patience;
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(Problem::Cancelled);
            }
            if Instant::now() > until {
                return Err(Problem::Other(
                    "Signing in took too long. Try again when you're ready.".into(),
                ));
            }
            let mut waiting = true;
            for listener in &self.listeners {
                if let Ok((stream, _)) = listener.accept() {
                    waiting = false;
                    // Browsers also open connections that they never use.
                    if let Ok(Some(answer)) = self.answer(stream) {
                        return answer;
                    }
                }
            }
            if waiting {
                thread::sleep(Duration::from_millis(30));
            }
        }
    }

    /// Read one request. Only Microsoft's answer to this attempt counts.
    fn answer(&self, mut stream: TcpStream) -> io::Result<Option<Result<String>>> {
        stream.set_nonblocking(false)?;
        let until = Instant::now() + Duration::from_secs(1);
        let (mut request, mut part) = (Vec::new(), [0; 4096]);
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() || request.len() > 32 << 10 {
                return Err(ErrorKind::TimedOut.into());
            }
            stream.set_read_timeout(Some(left))?;
            match stream.read(&mut part)? {
                0 => return Err(ErrorKind::UnexpectedEof.into()),
                n => request.extend(&part[..n]),
            }
        }
        let answer = self.understand(&String::from_utf8_lossy(&request));
        let (status, text) = match &answer {
            Some(Ok(_)) => ("200 OK", "Go back to Kestrel. You can close this page."),
            Some(Err(_)) => (
                "200 OK",
                "You're not signed in. Go back to Kestrel to try again.",
            ),
            None => ("404 Not Found", "There is nothing here."),
        };
        let page = format!(
            "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Kestrel</title>\
             <style>:root{{color-scheme:light dark}}body{{display:grid;place-items:center;\
             height:90vh;font:600 20px system-ui}}</style><p>{text}</p></html>"
        );
        stream.set_write_timeout(Some(Duration::from_secs(1)))?;
        // The code is good even if the browser doesn't wait for this page.
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
             Content-Length: {}\r\nCache-Control: no-store\r\n\
             Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}",
            page.len()
        );
        Ok(answer)
    }

    fn understand(&self, request: &str) -> Option<Result<String>> {
        let target = request.strip_prefix("GET /?")?.split(' ').next()?;
        let field = |name: &str| {
            let mut all = target.split('&').filter_map(|p| p.split_once('='));
            all.find(|p| p.0 == name).and_then(|p| decode(p.1))
        };
        if field("state")? != self.state {
            return None;
        }
        Some(match (field("code"), field("error").as_deref()) {
            (Some(code), None) if !code.is_empty() => Ok(code),
            (_, Some("access_denied")) => Err(Problem::Cancelled),
            _ => Err(Problem::Other(
                "Microsoft couldn't sign you in. Try again in a moment.".into(),
            )),
        })
    }
}

fn decode(text: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut rest = text.bytes();
    while let Some(b) = rest.next() {
        out.push(match b {
            b'%' => {
                let pair = [rest.next()?, rest.next()?];
                u8::from_str_radix(std::str::from_utf8(&pair).ok()?, 16).ok()?
            }
            b'+' => b' ',
            b => b,
        });
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit(port: u16, path: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut page = String::new();
        s.read_to_string(&mut page).unwrap();
        page
    }
    /// Sign in with a browser that visits these paths after opening the page.
    fn browse(paths: impl Fn(&str) -> Vec<String> + Send + 'static) -> (Result<String>, String) {
        let attempt = Attempt::new().unwrap();
        let (port, state) = (attempt.port, attempt.state.clone());
        let (send, pages) = std::sync::mpsc::channel();
        let open = move |_: &str| {
            thread::spawn(move || {
                // Never says anything, like a browser's spare connection.
                let _spare = TcpStream::connect(("127.0.0.1", port));
                for path in paths(&state) {
                    send.send(visit(port, &path)).unwrap();
                }
            });
            Ok(())
        };
        let code = attempt.ask(open, &AtomicBool::new(false), Duration::from_secs(20));
        (code, pages.iter().collect())
    }

    #[test]
    fn the_page_matches_the_published_example() {
        // RFC 7636, appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let attempt = Attempt {
            verifier: verifier.into(),
            state: "s&1".into(),
            listeners: Vec::new(),
            port: 45123,
        };
        let page = attempt.page();
        assert!(page.contains("code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&"));
        assert!(page.contains("redirect_uri=http%3A%2F%2Flocalhost%3A45123&"));
        assert!(page.contains("scope=XboxLive.signin%20offline_access&state=s%261&"));
        assert!(!page.contains(verifier));
        let [a, b] = [(); 2].map(|()| random().unwrap());
        assert!(a.len() == 43 && a != b);
    }

    #[test]
    fn only_the_answer_to_this_attempt_counts() {
        let (code, pages) = browse(|state| {
            vec![
                "/favicon.ico".into(),
                "/?code=stolen&state=wrong".into(),
                format!("/?code=M.C5%2B1&state={state}"),
            ]
        });
        assert_eq!(code.unwrap(), "M.C5+1");
        assert_eq!(pages.matches("404 Not Found").count(), 2);
        assert!(pages.contains("Go back to Kestrel. You can close"));
        assert!(!pages.contains("M.C5"));
    }

    #[test]
    fn saying_no_and_cancelling_both_stop() {
        let (code, pages) = browse(|s| vec![format!("/?error=access_denied&state={s}")]);
        assert_eq!(code, Err(Problem::Cancelled));
        assert!(pages.contains("not signed in"));
        let attempt = Attempt::new().unwrap();
        let ask = |stop, time| attempt.ask(|_| Ok(()), &AtomicBool::new(stop), time);
        assert_eq!(ask(true, Duration::from_secs(9)), Err(Problem::Cancelled));
        assert!(matches!(ask(false, Duration::ZERO), Err(Problem::Other(_))));
    }
}
