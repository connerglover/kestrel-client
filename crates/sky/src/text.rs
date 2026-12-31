//! Hypixel writes everything as text. These turn pieces of it into values.

/// Without the pictures that Hypixel hides in its lines to tell them apart.
pub fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut all = text.chars();
    while let Some(c) = all.next() {
        match c {
            '§' => _ = all.next(),
            // The only one of them that is this short a character.
            '⚽' => {}
            '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' | '\u{10000}'.. => {}
            c => out.push(c),
        }
    }
    out
}
/// The first number, such as 1,234.5 or 1.2M.
pub fn num(text: &str) -> Option<f64> {
    let from = text.find(|c: char| c.is_ascii_digit())?;
    let text = &text[from..];
    let end = text.find(|c: char| !c.is_ascii_digit() && c != ',' && c != '.');
    let (digits, rest) = text.split_at(end.unwrap_or(text.len()));
    let number: f64 = digits.replace(',', "").trim_end_matches('.').parse().ok()?;
    let mut rest = rest.chars();
    let times = match (rest.next(), rest.next()) {
        (_, Some(c)) if c.is_alphabetic() => 1.,
        (Some('k' | 'K'), _) => 1e3,
        (Some('M'), _) => 1e6,
        (Some('B'), _) => 1e9,
        _ => 1.,
    };
    Some(number * times)
}
pub fn whole(text: &str) -> i32 {
    num(text).unwrap_or(0.) as i32
}
/// Two numbers with a stroke between them.
pub fn pair(text: &str) -> Option<[f64; 2]> {
    let (a, b) = text.split_once('/')?;
    let from = a.rfind(|c: char| !c.is_ascii_alphanumeric() && c != ',' && c != '.');
    let from = from.map_or(0, |i| i + a[i..].chars().next().map_or(0, char::len_utf8));
    Some([num(&a[from..])?, num(b)?])
}
/// A percentage as a part of 1.
pub fn part(text: &str) -> Option<f32> {
    let before = text.split_once('%')?.0;
    let from = before.rfind(|c: char| !c.is_ascii_digit() && c != '.' && c != ',');
    let from = from.map_or(0, |i| {
        i + before[i..].chars().next().map_or(0, char::len_utf8)
    });
    num(&before[from..]).map(|n| (n / 100.) as f32)
}
/// Seconds in a time such as 1d 3h, 05m 12s or 3 Hours.
pub fn seconds(text: &str) -> Option<i32> {
    let mut all = text.chars().peekable();
    let mut sum = None;
    while let Some(c) = all.next() {
        let Some(mut n) = c.to_digit(10) else {
            continue;
        };
        while let Some(d) = all.peek().and_then(|c| c.to_digit(10)) {
            n = n.checked_mul(10)?.checked_add(d)?;
            all.next();
        }
        all.next_if_eq(&' ');
        let unit = match all.peek().map(char::to_ascii_lowercase) {
            Some('d') => 86400,
            Some('h') => 3600,
            Some('m') => 60,
            Some('s') => 1,
            _ => continue,
        };
        while all.next_if(|c| c.is_alphabetic()).is_some() {}
        let more = i32::try_from(n).ok()?.checked_mul(unit)?;
        sum = Some(sum.unwrap_or(0i32).checked_add(more)?);
    }
    sum
}

/// The parts of `text` that stand where `form` has a `*`, if the rest is the same. Each is as
/// short as it can be, and the last one reaches to the end if `form` ends with it.
pub fn like<'a>(text: &'a str, form: &str) -> Option<Vec<&'a str>> {
    let mut parts = form.split('*');
    let mut rest = text.strip_prefix(parts.next()?)?;
    let mut found = Vec::new();
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        let at = match (part, parts.peek()) {
            ("", None) => rest.len(),
            // The end has to fit, so look for it from there.
            (_, None) => rest.strip_suffix(part)?.len(),
            _ => rest.find(part)?,
        };
        found.push(&rest[..at]);
        rest = &rest[at + part.len()..];
    }
    rest.is_empty().then_some(found)
}
pub fn is(text: &str, form: &str) -> bool {
    like(text, form).is_some()
}
/// 1,234 for small numbers, and 1.23M for large ones.
pub fn short(n: f64) -> String {
    kestrel_plugins::live::Short(n).to_string()
}
/// 1,234,567.
pub fn long(n: f64) -> String {
    let digits = format!("{:.0}", n.abs());
    let mut out = String::from(if n <= -0.5 { "-" } else { "" });
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}
/// Such as 1:05, 2h 5m or 3d 4h.
pub fn span(seconds: f64) -> String {
    kestrel_plugins::live::Span(seconds.max(0.).ceil() as i32).to_string()
}
/// A number in Roman letters, which Hypixel uses for levels, or in digits.
pub fn level(text: &str) -> i32 {
    let text = text.trim();
    if let Ok(n) = text.parse() {
        return n;
    }
    let one = |c| match c {
        'I' => 1,
        'V' => 5,
        'X' => 10,
        'L' => 50,
        'C' => 100,
        _ => 0,
    };
    let all: Vec<i32> = text.chars().map(one).collect();
    if all.is_empty() || all.contains(&0) {
        return 0;
    }
    let mut sum = 0;
    for (i, n) in all.iter().enumerate() {
        let less = all.get(i + 1).is_some_and(|next| next > n);
        sum += if less { -n } else { *n };
    }
    sum
}
pub fn roman(mut n: i32) -> String {
    let steps = [
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (by, sign) in steps {
        while n >= by {
            out.push_str(sign);
            n -= by;
        }
    }
    out
}
/// What a player wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Speaker<'a> {
    /// Party, Guild, Officer, Co-op, From, To, or empty for everyone.
    pub place: &'a str,
    pub name: &'a str,
    pub said: &'a str,
    /// What stands before the name, such as a level and a rank.
    pub signs: &'a str,
}
/// Hypixel sends what players write like everything else.
pub fn speaker(text: &str) -> Option<Speaker<'_>> {
    let (before, said) = text.split_once(": ")?;
    let (place, who) = match before.split_once(" > ") {
        Some((p @ ("Party" | "Guild" | "Officer" | "Co-op"), who)) => (p, who),
        Some(_) => return None,
        None => match before.split_once(' ') {
            Some((p @ ("From" | "To"), who)) => (p, who),
            _ => ("", before),
        },
    };
    // A guild's rank follows the name.
    let who = who.trim_end();
    let who = if place == "Guild" {
        who.split(" [")
            .next()
            .filter(|w| !w.is_empty() && !who.starts_with('['))
            .unwrap_or(who)
    } else {
        who
    };
    let mut words: Vec<&str> = who.split(' ').collect();
    if place == "Guild" && words.len() > 1 && words.last().is_some_and(|w| w.ends_with(']')) {
        words.pop();
    }
    let name = *words.last()?;
    let named = (2..=16).contains(&name.len())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let others = [
        "[NPC]",
        "[BOSS]",
        "[STATUE]",
        "[CROWD]",
        "[SKULL]",
        "[Bazaar]",
        "[Auction]",
        "[Sacks]",
        "[MINION]",
    ];
    let signs = &who[..who.find(name)?];
    let ranked = signs
        .split(' ')
        .filter(|w| !w.is_empty())
        .all(|w| w.starts_with('[') && w.ends_with(']') || w.chars().count() == 1);
    let known = !place.is_empty() || !signs.is_empty();
    (named && known && ranked && !others.iter().any(|o| signs.contains(o))).then_some(Speaker {
        place,
        name,
        said,
        signs: signs.trim(),
    })
}
/// enchanted_diamond as Enchanted Diamond.
pub fn title(id: &str) -> String {
    let words = id.split(['_', ' ']).filter(|w| !w.is_empty()).map(|w| {
        let mut all = w.chars();
        let first = all.next().into_iter().flat_map(char::to_uppercase);
        first
            .chain(all.flat_map(char::to_lowercase))
            .collect::<String>()
    });
    words.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_pictures_are_left_out() {
        assert_eq!(clean("§fStarting in 11⚽§as"), "Starting in 11s");
        assert_eq!(clean("R Red: 🎂✓ 7✫ 20❤"), "R Red: ✓ 7✫ 20❤");
    }

    #[test]
    fn forms_find_their_gaps() {
        assert_eq!(
            like("Wren joined the party.", "* joined the party."),
            Some(vec!["Wren"])
        );
        assert_eq!(
            like("You bought A x3!", "You bought * x*!"),
            Some(vec!["A", "3"])
        );
        assert_eq!(like("a a", "* a"), Some(vec!["a"]));
        assert_eq!(like("RARE DROP! X", "RARE DROP! *"), Some(vec!["X"]));
        assert_eq!(like("NICE!", "NICE!"), Some(vec![]));
        assert_eq!(like("NICE!!", "NICE!"), None);
        assert_eq!(like("Lvl 5", "*:*"), None);
    }

    #[test]
    fn players_are_told_from_people_of_the_game() {
        let who = |text| speaker(text).map(|s| (s.place, s.name, s.said));
        assert_eq!(
            who("[312] ♲ [MVP+] Wren: hi: you"),
            Some(("", "Wren", "hi: you"))
        );
        assert_eq!(
            who("Party > [VIP] Kit: !ping"),
            Some(("Party", "Kit", "!ping"))
        );
        assert_eq!(
            who("Guild > [MVP+] Kit [Member]: a"),
            Some(("Guild", "Kit", "a"))
        );
        assert_eq!(who("From [MVP++] Kit: a"), Some(("From", "Kit", "a")));
        for none in [
            "[NPC] Jacob: Hello!",
            "[BOSS] Storm: Ha",
            "Purse: 12",
            "Deaths: 1",
            "Party Finder > Kit joined: a",
        ] {
            assert_eq!(who(none), None, "{none}");
        }
    }

    #[test]
    fn levels_are_read_and_written() {
        for (n, text) in [
            (4, "IV"),
            (9, "IX"),
            (14, "XIV"),
            (46, "XLVI"),
            (99, "XCIX"),
        ] {
            assert_eq!((level(text), roman(n)), (n, text.to_string()));
        }
        assert_eq!([level("7"), level("Kat"), level("")], [7, 0, 0]);
        assert_eq!(
            [long(1234567.4), long(-12.), long(0.)],
            ["1,234,567", "-12", "0"]
        );
        assert_eq!(title("ENCHANTED_DIAMOND"), "Enchanted Diamond");
    }
}
