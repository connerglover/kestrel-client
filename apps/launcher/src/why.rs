//! Why a game crashed, from what it and Java wrote, and a report to show others.
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Every file counts up to this many bytes from its end.
const MOST: u64 = 512 * 1024;

/// What a crash left behind.
pub struct Left {
    /// The file's name and its text.
    texts: Vec<(String, String)>,
}

/// Something known, and what to do about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reason {
    pub name: &'static str,
    pub advice: &'static str,
}
const REASONS: [(&[&str], Reason); 8] = [
    (
        &[
            "Unrecognized VM option",
            "Unrecognized option",
            "Invalid maximum heap size",
            "Invalid initial heap size",
            "Improperly specified VM option",
            "Conflicting collector combinations",
            "Error: Could not find or load main class",
        ],
        Reason {
            name: "Java didn't accept its options.",
            advice: "Look at the Java options in the settings, under Game.",
        },
    ),
    (
        &[
            "There is insufficient memory for the Java Runtime Environment",
            "Could not reserve enough space",
            "Cannot create GC thread",
            "The paging file is too small",
        ],
        Reason {
            name: "The computer had too little free memory.",
            advice: "Close other programs, or choose less memory in the settings, under Game.",
        },
    ),
    (
        &["java.lang.OutOfMemoryError"],
        Reason {
            name: "Minecraft ran out of memory.",
            advice: "Give it more in the settings, under Game. A smaller resource pack or render distance helps too.",
        },
    ),
    (
        &[
            "No space left on device",
            "There is not enough space on the disk",
        ],
        Reason {
            name: "The disk is full.",
            advice: "Make some room, then play again.",
        },
    ),
    (
        &[
            "Pixel format not accelerated",
            "No OpenGL context found",
            "Could not create context",
        ],
        Reason {
            name: "The graphics driver is missing or too old.",
            advice: "Install the newest one from the maker of your graphics card.",
        },
    ),
    (
        &[
            "[nvoglv",
            "[atio",
            "[atig",
            "[amdvlk",
            "[amdxx",
            "[ig4",
            "[ig7",
            "[ig8",
            "[ig9",
            "[igd",
            "[igxe",
            "[igvk",
            "[nvwgf",
            "[libnvidia",
            "[libGLX_nvidia",
            "radeonsi",
            "[iris_dri",
            "[libgallium",
        ],
        Reason {
            name: "The graphics driver crashed.",
            advice: "Install the newest one from the maker of your graphics card. If it is new already, choose a lighter shader.",
        },
    ),
    (
        &[
            "ZipException",
            "Invalid or corrupt jarfile",
            "NoClassDefFoundError: net/minecraft",
        ],
        Reason {
            name: "A file of the game or a pack is damaged.",
            advice: "Play again and Kestrel repairs the game. If that doesn't help, take out the resource pack you added last.",
        },
    ),
    (
        &["at kestrel."],
        Reason {
            name: "The mistake is probably Kestrel's.",
            advice: "A report helps to find it.",
        },
    ),
];

fn tail(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let long = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(long.saturating_sub(MOST))).ok()?;
    let mut bytes = Vec::new();
    file.take(MOST).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
/// The newest file of a kind since the game started.
fn newest(folder: &Path, start: &str, since: SystemTime) -> Option<PathBuf> {
    let list = fs::read_dir(folder).ok()?.flatten();
    let ours = list.filter(|f| f.file_name().to_string_lossy().starts_with(start));
    let dated = ours.filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())));
    dated.filter(|f| f.0 >= since).max().map(|f| f.1)
}

impl Left {
    /// `since` is when the game started, in seconds since 1970.
    pub fn find(log: &Path, play: &Path, since: u64) -> Self {
        let since = UNIX_EPOCH + Duration::from_secs(since);
        let files = [
            // What Java writes when it crashes itself says the most.
            newest(play, "hs_err_pid", since),
            newest(&play.join("crash-reports"), "crash-", since),
            Some(log.to_path_buf()),
        ];
        let read = |p: PathBuf| Some((p.file_name()?.to_string_lossy().into(), tail(&p)?));
        Self {
            texts: files.into_iter().flatten().filter_map(read).collect(),
        }
    }
    pub fn reason(&self) -> Option<Reason> {
        let has = |words: &&[&str]| {
            let mut texts = self.texts.iter();
            texts.any(|t| words.iter().any(|w| t.1.contains(w)))
        };
        REASONS.iter().find(|r| has(&r.0)).map(|r| r.1)
    }
    /// Everything as one text, without what others shouldn't see. `secrets` are
    /// words to leave out.
    pub fn report(&self, about: &str, secrets: &[&str]) -> String {
        let mut out = about.to_string();
        for (name, text) in &self.texts {
            out += &format!("\n\n===== {name} =====\n");
            out += &clean(text, secrets);
        }
        out
    }
}

pub fn clean(text: &str, secrets: &[&str]) -> String {
    let mut text = text.to_string();
    for secret in secrets.iter().filter(|s| s.len() > 3) {
        text = text.replace(secret, "[removed]");
    }
    for home in ["USERPROFILE", "HOME"] {
        if let Some(home) = std::env::var(home).ok().filter(|h| h.len() > 3) {
            text = text.replace(&home, "~");
            text = text.replace(&home.replace('\\', "/"), "~");
        }
    }
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let mut next = false;
        for word in line.split_inclusive(|c: char| c.is_whitespace() || ",;=\"'[]()".contains(c)) {
            let bare =
                word.trim_end_matches(|c: char| c.is_whitespace() || ",;=\"'[]()".contains(c));
            // Signed-in players get a token of this form, and it is an option of the game.
            if !bare.is_empty() && (next || bare.starts_with("eyJ") || address(bare)) {
                out += "[removed]";
                out += &word[bare.len()..];
                next = false;
            } else {
                out += word;
                next |= bare.to_ascii_lowercase().ends_with("accesstoken");
            }
        }
        out.push('\n');
    }
    out
}
/// Whether a word is the address of a computer, other than this one.
fn address(word: &str) -> bool {
    let word = word.trim_start_matches('/');
    let ip = word.parse::<std::net::IpAddr>().ok();
    let ip = ip.or_else(|| word.parse::<std::net::SocketAddr>().ok().map(|a| a.ip()));
    ip.is_some_and(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

#[test]
fn a_crash_is_explained_and_its_report_keeps_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("build-1.log");
    fs::write(
        &log,
        "Setting user: Guest\nSession ID is token:abcdef:1234\n",
    )
    .unwrap();
    let find = || Left::find(&log, dir.path(), 1000);
    assert_eq!(find().reason(), None);
    let reports = dir.path().join("crash-reports");
    fs::create_dir(&reports).unwrap();
    let report = "java.lang.OutOfMemoryError: Java heap space\n\tat kestrel.Far.go\n";
    fs::write(reports.join("crash-1.txt"), report).unwrap();
    assert_eq!(
        find().reason().unwrap().name,
        "Minecraft ran out of memory."
    );
    // An older report is about another game.
    let late = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 60;
    assert_eq!(Left::find(&log, dir.path(), late).reason(), None);
    let java = "# C  [nvoglv64.DLL+0x1]\njava_command: Main --accessToken a.b.c --server 203.0.113.7\nConnecting to /203.0.113.7:25565, 127.0.0.1\n";
    fs::write(dir.path().join("hs_err_pid7.log"), java).unwrap();
    let report = find().report("Kestrel", &["abcdef"]);
    for gone in ["abcdef", "a.b.c", "203.0.113.7"] {
        assert!(!report.contains(gone), "{report}");
    }
    assert!(report.contains("--server [removed]") && report.contains("127.0.0.1"));
    assert!(report.contains("nvoglv64.DLL+0x1") && report.contains("hs_err_pid7.log"));
}
