package kestrel;

import java.nio.ByteBuffer;
import net.minecraft.client.MinecraftClient;
import org.lwjgl.BufferUtils;
import org.lwjgl.input.Keyboard;
import org.lwjgl.input.Mouse;
import org.lwjgl.opengl.Display;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL12;
import org.lwjgl.opengl.GL13;
import org.lwjgl.opengl.SharedDrawable;

/**
 * Kestrel's start screen, in place of Mojang's. A thread of its own draws it while
 * the game loads, and the game's thread draws the end over its first menu.
 */
public final class Start {
    /** The parts of the game that say when they load. */
    private static final int PARTS = 13;
    /** It ends faster than in the launcher's first look, because loading is over soon. */
    private static final float RATE = 1.6f;
    /** How far the end goes on while the first menu isn't there, and until nothing is left. */
    private static final float HOLD = 1.4f;
    private static final float OVER = 2.75f;

    private static volatile Thread thread;
    private static volatile boolean halt;
    private static volatile int loaded;
    private static volatile boolean there;
    private static SharedDrawable own;
    private static Thread game;
    private static long answered;
    /** Whether anything of it is still to be seen. */
    static boolean on;
    private static boolean still;
    /** Whether it only goes out, since the way into a world has a bird of its own. */
    private static boolean fades;

    // One thread after the other uses these.
    private static float time;
    private static float full;
    private static float end;
    private static long last;
    private static int pictures;
    private static long longest;
    private static int texture;
    private static int wide;
    private static int high;
    private static ByteBuffer pixels;

    private Start() {}

    /** Right after the window and its first context are there. */
    public static void begin() {
        try {
            game = Thread.currentThread();
            // A new window is white until something is drawn.
            GL11.glClearColor(15 / 255f, 20 / 255f, 27 / 255f, 1);
            GL11.glClear(GL11.GL_COLOR_BUFFER_BIT);
            Display.swapBuffers();
            Hooks.icon();
            Native.load();
            still = Native.calm();
            own = new SharedDrawable(Display.getDrawable());
            on = true;
            draw();
        } catch (Throwable problem) {
            on = false;
            Hooks.say("Minecraft's start screen stays. " + problem);
        }
    }

    private static void draw() {
        halt = false;
        last = System.nanoTime();
        thread = new Thread("Kestrel start") {
            @Override
            public void run() {
                try {
                    own.makeCurrent();
                    while (!halt) {
                        long from = System.nanoTime();
                        paint(HOLD);
                        own.swapBuffers();
                        Thread.sleep(Math.max(1, 16 - (System.nanoTime() - from) / 1000000));
                    }
                    GL11.glDeleteTextures(texture);
                    GL11.glFinish();
                    own.releaseContext();
                } catch (Throwable problem) {
                    Hooks.say("The start screen stopped. " + problem);
                }
                texture = 0;
            }
        };
        thread.setDaemon(true);
        thread.setPriority(Thread.MAX_PRIORITY);
        thread.start();
    }

    private static void halt() {
        halt = true;
        try {
            thread.join(2000);
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt();
        }
        thread = null;
    }

    /** One more part of the game begins to load. */
    public static void step() {
        loaded++;
        breathe();
    }

    /** Runs whenever the game reads a file, so that Windows gets answers while it loads. */
    public static void breathe() {
        if (thread != null && Thread.currentThread() == game && System.nanoTime() - answered > 50000000) {
            Display.processMessages();
            answered = System.nanoTime();
        }
    }

    /** Whether the other thread draws, and the game must not. */
    public static boolean draws() {
        return thread != null;
    }

    /** The window is about to be made again. Answers whether `resume` has to follow. */
    static boolean pause() {
        boolean was = draws();
        if (was) {
            halt();
        }
        return was;
    }

    static void resume() {
        draw();
    }

    /** The game opens its first screen. */
    static void loaded() {
        there = true;
    }

    /** The first screen is drawn, but not shown yet. The game goes on from here. */
    static void finish() {
        if (draws() && there) {
            halt();
            own.destroy();
            own = null;
            Hooks.say("The start screen showed " + pictures + " pictures in " + Math.round(time * 1000)
                    + " ms, at most " + longest / 1000000 + " ms apart.");
            last = System.nanoTime();
        }
    }

    /** The end of it, over what the game drew. */
    static void over() {
        if (!on || draws()) {
            return;
        }
        fades |= end <= HOLD && Way.on();
        if (end > (still ? 1.4f : fades ? 2 : OVER)) {
            on = false;
            GL11.glDeleteTextures(texture);
            pixels = null;
            return;
        }
        GL11.glPushAttrib(GL11.GL_ALL_ATTRIB_BITS);
        paint(OVER + 1);
        GL11.glPopAttrib();
    }

    /** Nothing can be pressed before it can be seen. A press only makes the end come sooner. */
    static void input() {
        if (!on || draws()) {
            return;
        }
        boolean pressed = false;
        while (Mouse.next()) {
            pressed |= Mouse.getEventButtonState();
        }
        while (Keyboard.next()) {
            pressed |= Keyboard.getEventKeyState();
        }
        if (pressed) {
            end = Math.max(end, 1.75f);
        }
    }

    private static void paint(float until) {
        long now = System.nanoTime();
        pictures++;
        longest = Math.max(longest, now - last);
        // A picture that took long doesn't make the end jump.
        float gone = Math.min(0.05f, (now - last) / 1e9f);
        last = now;
        time += gone;
        full = Math.min(1, full + ((there ? 1.01f : Math.min(0.98f, loaded / (float) PARTS)) - full) * gone * 12);
        if (there && full > 0.99f) {
            full = 1;
            end = Math.max(end, Math.min(until, end + gone * RATE));
        }
        int width = Math.max(1, Display.getWidth());
        int height = Math.max(1, Display.getHeight());
        int p = Math.max(2, Math.round(width / 420f));
        int w = (width + p - 1) / p;
        int h = (height + p - 1) / p;
        GL13.glActiveTexture(GL13.GL_TEXTURE0);
        if (texture == 0 || w != wide || h != high) {
            if (texture == 0) {
                texture = GL11.glGenTextures();
            }
            wide = w;
            high = h;
            pixels = BufferUtils.createByteBuffer(w * h * 4);
            GL11.glBindTexture(GL11.GL_TEXTURE_2D, texture);
            GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MIN_FILTER, GL11.GL_NEAREST);
            GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MAG_FILTER, GL11.GL_NEAREST);
            GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_WRAP_S, GL12.GL_CLAMP_TO_EDGE);
            GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_WRAP_T, GL12.GL_CLAMP_TO_EDGE);
            GL11.glTexImage2D(GL11.GL_TEXTURE_2D, 0, GL11.GL_RGBA8, w, h, 0, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE,
                    (ByteBuffer) null);
        }
        // Words only for someone who has waited a while.
        int note = time < 5 || there ? 0 : loaded < 4 ? 1 : loaded < 8 ? 2 : loaded < 11 ? 3 : 4;
        Native.start(pixels, w, h, time, full, end, still ? 1 : fades ? 2 : 0, note);
        GL11.glViewport(0, 0, width, height);
        GL11.glMatrixMode(GL11.GL_PROJECTION);
        GL11.glPushMatrix();
        GL11.glLoadIdentity();
        GL11.glOrtho(0, width, height, 0, -1, 1);
        GL11.glMatrixMode(GL11.GL_MODELVIEW);
        GL11.glPushMatrix();
        GL11.glLoadIdentity();
        for (int off : new int[] {GL11.GL_DEPTH_TEST, GL11.GL_CULL_FACE, GL11.GL_ALPHA_TEST, GL11.GL_LIGHTING,
            GL11.GL_FOG, GL11.GL_SCISSOR_TEST, GL11.GL_COLOR_LOGIC_OP}) {
            GL11.glDisable(off);
        }
        GL11.glEnable(GL11.GL_BLEND);
        GL11.glBlendFunc(GL11.GL_SRC_ALPHA, GL11.GL_ONE_MINUS_SRC_ALPHA);
        GL11.glEnable(GL11.GL_TEXTURE_2D);
        GL11.glBindTexture(GL11.GL_TEXTURE_2D, texture);
        GL11.glTexSubImage2D(GL11.GL_TEXTURE_2D, 0, 0, 0, w, h, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, pixels);
        GL11.glColor4f(1, 1, 1, 1);
        GL11.glBegin(GL11.GL_QUADS);
        for (int i = 0; i < 4; i++) {
            int x = i / 2;
            int y = (i + 1) / 2 % 2;
            GL11.glTexCoord2f(x, y);
            GL11.glVertex2f(x * w * p, y * h * p);
        }
        GL11.glEnd();
        GL11.glPopMatrix();
        GL11.glMatrixMode(GL11.GL_PROJECTION);
        GL11.glPopMatrix();
        GL11.glMatrixMode(GL11.GL_MODELVIEW);
    }
}
