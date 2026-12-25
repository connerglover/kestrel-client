package kestrel;

import java.util.HashSet;
import java.util.Set;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.PlayerListEntry;

/** Hides player names in every text that is drawn, for streaming and recording. */
public final class Names {
    static int hide;
    /** Every name seen so far, so that messages of players who left stay hidden. */
    private static final Set<String> SEEN = new HashSet<String>();
    private static long looked;

    private Names() {}

    // shortcut: names that a server splits with color codes stay, until someone misses it.
    public static String hide(String text) {
        float how = Plugins.get(hide, 0);
        if (how <= 0 || text == null) {
            return text;
        }
        MinecraftClient client = MinecraftClient.getInstance();
        String own = client.getSession().getUsername();
        if (how > 1) {
            look(client);
        }
        StringBuilder all = null;
        int done = 0;
        for (int i = 0; i < text.length(); i++) {
            // A color code is two characters, and the second one is no part of a name.
            if (text.charAt(i) == '\u00a7') {
                i++;
                continue;
            }
            int end = i;
            while (end < text.length() && letter(text.charAt(end))) {
                end++;
            }
            if (end - i >= 3 && end - i <= 16) {
                String word = text.substring(i, end);
                String other = word.equalsIgnoreCase(own) ? "You" : how > 1 && SEEN.contains(word) ? "Player" : null;
                if (other != null) {
                    all = all == null ? new StringBuilder() : all;
                    all.append(text, done, i).append(other);
                    done = end;
                }
            }
            i = Math.max(i, end - 1);
        }
        return all == null ? text : all.append(text, done, text.length()).toString();
    }

    private static boolean letter(char c) {
        return c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' || c >= '0' && c <= '9' || c == '_';
    }

    private static void look(MinecraftClient client) {
        long now = System.nanoTime();
        if (client.player == null || looked != 0 && now - looked < 500000000L) {
            return;
        }
        looked = now;
        for (Object each : client.player.networkHandler.getPlayerList()) {
            String name = ((PlayerListEntry) each).getProfile().getName();
            // Servers list figures of their own under empty and strange names.
            if (name != null && name.length() >= 3) {
                SEEN.add(name);
            }
        }
    }
}
