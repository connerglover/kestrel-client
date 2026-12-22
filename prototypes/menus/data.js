// What the menus show. The game will provide the same kinds of lists.
const slider = (id, label, min, max, step, value, unit = "", more = {}) => ({ id, label, kind: "slider", min, max, step, default: value, unit, ...more });
const toggle = (id, label, value, note = "", more = {}) => ({ id, label, kind: "toggle", default: value, note, ...more });
const choice = (id, label, choices, value, note = "", more = {}) => ({ id, label, kind: "choice", choices, default: value, note, ...more });

const LOOKS = [
  ["original", "Original", "As Minecraft draws it"], ["potato", "Potato", "For slow computers"],
  ["competitive", "Competitive", "Fullbright, for PvP"], ["balanced", "Balanced", "Real light, familiar look"],
  ["cinematic", "Cinematic", "Soft shadows, hazy air"], ["photoreal", "Photoreal", "For strong graphics cards"],
];
const UNITS = { fov: "°", hand_fov: "°", scale: "%", bobbing: "%", distance: " blocks", shoulder: " blocks", shadow_range: " blocks" };

const DISPLAY = [
  { title: "", controls: [
    toggle("fullscreen", "Fullscreen", false),
    toggle("vsync", "Match the display's refresh rate", true, "Prevents tearing. Turn it off for the least mouse delay."),
    slider("max_fps", "Frame rate limit", 30, 260, 10, 260, " FPS", { top: "No limit" }),
    slider("view", "Render distance", 2, 32, 1, 12, " chunks"),
    choice("gui", "Menu and HUD size", ["Auto", "Small", "Normal", "Large"], "Auto"),
    choice("particles", "Particles", ["Minimal", "Fewer", "All"], "All"),
    slider("mip", "Distant texture smoothing", 0, 4, 1, 4, "", { zero: "Off" }),
    toggle("alt_blocks", "Vary repeated blocks", true, "Turns some grass and stone so they look less tiled."),
  ] },
  { title: "Only with the Original look", controls: [
    choice("graphics", "Graphics", ["Fast", "Fancy"], "Fancy"),
    choice("smooth", "Smooth lighting", ["Off", "Some", "Full"], "Full"),
    slider("bright", "Brightness", 0, 100, 1, 50, "%"),
    choice("old_clouds", "Clouds", ["Off", "Fast", "Fancy"], "Fancy"),
    toggle("entity_shadows", "Round shadows under creatures", true),
    toggle("anaglyph", "3D for red and blue glasses", false),
  ] },
];
const SOUND = [{ title: "", controls: [
  slider("s_master", "All sounds", 0, 100, 1, 80, "%", { zero: "Off" }),
] }, { title: "Mix", controls: [
  slider("s_music", "Music", 0, 100, 1, 40, "%", { zero: "Off" }), slider("s_records", "Jukeboxes and note blocks", 0, 100, 1, 100, "%", { zero: "Off" }),
  slider("s_weather", "Weather", 0, 100, 1, 60, "%", { zero: "Off" }), slider("s_blocks", "Blocks", 0, 100, 1, 100, "%", { zero: "Off" }),
  slider("s_hostile", "Hostile creatures", 0, 100, 1, 100, "%", { zero: "Off" }), slider("s_friendly", "Friendly creatures", 0, 100, 1, 100, "%", { zero: "Off" }),
  slider("s_players", "Players", 0, 100, 1, 100, "%", { zero: "Off" }), slider("s_ambient", "Caves and surroundings", 0, 100, 1, 100, "%", { zero: "Off" }),
] }];
const CHAT = [{ title: "", controls: [
  choice("chat_show", "Messages", ["All", "Commands only", "Hidden"], "All"),
  slider("chat_scale", "Text size", 50, 100, 5, 100, "%"), slider("chat_opacity", "Background", 0, 100, 5, 60, "%", { zero: "None" }),
  slider("chat_width", "Width", 40, 320, 10, 320, " px"),
  slider("chat_closed", "Height while playing", 20, 180, 10, 90, " px"), slider("chat_open", "Height while typing", 20, 180, 10, 180, " px"),
  toggle("chat_colors", "Colored text", true), toggle("chat_links", "Links can be opened", true),
  toggle("chat_ask", "Ask before opening a link", true, "", { when: { id: "chat_links", equals: true } }),
] }];
const GENERAL = [{ title: "Menus", controls: [
  toggle("calm", "Reduce motion", false, "Menus appear without sliding or bouncing."),
  choice("menu_size", "Text size", ["Normal", "Large"], "Normal"),
  toggle("solid", "Solid menus", false, "Replaces the glass with a plain background that's easier to read."),
] }, { title: "Game", controls: [
  toggle("debug_less", "Shorter F3 screen", false, "Hides coordinates, for streaming and recording."),
  toggle("unicode", "Unicode font everywhere", false), toggle("touch", "Touchscreen", false),
] }];
const MOUSE = [{ title: "Mouse", controls: [
  slider("sensitivity", "Sensitivity", 0, 200, 1, 100, "%"), toggle("invert", "Invert vertical look", false),
] }];
const SKIN = [toggle("sk_cape", "Cape", true), toggle("sk_hat", "Hat", true), toggle("sk_jacket", "Jacket", true),
  toggle("sk_la", "Left sleeve", true), toggle("sk_ra", "Right sleeve", true), toggle("sk_ll", "Left trouser leg", true), toggle("sk_rl", "Right trouser leg", true)];

const KEYS = [
  ["Moving", [["Walk forward", "W"], ["Walk left", "A"], ["Walk back", "S"], ["Walk right", "D"], ["Jump", "Space"], ["Sneak", "Left Shift"], ["Sprint", "Left Ctrl"]]],
  ["Playing", [["Attack or break", "Left click"], ["Use or place", "Right click"], ["Pick block", "Middle click"], ["Drop item", "Q"], ["Inventory", "E"]]],
  ["Hotbar", [1, 2, 3, 4, 5, 6, 7, 8, 9].map(n => ["Slot " + n, String(n)])],
  ["Talking", [["Chat", "T"], ["Command", "/"], ["Player list", "Tab"]]],
  ["View", [["Change camera", "F5"], ["Smooth camera", ""], ["Fullscreen", "F11"], ["Highlight players", ""], ["Screenshot", "F2"]]],
  ["Kestrel", [["Open these settings", "Right Shift"], ["Arrange the HUD", ""]]],
];

const HUD = [
  // id, name, note, on, default place [horizontal, vertical, x, y] from that edge
  ["hotbar", "Hotbar", "", true, ["center", "bottom", 0, 14]],
  ["vitals", "Health, hunger and level", "", true, ["center", "bottom", 0, 72]],
  ["chat", "Chat", "", true, ["left", "bottom", 14, 104]],
  ["board", "Scoreboard", "Shown when a server uses it", true, ["right", "middle", 12, 0]],
  ["boss", "Boss health", "Shown during a fight", true, ["center", "top", 0, 14]],
  ["effects", "Potion effects", "", true, ["right", "top", 12, 12]],
  ["fps", "FPS", "From the FPS plugin", true, ["left", "top", 12, 12]],
  ["keys", "Keystrokes", "From the Keystrokes plugin", true, ["left", "top", 12, 48]],
];
const PLUGINS = [
  ["fps", "FPS", "Shows how many frames are drawn each second.", [choice("fps_style", "Style", ["Plate", "Text only"], "Plate")]],
  ["keys", "Keystrokes", "Shows the movement keys as you press them.", [toggle("keys_space", "Show the space bar", true)]],
];
const LANGUAGES = ["English (US)", "English (UK)", "Deutsch", "Español", "Français", "Italiano", "Nederlands", "Polski", "Português (Brasil)", "Svenska", "Türkçe", "Русский", "Українська", "日本語", "한국어", "简体中文"];

const TYPES = [
  ["default", "Default", "forest", "Normal terrain"], ["flat", "Superflat", "flat", "Even layers, good for building"],
  ["large", "Large biomes", "large", "Every landscape is 16 times bigger"], ["amplified", "Amplified", "cliffs", "Huge mountains. Needs a fast computer"],
  ["custom", "Customized", "dome", "Set the terrain yourself"],
];
const MODES = [
  ["Survival", "Gather, craft and stay alive"], ["Creative", "Fly and build with every block"], ["Hardcore", "Survival on Hard, with one life"],
];
const FLATS = {
  "Classic flat": [["grass", "Grass", 1], ["dirt", "Dirt", 2], ["bedrock", "Bedrock", 1]],
  "Tunnelers' dream": [["grass", "Grass", 1], ["dirt", "Dirt", 5], ["stone", "Stone", 230], ["bedrock", "Bedrock", 1]],
  "Water world": [["water", "Water", 90], ["sand", "Sand", 5], ["dirt", "Dirt", 5], ["stone", "Stone", 5], ["bedrock", "Bedrock", 1]],
  "Overworld": [["grass", "Grass", 1], ["dirt", "Dirt", 3], ["stone", "Stone", 59], ["bedrock", "Bedrock", 1]],
  "Snowy kingdom": [["snow", "Snow", 1], ["grass", "Grass", 1], ["dirt", "Dirt", 3], ["stone", "Stone", 59], ["bedrock", "Bedrock", 1]],
  "Bottomless pit": [["grass", "Grass", 1], ["dirt", "Dirt", 3], ["stone", "Cobblestone", 2]],
  "Desert": [["sand", "Sand", 8], ["sandstone", "Sandstone", 52], ["stone", "Stone", 3], ["bedrock", "Bedrock", 1]],
  "Redstone ready": [["sandstone", "Sandstone", 52], ["stone", "Stone", 3], ["bedrock", "Bedrock", 1]],
};
const EARTH = { grass: "#6da24a", dirt: "#7d5a3f", stone: "#7f8288", bedrock: "#3c3d42", water: "#3f6fd1", sand: "#ddd09a", sandstone: "#cdbd84", snow: "#eef4f7" };
const CUSTOM = [slider("c_sea", "Sea level", 1, 255, 1, 63), slider("c_biome", "Biome size", 1, 8, 1, 4), slider("c_river", "River size", 1, 5, 1, 4),
  slider("c_height", "Terrain height", 0, 100, 1, 50, "%"), toggle("c_caves", "Caves", true), toggle("c_ravines", "Ravines", true),
  toggle("c_villages", "Villages", true), toggle("c_strong", "Strongholds", true), toggle("c_temples", "Temples", true), toggle("c_mines", "Mineshafts", true),
  toggle("c_dungeons", "Dungeons", true), toggle("c_lava", "Lava lakes", true)];
const RULES = [toggle("r_keep", "Keep items after dying", false), toggle("r_day", "Time passes", true), toggle("r_mobs", "Creatures appear", true),
  toggle("r_grief", "Creatures can change blocks", true), toggle("r_fire", "Fire spreads", true), toggle("r_heal", "Health comes back over time", true)];

const worlds = [
  { id: 1, name: "First light", mode: "Survival", level: "Normal", when: "Today, 7:42 PM", size: "84 MB", seed: "12345", type: "Default", image: "hills", cheats: false },
  { id: 2, name: "Skyreach", mode: "Creative", level: "Peaceful", when: "Yesterday, 9:10 PM", size: "212 MB", seed: "777", type: "Amplified", image: "look-photoreal", cheats: true },
  { id: 3, name: "Redstone lab", mode: "Creative", level: "Peaceful", when: "December 14", size: "9 MB", seed: "5", type: "Superflat", image: "flat2", cheats: true },
  { id: 4, name: "One life", mode: "Hardcore", level: "Hard", when: "November 30", size: "41 MB", seed: "-8124406", type: "Default", image: "dome", cheats: false },
];
const servers = [
  { id: 1, name: "Summit", address: "summit.example", note: "Survival with friends", now: 14, max: 60, ping: 24, packs: "Ask" },
  { id: 2, name: "Harbor Games", address: "play.harbor.example", note: "Bed fights, duels and races", now: 3182, max: 10000, ping: 61, packs: "Always" },
  { id: 3, name: "Old build server", address: "10.0.0.12:25570", note: "", off: "Can't reach this server", packs: "Ask" },
];
const packs = [
  { id: 1, name: "Minecraft", note: "The game's own pictures and sounds", on: true, fixed: true, icon: "stone" },
  { id: 2, name: "Clean PvP", note: "Low fire, short swords", on: true, icon: "diamond_sword" },
  { id: 3, name: "Warm Woods", note: "Softer planks and logs", on: false, icon: "log_oak" },
  { id: 4, name: "Future Blocks", note: "Made for a newer Minecraft, so parts may be missing", on: false, icon: "sponge", warn: true },
];

// name, item, description, done
const ACHIEVEMENTS = [
  ["Taking inventory", "book_normal", "Open your inventory", 1], ["Getting wood", "log_oak", "Punch a tree until wood pops out", 1], ["Benchmarking", "crafting_table_front", "Craft a workbench", 1],
  ["Time to mine!", "wood_pickaxe", "Make a pickaxe", 1], ["Hot topic", "furnace_front_off", "Build a furnace", 1], ["Acquire hardware", "iron_ingot", "Smelt an iron ingot", 1],
  ["Time to farm!", "wood_hoe", "Make a hoe", 1], ["Bake bread", "bread", "Turn wheat into bread", 1], ["The lie", "cake", "Bake a cake", 0], ["Getting an upgrade", "stone_pickaxe", "Make a better pickaxe", 1],
  ["Delicious fish", "fish_cod_cooked", "Catch and cook a fish", 0], ["On a rail", "rail_normal", "Travel 1 km from where you started, by minecart", 0], ["Time to strike!", "wood_sword", "Make a sword", 1],
  ["Monster hunter", "bone", "Defeat a monster", 1], ["Cow tipper", "leather", "Get some leather", 1], ["When pigs fly", "saddle", "Fly a pig off a cliff", 0], ["Sniper duel", "bow_standby", "Hit a skeleton from 50 meters away", 0],
  ["Diamonds!", "diamond", "Find diamonds with your iron tools", 1], ["Diamonds to you!", "diamond", "Throw diamonds to another player", 0], ["Into the Nether", "obsidian", "Build a portal to the Nether", 0],
  ["Return to sender", "ghast_tear", "Defeat a ghast with its own fireball", 0], ["Into fire", "blaze_rod", "Take a blaze's rod", 0], ["Local brewery", "potion_bottle_drinkable", "Brew a potion", 0],
  ["The End?", "ender_eye", "Find the End", 0], ["The End.", "end_stone", "Defeat the ender dragon", 0], ["Enchanter", "enchanting_table_side", "Build an enchantment table", 1], ["Overkill", "diamond_sword", "Deal nine hearts of damage in one hit", 0],
  ["Librarian", "bookshelf", "Build bookshelves around an enchantment table", 0], ["Adventuring time", "diamond_boots", "Discover every biome", 0], ["Repopulation", "wheat", "Breed two cows", 1],
  ["The beginning?", "nether_star", "Summon the wither", 0], ["The beginning.", "nether_star", "Defeat the wither", 0], ["Beaconator", "emerald_block", "Build a full beacon", 0], ["Overpowered", "apple_golden", "Make an enchanted golden apple", 0],
];
const STATS = {
  General: [["Time played", "6 h 12 min"], ["Distance walked", "41.3 km"], ["Distance by boat", "2.8 km"], ["Jumps", "9,204"], ["Deaths", "3"], ["Creatures defeated", "218"], ["Damage dealt", "3,410"], ["Fish caught", "0"], ["Animals bred", "11"], ["Times left the game", "19"]],
  Blocks: [["Stone", "4,120 mined"], ["Dirt", "1,388 mined"], ["Oak wood", "612 mined"], ["Coal ore", "241 mined"], ["Iron ore", "96 mined"], ["Diamond ore", "7 mined"]],
  Items: [["Torch", "512 crafted"], ["Iron pickaxe", "4 crafted, 1,022 uses"], ["Bread", "64 crafted, 58 eaten"], ["Diamond sword", "1 crafted, 340 uses"]],
  Creatures: [["Zombie", "88 defeated, killed you once"], ["Skeleton", "61 defeated, killed you twice"], ["Creeper", "29 defeated"], ["Spider", "40 defeated"]],
};
const NAMES = { log_oak: "Oak wood", log_spruce: "Spruce wood", planks_oak: "Oak planks", planks_spruce: "Spruce planks", planks_birch: "Birch planks", torch_on: "Torch", redstone_torch_on: "Redstone torch",
  wool_colored_white: "White wool", wool_colored_red: "Red wool", wool_colored_blue: "Blue wool", crafting_table_front: "Crafting table", furnace_front_off: "Furnace", bow_standby: "Bow", bucket_empty: "Bucket",
  potion_bottle_drinkable: "Potion", potion_bottle_empty: "Glass bottle", dye_powder_blue: "Lapis lazuli", book_enchanted: "Enchanted book", book_normal: "Book", book_writable: "Book and quill", apple_golden: "Golden apple", tnt_side: "TNT", fishing_rod_uncast: "Fishing rod",
  stonebrick: "Stone bricks", brick: "Bricks", sandstone_normal: "Sandstone", quartz_block_side: "Block of quartz", dispenser_front_horizontal: "Dispenser", jukebox_side: "Jukebox", piston_side: "Piston",
  hay_block_side: "Hay bale", pumpkin_side: "Pumpkin", melon_side: "Melon block", enchanting_table_side: "Enchantment table", noteblock: "Note block", rail_normal: "Rail", rail_golden: "Powered rail",
  flower_rose: "Poppy", sapling_oak: "Oak sapling", web: "Cobweb", fish_cod_raw: "Raw fish", fish_cod_cooked: "Cooked fish", beef_cooked: "Steak", beef_raw: "Raw beef", reeds: "Sugar canes", door_wood: "Oak door" };
const itemName = id => NAMES[id] || (/^(wood|gold)_/.test(id) ? id.replace("wood_", "wooden_").replace("gold_", "golden_") : id).replaceAll("_", " ").replace(/^./, c => c.toUpperCase());
