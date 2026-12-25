package kestrel;

import com.google.common.collect.Ordering;
import com.google.gson.JsonArray;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.hud.PlayerListHud;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.util.Window;
import net.minecraft.scoreboard.ScoreboardCriterion;
import net.minecraft.scoreboard.ScoreboardObjective;
import net.minecraft.text.Text;
import net.minecraft.world.level.LevelInfo;

/** Who is playing, shown while the key for it is held. */
final class Players {
    /** As many as the game shows. */
    private static final int MOST = 80;

    /** Whether the theme in use shows the list. */
    static boolean on;
    /** In the order of the list, for the pictures of their heads. */
    static List<PlayerListEntry> all = new ArrayList<PlayerListEntry>();

    private static JsonObject next;
    private static String last = "";
    private static boolean held;

    /** Those who wrote in the chat. Their numbers start where the list's end. */
    private static final List<PlayerListEntry> FACES = new ArrayList<PlayerListEntry>();
    private static final int FACE = 1000;

    private Players() {}

    /** The number of someone's head for a theme, or -1. */
    static int face(PlayerListEntry who) {
        if (who == null) {
            return -1;
        }
        for (int i = 0; i < FACES.size(); i++) {
            if (FACES.get(i).getProfile().getId().equals(who.getProfile().getId())) {
                FACES.set(i, who);
                return FACE + i;
            }
        }
        // shortcut: after this many, new ones have no face until the chat starts over.
        if (FACES.size() >= 500) {
            return -1;
        }
        FACES.add(who);
        return FACE + FACES.size() - 1;
    }

    static void forget() {
        FACES.clear();
    }

    static PlayerListEntry head(int id) {
        List<PlayerListEntry> from = id >= FACE ? FACES : all;
        int at = id >= FACE ? id - FACE : id;
        return at >= 0 && at < from.size() ? from.get(at) : null;
    }

    static void seen(MinecraftClient client, Object list, Object scores) {
        held = true;
        Ordering<PlayerListEntry> order = Reach.get(null, PlayerListHud.class, "a");
        List<PlayerListEntry> now = new ArrayList<PlayerListEntry>();
        for (Object each : client.player.networkHandler.getPlayerList()) {
            now.add((PlayerListEntry) each);
        }
        now = order.sortedCopy(now);
        int count = now.size();
        all = now.subList(0, Math.min(MOST, count));
        ScoreboardObjective objective = (ScoreboardObjective) scores;
        JsonArray entries = new JsonArray();
        boolean hearts = objective != null
                && objective.getRenderType() == ScoreboardCriterion.RenderType.HEARTS;
        int wide = 0;
        int points = 0;
        for (PlayerListEntry each : all) {
            JsonObject one = new JsonObject();
            boolean away = each.getGameMode() == LevelInfo.GameMode.SPECTATOR;
            one.add("name", Views.spans(((PlayerListHud) list).getPlayerName(each), Parts.classic ? 0xffffff : 0xf5f6f9));
            one.addProperty("ping", each.getLatency());
            one.addProperty("away", away);
            one.addProperty("own", each.getProfile().getId().equals(client.player.getUuid()));
            one.addProperty("score", objective == null || away ? "" : String.valueOf(objective.getScoreboard()
                    .getPlayerScore(each.getProfile().getName(), objective).getScore()));
            entries.add(one);
            String name = ((PlayerListHud) list).getPlayerName(each);
            wide = Math.max(wide, client.textRenderer.getStringWidth(name));
            points = Math.max(points, client.textRenderer.getStringWidth(" " + one.get("score").getAsString()));
        }
        next = new JsonObject();
        next.addProperty("count", count);
        next.add("all", entries);
        // How the game itself lays the list out, in its own pixels.
        next.addProperty("wide", wide);
        next.addProperty("points", objective == null ? 0 : hearts ? 90 : points);
        next.addProperty("hearts", hearts);
        next.addProperty("heads", client.isIntegratedServerRunning()
                || client.getNetworkHandler().getClientConnection().isEncrypted());
        next.add("above", lines(client, Reach.<Text>get(list, PlayerListHud.class, "i")));
        next.add("below", lines(client, Reach.<Text>get(list, PlayerListHud.class, "h")));
    }

    private static JsonArray lines(MinecraftClient client, Text text) {
        JsonArray all = new JsonArray();
        if (text != null && !text.asUnformattedString().trim().isEmpty()) {
            int room = new Window(client).getWidth() - 50;
            for (Object line : client.textRenderer.wrapLines(text.asFormattedString(), room)) {
                all.add(Views.spans((String) line, Parts.classic ? 0xffffff : 0xf5f6f9));
            }
        }
        return all;
    }

    /** Runs with every frame of the HUD. */
    static void tell() {
        String now = held && next != null ? next.toString() : "";
        held = false;
        if (now.equals(last)) {
            return;
        }
        last = now;
        JsonObject news = new JsonObject();
        news.add("players", now.isEmpty() ? JsonNull.INSTANCE : next);
        Native.tell(news.toString());
    }
}
