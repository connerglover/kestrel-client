package kestrel;

import net.minecraft.client.texture.TextureManager;
import net.minecraft.util.Identifier;
import org.lwjgl.opengl.GL11;

/**
 * TextRenderer draws each letter as a strip of its own. Here all letters of a line with the same picture are one drawing,
 * which the graphics driver gets through much faster, most of all when names and the HUD are used again.
 */
public final class Letters {
    private static boolean open;
    private static Object sheet;
    /** Corners of the letter so far. A strip has the last two the other way around. */
    private static int corner;
    private static final float[] LAST = new float[5];
    private static float u;
    private static float v;

    private Letters() {}

    /** TextureManager.bindTexture, which can't be in the middle of a drawing. */
    public static void bind(Object textures, Object which) {
        if (!open || which != sheet) {
            end();
            sheet = which;
            ((TextureManager) textures).bindTexture((Identifier) which);
        }
    }

    public static void begin(int strip) {
        if (!open) {
            open = true;
            GL11.glBegin(GL11.GL_QUADS);
        }
        corner = 0;
    }

    public static void on(float u, float v) {
        Letters.u = u;
        Letters.v = v;
    }

    public static void at(float x, float y, float z) {
        if (corner++ == 2) {
            LAST[0] = u;
            LAST[1] = v;
            LAST[2] = x;
            LAST[3] = y;
            LAST[4] = z;
            return;
        }
        GL11.glTexCoord2f(u, v);
        GL11.glVertex3f(x, y, z);
        if (corner == 4) {
            GL11.glTexCoord2f(LAST[0], LAST[1]);
            GL11.glVertex3f(LAST[2], LAST[3], LAST[4]);
        }
    }

    /** The end of a line, or something else is drawn next. */
    public static void end() {
        if (open) {
            open = false;
            GL11.glEnd();
        }
    }
}
