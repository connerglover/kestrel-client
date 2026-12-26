package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.GlStateManager;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.advancement.Achievement;
import net.minecraft.advancement.AchievementsAndCriterions;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.ingame.SurvivalInventoryScreen;
import net.minecraft.client.render.DiffuseLighting;
import net.minecraft.client.resource.language.I18n;
import net.minecraft.entity.Entity;
import net.minecraft.entity.EntityType;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.mob.GhastEntity;
import net.minecraft.entity.mob.Monster;
import net.minecraft.entity.passive.SquidEntity;
import net.minecraft.entity.player.ServerPlayerEntity;
import net.minecraft.item.BlockItem;
import net.minecraft.item.FoodItem;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.network.packet.c2s.play.ClientStatusC2SPacket;
import net.minecraft.stat.CraftingStat;
import net.minecraft.stat.Stat;
import net.minecraft.stat.StatHandler;
import net.minecraft.stat.Stats;
import net.minecraft.util.Formatting;
import net.minecraft.util.JsonSet;
import net.minecraft.world.biome.Biome;

/** Achievements and statistics, for a page of the pause menu. */
final class Records {
    private static int left;
    private static String last = "";

    private Records() {}

    /** The world or server answers after a moment. */
    static void check(MinecraftClient client) {
        if (client.player != null) {
            client.player.networkHandler.sendPacket(
                    new ClientStatusC2SPacket(ClientStatusC2SPacket.Mode.REQUEST_STATS));
            last = "";
            left = 60;
            tell(client.player.getStatHandler());
        }
    }

    static void tick(MinecraftClient client) {
        if (left > 0 && --left % 10 == 0 && client.player != null) {
            tell(client.player.getStatHandler());
        }
    }

    private static String plain(Stat stat) {
        return Formatting.strip(stat.getText().asUnformattedString());
    }

    private static void picture(JsonObject one, ItemStack stack) {
        one.addProperty("item", stack == null ? 0 : Item.getRawId(stack.getItem()));
        one.addProperty("data", stack == null ? 0 : stack.getData());
    }

    private static void tell(StatHandler stats) {
        JsonObject all = new JsonObject();
        JsonArray list = new JsonArray();
        int done = 0;
        // Finished ones first, then what can be done next.
        for (int turn = 0; turn < 3; turn++) {
            for (Object each : AchievementsAndCriterions.ACHIEVEMENTS) {
                Achievement one = (Achievement) each;
                boolean has = stats.hasAchievement(one);
                boolean open = stats.hasParentAchievement(one);
                if ((has ? 0 : open ? 1 : 2) != turn) {
                    continue;
                }
                JsonObject entry = new JsonObject();
                entry.addProperty("id", one.name);
                entry.addProperty("name", plain(one));
                entry.addProperty("text", Formatting.strip(one.getDescription()));
                entry.addProperty("done", has);
                entry.addProperty("open", open);
                entry.addProperty("hard", one.isChallenge());
                entry.addProperty("column", one.column);
                entry.addProperty("row", one.row);
                entry.addProperty("after", one.parent == null ? "" : one.parent.name);
                if (one.parent != null) {
                    entry.addProperty("after_name", plain(one.parent));
                    entry.addProperty("after_column", one.parent.column);
                    entry.addProperty("after_row", one.parent.row);
                }
                if (one == AchievementsAndCriterions.EXPLORE_ALL_BIOMES && !has) {
                    biomes(entry);
                }
                picture(entry, one.logo);
                list.add(entry);
                done += has ? 1 : 0;
            }
        }
        all.add("achievements", list);
        all.addProperty("done", done);
        all.addProperty("total", list.size());
        JsonArray main = new JsonArray();
        for (int i = 0; i < PINS.length; i++) {
            JsonObject one = new JsonObject();
            one.addProperty("id", PINS[i][0]);
            one.addProperty("name", PINS[i][1]);
            one.addProperty("value", pinned(stats, i));
            main.add(one);
        }
        all.add("main", main);
        JsonArray went = new JsonArray();
        JsonArray rest = new JsonArray();
        for (Object each : Stats.GENERAL) {
            Stat stat = (Stat) each;
            if (stat.name.startsWith("achievement.") || Arrays.asList(MAIN).contains(stat)) {
                continue;
            }
            boolean way = stat.name.endsWith("OneCm");
            JsonObject one = new JsonObject();
            one.addProperty("name", plain(stat));
            one.addProperty("value", stat.formatValue(stats.getStatLevel(stat)));
            one.addProperty("count", stats.getStatLevel(stat));
            (way ? went : rest).add(one);
        }
        all.add("went", went);
        all.add("rest", rest);
        things(all, stats);
        creatures(all, stats);
        String now = all.toString();
        if (!now.equals(last)) {
            last = now;
            News.next.add("progress", all);
        }
    }

    /** The numbers that can stay on the HUD. The plugin called Statistics has a switch for each, in this order. */
    private static final String[][] PINS = {{"played", "Played"}, {"deaths", "Deaths"}, {"mobs", "Mobs killed"},
        {"players", "Players killed"}, {"travelled", "Travelled"}, {"alive", "Alive for"},
        {"jumps", "Jumps"}, {"dealt", "Damage dealt"}};
    private static final Stat[] MAIN = {Stats.MINUTES_PLAYED, Stats.DEATHS, Stats.MOB_KILLS, Stats.PLAYERS_KILLED, null,
        Stats.TIME_SINCE_DEATH, Stats.JUMPS, Stats.DAMAGE_DEALT};
    /** Bits of those, from the plugin. */
    static int shown;
    private static long asked;

    private static String pinned(StatHandler stats, int which) {
        Stat stat = MAIN[which];
        if (stat == Stats.MINUTES_PLAYED || stat == Stats.TIME_SINCE_DEATH) {
            // Despite its name it counts the game's steps.
            int minutes = stats.getStatLevel(stat) / 1200;
            return minutes < 60 ? minutes + " min" : minutes / 60 + " h " + minutes % 60 + " min";
        }
        if (stat != null) {
            return stat.formatValue(stats.getStatLevel(stat));
        }
        int far = 0;
        for (Object each : Stats.GENERAL) {
            // Falling isn't travelling.
            if (((Stat) each).name.endsWith("OneCm") && each != Stats.CM_FALLEN) {
                far += stats.getStatLevel((Stat) each);
            }
        }
        return Stats.CM_WALKED.formatValue(far);
    }

    /** What the HUD shows of them. The world or server only tells after being asked. */
    static JsonArray pinned(MinecraftClient client) {
        int which = (int) Plugins.get(shown, 0);
        if (which == 0) {
            return null;
        }
        long now = System.currentTimeMillis();
        if (now - asked > 30000) {
            asked = now;
            client.player.networkHandler.sendPacket(
                    new ClientStatusC2SPacket(ClientStatusC2SPacket.Mode.REQUEST_STATS));
        }
        JsonArray all = new JsonArray();
        for (int i = 0; i < PINS.length; i++) {
            if ((which >> i & 1) != 0) {
                JsonObject one = new JsonObject();
                one.addProperty("name", PINS[i][1]);
                one.addProperty("value", pinned(client.player.getStatHandler(), i));
                all.add(one);
            }
        }
        return all;
    }

    /** Servers only tell how often something was done, so this is for the player's own worlds. */
    private static void biomes(JsonObject entry) {
        MinecraftClient client = MinecraftClient.getInstance();
        ServerPlayerEntity host = client.getServer() == null ? null
                : client.getServer().getPlayerManager().getPlayer(client.player.getUuid());
        if (host == null) {
            return;
        }
        JsonSet been = host.getStatHandler().getStat(AchievementsAndCriterions.EXPLORE_ALL_BIOMES);
        List<String> left = new ArrayList<String>();
        for (Object each : Biome.BIOMESET) {
            if (been == null || !been.contains(((Biome) each).name)) {
                left.add(((Biome) each).name.replaceAll("([a-z])([A-Z])", "$1 $2"));
            }
        }
        Collections.sort(left);
        amount(entry, "Still to find", Biome.BIOMESET.size(), left, 99);
    }

    private static void amount(JsonObject to, String title, int all, List<String> left, int most) {
        StringBuilder words = new StringBuilder();
        for (String each : left.subList(0, Math.min(left.size(), most))) {
            words.append(words.length() == 0 ? "" : ", ").append(each);
        }
        to.addProperty("have", all - left.size());
        to.addProperty("all", all);
        to.addProperty("left_title", title);
        to.addProperty("left", words.toString());
        to.addProperty("more", Math.max(0, left.size() - most));
    }

    /** Every block and item that was mined, made, used or worn out, and which food was never eaten. */
    private static void things(JsonObject to, StatHandler stats) {
        JsonArray list = new JsonArray();
        List<String> uneaten = new ArrayList<String>();
        int foods = 0;
        for (Object each : Item.REGISTRY) {
            Item item = (Item) each;
            int id = Item.getRawId(item);
            if (id <= 0) {
                continue;
            }
            ItemStack stack = new ItemStack(item);
            int mined = item instanceof BlockItem ? count(stats, Stats.BLOCK_STATS, id) : 0;
            int crafted = count(stats, Stats.CRAFTING_STATS, id);
            int used = count(stats, Stats.USED, id);
            int broken = count(stats, Stats.BROKEN, id);
            if (item instanceof FoodItem) {
                foods++;
                if (used == 0) {
                    uneaten.add(Formatting.strip(stack.getCustomName()));
                }
            }
            if (mined + crafted + used + broken == 0) {
                continue;
            }
            JsonObject one = new JsonObject();
            one.addProperty("name", Formatting.strip(stack.getCustomName()));
            one.addProperty("kind", item instanceof BlockItem ? "Blocks" : item instanceof FoodItem ? "Food"
                    : item.getMaxDamage() > 0 ? "Tools and armor" : "Other");
            one.addProperty("mined", mined);
            one.addProperty("crafted", crafted);
            one.addProperty("used", used);
            one.addProperty("broken", broken);
            one.addProperty("total", mined + crafted + used + broken);
            JsonObject say = new JsonObject();
            say.addProperty("mined", say(mined));
            say.addProperty("crafted", say(crafted));
            say.addProperty("used", say(used));
            say.addProperty("broken", say(broken));
            say.addProperty("total", say(mined + crafted + used + broken));
            one.add("say", say);
            one.addProperty("how", how(mined, crafted, used, broken));
            picture(one, stack);
            list.add(one);
        }
        to.add("items", list);
        JsonObject food = new JsonObject();
        amount(food, "Not yet", foods, uneaten, 4);
        to.add("food", food);
    }

    private static String how(int... counts) {
        String[] names = {"mined", "crafted", "used", "worn out"};
        StringBuilder words = new StringBuilder();
        for (int i = 0; i < names.length; i++) {
            if (counts[i] > 0) {
                words.append(words.length() == 0 ? "" : ", ").append(names[i]).append(' ').append(say(counts[i]));
            }
        }
        return words.substring(0, 1).toUpperCase(Locale.ROOT) + words.substring(1);
    }

    private static String say(int count) {
        return String.format(Locale.US, "%,d", count);
    }

    private static int count(StatHandler stats, Stat[] all, int id) {
        // Dirt, grass and farmland share one, and so do lit and unlit furnaces.
        return id < all.length && all[id] instanceof CraftingStat
                && Item.getRawId(((CraftingStat) all[id]).getItem()) == id ? stats.getStatLevel(all[id]) : 0;
    }

    private static void creatures(JsonObject to, StatHandler stats) {
        JsonArray list = new JsonArray();
        List<String> left = new ArrayList<String>();
        int monsters = 0;
        for (Object each : EntityType.SPAWN_EGGS.values()) {
            EntityType.SpawnEggData mob = (EntityType.SpawnEggData) each;
            String name = I18n.translate("entity." + EntityType.getEntityName(mob.id) + ".name");
            int killed = stats.getStatLevel(mob.killEntityStat);
            int by = stats.getStatLevel(mob.killedByEntityStat);
            Class<?> kind = Reach.<Map<Integer, Class<?>>>get(null, EntityType.class, "e").get(mob.id);
            if (kind != null && Monster.class.isAssignableFrom(kind)) {
                monsters++;
                if (killed == 0) {
                    left.add(name);
                }
            }
            if (killed + by > 0) {
                JsonObject one = new JsonObject();
                one.addProperty("id", mob.id);
                one.addProperty("name", name);
                one.addProperty("killed", killed);
                one.addProperty("by", by);
                one.addProperty("say", say(killed));
                list.add(one);
            }
        }
        to.add("mobs", list);
        JsonObject hunted = new JsonObject();
        amount(hunted, "Not yet", monsters, left, 4);
        to.add("hunted", hunted);
    }

    /** One of each kind that the page shows. They only stand there and never get into the world. */
    private static final Map<Integer, Entity> MOBS = new HashMap<Integer, Entity>();

    /** Draw a creature as large as fits. */
    static void mob(MinecraftClient client, int id, float wide, float high) {
        if (client.world == null) {
            return;
        }
        Entity who = MOBS.get(id);
        if (who == null || who.world != client.world) {
            who = EntityType.createInstanceFromRawId(id, client.world);
            MOBS.put(id, who);
        }
        if (!(who instanceof LivingEntity)) {
            return;
        }
        // Wings, tails and tentacles stand out further than the game says a creature is wide.
        boolean squid = who instanceof SquidEntity;
        boolean ghast = who instanceof GhastEntity;
        float size = Math.min(high / (who.height * (squid ? 2.6f : ghast ? 1.9f : 1.35f)), wide / (Math.max(who.width, 0.6f) * 1.7f));
        GlStateManager.translate(0, 0, 100);
        GlStateManager.enableDepthTest();
        SurvivalInventoryScreen.renderEntity((int) (wide / 2), (int) (high / 2 + size * who.height * (squid ? 0 : ghast ? 0.15f : 0.52f)), (int) size,
                -30, -10, (LivingEntity) who);
        GlStateManager.enableRescaleNormal();
        DiffuseLighting.enable();
    }
}
