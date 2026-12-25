//! Reads menus and chat aloud, for players who can't see them well. It uses the voice
//! that the system has, and nothing leaves the computer.
use std::{sync::mpsc, thread};

enum Say {
    /// Over whatever is being said.
    Now(String, i32),
    /// After it.
    Next(String, i32),
}
#[derive(Default)]
pub struct Voice {
    tell: Option<mpsc::Sender<Say>>,
    /// What the menu had under the pointer or keyboard.
    last: String,
}
impl Voice {
    fn send(&mut self, say: Say) {
        let tell = self.tell.get_or_insert_with(|| {
            let (tell, told) = mpsc::channel();
            // Without a thread nothing is said, and nothing else breaks.
            let _ = thread::Builder::new()
                .name("kestrel-voice".into())
                .spawn(move || speak(&told));
            tell
        });
        let _ = tell.send(say);
    }
    /// What the player points at now. Said once. `speed` goes from -10 to 10.
    pub fn at(&mut self, words: String, speed: i32) {
        if words != self.last {
            self.last.clone_from(&words);
            if !words.is_empty() {
                self.send(Say::Now(plain(&words), speed));
            }
        }
    }
    pub fn next(&mut self, words: &str, speed: i32) {
        self.send(Say::Next(plain(words), speed));
    }
}

/// Without Minecraft's color codes, and never endless.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut letters = text.chars().take(400);
    while let Some(c) = letters.next() {
        match c {
            '\u{a7}' => drop(letters.next()),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(windows)]
fn speak(told: &mpsc::Receiver<Say>) {
    use windows::{
        Win32::{
            Media::Speech::{ISpVoice, SPF_ASYNC, SPF_IS_NOT_XML, SPF_PURGEBEFORESPEAK, SpVoice},
            System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
        },
        core::HSTRING,
    };
    // SAFETY: this thread is Kestrel's own and ends after its last use of COM. Windows
    // copies each text before the call returns.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(voice) = CoCreateInstance::<_, ISpVoice>(&SpVoice, None, CLSCTX_ALL) else {
            return;
        };
        for say in told {
            let usual = SPF_ASYNC.0 | SPF_IS_NOT_XML.0;
            let (words, speed, how) = match say {
                Say::Now(words, speed) => (words, speed, usual | SPF_PURGEBEFORESPEAK.0),
                Say::Next(words, speed) => (words, speed, usual),
            };
            let _ = voice.SetRate(speed);
            let _ = voice.Speak(&HSTRING::from(words), how as u32, None);
        }
    }
}
/// The desktop's own speech service on Linux, and the `say` program of a Mac.
#[cfg(not(windows))]
fn speak(told: &mpsc::Receiver<Say>) {
    use std::process::{Child, Command, Stdio};
    let run = |program: &str, args: &[&str]| {
        let mut command = Command::new(program);
        command.args(args).stdin(Stdio::null());
        command.stdout(Stdio::null()).stderr(Stdio::null()).spawn()
    };
    let mac = cfg!(target_os = "macos");
    let mut before: Option<Child> = None;
    for say in told {
        let (words, speed, over) = match say {
            Say::Now(words, speed) => (words, speed, true),
            Say::Next(words, speed) => (words, speed, false),
        };
        if let Some(mut child) = before.take() {
            if over && mac {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
        if over
            && !mac
            && let Ok(mut child) = run("spd-say", &["--cancel"])
        {
            let _ = child.wait();
        }
        let speed = if mac { 180 + speed * 12 } else { speed * 10 }.to_string();
        // Chat comes from others, so it must never be taken for an option.
        before = if mac {
            run("say", &["-r", &speed, "--", &words])
        } else {
            run("spd-say", &["--rate", &speed, "--", &words])
        }
        .ok();
    }
}

#[test]
fn colors_and_long_messages_are_not_read() {
    assert_eq!(plain("\u{a7}aHello \u{a7}lworld\n"), "Hello world ");
    assert_eq!(plain(&"a".repeat(900)).len(), 400);
    assert_eq!(plain("odd \u{a7}"), "odd ");
}
