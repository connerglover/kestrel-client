package kestrel;

import com.google.gson.JsonObject;
import java.awt.Toolkit;
import java.io.File;
import java.nio.ByteBuffer;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.GameMenuScreen;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.screen.TitleScreen;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.option.GameOptions;
import org.lwjgl.input.Keyboard;
import org.lwjgl.input.Mouse;
import org.lwjgl.opengl.Display;

/** The calls the game makes, on its drawing thread. */
public final class Hooks {
    private static final int RESUME = 1;
    private static final int QUIT = 2;
    private static final int MORE = 4;
    private static final int RESPAWN = 8;
    private static final int WORLD = 16;
    /** Requests follow in the block, as JSON. */
    private static final int ASKS = 32;

    /** Runs after each frame. Only the self-running test sets this. */
    static Runnable after;

    private static boolean tried;
    private static boolean ready;
    private static boolean original;
    private static float scale = 1;
    private static int waiting;

    private Hooks() {}

    static void say(String text) {
        System.out.println("[Kestrel] " + text);
    }

    private static void start() {
        tried = true;
        try {
            System.load(new File(Agent.folder, System.mapLibraryName("kestrel_bridge")).getPath());
            scale = Math.max(1, Toolkit.getDefaultToolkit().getScreenResolution() / 96f);
            Native.begin();
            Native.text(Agent.folder.getPath());
            Native.text(MinecraftClient.getInstance().runDirectory.getAbsolutePath());
            World.wanted = (Native.open() & WORLD) != 0;
            ready = true;
            say("Ready.");
            MinecraftClient client = MinecraftClient.getInstance();
            if (client.currentScreen instanceof TitleScreen) {
                client.setScreen(client.currentScreen);
            }
        } catch (Throwable problem) {
            stop(problem);
        }
        try {
            Class.forName("kestrel.Trial").getMethod("start").invoke(null);
        } catch (ClassNotFoundException expected) {
            // Only test builds have it.
        } catch (Throwable problem) {
            say("The test did not start. " + problem);
        }
    }

    static void stop(Throwable problem) {
        ready = false;
        World.stop();
        say("Kestrel is off. " + (problem.getMessage() == null ? problem : problem.getMessage()));
        MinecraftClient client = MinecraftClient.getInstance();
        if (client.currentScreen instanceof MenuScreen) {
            original();
        }
    }

    /** The game is about to show a screen. Its pause menu becomes Kestrel's. */
    public static Object screen(Object next) {
        if (after != null) {
            say("Screen " + (next == null ? "closed" : next.getClass().getName())
                    + (Display.isActive() ? ", window active" : ""));
        }
        MinecraftClient client = MinecraftClient.getInstance();
        if (!ready || original) {
            return next;
        }
        if (next == null && client.world == null || next instanceof TitleScreen) {
            // The same two steps the game takes for its own main menu.
            client.options.debugEnabled = false;
            client.inGameHud.getChatHud().clear();
            if (next != null) {
                Requests.loading = "";
            }
            return new MenuScreen(MenuScreen.HOME);
        }
        if (next == null && client.player != null && client.player.getHealth() <= 0
                && !client.world.getLevelProperties().isHardcore()) {
            return new MenuScreen(MenuScreen.DEAD);
        }
        return next != null && next.getClass() == GameMenuScreen.class ? new MenuScreen(MenuScreen.PAUSED) : next;
    }

    private static void original() {
        original = true;
        try {
            MinecraftClient client = MinecraftClient.getInstance();
            client.setScreen(client.world == null ? new TitleScreen() : new GameMenuScreen());
        } finally {
            original = false;
        }
    }

    /** The game finished drawing a frame, and it isn't on the display yet. */
    public static void frame() {
        if (!tried) {
            start();
        }
        if (ready) {
            try {
                draw(MinecraftClient.getInstance());
            } catch (Throwable problem) {
                stop(problem);
            }
        }
        if (after != null) {
            after.run();
        }
    }

    private static void draw(MinecraftClient client) {
        int menu = client.currentScreen instanceof MenuScreen ? ((MenuScreen) client.currentScreen).kind : 0;
        GameOptions options = client.options;
        boolean playing = client.world != null && client.player != null && client.currentScreen == null
                && !options.hudHidden && !options.debugEnabled;
        if (client.world != null) {
            Requests.entered(client);
        }
        if (menu == 0 && !playing) {
            // Tell Kestrel once that its menu closed, then stay out of the way.
            if (wasOpen == 0) {
                return;
            }
        }
        if (menu != 0) {
            if (menu != wasOpen) {
                if (menu == MenuScreen.PAUSED) {
                    Requests.picture(client);
                }
                News.all(client, menu);
                News.next.addProperty("loading", Requests.loading);
            }
            input(client);
            if (!News.next.entrySet().isEmpty()) {
                String news = News.next.toString();
                News.next = new JsonObject();
                Native.tell(news);
            }
        }
        wasOpen = menu;
        ByteBuffer b = Native.begin();
        b.putInt(client.width).putInt(client.height).putFloat(scale);
        Native.on(playing);
        b.putInt(menu);
        b.putInt(MinecraftClient.getCurrentFps());
        b.putInt((options.forwardKey.isPressed() ? 1 : 0) | (options.leftKey.isPressed() ? 2 : 0)
                | (options.backKey.isPressed() ? 4 : 0) | (options.rightKey.isPressed() ? 8 : 0)
                | (options.jumpKey.isPressed() ? 16 : 0));
        if (client.player == null) {
            b.putFloat(0).putFloat(0).putFloat(0).putFloat(0);
        } else {
            b.putFloat((float) client.player.x).putFloat((float) client.player.y)
                    .putFloat((float) client.player.z).putFloat(client.player.yaw);
        }
        String address = "";
        int ping = -1;
        if (!client.isInSingleplayer() && client.getCurrentServerEntry() != null && client.player != null) {
            address = client.getCurrentServerEntry().address;
            PlayerListEntry entry = client.player.networkHandler.getPlayerListEntry(client.player.getUuid());
            ping = entry == null ? 0 : Math.max(0, entry.getLatency());
        }
        b.putInt(ping);
        Native.text(address);
        Native.text(client.getSession().getUsername());
        Native.text(client.world == null || client.interactionManager == null ? ""
                : News.mode(client.interactionManager.getCurrentGameMode().getName()));

        int todo = Native.frame();
        if ((todo & ASKS) != 0) {
            Requests.add(Native.read());
        }
        World.wanted = (todo & WORLD) != 0;
        waiting |= todo;
    }

    private static int wasOpen;

    /** Pass on everything the mouse and keyboard did since the last frame. */
    private static void input(MinecraftClient client) {
        while (Mouse.next()) {
            if (Requests.listening != null) {
                if (Mouse.getEventButtonState()) {
                    Requests.heard(client, Mouse.getEventButton() - 100);
                }
                continue;
            }
            ByteBuffer b = Native.begin();
            b.putInt(0).putFloat(Mouse.getEventX() / scale)
                    .putFloat((client.height - 1 - Mouse.getEventY()) / scale);
            Native.input();
            if (Mouse.getEventButton() == 0) {
                Native.begin().putInt(1);
                Native.on(Mouse.getEventButtonState());
                Native.input();
            }
            if (Mouse.getEventDWheel() != 0) {
                Native.begin().putInt(2).putFloat(Mouse.getEventDWheel() / 120f);
                Native.input();
            }
        }
        while (Keyboard.next()) {
            if (!Keyboard.getEventKeyState()) {
                continue;
            }
            int code = Keyboard.getEventKey();
            if (Requests.listening != null) {
                if (!Keyboard.isRepeatEvent()) {
                    Requests.heard(client, code == 0 ? Keyboard.getEventCharacter() + 256 : code);
                }
                continue;
            }
            if (code == client.options.fullscreenKey.getCode() && !Keyboard.isRepeatEvent()) {
                fullscreen = true;
                continue;
            }
            Native.begin().putInt(3).putInt(code);
            Native.on(Screen.hasShiftDown());
            Native.on(Screen.hasControlDown() && !Screen.hasAltDown());
            Native.on(Keyboard.isRepeatEvent());
            Native.block().putInt(Keyboard.getEventCharacter());
            Native.input();
        }
    }

    private static boolean fullscreen;

    /** Do what the menu asked for, between frames, where the game changes screens itself. */
    static void work() {
        MinecraftClient client = MinecraftClient.getInstance();
        int todo = waiting;
        waiting = 0;
        if (fullscreen) {
            fullscreen = false;
            client.toggleFullscreen();
        }
        Requests.work(client);
        if (!(client.currentScreen instanceof MenuScreen)) {
            return;
        }
        if (((MenuScreen) client.currentScreen).kind == MenuScreen.DEAD
                && (client.player == null || client.player.getHealth() > 0)) {
            // The server has brought the player back.
            client.setScreen(null);
            return;
        }
        if ((todo & QUIT) != 0) {
            // The same steps as the game's own button.
            if (client.world != null) {
                Requests.leaving(client.getServer());
                client.world.disconnect();
                client.connect(null);
            }
            client.setScreen(new TitleScreen());
        } else if ((todo & MORE) != 0) {
            original();
        } else if ((todo & RESPAWN) != 0) {
            if (((MenuScreen) client.currentScreen).settled()) {
                client.player.requestRespawn();
            } else {
                waiting |= RESPAWN;
            }
        } else if ((todo & RESUME) != 0 && client.world != null) {
            client.setScreen(null);
        }
    }
}
