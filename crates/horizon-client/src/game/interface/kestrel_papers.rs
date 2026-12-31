//! What Sparrow's look shows of screens made of words: signs, books, questions, links, command
//! blocks, credits, and the way into a world or a server and out of it. As in `Papers.java`,
//! `Way.java` and `Views.java`. The game's own screen stays open and keeps its rules.
use super::{
    Game, Screen,
    books::BookScreen,
    editor_overlay::EditorOverlay,
    kestrel_views::{tell_set, view},
    packs::open_uri,
    remote_chat::CommandAccept,
};
use horizon_client::{
    clipboard::Clipboard,
    items::ItemStack,
    level_loading::Reason,
    multiplayer,
    text::{ClickEvent, Style, Text},
    title::{Action, Mode},
};
use kestrel_seam as seam;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode;

/// How many lines of the credits can show at once.
const LINES: usize = 90;

fn say(key: &str) -> String {
    Text::translate(key, &[]).plain()
}
/// Colors of Minecraft's sixteen that can be read on paper, as in `Papers.java`.
fn ink(style: &Style) -> String {
    let known: [(u32, u32); 16] = [
        (0x000000, 0x000000),
        (0x0000aa, 0x1b2f9e),
        (0x00aa00, 0x1d6b2a),
        (0x00aaaa, 0x17686b),
        (0xaa0000, 0x9e2222),
        (0xaa00aa, 0x7a2791),
        (0xffaa00, 0x9a5b00),
        (0xaaaaaa, 0x5c5c5c),
        (0x555555, 0x3f3f3f),
        (0x5555ff, 0x3340c4),
        (0x55ff55, 0x2b7d35),
        (0x55ffff, 0x1a7f83),
        (0xff5555, 0xb93333),
        (0xff55ff, 0xa0359c),
        (0xffff55, 0x7d6a00),
        (0xffffff, 0x6b6b6b),
    ];
    let color = style.color.map(|c| c & 0xff_ffff);
    let color = color.map_or(0x2a241c, |c| {
        known.iter().find(|k| k.0 == c).map_or(c, |k| k.1)
    });
    format!("#{color:06x}")
}
/// Words with colors for a dark place. One element for each word, so that lines can break.
pub(super) fn kestrel_spans(text: &Text, usual: u32) -> Vec<Vec<Value>> {
    let mut lines = vec![Vec::new()];
    for span in &text.resolve_legacy().spans {
        let color = span.style.color.map_or(usual, |c| c & 0xff_ffff);
        for (i, row) in span.text.split('\n').enumerate() {
            if i > 0 {
                lines.push(Vec::new());
            }
            for word in row.split_inclusive(' ') {
                let one = json!({"text": word, "color": format!("#{color:06x}"), "bold": span.style.is_bold(), "link": -1});
                lines.last_mut().unwrap().push(one);
            }
        }
    }
    lines
}

impl Game<'_> {
    pub(super) fn kestrel_paper_kind(&self) -> Option<&'static str> {
        // Questions come first, the topmost before the others.
        if self.command_prompt.is_some() {
            return Some("ask");
        }
        if self.link_prompt.is_some() {
            return Some("link");
        }
        if self.code_of_conduct.is_some() {
            return Some("ask");
        }
        if self.server_packs.prompt.is_some() {
            return Some("pack");
        }
        if self.kestrel_way_kind().is_some() {
            return Some("wait");
        }
        if self.dialog_open() || super::kestrel_stage::staged() {
            return None;
        }
        match self.screen {
            Screen::Win if self.win.is_some() => return Some("credits"),
            Screen::ConfirmLink if self.links_ui.confirm.is_some() => return Some("link"),
            Screen::Options => return None,
            _ => {}
        }
        if let Some(title) = &self.title {
            if self.screen != Screen::Playing {
                return None;
            }
            return match &title.mode {
                Mode::Multiplayer(multiplayer::Screen::Disconnected { .. }) => Some("lost"),
                _ if title.kestrel_asks() => Some("note"),
                _ => None,
            };
        }
        if self.pack_reload.is_some() || self.pending_save.is_some() {
            return None;
        }
        if self.remote_screen_up() {
            return Some("wait");
        }
        match self.active_editor_overlay() {
            Some(EditorOverlay::Book) => return Some("book"),
            Some(EditorOverlay::Sign) => return Some("sign"),
            None => {}
        }
        match self.screen {
            Screen::DialogWarning => Some("ask"),
            Screen::DemoIntro => Some("note"),
            Screen::CommandBlock if self.command_block_screen.is_some() => Some("command"),
            _ => None,
        }
    }
    /// Sparrow draws one of these instead of the game.
    pub(super) fn kestrel_paper(&self) -> bool {
        self.kestrel_menu() == kestrel_seam::Menu::View && self.kestrel_paper_kind().is_some()
    }
    /// Sparrow has its own lists of worlds and servers, so the game's never show.
    pub(super) fn kestrel_lists(&mut self) {
        if !seam::on() || seam::answer(|a| a.broken) {
            return;
        }
        if let Some(title) = &mut self.title
            && let Some(page) = title.kestrel_list()
        {
            title.apply_mode(Mode::Main);
            tell_set(json!({ "page": page }));
        }
    }

    /// What this kind of screen shows.
    pub(super) fn kestrel_paper_view(&mut self, kind: &str, fresh: bool) -> Value {
        let mut now = match kind {
            "ask" => self.kestrel_question(),
            "note" => self.kestrel_note(),
            "link" => {
                let link = self.link_prompt.clone();
                let warn = link.is_some() || !self.links_ui.trusted;
                json!({"link": link.or_else(|| self.links_ui.confirm.clone()), "warn": warn})
            }
            "pack" => {
                let (said, must) = { self.server_packs.prompt.as_ref() }.map(|p| p.said()).unwrap_or_default();
                let [name, address] = self.kestrel_server_name();
                let name = if name.is_empty() { address } else { name };
                let title = match name.is_empty() {
                    true => "Use this server's resource pack?".into(),
                    false => format!("Use the pack from {name}?"),
                };
                json!({"title": title, "text": said, "must": must})
            }
            "book" => self.kestrel_book(fresh),
            "sign" => self.kestrel_sign(fresh),
            "command" => self.kestrel_command_block(fresh),
            "credits" => self.kestrel_credits(),
            "lost" => self.kestrel_lost(fresh),
            _ => self.kestrel_wait(fresh),
        };
        if now.get("home").is_none() {
            let away = self.title.is_some() || self.player.is_none() || self.pending_save.is_some();
            now["home"] = (away || super::kestrel_stage::staged()).into();
        }
        now
    }

    fn kestrel_question(&self) -> Value {
        if let Some(prompt) = &self.command_prompt {
            let command = Text::literal(prompt.command.clone());
            return json!({
                "title": say("multiplayer.confirm_command.title"),
                "note": Text::translate(prompt.message, &[command]).plain(),
                "yes": say(match prompt.accept {
                    CommandAccept::Run => "multiplayer.confirm_command.run_command",
                    CommandAccept::Suggest => "multiplayer.confirm_command.suggest_command",
                    CommandAccept::Copy => "chat.copy",
                }),
                "no": say(if prompt.over_screen { "gui.back" } else { "gui.cancel" }),
            });
        }
        if let Some(prompt) = &self.code_of_conduct {
            let (text, tick) = prompt.said();
            return json!({
                "title": say("multiplayer.codeOfConduct.title"), "note": text, "long": true,
                "tick": say("multiplayer.codeOfConduct.check"), "ticked": tick,
                "yes": say("gui.acknowledge"), "no": say("menu.disconnect"),
            });
        }
        let quit = if self.external_server() {
            "menu.disconnect"
        } else {
            "menu.returnToMenu"
        };
        json!({
            "title": say("menu.custom_screen_info.title"),
            "note": say("menu.custom_screen_info.contents"), "yes": say(quit), "no": say("gui.back"),
        })
    }
    fn kestrel_note(&self) -> Value {
        if self.screen == Screen::DemoIntro {
            let (title, [first, second]) = self.demo_intro_texts();
            let button = |id: u8, key: &str| json!({"id": id, "name": say(key)});
            return json!({
                "title": title.plain(), "note": format!("{}\n\n{}", first.plain(), second.plain()),
                "buttons": [button(1, "demo.help.later"), button(0, "demo.help.buy")],
            });
        }
        let size = self.gui_size();
        let title = self.title.as_ref();
        let Some(q) = title.and_then(|t| t.kestrel_question(&self.gui.atlas, size)) else {
            return json!({"title": "", "note": "", "buttons": []});
        };
        let button =
            |(id, name, open): (u8, String, bool)| json!({"id": id, "name": name, "shut": !open});
        let (tick, ticked) = q.tick.unwrap_or_default();
        json!({
            "title": q.title, "note": q.text, "tick": tick, "ticked": ticked,
            "buttons": q.buttons.into_iter().map(button).collect::<Value>(),
        })
    }

    fn kestrel_book(&mut self, fresh: bool) -> Value {
        let lectern = match &self.book {
            Some(BookScreen::View { lectern, .. }) => *lectern,
            _ => None,
        };
        let take = lectern.is_some() && self.may_build();
        // Only a book in the hand says what it is called. A lectern's is where it stands.
        let written = |s: &ItemStack| s.data().is_some_and(|d| d.written.is_some());
        let held = self.slot_view(self.selected).filter(written);
        let held = held.or_else(|| self.offhand.clone());
        let held = held.filter(|_| lectern.is_none());
        let known = held.as_ref().and_then(|s| s.data()?.written.as_ref());
        let strip = |s: &str| Text::literal(s).resolve_legacy().plain();
        let name = known.map(|w| [strip(&w.title), strip(&w.author)]);
        let [name, by] = name.unwrap_or_default();
        match &self.book {
            Some(BookScreen::Edit {
                pages,
                page,
                signing,
                title,
                ..
            }) => {
                let at = *page + 1;
                if fresh || view(|v| v.page != at) {
                    tell_set(json!({ "leaf": pages[*page] }));
                }
                if fresh {
                    tell_set(json!({ "book_title": title }));
                }
                view(|v| v.page = at);
                json!({
                    "write": true, "signing": signing, "page": at, "pages": pages.len(),
                    "title": "", "by": "", "most": 100, "letters": 1024, "take": false,
                })
            }
            Some(BookScreen::View { pages, page, .. }) => {
                let text = pages.get(*page).cloned().unwrap_or_else(Text::empty);
                let (lines, styles) = page_lines(&text);
                view(|v| v.styles = styles);
                json!({
                    "write": false, "signing": false, "page": page + 1, "pages": pages.len().max(1),
                    "title": name, "by": by, "lines": lines, "take": take,
                })
            }
            None => json!({}),
        }
    }

    fn kestrel_credits(&mut self) -> Value {
        let ticks = self.clock.game_time_delta_ticks();
        let Some((at, all)) = self.win.as_mut().map(|w| w.kestrel_lines(ticks, LINES)) else {
            return json!({});
        };
        let line = |(i, center, text): (usize, bool, Text)| json!({"at": i, "center": center, "head": center, "words": kestrel_spans(&text, 0xffffff).concat()});
        json!({"at": at, "lines": all.into_iter().map(line).collect::<Value>(), "home": false})
    }

    /// The way into the player's own world or out of it, as `Way.java` calls them.
    fn kestrel_way_kind(&self) -> Option<&'static str> {
        match &self.pending_save {
            Some(save) => save.leaves().then_some("leave"),
            None if self.integrated_starting.is_some() || self.pending_entry.is_some() => Some("open"),
            None => None,
        }
    }
    /// Most worlds open and close so fast that a light would only flicker over the held picture.
    fn kestrel_way(&self, kind: &str) -> Value {
        const PATIENCE: u128 = 900;
        let passed = view(|v| *v.since.get_or_insert_with(Instant::now)).elapsed().as_millis();
        let (own, new) = super::kestrel::opening();
        let part = self.integrated_starting.as_ref().map_or(0., |_| self.loading_progress);
        let late = kind == "open" && passed > 6000 + PATIENCE;
        let note = match () {
            () if kind == "leave" => "Saving the world",
            () if late => "Still loading. A shorter view distance makes this faster.",
            () if part > 0. && new => "Building the land around you",
            () if part > 0. => "Loading the land around you",
            () if new => "Making the world",
            () => "Opening the world",
        };
        let long = passed.saturating_sub(PATIENCE) as f32 / 1000.;
        let at = match () {
            () if kind == "leave" => long.min(0.9),
            () if part > 0. => 0.08 + 0.62 * part,
            () => 0.05,
        };
        json!({
            "way": if new && kind == "open" { "make" } else { kind }, "title": own, "note": note,
            "at": at, "part": 0, "late": late, "cancel": false, "done": false, "portal": false,
            "quiet": passed < PATIENCE, "home": true,
        })
    }
    fn kestrel_wait(&mut self, fresh: bool) -> Value {
        if let Some(kind) = self.kestrel_way_kind() {
            return self.kestrel_way(kind);
        }
        let Some(r) = &self.remote else {
            return json!({});
        };
        let now = Instant::now();
        let since = view(|v| *v.since.get_or_insert(now));
        let own = self.integrated.is_some();
        let portal = r.level_load.is_active() && r.level_load.reason != Reason::Other;
        let again = r.reconfiguring.is_some();
        if own && !portal && !again {
            return self.kestrel_way("open");
        }
        let cancel = match r.reconfiguring {
            Some(from) => self.ticks.saturating_sub(from) >= 600,
            None => self.player.is_none() && !r.joined && !own,
        };
        let [name, address] = self.kestrel_server_name();
        let title = if portal {
            "Through the portal".into()
        } else if let Some(own) = &self.integrated {
            own.world_name.clone()
        } else if name.is_empty() {
            address
        } else {
            name
        };
        // The way to a server, in three parts.
        let joins = !own && !portal && !again;
        let part = match () {
            _ if r.joined => 2,
            _ if r.logged_in => 1,
            _ => 0,
        };
        let long = if joins && part == 0 { 4 } else { 15 };
        let late = since.elapsed() > Duration::from_secs(long);
        let note = if again {
            "The server changes its settings"
        } else if own || portal {
            "Preparing the world"
        } else {
            ["Connecting", "Signing in", "Loading the place"][part]
        };
        let note = if late && joins && part == 0 {
            "No answer yet. You can wait or cancel.".into()
        } else if late {
            format!("{note}. This takes longer than usual.")
        } else {
            note.into()
        };
        let at = match () {
            _ if own => self.loading_progress,
            _ if again => 0.6,
            _ => (part as f32 + 0.5) / 3.,
        };
        if fresh && !own && !r.joined {
            super::kestrel_lost::kestrel_left();
        }
        json!({
            // Another dimension often comes at once.
            "quiet": self.player.is_some() && since.elapsed() < Duration::from_millis(500),
            "way": if own || portal { "open" } else { "join" }, "part": part,
            "portal": portal || joins, "title": title,
            "note": note, "at": (at * 100.).round() / 100., "late": late, "cancel": cancel,
            "done": false, "home": !portal,
        })
    }

    /// A button or a field in one of these screens.
    pub(super) fn kestrel_paper_ask(
        &mut self,
        event_loop: &dyn super::EventLoopCtl,
        kind: &str,
        [name, what, words]: [String; 3],
    ) -> super::Result<()> {
        let (press, rest) = what.split_once(' ').unwrap_or((&what, ""));
        let which = rest.parse::<usize>().unwrap_or(0);
        if name == "view_press" && kind != "command" {
            self.audio.play_button_click();
        }
        match (kind, &*name, press) {
            ("ask", "view_press", "tick") => {
                if let Some(prompt) = &mut self.code_of_conduct {
                    prompt.tick();
                }
            }
            ("ask", "view_press", yes @ ("yes" | "no")) => {
                let yes = yes == "yes";
                if self.command_prompt.is_some() {
                    self.answer_command_prompt(yes);
                } else if self.code_of_conduct.is_some() {
                    self.answer_code_of_conduct(yes)?;
                } else if self.screen == Screen::DialogWarning && yes {
                    let reason = Text::translate("menu.custom_screen_info.disconnect", &[]);
                    self.leave_server(Some(reason))?;
                } else if self.screen == Screen::DialogWarning {
                    self.set_screen(Screen::ServerLinks);
                }
            }
            ("link", "view_press", answer) => {
                let link = self.link_prompt.clone();
                let link = link.or_else(|| self.links_ui.confirm.clone());
                let Some(link) = link else { return Ok(()) };
                if answer == "copy" {
                    self.clipboard.set(&link);
                }
                if self.link_prompt.is_some() {
                    self.answer_link_prompt(answer == "yes");
                } else {
                    if answer == "yes" {
                        open_uri(&link);
                    }
                    self.close_confirm_link();
                }
            }
            ("pack", "view_press", yes @ ("yes" | "no")) => {
                // Without an address the answer counts for this time only.
                let address = self.server_packs.address.clone();
                if which != 1 {
                    self.server_packs.address = None;
                }
                let done = self.answer_pack_prompt(yes == "yes");
                self.server_packs.address = address;
                done?;
            }
            ("note", "view_press", "tick") => {
                if let Some(title) = &mut self.title {
                    title.kestrel_tick();
                }
            }
            ("note", "view_press", "button") if self.screen == Screen::DemoIntro => {
                if which == 0 {
                    self.demo_intro_buy();
                } else {
                    self.close_demo_intro();
                }
            }
            ("note", "view_press", "button") => {
                let size = self.gui_size();
                let atlas = &self.gui.atlas;
                let title = self.title.as_mut();
                let action = title.map_or(Action::None, |t| {
                    t.kestrel_answer(which as u8, atlas, size)
                });
                self.save_title_options();
                self.title_action(event_loop, action)?;
            }
            ("book", "view_close", _) => self.kestrel_leave_paper(kind),
            ("book", "view_text", "leaf") => {
                if let Some(old) = self.kestrel_page(&words) {
                    tell_set(json!({ "leaf": old }));
                }
            }
            ("book", "view_text", "book_title") => {
                if let Some(BookScreen::Edit {
                    title, title_edit, ..
                }) = &mut self.book
                {
                    title_edit.set_value(&words);
                    title.clone_from(&title_edit.value);
                }
            }
            ("book", "view_press", "word") => {
                let link = view(|v| v.styles.get(which).cloned()).and_then(|s| s.click);
                if let Some(BookScreen::View { pages, lectern, .. }) = &self.book
                    && let Some(link) = link
                {
                    let (count, lectern) = (pages.len(), *lectern);
                    self.book_follow_link(link, count, lectern);
                }
            }
            ("book", "view_press", press) => {
                let action = match press {
                    "edit" => "done",
                    "finish" => "sign",
                    other => other,
                };
                self.book_control(Some(action))?;
            }
            ("sign", "view_text", line) => {
                let line = line.trim_start_matches("line").parse().unwrap_or(0);
                if let Some(old) = self.kestrel_sign_line(line, &words) {
                    tell_set(json!({ (format!("line{line}")): old }));
                }
            }
            ("sign" | "command", "view_close", _) => self.kestrel_leave_paper(kind),
            ("command", ..) => self.kestrel_command_ask(&name, &what, which, &words),
            ("credits", "view_press" | "view_close", _) => self.close_win_screen()?,
            ("wait", "view_press", "cancel") => self.leave_server(None)?,
            ("lost", ..) => self.kestrel_lost_ask(event_loop, &name, &what, which)?,
            _ => {}
        }
        Ok(())
    }
    /// Escape or Done, which keep what was written.
    fn kestrel_leave_paper(&mut self, kind: &str) {
        match kind {
            "book" => {
                let _ = self.book_control(Some("done"));
            }
            "sign" => self.close_sign_editor(),
            _ => self.close_command_block(),
        }
    }
    /// A key in one of these screens. False if the game's own screen takes it.
    pub(super) fn kestrel_paper_key(
        &mut self,
        kind: &str,
        key: KeyCode,
        repeat: bool,
        letter: Option<char>,
    ) -> bool {
        let moves = matches!(
            key,
            KeyCode::Tab | KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::Escape
        );
        match (kind, key) {
            ("command", _) if moves => {
                self.command_block_key_code(key, None, None);
                self.kestrel_command_typed();
            }
            ("book" | "sign", KeyCode::Escape) => self.kestrel_leave_paper(kind),
            ("link", KeyCode::Escape) if self.link_prompt.is_some() => self.answer_link_prompt(false),
            ("credits", _) | (_, KeyCode::Escape) => return false,
            _ => self.kestrel_key(key, repeat, letter),
        }
        true
    }
}

/// The words of a page, one list for each line that the writer began, and how each word acts.
fn page_lines(text: &Text) -> (Vec<Vec<Value>>, Vec<Style>) {
    let mut lines = vec![Vec::new()];
    let mut styles = Vec::new();
    for span in &text.resolve_legacy().spans {
        for (i, row) in span.text.split('\n').enumerate() {
            if i > 0 {
                lines.push(Vec::new());
            }
            for word in row.split_inclusive(' ') {
                let click = span.style.click.as_ref();
                let mut one = json!({
                    "id": styles.len(), "text": word, "color": ink(&span.style),
                    "bold": span.style.is_bold(), "link": click.is_some(), "whole": false,
                });
                if let Some(ClickEvent::ChangePage(page)) = click {
                    one["page"] = (*page).into();
                }
                styles.push(span.style.clone());
                lines.last_mut().unwrap().push(one);
            }
        }
    }
    (lines.into_iter().map(entry).collect(), styles)
}
/// A line that only leads to another page becomes one piece, like in a table of contents.
fn entry(line: Vec<Value>) -> Vec<Value> {
    let blank = |w: &&Value| !w["text"].as_str().unwrap_or("").trim().is_empty();
    let mut words = line.iter().filter(blank);
    let Some(first) = words.next().filter(|w| w.get("page").is_some()) else {
        return line;
    };
    if !words.all(|w| w.get("page") == first.get("page")) {
        return line;
    }
    let all: String = line.iter().filter_map(|w| w["text"].as_str()).collect();
    let mut one = first.clone();
    one["text"] = all.trim().into();
    one["whole"] = true.into();
    vec![one]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_leads_to_one_page_is_one_piece() {
        let to = |page| Style {
            click: Some(ClickEvent::ChangePage(page)),
            ..Style::default()
        };
        let mut text = Text::literal("My first page");
        text.spans[0].style = to(3);
        let mut other = Text::literal("\nand another");
        other.spans[0].style = Style::default();
        let (lines, styles) = page_lines(&text.append(other));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), 1);
        assert_eq!(lines[0][0]["text"], "My first page");
        assert_eq!(lines[0][0]["page"], 3);
        assert_eq!(lines[1].len(), 2);
        assert_eq!(styles.len(), 5);
    }
}
