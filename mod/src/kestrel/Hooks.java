package kestrel;

import java.awt.Toolkit;
import java.io.File;
import java.nio.ByteBuffer;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.GameMenuScreen;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.screen.TitleScreen;
import net.minecraft.client.gui.screen.multiplayer.MultiplayerScreen;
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
    private static final int CHANGED = 8;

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
            Native.open();
            ready = true;
            say("Ready.");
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

    private static void stop(Throwable problem) {
        ready = false;
        say("Kestrel is off. " + (problem.getMessage() == null ? problem : problem.getMessage()));
        MinecraftClient client = MinecraftClient.getInstance();
        if (client.currentScreen instanceof PauseScreen) {
            original();
        }
    }

    /** The game is about to show a screen. Its pause menu becomes Kestrel's. */
    public static Object screen(Object next) {
        if (after != null) {
            say("Screen " + (next == null ? "closed" : next.getClass().getName())
                    + (Display.isActive() ? ", window active" : ""));
        }
        return ready && !original && next != null && next.getClass() == GameMenuScreen.class
                ? new PauseScreen() : next;
    }

    private static void original() {
        original = true;
        try {
            MinecraftClient.getInstance().setScreen(new GameMenuScreen());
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
        boolean menu = client.currentScreen instanceof PauseScreen;
        GameOptions options = client.options;
        boolean playing = client.world != null && client.player != null && client.currentScreen == null
                && !options.hudHidden && !options.debugEnabled;
        if (!menu && !playing) {
            // Tell Kestrel once that its menu closed, then stay out of the way.
            if (!wasOpen) {
                return;
            }
        }
        if (menu) {
            input(client);
        }
        wasOpen = menu;
        ByteBuffer b = Native.begin();
        b.putInt(client.width).putInt(client.height).putFloat(scale);
        Native.on(playing);
        Native.on(menu);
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
        String mode = client.interactionManager == null ? ""
                : client.interactionManager.getCurrentGameMode().getName();
        Native.text(mode.isEmpty() ? "" : Character.toUpperCase(mode.charAt(0)) + mode.substring(1));
        Native.on(options.fullscreen);
        Native.on(options.vsync);
        Native.on(options.invertYMouse);
        b.putFloat(options.sensitivity * 2).putFloat(options.fov);

        int todo = Native.frame();
        if ((todo & CHANGED) != 0) {
            changed[0] = b.getInt() != 0;
            changed[1] = b.getInt() != 0;
            options.invertYMouse = b.getInt() != 0;
            options.sensitivity = b.getFloat() / 2;
            options.fov = b.getFloat();
        }
        waiting |= todo;
    }

    private static boolean wasOpen;
    private static final boolean[] changed = new boolean[2];

    /** Pass on everything the mouse and keyboard did since the last frame. */
    private static void input(MinecraftClient client) {
        while (Mouse.next()) {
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
            if (code == client.options.fullscreenKey.getCode() && !Keyboard.isRepeatEvent()) {
                fullscreen = true;
                continue;
            }
            Native.begin().putInt(3).putInt(code);
            Native.on(Screen.hasShiftDown());
            Native.on(Keyboard.isRepeatEvent());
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
        if ((todo & CHANGED) != 0) {
            GameOptions options = client.options;
            if (options.fullscreen != changed[0]) {
                client.toggleFullscreen();
            }
            if (options.vsync != changed[1]) {
                options.vsync = changed[1];
                Display.setVSyncEnabled(options.vsync);
            }
            options.save();
        }
        if ((todo & QUIT) != 0) {
            // The same steps as the game's own button.
            boolean alone = client.isIntegratedServerRunning();
            client.world.disconnect();
            client.connect(null);
            client.setScreen(alone ? new TitleScreen() : new MultiplayerScreen(new TitleScreen()));
        } else if ((todo & MORE) != 0) {
            original();
        } else if ((todo & RESUME) != 0) {
            client.setScreen(null);
        }
    }
}
