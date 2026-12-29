//! Blocks of the player list on the HUD.
use super::pre::*;

#[derive(Default)]
pub struct Tab;

/// Each block with its heading. A block starts at the edge, and its lines stand further in.
fn blocks(tab: &[String]) -> Vec<(&str, Vec<&str>)> {
    let mut all: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut open = false;
    for line in tab {
        let text = line.trim();
        if text.is_empty() {
            open = false;
        } else if line.starts_with(' ') && open {
            if let Some(last) = all.last_mut() {
                last.1.push(text);
            }
        } else {
            all.push((text, Vec::new()));
            open = true;
        }
    }
    // The people come first, one by one, and the columns have headings of their own.
    all.retain(|(head, lines)| !lines.is_empty() || head.contains(": ") && !head.starts_with('['));
    all
}
/// What names a block, whatever it counts: `Pests: (2)` and `Pests:` are the same.
fn title(head: &str) -> &str {
    let end = head.find([':', '(']).unwrap_or(head.len());
    head[..end].trim()
}
fn chosen(c: &mut Ctx, name: &str) -> bool {
    c.room("show").contains_key(name)
}
impl Feature for Tab {
    fn id(&self) -> &'static str {
        "sky_tab"
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let most = c.num("lines") as usize;
        let seen = c.seen;
        for (head, lines) in blocks(&seen.tab) {
            if !chosen(c, title(head)) {
                continue;
            }
            match head.split_once(": ") {
                Some((name, value)) => row(out, name, value),
                None if c.on("heads") => row(out, head.trim_end_matches(':'), ""),
                None => {}
            }
            for line in lines.iter().take(most) {
                match line.split_once(": ") {
                    Some((name, value)) => row(out, name, value),
                    None => row(out, "", line),
                }
            }
        }
        if c.on("people") {
            let mut all: Vec<(i32, &str)> = { seen.tab.iter() }
                .filter_map(|l| {
                    let (level, name) = l.trim().strip_prefix('[')?.split_once("] ")?;
                    Some((level.parse().ok()?, name))
                })
                .collect();
            match c.word("sort") {
                "Name" => all.sort_by_key(|a| a.1.to_lowercase()),
                "Level" => all.sort_by_key(|a| -a.0),
                _ => {}
            }
            for (level, name) in all.iter().take(c.num("count") as usize) {
                row(out, name, level);
            }
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let seen = c.seen;
        let all = blocks(&seen.tab);
        if all.is_empty() {
            nothing(
                out,
                "The player list has no blocks here. Turn them on with /widget.",
            );
        }
        for (head, _) in &all {
            tab(out, title(head), chosen(c, title(head)));
        }
        for (_, lines) in all.iter().filter(|a| chosen(c, title(a.0))) {
            for line in lines {
                row(out, "", line);
            }
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, _: &str) {
        let show = c.room("show");
        if show.remove(button).is_none() {
            show.insert(button.into(), true.into());
        }
    }
}
