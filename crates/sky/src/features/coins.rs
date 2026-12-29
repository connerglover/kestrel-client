//! Coins and everything else the player picks up, by the hour and by where it was.
use super::pre::*;

#[derive(Default)]
pub struct Coins {
    last: f64,
    /// When something was bought, sold or put away.
    trade: f64,
}
impl Coins {
    /// Add to what this island brought.
    fn by(&mut self, c: &mut Ctx, coins: f64) {
        let island = c.seen.island().to_string();
        if island.is_empty() {
            return;
        }
        let passed = c.now - std::mem::replace(&mut self.last, c.now);
        let passed = if (0. ..60.).contains(&passed) {
            passed
        } else {
            0.
        };
        let one = c
            .room("by")
            .entry(island)
            .or_insert_with(|| json!([0., 0.]));
        let of = |i: usize| one[i].as_f64().unwrap_or(0.);
        *one = json!([of(0) + coins, of(1) + passed]);
    }
}
impl Feature for Coins {
    fn id(&self) -> &'static str {
        "sky_coins"
    }
    fn hear(&mut self, c: &mut Ctx, event: &Event) {
        // The auction house, the bazaar and the bank only move coins around.
        let trades = self.trade > 0. && c.now - self.trade < 3.;
        match event {
            Event::Gained(id, n) if !trades => {
                c.count(id, *n);
                let worth = c.worth(id).unwrap_or(0.) * *n as f64;
                self.by(c, worth);
            }
            Event::Coins(n) if !trades && *n > 0. && c.seen.menu.is_none() => {
                c.coins(*n);
                self.by(c, *n);
            }
            _ => {}
        }
    }
    fn chat(&mut self, c: &mut Ctx, text: &str) {
        let trade = [
            "[Bazaar]",
            "You purchased ",
            "You sold ",
            "You bought ",
            "Deposited ",
            "Withdrew ",
            "You have deposited",
            "You have withdrawn",
            "You claimed ",
            "You collected ",
        ];
        if trade.iter().any(|t| text.starts_with(t)) {
            self.trade = c.now;
        }
        if let Some(l) = like(text, "Your * Dice rolled a *! *") {
            c.times(&format!("{} Dice, {}", l[0], l[1]));
        }
        if let Some(l) = like(text, "*GIFT! *!*") {
            c.times(&format!("Gift: {}", l[1]));
        }
    }
    fn tick(&mut self, c: &mut Ctx) {
        // Buying takes a menu, and what it brings comes when the menu closes.
        if let Some(menu) = &c.seen.menu
            && [
                "Bazaar",
                "BIN Auction View",
                "Auction View",
                "You  ",
                "Your Bids",
            ]
            .iter()
            .any(|t| menu.title.contains(t))
        {
            self.trade = c.now;
        }
    }
    fn rows(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        if c.on("profit") {
            c.tally_rows(out);
        }
    }
    fn screen(&mut self, c: &mut Ctx, out: &mut Vec<Row>) {
        c.tally_screen(out);
        let by = c.room("by").clone();
        if !by.is_empty() {
            head(out, &["Island", "Time", "In an hour"]);
        }
        for (island, one) in &by {
            let [coins, seconds] = [0, 1].map(|i| one[i].as_f64().unwrap_or(0.));
            if seconds > 60. {
                cells(
                    out,
                    None,
                    vec![
                        island.clone(),
                        span(seconds),
                        short(coins / seconds * 3600.),
                    ],
                );
            }
        }
    }
    fn press(&mut self, c: &mut Ctx, button: &str, _: &str) {
        if c.tally_press(button) {
            c.room("by").clear();
        }
    }
}
