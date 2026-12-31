package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.Map;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.AbstractClientPlayerEntity;
import net.minecraft.client.render.ModelBox;
import net.minecraft.client.render.entity.model.PlayerEntityModel;
import net.minecraft.client.render.model.ModelPart;
import net.minecraft.client.texture.PlayerSkinTexture;
import net.minecraft.client.texture.Texture;
import net.minecraft.entity.Entity;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;

/**
 * The outer layer of a player's skin with real depth. Minecraft wraps it around the
 * body as one thin shell. Here every pixel that shows is a small block of its own.
 */
public final class Layers {
    /** Whether the look wants them. */
    static boolean on;
    /** Farther away the shell looks the same. In blocks. */
    private static final double FAR = 24;
    /** Skins to keep ready. */
    private static final int MOST = 96;
    /** Where the layer of each part begins on the skin: hat, jacket, sleeves, trouser legs. */
    private static final int[][] AT = {{32, 0}, {16, 32}, {40, 32}, {48, 48}, {0, 32}, {0, 48}};
    /** How far the hat stands out, and the rest. Armor is wider, so it still covers them. */
    private static final float HAT = 0.8f;
    private static final float CLOTH = 0.45f;

    private static final class Made {
        Texture texture;
        int name;
        Object picture;
        int lists;
        /** The same for `Crowd`. */
        final long[][] shapes = new long[AT.length][];
    }

    private static final Map<Object, Made> ALL = new LinkedHashMap<Object, Made>(16, 0.75f, true);
    private static final ModelPart[] PARTS = new ModelPart[AT.length];
    private static Made now;
    /** Of the layer that is being made. */
    private static float[] corners = new float[1 << 14];
    private static int used;

    private Layers() {}

    /** The game is about to draw a player, or only an arm of the own one. */
    public static void begin(Object model, Object who) {
        now = null;
        if (!on) {
            return;
        }
        MinecraftClient client = MinecraftClient.getInstance();
        Entity eye = client.getCameraEntity();
        if (who == null) {
            who = client.player;
        } else if (eye != null && eye != who && eye.squaredDistanceTo((Entity) who) > FAR * FAR) {
            return;
        }
        if (!(who instanceof AbstractClientPlayerEntity)) {
            return;
        }
        try {
            now = skin(client, (PlayerEntityModel) model, ((AbstractClientPlayerEntity) who).getCapeId());
        } catch (Throwable problem) {
            on = false;
            Hooks.say("Skins stay flat. " + problem);
        }
    }

    public static void end() {
        now = null;
    }

    /** The game draws one part of any model. */
    public static void part(int list, Object part) {
        if (Still.takes(part)) {
            return;
        }
        int own = Shapes.covers(list) ? -1 : find(part);
        GlStateManager.callList(own < 0 ? list : now.lists + own);
    }

    /** What `Crowd` draws for this part, or null if it isn't one with real depth. */
    static long[] shape(Object part) {
        int own = find(part);
        return own < 0 ? null : now.shapes[own];
    }

    private static int find(Object part) {
        for (int i = 0; now != null && i < PARTS.length; i++) {
            if (PARTS[i] == part) {
                return i;
            }
        }
        return -1;
    }

    /** Resource packs changed, so every picture may be another one. */
    static void forget() {
        for (Made one : ALL.values()) {
            GL11.glDeleteLists(one.lists, AT.length);
        }
        ALL.clear();
        Crowd.forget();
    }

    private static Made skin(MinecraftClient client, PlayerEntityModel model, Object id) {
        Texture texture = client.getTextureManager().getTexture((net.minecraft.util.Identifier) id);
        if (texture == null) {
            return null;
        }
        PARTS[0] = model.hat;
        PARTS[1] = model.jacket;
        PARTS[2] = model.rightSleeve;
        PARTS[3] = model.leftSleeve;
        PARTS[4] = model.rightPants;
        PARTS[5] = model.leftPants;
        // A skin that is still being downloaded shows another one until then.
        int name = texture.getGlId();
        Object picture = texture instanceof PlayerSkinTexture
                ? Reach.get(texture, PlayerSkinTexture.class, "l") : null;
        float arm = box(model.leftSleeve).maxX - box(model.leftSleeve).minX;
        Object key = id + " " + arm;
        Made made = ALL.get(key);
        if (made != null && made.texture == texture && made.name == name && made.picture == picture) {
            return made;
        }
        if (made == null) {
            if (ALL.size() >= MOST) {
                Iterator<Made> oldest = ALL.values().iterator();
                GL11.glDeleteLists(oldest.next().lists, AT.length);
                oldest.remove();
            }
            made = new Made();
            made.lists = GL11.glGenLists(AT.length);
            ALL.put(key, made);
        }
        made.texture = texture;
        made.name = name;
        made.picture = picture;
        GlStateManager.bindTexture(name);
        int wide = GL11.glGetTexLevelParameteri(GL11.GL_TEXTURE_2D, 0, GL11.GL_TEXTURE_WIDTH);
        int high = GL11.glGetTexLevelParameteri(GL11.GL_TEXTURE_2D, 0, GL11.GL_TEXTURE_HEIGHT);
        ByteBuffer pixels = BufferUtils.createByteBuffer(Math.max(1, wide * high * 4));
        GL11.glGetTexImage(GL11.GL_TEXTURE_2D, 0, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, pixels);
        boolean[] shows = new boolean[64 * 64];
        for (int i = 0; i < shows.length && wide > 0 && high > 0; i++) {
            int x = (i % 64 * 2 + 1) * wide / 128;
            int y = (i / 64 * 2 + 1) * high / 128;
            // The game leaves out what is fainter than a tenth.
            shows[i] = (pixels.get((x + y * wide) * 4 + 3) & 255) > 25;
        }
        for (int i = 0; i < AT.length; i++) {
            used = 0;
            solid(box(PARTS[i]), AT[i][0], AT[i][1], i == 0 ? HAT : CLOTH, shows);
            made.shapes[i] = Crowd.keep(Arrays.copyOf(corners, used));
            Between.list(made.lists + i, GL11.GL_COMPILE);
            GL11.glBegin(GL11.GL_QUADS);
            for (int n = 0; n < used; n += Crowd.CORNER) {
                GL11.glTexCoord2f(corners[n], corners[n + 1]);
                GL11.glNormal3f(corners[n + 2], corners[n + 3], corners[n + 4]);
                GL11.glVertex3f(corners[n + 5], corners[n + 6], corners[n + 7]);
            }
            GL11.glEnd();
            GL11.glEndList();
        }
        return made;
    }

    private static ModelBox box(ModelPart part) {
        return part.cuboids.get(0);
    }

    /** Go around the six sides of a box the way its skin is laid out, see `ModelBox`. */
    private static void solid(ModelBox b, int u, int v, float out, boolean[] shows) {
        int w = Math.round(b.maxX - b.minX);
        int h = Math.round(b.maxY - b.minY);
        int d = Math.round(b.maxZ - b.minZ);
        float[] low = {b.minX, b.minY, b.minZ};
        float[] high = {b.maxX, b.maxY, b.maxZ};
        // For each side: where it is on the skin and its size there, then the corner where
        // that begins and the corners to the right and below. 1 is the high end of an axis.
        side(low, high, out, shows, u, v + d, d, h, new int[] {0, 0, 1}, new int[] {0, 0, 0}, new int[] {0, 1, 1}, 0);
        side(low, high, out, shows, u + d, v + d, w, h, new int[] {0, 0, 0}, new int[] {1, 0, 0}, new int[] {0, 1, 0}, 2);
        side(low, high, out, shows, u + d + w, v + d, d, h, new int[] {1, 0, 0}, new int[] {1, 0, 1}, new int[] {1, 1, 0}, 0);
        side(low, high, out, shows, u + d + w + d, v + d, w, h, new int[] {1, 0, 1}, new int[] {0, 0, 1}, new int[] {1, 1, 1}, 2);
        side(low, high, out, shows, u + d, v, w, d, new int[] {0, 0, 1}, new int[] {1, 0, 1}, new int[] {0, 0, 0}, 1);
        side(low, high, out, shows, u + d + w, v, w, d, new int[] {0, 1, 1}, new int[] {1, 1, 1}, new int[] {0, 1, 0}, 1);
    }

    private static void side(float[] low, float[] high, float out, boolean[] shows, int u, int v, int wide, int tall,
            int[] first, int[] right, int[] below, int axis) {
        float[][] grid = new float[(wide + 1) * (tall + 1) * 2][];
        for (int i = 0; i < grid.length / 2; i++) {
            float s = i % (wide + 1) / (float) wide;
            float t = i / (wide + 1) / (float) tall;
            float[] inside = new float[3];
            float[] outside = new float[3];
            for (int a = 0; a < 3; a++) {
                float at = first[a] + (right[a] - first[a]) * s + (below[a] - first[a]) * t;
                inside[a] = low[a] + (high[a] - low[a]) * at;
                outside[a] = low[a] - out + (high[a] - low[a] + 2 * out) * at;
            }
            grid[i * 2] = inside;
            grid[i * 2 + 1] = outside;
        }
        float[] away = new float[3];
        away[axis] = first[axis] == 1 ? 1 : -1;
        for (int y = 0; y < tall; y++) {
            for (int x = 0; x < wide; x++) {
                if (!shows[u + x + (v + y) * 64]) {
                    continue;
                }
                int a = (x + y * (wide + 1)) * 2;
                int b = a + 2;
                int c = a + (wide + 1) * 2;
                int e = c + 2;
                float left = (u + x) / 64f;
                float top = (v + y) / 64f;
                quad(grid[a + 1], grid[c + 1], grid[e + 1], grid[b + 1], away, left, top, 1 / 64f);
                // The rim, where no neighbor hides it.
                if (x == 0 || !shows[u + x - 1 + (v + y) * 64]) {
                    rim(grid, a, c, b, left, top);
                }
                if (x == wide - 1 || !shows[u + x + 1 + (v + y) * 64]) {
                    rim(grid, b, e, a, left, top);
                }
                if (y == 0 || !shows[u + x + (v + y - 1) * 64]) {
                    rim(grid, a, b, c, left, top);
                }
                if (y == tall - 1 || !shows[u + x + (v + y + 1) * 64]) {
                    rim(grid, c, e, a, left, top);
                }
            }
        }
    }

    /** From the outer edge between two corners down to the body, facing away from a third. */
    private static void rim(float[][] grid, int from, int to, int inner, float u, float v) {
        float[] away = new float[3];
        for (int i = 0; i < 3; i++) {
            away[i] = grid[from][i] - grid[inner][i];
        }
        // Only the middle of the pixel, so that no neighbor's color runs in.
        quad(grid[from + 1], grid[from], grid[to], grid[to + 1], away, u + 0.25f / 64, v + 0.25f / 64, 0.5f / 64);
    }

    private static void quad(float[] a, float[] b, float[] c, float[] d, float[] away, float u, float v, float size) {
        float[] p = {b[0] - a[0], b[1] - a[1], b[2] - a[2]};
        float[] q = {c[0] - a[0], c[1] - a[1], c[2] - a[2]};
        float x = p[1] * q[2] - p[2] * q[1];
        float y = p[2] * q[0] - p[0] * q[2];
        float z = p[0] * q[1] - p[1] * q[0];
        boolean turned = x * away[0] + y * away[1] + z * away[2] < 0;
        float long_ = (float) Math.sqrt(x * x + y * y + z * z) * (turned ? -1 : 1);
        if (long_ == 0) {
            return;
        }
        float[] normal = {x / long_, y / long_, z / long_};
        corner(a, u, v, normal);
        corner(turned ? d : b, turned ? u + size : u, turned ? v : v + size, normal);
        corner(c, u + size, v + size, normal);
        corner(turned ? b : d, turned ? u : u + size, turned ? v + size : v, normal);
    }

    private static void corner(float[] at, float u, float v, float[] normal) {
        if (used + Crowd.CORNER > corners.length) {
            corners = Arrays.copyOf(corners, corners.length * 2);
        }
        corners[used++] = u;
        corners[used++] = v;
        for (int i = 0; i < 3; i++) {
            corners[used++] = normal[i];
        }
        for (int i = 0; i < 3; i++) {
            corners[used++] = at[i] / 16;
        }
    }
}
