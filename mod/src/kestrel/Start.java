package kestrel;

import java.awt.image.BufferedImage;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import javax.imageio.ImageIO;
import org.lwjgl.BufferUtils;
import org.lwjgl.input.Keyboard;
import org.lwjgl.input.Mouse;
import org.lwjgl.opengl.Display;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL12;
import org.lwjgl.opengl.GL13;

/** Kestrel's logo, in place of Mojang's, while the game loads. It goes out over the first menu. */
public final class Start {
    /** Seconds. */
    private static final float FADE = 0.3f;

    private static BufferedImage logo;
    private static Thread game;
    private static long answered;
    private static int wide;
    private static int high;
    /** Whether the game still loads, and nothing else may be drawn. */
    private static boolean loads;
    private static boolean there;
    /** Whether anything of it is still to be seen. */
    static boolean on;
    private static float left = 1;
    private static long last;

    private Start() {}

    /** Right after the window and its first context are there. */
    public static void begin() {
        try {
            game = Thread.currentThread();
            Hooks.icon();
            logo = ImageIO.read(Start.class.getResource("logo.png"));
            on = loads = true;
            show();
        } catch (Throwable problem) {
            on = loads = false;
            Hooks.say("Minecraft's start screen stays. " + problem);
        }
    }

    /** Runs whenever the game reads a file, so that Windows gets answers while it loads. */
    public static void breathe() {
        if (loads && Thread.currentThread() == game && System.nanoTime() - answered > 50000000) {
            Display.processMessages();
            answered = System.nanoTime();
            if (Display.getWidth() != wide || Display.getHeight() != high) {
                show();
            }
        }
    }

    /** Whether the logo shows, and the game must not draw its own. */
    public static boolean draws() {
        return loads;
    }

    /** The window was made again, so it is empty. */
    static void again() {
        if (loads) {
            show();
        }
    }

    /** The game opens its first screen. */
    static void loaded() {
        there = true;
    }

    /** The first screen is drawn, but not shown yet. The game goes on from here. */
    static void finish() {
        if (loads && there) {
            loads = false;
            last = System.nanoTime();
            // Nobody meant what they pressed before there was a menu.
            while (Mouse.next() || Keyboard.next()) {
                continue;
            }
        }
    }

    /** The end of it, over what the game drew. */
    static void over() {
        if (!on || loads) {
            return;
        }
        long now = System.nanoTime();
        // A picture that took long doesn't make it jump.
        left -= Math.min(0.05f, (now - last) / 1e9f) / FADE;
        last = now;
        if (left <= 0) {
            on = false;
            logo = null;
            return;
        }
        GL11.glPushAttrib(GL11.GL_ALL_ATTRIB_BITS);
        paint(left);
        GL11.glPopAttrib();
    }

    private static void show() {
        GL11.glPushAttrib(GL11.GL_ALL_ATTRIB_BITS);
        paint(1);
        GL11.glPopAttrib();
        try {
            Display.swapBuffers();
        } catch (org.lwjgl.LWJGLException problem) {
            Hooks.say("The logo isn't shown. " + problem);
        }
    }

    private static void paint(float seen) {
        wide = Math.max(1, Display.getWidth());
        high = Math.max(1, Display.getHeight());
        int w = logo.getWidth();
        int h = logo.getHeight();
        int scale = Math.max(1, Math.round(wide / (w * 4.5f)));
        int x = (wide - w * scale) / 2;
        int y = (high - h * scale) / 2;
        ByteBuffer pixels = BufferUtils.createByteBuffer(w * h * 4).order(ByteOrder.BIG_ENDIAN);
        for (int color : logo.getRGB(0, 0, w, h, null, 0, w)) {
            pixels.putInt(color << 8 | color >>> 24);
        }
        pixels.flip();
        GL13.glActiveTexture(GL13.GL_TEXTURE0);
        GL11.glViewport(0, 0, wide, high);
        GL11.glMatrixMode(GL11.GL_PROJECTION);
        GL11.glPushMatrix();
        GL11.glLoadIdentity();
        GL11.glOrtho(0, wide, high, 0, -1, 1);
        GL11.glMatrixMode(GL11.GL_MODELVIEW);
        GL11.glPushMatrix();
        GL11.glLoadIdentity();
        for (int off : new int[] {GL11.GL_DEPTH_TEST, GL11.GL_CULL_FACE, GL11.GL_ALPHA_TEST, GL11.GL_LIGHTING,
            GL11.GL_FOG, GL11.GL_SCISSOR_TEST, GL11.GL_COLOR_LOGIC_OP, GL11.GL_TEXTURE_2D}) {
            GL11.glDisable(off);
        }
        GL11.glEnable(GL11.GL_BLEND);
        GL11.glBlendFunc(GL11.GL_SRC_ALPHA, GL11.GL_ONE_MINUS_SRC_ALPHA);
        GL11.glColor4f(15 / 255f, 20 / 255f, 27 / 255f, seen);
        box(0, 0, wide, high);
        GL11.glEnable(GL11.GL_TEXTURE_2D);
        // Made again each time, since the window's context may be another one by now.
        int texture = GL11.glGenTextures();
        GL11.glBindTexture(GL11.GL_TEXTURE_2D, texture);
        GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MIN_FILTER, GL11.GL_NEAREST);
        GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MAG_FILTER, GL11.GL_NEAREST);
        GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_WRAP_S, GL12.GL_CLAMP_TO_EDGE);
        GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_WRAP_T, GL12.GL_CLAMP_TO_EDGE);
        GL11.glTexImage2D(GL11.GL_TEXTURE_2D, 0, GL11.GL_RGBA8, w, h, 0, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, pixels);
        GL11.glColor4f(1, 1, 1, seen);
        box(x, y, w * scale, h * scale);
        GL11.glDeleteTextures(texture);
        GL11.glPopMatrix();
        GL11.glMatrixMode(GL11.GL_PROJECTION);
        GL11.glPopMatrix();
        GL11.glMatrixMode(GL11.GL_MODELVIEW);
    }

    private static void box(int x, int y, int w, int h) {
        GL11.glBegin(GL11.GL_QUADS);
        for (int i = 0; i < 4; i++) {
            int right = i / 2;
            int low = (i + 1) / 2 % 2;
            GL11.glTexCoord2f(right, low);
            GL11.glVertex2f(x + right * w, y + low * h);
        }
        GL11.glEnd();
    }
}
