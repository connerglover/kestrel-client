package kestrel;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import net.minecraft.client.MinecraftClient;

/** Ways to finish Hypixel's commands, since its own server suggests only names of players. */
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

    private Hypixel() {}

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
