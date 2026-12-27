//! Checked downloads from Mojang's servers, and pages the player asked for.
use crate::{Download, Progress, Result};
use sha1::{Digest, Sha1};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

const HOSTS: [&str; 7] = [
    "launchercontent.mojang.com",
    "piston-data.mojang.com",
    "piston-meta.mojang.com",
    "launcher.mojang.com",
    "launchermeta.mojang.com",
    "libraries.minecraft.net",
    "resources.download.minecraft.net",
];
/// Where the parts for Apple's processors are.
const APPLE_HOSTS: [&str; 2] = ["cdn.azul.com", "github.com"];
/// GitHub sends its files from here.
const GITHUB_FILES: &str = "https://release-assets.githubusercontent.com/";
const AT_ONCE: usize = 12;

pub struct Job {
    pub path: PathBuf,
    url: String,
    sha1: String,
    size: u64,
}
impl Job {
    pub fn new(path: PathBuf, from: &Download) -> Self {
        Self {
            path,
            url: from.url.clone(),
            sha1: from.sha1.to_ascii_lowercase(),
            size: from.size,
        }
    }
    fn intact(&self) -> bool {
        fs::metadata(&self.path).is_ok_and(|m| m.len() == self.size)
            && fs::read(&self.path).is_ok_and(|b| sha1_of(&b) == self.sha1)
    }
}

pub fn sha1_of(bytes: &[u8]) -> String {
    let digest = Sha1::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn allowed(url: &str) -> bool {
    from(url, &HOSTS) || from(url, &APPLE_HOSTS)
}
fn from(url: &str, hosts: &[&str]) -> bool {
    let host = url
        .strip_prefix("https://")
        .and_then(|u| u.split('/').next());
    host.is_some_and(|h| hosts.contains(&h))
}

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
            .user_agent("kestrel-launcher")
            .timeout_connect(Some(Duration::from_secs(15)))
            // Slow connections still have to finish the largest file.
            .timeout_global(Some(Duration::from_secs(3600)))
            .build()
            .into()
    })
}

pub fn get(url: &str, most: u64) -> Result<Vec<u8>> {
    if !allowed(url) {
        return Err("The download list names an unexpected server.".into());
    }
    let who = match url.split('/').nth(2) {
        Some(host) if from(url, &APPLE_HOSTS) => host,
        _ => "Mojang",
    };
    let failed = |e: String| format!("Could not download from {who}. Check your connection. {e}");
    let ask = |url: &str| agent().get(url).call().map_err(|e| failed(e.to_string()));
    let mut answer = ask(url)?;
    let next = answer
        .headers()
        .get("location")
        .and_then(|l| l.to_str().ok());
    if let Some(next) = next
        .filter(|n| n.starts_with(GITHUB_FILES))
        .map(String::from)
    {
        answer = ask(&next)?;
    }
    if answer.status() != 200 {
        return Err(failed(format!("The server answered {}.", answer.status())));
    }
    let mut bytes = Vec::new();
    let body = answer.body_mut().as_reader();
    body.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| failed(e.to_string()))?;
    if bytes.len() as u64 > most {
        return Err("A download was larger than expected.".into());
    }
    Ok(bytes)
}

/// Read a page from an address that the player chose.
pub fn page(url: &str, most: u64) -> Result<Vec<u8>> {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    let agent = AGENT.get_or_init(|| {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .max_redirects(4)
            .user_agent("kestrel-launcher")
            .build()
            .into()
    });
    let host = url.split('/').nth(2).unwrap_or(url);
    let failed = |e: String| format!("{host} didn't answer as expected. {e}.");
    // Large files need longer.
    let time = Duration::from_secs(if most > 100 << 20 { 1800 } else { 30 });
    let call = agent.get(url).config().timeout_global(Some(time)).build();
    let mut answer = call.call().map_err(|e| failed(e.to_string()))?;
    let mut bytes = Vec::new();
    let body = answer.body_mut().as_reader();
    body.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| failed(e.to_string()))?;
    if bytes.len() as u64 > most {
        return Err(format!("What {host} sent is too large."));
    }
    Ok(bytes)
}

/// Put a log on mclo.gs, where everyone with the link can read it. Returns the link.
pub fn share_log(text: &str) -> Result<String> {
    let failed = |e: String| format!("mclo.gs didn't take the report. {e}");
    let mut answer = agent()
        .post("https://api.mclo.gs/1/log")
        .send_form([("content", text)])
        .map_err(|e| failed(e.to_string()))?;
    let mut bytes = Vec::new();
    let body = answer.body_mut().as_reader();
    body.take(64 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| failed(e.to_string()))?;
    link_in(&bytes).map_err(failed)
}
fn link_in(answer: &[u8]) -> Result<String> {
    let answer: serde_json::Value =
        serde_json::from_slice(answer).map_err(|_| "Its answer made no sense.".to_string())?;
    let link = answer["url"].as_str();
    match link.filter(|l| l.starts_with("https://mclo.gs/") && l.len() < 100) {
        Some(link) => Ok(link.into()),
        None => Err(answer["error"].as_str().unwrap_or_default().into()),
    }
}
#[test]
fn a_shared_log_has_a_link() {
    let good = br#"{"success":true,"id":"8FlTowW","url":"https://mclo.gs/8FlTowW"}"#;
    assert_eq!(link_in(good).unwrap(), "https://mclo.gs/8FlTowW");
    let bad = br#"{"success":false,"error":"Required POST argument 'content' is empty."}"#;
    assert!(link_in(bad).unwrap_err().contains("empty"));
    assert!(link_in(br#"{"url":"https://elsewhere.example/"}"#).is_err());
}

/// Write beside the destination first, so a stopped download never looks finished.
pub fn store(path: &Path, bytes: &[u8]) -> Result<()> {
    let failed = |e: std::io::Error| format!("Could not save {}. {e}", path.display());
    let folder = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder).map_err(failed)?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(failed)?;
    file.write_all(bytes).map_err(failed)?;
    file.persist(path).map_err(|e| failed(e.error))?;
    Ok(())
}

/// Get every file. Intact copies below the `others` folders are copied instead.
pub fn fetch(
    jobs: &[Job],
    root: &Path,
    others: &[PathBuf],
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<()> {
    let total = jobs.iter().map(|j| j.size).sum();
    let (next, done) = (AtomicUsize::new(0), AtomicU64::new(0));
    let (stop, problem) = (AtomicBool::new(false), Mutex::new(None));
    let (online, apple) = (AtomicBool::new(false), AtomicBool::new(false));
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        return;
                    };
                    match one(job, root, others) {
                        Ok(came) => {
                            let elsewhere = from(&job.url, &APPLE_HOSTS);
                            let who = if elsewhere { &apple } else { &online };
                            who.fetch_or(came, Ordering::Relaxed);
                        }
                        Err(e) => {
                            stop.store(true, Ordering::Relaxed);
                            problem.lock().unwrap().get_or_insert(e);
                            return;
                        }
                    }
                    let done = done.fetch_add(job.size, Ordering::Relaxed) + job.size;
                    progress(Progress {
                        done,
                        total,
                        online: online.load(Ordering::Relaxed),
                        apple: apple.load(Ordering::Relaxed),
                    });
                }
            });
        }
    });
    problem.into_inner().unwrap().map_or(Ok(()), Err)
}

/// Returns whether it had to be downloaded.
fn one(job: &Job, root: &Path, others: &[PathBuf]) -> Result<bool> {
    if job.intact() {
        return Ok(false);
    }
    if let Ok(place) = job.path.strip_prefix(root) {
        for other in others {
            let path = other.join(place);
            if fs::metadata(&path).is_ok_and(|m| m.len() == job.size)
                && let Ok(bytes) = fs::read(&path)
                && sha1_of(&bytes) == job.sha1
            {
                return store(&job.path, &bytes).map(|()| false);
            }
        }
    }
    let mut last = String::new();
    for _ in 0..3 {
        match get(&job.url, job.size) {
            Ok(bytes) if sha1_of(&bytes) == job.sha1 => {
                return store(&job.path, &bytes).map(|()| true);
            }
            Ok(_) => last = format!("{} arrived damaged.", job.path.display()),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_mojang_servers_are_used() {
        assert!(allowed("https://piston-data.mojang.com/v1/x"));
        for bad in [
            "http://piston-data.mojang.com/v1/x",
            "https://example.com/piston-data.mojang.com",
            "https://piston-data.mojang.com.example.com/x",
            "https://user@example.com/x",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
    }

    #[test]
    fn checksums_match_the_standard() {
        assert_eq!(sha1_of(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }
}
