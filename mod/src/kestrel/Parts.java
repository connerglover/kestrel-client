package kestrel;

import com.google.common.collect.Iterables;
import com.google.common.collect.Lists;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import com.mojang.blaze3d.platform.GlStateManager;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.Random;
import net.minecraft.block.material.Material;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.hud.DebugHud;
import net.minecraft.client.gui.hud.InGameHud;
import net.minecraft.client.gui.hud.SpectatorHud;
import net.minecraft.client.gui.hud.spectator.SpectatorMenu;
import net.minecraft.client.gui.hud.spectator.SpectatorMenuCommand;
import net.minecraft.client.gui.screen.ChatScreen;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.boss.BossBar;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.block.Blocks;
import net.minecraft.client.resource.AnimationMetadata;
import net.minecraft.client.texture.Sprite;
import net.minecraft.item.ArmorItem;
import net.minecraft.item.FoodItem;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.resource.ReloadableResourceManager;
import net.minecraft.resource.ResourceManager;
import net.minecraft.resource.ResourceReloadListener;
import net.minecraft.scoreboard.Scoreboard;
import net.minecraft.scoreboard.ScoreboardObjective;
import net.minecraft.scoreboard.ScoreboardPlayerScore;
import net.minecraft.scoreboard.Team;
import net.minecraft.text.Text;
import net.minecraft.util.Formatting;
import net.minecraft.util.Identifier;
import net.minecraft.util.MetricsData;
import net.minecraft.util.math.MathHelper;
import net.minecraft.util.profiler.Profiler;

/**
 * What the game's own HUD would show, for Kestrel's themes to draw. Places are
 * in the game's own pixels, so a theme can look exactly like the game.
 */
public final class Parts {
    /** Whether the theme draws all of these, so the game leaves them out. */
    static boolean on;
    /** Whether they look like the game's own, with its own colors. */
    static boolean classic;
    /** Whether the theme also draws what lies over the whole window. */
    static boolean covers;

    private static final Random CHANCE = new Random();

    private static int told = -1;
    private static int slot;
    private static boolean debug;
    private static String last = "";

    private static int health;
    private static int healthBefore;
    private static long healthSeen;
    private static long blinks;

    private static int messageLeft;
    private static int titleLeft;

    private Parts() {}

    /** The game starts to draw its HUD. It leaves out titles that have no time left. */
    static void begin(MinecraftClient client) {
        messageLeft = titleLeft = 0;
        if (!on || !Hooks.ready) {
            return;
        }
        InGameHud hud = client.inGameHud;
        messageLeft = Reach.<Integer>get(hud, InGameHud.class, "p");
        titleLeft = Reach.<Integer>get(hud, InGameHud.class, "w");
        if (messageLeft > 0) {
            Reach.set(hud, InGameHud.class, "p", 0);
        }
        if (titleLeft > 0) {
            Reach.set(hud, InGameHud.class, "w", 0);
        }
    }

    static void end(MinecraftClient client) {
        if (messageLeft > 0) {
            Reach.set(client.inGameHud, InGameHud.class, "p", messageLeft);
        }
        if (titleLeft > 0) {
            Reach.set(client.inGameHud, InGameHud.class, "w", titleLeft);
        }
        messageLeft = titleLeft = 0;
    }

    /** Whether the game shows its own screen for the chat, together with the messages. */
    static boolean chats(MinecraftClient client) {
        return client.currentScreen instanceof ChatScreen && !Views.owns(client.currentScreen);
    }

    /** Runs with every frame of the HUD. */
    static void tell(MinecraftClient client) {
        send(client);
        InGameHud hud = client.inGameHud;
        int now = hud.getTicks();
        int held = client.player.inventory.selectedSlot;
        if (now == told && held == slot && client.options.debugEnabled == debug) {
            return;
        }
        told = now;
        slot = held;
        debug = client.options.debugEnabled;
        JsonObject all = new JsonObject();
        boolean watches = client.interactionManager.isSpectator();
        boolean plays = Free.body(client) instanceof PlayerEntity;
        watching = watches ? menu(all, client, hud) : null;
        if (!watches && plays) {
            JsonObject bar = new JsonObject();
            bar.addProperty("slot", held);
            all.add("hotbar", bar);
        }
        if (client.interactionManager.hasStatusBars() && plays) {
            bars(all, (PlayerEntity) Free.body(client), now);
        }
        boolean rides = client.player.isRidingHorse();
        if (rides) {
            JsonObject jump = new JsonObject();
            jump.addProperty("part", client.player.getMountJumpStrength());
            jump.addProperty("fill", (int) (client.player.getMountJumpStrength() * 183));
            all.add("jump", jump);
        } else if (client.interactionManager.hasExperienceBar()) {
            JsonObject xp = new JsonObject();
            xp.addProperty("level", client.player.experienceLevel);
            xp.addProperty("part", client.player.experienceProgress);
            xp.addProperty("fill", (int) (client.player.experienceProgress * 183));
            xp.addProperty("wide", client.textRenderer.getStringWidth("" + client.player.experienceLevel));
            int reached = client.player.experienceLevel;
            if (level >= 0 && reached > level && client.world == risen) {
                rose = System.nanoTime();
            }
            if (client.world != risen) {
                rose = 0;
            }
            risen = client.world;
            level = reached;
            xp.addProperty("up", rose != 0 && System.nanoTime() - rose < 900000000L);
            all.add("experience", xp);
        }
        JsonArray pinned = Records.pinned(client);
        if (pinned != null) {
            all.add("pinned", pinned);
        }
        titles(all, client, watches);
        if (BossBar.name != null && BossBar.framesToLive > 0) {
            JsonObject boss = words(client, BossBar.name);
            boss.addProperty("part", BossBar.percent);
            boss.addProperty("fill", (int) (BossBar.percent * 183));
            all.add("boss", boss);
        }
        ScoreboardObjective side = side(client);
        if (side != null) {
            all.add("board", board(client, side));
        }
        if (debug) {
            JsonObject lines = new JsonObject();
            DebugHud own = Reach.get(hud, InGameHud.class, "t");
            lines.add("left", list(client, Reach.<List<String>>call(own, DebugHud.class, "b", new Class<?>[0])));
            lines.add("right", list(client, Reach.<List<String>>call(own, DebugHud.class, "c", new Class<?>[0])));
            lines.add("facts", Facts.all(client));
            if (!classic && client.options.debugFpsEnabled) {
                lines.add("frames", frames(client));
            }
            if (!classic && client.options.debugProfilerEnabled) {
                lines.add("time", time(client));
            }
            all.add("debug", lines);
        }
        if (covers) {
            overlays(all, client);
        }
        JsonObject weak = Way.weak(client);
        if (weak != null) {
            all.add("weak", weak);
        }
        String text = all.toString();
        if (!text.equals(last)) {
            last = text;
            Native.tell("{\"game\":" + text + "}");
        }
    }

    /** A pumpkin on the head, the portal around the player and falling asleep. */
    private static void overlays(JsonObject all, MinecraftClient client) {
        PlayerEntity player = client.player;
        JsonObject over = new JsonObject();
        ItemStack worn = player.inventory.getArmor(3);
        if (client.options.perspective == 0 && worn != null && worn.getItem() == Item.fromBlock(Blocks.PUMPKIN)
                && !Extras.pumpkin()) {
            over.addProperty("pumpkin", true);
        }
        float portal = client.player.timeInPortal;
        if (portal > 0 && !player.hasStatusEffect(StatusEffect.NAUSEA) && !Extras.portal()) {
            Sprite sprite = client.getBlockRenderManager().getModels().getParticleSprite(Blocks.NETHER_PORTAL.getDefaultState());
            over.addProperty("portal", portal);
            AnimationMetadata plan = Reach.get(sprite, Sprite.class, "k");
            int step = Reach.<Integer>get(sprite, Sprite.class, "h");
            over.addProperty("frame", plan == null || plan.getMetadataListSize() == 0 ? step : plan.getIndex(step));
            // shortcut: too few if the pack's plan leaves out the last ones of its picture.
            over.addProperty("frames", Math.max(1, Reach.<java.util.List<?>>get(sprite, Sprite.class, "a").size()));
        }
        int sleep = player.getSleepTimer();
        if (sleep > 0) {
            // It gets dark for five seconds and light again in half of one.
            over.addProperty("sleep", sleep <= 100 ? sleep / 100f : 1 - (sleep - 100) / 10f);
        }
        if (!over.entrySet().isEmpty()) {
            all.add("overlays", over);
        }
    }

    /** Whether the game leaves its pumpkin and portal out. */
    private static boolean covers() {
        return on && covers && Hooks.ready;
    }

    public static boolean pumpkin() {
        return covers() || Extras.pumpkin();
    }

    public static boolean portal() {
        return covers() || Extras.portal();
    }

    /** How long the player has slept, for the game's own shade over the window. */
    public static int slept(Object player) {
        return covers() ? 0 : ((PlayerEntity) player).getSleepTimer();
    }

    /** How long the last frames took in milliseconds, the latest at the end. */
    private static JsonArray frames(MinecraftClient client) {
        MetricsData all = client.getMetricsData();
        long[] took = all.getSamples();
        JsonArray list = new JsonArray();
        for (int i = 0; i < took.length; i++) {
            list.add(new JsonPrimitive(Math.round(took[all.wrapIndex(all.getCurrentIndex() + i)] / 1e5) / 10.0));
        }
        return list;
    }

    /** Where the time goes. The number keys open a part, and 0 goes back. */
    private static JsonObject time(MinecraftClient client) {
        List<?> parts = client.profiler.getData(Reach.<String>get(client, MinecraftClient.class, "aR"));
        JsonObject time = new JsonObject();
        JsonArray list = new JsonArray();
        for (int i = 0; parts != null && i < parts.size(); i++) {
            Profiler.Section part = (Profiler.Section) parts.get(i);
            JsonObject one = new JsonObject();
            one.addProperty("name", part.name.substring(part.name.lastIndexOf('.') + 1));
            one.addProperty("part", Math.round(part.relativePercentage * 10) / 10.0);
            one.addProperty("whole", Math.round(part.absolutePercentage * 10) / 10.0);
            one.addProperty("color", String.format("#%06x", part.getColor() & 0xffffff));
            if (i > 0) {
                list.add(one);
            } else {
                one.addProperty("name", part.name);
                time = one;
            }
        }
        time.add("all", list);
        return time;
    }

    /** The menu that number keys open for spectators, while it is there. */
    static SpectatorMenu watching;

    private static SpectatorMenu menu(JsonObject all, MinecraftClient client, InGameHud hud) {
        SpectatorHud own = hud.getSpectatorHud();
        SpectatorMenu menu = Reach.get(own, SpectatorHud.class, "i");
        if (menu == null) {
            return null;
        }
        float left = Reach.<Float>call(own, SpectatorHud.class, "c", new Class<?>[0]);
        if (left <= 0) {
            menu.close();
            return null;
        }
        JsonObject bar = new JsonObject();
        SpectatorMenuCommand chosen = menu.getSelectedCommand();
        Text name = chosen == SpectatorMenu.BLANK_COMMAND ? menu.getCurrentGroup().getPrompt() : chosen.getName();
        bar.addProperty("slot", menu.getSelectedSlot());
        bar.addProperty("left", Math.round(left * 10) / 10f);
        JsonObject words = words(client, name == null ? "" : name.asFormattedString());
        words.addProperty("left", 1);
        bar.add("words", words);
        JsonArray on = new JsonArray();
        for (int i = 0; i < 9; i++) {
            on.add(new JsonPrimitive(menu.getCommand(i).isEnabled()));
        }
        bar.add("on", on);
        all.add("watch", bar);
        return menu;
    }

    /** One place of that menu, sixteen of the game's pixels wide. */
    static void watch(MinecraftClient client, int place) {
        SpectatorMenuCommand one = watching.getCommand(place);
        if (one != SpectatorMenu.BLANK_COMMAND) {
            float light = one.isEnabled() ? 1 : 0.25f;
            GlStateManager.disableLighting();
            GlStateManager.enableBlend();
            GlStateManager.color(light, light, light, 1);
            client.getTextureManager().bindTexture(SpectatorHud.SPECTATOR_TEXTURE);
            one.renderIcon(light, 255);
            GlStateManager.enableLighting();
        }
    }

    /** The boss is gone when it wasn't drawn for a while. The game counts that as it draws the bar. */
    static void drawn() {
        if (BossBar.name != null && BossBar.framesToLive > 0) {
            BossBar.framesToLive--;
        }
    }

    /** The game is about to draw what F3 shows. Answers whether to leave it out. */
    static boolean debug(Object hud) {
        if (!on || !Hooks.ready) {
            return false;
        }
        if (classic && MinecraftClient.getInstance().options.debugFpsEnabled) {
            Reach.call(hud, DebugHud.class, "e", new Class<?>[0]);
        }
        return true;
    }

    // ---------- Text ----------

    private static JsonObject words(MinecraftClient client, String text) {
        JsonObject one = new JsonObject();
        one.add("runs", Views.spans(text, 0xffffff));
        one.addProperty("wide", client.textRenderer.getStringWidth(text));
        return one;
    }

    private static JsonArray list(MinecraftClient client, List<String> lines) {
        JsonArray all = new JsonArray();
        for (String line : lines) {
            JsonObject one = words(client, line == null ? "" : line);
            one.add("runs", Views.spans(line == null ? "" : line, 0xe0e0e0));
            all.add(one);
        }
        return all;
    }

    /** How many lines about an item fit above the hotbar. */
    private static final int DETAILS = 6;
    static int details;

    private static ItemStack named;
    private static boolean turned;
    private static int level = -1;
    private static long rose;
    private static Object risen;

    private static void titles(JsonObject all, MinecraftClient client, boolean watches) {
        InGameHud hud = client.inGameHud;
        Class<?> in = InGameHud.class;
        ItemStack held = Reach.get(hud, in, "s");
        int fade = Reach.<Integer>get(hud, in, "r");
        if (client.options.heldItemTooltips && !watches && fade > 0 && held != null) {
            JsonObject name = words(client, (held.hasCustomName() ? "\u00a7o" : "") + held.getCustomName());
            name.addProperty("left", Math.min(1, fade / 10f));
            name.addProperty("low", !client.interactionManager.hasStatusBars());
            if (Plugins.get(details, 0) > 0) {
                List<String> lines = new ArrayList<String>();
                for (Object line : held.getTooltip(client.player, false)) {
                    if (!Formatting.strip((String) line).trim().isEmpty()) {
                        lines.add("\u00a77" + line);
                    }
                }
                name.add("lines", list(client, lines.subList(Math.min(1, lines.size()), Math.min(1 + DETAILS, lines.size()))));
            }
            if (named != held && (named == null || named.getItem() != held.getItem()
                    || !named.getCustomName().equals(held.getCustomName()))) {
                turned = !turned;
            }
            named = held;
            // The other way around with each new name, so that a theme can let it come in anew.
            name.addProperty("turn", turned);
            all.add("item_name", name);
        }
        int left = Reach.<Integer>get(hud, in, "p");
        String text = Reach.get(hud, in, "o");
        if (left > 0 && text != null) {
            JsonObject message = words(client, text);
            message.addProperty("left", Math.min(1, left / 20f));
            if (Reach.<Boolean>get(hud, in, "q")) {
                int tint = MathHelper.hsvToRgb(left / 50f, 0.7f, 0.6f) & 0xffffff;
                message.add("runs", Views.spans(text, tint));
            }
            all.add("action", message);
        }
        left = Reach.<Integer>get(hud, in, "w");
        if (left > 0) {
            int in1 = Reach.<Integer>get(hud, in, "z");
            int stay = Reach.<Integer>get(hud, in, "A");
            int out = Reach.<Integer>get(hud, in, "B");
            float seen = left > out + stay ? (in1 + stay + out - left) / (float) Math.max(1, in1)
                    : left <= out ? left / (float) Math.max(1, out) : 1;
            if (seen > 0) {
                JsonObject title = new JsonObject();
                title.add("title", words(client, String.valueOf(Reach.<String>get(hud, in, "x"))));
                title.add("below", words(client, String.valueOf(Reach.<String>get(hud, in, "y"))));
                title.addProperty("left", Math.min(1, seen));
                all.add("title", title);
            }
        }
    }

    // ---------- The scoreboard ----------

    static ScoreboardObjective side(MinecraftClient client) {
        Scoreboard board = client.world.getScoreboard();
        Team team = board.getPlayerTeam(client.player.getTranslationKey());
        int color = team == null ? -1 : team.getFormatting().getColorIndex();
        ScoreboardObjective own = color < 0 ? null : board.getObjectiveForSlot(3 + color);
        return own == null ? board.getObjectiveForSlot(1) : own;
    }

    /** The lines that the scoreboard has room for, from the top. */
    private static List<ScoreboardPlayerScore> rows(ScoreboardObjective side) {
        Scoreboard board = side.getScoreboard();
        Collection<ScoreboardPlayerScore> scores = board.getAllPlayerScores(side);
        List<ScoreboardPlayerScore> shown = new ArrayList<ScoreboardPlayerScore>();
        for (ScoreboardPlayerScore score : scores) {
            if (score.getPlayerName() != null && !score.getPlayerName().startsWith("#")) {
                shown.add(score);
            }
        }
        if (shown.size() > 15) {
            shown = Lists.newArrayList(Iterables.skip(scores, scores.size() - 15));
        }
        Collections.reverse(shown);
        return shown;
    }

    private static String line(ScoreboardObjective side, ScoreboardPlayerScore score) {
        return Team.decorateName(side.getScoreboard().getPlayerTeam(score.getPlayerName()), score.getPlayerName());
    }

    static List<String> lines(ScoreboardObjective side) {
        List<String> all = new ArrayList<String>();
        for (ScoreboardPlayerScore score : rows(side)) {
            all.add(line(side, score));
        }
        return all;
    }

    private static JsonObject board(MinecraftClient client, ScoreboardObjective side) {
        JsonObject all = words(client, side.getDisplayName());
        int thin = client.textRenderer.getStringWidth(side.getDisplayName());
        int wide = thin;
        JsonArray rows = new JsonArray();
        for (ScoreboardPlayerScore score : rows(side)) {
            String name = line(side, score);
            JsonObject row = words(client, name);
            row.addProperty("points", "" + score.getScore());
            rows.add(row);
            thin = Math.max(thin, client.textRenderer.getStringWidth(name));
            wide = Math.max(wide, client.textRenderer.getStringWidth(name + ": " + Formatting.RED + score.getScore()));
        }
        all.add("rows", rows);
        all.addProperty("full", wide);
        all.addProperty("thin", thin);
        return all;
    }

    // ---------- Health and the bars around it ----------

    /** An icon: where it is, and which parts of the game's picture lie on each other there. */
    private static JsonObject icon(int x, int y, int... parts) {
        JsonObject one = new JsonObject();
        one.addProperty("x", x);
        one.addProperty("y", y);
        JsonArray all = new JsonArray();
        for (int part : parts) {
            if (part >= 0) {
                all.add(new JsonPrimitive(part));
            }
        }
        one.add("parts", all);
        return one;
    }

    /** Which of two pictures shows `value` at a place that stands for two points, or none. */
    private static int fill(int at, int value, int full, int half) {
        return at * 2 + 1 < value ? full : at * 2 + 1 == value ? half : -1;
    }

    /** How much of an icon is filled: 0, 1 for a half and 2. */
    private static JsonObject icon(int x, int y, int has, String kind, int... parts) {
        JsonObject one = icon(x, y, parts);
        one.addProperty("has", Math.max(0, Math.min(2, has)));
        one.addProperty("kind", kind);
        return one;
    }

    /** What each point of armor is made of, from the helmet down to the boots. */
    private static List<String> made(PlayerEntity p) {
        List<String> all = new ArrayList<String>();
        for (int i = 3; i >= 0; i--) {
            ItemStack stack = p.inventory.armor[i];
            if (stack != null && stack.getItem() instanceof ArmorItem) {
                ArmorItem piece = (ArmorItem) stack.getItem();
                all.addAll(Collections.nCopies(piece.protection, piece.getMaterial().name().toLowerCase(Locale.ROOT)));
            }
        }
        return all;
    }

    private static void bars(JsonObject all, PlayerEntity p, int now) {
        int has = MathHelper.ceil(p.getHealth());
        boolean blink = blinks > now && (blinks - now) / 3 % 2 == 1;
        long time = MinecraftClient.getTime();
        if (has != health && p.timeUntilRegen > 0) {
            healthSeen = time;
            blinks = now + (has < health ? 20 : 10);
        }
        if (time - healthSeen > 1000) {
            healthBefore = has;
            healthSeen = time;
        }
        health = has;
        // The game seeds its own chance the same way, so icons shake alike.
        CHANCE.setSeed(now * 312871);
        float most = (float) p.getMaxHealth();
        float extra = p.getAbsorption();
        int rows = MathHelper.ceil((most + extra) / 2 / 10);
        int step = Math.max(10 - (rows - 2), 3);
        int above = -(rows - 1) * step - 10;

        JsonObject life = new JsonObject();
        life.addProperty("value", has);
        life.addProperty("most", most);
        life.addProperty("extra", extra);
        boolean poison = p.hasStatusEffect(StatusEffect.POISON);
        boolean wither = p.hasStatusEffect(StatusEffect.WITHER);
        life.addProperty("state", poison ? "poison" : wither ? "wither" : "");
        life.addProperty("blink", blink);
        boolean hard = p.world.getLevelProperties().isHardcore();
        life.addProperty("down", hard ? 45 : 0);
        int healing = p.hasStatusEffect(StatusEffect.REGENERATION) ? now % MathHelper.ceil(most + 5) : -1;
        JsonArray hearts = new JsonArray();
        float left = extra;
        for (int i = MathHelper.ceil((most + extra) / 2) - 1; i >= 0; i--) {
            int base = 16 + (poison ? 36 : wither ? 72 : 0);
            int y = -(MathHelper.ceil((i + 1) / 10f) - 1) * step;
            y += has <= 4 ? CHANCE.nextInt(2) : 0;
            y -= i == healing ? 2 : 0;
            int before = blink ? fill(i, healthBefore, base + 54, base + 63) : -1;
            int filled;
            boolean soaks = left > 0;
            int full = soaks ? left == extra && extra % 2 == 1 ? 1 : 2 : has - i * 2;
            if (soaks) {
                filled = left == extra && extra % 2 == 1 ? base + 153 : base + 144;
                left -= 2;
            } else {
                filled = fill(i, has, base + 36, base + 45);
            }
            hearts.add(icon(i % 10 * 8, y, full, soaks ? "extra" : "", blink ? 25 : 16, before, filled));
        }
        life.add("icons", hearts);
        all.add("health", life);

        int armor = p.getArmorProtectionValue();
        if (armor > 0) {
            JsonArray icons = new JsonArray();
            List<String> made = made(p);
            for (int i = 0; i < 10; i++) {
                int part = fill(i, armor, 34, 25);
                JsonObject one = icon(i * 8, above, armor - i * 2, "", part < 0 ? 16 : part);
                JsonArray halves = new JsonArray();
                for (int half = i * 2; half < i * 2 + 2 && half < made.size(); half++) {
                    halves.add(new JsonPrimitive(made.get(half)));
                }
                one.add("made", halves);
                icons.add(one);
            }
            JsonObject worn = new JsonObject();
            worn.addProperty("value", armor);
            worn.add("icons", icons);
            all.add("armor", worn);
        }

        Entity mount = p.vehicle;
        if (mount == null) {
            int food = p.getHungerManager().getFoodLevel();
            boolean hungry = p.hasStatusEffect(StatusEffect.HUNGER);
            boolean shakes = p.getHungerManager().getSaturationLevel() <= 0 && now % (food * 3 + 1) == 0;
            JsonArray icons = new JsonArray();
            for (int i = 0; i < 10; i++) {
                int y = shakes ? CHANCE.nextInt(3) - 1 : 0;
                int base = hungry ? 52 : 16;
                icons.add(icon(173 - i * 8, y, food - i * 2, "", hungry ? 133 : 16, fill(i, food, base + 36, base + 45)));
            }
            JsonObject one = new JsonObject();
            one.addProperty("value", food);
            one.addProperty("hungry", hungry);
            one.add("icons", icons);
            float rich = p.getHungerManager().getSaturationLevel();
            one.addProperty("rich", rich);
            ItemStack held = p.getMainHandStack();
            if (held != null && held.getItem() instanceof FoodItem && food < 20) {
                // As HungerManager.add works it out.
                FoodItem meal = (FoodItem) held.getItem();
                int full = Math.min(20, food + meal.getHungerPoints(held));
                one.addProperty("most", full);
                one.addProperty("richest", Math.min(full, rich + meal.getHungerPoints(held) * meal.getSaturation(held) * 2));
                one.addProperty("glow", Math.round(6 + 3 * Math.sin(System.currentTimeMillis() % 1200 / 1200.0 * Math.PI * 2)) / 10f);
            }
            all.add("food", one);
        } else if (mount instanceof LivingEntity) {
            LivingEntity animal = (LivingEntity) mount;
            int value = (int) Math.ceil(animal.getHealth());
            int count = Math.min(30, (int) (animal.getMaxHealth() + 0.5f) / 2);
            JsonArray icons = new JsonArray();
            for (int i = 0; i < count; i++) {
                icons.add(icon(173 - i % 10 * 8, -(i / 10) * 10, value - i * 2, "", 52, fill(i, value, 88, 97)));
            }
            JsonObject one = new JsonObject();
            one.addProperty("value", value);
            one.addProperty("most", animal.getMaxHealth());
            one.add("icons", icons);
            all.add("mount", one);
        }

        if (p.isSubmergedIn(Material.WATER)) {
            int air = MinecraftClient.getInstance().player.getAir();
            int full = MathHelper.ceil((air - 2) * 10 / 300.0);
            int count = MathHelper.ceil(air * 10 / 300.0);
            JsonArray icons = new JsonArray();
            for (int i = 0; i < count; i++) {
                icons.add(icon(173 - i * 8, above, i < full ? 2 : 1, "", i < full ? 16 : 25));
            }
            JsonObject one = new JsonObject();
            one.addProperty("value", Math.max(0, air) / 300f);
            one.add("icons", icons);
            all.add("air", one);
        }
    }

    // ---------- The game's pictures and letters ----------

    private static final String[][] PICTURES = {{"widgets", "textures/gui/widgets.png"},
        {"icons", "textures/gui/icons.png"}, {"letters", "textures/font/ascii.png"},
        {"sizes", "font/glyph_sizes.bin"}};
    /** Which pages of additional letters were seen, and which of them were sent. */
    private static final boolean[] SEEN = new boolean[256];
    private static final boolean[] SENT = new boolean[256];
    private static boolean listens;
    private static boolean fresh;
    private static boolean more;
    private static boolean plain;

    /** Text has a letter that may not be in the game's first picture of them. */
    static void letter(char c) {
        int page = c >> 8;
        if (!SEEN[page]) {
            SEEN[page] = more = true;
        }
    }

    /** Pictures of the resource pack that Kestrel's look uses, and which of them were sent. */
    private static final java.util.Map<String, Boolean> WANTED = new java.util.LinkedHashMap<String, Boolean>();

    /** Themes come from anyone, so they only get pictures of the pack. */
    static void want(String names) {
        for (String name : names.split("\n")) {
            if (name.matches("[a-z0-9_./-]{1,120}") && !name.contains("..") && WANTED.size() < 200
                    && !WANTED.containsKey(name)) {
                WANTED.put(name, false);
            }
        }
    }

    static void sendWanted(MinecraftClient client) {
        for (java.util.Map.Entry<String, Boolean> each : WANTED.entrySet()) {
            if (!each.getValue()) {
                each.setValue(true);
                if (!send(client, "pack " + each.getKey(), "textures/" + each.getKey() + ".png")) {
                    Native.art("pack " + each.getKey(), new byte[0]);
                }
            }
        }
    }

    static void send(MinecraftClient client) {
        if (!listens) {
            listens = true;
            // Answers right away for the first time.
            ((ReloadableResourceManager) client.getResourceManager()).registerListener(new ResourceReloadListener() {
                @Override
                public void reload(ResourceManager manager) {
                    fresh = true;
                }
            });
        }
        if (fresh) {
            fresh = false;
            more = true;
            java.util.Arrays.fill(SENT, false);
            for (String[] each : PICTURES) {
                send(client, each[0], each[1]);
            }
            for (java.util.Map.Entry<String, Boolean> each : WANTED.entrySet()) {
                each.setValue(false);
            }
        }
        sendWanted(client);
        boolean unicode = Reach.<Boolean>get(client.textRenderer, TextRenderer.class, "k");
        if (unicode != plain) {
            plain = unicode;
            SEEN[0] |= unicode;
            more = true;
            Native.art("plain", new byte[] {(byte) (unicode ? 1 : 0)});
        }
        if (more) {
            more = false;
            for (int page = 0; page < 256; page++) {
                if (SEEN[page] && !SENT[page]) {
                    SENT[page] = true;
                    send(client, "page " + page, String.format("textures/font/unicode_page_%02x.png", page));
                }
            }
        }
    }

    private static boolean send(MinecraftClient client, String name, String path) {
        try {
            InputStream from = client.getResourceManager().getResource(new Identifier(path)).getInputStream();
            try {
                Native.art(name, org.apache.commons.io.IOUtils.toByteArray(from));
            } finally {
                from.close();
            }
            return true;
        } catch (IOException missing) {
            // Some pages of letters don't exist.
            return false;
        }
    }
}
