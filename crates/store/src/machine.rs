//! Which settings suit a computer. The launcher and the game ask the same, and
//! nothing about the computer leaves it.
use crate::looks;

/// What a computer has.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub gpu: String,
    /// It has a graphics card of its own.
    pub strong: bool,
    /// That card's memory in gigabytes, or 0 where nobody knows.
    pub memory: f32,
    pub size: [u32; 2],
    pub hz: u32,
    /// How many threads the processor runs at once.
    pub threads: usize,
}
/// What a profile uses now.
#[derive(Clone, Debug, PartialEq)]
pub struct Mine {
    /// The look's id and its name.
    pub look: (String, String),
    pub chunks: u32,
    /// The frame rate limit, where 260 is none.
    pub frames: u32,
    /// Whether each picture waits for the display.
    pub wait: bool,
    pub adaptive: bool,
    /// Whether the graphics card draws the look fast enough for the display, if
    /// that was measured.
    pub fast: Option<bool>,
    /// The part of the time for one picture that the processor needs, where 1 is
    /// all of it, if that was measured.
    pub busy: Option<f32>,
}
/// One line of the advice.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub name: &'static str,
    pub note: String,
    pub value: String,
    /// It isn't like that already.
    pub new: bool,
}

/// The frame rate limit in words.
pub fn limit(frames: u32) -> String {
    match frames {
        260.. => "No limit".into(),
        n => format!("{n} FPS"),
    }
}

impl Machine {
    pub fn name(&self) -> String {
        let [w, h] = self.size;
        let at = match self.hz {
            0 => String::new(),
            hz => format!(" at {hz} Hz"),
        };
        format!("{}, {w} x {h}{at}", self.gpu)
    }
    pub fn note(&self) -> String {
        let card = match (self.strong, self.memory) {
            (false, _) => "Graphics built into the processor".into(),
            (true, 1.0..) => format!("{:.0} GB of graphics memory", self.memory),
            _ => "Its own graphics card".into(),
        };
        format!("{card}, {} processor threads", self.threads)
    }
    pub fn chunks(&self) -> u32 {
        match (self.strong, self.threads) {
            (true, 8..) => 16,
            (true, _) => 12,
            _ => 8,
        }
    }
    /// The same, but never more than now for a processor without time for them.
    pub fn chunks_for(&self, mine: &Mine) -> u32 {
        match mine.busy {
            Some(0.6..) => self.chunks().min(mine.chunks),
            _ => self.chunks(),
        }
    }
    /// The frame rate limit, where 260 is none, and whether to wait for the display.
    pub fn frames(&self) -> (u32, bool) {
        if self.strong {
            (((self.hz / 10 + 1) * 10).clamp(60, 260), false)
        } else {
            ((self.hz.div_ceil(10) * 10).clamp(30, 260), true)
        }
    }
    pub fn frames_note(&self) -> &'static str {
        if self.frames().1 {
            "The same as your display, which saves power"
        } else {
            "Just above your display, for the least delay"
        }
    }
    /// What adaptive quality should aim for.
    pub fn aim(&self) -> u32 {
        (self.hz / 10 * 10).clamp(60, 360)
    }
    /// The step of a heavy shader that this computer can be expected to draw, where
    /// 0 is none of them.
    fn most(&self) -> u32 {
        match (self.strong, self.hz) {
            (false, _) => 0,
            (true, 200..) => 1,
            _ => 2,
        }
    }
    /// What to start with here.
    pub fn first(&self) -> String {
        match self.most() {
            0 => "fancy".into(),
            step => format!("enhanced{step}"),
        }
    }
    /// The id of the look to change to, if another one is better. Which shader it
    /// is stays the player's choice for as long as it has a lighter step.
    pub fn look(&self, mine: &Mine) -> Option<String> {
        let most = self.most();
        let to = match (looks::pack_of(&mine.look.0), mine.fast) {
            (_, Some(true)) | (None, None) => return None,
            _ if looks::plain(&mine.look.0) => return None,
            (Some((pack, step)), fast) => {
                let step = step.unwrap_or(1);
                let to = if fast.is_some() { step - 1 } else { step }.min(most);
                match (to, pack) {
                    _ if to == step => return None,
                    (0, "photoreal" | "fantasy") if most > 0 => "enhanced1".into(),
                    (0, _) => "fast".into(),
                    _ => format!("{pack}{to}"),
                }
            }
            (None, Some(false)) if most > 0 => format!("enhanced{most}"),
            (None, Some(false)) => "fast".into(),
        };
        Some(to)
    }
    /// What would change, and what stays.
    pub fn lines(&self, mine: &Mine) -> Vec<Line> {
        let line = |name, note: &str, value: String, now: String| Line {
            name,
            note: if value == now {
                "Stays as it is".into()
            } else {
                let now = match &*now {
                    "On" | "Off" | "No limit" => format!("Now {}", now.to_lowercase()),
                    _ => format!("Now {now}"),
                };
                [note, &now]
                    .into_iter()
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(". ")
            },
            new: value != now,
            value,
        };
        // More chunks would only make a slow game slower.
        let chunks = self.chunks_for(mine);
        let look = self.look(mine).map(|id| looks::name(&id));
        let why = match mine.fast {
            Some(false) => format!("Yours was too slow for {} Hz", self.hz),
            _ => format!("Draws faster, for {} Hz", self.hz),
        };
        let (frames, wait) = self.frames();
        let on = |on| if on { "On" } else { "Off" }.to_string();
        let mut all = vec![
            line(
                "Look",
                &why,
                look.unwrap_or_else(|| mine.look.1.clone()),
                mine.look.1.clone(),
            ),
            line(
                "Render distance",
                "",
                format!("{chunks} chunks"),
                format!("{} chunks", mine.chunks),
            ),
            line(
                "Frame rate limit",
                self.frames_note(),
                limit(frames),
                limit(mine.frames),
            ),
            line(
                "Match the display's refresh rate",
                "",
                on(wait),
                on(mine.wait),
            ),
        ];
        // Minecraft's own drawing has nothing that Kestrel could lower.
        if !looks::plain(&mine.look.0) {
            let note = "Lowers effects for a moment instead of dropping frames";
            all.push(line("Adaptive quality", note, on(true), on(mine.adaptive)));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(strong: bool, hz: u32, threads: usize) -> Machine {
        Machine {
            gpu: "Card".into(),
            strong,
            memory: 0.,
            size: [2560, 1440],
            hz,
            threads,
        }
    }
    #[test]
    fn advice_fits_the_computer() {
        assert_eq!(machine(true, 240, 12).frames(), (250, false));
        assert_eq!(machine(true, 144, 12).chunks(), 16);
        assert_eq!(machine(true, 144, 4).chunks(), 12);
        assert_eq!(machine(true, 360, 12).frames(), (260, false));
        assert_eq!(machine(false, 60, 8).frames(), (60, true));
        assert_eq!(machine(false, 60, 8).chunks(), 8);
        let big = Machine {
            memory: 15.9,
            ..machine(true, 240, 24)
        };
        assert_eq!(big.name(), "Card, 2560 x 1440 at 240 Hz");
        assert_eq!(big.note(), "16 GB of graphics memory, 24 processor threads");
    }
    #[test]
    fn a_look_changes_only_when_it_is_too_slow() {
        let mine = |look: &str, fast| Mine {
            look: (look.into(), look.into()),
            chunks: 16,
            frames: 120,
            wait: false,
            adaptive: false,
            fast,
            busy: None,
        };
        let (fast, usual, weak) = (
            machine(true, 240, 12),
            machine(true, 144, 12),
            machine(false, 60, 8),
        );
        let to = |m: &Machine, look, fast| m.look(&mine(look, fast)).unwrap_or_default();
        assert_eq!(to(&fast, "enhanced3", None), "enhanced1");
        assert_eq!(to(&fast, "enhanced3", Some(true)), "");
        assert_eq!(to(&usual, "fantasy4", None), "fantasy2");
        assert_eq!(to(&usual, "photoreal2", Some(false)), "photoreal1");
        assert_eq!(to(&usual, "photoreal1", Some(false)), "enhanced1");
        assert_eq!(to(&usual, "enhanced1", Some(false)), "fast");
        assert_eq!(to(&usual, "enhanced2", None), "");
        assert_eq!(to(&weak, "fantasy2", None), "fast");
        assert_eq!(to(&usual, "own-1", None), "");
        assert_eq!(to(&usual, "own-1", Some(false)), "enhanced2");
        assert_eq!(to(&weak, "fancy", Some(false)), "");
        assert_eq!(to(&weak, "competitive", Some(false)), "");
        assert_eq!(
            (weak.first(), usual.first()),
            ("fancy".into(), "enhanced2".into())
        );
        let few = Mine {
            chunks: 6,
            busy: Some(0.9),
            ..mine("enhanced2", Some(false))
        };
        assert_eq!((usual.chunks_for(&few), weak.chunks_for(&few)), (6, 6));
        assert_eq!(
            usual.chunks_for(&Mine {
                busy: Some(0.3),
                ..few
            }),
            16
        );
        let lines = usual.lines(&mine("fancy", None));
        assert_eq!(lines.len(), 4);
        assert_eq!((lines[0].new, lines[1].new), (false, false));
        assert_eq!(lines[1].note, "Stays as it is");
        assert_eq!(lines[2].value, "150 FPS");
        assert_eq!(
            lines[2].note,
            "Just above your display, for the least delay. Now 120 FPS"
        );
        assert_eq!(usual.lines(&mine("enhanced2", None)).len(), 5);
    }
}
