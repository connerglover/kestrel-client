// SPDX-License-Identifier: GPL-3.0-only
package kestrel;

import com.google.gson.JsonObject;
import io.netty.channel.Channel;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelInboundHandlerAdapter;
import java.io.File;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.ConnectScreen;
import net.minecraft.client.gui.screen.DownloadingTerrainScreen;
import net.minecraft.client.gui.screen.ProgressScreen;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.network.ClientConnection;
import net.minecraft.server.integrated.IntegratedServer;
import net.minecraft.util.Formatting;

/**
 * The way into a world or to a server and out again: how far it is, and what a
 * theme needs to show it. The game itself goes on as always. Either the portal is
 * behind the words or the kestrel's light, and that is decided once for each way.
 */
final class Way {
    static final String OPEN = "open";
    static final String MAKE = "make";
    static final String JOIN = "join";
    static final String PACK = "pack";
    static final String LEAVE = "leave";

    /** How long the light flies on once it is there. */
    private static final long REST = 950;
    /** The words only have to slide away when the portal opens. */
    private static final long SLIDE = 350;
    /** Most worlds open and close in less than this, and a light would only flicker. */
    private static final long PATIENCE = 900;
    /** The player waits no longer than this for land that is still being built, and less over a still picture. */
    private static final long LONGEST = 1800;

    private static final Pattern SIZE = Pattern.compile("([0-9]+[.,][0-9]+) MB");

    private static String kind = "";
    private static String name = "";
    private static String about = "";
    /** The portal shows this way, so the light stays out. It never changes on the way. */
    private static boolean portal;
    private static long since;
    /** The place in the menu is all there is to see. Only a way that takes long gets its light. */
    private static boolean bare;
    /** When the player could play, and when the way ended. */
    private static long entered;
    private static long done;
    /** The most parts of the land that were left to build. */
    private static int most;
    /** Since when the player is on this server. */
    static long joined;
    /** That server. The game forgets it when the server sends the player out. */
    static net.minecraft.client.network.ServerInfo server;

    private Way() {}

    static boolean on() {
        return !kind.isEmpty();
    }

    /** The world opens, and nobody should see it before its land is built. */
    static boolean opening() {
        return kind.equals(OPEN) && done == 0;
    }

    /** What shows now is what the world should appear from. */
    static boolean holds(MinecraftClient client) {
        return opening() && bare && client.world == null && !Portal.over();
    }

    /** The world was left, and the light goes out. The main menu waits until then. */
    static boolean leaving() {
        return kind.equals(LEAVE);
    }

    static void begin(String kind, String name, String about) {
        Way.kind = kind;
        Way.name = name == null ? "" : Formatting.strip(name);
        Way.about = about;
        portal = kind.equals(JOIN) || kind.equals(PACK) && Portal.on();
        if (portal) {
            Portal.shut();
        } else {
            Portal.drop();
        }
        bare = kind.equals(LEAVE) || kind.equals(OPEN);
        since = System.currentTimeMillis();
        entered = done = 0;
        most = 0;
    }

    static void stop() {
        kind = "";
    }

    /** The portal opens again. */
    static void arrive() {
        if (portal && done == 0) {
            done = System.currentTimeMillis();
        }
    }

    private static boolean step(MinecraftClient client, long now) {
        Object screen = client.currentScreen;
        if (Start.on) {
            return false;
        }
        if (kind.equals(LEAVE)) {
            // The menu that was open fades first.
            return now - since > (bare ? 250 : 1100) && !Requests.saving();
        }
        if (portal) {
            return false;
        }
        if (kind.equals(PACK)) {
            return !(screen instanceof ProgressScreen);
        }
        if (!kind.equals(OPEN) && !kind.equals(MAKE) || client.world == null || client.player == null
                || screen instanceof DownloadingTerrainScreen) {
            return false;
        }
        if (entered == 0) {
            entered = now;
        }
        most = Math.max(most, Stage.unbuilt(client));
        return screen != null || now - entered > (bare ? 1000 : LONGEST) || now - entered > 300 && Stage.built(client);
    }

    /** The game closes this screen while it draws it, which Kestrel does instead. */
    static void close(MinecraftClient client) {
        if (client.currentScreen instanceof ProgressScreen
                && Reach.<Boolean>get(client.currentScreen, ProgressScreen.class, "h")) {
            client.setScreen(null);
        }
    }

    /** Runs with every picture. Answers whether something is left to show. */
    static boolean goes(MinecraftClient client) {
        watch(client);
        if (client.currentScreen instanceof ConnectScreen) {
            if (!kind.equals(JOIN) || done != 0) {
                net.minecraft.client.network.ServerInfo server = client.getCurrentServerEntry();
                begin(JOIN, server == null ? "" : server.name, "");
                // The game can't take a server's pack before this folder is there.
                new File(client.runDirectory, "server-resource-packs").mkdirs();
            }
        } else if (client.currentScreen instanceof ProgressScreen && !kind.equals(PACK)) {
            String title = Reach.get(client.currentScreen, ProgressScreen.class, "a");
            net.minecraft.client.network.ServerInfo server = client.getCurrentServerEntry();
            begin(PACK, server != null && "Downloading Resource Pack".equals(title)
                    ? "Pack from " + server.name : title == null ? "" : title, "");
        }
        if (!on()) {
            return false;
        }
        long now = System.currentTimeMillis();
        if (done == 0 && step(client, now)) {
            done = now;
        }
        if (done != 0 && (bare || leaving() || now - done > (portal ? SLIDE : REST))) {
            stop();
        }
        return on();
    }

    /** What the theme hears. */
    static JsonObject tell(MinecraftClient client) {
        if (bare && done == 0 && client.world == null && System.currentTimeMillis() - since > PATIENCE) {
            bare = false;
            since = System.currentTimeMillis();
        }
        long passed = System.currentTimeMillis() - since;
        Object screen = client.currentScreen;
        float at = -1;
        int part = 0;
        String note = "";
        boolean late = false;
        if (kind.equals(OPEN) || kind.equals(MAKE)) {
            boolean made = kind.equals(MAKE);
            IntegratedServer server = client.getServer();
            int ready = client.world != null ? 100 : server == null || server.progressType == null ? 0 : server.progress;
            if (client.world != null) {
                at = 0.75f + (entered == 0 || most == 0 ? 0 : 0.25f * (1 - Stage.unbuilt(client) / (float) most));
                note = "Joining";
            } else if (ready > 0) {
                at = 0.08f + 0.62f * Math.min(100, ready) / 100;
                note = made ? "Building the land around you" : "Loading the land around you";
            } else {
                at = 0.05f;
                note = made ? "Making the world" : "Opening the world";
            }
            late = passed > 6000 && client.world == null;
            note = late ? "Still loading. A shorter view distance makes this faster."
                    : note + (about.isEmpty() ? "" : ". " + about);
        } else if (kind.equals(JOIN)) {
            ClientConnection to = screen instanceof ConnectScreen
                    ? Reach.<ClientConnection>get(screen, ConnectScreen.class, "g") : null;
            part = client.world != null ? 2 : to != null && to.isOpen() ? 1 : 0;
            at = (part + 0.5f) / 3;
            note = part == 0 ? "Connecting" : part == 1 ? "Signing in" : "Loading the place";
            late = part == 0 && passed > 4000;
            if (late) {
                note = "No answer yet. It stops trying after 30 seconds.";
            }
        } else if (kind.equals(PACK)) {
            note = "Putting it on";
            if (screen instanceof ProgressScreen) {
                at = Reach.<Integer>get(screen, ProgressScreen.class, "g") / 100f;
                String task = Formatting.strip("" + Reach.<String>get(screen, ProgressScreen.class, "f"));
                Matcher all = SIZE.matcher(task);
                note = task.startsWith("Making") ? "Asking for it" : task;
                if (all.find()) {
                    double mb = Double.parseDouble(all.group(1).replace(',', '.'));
                    // The game stays at 0 %, so the file says how much of it is here.
                    double here = Math.min(mb, newest(client) / 1e6);
                    at = (float) (here / Math.max(0.01, mb));
                    note = String.format(Locale.ENGLISH, "%.1f of %.1f MB", here, mb);
                }
            }
        } else {
            at = Math.min(Requests.saving() ? 0.9f : 1, passed / 1000f);
            note = "Saving the world";
        }
        JsonObject view = new JsonObject();
        view.addProperty("kind", "wait");
        view.addProperty("way", kind);
        view.addProperty("quiet", bare);
        view.addProperty("portal", portal);
        view.addProperty("title", name);
        view.addProperty("note", note);
        view.addProperty("at", done != 0 && at >= 0 ? 1 : at);
        view.addProperty("part", part);
        view.addProperty("late", late);
        view.addProperty("cancel", screen instanceof ConnectScreen);
        view.addProperty("done", done != 0);
        return view;
    }

    /** How large the file is that a server's pack is written to right now. */
    private static long newest(MinecraftClient client) {
        File[] all = new File(client.runDirectory, "server-resource-packs").listFiles();
        File newest = null;
        for (int i = 0; all != null && i < all.length; i++) {
            if (newest == null || all[i].lastModified() > newest.lastModified()) {
                newest = all[i];
            }
        }
        return newest == null || newest.lastModified() < since - 1000 ? 0 : newest.length();
    }

    // ---------- A connection that goes quiet ----------

    private static Object watched;
    /** When something came from the server last. */
    private static volatile long heard;
    private static long quiet;
    private static long again;

    /** Notice when a server says something, without looking at what. */
    private static void watch(MinecraftClient client) {
        ClientWorld world = client.world;
        if (world == null || client.player == null || client.isIntegratedServerRunning()) {
            if (watched != null && client.world == null) {
                watched = null;
                quiet = again = 0;
                if (!(client.currentScreen instanceof net.minecraft.client.gui.screen.DisconnectedScreen)) {
                    joined = 0;
                    server = null;
                }
            }
            return;
        }
        ClientConnection connection = client.player.networkHandler.getClientConnection();
        if (connection == watched) {
            return;
        }
        watched = connection;
        server = client.getCurrentServerEntry();
        heard = joined = System.currentTimeMillis();
        quiet = again = 0;
        Channel channel = Reach.get(connection, ClientConnection.class, "k");
        channel.pipeline().addFirst("kestrel", new ChannelInboundHandlerAdapter() {
            @Override
            public void channelRead(ChannelHandlerContext to, Object what) throws Exception {
                heard = System.currentTimeMillis();
                super.channelRead(to, what);
            }
        });
    }

    /** For the HUD: that the server has said nothing for a while, or that it answers again. */
    static JsonObject weak(MinecraftClient client) {
        if (watched == null || client.getCurrentServerEntry() == null) {
            return null;
        }
        long now = System.currentTimeMillis();
        long still = now - heard;
        // Servers say something every second.
        if (still > 3000) {
            quiet = now;
        } else if (quiet != 0) {
            quiet = 0;
            again = now;
        }
        if (quiet == 0 && now - again > 2200) {
            return null;
        }
        JsonObject one = new JsonObject();
        one.addProperty("server", client.getCurrentServerEntry().name);
        one.addProperty("seconds", quiet == 0 ? 0 : still / 1000);
        one.addProperty("again", quiet == 0);
        return one;
    }
}
