//! Brings what is new in one of Kestrel's files into a copy that a player changed.
//! Without this, a moved part of the HUD would keep everything newer away.
use crate::{hud, menu};
use std::ops::Range;

/// Kestrel's HUDs from before copies noted what they were made from.
const PAST: [&str; 6] = [
    include_str!("../../../themes/kestrel/past/hud-1.kui"),
    include_str!("../../../themes/kestrel/past/hud-2.kui"),
    include_str!("../../../themes/kestrel/past/hud-3.kui"),
    include_str!("../../../themes/kestrel/past/hud-4.kui"),
    include_str!("../../../themes/kestrel/past/hud-5.kui"),
    include_str!("../../../themes/kestrel/past/hud-6.kui"),
];

/// What a copy of the HUD was most likely made from.
pub fn guess(file: &str, mine: &str) -> String {
    let now = menu::original(file);
    let lines: Vec<_> = mine.lines().collect();
    let far = |base: &str| {
        let base: Vec<_> = base.lines().collect();
        let same = pairs(&base, &lines).len();
        base.len() + lines.len() - 2 * same
    };
    let all = PAST.into_iter().filter(|_| file == hud::FILE).chain([now]);
    all.min_by_key(|b| far(b)).unwrap_or(now).replace('\r', "")
}

/// `new` with the changes that lead from `base` to `mine`. Where both changed the
/// same thing, the player's change wins.
pub fn merge(base: &str, mine: &str, new: &str) -> String {
    fn lines(text: &str) -> Vec<&str> {
        text.split_inclusive('\n').collect()
    }
    let [base, mine, new] = [base, mine, new].map(|t| t.replace('\r', ""));
    let (base, mine, new) = (lines(&base), lines(&mine), lines(&new));
    join(&base, &mine, &new, &|b, m, n| {
        // Two changes in the same lines, such as a moved part and one added before it.
        let [b, m, n] = [b, m, n].map(|t| t.concat());
        join(&words(&b), &words(&m), &words(&n), &|b, m, n| {
            if b.is_empty() {
                m.concat() + &n.concat()
            } else {
                m.concat()
            }
        })
    })
}

/// `mine` with the places of plugins that only `now` has. Turning a plugin on would show
/// nothing without its place, and turning it off is the way to be rid of it.
pub fn restore(mine: &str, now: &str) -> String {
    let mut out: Vec<_> = mine.split_inclusive('\n').collect();
    let mut after = None;
    for line in now.split_inclusive('\n') {
        // shortcut: only places on one line of their own, which is all but Now playing and
        // Minecraft's parts. Read the elements when those get lost too.
        let test = line
            .trim_start()
            .split_once(" { box { label: ")
            .map(|l| l.0);
        let test = test.filter(|t| t.starts_with("if plugins.") && t.ends_with(".on"));
        if let Some(at) = out.iter().position(|l| *l == line) {
            after = Some(at);
        } else if let (Some(test), Some(at)) = (test, after)
            && !mine.contains(&format!("{test} {{"))
        {
            out.insert(at + 1, line);
            after = Some(at + 1);
        }
    }
    out.concat()
}

/// Names and numbers in one piece, everything else by itself.
fn words(text: &str) -> Vec<&str> {
    let mut all = Vec::new();
    let mut from = 0;
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
    let mut before = None;
    for (at, c) in text.char_indices() {
        if at > from && !(part(c) && before.is_some_and(part)) {
            all.push(&text[from..at]);
            from = at;
        }
        before = Some(c);
    }
    if from < text.len() {
        all.push(&text[from..]);
    }
    all
}

type Both<'a> = &'a dyn Fn(&[&str], &[&str], &[&str]) -> String;
fn join(base: &[&str], mine: &[&str], new: &[&str], both: Both) -> String {
    let (m, n) = (pairs(base, mine), pairs(base, new));
    let mut n = n.into_iter().peekable();
    let mut out = String::new();
    let mut at = [0; 3];
    let mut piece = |to: [usize; 3], out: &mut String| {
        let cut = |list, i: usize| -> Range<usize> {
            let _: &[&str] = list;
            at[i]..to[i]
        };
        let (b, m, n) = (&base[cut(base, 0)], &mine[cut(mine, 1)], &new[cut(new, 2)]);
        out.push_str(&if m == b || m == n {
            n.concat()
        } else if n == b {
            m.concat()
        } else {
            both(b, m, n)
        });
        at = to.map(|i| i + 1);
    };
    // What all three have splits the text into pieces.
    for (b, m) in m {
        while n.next_if(|p| p.0 < b).is_some() {}
        if let Some((_, n)) = n.next_if(|p| p.0 == b) {
            piece([b, m, n], &mut out);
            out.push_str(base[b]);
        }
    }
    piece([base.len(), mine.len(), new.len()], &mut out);
    out
}

/// The places of the longest list of parts that both have in the same order.
fn pairs(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let start = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let (x, y) = (&a[start..], &b[start..]);
    let same = |(a, b): &(&&str, &&str)| a == b;
    let end = x.iter().rev().zip(y.iter().rev()).take_while(same).count();
    let (x, y) = (&x[..x.len() - end], &y[..y.len() - end]);
    let mut all: Vec<_> = (0..start).map(|i| (i, i)).collect();
    // How many are the same from each place on.
    let wide = y.len() + 1;
    let mut best = vec![0_u32; (x.len() + 1) * wide];
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            best[i * wide + j] = if x[i] == y[j] {
                best[(i + 1) * wide + j + 1] + 1
            } else {
                best[(i + 1) * wide + j].max(best[i * wide + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() {
        if x[i] == y[j] {
            all.push((start + i, start + j));
            (i, j) = (i + 1, j + 1);
        } else if best[(i + 1) * wide + j] >= best[i * wide + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    all.extend((0..end).rev().map(|i| (a.len() - 1 - i, b.len() - 1 - i)));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_and_news_come_together() {
        let base = "a\nb\nc\nd\n";
        assert_eq!(
            merge(base, "a\nB\nc\nd\n", "a\nb\nc\nnew\nd\n"),
            "a\nB\nc\nnew\nd\n"
        );
        assert_eq!(merge(base, "a\nc\nd\n", "a\nb\nc\nd\ne\n"), "a\nc\nd\ne\n");
        assert_eq!(merge(base, base, "x\n"), "x\n");
        assert_eq!(merge(base, "x\n", base), "x\n");
        // Changes in the same line, and one that both changed.
        let (old, new) = ("box left: 1 top: 2\n", "more\nbox left: 1 tall: 3 top: 9\n");
        let moved = "box left: 7 top: 5\n";
        assert_eq!(merge(old, moved, new), "more\nbox left: 7 tall: 3 top: 5\n");
    }

    #[test]
    fn a_moved_part_keeps_nothing_new_away() {
        let now = menu::original(hud::FILE);
        for past in PAST {
            let past = past.replace('\r', "");
            let line = past
                .lines()
                .find(|l| l.contains("label: \"Keystrokes\""))
                .unwrap();
            let moved = line.replace("top: y", "y: -50%  top: height / 2 - 158 + 0 * y");
            assert_ne!(line, moved);
            let mine = past.replace(line, &moved);
            assert_eq!(guess(hud::FILE, &mine), past);
            let all = merge(&past, &mine, now);
            for part in [
                "y: -50%  top: height / 2 - 158",
                "Graph(plugins.frame_graph)",
                "Compass(plugins.compass)",
                "speed.lowered",
            ] {
                assert!(all.contains(part), "{part}\n{all}");
            }
            menu::check(None, hud::FILE, &all).unwrap();
        }
    }

    #[test]
    fn many_moved_parts_stay_where_they_were_put() {
        let past = PAST[5].replace('\r', "");
        let mut mine = past.clone();
        let moves = [
            ("Frames per second", "top: y0", "top: 135"),
            ("Clicks per second", "top: y1", "top: 167"),
            ("Keystrokes", "top: y17 + 4", "top: 5"),
        ];
        for (part, from, to) in moves {
            let line = past.lines().find(|l| l.contains(part)).unwrap();
            let moved = line.replace("left: 12", "left: 4").replace(from, to);
            assert_ne!(line, moved);
            mine = mine.replace(line, &moved);
        }
        let all = merge(&past, &mine, menu::original(hud::FILE));
        menu::check(None, hud::FILE, &all).unwrap();
        for (part, _, to) in moves {
            let line = all.lines().find(|l| l.contains(part)).unwrap();
            assert!(line.contains(&format!("left: 4  {to} ")), "{line}");
        }
    }
}
