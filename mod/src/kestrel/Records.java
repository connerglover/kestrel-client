package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import net.minecraft.advancement.Achievement;
import net.minecraft.advancement.AchievementsAndCriterions;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.resource.language.I18n;
import net.minecraft.entity.EntityType;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.network.packet.c2s.play.ClientStatusC2SPacket;
import net.minecraft.stat.CraftingStat;
import net.minecraft.stat.Stat;
import net.minecraft.stat.StatHandler;
import net.minecraft.stat.Stats;
import net.minecraft.util.Formatting;

/** Achievements and statistics, for a page of the pause menu. */
final class Records {
    private static final int MOST = 40;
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
                entry.addProperty("name", plain(one));
                entry.addProperty("text", Formatting.strip(one.getDescription()));
                entry.addProperty("done", has);
                entry.addProperty("open", open);
                picture(entry, one.logo);
                list.add(entry);
                done += has ? 1 : 0;
            }
        }
        all.add("achievements", list);
        all.addProperty("done", done);
        all.addProperty("total", list.size());
        JsonArray groups = new JsonArray();
        List<Object[]> rows = new ArrayList<Object[]>();
        for (Object each : Stats.GENERAL) {
            Stat stat = (Stat) each;
            rows.add(new Object[] {plain(stat), stats.getStatLevel(stat), stat.formatValue(stats.getStatLevel(stat)),
                null});
        }
        groups.add(group("General", rows, false));
        groups.add(group("Mined", items(stats, Stats.BLOCK_STATS), true));
        groups.add(group("Crafted", items(stats, Stats.CRAFTING_STATS), true));
        groups.add(group("Used", items(stats, Stats.USED), true));
        groups.add(group("Broken", items(stats, Stats.BROKEN), true));
        rows = new ArrayList<Object[]>();
        for (Object each : EntityType.SPAWN_EGGS.values()) {
            EntityType.SpawnEggData mob = (EntityType.SpawnEggData) each;
            int killed = stats.getStatLevel(mob.killEntityStat);
            int by = stats.getStatLevel(mob.killedByEntityStat);
            if (killed + by > 0) {
                rows.add(new Object[] {I18n.translate("entity." + EntityType.getEntityName(mob.id) + ".name"),
                    killed + by, "Killed " + killed + (by > 0 ? ", killed you " + by : ""), null});
            }
        }
        groups.add(group("Creatures", rows, true));
        all.add("stats", groups);
        String now = all.toString();
        if (!now.equals(last)) {
            last = now;
            News.next.add("progress", all);
        }
    }

    private static List<Object[]> items(StatHandler stats, Stat[] all) {
        List<Object[]> rows = new ArrayList<Object[]>();
        for (Stat stat : all) {
            int count = stat == null ? 0 : stats.getStatLevel(stat);
            if (count > 0 && stat instanceof CraftingStat) {
                ItemStack stack = new ItemStack(((CraftingStat) stat).getItem());
                rows.add(new Object[] {Formatting.strip(stack.getCustomName()), count, stat.formatValue(count), stack});
            }
        }
        return rows;
    }

    private static JsonObject group(String name, List<Object[]> rows, boolean most) {
        if (most) {
            Collections.sort(rows, new Comparator<Object[]>() {
                @Override
                public int compare(Object[] a, Object[] b) {
                    return (Integer) b[1] - (Integer) a[1];
                }
            });
        }
        JsonArray list = new JsonArray();
        for (Object[] row : rows.subList(0, Math.min(rows.size(), MOST))) {
            JsonObject one = new JsonObject();
            one.addProperty("name", (String) row[0]);
            one.addProperty("value", (String) row[2]);
            picture(one, (ItemStack) row[3]);
            list.add(one);
        }
        JsonObject all = new JsonObject();
        all.addProperty("label", name);
        all.add("rows", list);
        return all;
    }
}
