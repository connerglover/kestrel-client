package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Calendar;
import java.util.Collections;
import java.util.Date;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.MultiplayerServerListPinger;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.network.ServerInfo;
import net.minecraft.client.option.GameOptions;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.client.option.ServerList;
import net.minecraft.client.resource.ResourcePackLoader;
import net.minecraft.client.resource.language.I18n;
import net.minecraft.client.resource.language.LanguageDefinition;
import net.minecraft.client.sound.SoundCategory;
import net.minecraft.client.render.entity.PlayerModelPart;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.nbt.NbtIo;
import net.minecraft.world.level.LevelProperties;
import net.minecraft.world.level.storage.LevelSummary;

/** Tells the menu about the game: options, worlds, servers, keys, packs and the open world. */
final class News {
    /** The folder name each sound setting changes. */
    static final Map<String, SoundCategory> SOUNDS = new LinkedHashMap<String, SoundCategory>();
    static final Map<String, PlayerModelPart> SKIN = new LinkedHashMap<String, PlayerModelPart>();
    static final String[][] RULES = {
        {"keepInventory", "Keep items after dying"}, {"doDaylightCycle", "Time passes"},
        {"doMobSpawning", "Creatures appear"}, {"mobGriefing", "Creatures can change blocks"},
        {"doFireTick", "Fire spreads"}, {"naturalRegeneration", "Health comes back over time"},
    };
    static final String[] LEVELS = {"Peaceful", "Easy", "Normal", "Hard"};

    static {
        SOUNDS.put("s_master", SoundCategory.MASTER);
        SOUNDS.put("s_music", SoundCategory.MUSIC);
        SOUNDS.put("s_records", SoundCategory.RECORDS);
        SOUNDS.put("s_weather", SoundCategory.WEATHER);
        SOUNDS.put("s_blocks", SoundCategory.BLOCKS);
        SOUNDS.put("s_hostile", SoundCategory.MOBS);
        SOUNDS.put("s_friendly", SoundCategory.ANIMALS);
        SOUNDS.put("s_players", SoundCategory.PLAYERS);
        SOUNDS.put("s_ambient", SoundCategory.AMBIENT);
        SKIN.put("sk_cape", PlayerModelPart.CAPE);
        SKIN.put("sk_hat", PlayerModelPart.HAT);
        SKIN.put("sk_jacket", PlayerModelPart.JACKET);
        SKIN.put("sk_la", PlayerModelPart.LEFT_SLEEVE);
        SKIN.put("sk_ra", PlayerModelPart.RIGHT_SLEEVE);
        SKIN.put("sk_ll", PlayerModelPart.LEFT_PANTS_LEG);
        SKIN.put("sk_rl", PlayerModelPart.RIGHT_PANTS_LEG);
    }

    /** What to send with the next frame. */
    static JsonObject next = new JsonObject();
    /** Folder sizes, worked out away from the game's thread. */
    private static final Map<String, Long> SIZES = Collections.synchronizedMap(new HashMap<String, Long>());
    static volatile boolean stale;

    private News() {}

    static void say(String text) {
        next.addProperty("say", text);
        next.addProperty("undo", "");
    }

    static File saves() {
        return new File(MinecraftClient.getInstance().runDirectory, "saves");
    }

    static File trash() {
        return new File(MinecraftClient.getInstance().runDirectory, "deleted worlds");
    }

    /** Everything, for when the menu opens. */
    static void all(MinecraftClient client, int kind) {
        next.addProperty("home", kind == MenuScreen.HOME);
        next.addProperty("listening", "");
        options(client);
        keys(client);
        packs(client);
        languages(client);
        if (kind == MenuScreen.HOME) {
            worlds(client);
            servers();
            Stage.forget();
            Skin.start(client);
            Skin.tell();
            Practice.tell(null);
        }
        here(client);
    }

    static void options(MinecraftClient client) {
        GameOptions o = client.options;
        JsonObject all = new JsonObject();
        all.addProperty("fullscreen", o.fullscreen);
        all.addProperty("vsync", o.vsync);
        all.addProperty("invert", o.invertYMouse);
        all.addProperty("sensitivity", o.sensitivity * 2);
        all.addProperty("fov", o.fov);
        all.addProperty("max_fps", o.maxFramerate);
        all.addProperty("view", o.viewDistance);
        all.addProperty("gui", new String[] {"Auto", "Small", "Normal", "Large"}[o.guiScale & 3]);
        all.addProperty("mc_particles", new String[] {"All", "Fewer", "Minimal"}[Math.min(2, Math.max(0, o.particle))]);
        all.addProperty("mip", o.mipmapLevels);
        all.addProperty("alt_blocks", o.alternativeBlocks);
        all.addProperty("graphics", o.fancyGraphics ? "Fancy" : "Fast");
        all.addProperty("smooth", new String[] {"Off", "Some", "Full"}[Math.min(2, Math.max(0, o.ao))]);
        all.addProperty("bright", o.gamma * 100);
        all.addProperty("old_clouds", new String[] {"Off", "Fast", "Fancy"}[Math.min(2, Math.max(0, o.cloudMode))]);
        all.addProperty("entity_shadows", o.entityShadows);
        all.addProperty("mc_fog", World.fog);
        all.addProperty("mc_clear_water", World.clearWater);
        all.addProperty("mc_sky", World.sky);
        all.addProperty("mc_weather", World.weather);
        all.addProperty("mc_vignette", World.vignette);
        all.addProperty("mc_moves", World.moving);
        all.addProperty("mc_connected", Connect.on);
        all.addProperty("mc_leaves", Fixes.leaves);
        all.addProperty("mc_layers", Layers.on);
        for (Map.Entry<String, SoundCategory> s : SOUNDS.entrySet()) {
            all.addProperty(s.getKey(), o.getSoundVolume(s.getValue()) * 100);
        }
        for (Map.Entry<String, PlayerModelPart> s : SKIN.entrySet()) {
            all.addProperty(s.getKey(), o.getEnabledPlayerModelParts().contains(s.getValue()));
        }
        all.addProperty("chat_show", o.chatVisibilityType == PlayerEntity.ChatVisibilityType.FULL ? "All"
                : o.chatVisibilityType == PlayerEntity.ChatVisibilityType.SYSTEM ? "Commands only" : "Hidden");
        all.addProperty("chat_scale", o.chatScale * 100);
        all.addProperty("chat_opacity", o.chatOpacity * 90 + 10);
        all.addProperty("chat_width", o.chatWidth * 280 + 40);
        all.addProperty("chat_closed", o.chatHeightUnfocused * 160 + 20);
        all.addProperty("chat_open", o.chatHeightFocused * 160 + 20);
        all.addProperty("chat_colors", o.chatColor);
        all.addProperty("chat_links", o.chatLink);
        all.addProperty("chat_ask", o.chatLinkPrompt);
        all.addProperty("debug_less", o.reducedDebugInfo);
        all.addProperty("unicode", o.forcesUnicodeFont);
        all.addProperty("touch", o.touchscreen);
        next.add("options", all);
    }

    static String when(long time, boolean clock) {
        Calendar now = Calendar.getInstance();
        Calendar then = Calendar.getInstance();
        then.setTimeInMillis(time);
        String day;
        if (now.get(Calendar.YEAR) != then.get(Calendar.YEAR)) {
            day = new SimpleDateFormat("MMMM d, yyyy", Locale.ENGLISH).format(new Date(time));
        } else if (now.get(Calendar.DAY_OF_YEAR) == then.get(Calendar.DAY_OF_YEAR)) {
            day = "Today";
        } else if (now.get(Calendar.DAY_OF_YEAR) - 1 == then.get(Calendar.DAY_OF_YEAR)) {
            day = "Yesterday";
        } else {
            day = new SimpleDateFormat("MMMM d", Locale.ENGLISH).format(new Date(time));
        }
        return clock ? day + ", " + new SimpleDateFormat("h:mm a", Locale.ENGLISH).format(new Date(time)) : day;
    }

    private static long measure(File file) {
        File[] inside = file.listFiles();
        long total = file.length();
        for (int i = 0; inside != null && i < inside.length; i++) {
            total += measure(inside[i]);
        }
        return total;
    }

    /** The size of a folder, or nothing until it has been counted. */
    private static String size(final File folder) {
        final String key = folder.getPath() + folder.lastModified();
        Long known = SIZES.get(key);
        if (known == null) {
            SIZES.put(key, -1L);
            Requests.away(new Runnable() {
                @Override
                public void run() {
                    SIZES.put(key, measure(folder));
                    stale = true;
                }
            });
            return "";
        }
        return known < 0 ? "" : known < 1 << 20 ? Math.max(1, known >> 10) + " KB" : (known >> 20) + " MB";
    }

    static String mode(String name) {
        return name.isEmpty() ? "" : Character.toUpperCase(name.charAt(0)) + name.substring(1);
    }

    private static String type(String name) {
        return name.equals("flat") ? "Superflat" : name.equals("largeBiomes") ? "Large biomes"
                : name.equals("amplified") ? "Amplified" : name.equals("customized") ? "Customized" : "Default";
    }

    /** Where the player stopped, in worlds and on servers, the last one first. */
    private static final List<Spot> LAST = new ArrayList<Spot>();

    private static final class Spot implements Comparable<Spot> {
        final long time;
        final JsonObject one = new JsonObject();

        Spot(String id, String name, String note, long time, String picture) {
            this.time = time;
            one.addProperty("id", id);
            one.addProperty("name", name);
            one.addProperty("note", note);
            one.addProperty("picture", picture);
        }

        @Override
        public int compareTo(Spot other) {
            return Long.compare(other.time, time);
        }
    }

    static String ago(long time) {
        long minutes = Math.max(0, System.currentTimeMillis() - time) / 60000;
        long hours = minutes / 60;
        return minutes < 2 ? "just now" : minutes < 60 ? minutes + " minutes ago" : hours == 1 ? "an hour ago"
                : hours < 24 ? hours + " hours ago" : hours < 48 ? "yesterday" : hours < 24 * 14 ? hours / 24 + " days ago"
                : "on " + when(time, false);
    }

    /** What the menu says about a place, such as "Survival, day 12". */
    static String about(String id) {
        for (Spot each : LAST) {
            if (each.one.get("id").getAsString().equals(id)) {
                return each.one.get("note").getAsString();
            }
        }
        return "";
    }

    /** The folder and name of the world that was open last, or null. */
    static String[] lastWorld() {
        for (Spot each : LAST) {
            String id = each.one.get("id").getAsString();
            if (id.startsWith("world:")) {
                return new String[] {id.substring(6), each.one.get("name").getAsString()};
            }
        }
        return null;
    }

    /** The place some steps further in the menu's list, and around its end. */
    static String beside(String id, int by) {
        for (int i = 0; i < LAST.size(); i++) {
            if (LAST.get(i).one.get("id").getAsString().equals(id)) {
                id = LAST.get(Math.floorMod(i + by, LAST.size())).one.get("id").getAsString();
                break;
            }
        }
        return id;
    }

    private static void places() {
        for (int i = 0; i < list().size(); i++) {
            ServerInfo server = list().get(i);
            File file = Place.file(server.address);
            if (file.isFile()) {
                LAST.add(new Spot("server:" + server.address, server.name, server.address, file.lastModified(),
                        shot(file)));
            }
        }
        Collections.sort(LAST);
        JsonArray all = new JsonArray();
        for (Spot place : LAST) {
            // Now, since the menu can stay open for long.
            place.one.addProperty("when", "You left " + ago(place.time));
            place.one.addProperty("day", when(place.time, false));
            all.add(place.one);
        }
        next.add("places", all);
        if (!LAST.isEmpty()) {
            Stage.first(LAST.get(0).one.get("id").getAsString());
        }
    }

    /** The picture beside a server's place. */
    private static String shot(File place) {
        File file = new File(place.getPath().replaceAll("dat$", "jpg"));
        return file.isFile() ? file.getPath() + "|" + file.lastModified() : "";
    }

    static String picture(String folder) {
        File file = new File(new File(saves(), folder), Requests.PICTURE);
        return file.isFile() ? file.getPath() + "|" + file.lastModified() : "";
    }

    static void worlds(MinecraftClient client) {
        if (Requests.saving()) {
            stale = true;
            return;
        }
        JsonArray list = new JsonArray();
        LAST.clear();
        String backdrop = "";
        try {
            List<LevelSummary> all = new ArrayList<LevelSummary>(client.getCurrentSave().getLevelList());
            Collections.sort(all);
            for (LevelSummary world : all) {
                String folder = world.getFileName();
                LevelProperties more = client.getCurrentSave().getLevelProperties(folder);
                if (more == null) {
                    continue;
                }
                JsonObject one = new JsonObject();
                String name = world.getDisplayName();
                one.addProperty("id", folder);
                one.addProperty("name", name == null || name.isEmpty() ? folder : name);
                one.addProperty("mode", world.isHardcore() ? "Hardcore" : mode(world.getGameMode().getName()));
                one.addProperty("level", world.isHardcore() ? "Hard"
                        : more.getDifficulty() == null ? "" : LEVELS[more.getDifficulty().getId()]);
                one.addProperty("type", type(more.getGeneratorType().getName()));
                one.addProperty("kind", more.getGeneratorType().getName());
                one.addProperty("code", more.getGeneratorOptions());
                one.addProperty("cheats", world.cheatsEnabled());
                one.addProperty("day", when(world.getLastPlayed(), false));
                one.addProperty("when", when(world.getLastPlayed(), true));
                one.addProperty("size", size(new File(saves(), folder)));
                one.addProperty("seed", String.valueOf(more.getSeed()));
                one.addProperty("star", Homes.star("world:" + folder));
                one.addProperty("played", Homes.played(client, new File(saves(), folder)));
                one.addProperty("newest", list.size() == 0);
                one.addProperty("picture", picture(folder));
                if (backdrop.isEmpty()) {
                    backdrop = picture(folder);
                }
                list.add(one);
                LAST.add(new Spot("world:" + folder, one.get("name").getAsString(), one.get("mode").getAsString()
                        + ", day " + (more.getTime() / 24000 + 1), world.getLastPlayed(), picture(folder)));
            }
            damaged(client, list);
        } catch (Exception problem) {
            Hooks.say("Could not list the worlds. " + problem);
            say("Your worlds couldn't be listed. The game's log says why.");
        }
        next.add("worlds", Homes.sorted(list));
        next.addProperty("backdrop", backdrop);
        places();
        JsonArray gone = new JsonArray();
        File[] folders = trash().listFiles();
        for (int i = 0; folders != null && i < folders.length; i++) {
            if (new File(folders[i], "level.dat").isFile()) {
                int left = Homes.left(folders[i]);
                if (left == 0) {
                    Requests.erase(folders[i], null);
                    continue;
                }
                JsonObject one = new JsonObject();
                one.addProperty("id", folders[i].getName());
                one.addProperty("name", name(folders[i]));
                one.addProperty("size", size(folders[i]));
                one.addProperty("left", left);
                gone.add(one);
            }
        }
        next.add("trash", gone);
    }

    /** Worlds that can't be read. The game's own list leaves them out, as if they were gone. */
    private static void damaged(MinecraftClient client, JsonArray list) {
        File[] all = saves().listFiles();
        for (int i = 0; all != null && i < all.length; i++) {
            if (!new File(all[i], "level.dat").isFile()
                    || client.getCurrentSave().getLevelProperties(all[i].getName()) != null) {
                continue;
            }
            JsonObject one = new JsonObject();
            for (String empty : new String[] {"level", "type", "kind", "code", "seed", "day", "when"}) {
                one.addProperty(empty, "");
            }
            one.addProperty("id", all[i].getName());
            one.addProperty("name", all[i].getName());
            one.addProperty("mode", "Damaged");
            one.addProperty("cheats", false);
            one.addProperty("star", Homes.star("world:" + all[i].getName()));
            one.addProperty("played", "");
            one.addProperty("newest", false);
            one.addProperty("size", size(all[i]));
            one.addProperty("picture", picture(all[i].getName()));
            list.add(one);
        }
    }

    static String name(File world) {
        try {
            InputStream in = new FileInputStream(new File(world, "level.dat"));
            try {
                String name = NbtIo.readCompressed(in).getCompound("Data").getString("LevelName");
                return name.isEmpty() ? world.getName() : name;
            } finally {
                in.close();
            }
        } catch (Exception problem) {
            return world.getName();
        }
    }

    // ---------- Servers ----------

    static ServerList saved;
    static final MultiplayerServerListPinger PINGER = new MultiplayerServerListPinger();
    /** Servers that answered with an error or not at all. */
    private static final Map<ServerInfo, String> STATE =
            Collections.synchronizedMap(new java.util.IdentityHashMap<ServerInfo, String>());

    static ServerList list() {
        if (saved == null) {
            saved = new ServerList(MinecraftClient.getInstance());
            saved.loadFile();
        }
        return saved;
    }

    /** Ask each saved server how it is. Only after the player opened their server list. */
    static void check() {
        PINGER.cancel();
        for (int i = 0; i < list().size(); i++) {
            final ServerInfo server = list().get(i);
            server.online = true;
            server.ping = -2;
            server.label = "";
            server.playerCountLabel = "";
            STATE.put(server, "wait");
            Requests.away(new Runnable() {
                @Override
                public void run() {
                    try {
                        PINGER.add(server);
                    } catch (Exception problem) {
                        STATE.put(server, "off");
                        stale = true;
                    }
                }
            });
        }
        servers();
    }

    private static String plain(String text) {
        return text == null ? "" : text.replaceAll("\u00a7.", "").trim();
    }

    private static final Map<String, String> ICONS = new java.util.HashMap<String, String>();

    /** The server's own picture as a file. It comes from anyone, so only what reads as one is kept. */
    private static String icon(String data) {
        if (data == null || data.length() > 1 << 18) {
            return "";
        }
        String known = ICONS.get(data);
        if (known == null) {
            known = "";
            try {
                java.awt.image.BufferedImage image = javax.imageio.ImageIO.read(new java.io.ByteArrayInputStream(
                        javax.xml.bind.DatatypeConverter.parseBase64Binary(data.replaceAll("\\s", ""))));
                if (image != null && image.getWidth() == 64 && image.getHeight() == 64) {
                    known = Skin.store(image, "icon-" + Integer.toHexString(data.hashCode()));
                }
            } catch (Exception problem) {
                Hooks.say("A server's icon can't be shown. " + problem);
            }
            ICONS.put(data, known);
        }
        return known;
    }

    /** What happens with a resource pack that the server offers. */
    private static String taken(ServerInfo server) {
        return server.getResourcePack() == ServerInfo.ResourcePackState.ENABLED ? "Always"
                : server.getResourcePack() == ServerInfo.ResourcePackState.DISABLED ? "Never" : "Ask";
    }

    static void servers() {
        JsonArray all = new JsonArray();
        for (int i = 0; i < list().size(); i++) {
            ServerInfo server = list().get(i);
            String state = STATE.get(server);
            if ("wait".equals(state) && server.ping != -2) {
                state = server.ping < 0 ? "off" : "on";
                if (server.ping >= 0 || !plain(server.label).startsWith("Ping")) {
                    STATE.put(server, state);
                }
            }
            JsonObject one = new JsonObject();
            one.addProperty("id", i);
            one.addProperty("name", server.name);
            one.addProperty("address", server.address);
            one.addProperty("state", state == null ? "" : state);
            one.addProperty("note", "on".equals(state) ? plain(server.label.split("\n")[0]) : "");
            JsonArray lines = new JsonArray();
            for (String line : "on".equals(state) ? server.label.split("\n") : new String[0]) {
                lines.add(Views.spans(line.trim(), 0xdddddd));
            }
            one.add("lines", lines);
            one.addProperty("icon", icon(server.getIcon()));
            File place = Place.file(server.address);
            one.addProperty("picture", shot(place));
            String day = place.isFile() ? ago(place.lastModified()) : "";
            one.addProperty("day", day.isEmpty() ? "" : Character.toUpperCase(day.charAt(0)) + day.substring(1));
            one.addProperty("when", place.isFile() ? when(place.lastModified(), true) : "");
            one.addProperty("star", Homes.star("server:" + server.address));
            one.addProperty("played", Homes.played(server.address));
            one.addProperty("find", server.name + " " + server.address);
            one.addProperty("count", plain(server.playerCountLabel).split("/")[0]);
            one.addProperty("now", plain(server.playerCountLabel).replace("/", " of "));
            one.addProperty("ping", server.ping);
            one.addProperty("packs", taken(server));
            all.add(one);
        }
        next.add("servers", Homes.sorted(all));
    }

    // ---------- Keys, packs and languages ----------

    static String key(int code) {
        if (code == 0) {
            return "";
        }
        if (code < 0) {
            return code == -100 ? "Left click" : code == -99 ? "Right click" : code == -98 ? "Middle click"
                    : "Mouse " + (code + 101);
        }
        String name = GameOptions.getFormattedNameForKeyCode(code);
        String[][] known = {{"LSHIFT", "Left Shift"}, {"RSHIFT", "Right Shift"}, {"LCONTROL", "Left Ctrl"},
            {"RCONTROL", "Right Ctrl"}, {"LMENU", "Left Alt"}, {"RMENU", "Right Alt"}, {"SLASH", "/"},
            {"BACKSLASH", "\\"}, {"PERIOD", "."}, {"COMMA", ","}, {"MINUS", "-"}, {"EQUALS", "="},
            {"SEMICOLON", ";"}, {"APOSTROPHE", "'"}, {"GRAVE", "`"}, {"LBRACKET", "["}, {"RBRACKET", "]"},
            {"CAPITAL", "Caps Lock"}, {"RETURN", "Enter"}, {"PRIOR", "Page Up"}, {"NEXT", "Page Down"}};
        for (String[] pair : known) {
            if (pair[0].equals(name)) {
                return pair[1];
            }
        }
        return name.length() < 4 ? name : name.charAt(0) + name.substring(1).toLowerCase(Locale.ENGLISH);
    }

    static boolean shown(KeyBinding key) {
        // Streaming to Twitch stopped working years ago.
        return !key.getCategory().equals("key.categories.stream");
    }

    static void keys(MinecraftClient client) {
        Map<String, JsonArray> groups = new LinkedHashMap<String, JsonArray>();
        boolean changed = false;
        for (KeyBinding key : client.options.allKeys) {
            if (!shown(key)) {
                continue;
            }
            if (!groups.containsKey(key.getCategory())) {
                groups.put(key.getCategory(), new JsonArray());
            }
            StringBuilder twins = new StringBuilder();
            for (KeyBinding other : client.options.allKeys) {
                if (other != key && shown(other) && key.getCode() != 0 && other.getCode() == key.getCode()) {
                    twins.append(twins.length() == 0 ? "" : ", ").append(I18n.translate(other.getTranslationKey()));
                }
            }
            JsonObject one = new JsonObject();
            one.addProperty("id", key.getTranslationKey());
            one.addProperty("label", I18n.translate(key.getTranslationKey()));
            one.addProperty("key", key(key.getCode()));
            one.addProperty("code", key.getCode());
            one.addProperty("twin", twins.toString());
            one.addProperty("changed", key.getCode() != key.getDefaultCode());
            changed |= key.getCode() != key.getDefaultCode();
            groups.get(key.getCategory()).add(one);
        }
        JsonArray all = new JsonArray();
        for (Map.Entry<String, JsonArray> group : groups.entrySet()) {
            JsonObject one = new JsonObject();
            one.addProperty("label", I18n.translate(group.getKey()));
            one.add("keys", group.getValue());
            all.add(one);
        }
        next.add("keys", all);
        next.addProperty("keys_changed", changed);
    }

    /** A pack's own picture as a file, no larger than a menu shows it. */
    private static String picture(String id, java.awt.image.BufferedImage image) {
        String known = ICONS.get(id);
        if (known == null) {
            known = "";
            if (image != null) {
                java.awt.image.BufferedImage small = new java.awt.image.BufferedImage(64, 64,
                        java.awt.image.BufferedImage.TYPE_INT_ARGB);
                java.awt.Graphics2D g = small.createGraphics();
                g.drawImage(image.getScaledInstance(64, 64, java.awt.Image.SCALE_AREA_AVERAGING), 0, 0, null);
                g.dispose();
                known = Skin.store(small, "pack-" + Integer.toHexString(id.hashCode()));
            }
            ICONS.put(id, known);
        }
        return known;
    }

    private static JsonObject pack(ResourcePackLoader.Entry entry, boolean on) {
        JsonObject one = new JsonObject();
        one.addProperty("id", entry.getName());
        one.addProperty("name", entry.getName().replaceAll("\\.zip$", ""));
        one.addProperty("note", plain(entry.getDescription()).replace('\n', ' '));
        File folder = Reach.<File>get(entry, ResourcePackLoader.Entry.class, "b").getParentFile();
        File top = MinecraftClient.getInstance().getResourcePackLoader().getResourcePackDir();
        one.addProperty("folder", folder.equals(top) ? "" : folder.getName());
        one.addProperty("picture", picture("" + entry, Reach.<java.awt.image.BufferedImage>get(entry,
                ResourcePackLoader.Entry.class, "e")));
        one.addProperty("on", on);
        one.addProperty("warn", entry.getFormat() != 1);
        one.addProperty("fixed", false);
        return one;
    }

    static void packs(MinecraftClient client) {
        ResourcePackLoader loader = client.getResourcePackLoader();
        loader.initResourcePacks();
        List<ResourcePackLoader.Entry> used = new ArrayList<ResourcePackLoader.Entry>(loader.getSelectedResourcePacks());
        JsonArray all = new JsonArray();
        for (int i = used.size() - 1; i >= 0; i--) {
            all.add(pack(used.get(i), true));
        }
        JsonObject own = new JsonObject();
        own.addProperty("id", "");
        own.addProperty("name", "Minecraft");
        own.addProperty("note", "The game's own pictures and sounds, below the others");
        try {
            own.addProperty("picture", picture("", loader.defaultResourcePack.getIcon()));
        } catch (java.io.IOException missing) {
            own.addProperty("picture", "");
        }
        own.addProperty("on", true);
        own.addProperty("fixed", true);
        own.addProperty("warn", false);
        all.add(own);
        for (ResourcePackLoader.Entry entry : loader.getAvailableResourcePacks()) {
            if (!used.contains(entry)) {
                all.add(pack(entry, false));
            }
        }
        next.add("packs", all);
    }

    static void languages(MinecraftClient client) {
        JsonArray all = new JsonArray();
        LanguageDefinition now = client.getLanguageManager().getLanguage();
        for (LanguageDefinition language : client.getLanguageManager().getAllLanguages()) {
            JsonObject one = new JsonObject();
            one.addProperty("id", language.getCode());
            one.addProperty("name", language.toString());
            one.addProperty("on", language.equals(now));
            all.add(one);
        }
        next.add("languages", all);
        next.add("speakers", Speakers.list());
    }

    // ---------- The open world ----------

    static String port = "";
    /** How the player died last, as the game told it, and when. */
    private static String cause = "";
    private static long died;

    /** Somebody died. The message comes before the player's own health does. */
    static void death(MinecraftClient client, String who, String said) {
        if (client.player == null || !said.startsWith(who) || !who.contains(client.getSession().getUsername())) {
            return;
        }
        cause = said;
        if (client.options.language.startsWith("en")) {
            // The game writes "Robin was slain by Zombie".
            String rest = said.substring(who.length());
            cause = "You" + (rest.startsWith(" was ") ? " were " + rest.substring(5) : rest);
        }
        died = System.nanoTime();
        if (client.currentScreen instanceof MenuScreen && ((MenuScreen) client.currentScreen).kind == MenuScreen.DEAD) {
            here(client);
        }
    }

    static void here(MinecraftClient client) {
        if (client.world == null || client.player == null || Replay.on()) {
            port = "";
            next.add("here", com.google.gson.JsonNull.INSTANCE);
            return;
        }
        JsonObject one = new JsonObject();
        String mode = client.interactionManager.getCurrentGameMode().getName();
        boolean hard = client.world.getLevelProperties().isHardcore();
        one.addProperty("mode", hard ? "Hardcore" : mode(mode));
        boolean own = client.isIntegratedServerRunning();
        one.addProperty("server", !own);
        one.addProperty("hard", hard);
        if (own) {
            LevelProperties level = client.getServer().getWorld().getLevelProperties();
            one.addProperty("name", client.getServer().getServerName());
            one.addProperty("level", LEVELS[client.world.getGlobalDifficulty().getId()]);
            one.addProperty("fixed", level.isHardcore() || level.isDifficultyLocked());
            one.addProperty("seed", String.valueOf(level.getSeed()));
            one.addProperty("cheats", level.areCheatsEnabled());
            one.addProperty("port", port);
            JsonArray rules = new JsonArray();
            for (String[] rule : RULES) {
                JsonObject r = new JsonObject();
                r.addProperty("id", rule[0]);
                r.addProperty("label", rule[1]);
                r.addProperty("on", level.getGamerules().getBoolean(rule[0]));
                rules.add(r);
            }
            one.add("rules", rules);
        } else {
            ServerInfo server = client.getCurrentServerEntry();
            one.addProperty("name", server == null ? "Server" : server.name);
            one.addProperty("address", server == null ? "" : server.address);
            int now = client.player.networkHandler.getPlayerList().size();
            int most = client.player.networkHandler.maxPlayers;
            // Some servers count wrong on purpose, or not at all.
            one.addProperty("players", most > now ? now + " of " + most : String.valueOf(now));
            PlayerListEntry me = client.player.networkHandler.getPlayerListEntry(client.player.getUuid());
            one.addProperty("ping", me == null || me.getLatency() <= 0 ? "" : me.getLatency() + " ms");
            one.addProperty("packs", server == null ? "" : taken(server));
        }
        if (client.player.getHealth() <= 0) {
            JsonObject death = new JsonObject();
            death.addProperty("cause", System.nanoTime() - died < 5000000000L ? cause : "");
            death.addProperty("score", client.player.getScore());
            death.addProperty("at", (int) Math.floor(client.player.x) + ", " + (int) Math.floor(client.player.y) + ", "
                    + (int) Math.floor(client.player.z));
            // Only the player's own world says what happens to their things.
            boolean keeps = own && client.getServer().getWorld().getGameRules().getBoolean("keepInventory");
            boolean gone = client.player.y < 0 || client.player.isTouchingLava();
            death.addProperty("things", keeps ? "kept" : own && !gone ? "there" : "");
            one.add("death", death);
        }
        next.add("here", one);
    }
}
