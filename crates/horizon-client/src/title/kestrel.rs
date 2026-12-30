//! The title's questions for Kestrel's own look: their words and buttons, without a place.
use super::*;

/// As wide as it takes for every paragraph to stay one line.
const WIDE: f32 = 1e6;

pub struct Question {
    pub title: String,
    pub text: String,
    /// The box that can be ticked.
    pub tick: Option<(String, bool)>,
    /// Which button, its name, and whether it can be pressed.
    pub buttons: Vec<(u8, String, bool)>,
}

impl Title {
    /// Play in Kestrel's list, with every question that the game's own list has for this world.
    pub fn kestrel_play(&mut self, folder: &str) -> Action {
        match world_request_entry(&self.saves, folder) {
            Some(world) if world.locked => {
                self.pending_toast = Some(WorldToast::AccessFailure(world.folder));
                Action::None
            }
            Some(world) => self.play_from(world, Mode::Main),
            None => Action::None,
        }
    }
    /// Whether this screen only asks or says something.
    pub fn kestrel_asks(&self) -> bool {
        self.rules.borrow().is_none()
            && self.experiments.borrow().is_none()
            && self.confirm_experiments.borrow().is_none()
            && matches!(
                self.mode,
                Mode::Backup { .. }
                    | Mode::BackupBeforeUpgrade { .. }
                    | Mode::OptimizeConfirm { .. }
                    | Mode::LowDiskSpace { .. }
                    | Mode::ConfirmCreation { .. }
                    | Mode::WorldRequest { .. }
                    | Mode::AdoptBiomeRegions { .. }
                    | Mode::MissingBiomeRegions { .. }
                    | Mode::DatapackFailure { .. }
                    | Mode::MissingMods { .. }
                    | Mode::Delete { .. }
                    | Mode::Recover { .. }
                    | Mode::Recovered { .. }
                    | Mode::Error { .. }
                    | Mode::MultiplayerWarning { .. }
                    | Mode::Onboarding(_)
                    | Mode::GraphicsApi(_)
                    | Mode::BanNotice(_)
            )
    }
    /// The lists that Kestrel has pages for: worlds or servers.
    pub fn kestrel_list(&self) -> Option<&'static str> {
        use crate::multiplayer::Screen as S;
        match &self.mode {
            Mode::Select { .. } => Some("worlds"),
            Mode::Multiplayer(S::Disconnected { .. } | S::ConfirmLink { .. }) => None,
            Mode::Multiplayer(_) => Some("servers"),
            _ => None,
        }
    }
    pub fn kestrel_question(&self, atlas: &HudAtlas, (w, h): (f32, f32)) -> Option<Question> {
        if !self.kestrel_asks() {
            return None;
        }
        let (title, text) = match &self.mode {
            Mode::BackupBeforeUpgrade {
                downgrade, stem, ..
            } => {
                let (title, lines, _) = self.backup_lines(atlas, WIDE, downgrade, stem);
                (title, lines.join("\n"))
            }
            Mode::OptimizeConfirm { .. } => (
                self.narration()?.title,
                self.optimize_lines(atlas, WIDE).join("\n"),
            ),
            Mode::Recover { world, issues } => {
                let (title, text, issues) = self.recovery_lines(atlas, WIDE, world, issues);
                let lines: Vec<_> = text.iter().chain(&issues).map(Text::plain).collect();
                (title.plain(), lines.join("\n"))
            }
            // The narrator reads a question's title and its text in one piece.
            _ => split(&self.narration()?.title),
        };
        let tick = match &self.mode {
            Mode::OptimizeConfirm { erase_cache, .. } => {
                Some(("optimizeWorld.confirm.eraseCache", *erase_cache))
            }
            Mode::MultiplayerWarning { check } => Some(("multiplayerWarning.check", *check)),
            _ => None,
        };
        self.prepare_child_layout(atlas, w.ceil(), h.ceil());
        let buttons = self.buttons(w, h).into_iter();
        Some(Question {
            title,
            text,
            tick: tick.map(|(key, on)| (lang::get(key), on)),
            buttons: buttons.map(|b| (b.id, b.label, b.enabled)).collect(),
        })
    }
    pub fn kestrel_tick(&mut self) {
        if let Mode::OptimizeConfirm {
            erase_cache: on, ..
        }
        | Mode::MultiplayerWarning { check: on } = &mut self.mode
        {
            *on = !*on;
        }
    }
    /// Press one of the buttons, as a click on its place does.
    pub fn kestrel_answer(&mut self, id: u8, atlas: &HudAtlas, size: (f32, f32)) -> Action {
        self.prepare_child_layout(atlas, size.0.ceil(), size.1.ceil());
        let mut all = self.buttons(size.0, size.1).into_iter();
        match all.find(|b| b.id == id) {
            Some(b) => self.click(b.x + 1., b.y + 1., size).0,
            None => Action::None,
        }
    }
}

fn split(all: &str) -> (String, String) {
    let ends = [(". ", 2), ("\n", 1)];
    let end = ends.iter().filter_map(|(s, n)| Some((all.find(s)?, n)));
    let Some((at, n)) = end.min() else {
        return (all.trim().into(), String::new());
    };
    (all[..at].trim().into(), all[at + n..].trim().into())
}

#[cfg(test)]
mod kestrel_tests {
    #[test]
    fn a_question_is_its_title_and_then_its_text() {
        let split = |all: &str| {
            let (a, b) = super::split(all);
            format!("{a}|{b}")
        };
        assert_eq!(split("Low disk space!. Not much is left."), "Low disk space!|Not much is left.");
        assert_eq!(split("Caution\nPlay online. Or not."), "Caution|Play online. Or not.");
        assert_eq!(split("Edit World"), "Edit World|");
    }
}
