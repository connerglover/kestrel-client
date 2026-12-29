//! Search the auction house, and see at once what sold.
use super::pre::*;
use crate::prices::Sale;

#[derive(Default)]
pub struct Auctions {
    typed: String,
    found: Vec<(String, String)>,
    count: usize,
}
/// What someone looks for: words of the name, and things like `<10m`, `5*`, `lvl100` or `epic`.
#[derive(Debug, Default, PartialEq)]
struct Look {
    words: Vec<String>,
    most: Option<f64>,
    least: Option<f64>,
    stars: i32,
    level: i32,
    rarity: String,
}
fn look(text: &str) -> Look {
    let mut all = Look::default();
    for word in text.to_lowercase().split_whitespace() {
        let price = |sign| super::items::sum(word.strip_prefix(sign)?);
        let number = |cut: &str| word.replace(cut, "").parse::<i32>().ok();
        if let Some(n) = price('<') {
            all.most = Some(n);
        } else if let Some(n) = price('>') {
            all.least = Some(n);
        } else if let Some(n) = number("*").filter(|_| word.contains('*')) {
            all.stars = n;
        } else if let Some(n) = number("lvl").filter(|_| word.starts_with("lvl")) {
            all.level = n;
        } else if crate::thing::RARITIES
            .iter()
            .any(|r| r.eq_ignore_ascii_case(word))
        {
            all.rarity = word.to_uppercase();
        } else {
            all.words.push(word.into());
        }
    }
    all
}
impl Look {
    fn fits(&self, s: &Sale) -> bool {
        let name = s.name.to_lowercase();
        self.words.iter().all(|w| name.contains(w.as_str()))
            && self.most.is_none_or(|n| s.price <= n)
            && self.least.is_none_or(|n| s.price >= n)
            && s.stars >= self.stars
            && s.level >= self.level
            && (self.rarity.is_empty() || s.rarity.eq_ignore_ascii_case(&self.rarity))
    }
}
/// The price in a line of an auction.
fn price(t: &Thing) -> Option<(f64, bool)> {
    let bin = t.line("Buy it now: ");
    let one = bin.or(t.line("Starting bid: ")).or(t.line("Top bid: "))?;
    Some((text::num(one.trim_end_matches(" coins"))?, bin.is_some()))
}
impl Feature for Auctions {
    fn id(&self) -> &'static str {
        "sky_auctions"
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        if is(text, "[Auction] *outbid you by*") && c.on("outbid") {
            c.alert("Someone bid more than you", WARN);
        }
        if let Some(l) = like(text, "[Auction] * bought * for * coins*").filter(|_| c.on("sold")) {
            c.alert(
                format!("{} sold for {}", l[1], short(text::num(l[2]).unwrap_or(0.))),
                GOOD,
            );
        }
    }
    fn menu(&mut self, c: &mut Ctx, menu: &Menu) {
        let title = &*menu.title;
        if !(title.starts_with("Auctions")
            || title == "Manage Auctions"
            || title.starts_with("Create "))
        {
            return;
        }
        for (i, t) in menu.all() {
            let own = title == "Manage Auctions";
            if c.on("colors") && own {
                let color =
                    if t.has("Status: Sold!") || t.has("Status: Ended!") && t.has("Top bid:") {
                        Some(GOOD)
                    } else if t.has("Status: Expired!") {
                        Some(BAD)
                    } else {
                        None
                    };
                if let Some(color) = color {
                    c.paint(MENU + i, color);
                }
            }
            let Some(((cost, bin), low)) = price(t).zip(c.prices.low(&t.id())) else {
                continue;
            };
            if own && c.on("under") && bin && !t.has("Status: Sold!") && low < cost {
                c.paint(MENU + i, WARN);
            } else if !own && c.on("cheap") {
                // What is in it counts too, so this compares with all of its parts.
                let worth = crate::value::whole(t, c.facts, c.prices).max(low);
                if cost < worth * 0.9 {
                    c.paint(MENU + i, GOOD);
                }
            }
        }
        // The item that is about to be sold.
        if title.starts_with("Create ")
            && let Some(t) = menu.at(13).filter(|t| !t.id().is_empty())
            && let Some(low) = c.prices.low(&t.id())
            && c.hit("copy")
        {
            let one = (low - 1.).max(1.);
            c.copy(format!("{one:.0}"));
            c.say(format!(
                "Copied {}, which is one coin below the lowest auction.",
                long(one)
            ));
        }
    }
    fn tip(&mut self, c: &mut Ctx, t: &Thing, out: &mut Vec<Line>) {
        let Some((cost, _)) = price(t).filter(|_| c.on("points")) else {
            return;
        };
        // Coins for a point of magical power tell which accessory is cheap.
        let power = match t.rarity() {
            Some(0 | 7) => 3.,
            Some(1 | 8) => 5.,
            Some(2) => 8.,
            Some(3) => 12.,
            Some(4) => 16.,
            Some(5) => 22.,
            _ => return,
        };
        if t.sort().contains("ACCESSORY") || t.sort().contains("HATCESSORY") {
            out.push(Line {
                label: "For a point of power".into(),
                value: short(cost / power),
                color: WARN,
            });
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        let Some(menu) = c
            .seen
            .menu
            .as_ref()
            .filter(|m| m.title == "Manage Auctions" && c.on("total"))
        else {
            return;
        };
        let (mut sold, mut open) = (0., 0.);
        for (n, t) in menu.all().filter_map(|(_, t)| Some((price(t)?.0, t))) {
            if t.has("Status: Sold!") || t.has("Status: Ended!") {
                sold += n;
            } else if !t.has("Status: Expired!") {
                open += n;
            }
        }
        row(out, "To collect", short(sold));
        row(out, "Still for sale", short(open));
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        field(out, "Name, <10m, 5*, lvl100, epic", "Search");
        if c.prices.sales.is_empty() {
            nothing(out, "The list of auctions is still on its way.");
            return;
        }
        if self.typed.is_empty() {
            nothing(out, "It has everything that can be bought at once.");
            return;
        }
        if self.found.is_empty() {
            nothing(out, "Nothing like that is for sale.");
        } else {
            row(out, "Found", long(self.count as f64));
            row(
                out,
                "The list is from",
                format!("{} ago", span(c.seen.clock - c.prices.sales_at)),
            );
            button(out, "Get a new list");
        }
        for (name, _) in &self.found {
            button(out, name);
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, typed: &str) {
        if button == "Search" {
            self.typed = typed.trim().into();
            let look = look(typed);
            let mut all: Vec<&Sale> = c.prices.sales.iter().filter(|s| look.fits(s)).collect();
            all.sort_by(|a, b| a.price.total_cmp(&b.price));
            self.count = all.len();
            self.found.clear();
            for s in all.into_iter().take(40) {
                let stars = "✪".repeat(s.stars.clamp(0, 10) as usize);
                let mut name = format!(
                    "{} for {}",
                    s.name.trim_end_matches('✪').trim(),
                    short(s.price)
                );
                if !stars.is_empty() && !s.name.contains('✪') {
                    name = format!("{} {stars} for {}", s.name, short(s.price));
                }
                // Buttons are told apart by what stands on them.
                let same = self.found.iter().filter(|f| f.0.starts_with(&name)).count();
                if same > 0 {
                    name = format!("{name}, number {}", same + 1);
                }
                self.found.push((name, s.uuid.clone()));
            }
        } else if button == "Get a new list" {
            c.net.sales_now(c.now);
        } else if let Some(one) = self.found.iter().find(|f| f.0 == button) {
            c.run(format!("/viewauction {}", one.1));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;

    #[test]
    fn auctions_are_found_by_more_than_their_name() {
        let mut t = Try::new(&["sky_auctions"]);
        let sale = |name: &str, price, stars, uuid: &str| Sale {
            name: name.into(),
            price,
            stars,
            uuid: uuid.into(),
            rarity: "LEGENDARY".into(),
            ..Sale::default()
        };
        t.sky.prices.sales = vec![
            sale("Hyperion", 9e8, 5, "a"),
            sale("Heroic Hyperion", 8e8, 0, "b"),
            sale("Hyperion", 7e8, 5, "c"),
        ];
        t.sky.show("sky_auctions");
        t.sky
            .press("sky_auctions", "Search", "hyperion 5* <800m legendary");
        assert!(
            t.tick()
                .screen("sky_auctions")
                .contains(&"Hyperion ✪✪✪✪✪ for 700.00M".into()),
            "{:?}",
            t.screen("sky_auctions")
        );
        t.sky
            .press("sky_auctions", "Hyperion ✪✪✪✪✪ for 700.00M", "");
        assert_eq!(t.sky.shown().commands, ["/viewauction c"]);
    }
}
