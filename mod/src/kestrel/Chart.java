package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import net.minecraft.block.BlockState;
import net.minecraft.block.material.Material;
import net.minecraft.block.material.MaterialColor;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.texture.NativeImageBackedTexture;
import net.minecraft.entity.Entity;
import net.minecraft.util.math.BlockPos;
import net.minecraft.world.chunk.Chunk;
import org.lwjgl.opengl.GL11;

/**
 * The ground around the player from above, for the HUD. It only shows the highest
 * blocks of loaded land and the player's own places, and nobody else. Under a roof
 * such as the Nether's there is nothing to see.
 */
final class Chart {
    /** Both ways, in blocks. Each column has one pixel, and the picture starts over at its edges. */
    private static final int WIDE = 128;
    /** How many rows are looked at again for each picture on the screen. */
    private static final int ROWS = 4;
    private static final int EMPTY = 0xFF1B222C;
    private static NativeImageBackedTexture picture;
    private static int next;
    private static Object seen;

    private Chart() {}

    /** Look at a few rows again. All of them take 32 frames. */
    private static void look(MinecraftClient client, int x, int z) {
        if (picture == null) {
            picture = new NativeImageBackedTexture(WIDE, WIDE);
        }
        int[] pixels = picture.getPixels();
        // Another world must not start with the land of the last one.
        int rows = seen == client.world ? ROWS : WIDE;
        seen = client.world;
        for (int i = 0; i < rows; i++) {
            next = next + 1 & WIDE - 1;
            int row = z - WIDE / 2 + next;
            for (int k = 0; k < WIDE; k++) {
                int column = x - WIDE / 2 + k;
                pixels[(row & WIDE - 1) * WIDE + (column & WIDE - 1)] = color(client, column, row);
            }
        }
        picture.upload();
    }

    private static int color(MinecraftClient client, int x, int z) {
        Chunk chunk = client.world.getChunk(x >> 4, z >> 4);
        if (chunk.isEmpty()) {
            return EMPTY;
        }
        // The list of heights leaves out what lets all light through, such as carpets.
        int y = Math.min(255, chunk.getHighestBlockY(x & 15, z & 15) + 1);
        BlockState state = null;
        MaterialColor color = MaterialColor.AIR;
        for (; y >= 0 && color == MaterialColor.AIR; y--) {
            state = chunk.method_9154(new BlockPos(x, y, z));
            color = state.getBlock().getMaterialColor(state);
        }
        if (color == MaterialColor.AIR) {
            return EMPTY;
        }
        float light;
        if (state.getBlock().getMaterial() == Material.WATER) {
            int deep = 0;
            while (deep < 12 && y - deep > 0 && chunk.method_9154(new BlockPos(x, y - deep, z)).getBlock().getMaterial()
                    == Material.WATER) {
                deep++;
            }
            light = 1 - deep * 0.035f;
        } else {
            // Slopes toward the north are bright, as if the sun stood there.
            Chunk north = client.world.getChunk(x >> 4, z - 1 >> 4);
            int step = north.isEmpty() ? 0 : chunk.getHighestBlockY(x & 15, z & 15) - north.getHighestBlockY(x & 15, z - 1 & 15);
            light = 0.86f + Math.max(-0.22f, Math.min(0.14f, step * 0.07f));
        }
        int c = color.color;
        return 0xFF000000 | (int) ((c >> 16 & 255) * light) << 16 | (int) ((c >> 8 & 255) * light) << 8 | (int) ((c & 255) * light);
    }

    /** Draw it from 0, 0 with this size. `across` is how many blocks it shows, and `turns` puts what is ahead on top. */
    static void draw(MinecraftClient client, int across, boolean turns, float wide, float high) {
        Entity eye = client.getCameraEntity();
        if (client.world == null || eye == null || client.world.dimension.hasNoSkylight()) {
            return;
        }
        float part = Plugins.part;
        double x = eye.prevTickX + (eye.x - eye.prevTickX) * part;
        double z = eye.prevTickZ + (eye.z - eye.prevTickZ) * part;
        double yaw = Math.toRadians(eye.yaw + 180);
        look(client, (int) Math.floor(x), (int) Math.floor(z));
        double cos = turns ? Math.cos(yaw) : 1;
        double sin = turns ? Math.sin(yaw) : 0;
        GlStateManager.disableLighting();
        GlStateManager.disableDepthTest();
        GlStateManager.disableCull();
        GlStateManager.enableTexture();
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.bindTexture(picture.getGlId());
        GL11.glBegin(GL11.GL_QUADS);
        for (int i = 0; i < 4; i++) {
            int right = i == 1 || i == 2 ? 1 : 0;
            int down = i / 2;
            double a = (right - 0.5) * across;
            double b = (down - 0.5) * across * high / wide;
            GL11.glTexCoord2d((x + a * cos - b * sin) / WIDE, (z + a * sin + b * cos) / WIDE);
            GL11.glVertex2f(right * wide, down * high);
        }
        GL11.glEnd();
        GlStateManager.disableTexture();
        double unit = wide / across;
        for (double[] at : Extras.spots()) {
            double a = (at[0] - x) * cos + (at[2] - z) * sin;
            double b = (at[2] - z) * cos - (at[0] - x) * sin;
            double px = Math.max(3, Math.min(wide - 3, wide / 2 + a * unit));
            double py = Math.max(3, Math.min(high - 3, high / 2 + b * unit));
            dot(px, py, 4, 0xFF10151C);
            dot(px, py, 2.5, 0xFF000000 | Extras.markTint());
        }
        // The player, who looks up when the map turns.
        double way = turns ? 0 : yaw;
        arrow(wide / 2, high / 2, way, wide / 22, 0xFF10151C);
        arrow(wide / 2, high / 2, way, wide / 32, 0xFFFFFFFF);
        GlStateManager.enableTexture();
        // Where north is, on the edge.
        float size = Math.max(1, Math.round(wide / 64));
        double nx = -sin;
        double ny = -cos;
        double far = 1 / Math.max(Math.abs(nx) / (wide / 2 - 5 * size), Math.abs(ny) / (high / 2 - 5 * size));
        GlStateManager.pushMatrix();
        GlStateManager.translate(wide / 2 + nx * far, high / 2 + ny * far, 0);
        GlStateManager.scale(size, size, 1);
        client.textRenderer.draw("N", -2.5f, -3.5f, 0xFFFFFFFF, true);
        GlStateManager.popMatrix();
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.enableCull();
        GlStateManager.enableLighting();
    }

    private static void tint(int c) {
        GlStateManager.color((c >> 16 & 255) / 255f, (c >> 8 & 255) / 255f, (c & 255) / 255f, 1);
    }

    private static void dot(double x, double y, double half, int color) {
        tint(color);
        GL11.glBegin(GL11.GL_QUADS);
        GL11.glVertex2d(x - half, y - half);
        GL11.glVertex2d(x - half, y + half);
        GL11.glVertex2d(x + half, y + half);
        GL11.glVertex2d(x + half, y - half);
        GL11.glEnd();
    }

    private static void arrow(double x, double y, double way, double size, int color) {
        double[][] shape = {{0, -1.2}, {-0.9, 1}, {0, 0.5}, {0.9, 1}};
        tint(color);
        GL11.glBegin(GL11.GL_TRIANGLE_FAN);
        // Begin at the notch, so the fan covers the whole shape.
        for (int i : new int[] {2, 3, 0, 1}) {
            double a = shape[i][0] * size;
            double b = shape[i][1] * size;
            GL11.glVertex2d(x + a * Math.cos(way) - b * Math.sin(way), y + a * Math.sin(way) + b * Math.cos(way));
        }
        GL11.glEnd();
    }
}
