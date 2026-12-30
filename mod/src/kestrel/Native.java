package kestrel;

import com.mojang.blaze3d.platform.GLX;
import java.io.File;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gl.Framebuffer;
import org.lwjgl.MemoryUtil;

/** Calls into Kestrel's own library. Values travel in one shared buffer, in order. */
final class Native {
    private static final ByteBuffer BLOCK = ByteBuffer.allocateDirect(1 << 16).order(ByteOrder.nativeOrder());
    private static final long AT = MemoryUtil.getAddress0(BLOCK);

    private Native() {}

    private static native int open(long at, int size);

    private static native int frame(long at, int size);

    private static native int hud(long at, int size);

    private static native int above(long at, int size);

    private static native int input(long at, int size);

    private static native int sticks(long at, int size);

    private static native int tell(long at, int size, long from, int bytes);

    private static native int atlas(long at, int size, long from, int bytes);

    private static native int mesh(long at, int size, long from, int bytes);

    private static native int feed(long at, int size);

    private static native int world(long at, int size);

    private static native int lens(long at, int size);

    private static native int flat(long at, int size, int water);

    private static native int ground(long at, int size);

    private static native int laid(long at, int size);

    private static native int far(long at, int size);

    private static native int keep(long at, int size);

    private static native int leave(long at, int size);

    private static native int hand(long at, int size, int step);

    static boolean loaded;

    /** Again and again is fine: Java loads a library once. */
    static void load() {
        System.load(new File(Agent.folder, System.mapLibraryName("kestrel_bridge")).getPath());
        loaded = true;
    }

    /** What the game works on from here on. See `Speed`. */
    static native void mark(int part);

    /** How far the mouse moved since the last call, right and down, or the smallest number if only the game knows. */
    static native long nudge();

    /** A frame is finished. Answers where the next one goes, see `turn` in shown.rs. */
    static native int shown(int width, int height);

    /** What OpenGL calls the picture that the game draws into, or -1 if that could be any. */
    private static native void target(int frame);

    /** While the world and the HUD are drawn, the game uses the picture of its window. */
    private static void known(boolean known) {
        Framebuffer all = MinecraftClient.getInstance().getFramebuffer();
        target(!known || all == null ? -1 : GLX.supportsFbo() && !Between.window ? all.fbo : Shown.frame);
    }

    /**
     * What the player does with a controller, or null while there is none.
     * @param flags aiming, a menu is open, the controller is in use, and its cross was used last
     * @param hints what its buttons do now: the number of an action, or that of a button plus 100, and a word
     * @param felt how strongly each thing in Pad was felt since the last call. It's emptied.
     */
    static ByteBuffer pad(int flags, float[] felt, java.util.List<Object[]> hints) {
        ByteBuffer block = begin().putInt(flags);
        int count = 0;
        for (float each : felt) {
            count += each > 0 ? 1 : 0;
        }
        block.putInt(count);
        for (int i = 0; i < felt.length; i++) {
            if (felt[i] > 0) {
                block.putInt(i).putFloat(felt[i]);
                felt[i] = 0;
            }
        }
        block.putInt(hints.size());
        for (Object[] each : hints) {
            block.putInt((Integer) each[0]);
            text((String) each[1]);
        }
        int answer = check(sticks(AT, block.capacity()));
        block.clear();
        return answer == 0 ? null : block;
    }

    static ByteBuffer begin() {
        BLOCK.clear();
        return BLOCK;
    }

    static void text(String text) {
        text(BLOCK, text);
    }

    static void text(ByteBuffer to, String text) {
        byte[] bytes = (text == null ? "" : text).getBytes(StandardCharsets.UTF_8);
        int length = Math.min(bytes.length, 1024);
        to.putInt(length).put(bytes, 0, length);
    }

    static void on(boolean value) {
        BLOCK.putInt(value ? 1 : 0);
    }

    private static int check(int answer) {
        return check(BLOCK, answer);
    }

    private static int check(ByteBuffer block, int answer) {
        block.clear();
        if (answer < 0) {
            byte[] text = new byte[Math.max(0, Math.min(block.getInt(), block.remaining()))];
            block.get(text);
            throw new IllegalStateException(new String(text, StandardCharsets.UTF_8));
        }
        return answer;
    }

    static int open() {
        return check(open(AT, BLOCK.capacity()));
    }

    /** What the game has to do. Changed options can then be read from the buffer. */
    static int frame() {
        return check(frame(AT, BLOCK.capacity()));
    }

    /** The library answers with keys to watch, changes and pictures to draw. */
    static int hud() {
        known(true);
        int answer = hud(AT, BLOCK.capacity());
        known(false);
        return check(answer);
    }

    /** Draw what the theme puts above the items in a menu. */
    static void above() {
        check(above(AT, BLOCK.capacity()));
    }

    static void input() {
        check(input(AT, BLOCK.capacity()));
    }

    /** News as JSON. Messages for `Book` have an answer. */
    static int tell(String news) {
        byte[] bytes = news.getBytes(StandardCharsets.UTF_8);
        ByteBuffer text = ByteBuffer.allocateDirect(bytes.length);
        text.put(bytes).clear();
        begin();
        return check(tell(AT, BLOCK.capacity(), MemoryUtil.getAddress0(text), bytes.length));
    }

    /** One of the game's own pictures, as the file that the resource pack in use has. */
    static void art(String name, byte[] file) {
        byte[] first = ("art " + name + "\n").getBytes(StandardCharsets.UTF_8);
        ByteBuffer all = ByteBuffer.allocateDirect(first.length + file.length);
        all.put(first).put(file).clear();
        begin();
        check(tell(AT, BLOCK.capacity(), MemoryUtil.getAddress0(all), all.capacity()));
    }

    /** The text that Kestrel left at the block's current place. */
    static String read() {
        byte[] text = new byte[Math.max(0, Math.min(BLOCK.getInt(), BLOCK.remaining()))];
        BLOCK.get(text);
        return new String(text, StandardCharsets.UTF_8);
    }

    /** Each block's color and the list of pictures on the sheet are in `about`. */
    static void atlas(ByteBuffer about, ByteBuffer pixels) {
        check(about, atlas(MemoryUtil.getAddress0(about), about.capacity(),
                MemoryUtil.getAddress0(pixels), pixels.capacity()));
    }

    static void mesh(int x, int y, int z, int layer, ByteBuffer corners, int bytes) {
        begin().putInt(x).putInt(y).putInt(z).putInt(layer);
        check(mesh(AT, BLOCK.capacity(), MemoryUtil.getAddress0(corners), bytes));
    }

    static void feed(ByteBuffer changes) {
        check(changes, feed(MemoryUtil.getAddress0(changes), changes.capacity()));
    }

    static void far(ByteBuffer changes) {
        check(changes, far(MemoryUtil.getAddress0(changes), changes.capacity()));
    }

    /** Draw the blocks of Minecraft's own picture, or its water. The first answers whether there is any of the second. */
    static int flat(boolean water) {
        // The game's own OpenGL draws into whatever is in use.
        if (!World.grounded) {
            known(true);
        }
        int answer = flat(AT, BLOCK.capacity(), water ? 1 : 0);
        if (!World.grounded) {
            known(false);
        }
        return check(answer);
    }

    /** Whether the game's own OpenGL draws the blocks of Minecraft's own picture, without `atlas`. */
    static boolean ground() {
        begin();
        return check(ground(AT, BLOCK.capacity())) == 1;
    }

    /** Show the HUD as it was drawn last. */
    static void laid() {
        begin();
        check(laid(AT, BLOCK.capacity()));
    }

    static void world() {
        int answer = world(AT, BLOCK.capacity());
        known(false);
        check(answer);
    }

    /** The camera settings, in the order that `World` reads them. */
    static ByteBuffer lens() {
        check(lens(AT, BLOCK.capacity()));
        return BLOCK;
    }

    /**
     * Answers how wide the sun's picture is, or 0. Its matrix is in the block.
     * `world` follows, still for the same picture.
     */
    static int keep() {
        known(true);
        return check(keep(AT, BLOCK.capacity()));
    }

    static ByteBuffer block() {
        return BLOCK;
    }

    /** 1 before the hand is drawn to know what it is made of, 2 and 3 around shimmer, then 0. */
    static void hand(int step) {
        check(hand(AT, BLOCK.capacity(), step));
    }

    static void leave() {
        check(leave(AT, BLOCK.capacity()));
    }
}
