package kestrel;

import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.GlStateManager;
import java.awt.Toolkit;
import java.awt.image.BufferedImage;
import java.io.File;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import javax.imageio.ImageIO;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.GameMenuScreen;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.screen.TitleScreen;
import net.minecraft.client.option.GameOptions;
import net.minecraft.client.option.KeyBinding;
import org.lwjgl.BufferUtils;
import org.lwjgl.input.Keyboard;
import org.lwjgl.input.Mouse;
import org.lwjgl.opengl.Display;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GLContext;
import org.lwjgl.opengl.KHRDebug;

/** The calls the game makes, on its drawing thread. */
public final class Hooks {
    private static final int RESUME = 1;
    private static final int QUIT = 2;
    private static final int RESPAWN = 8;
    private static final int WORLD = 16;
    /** Requests follow in the block, as JSON. */
    private static final int ASKS = 32;
    private static final int TYPING = 64;
    private static final int EDITING = 128;
    private static final int VIEWS = 256;
    /** The player wants Minecraft's own menus. */
    private static final int FAMILIAR = 512;
    /** Nothing of the HUD shows behind the menu. */
    private static final int CLEAR = 1024;
    /** Kestrel draws the blocks of Minecraft's own picture. */
    private static final int FLAT = 2048;
    /** Marks the quick menu's own key for the native half. */
    private static final int QUICK = 1 << 20;

    /** Runs after each frame. Only the self-running test sets this. */
    static Runnable after;

    private static boolean tried;
    static boolean ready;
    private static boolean original;
    static boolean familiar;
    private static float scale = 1;
    private static int waiting;
    /** Left side of the fullscreen window. Tests put it beside the screens. */
    static int corner = Integer.getInteger("kestrel.corner", 0);

    private Hooks() {}

    static void say(String text) {
        System.out.println("[Kestrel] " + text);
    }

    /**
     * NVIDIA's driver hands what the game draws to a thread of its own, and every finished frame then waits until that
     * thread wakes up and is done. That is longer than drawing the frame. It has to do without where messages have to
     * come in order, so those are on with every message left out.
     */
    private static void direct() {
        if (GL11.glGetString(GL11.GL_VENDOR).startsWith("NVIDIA")
                && GLContext.getCapabilities().GL_KHR_debug) {
            GL11.glEnable(KHRDebug.GL_DEBUG_OUTPUT);
            GL11.glEnable(KHRDebug.GL_DEBUG_OUTPUT_SYNCHRONOUS);
            KHRDebug.glDebugMessageControl(GL11.GL_DONT_CARE, GL11.GL_DONT_CARE,
                    GL11.GL_DONT_CARE, null, false);
        }
    }

    private static void start() {
        tried = true;
        try {
            Native.load();
            direct();
            // Otherwise each frame waits while other programs are busy. With few cores, the game's other threads need theirs.
            if (Runtime.getRuntime().availableProcessors() >= 4) {
                Thread.currentThread().setPriority(Thread.MAX_PRIORITY);
            }
            scale = Math.max(1, Toolkit.getDefaultToolkit().getScreenResolution() / 96f);
            Native.begin();
            Native.text(Agent.folder.getPath());
            Native.text(MinecraftClient.getInstance().runDirectory.getAbsolutePath());
            org.lwjgl.opengl.DisplayMode screen = Display.getDesktopDisplayMode();
            Native.block().putInt(screen.getWidth()).putInt(screen.getHeight()).putInt(screen.getFrequency());
            int todo = Native.open();
            World.wanted = (todo & WORLD) != 0;
            World.flat = (todo & FLAT) != 0;
            Views.on = (todo & VIEWS) != 0;
            familiar = (todo & FAMILIAR) != 0;
            Plugins.names(Native.read());
            quick = quickKey(MinecraftClient.getInstance().options);
            ready = true;
            say("Ready.");
            Requests.first();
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

    /** Opens and closes the quick menu. */
    private static KeyBinding quick;

    /** Add the quick menu's key to the game's own, so it can be changed and is saved like them. */
    private static KeyBinding quickKey(GameOptions options) {
        KeyBinding key = new KeyBinding("Quick menu", Keyboard.KEY_RSHIFT, "key.categories.ui");
        KeyBinding[] all = java.util.Arrays.copyOf(options.allKeys, options.allKeys.length + 1);
        all[all.length - 1] = key;
        options.allKeys = all;
        // The game read its options before this key was there.
        try (java.util.Scanner file = new java.util.Scanner(
                new File(MinecraftClient.getInstance().runDirectory, "options.txt"), "UTF-8")) {
            String start = "key_" + key.getTranslationKey() + ":";
            while (file.hasNextLine()) {
                String line = file.nextLine();
                if (line.startsWith(start)) {
                    key.setCode(Integer.parseInt(line.substring(start.length()).trim()));
                }
            }
        } catch (java.io.IOException | NumberFormatException missing) {
            // It stays Right Shift.
        }
        KeyBinding.updateKeysByCode();
        return key;
    }

    /** Give the window Kestrel's icon, small for its title bar and large for the taskbar. */
    static void icon() {
        try {
            ByteBuffer[] all = new ByteBuffer[2];
            for (int i = 0; i < 2; i++) {
                BufferedImage picture = ImageIO.read(Hooks.class.getResource(i == 0 ? "16.png" : "32.png"));
                int size = picture.getWidth();
                all[i] = BufferUtils.createByteBuffer(size * size * 4).order(ByteOrder.BIG_ENDIAN);
                for (int color : picture.getRGB(0, 0, size, size, null, 0, size)) {
                    all[i].putInt(color << 8 | color >>> 24);
                }
                all[i].flip();
            }
            Display.setIcon(all);
        } catch (Exception problem) {
            say("The window keeps Minecraft's icon. " + problem);
        }
    }

    /** The window's size as one number, when it was last looked at. */
    private static int sized;

    /**
     * Show the finished frame. A minimized window shows nothing and never waits
     * for the screen, so drawing on would pile up work that has to be finished
     * before the game answers again.
     */
    public static void update() {
        if (Start.draws()) {
            Start.breathe();
            return;
        }
        Speed.over();
        Start.over();
        Display.update();
        MinecraftClient client = MinecraftClient.getInstance();
        if (!client.options.fullscreen && Display.getWidth() > 0 && Display.getWidth() * 31 + Display.getHeight() != sized) {
            // Leaving fullscreen brings back this size, not the one the game started with.
            sized = Display.getWidth() * 31 + Display.getHeight();
            Reach.set(client, MinecraftClient.class, "ah", Display.getWidth()); // tempWidth
            Reach.set(client, MinecraftClient.class, "ai", Display.getHeight());
        }
        // While the screen sets the pace, drivers hold the game back in the first
        // question after a picture, not in the call above. Otherwise a question
        // would only keep the game from working while the driver does.
        if (client.options.vsync) {
            GL11.glGetInteger(GL11.GL_MATRIX_MODE);
        }
        Speed.mark(Speed.GAME);
        boolean hidden = Display.isCreated() && !Display.isVisible();
        client.skipGameRender = hidden;
        if (hidden) {
            try {
                Thread.sleep(30);
            } catch (InterruptedException stopped) {
                Thread.currentThread().interrupt();
            }
        }
    }

    /**
     * Fullscreen is a window without borders that covers the screen. The screen
     * keeps its mode, so changing to another program and back takes no time.
     */
    public static void setFullscreen(boolean on) throws org.lwjgl.LWJGLException {
        System.setProperty("org.lwjgl.opengl.Window.undecorated", String.valueOf(on));
        Display.setLocation(on || corner < 0 ? corner : -1, on ? 0 : -1);
        // This makes the window again, as wide as the mode says.
        Display.setDisplayMode(on ? Display.getDesktopDisplayMode() : Display.getDisplayMode());
        // LWJGL gives the new window no border to resize it by, and only acts on a change.
        Display.setResizable(false);
        Display.setResizable(!on);
        Start.again();
    }

    static void stop(Throwable problem) {
        ready = false;
        World.stop();
        Plugins.stop();
        Stage.drop(MinecraftClient.getInstance());
        Portal.drop();
        say("Kestrel is off. " + (problem.getMessage() == null ? problem : problem.getMessage()));
        MinecraftClient client = MinecraftClient.getInstance();
        if (client.currentScreen instanceof MenuScreen) {
            original();
        } else if (Boxes.owns(client.currentScreen) && client.player != null) {
            // Its slots were moved to where the theme wants them.
            client.player.closeHandledScreen();
        }
    }

    /** The game is about to show a screen. Its pause menu becomes Kestrel's. */
    /** Keys that are still down after a screen closes keep working, as in later versions. */
    public static void held() {
        MinecraftClient client = MinecraftClient.getInstance();
        if (client.options == null || client.player == null) {
            return;
        }
        for (KeyBinding key : client.options.allKeys) {
            if (key.getCode() > 0 && Keyboard.isKeyDown(key.getCode())) {
                KeyBinding.setKeyPressed(key.getCode(), true);
            }
        }
    }

    public static boolean missing(Object what) {
        return what == null;
    }

    /** Whether a player isn't in the team that a server takes them out of. */
    public static boolean stranger(Object scores, String player, Object team) {
        return ((net.minecraft.scoreboard.Scoreboard) scores).getPlayerTeam(player) != team;
    }

    /** A server may offer the pack of a saved world. Nothing else on this computer is its business. */
    public static boolean snoops(Object to, Object packet) {
        net.minecraft.network.packet.s2c.play.ResourcePackSendS2CPacket pack =
                (net.minecraft.network.packet.s2c.play.ResourcePackSendS2CPacket) packet;
        if (!outside(pack.getURL())) {
            return false;
        }
        say("A server asked for a file outside of the worlds. Kestrel declined.");
        ((net.minecraft.client.network.ClientPlayNetworkHandler) to).getClientConnection().send(
                new net.minecraft.network.packet.c2s.play.ResourcePackStatusC2SPacket(pack.getHash(),
                        net.minecraft.network.packet.c2s.play.ResourcePackStatusC2SPacket.Status.FAILED_DOWNLOAD));
        return true;
    }

    static boolean outside(String url) {
        if (!url.startsWith("level://")) {
            return false;
        }
        String path = url.substring(8).replace('\\', '/');
        return path.contains("..") || path.contains(":") || path.startsWith("/") || !path.endsWith("/resources.zip");
    }

    public static Object screen(Object next) {
        Start.loaded();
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
                if (!Way.leaving()) {
                    Way.stop();
                }
            }
            return new MenuScreen(MenuScreen.HOME);
        }
        if (next == null && client.player != null && client.player.getHealth() <= 0) {
            return new MenuScreen(MenuScreen.DEAD);
        }
        return next != null && next.getClass() == GameMenuScreen.class ? new MenuScreen(MenuScreen.PAUSED) : next;
    }

    /** The game is about to change to this world, or to none. */
    public static void world(Object next) {
        try {
            Fixes.leave(MinecraftClient.getInstance(), next);
            Stage.change(MinecraftClient.getInstance(), next);
        } catch (Throwable problem) {
            stop(problem);
        }
    }

    /** How many pictures a second the game's main menu gets. */
    public static int rate(int usual) {
        return Stage.rate(usual);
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

    private static boolean clear;

    /** Whether the open menu wants no HUD behind it. Plugins and timers still go on. */
    public static boolean clear() {
        MinecraftClient client = MinecraftClient.getInstance();
        if (!clear || !ready || !(client.currentScreen instanceof MenuScreen)) {
            return false;
        }
        client.gameRenderer.setupHudMatrixMode();
        hud();
        return true;
    }

    /** The game drew its own HUD, below any open screen. */
    public static void hud() {
        MinecraftClient client = MinecraftClient.getInstance();
        Parts.end(client);
        if (ready && client.world != null && client.player != null) {
            try {
                Plugins.hud(client, scale);
            } catch (Throwable problem) {
                stop(problem);
            }
        }
        Between.done();
    }

    private static long shown;
    private static String task = "";
    /** For tests, which can take a picture then. */
    static boolean opening;

    /** The game reports how far it is with a world. Answers whether Kestrel showed it. */
    public static boolean progress(Object renderer, int percent) {
        MinecraftClient client = MinecraftClient.getInstance();
        if (!ready || !Views.on || !Reach.<Boolean>get(client, MinecraftClient.class, "B") || !client.isOnThread()) {
            return false;
        }
        Class<?> in = net.minecraft.client.render.LoadingScreenRenderer.class;
        String title = Reach.get(renderer, in, "c");
        String note = Reach.get(renderer, in, "a");
        long now = System.currentTimeMillis();
        if (now - shown < 30 && task.equals(title + note)) {
            return true;
        }
        shown = now;
        task = title + note;
        if (Portal.on() && !Way.on() || Portal.over() || Way.leaving()) {
            // The portal is over it, or the menu's last picture. And a world that closes
            // has nothing to show for a moment, so what is on the display stays.
            return true;
        }
        try {
            if (Way.on()) {
                Views.way(client, Way.tell(client));
            } else {
                boolean leaving = title.isEmpty();
                Views.wait(client, !leaving ? title : Requests.saving() ? "Saving your world" : "Leaving", note,
                        percent < 0 ? -1 : Math.min(100, percent) / 100f);
            }
            client.getFramebuffer().bind(true);
            GlStateManager.clear(GL11.GL_COLOR_BUFFER_BIT | GL11.GL_DEPTH_BUFFER_BIT);
            if (client.world == null) {
                Stage.draw(client, false);
            }
            Portal.draw(client);
            Stage.tell();
            show(client, MenuScreen.VIEW, true);
            if (after != null) {
                opening = true;
                after.run();
                opening = false;
            }
            client.getFramebuffer().unbind();
            client.getFramebuffer().draw(client.width, client.height);
            client.updateDisplay();
        } catch (Throwable problem) {
            stop(problem);
        }
        return true;
    }

    /** The game waits for a world to open and looks five times a second. Show the way in the meantime. */
    public static void nap(long time) throws InterruptedException {
        MinecraftClient client = MinecraftClient.getInstance();
        long end = System.currentTimeMillis() + time;
        for (long left = time; left > 0 && !client.getServer().isLoading(); left = end - System.currentTimeMillis()) {
            Thread.sleep(Math.min(left, 32));
            if (!progress(client.loadingScreenRenderer, -1)) {
                Thread.sleep(Math.max(0, end - System.currentTimeMillis()));
                return;
            }
        }
    }

    /** Leave the world with the next step of the menu. */
    static void leave() {
        waiting |= QUIT;
    }

    /** The game finished drawing a frame, and it isn't on the display yet. */
    public static void frame() {
        Plugins.end();
        // Whatever changes in a menu, a setting or a key can wait for the next picture of the screen.
        if (Between.between && !Pad.using && !Free.on() && !Portal.on() && !Way.on()) {
            Plugins.ran = false;
            if (after != null) {
                after.run();
            }
            return;
        }
        Shapes.tick();
        if (!tried) {
            start();
        }
        if (ready) {
            try {
                Plugins.unseen(MinecraftClient.getInstance(), scale);
                draw(MinecraftClient.getInstance());
            } catch (Throwable problem) {
                stop(problem);
            }
        }
        Start.finish();
        if (after != null) {
            after.run();
        }
    }

    private static void draw(MinecraftClient client) {
        Replay.drawn(client);
        Sounds.step();
        Way.close(client);
        Pad.frame(client);
        Free.frame(client);
        boolean view = Views.owns(client.currentScreen);
        int menu = client.currentScreen instanceof MenuScreen ? ((MenuScreen) client.currentScreen).kind
                : view ? MenuScreen.VIEW : 0;
        if (client.world != null) {
            Requests.entered(client);
        }
        Book.look(client);
        Tape.step(client);
        Replay.due = true;
        boolean opens = Plugins.opens;
        Plugins.opens = false;
        while (quick.wasPressed()) {
            opens = true;
        }
        if (opens && client.currentScreen == null && client.player != null) {
            client.setScreen(new MenuScreen(MenuScreen.QUICK));
            menu = MenuScreen.QUICK;
        }
        // The game shows nothing of its own then: the first look at a world, or the last one.
        boolean way = Way.goes(client) && Views.on && !view && (menu == 0 || menu == MenuScreen.HOME);
        if (way) {
            menu = MenuScreen.VIEW;
        }
        if (menu == 0 && wasOpen == 0) {
            // Kestrel hears once that its menu closed.
            Portal.draw(client);
            return;
        }
        if (way) {
            Views.way(client, Way.tell(client));
            while (client.world == null && (Mouse.next() || Keyboard.next())) {
                // Nothing to press yet.
            }
        } else if (menu != 0) {
            if (menu != wasOpen && !view) {
                if (menu == MenuScreen.PAUSED && !Place.known(client)) {
                    Requests.picture(client);
                }
                News.all(client, menu);
                News.next.addProperty("loading", Requests.loading);
            }
            input(client);
            if (view) {
                Views.tell(client);
            } else {
                Views.closed();
            }
        } else {
            Views.closed();
        }
        if (client.world == null && menu != 0) {
            Stage.draw(client, menu == MenuScreen.HOME);
            if (menu == MenuScreen.HOME) {
                Stage.measure(client);
                if (Views.editing) {
                    Plugins.edited(client, scale);
                }
            }
        }
        Portal.draw(client);
        Stage.tell();
        show(client, menu, view || way);
    }

    private static void show(MinecraftClient client, int menu, boolean view) {
        if (menu != 0 && !News.next.entrySet().isEmpty()) {
            String news = News.next.toString();
            News.next = new JsonObject();
            Native.tell(news);
        }
        wasOpen = menu;
        ByteBuffer b = Native.begin();
        b.putInt(client.width).putInt(client.height).putFloat(scale);
        b.putInt(menu);
        Native.text(client.getSession().getUsername());
        Native.text(client.world == null || client.interactionManager == null ? ""
                : News.mode(client.interactionManager.getCurrentGameMode().getName()));

        int todo = Native.frame();
        if ((todo & ASKS) != 0) {
            Requests.add(Native.read());
        }
        World.wanted = (todo & WORLD) != 0;
        World.flat = (todo & FLAT) != 0;
        Views.on = (todo & VIEWS) != 0;
        familiar = (todo & FAMILIAR) != 0;
        clear = (todo & CLEAR) != 0;
        Views.typing = (todo & TYPING) != 0;
        Views.editing = (todo & EDITING) != 0;
        waiting |= todo;
        if (menu != 0) {
            Views.start();
            client.gameRenderer.setupHudMatrixMode();
            GlStateManager.clear(GL11.GL_DEPTH_BUFFER_BIT);
            Plugins.pictures(client, Native.block(), true);
            if (view && (Views.hasTip() || Pad.shows())) {
                Native.begin().putInt(client.width).putInt(client.height).putFloat(scale);
                Native.above();
            }
        }
        if (Way.holds(client)) {
            Portal.hold(client);
        }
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
            mouse(client, Mouse.getEventX(), client.height - 1 - Mouse.getEventY(), Mouse.getEventButton(),
                    Mouse.getEventButtonState(), Mouse.getEventDWheel());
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
            if (code == client.options.screenshotKey.getCode() && !Keyboard.isRepeatEvent()) {
                client.handleKeyInput();
                continue;
            }
            key(client, code, Keyboard.getEventCharacter(), Keyboard.isRepeatEvent(),
                    Screen.hasControlDown() && !Screen.hasAltDown());
        }
    }

    /** One change of the mouse, in the window's pixels from the top left. `button` is -1 for none. */
    static void mouse(MinecraftClient client, int x, int y, int button, boolean down, int wheel) {
        Views.mouseX = x;
        Views.mouseY = y;
        Native.begin().putInt(0).putFloat(x / scale).putFloat(y / scale);
        Native.on(Screen.hasAltDown());
        Native.input();
        if (button == 0) {
            Native.begin().putInt(1);
            Native.on(down);
            Native.on(Screen.hasShiftDown());
            Native.on(Screen.hasControlDown());
            Native.input();
        }
        if (button > 0) {
            Native.begin().putInt(5).putInt(button);
            Native.on(down);
            Native.input();
        }
        if (wheel != 0) {
            Native.begin().putInt(2).putFloat(wheel / 120f);
            Native.on(Screen.hasShiftDown());
            Native.on(Screen.hasControlDown());
            Native.input();
        }
        if (Views.owns(client.currentScreen)) {
            Views.mouse(client, x, y, button, down, wheel);
        }
    }

    static void key(MinecraftClient client, int code, char letter, boolean repeat, boolean ctrl) {
        if (!ctrl && Views.owns(client.currentScreen) && Views.key(client, code)) {
            return;
        }
        // A letter closes the quick menu only when it isn't being typed.
        Screen open = client.currentScreen;
        boolean close = open instanceof MenuScreen && ((MenuScreen) open).kind == MenuScreen.QUICK
                && quick.getCode() != 0 && code == quick.getCode() && (letter < ' ' || !Views.typing);
        Native.begin().putInt(3).putInt(close ? code | QUICK : code);
        Native.on(Screen.hasShiftDown());
        Native.on(ctrl);
        Native.on(repeat);
        Native.block().putInt(letter);
        Native.input();
    }

    /** The game draws the open screen, unless Kestrel does. */
    public static void render(Object screen, int mouseX, int mouseY, float part) {
        if (!Views.owns(screen)) {
            ((Screen) screen).render(mouseX, mouseY, part);
        }
    }

    /** The game reads the mouse and keyboard for the open screen, 20 times a second. */
    public static void handle(Object screen) throws java.io.IOException {
        if (!Views.owns(screen)) {
            ((Screen) screen).handleInput();
            return;
        }
        try {
            input(MinecraftClient.getInstance());
            work();
        } catch (Throwable problem) {
            stop(problem);
        }
    }

    /** The player holds the key for the player list. Answers whether Kestrel shows it. */
    public static boolean players(Object list, Object objective) {
        if (!ready || !Players.on) {
            return false;
        }
        try {
            Players.seen(MinecraftClient.getInstance(), list, objective);
        } catch (Throwable problem) {
            stop(problem);
            return false;
        }
        return true;
    }

    public static void suggested(Object all) {
        if (ready && Views.on) {
            Views.suggested((String[]) all);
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
        if (Views.owns(client.currentScreen)) {
            Views.work(client);
        }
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
                if (client.isIntegratedServerRunning() && Views.on) {
                    Way.begin(Way.LEAVE, client.getServer().getServerName(), "");
                }
                client.world.disconnect();
                client.connect(null);
            }
            client.setScreen(new TitleScreen());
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
