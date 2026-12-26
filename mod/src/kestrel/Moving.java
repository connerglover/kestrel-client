package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import java.awt.image.BufferedImage;
import java.nio.IntBuffer;
import java.util.ArrayList;
import java.util.List;
import java.util.Properties;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.texture.Texture;
import net.minecraft.util.Identifier;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL12;

/**
 * Parts of pictures that move, for creatures, menus and skies. Resource packs
 * describe them in `anim` with the files that OptiFine reads.
 */
public final class Moving {
    private static final class Strip {
        Identifier to;
        int x;
        int y;
        int wide;
        int high;
        int[][] frames;
        /** Which frame comes when, and how many ticks it stays. */
        int[] order;
        int[] stays;
        boolean blend;
        int at;
        int since;
        /** The picture it was last put into. The game loads those again with new packs. */
        int into = -1;
    }

    private static List<Strip> strips;
    private static IntBuffer pixels = BufferUtils.createIntBuffer(4096);

    private Moving() {}

    static void forget() {
        strips = null;
    }

    /** The game moves its own pictures, 20 times a second. */
    public static void tick() {
        try {
            if (strips == null) {
                strips = read();
            }
            for (Strip each : strips) {
                step(each);
            }
        } catch (RuntimeException problem) {
            strips = new ArrayList<Strip>();
            Hooks.say("Pictures of resource packs stay still. " + problem);
        }
    }

    private static void step(Strip s) {
        boolean next = ++s.since >= s.stays[s.at];
        if (next) {
            s.since = 0;
            s.at = (s.at + 1) % s.order.length;
        }
        Texture to = MinecraftClient.getInstance().getTextureManager().getTexture(s.to);
        // Nothing has shown it yet.
        if (to == null || !next && !s.blend && s.into == to.getGlId()) {
            return;
        }
        s.into = to.getGlId();
        int[] now = s.frames[s.order[s.at]];
        if (pixels.capacity() < now.length) {
            pixels = BufferUtils.createIntBuffer(now.length);
        }
        pixels.clear();
        if (s.blend && s.since > 0) {
            int[] then = s.frames[s.order[(s.at + 1) % s.order.length]];
            int part = s.since * 256 / s.stays[s.at];
            for (int i = 0; i < now.length; i++) {
                pixels.put(mix(now[i], then[i], part));
            }
        } else {
            pixels.put(now);
        }
        pixels.flip();
        GlStateManager.bindTexture(s.into);
        // A part outside of the picture would be an error of OpenGL.
        if (s.x + s.wide <= GL11.glGetTexLevelParameteri(GL11.GL_TEXTURE_2D, 0, GL11.GL_TEXTURE_WIDTH)
                && s.y + s.high <= GL11.glGetTexLevelParameteri(GL11.GL_TEXTURE_2D, 0, GL11.GL_TEXTURE_HEIGHT)) {
            GL11.glPixelStorei(GL11.GL_UNPACK_ALIGNMENT, 4);
            GL11.glPixelStorei(GL11.GL_UNPACK_ROW_LENGTH, 0);
            GL11.glTexSubImage2D(GL11.GL_TEXTURE_2D, 0, s.x, s.y, s.wide, s.high, GL12.GL_BGRA,
                    GL12.GL_UNSIGNED_INT_8_8_8_8_REV, pixels);
        }
    }

    /** Between two colors, `part` of 256 on the way. */
    static int mix(int from, int to, int part) {
        int out = 0;
        for (int shift = 0; shift < 32; shift += 8) {
            int a = from >>> shift & 255;
            int b = to >>> shift & 255;
            out |= (a + ((b - a) * part >> 8)) << shift;
        }
        return out;
    }

    private static List<Strip> read() {
        List<Strip> all = new ArrayList<Strip>();
        for (String path : Packs.files("anim/", ".properties")) {
            try {
                all.add(strip(Packs.read(path), path));
            } catch (Exception problem) {
                Hooks.say("Left out " + path + ". " + problem);
            }
        }
        if (!all.isEmpty()) {
            Hooks.say("Moving pictures: " + all.size() + " from resource packs.");
        }
        return all;
    }

    private static Strip strip(Properties p, String path) throws Exception {
        Strip s = new Strip();
        String from = Packs.place(Packs.word(p, "from", ""), path, ".png");
        String to = Packs.place(Packs.word(p, "to", ""), path, ".png");
        if (from == null || to == null) {
            throw new IllegalArgumentException((from == null ? "from" : "to") + " names no picture");
        }
        s.to = new Identifier(to);
        s.x = Packs.number(p, "x", 0);
        s.y = Packs.number(p, "y", 0);
        s.wide = Packs.number(p, "w", 0);
        s.high = Packs.number(p, "h", 0);
        BufferedImage picture = Packs.image(from);
        if (s.x < 0 || s.y < 0 || s.wide < 1 || s.high < 1) {
            throw new IllegalArgumentException("It has no size");
        }
        if (picture.getWidth() != s.wide) {
            BufferedImage fits = new BufferedImage(s.wide,
                    Math.max(1, (int) ((long) picture.getHeight() * s.wide / picture.getWidth())), BufferedImage.TYPE_INT_ARGB);
            fits.createGraphics().drawImage(picture, 0, 0, s.wide, fits.getHeight(), null);
            picture = fits;
        }
        int count = picture.getHeight() / s.high;
        if (count < 1) {
            throw new IllegalArgumentException("Its picture is too small");
        }
        s.frames = new int[count][];
        for (int i = 0; i < count; i++) {
            s.frames[i] = picture.getRGB(0, i * s.high, s.wide, s.high, null, 0, s.wide);
        }
        int usual = Math.max(1, Packs.number(p, "duration", 1));
        List<int[]> order = new ArrayList<int[]>();
        for (int i = 0; p.containsKey("tile." + i); i++) {
            int tile = Packs.number(p, "tile." + i, 0);
            if (tile >= 0 && tile < count) {
                order.add(new int[] {tile, Math.max(1, Packs.number(p, "duration." + i, usual))});
            }
        }
        if (order.isEmpty()) {
            for (int i = 0; i < count; i++) {
                order.add(new int[] {i, Math.max(1, Packs.number(p, "duration." + i, usual))});
            }
        }
        s.order = new int[order.size()];
        s.stays = new int[order.size()];
        for (int i = 0; i < s.order.length; i++) {
            s.order[i] = order.get(i)[0];
            s.stays[i] = order.get(i)[1];
        }
        s.blend = Packs.word(p, "interpolate", "false").equalsIgnoreCase("true");
        return s;
    }
}
