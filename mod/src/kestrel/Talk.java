package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.option.GameOptions;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.text.ClickEvent;
import net.minecraft.text.Text;

/**
 * The messages, for Kestrel's own chat. The game keeps its list too, but only
 * draws it with its own HUD. What a click or the pointer finds in a message
 * stays here, so that the game answers it.
 */
final class Talk {
    /** What Kestrel's library calls the part of a message below the pointer. */
    static final int LINE = 6;
    private static final int MOST = 5000;

    /** The parts of each message, by its number. A part can take several runs. */
    private static final Map<Integer, List<Text>> PARTS = new LinkedHashMap<Integer, List<Text>>() {
        private static final long serialVersionUID = 1;

        @Override
        protected boolean removeEldestEntry(Map.Entry<Integer, List<Text>> eldest) {
            return size() > MOST;
        }
    };
    private static int last;
    private static int line = -1;
    private static int run;

    private Talk() {}

    static void add(MinecraftClient client, JsonObject news, Text text) {
        List<Text> parts = new ArrayList<Text>();
        JsonArray runs = new JsonArray();
        for (Object each : text) {
            Text part = (Text) each;
            String words = part.getStyle().asString() + part.computeValue();
            if (!client.options.chatColor) {
                words = words.replaceAll("\u00a7[0-9a-fA-F]", "");
            }
            ClickEvent click = part.getStyle().getClickEvent();
            boolean link = click != null && click.getAction() == ClickEvent.Action.OPEN_URL;
            for (JsonElement one : Views.spans(words, 0xffffff)) {
                if (link) {
                    one.getAsJsonObject().addProperty("under", true);
                }
                runs.add(one);
                parts.add(part);
            }
        }
        PARTS.put(++last, parts);
        news.addProperty("id", last);
        news.add("runs", runs);
    }

    static void clear() {
        PARTS.clear();
        Players.forget();
        Native.tell(Book.about("chat_cleared").toString());
    }

    static void over(int which, int part) {
        line = which;
        run = part;
    }

    /** The part of a message below the pointer, or nothing. */
    static Text pointed() {
        List<Text> parts = PARTS.get(line);
        return parts == null || run < 0 || run >= parts.size() ? null : parts.get(run);
    }

    /** How the player wants to see messages. */
    static void look(ByteBuffer b, GameOptions o) {
        b.putFloat(o.chatWidth * 280 + 40).putFloat(o.chatHeightUnfocused * 160 + 20)
                .putFloat(o.chatHeightFocused * 160 + 20).putFloat(o.chatScale).putFloat(o.chatOpacity * 0.9f + 0.1f);
        Native.on(o.chatVisibilityType == PlayerEntity.ChatVisibilityType.HIDDEN
                || Parts.chats(MinecraftClient.getInstance()));
    }
}
