package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import java.nio.FloatBuffer;
import java.nio.IntBuffer;
import net.minecraft.client.MinecraftClient;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;
import org.lwjgl.util.glu.Project;

/**
 * Works out the game's camera on the processor. The game lets OpenGL do that and then asks for the result
 * several times a frame, and each time it waits until the driver has done all it was told.
 */
public final class Eye {
    /** What the game sees and through which lens, column by column. */
    static final float[] VIEW = new float[16];
    static final float[] LENS = new float[16];
    private static final FloatBuffer OUT = BufferUtils.createFloatBuffer(16);
    /** OpenGL has these two matrices right now. */
    private static boolean known;
    /** GameRenderer.setupCamera runs. Its steps are also used for the hand, which OpenGL does alone. */
    private static boolean sets;
    private static float[] now = VIEW;

    private Eye() {}

    public static void begin() {
        sets = true;
    }

    public static void end() {
        sets = false;
        load();
        known = true;
    }

    /** Something else moves the matrices from here on. */
    public static void leave() {
        known = false;
    }

    static boolean known() {
        return known;
    }

    /** Give both to OpenGL. */
    static void load() {
        GL11.glMatrixMode(GL11.GL_PROJECTION);
        load(LENS);
        GL11.glMatrixMode(GL11.GL_MODELVIEW);
        load(VIEW);
    }

    private static void load(float[] matrix) {
        OUT.clear();
        OUT.put(matrix).flip();
        GL11.glLoadMatrix(OUT);
    }

    // In place of the calls in setupCamera, bobViewWhenHurt, bobView and transformCamera.

    public static void mode(int mode) {
        if (sets) {
            now = mode == GL11.GL_PROJECTION ? LENS : VIEW;
        } else {
            GlStateManager.matrixMode(mode);
        }
    }

    public static void identity() {
        if (!sets) {
            GlStateManager.loadIdentity();
            return;
        }
        for (int i = 0; i < 16; i++) {
            now[i] = i % 5 == 0 ? 1 : 0;
        }
    }

    public static void move(float x, float y, float z) {
        if (!sets) {
            GlStateManager.translate(x, y, z);
            return;
        }
        for (int row = 0; row < 4; row++) {
            now[12 + row] += now[row] * x + now[4 + row] * y + now[8 + row] * z;
        }
    }

    public static void scale(float x, float y, float z) {
        if (!sets) {
            GlStateManager.scale(x, y, z);
            return;
        }
        for (int row = 0; row < 4; row++) {
            now[row] *= x;
            now[4 + row] *= y;
            now[8 + row] *= z;
        }
    }

    public static void scale(double x, double y, double z) {
        scale((float) x, (float) y, (float) z);
    }

    public static void turn(float angle, float x, float y, float z) {
        if (!sets) {
            GlStateManager.rotate(angle, x, y, z);
            return;
        }
        turn(now, angle, x, y, z);
    }

    /** The same as glRotate. An axis without a length turns nothing. */
    static void turn(float[] m, double angle, double x, double y, double z) {
        double length = Math.sqrt(x * x + y * y + z * z);
        if (length == 0) {
            return;
        }
        x /= length;
        y /= length;
        z /= length;
        double s = Math.sin(Math.toRadians(angle));
        double c = Math.cos(Math.toRadians(angle));
        double d = 1 - c;
        for (int row = 0; row < 4; row++) {
            double a = m[row];
            double b = m[4 + row];
            double e = m[8 + row];
            m[row] = (float) (a * (x * x * d + c) + b * (y * x * d + z * s) + e * (x * z * d - y * s));
            m[4 + row] = (float) (a * (x * y * d - z * s) + b * (y * y * d + c) + e * (y * z * d + x * s));
            m[8 + row] = (float) (a * (x * z * d + y * s) + b * (y * z * d - x * s) + e * (z * z * d + c));
        }
    }

    public static void lens(float angle, float shape, float near, float far) {
        if (!sets) {
            Project.gluPerspective(angle, shape, near, far);
            return;
        }
        double half = Math.toRadians(angle / 2);
        double sine = Math.sin(half);
        if (far == near || sine == 0 || shape == 0) {
            return;
        }
        double wide = Math.cos(half) / sine;
        for (int row = 0; row < 4; row++) {
            double c = now[8 + row];
            double d = now[12 + row];
            now[row] *= wide / shape;
            now[4 + row] *= wide;
            now[8 + row] = (float) (-c * (far + near) / (far - near) - d);
            now[12 + row] = (float) (-c * 2 * near * far / (far - near));
        }
    }

    // In place of the questions in Camera.update and Frustum.

    public static void get(int what, FloatBuffer to) {
        if (!known) {
            GL11.glGetFloat(what, to);
            return;
        }
        float[] from = what == GL11.GL_PROJECTION_MATRIX ? LENS : VIEW;
        for (int i = 0; i < 16; i++) {
            to.put(to.position() + i, from[i]);
        }
    }

    public static void window(int what, IntBuffer to) {
        if (!known) {
            GL11.glGetInteger(what, to);
            return;
        }
        MinecraftClient client = MinecraftClient.getInstance();
        int at = to.position();
        to.put(at, 0).put(at + 1, 0).put(at + 2, client.width).put(at + 3, client.height);
    }
}
