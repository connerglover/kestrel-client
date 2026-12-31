//! The games that Kestrel has a page for. Everything else in Hypixel's own menu stays reachable
//! there as it is.

pub struct Game {
    pub id: &'static str,
    pub name: &'static str,
    /// As the server's menu and the scoreboard have it.
    pub also: &'static [&'static str],
    pub note: &'static str,
    /// Their names, and what `/play` calls them.
    pub modes: &'static [(&'static str, &'static str)],
}
pub const GAMES: &[Game] = &[
    Game {
        id: "bedwars",
        name: "Bed Wars",
        also: &["BED WARS"],
        note: "Guard your bed, break theirs",
        modes: &[
            ("Solo", "bedwars_eight_one"),
            ("Doubles", "bedwars_eight_two"),
            ("3v3v3v3", "bedwars_four_three"),
            ("4v4v4v4", "bedwars_four_four"),
        ],
    },
    Game {
        id: "skywars",
        name: "SkyWars",
        also: &["SKYWARS"],
        note: "Loot the islands, be the last one",
        modes: &[
            ("Solo normal", "solo_normal"),
            ("Solo insane", "solo_insane"),
            ("Doubles normal", "teams_normal"),
            ("Doubles insane", "teams_insane"),
        ],
    },
    Game {
        id: "duels",
        name: "Duels",
        also: &["DUELS", "DUEL"],
        note: "One against one, in many ways",
        modes: &[
            ("Bridge", "duels_bridge_duel"),
            ("Classic", "duels_classic_duel"),
            ("UHC", "duels_uhc_duel"),
            ("Sumo", "duels_sumo_duel"),
            ("OP", "duels_op_duel"),
        ],
    },
    Game {
        id: "skyblock",
        name: "SkyBlock",
        also: &["SKYBLOCK"],
        note: "Your own island, farms, bosses and trade",
        modes: &[("Join", "skyblock")],
    },
    Game {
        id: "murder",
        name: "Murder Mystery",
        also: &["MURDER MYSTERY"],
        note: "Find out who did it",
        modes: &[
            ("Classic", "murder_classic"),
            ("Double up", "murder_double_up"),
            ("Assassins", "murder_assassins"),
        ],
    },
    Game {
        id: "build",
        name: "Build Battle",
        also: &["BUILD BATTLE"],
        note: "Build to a theme, then vote",
        modes: &[
            ("Solo", "build_battle_solo_normal"),
            ("Teams", "build_battle_teams_normal"),
            ("Guess the build", "build_battle_guess_the_build"),
        ],
    },
    Game {
        id: "arcade",
        name: "Arcade",
        also: &["ARCADE GAMES", "ARCADE"],
        note: "Many small games in one place",
        modes: &[
            ("Party Games", "arcade_party_games_1"),
            ("Zombies", "arcade_zombies_dead_end"),
            ("Mini Walls", "arcade_mini_walls"),
            ("Hole in the Wall", "arcade_hole_in_the_wall"),
        ],
    },
    Game {
        id: "pit",
        name: "The Pit",
        also: &["THE HYPIXEL PIT", "THE PIT", "PIT"],
        note: "Drop in and fight",
        modes: &[("Join", "pit")],
    },
];
pub fn named(text: &str) -> Option<&'static Game> {
    let text = text.trim().to_uppercase();
    GAMES.iter().find(|g| g.also.contains(&&*text))
}
pub fn by_id(id: &str) -> Option<&'static Game> {
    GAMES.iter().find(|g| g.id == id)
}
/// The game and the name of a mode, by what `/play` calls it.
pub fn mode(id: &str) -> Option<(&'static Game, &'static str)> {
    let one = |g: &'static Game| Some((g, g.modes.iter().find(|m| m.1 == id)?.0));
    GAMES.iter().find_map(one)
}

/// The teams of Bed Wars with their color.
pub const TEAMS: [(&str, &str); 8] = [
    ("Red", "#ff5555"),
    ("Blue", "#6f8cff"),
    ("Green", "#55ff55"),
    ("Yellow", "#ffff55"),
    ("Aqua", "#55ffff"),
    ("White", "#ffffff"),
    ("Pink", "#ff8cf0"),
    ("Gray", "#9a9da1"),
];
