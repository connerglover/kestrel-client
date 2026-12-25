package kestrel;

import net.minecraft.entity.Entity;
import org.lwjgl.opengl.GL11;

/** Capes that hang like cloth. The game turns each as one stiff board, and that stays. */
public final class Capes {
    private static final int ROWS = 16;
    static int wave;
    /** How far the player who wears it moves in a tick. */
    private static float speed;

    private Capes() {}

    /** The game is about to draw what this player wears. */
    public static void worn(Object player) {
        Entity who = (Entity) player;
        speed = (float) Math.min(0.4, Math.hypot(who.x - who.prevX, who.z - who.prevZ));
    }

    /** Draws the cape instead of the game. It is 10 by 16 by 1 of the skin's pixels. */
    public static boolean draw() {
        float much = Plugins.get(wave, 0);
        if (much <= 0) {
            return false;
        }
        double time = System.nanoTime() / 1e9 * 5.5 % (Math.PI * 2);
        float[] out = new float[ROWS + 1];
        for (int row = 0; row <= ROWS; row++) {
            float down = row / (float) ROWS;
            // The top is sewn on. Below it, waves run down and get larger.
            out[row] = (float) Math.sin(time - down * 5) * down * (0.5f + speed * 4) * much;
        }
        GL11.glPushMatrix();
        GL11.glScalef(1 / 16f, 1 / 16f, 1 / 16f);
        GL11.glBegin(GL11.GL_QUADS);
        for (int row = 0; row < ROWS; row++) {
            float a = out[row];
            float b = out[row + 1];
            float long_ = (float) Math.sqrt(1 + (b - a) * (b - a));
            float up = (b - a) / long_;
            float flat = 1 / long_;
            // The outer side, the inner one and both edges.
            GL11.glNormal3f(0, up, -flat);
            at(5, row, a - 1, 11, 1 + row);
            at(-5, row, a - 1, 1, 1 + row);
            at(-5, row + 1, b - 1, 1, 2 + row);
            at(5, row + 1, b - 1, 11, 2 + row);
            GL11.glNormal3f(0, -up, flat);
            at(-5, row, a, 22, 1 + row);
            at(5, row, a, 12, 1 + row);
            at(5, row + 1, b, 12, 2 + row);
            at(-5, row + 1, b, 22, 2 + row);
            GL11.glNormal3f(1, 0, 0);
            at(5, row, a, 12, 1 + row);
            at(5, row, a - 1, 11, 1 + row);
            at(5, row + 1, b - 1, 11, 2 + row);
            at(5, row + 1, b, 12, 2 + row);
            GL11.glNormal3f(-1, 0, 0);
            at(-5, row, a - 1, 1, 1 + row);
            at(-5, row, a, 0, 1 + row);
            at(-5, row + 1, b, 0, 2 + row);
            at(-5, row + 1, b - 1, 1, 2 + row);
        }
        GL11.glNormal3f(0, -1, 0);
        at(5, 0, 0, 11, 0);
        at(-5, 0, 0, 1, 0);
        at(-5, 0, -1, 1, 1);
        at(5, 0, -1, 11, 1);
        float end = out[ROWS];
        GL11.glNormal3f(0, 1, 0);
        at(5, ROWS, end - 1, 21, 0);
        at(-5, ROWS, end - 1, 11, 0);
        at(-5, ROWS, end, 11, 1);
        at(5, ROWS, end, 21, 1);
        GL11.glEnd();
        GL11.glPopMatrix();
        return true;
    }

    private static void at(float x, float y, float z, float u, float v) {
        GL11.glTexCoord2f(u / 64, v / 32);
        GL11.glVertex3f(x, y, z);
    }
}
