//! Mojang's own news about Java Edition, from the feed its launcher reads.
use crate::{Result, fetch};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

const NOTES: &str = "https://launchercontent.mojang.com/v2/javaPatchNotes.json";
const NEWS: &str = "https://launchercontent.mojang.com/v2/news.json";
const LIMIT: u64 = 8 << 20;
const STORIES: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Story {
    pub title: String,
    /// Year, month and day, such as 2026-12-17.
    pub date: String,
    /// `release`, `snapshot` or `news`.
    pub kind: String,
    pub text: String,
    pub link: String,
}

#[derive(Deserialize)]
struct Notes {
    entries: Vec<Note>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Note {
    title: String,
    #[serde(rename = "type")]
    kind: String,
    date: String,
    #[serde(default)]
    short_text: String,
}
#[derive(Deserialize)]
struct News {
    entries: Vec<Item>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    title: String,
    category: String,
    date: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    read_more_link: String,
}

fn article(title: &str) -> String {
    let plain = title.to_lowercase();
    let words = plain.split(|c: char| !c.is_ascii_alphanumeric());
    let words: Vec<_> = words.filter(|w| !w.is_empty()).collect();
    format!(
        "https://www.minecraft.net/en-us/article/{}",
        words.join("-")
    )
}
fn tidy(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    lines.collect::<Vec<_>>().join("\n")
}

fn read(notes: &[u8], news: &[u8]) -> Result<Vec<Story>> {
    let failed = |e: serde_json::Error| format!("Mojang's news could not be read. {e}");
    let notes: Notes = serde_json::from_slice(notes).map_err(failed)?;
    let news: News = serde_json::from_slice(news).map_err(failed)?;
    let day = |date: &str| date.chars().take(10).collect::<String>();
    let mut out: Vec<Story> = notes
        .entries
        .into_iter()
        .map(|n| Story {
            link: article(&n.title),
            date: day(&n.date),
            kind: if n.kind == "release" {
                "release"
            } else {
                "snapshot"
            }
            .into(),
            text: tidy(&n.short_text),
            title: n.title,
        })
        .collect();
    let java = news
        .entries
        .into_iter()
        .filter(|n| n.category.contains("Java"));
    out.extend(java.map(|n| {
        Story {
            link: n
                .read_more_link
                .split('?')
                .next()
                .unwrap_or_default()
                .into(),
            date: day(&n.date),
            kind: "news".into(),
            text: tidy(&n.text),
            title: n.title,
        }
    }));
    out.sort_by(|a, b| b.date.cmp(&a.date));
    out.truncate(STORIES);
    Ok(out)
}

/// Get the latest news and keep a copy in `file`.
pub fn news(file: &Path) -> Result<Vec<Story>> {
    let list = read(&fetch::get(NOTES, LIMIT)?, &fetch::get(NEWS, LIMIT)?)?;
    if let Ok(bytes) = serde_json::to_vec(&list) {
        fetch::store(file, &bytes)?;
    }
    Ok(list)
}
/// The news from last time, for a quick start and for use offline.
pub fn old_news(file: &Path) -> Vec<Story> {
    let bytes = fs::read(file).unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stories_come_newest_first_with_their_links() {
        let notes = br#"{"entries":[
            {"title":"Minecraft 9.1 Release Candidate 2","type":"snapshot","date":"2030-01-02T10:00:00Z","shortText":"One.\r\n\r\nTwo."},
            {"title":"Minecraft: Java Edition 9.1","type":"release","date":"2030-01-05T10:00:00Z"}]}"#;
        let news = br#"{"entries":[
            {"title":"Maps","category":"Minecraft: Java Edition","date":"2030-01-03","text":"New.","readMoreLink":"https://www.minecraft.net/article/maps?x=1"},
            {"title":"Skins","category":"Minecraft for Windows","date":"2030-01-09"}]}"#;
        let list = read(notes, news).unwrap();
        let titles: Vec<_> = list.iter().map(|s| &*s.title).collect();
        assert_eq!(
            titles,
            [
                "Minecraft: Java Edition 9.1",
                "Maps",
                "Minecraft 9.1 Release Candidate 2"
            ]
        );
        assert!(list[0].link.ends_with("/minecraft-java-edition-9-1"));
        assert!(list[1].link.ends_with("/article/maps"));
        assert_eq!(list[2].text, "One.\nTwo.");
        assert!(read(b"<html>", news).is_err());
    }
}
