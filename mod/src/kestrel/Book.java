package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.hud.InGameHud;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.network.ServerInfo;
import net.minecraft.scoreboard.ScoreboardObjective;
import net.minecraft.text.ClickEvent;
import net.minecraft.text.Text;
import net.minecraft.text.TranslatableText;

/** Tells Sparrow's library what it keeps for the player: where they are, chat, results and screenshots. */
final class Book {
    private static final int HIDE = 1;
    private static final int USE = 2;

    /** The connection to the world that is open. Each world and server has its own. */
    private static Object joined;
    private static String title = "";
    /** The world and the name of the scoreboard that the library knows of. */
    private static Object world;
    private static String board = "";

    private Book() {}

    static JsonObject about(String what) {
        JsonObject news = new JsonObject();
        // The library knows these messages by their first name.
        news.addProperty("book", what);
        news.addProperty("today", new SimpleDateFormat("yyyy-MM-dd", Locale.ENGLISH).format(new Date()));
        return news;
    }

    /** Runs with every frame. */
    static void look(MinecraftClient client) {
        Object now = client.world == null || client.player == null || Replay.on() ? null : client.player.networkHandler;
        if (now != joined) {
            joined = now;
            if (now == null) {
                Hypixel.left();
                Native.tell(about("left").toString());
            } else if (client.isIntegratedServerRunning() && client.getServer() != null) {
                enter(client.getServer().getLevelName(), null, client.getServer().getServerName());
            } else {
                ServerInfo server = client.getCurrentServerEntry();
                String address = server == null ? "" : server.address;
                enter(null, address, server == null || server.name == null || server.name.isEmpty() ? address : server.name);
            }
        }
        if (now != null) {
            Hypixel.look(client);
            if (client.world != world) {
                // Networks move the player between servers, and each match has a world of its own.
                world = client.world;
                Native.tell(about("arrived").toString());
            }
            ScoreboardObjective side = Parts.side(client);
            String name = side == null ? "" : side.getDisplayName();
            if (!name.equals(board)) {
                board = name;
                JsonObject news = about("plays");
                news.addProperty("text", name.replaceAll("\u00a7.", ""));
                Native.tell(news.toString());
            }
            String shown = Reach.get(client.inGameHud, InGameHud.class, "x");
            shown = shown == null ? "" : shown;
            if (!shown.equals(title)) {
                title = shown;
                if (!shown.isEmpty()) {
                    JsonObject news = about("title");
                    news.addProperty("text", shown.replaceAll("\u00a7.", ""));
                    Native.tell(news.toString());
                }
            }
        }
    }

    static void enter(String world, String server, String name) {
        JsonObject news = about("joined");
        if (server == null) {
            news.addProperty("world", world);
        } else {
            news.addProperty("server", server);
        }
        news.addProperty("name", name);
        if (Native.tell(news.toString()) == USE) {
            final double id = Double.parseDouble(Native.read());
            // Between two frames, where the game changes its options itself.
            Requests.away(new Runnable() {
                @Override
                public void run() {
                    MinecraftClient.getInstance().submit(new Runnable() {
                        @Override
                        public void run() {
                            use(id);
                        }
                    });
                }
            });
        }
    }

    private static void use(double id) {
        if (!Hooks.ready) {
            return;
        }
        try {
            Requests.use(MinecraftClient.getInstance(), id);
            JsonObject news = about("switched");
            news.addProperty("id", id);
            Native.tell(news.toString());
        } catch (Throwable problem) {
            Hooks.stop(problem);
        }
    }

    /** A message for the chat. Answers whether the player hides messages like it. */
    static boolean chat(MinecraftClient client, Text text) {
        String key = text instanceof TranslatableText ? ((TranslatableText) text).getKey() : "";
        Object[] with = text instanceof TranslatableText ? ((TranslatableText) text).getArgs() : new Object[0];
        if (key.equals("screenshot.success") && with.length > 0) {
            JsonObject news = about("shot");
            news.addProperty("file", with[0] instanceof Text ? ((Text) with[0]).asUnformattedString() : String.valueOf(with[0]));
            Native.tell(news.toString());
        }
        String said = text.asUnformattedString().replaceAll("\u00a7.", "");
        if (said.trim().isEmpty()) {
            return false;
        }
        if (key.startsWith("death.") && with.length > 0 && with[0] instanceof Text) {
            News.death(client, ((Text) with[0]).asUnformattedString().replaceAll("\u00a7.", ""), said);
        }
        boolean person = key.startsWith("chat.type.") || key.equals("commands.message.display.incoming");
        String by = !person || with.length == 0 ? writer(client, said) : (with[0] instanceof Text
                ? ((Text) with[0]).asUnformattedString() : String.valueOf(with[0])).replaceAll("\u00a7.", "");
        JsonObject news = about("chat");
        news.addProperty("time", new SimpleDateFormat("H:mm", Locale.ENGLISH).format(new Date()));
        news.addProperty("text", said);
        news.addProperty("by", by);
        news.addProperty("own", key.startsWith("screenshot."));
        if (!by.isEmpty() && client.player != null) {
            news.addProperty("face", Players.face(client.player.networkHandler.getPlayerListEntry(by)));
        }
        JsonArray commands = new JsonArray();
        for (Object each : text) {
            ClickEvent click = ((Text) each).getStyle().getClickEvent();
            if (click != null && click.getAction() == ClickEvent.Action.RUN_COMMAND && commands.size() < 16) {
                commands.add(new JsonPrimitive(click.getValue()));
            }
        }
        if (commands.size() > 0) {
            news.add("commands", commands);
        }
        news.addProperty("me", client.getSession().getUsername());
        Talk.add(client, news, text);
        return Native.tell(news.toString()) == HIDE;
    }

    /** Servers write names in their own way. It is the last name of someone here before the message begins. */
    private static String writer(MinecraftClient client, String said) {
        int end = -1;
        for (char mark : new char[] {':', '\u00bb', '>'}) {
            int at = said.indexOf(mark);
            end = at > 0 && at < 80 && (end < 0 || at < end) ? at : end;
        }
        if (end < 0 || client.player == null) {
            return "";
        }
        String[] words = said.substring(0, end).split("[^A-Za-z0-9_]+");
        for (int i = words.length - 1; i >= 0; i--) {
            for (Object each : client.player.networkHandler.getPlayerList()) {
                String name = ((PlayerListEntry) each).getProfile().getName();
                if (name != null && name.equalsIgnoreCase(words[i])) {
                    return name;
                }
            }
        }
        return "";
    }
}
