// SPDX-License-Identifier: GPL-3.0-only
package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.URI;
import java.net.UnknownHostException;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.Enumeration;
import java.util.List;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.ConfirmChatLinkScreen;
import net.minecraft.client.gui.screen.ConnectScreen;
import net.minecraft.client.gui.screen.DisconnectedScreen;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.screen.TitleScreen;
import net.minecraft.client.gui.widget.IdentifiableBooleanConsumer;
import net.minecraft.client.network.MultiplayerServerListPinger;
import net.minecraft.client.network.ServerInfo;
import net.minecraft.client.resource.language.I18n;
import net.minecraft.nbt.NbtIo;
import net.minecraft.text.LiteralText;
import net.minecraft.text.Text;
import net.minecraft.text.TranslatableText;
import net.minecraft.util.Formatting;

/** Why a connection ended or a world doesn't open, and what the player can do about it. */
final class Lost {
    /** The game asks this one itself whenever somebody joins an online server. */
    private static final String KNOWN = "sessionserver.mojang.com";
    private static final Pattern LINK = Pattern.compile("(?i)\\b(?:https?://)?(?:[a-z0-9-]+\\.)+[a-z]{2,}(?:/[^\\s]*)?");

    /** The screen this is about. */
    private static Object of;
    private static String why = "";
    private static String title = "";
    private static String text = "";
    private static String own = "";
    private static String address = "";
    private static String time = "";
    private static String played = "";
    private static JsonArray lines = new JsonArray();
    private static final List<String> LINKS = new ArrayList<String>();
    private static ServerInfo server;
    /** The folder of a world that can't be read, its newest copy, and what is known about that. */
    private static String world = "";
    private static File backup;

    private static volatile boolean back;
    private static volatile int ping;
    private static volatile boolean offline;
    private static volatile Thread asking;
    private static long asked;
    private static boolean looked;
    private static final MultiplayerServerListPinger PINGER = new MultiplayerServerListPinger();

    private Lost() {}

    // ---------- What happened ----------

    /** A world whose files can't be read. The game itself would crash. */
    static void damaged(MinecraftClient client, String folder) {
        DisconnectedScreen screen = new DisconnectedScreen(new TitleScreen(), "connect.failed",
                new LiteralText("The world's level.dat can't be read."));
        fresh(screen);
        why = "damaged";
        world = folder;
        title = folder + " can’t be opened";
        text = "A part of its files is damaged. Kestrel changed nothing in them.";
        own = "level.dat can’t be read";
        backup = newest(client, folder);
        client.setScreen(screen);
    }

    private static void fresh(Object screen) {
        of = screen;
        server = null;
        world = address = played = why = title = text = own = "";
        backup = null;
        lines = new JsonArray();
        LINKS.clear();
        back = offline = looked = false;
        ping = 0;
        asked = System.currentTimeMillis();
        time = new SimpleDateFormat("h:mm a", Locale.ENGLISH).format(new Date());
    }

    private static void read(MinecraftClient client, DisconnectedScreen screen) {
        long joined = Way.joined;
        Way.joined = 0;
        fresh(screen);
        server = client.getCurrentServerEntry() != null || joined == 0 ? client.getCurrentServerEntry() : Way.server;
        address = server == null ? "" : server.address;
        String name = server == null ? "The server" : server.name;
        Text reason = Reach.get(screen, DisconnectedScreen.class, "f");
        String said = reason == null ? "" : reason.asFormattedString();
        String key = reason instanceof TranslatableText ? ((TranslatableText) reason).getKey() : "";
        own = Formatting.strip(said).replace('\n', ' ').trim();
        // The game wraps what went wrong inside itself into words about Java.
        own = own.replaceFirst("^(?:Internal Exception: )?(?:[a-zA-Z]+\\.)+[A-Za-z$]+(?:Exception|Error)(?:: |$)", "");
        String all = own.toLowerCase(Locale.ENGLISH);
        boolean connecting = I18n.translate("connect.failed").equals(
                Reach.<String>get(screen, DisconnectedScreen.class, "a"));
        if (joined != 0) {
            long minutes = (System.currentTimeMillis() - joined) / 60000;
            played = minutes < 1 ? "Less than a minute" : minutes < 60 ? minutes + " min"
                    : minutes / 60 + " h " + minutes % 60 + " min";
        }
        if (all.contains("unknown host")) {
            why = "address";
            title = "No server has this address";
            text = "Check it for a mistake, then try again.";
            own = "Unknown host";
        } else if (all.matches(".*(outdated (client|server)|incompatible (client|server)|unsupported version).*")) {
            why = "version";
            title = name + " needs another version";
            Matcher which = Pattern.compile("1\\.\\d+(?:\\.\\d+)?").matcher(own);
            text = which.find() && !which.group().equals("1.8.9")
                    ? "The server asks for " + which.group() + ". Kestrel plays 1.8.9, so you can’t join it from here."
                    : "Kestrel plays 1.8.9, and the server doesn’t take that.";
        } else if (key.startsWith("disconnect.loginFailed") || all.contains("failed to verify username")
                || all.contains("invalid session")) {
            why = "sign";
            boolean guest = client.getSession().getAccessToken().length() < 32;
            boolean away = all.contains("down") || all.contains("unavailable");
            title = away ? "Mojang’s servers don’t answer" : guest ? name + " needs an account" : "Sign in again";
            text = away ? name + " can’t check who you are until they do. Try again in a moment."
                    : guest ? "You play without one, and this server only lets in players it can check. Close the game, "
                            + "sign in in the launcher and start it again."
                    : name + " couldn’t check who you are, because your sign-in has run out. Close the game, sign in in "
                            + "the launcher and start it again. Your worlds and settings stay as they are.";
            if (away) {
                why = "later";
            }
        } else if (connecting && (reason == null || key.equals("disconnect.genericReason") || key.equals("disconnect.timeout")
                || key.equals("disconnect.endOfStream") || key.isEmpty() && said.contains("Exception"))
                || all.contains("connection refused")) {
            why = "silent";
            title = name + " doesn’t answer";
            File place = Place.file(address);
            text = "It may be off, or still starting." + (place.isFile() ? " You were there "
                    + News.ago(place.lastModified()) + "." : "");
        } else if (key.equals("disconnect.timeout") || key.equals("disconnect.endOfStream")
                || key.equals("disconnect.genericReason") || said.isEmpty()) {
            why = "dropped";
            title = "Connection lost";
            text = name + " stopped answering.";
        } else {
            why = "sent";
            title = played.isEmpty() ? name + " didn’t let you in" : name + " sent you out";
            for (String line : said.trim().split("\n")) {
                lines.add(linked(Views.spans(line, 0xf2e6cf)));
            }
            own = "Kicked by the server";
        }
        if (own.isEmpty()) {
            own = "Nothing";
        }
    }

    /** Cut out what reads as an address of a page, so that it can be clicked. */
    private static JsonArray linked(JsonArray spans) {
        JsonArray all = new JsonArray();
        for (JsonElement each : spans) {
            JsonObject span = each.getAsJsonObject();
            String text = span.get("text").getAsString();
            Matcher found = LINK.matcher(text);
            int from = 0;
            while (found.find()) {
                cut(all, span, text.substring(from, found.start()), -1);
                LINKS.add(found.group());
                cut(all, span, found.group(), LINKS.size() - 1);
                from = found.end();
            }
            cut(all, span, text.substring(from), -1);
        }
        return all;
    }

    private static void cut(JsonArray to, JsonObject span, String text, int link) {
        // One element for each word, so that lines can break between them.
        for (String word : link >= 0 ? new String[] {text} : text.split("(?<= )")) {
            if (!word.isEmpty()) {
                JsonObject one = new JsonObject();
                one.addProperty("text", word);
                one.add("color", span.get("color"));
                one.add("bold", span.get("bold"));
                one.addProperty("link", link);
                to.add(one);
            }
        }
    }

    // ---------- Whether it is over ----------

    private static boolean known(String host) {
        try {
            InetAddress.getByName(host);
            return true;
        } catch (UnknownHostException none) {
            return false;
        }
    }

    /** Look now and then whether joining would work again. */
    private static void look(final MinecraftClient client) {
        PINGER.tick();
        final String about = why;
        final Object now = of;
        // A wrong address stays wrong, so that is only looked up once.
        boolean soon = about.equals("address") ? !looked : System.currentTimeMillis() - asked > 5000;
        if (back || asking != null || !soon
                || !contains(about, "address", "offline", "silent", "dropped", "sent")) {
            return;
        }
        looked = true;
        asked = System.currentTimeMillis();
        final ServerInfo to = new ServerInfo("", address, false);
        asking = new Thread("Kestrel asks") {
            @Override
            public void run() {
                try {
                    if (about.equals("address") || about.equals("offline")) {
                        boolean on = known(KNOWN);
                        if (of == now) {
                            offline = !on;
                            back = on && about.equals("offline");
                        }
                        return;
                    }
                    long from = System.currentTimeMillis();
                    PINGER.add(to);
                    // The answer comes on the game's own thread.
                    while (to.ping < 0 && System.currentTimeMillis() - from < 6000) {
                        Thread.sleep(50);
                    }
                    if (to.ping >= 0 && of == now) {
                        ping = (int) to.ping;
                        back = true;
                    }
                } catch (Exception none) {
                    // Still not there.
                } finally {
                    asking = null;
                }
            }
        };
        asking.setDaemon(true);
        asking.start();
    }

    private static boolean contains(String one, String... all) {
        return java.util.Arrays.asList(all).contains(one);
    }

    // ---------- For the theme ----------

    private static void fact(JsonArray to, String name, String value) {
        if (!value.isEmpty()) {
            JsonObject one = new JsonObject();
            one.addProperty("name", name);
            one.addProperty("value", value);
            to.add(one);
        }
    }

    static JsonObject tell(MinecraftClient client, DisconnectedScreen screen) {
        if (of != screen) {
            read(client, screen);
            Views.set("lost_address", address);
        }
        look(client);
        if (why.equals("address") && offline) {
            why = "offline";
            title = "This computer is offline";
            text = "Check your network. Your own worlds work without it.";
            asked = System.currentTimeMillis();
        }
        JsonObject view = new JsonObject();
        view.addProperty("kind", "lost");
        view.addProperty("why", why);
        view.addProperty("title", title);
        view.addProperty("text", text);
        view.add("lines", lines);
        view.addProperty("server", server == null ? "" : server.name);
        view.addProperty("back", back);
        String who = server == null ? "it" : server.name;
        view.addProperty("live", why.equals("offline") ? back ? "You’re online again"
                : "Checks every few seconds whether you’re online"
                : !contains(why, "silent", "dropped", "sent") || address.isEmpty() ? ""
                : back ? who + " answers again, " + ping + " ms" : "Checks every few seconds whether " + who + " answers");
        JsonObject near = near();
        if (near != null) {
            view.add("mean", near);
        }
        JsonArray facts = new JsonArray();
        fact(facts, "Minecraft says", own);
        fact(facts, "Address", address);
        fact(facts, "Folder", world.isEmpty() ? "" : "saves/" + world);
        fact(facts, "You played", played);
        fact(facts, "Time", time);
        view.add("facts", facts);
        StringBuilder copy = new StringBuilder(title);
        for (JsonElement each : facts) {
            JsonObject one = each.getAsJsonObject();
            copy.append('\n').append(one.get("name").getAsString()).append(": ").append(one.get("value").getAsString());
        }
        view.addProperty("copy", copy.toString());
        view.addProperty("backup", backup == null ? "" : News.when(backup.lastModified(), true));
        String[] last = why.equals("offline") ? News.lastWorld() : null;
        view.addProperty("world", last == null ? "" : last[1]);
        return view;
    }

    /** A saved server whose address is nearly the same. */
    private static JsonObject near() {
        if (!why.equals("address")) {
            return null;
        }
        for (int i = 0; i < News.list().size(); i++) {
            ServerInfo one = News.list().get(i);
            int far = away(one.address.toLowerCase(Locale.ENGLISH), address.toLowerCase(Locale.ENGLISH));
            if (far > 0 && far < 3) {
                JsonObject near = new JsonObject();
                near.addProperty("name", one.name);
                near.addProperty("address", one.address);
                return near;
            }
        }
        return null;
    }

    /** How many letters differ. Two that changed places count once. */
    static int away(String a, String b) {
        int[][] d = new int[a.length() + 1][b.length() + 1];
        for (int i = 0; i <= a.length(); i++) {
            for (int k = 0; k <= b.length(); k++) {
                if (i == 0 || k == 0) {
                    d[i][k] = i + k;
                    continue;
                }
                boolean same = a.charAt(i - 1) == b.charAt(k - 1);
                d[i][k] = Math.min(Math.min(d[i - 1][k], d[i][k - 1]) + 1, d[i - 1][k - 1] + (same ? 0 : 1));
                if (i > 1 && k > 1 && a.charAt(i - 1) == b.charAt(k - 2) && a.charAt(i - 2) == b.charAt(k - 1)) {
                    d[i][k] = Math.min(d[i][k], d[i - 2][k - 2] + 1);
                }
            }
        }
        return d[a.length()][b.length()];
    }

    // ---------- What the player does ----------

    private static void join(final MinecraftClient client, final ServerInfo to) {
        Portal.enter(new Runnable() {
            @Override
            public void run() {
                client.setScreen(new ConnectScreen(new TitleScreen(), client, to));
            }
        });
    }

    /** The player corrected the address. */
    static void send(MinecraftClient client, String to) {
        String address = to.trim();
        if (address.isEmpty() || address.matches(".*\\s.*")) {
            News.say("An address has no spaces and can’t be empty.");
            return;
        }
        for (int i = 0; i < News.list().size(); i++) {
            if (News.list().get(i).address.equalsIgnoreCase(address)) {
                join(client, News.list().get(i));
                return;
            }
        }
        join(client, new ServerInfo(address, address, false));
    }

    static void press(final MinecraftClient client, final Screen screen, String what, int which) {
        if (what.equals("again") && server != null) {
            join(client, server);
        } else if (what.equals("mean") && near() != null) {
            send(client, near().get("address").getAsString());
        } else if (what.equals("link") && which < LINKS.size()) {
            String link = LINKS.get(which);
            final String full = link.matches("(?i)https?://.*") ? link : "http://" + link;
            client.setScreen(new ConfirmChatLinkScreen(new IdentifiableBooleanConsumer() {
                @Override
                public void confirmResult(boolean yes, int id) {
                    if (yes) {
                        try {
                            java.awt.Desktop.getDesktop().browse(new URI(full));
                        } catch (Exception problem) {
                            Hooks.say("Could not open a link. " + problem);
                        }
                    }
                    client.setScreen(screen);
                }
            }, full, 0, false));
        } else if (what.equals("files") && !world.isEmpty()) {
            try {
                Requests.open(new File(News.saves(), world));
            } catch (IOException problem) {
                Hooks.say("Could not open the folder. " + problem);
            }
        } else if (what.equals("restore") && backup != null) {
            restore(client);
        } else if (what.equals("last") && News.lastWorld() != null) {
            String folder = News.lastWorld()[0];
            client.setScreen(new TitleScreen());
            Requests.open(folder);
        } else {
            client.setScreen(new TitleScreen());
            if (what.equals("servers") || what.equals("worlds")) {
                News.next.addProperty("page", what);
            }
        }
    }

    // ---------- Copies of worlds ----------

    /** The newest copy that Kestrel made of a world. */
    private static File newest(MinecraftClient client, String folder) {
        File[] all = new File(client.runDirectory, "backups").listFiles();
        File newest = null;
        for (int i = 0; all != null && i < all.length; i++) {
            String name = all[i].getName();
            if (name.startsWith(folder + " ") && name.substring(folder.length()).matches(
                    " \\d{4}-\\d\\d-\\d\\d \\d\\d-\\d\\d-\\d\\d\\.zip")
                    && (newest == null || name.compareTo(newest.getName()) > 0)) {
                newest = all[i];
            }
        }
        return newest;
    }

    /** Unpack one world. Nothing lands outside `to`. */
    static void unpack(File from, String folder, File to) throws IOException {
        String root = to.getCanonicalPath() + File.separator;
        try (ZipFile zip = new ZipFile(from)) {
            for (Enumeration<? extends ZipEntry> all = zip.entries(); all.hasMoreElements();) {
                ZipEntry one = all.nextElement();
                if (one.isDirectory() || !one.getName().startsWith(folder + "/")) {
                    continue;
                }
                File file = new File(to, one.getName().substring(folder.length() + 1));
                if (!file.getCanonicalPath().startsWith(root)) {
                    throw new IOException("It has a file for another folder.");
                }
                file.getParentFile().mkdirs();
                try (InputStream in = zip.getInputStream(one); OutputStream out = new FileOutputStream(file)) {
                    byte[] some = new byte[1 << 16];
                    for (int n = in.read(some); n > 0; n = in.read(some)) {
                        out.write(some, 0, n);
                    }
                }
            }
        }
        try (InputStream level = new java.io.FileInputStream(new File(to, "level.dat"))) {
            NbtIo.readCompressed(level);
        }
    }

    /** The copy takes the world's place, and the damaged one stays beside it. */
    private static void restore(final MinecraftClient client) {
        final File from = backup;
        final String folder = world;
        backup = null;
        News.say("Unpacking the backup.");
        Requests.away(new Runnable() {
            @Override
            public void run() {
                String problem = "";
                try {
                    File there = new File(News.saves(), folder);
                    File part = new File(new File(client.runDirectory, "backups"), "unpacked " + System.nanoTime());
                    try {
                        unpack(from, folder, part);
                        File kept = new File(News.saves(), Requests.free(News.saves(), folder + " (damaged)"));
                        java.nio.file.Files.move(there.toPath(), kept.toPath());
                        try {
                            java.nio.file.Files.move(part.toPath(), there.toPath());
                        } catch (IOException stuck) {
                            java.nio.file.Files.move(kept.toPath(), there.toPath());
                            throw stuck;
                        }
                    } finally {
                        Requests.clear(part);
                    }
                } catch (Exception bad) {
                    Hooks.say("Could not open a backup. " + bad);
                    problem = "That backup can’t be opened. Your world is as it was.";
                }
                final String said = problem;
                client.submit(new Runnable() {
                    @Override
                    public void run() {
                        News.say(said);
                        News.stale = true;
                        if (said.isEmpty() && client.currentScreen == of) {
                            client.setScreen(new TitleScreen());
                            Requests.open(folder);
                        }
                    }
                });
            }
        });
    }
}
