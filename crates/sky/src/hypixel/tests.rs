//! All of it with made-up text in the shape that Hypixel's has.
use super::*;

fn lines(all: &[&str]) -> Vec<String> {
    all.iter().map(|l| (*l).into()).collect()
}
fn hypixel(folder: &Path) -> Hypixel {
    let mut h = Hypixel::new(folder);
    let all = ["pages", "layouts", "short", "ends"].map(|n| (n.to_string(), json!(true)));
    h.choose(Some(&all.into_iter().collect()));
    h.player("Robin");
    h
}
const BED: &[&str] = &[
    "12/30/26  m12A",
    " ",
    "Diamond II in 1:24",
    "  ",
    "R Red: ✓ YOU",
    "B Blue: ✓",
    "G Green: 2",
    "Y Yellow: ✗",
    "   ",
    "Kills: 4",
    "Final Kills: 2",
    "Beds Broken: 1",
    "Something new: 7",
    "www.hypixel.net",
];
fn rows(all: &[&str]) -> Value {
    all.iter()
        .map(|l| json!({"runs": [{"text": l, "color": "#ffffff"}]}))
        .collect()
}
fn tab() -> Vec<String> {
    lines(&["[MVP+] Robin", "Wren", "Finch", "Owl"])
}

#[test]
fn bed_wars_becomes_a_layout() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = hypixel(dir.path());
    let bag = vec![Carried::new("iron_ingot", "Iron Ingot", 46)];
    h.see("§e§lBED WARS", &lines(BED), &tab(), bag);
    let hud = h.hud(&rows(BED)).unwrap();
    assert_eq!(hud["kind"], "bedwars");
    assert_eq!(hud["teams"].as_array().unwrap().len(), 4);
    assert_eq!(hud["teams"][0]["own"], true);
    assert_eq!(
        (&hud["teams"][2]["left"], &hud["teams"][3]["left"]),
        (&json!(2), &json!(0))
    );
    assert_eq!(hud["next"]["text"], "Diamonds come faster in 1:24");
    assert_eq!(hud["tally"], "4 kills, 2 final, 1 bed");
    assert_eq!(hud["have"][0]["count"], 46);
    // A line that the layout doesn't know isn't lost.
    let left = hud["lines"].as_array().unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["runs"][0]["text"], "Something new: 7");
}
#[test]
fn a_game_ends_with_what_it_brought() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = hypixel(dir.path());
    h.tick(100.);
    h.see("BED WARS", &lines(BED), &tab(), Vec::new());
    let runs = json!([]);
    assert!(h.hear("Robin was knocked into the void by Wren.", &runs, &[]));
    assert!(h.hear(
        "Finch was hit off by a love bomb from Robin. FINAL KILL!",
        &runs,
        &[]
    ));
    assert!(!h.hear("Robin purchased Reinforced Armor I", &runs, &[]));
    assert!(!h.hear("Wren purchased Reinforced Armor II", &runs, &[]));
    assert!(!h.hear("Protect your bed and destroy the enemy beds.", &runs, &[]));
    let hud = h.hud(&rows(BED)).unwrap();
    assert_eq!(hud["bought"], json!(["Reinforced Armor II"]));
    assert_eq!(hud["feed"].as_array().unwrap().len(), 2);
    h.hear("+9 coins! (Kill)", &runs, &[]);
    h.tick(972.);
    // The first reward is heard before the title.
    h.hear("+185 Bed Wars Experience", &runs, &[]);
    h.title("§6§lVICTORY!");
    h.title("§e§lVICTORY!");
    assert!(!h.ends());
    h.hear("+312 coins! (Win)", &runs, &[]);
    h.hear(
        "Want to play again? CLICK HERE!",
        &runs,
        &["/play bedwars_four_four".into()],
    );
    h.tick(975.);
    assert!(h.ends() && !h.ends());
    let end = &h.data()["end"];
    assert_eq!((&end["won"], &end["time"]), (&json!(true), &json!("14:32")));
    assert_eq!(end["counts"][3], json!({"count": 1, "name": "Deaths"}));
    assert_eq!(
        end["earned"],
        json!(["+185 Bed Wars experience", "+312 coins"])
    );
    h.press("play", "bedwars_four_four");
    assert_eq!(h.say().unwrap(), "/play bedwars_four_four");
    assert!(h.data()["end"].is_null() && h.say().is_none());
}
#[test]
fn other_places_and_games_keep_their_scoreboard() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = hypixel(dir.path());
    let other = ["Role: Innocent", "Time Left: 3:12", "www.hypixel.net"];
    h.see("MURDER MYSTERY", &lines(&other), &tab(), Vec::new());
    assert!(h.on() && h.hud(&rows(&other)).is_none());
    // A game with this name somewhere else is none of Kestrel's business.
    h.see("BED WARS", &lines(&BED[..13]), &tab(), Vec::new());
    assert!(!h.on() && h.data().is_null());
    h.see("SKYBLOCK", &lines(&["www.hypixel.net"]), &tab(), Vec::new());
    assert!(h.hud(&json!([])).is_none());
}
#[test]
fn lobbies_waiting_skywars_and_duels_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = hypixel(dir.path());
    let keys = vec![Carried::new("compass", "§aGame Menu §7(Right Click)", 1)];
    let mut see = |title: &str, all: &[&str]| {
        h.see(title, &lines(all), &tab(), keys.clone());
        h.hud(&rows(all)).unwrap()
    };
    let hud = see(
        "HYPIXEL",
        &[
            "Rank: MVP+",
            "Hypixel Level: 84",
            "Lobby: 7",
            "www.hypixel.net",
        ],
    );
    assert_eq!(
        (&hud["title"], &hud["facts"][1]["value"]),
        (&json!("Main lobby 7"), &json!("84"))
    );
    assert_eq!(hud["keys"], json!([{"key": 1, "name": "Games"}]));
    assert_eq!(hud["lines"], json!([]));
    let hud = see(
        "BED WARS",
        &["Your Level: 112✫", "Total Wins: 438", "www.hypixel.net"],
    );
    assert_eq!(
        (&hud["kind"], &hud["title"]),
        (&json!("lobby"), &json!("Bed Wars lobby"))
    );
    let wait = [
        "Map: Lotus",
        "Players: 9/16",
        "",
        "Starting in 0:14s",
        "",
        "Mode: 4v4v4v4",
        "www.hypixel.net",
    ];
    let hud = see("BED WARS", &wait);
    assert_eq!(hud["title"], "Bed Wars, 4v4v4v4");
    assert_eq!(hud["note"], "Starts in 0:14 with 9 of 16 players.");
    let sky = [
        "Next Event:",
        "Refill 0:48",
        "",
        "Players left: 7",
        "",
        "Kills: 3",
        "www.hypixel.net",
    ];
    let hud = see("SKYWARS", &sky);
    assert_eq!(
        (&hud["left"], &hud["next"]["text"]),
        (&json!(7), &json!("Chests fill again in 0:48"))
    );
    assert_eq!(
        h.data()["games"][0]["facts"][1],
        json!({"name": "Wins", "value": "438"})
    );

    let ball = |n: usize| "⬤".repeat(n);
    let all = [
        "Time Left: 11:42",
        "",
        "Opponent:",
        "[VIP] Wren",
        "",
        "[R] ⬤⬤⬤⬤⬤",
        "www.hypixel.net",
    ];
    let mut colored = rows(&all);
    colored[5]["runs"] = json!([{"text": "[R] ", "color": "#ff5555"}, {"text": ball(3), "color": "#ff5555"}, {"text": ball(2), "color": "#a9b8c5"}]);
    h.see("THE BRIDGE DUEL", &lines(&all), &tab(), Vec::new());
    let hud = h.hud(&colored).unwrap();
    assert_eq!(
        hud["goals"],
        json!([{"count": 3, "of": 5, "color": "#ff5555"}])
    );
    assert_eq!(
        (&hud["foe"], &hud["lines"]),
        (&json!("[VIP] Wren"), &json!([]))
    );
}
#[test]
fn the_party_follows_the_messages() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = hypixel(dir.path());
    h.see("HYPIXEL", &lines(&["www.hypixel.net"]), &tab(), Vec::new());
    let mut say = |text: &str| h.hear(text, &json!([]), &[]);
    say("[VIP] Wren joined the party.");
    say("[MVP+] Finch joined the party.");
    say("The party was transferred to [VIP] Wren by Robin");
    say("Finch has left the party.");
    say("[MVP++] Owl has invited you to join their party!\nYou have 60 seconds to accept.");
    say(
        "----\n Friends (Page 1 of 1)\nOwl is in a Bed Wars Lobby\nHeron is currently offline\n----",
    );
    let data = h.data();
    assert_eq!(
        data["party"],
        json!([{"name": "Robin", "lead": false, "own": true}, {"name": "Wren", "lead": true, "own": false}])
    );
    assert_eq!(
        data["friends"],
        json!([{"name": "Owl", "place": "Bed Wars Lobby", "with": false}])
    );
    assert_eq!(data["asks"], json!([{"name": "Owl", "party": true}]));
    // Only names get into a command.
    h.press("invite", "Owl; /p leave");
    h.press("play", "x y");
    assert_eq!(h.say(), None);
    h.press("join", "Owl");
    assert_eq!(h.say().unwrap(), "/party accept Owl");
    assert_eq!(h.data()["asks"], json!([]));
    h.hear("You left the party.", &json!([]), &[]);
    assert_eq!(h.data()["party"], json!([]));
}
