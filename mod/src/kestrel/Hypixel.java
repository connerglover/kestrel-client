package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import net.minecraft.block.Block;
import net.minecraft.block.Blocks;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.inventory.Inventory;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.nbt.NbtList;
import net.minecraft.scoreboard.ScoreboardObjective;
import net.minecraft.scoreboard.Team;
import net.minecraft.util.DyeColor;
import net.minecraft.util.Formatting;

/**
 * What Kestrel's library reads for the plugin Hypixel, and ways to finish Hypixel's commands, since its own
 * server suggests only names of players.
 */
final class Hypixel {
    private static final String[] PLAY = ("arcade_bounty_hunters arcade_creeper_attack arcade_day_one arcade_dragon_wars "
            + "arcade_ender_spleef arcade_farm_hunt arcade_football arcade_galaxy_wars arcade_hide_and_seek_party_pooper "
            + "arcade_hide_and_seek_prop_hunt arcade_hole_in_the_wall arcade_mini_walls arcade_party_games_1 "
            + "arcade_pixel_party arcade_simon_says arcade_throw_out arcade_zombies_alien_arcadium arcade_zombies_bad_blood "
            + "arcade_zombies_dead_end bedwars_eight_one bedwars_eight_two bedwars_four_three bedwars_four_four "
            + "bedwars_two_four blitz_solo_normal blitz_teams_normal build_battle_guess_the_build build_battle_solo_normal "
            + "build_battle_solo_pro build_battle_teams_normal duels_blitz_duel duels_bow_duel duels_boxing_duel "
            + "duels_bridge_doubles duels_bridge_duel duels_bridge_four duels_classic_duel duels_combo_duel duels_mw_duel "
            + "duels_op_doubles duels_op_duel duels_parkour_eight duels_potion_duel duels_sumo_duel duels_sw_doubles "
            + "duels_sw_duel duels_uhc_doubles duels_uhc_duel duels_uhc_four mcgo_deathmatch mcgo_normal mega_normal "
            + "murder_assassins murder_classic murder_double_up murder_infection pit solo_insane solo_normal speed_solo_normal "
            + "speed_team_normal super_smash_solo_normal teams_insane teams_normal tnt_bowspleef tnt_capture tnt_pvprun "
            + "tnt_tntag tnt_tntrun uhc_solo uhc_teams").split(" ");
    private static final String[] PARTY = ("accept challenge chat demote disband invite kick kickoffline leave list mute poll "
            + "promote settings transfer warp").split(" ");
    private static final String[] FRIEND = "accept add best deny help list nickname notifications remove removeall requests"
            .split(" ");
    private static final String[] GUILD = ("accept chat create demote disband discord info invite kick leave list log member "
            + "motd mute notifications onlinemode party promote quest rename setrank slow tag toggle top transfer unmute")
            .split(" ");

    /** Whether the scoreboard says that this is Hypixel. */
    static boolean here;
    private static String last = "";
    private static long next;

    private Hypixel() {}

    static void left() {
        here = false;
        last = "";
    }

    /** What stands around the picture, a few times in a second. */
    static void look(MinecraftClient client) {
        long now = MinecraftClient.getTime();
        if (now < next) {
            return;
        }
        next = now + 250;
        JsonObject news = Book.about("skyblock");
        ScoreboardObjective side = Parts.side(client);
        List<String> lines = side == null ? new ArrayList<String>() : Parts.lines(side);
        boolean found = false;
        for (String line : lines) {
            // Its address has a picture of its own in the middle, which the game has no letter for.
            found |= line.replaceAll("\u00a7.|\u26bd|[^\\x{0}-\\x{ffff}]", "").trim().endsWith("hypixel.net");
        }
        here = found;
        if (found) {
            // SkyBlock's own plugins are only in the newer game.
            boolean sky = Formatting.strip(side.getDisplayName()).toUpperCase(Locale.ENGLISH).contains("SKYBLOCK");
            news.addProperty("title", sky ? "" : side.getDisplayName());
            news.add("side", list(sky ? lines.subList(lines.size() - 1, lines.size()) : lines));
            List<String> names = new ArrayList<String>();
            for (Object each : client.player.networkHandler.getPlayerList()) {
                PlayerListEntry one = (PlayerListEntry) each;
                names.add(one.getDisplayName() != null ? one.getDisplayName().asFormattedString()
                        : Team.decorateName(one.getScoreboardTeam(), one.getProfile().getName()));
            }
            news.add("tab", list(names));
            news.add("carries", bag(client));
        }
        String said = news.toString();
        if (found || !last.isEmpty()) {
            if (!said.equals(last)) {
                Native.tell(said);
            }
            last = found ? said : "";
        }
    }

    private static JsonArray list(List<String> all) {
        JsonArray list = new JsonArray();
        for (String one : all) {
            list.add(new JsonPrimitive(one));
        }
        return list;
    }

    /** Its kind as the newer game calls it, its name and how many there are. */
    private static JsonArray thing(ItemStack stack) {
        JsonArray one = new JsonArray();
        String kind = stack == null ? "" : String.valueOf(Item.REGISTRY.getIdentifier(stack.getItem())).replace("minecraft:", "");
        if (stack != null && Block.getBlockFromItem(stack.getItem()) == Blocks.STAINED_GLASS_PANE) {
            kind = DyeColor.byId(stack.getData()).asString() + "_" + kind;
        }
        one.add(new JsonPrimitive(kind));
        one.add(new JsonPrimitive(stack == null ? "" : stack.getCustomName()));
        one.add(new JsonPrimitive(stack == null ? 0 : stack.count));
        return one;
    }

    private static JsonArray bag(MinecraftClient client) {
        JsonArray all = new JsonArray();
        for (ItemStack stack : client.player.inventory.main) {
            all.add(thing(stack));
        }
        return all;
    }

    /** A menu of the server, for which the library may have a page. */
    static JsonObject menu(MinecraftClient client, Inventory inside) {
        JsonObject menu = new JsonObject();
        menu.addProperty("title", inside.getName().asUnformattedString());
        JsonArray slots = new JsonArray();
        for (int i = 0; i < inside.getInvSize(); i++) {
            ItemStack stack = inside.getInvStack(i);
            if (stack == null) {
                slots.add(JsonNull.INSTANCE);
                continue;
            }
            JsonArray one = thing(stack);
            JsonArray lore = new JsonArray();
            if (stack.getNbt() != null) {
                NbtList lines = stack.getNbt().getCompound("display").getList("Lore", 8);
                for (int line = 0; line < lines.size(); line++) {
                    lore.add(new JsonPrimitive(lines.getString(line)));
                }
            }
            one.add(lore);
            slots.add(one);
        }
        menu.add("slots", slots);
        // What is affordable changes with it.
        menu.add("carries", bag(client));
        return menu;
    }

    /** What can stand in the place of the last word, or nothing to let the server answer. */
    static List<String> ideas(MinecraftClient client, String said) {
        List<String> found = new ArrayList<String>();
        String[] words = said.toLowerCase(Locale.ENGLISH).split(" ", -1);
        String at = client.getCurrentServerEntry() == null || client.isInSingleplayer() ? ""
                : client.getCurrentServerEntry().address.toLowerCase(Locale.ENGLISH).replaceFirst(":\\d+$", "");
        if (words.length != 2 || !(at.equals("hypixel.net") || at.endsWith(".hypixel.net"))) {
            return found;
        }
        String first = words[0];
        String[] all = first.equals("/play") ? PLAY : first.equals("/p") || first.equals("/party") ? PARTY
                : first.equals("/f") || first.equals("/friend") ? FRIEND
                : first.equals("/g") || first.equals("/guild") ? GUILD : new String[0];
        for (String one : all) {
            // The middle counts too, so that "sumo" finds duels_sumo_duel.
            if (first.equals("/play") ? one.contains(words[1]) : one.startsWith(words[1])) {
                found.add(one);
            }
        }
        return found;
    }
}
