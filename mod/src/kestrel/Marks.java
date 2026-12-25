package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import java.util.Locale;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.WorldRenderer;
import net.minecraft.client.render.entity.EntityRenderDispatcher;
import net.minecraft.client.render.entity.EntityRenderer;
import net.minecraft.client.render.model.BakedModel;
import net.minecraft.client.render.model.json.ModelTransformation;
import net.minecraft.client.sound.PositionedSoundInstance;
import net.minecraft.entity.Entity;
import net.minecraft.entity.ItemEntity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.TntEntity;
import net.minecraft.item.ItemStack;
import net.minecraft.util.Identifier;
import net.minecraft.util.math.Box;
import net.minecraft.util.math.Direction;
import org.lwjgl.opengl.GL11;

/** What plugins change about things in the world: dropped items, TNT, the shine of enchantments, and lines. */
public final class Marks {
    static int dropStyle, dropSize, fuse, shine, fill, fillFace, chunks, kill;

    private Marks() {}

    // Dropped items

    /**
     * Places a dropped item, like the game's own method, and answers how many copies to draw.
     * Below 0 the game does it.
     */
    public static int drop(Object who, double x, double y, double z, float part, Object shape) {
        int style = Math.round(Plugins.get(dropStyle, 0));
        float size = Plugins.get(dropSize, 1);
        if (style == 0 && size == 1) {
            return -1;
        }
        ItemEntity item = (ItemEntity) who;
        ItemStack stack = item.getItemStack();
        if (stack.getItem() == null) {
            return 0;
        }
        BakedModel model = (BakedModel) shape;
        boolean solid = model.hasDepth();
        float own = model.getTransformation().getTransformation(ModelTransformation.Mode.GROUND).scale.y;
        float age = item.getAge() + part;
        if (style == 1) {
            boolean rests = item.onGround;
            GlStateManager.translate((float) x, (float) y + (solid ? 0.125f : rests ? 0.02f : 0.15f) * own * size, (float) z);
            GlStateManager.rotate(item.hoverHeight * 57.29578f, 0, 1, 0);
            if (!rests) {
                GlStateManager.rotate(age * 18, 1, 0, 0);
            } else if (!solid) {
                GlStateManager.rotate(-90, 1, 0, 0);
            }
        } else {
            float hover = net.minecraft.util.math.MathHelper.sin(age / 10 + item.hoverHeight) * 0.1f + 0.1f;
            GlStateManager.translate((float) x, (float) y + hover + 0.25f * own * size, (float) z);
            if (style == 2 && !solid) {
                EntityRenderDispatcher eye = MinecraftClient.getInstance().getEntityRenderManager();
                GlStateManager.rotate(180 - eye.yaw, 0, 1, 0);
                GlStateManager.rotate(-eye.pitch, 1, 0, 0);
            } else {
                GlStateManager.rotate((age / 20 + item.hoverHeight) * 57.29578f, 0, 1, 0);
            }
        }
        GlStateManager.scale(size, size, size);
        GlStateManager.color(1, 1, 1, 1);
        int many = stack.count;
        return many > 48 ? 5 : many > 32 ? 4 : many > 16 ? 3 : many > 1 ? 2 : 1;
    }

    // TNT

    private static final Class<?>[] LABEL = {Entity.class, String.class, double.class, double.class, double.class, int.class};

    /** The seconds until it explodes, above it like a name. */
    public static void fuse(Object renderer, Object who, double x, double y, double z) {
        if (!Plugins.on(fuse)) {
            return;
        }
        TntEntity tnt = (TntEntity) who;
        float left = Math.max(0, tnt.fuseTimer) / 20f;
        String text = (left > 2 ? "\u00a7a" : left > 1 ? "\u00a7e" : "\u00a7c") + String.format(Locale.ENGLISH, "%.1f", left);
        Reach.call(renderer, EntityRenderer.class, "a", LABEL, tnt, text, x, y, z, 64);
    }

    // Shine

    /** The color of enchanted items as the game writes it, with full strength in front. */
    public static int shine(int usual) {
        float wanted = Plugins.get(shine, -1);
        return wanted < 0 ? usual : 0xFF000000 | (int) wanted;
    }

    /** The same on armor. The game first sets a gray that isn't about the shine. */
    public static void armor(float r, float g, float b, float a) {
        float wanted = Plugins.get(shine, -1);
        if (wanted < 0 || r == g) {
            GlStateManager.color(r, g, b, a);
            return;
        }
        int c = (int) wanted;
        GlStateManager.color((c >> 16 & 255) / 255f * 0.76f, (c >> 8 & 255) / 255f * 0.76f, (c & 255) / 255f * 0.76f, a);
    }

    // The block below the crosshair

    /** The game is about to draw the lines around it. */
    public static void box(Object around) {
        Box b = (Box) around;
        float strength = Plugins.get(fill, 0);
        if (strength > 0) {
            Direction side = Plugins.on(fillFace) ? MinecraftClient.getInstance().result.direction : null;
            Plugins.tint(strength);
            GlStateManager.disableCull();
            GL11.glBegin(GL11.GL_QUADS);
            for (Direction each : Direction.values()) {
                if (side == null || side == each) {
                    face(b, each);
                }
            }
            GL11.glEnd();
            GlStateManager.enableCull();
            Plugins.outline(0, 0, 0, 0.4f);
        }
        WorldRenderer.drawBox(b);
    }

    private static void face(Box b, Direction side) {
        int along = side.getAxis().ordinal();
        double[] low = {b.minX, b.minY, b.minZ};
        double[] high = {b.maxX, b.maxY, b.maxZ};
        // Down, up, north, south, west and east, so every second one points ahead.
        double at = side.ordinal() % 2 == 1 ? high[along] : low[along];
        int u = (along + 1) % 3;
        int v = (along + 2) % 3;
        for (int i = 0; i < 4; i++) {
            double[] p = new double[3];
            p[along] = at;
            p[u] = i == 1 || i == 2 ? high[u] : low[u];
            p[v] = i > 1 ? high[v] : low[v];
            GL11.glVertex3d(p[0], p[1], p[2]);
        }
    }

    // Borders of chunks

    /** Lines around the chunk that the player is in, and the corners of those beside it. */
    static void lines(float part) {
        MinecraftClient client = MinecraftClient.getInstance();
        Entity eye = client.getCameraEntity();
        if (!Plugins.on(chunks) || eye == null) {
            return;
        }
        double x = (Math.floor(eye.x / 16)) * 16 - (eye.prevTickX + (eye.x - eye.prevTickX) * part);
        double y = -(eye.prevTickY + (eye.y - eye.prevTickY) * part);
        double z = (Math.floor(eye.z / 16)) * 16 - (eye.prevTickZ + (eye.z - eye.prevTickZ) * part);
        GlStateManager.disableTexture();
        GlStateManager.disableLighting();
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        GL11.glLineWidth(1);
        GL11.glBegin(GL11.GL_LINES);
        GlStateManager.color(1, 1, 1, 1);
        for (int i = -16; i <= 32; i += 16) {
            for (int j = -16; j <= 32; j += 16) {
                GL11.glColor4f(1, 0.3f, 0.3f, 0.6f);
                line(x + i, y, z + j, x + i, y + 256, z + j);
            }
        }
        for (int i = 2; i < 16; i += 2) {
            GL11.glColor4f(1, 0.9f, 0.3f, 0.5f);
            for (int far = 0; far <= 16; far += 16) {
                line(x + i, y, z + far, x + i, y + 256, z + far);
                line(x + far, y, z + i, x + far, y + 256, z + i);
            }
        }
        for (int up = 0; up <= 256; up += 4) {
            // The height of a section stands out.
            if (up % 16 == 0) {
                GL11.glColor4f(0.35f, 0.6f, 1, 0.9f);
            } else {
                GL11.glColor4f(1, 0.9f, 0.3f, 0.35f);
            }
            for (int far = 0; far <= 16; far += 16) {
                line(x, y + up, z + far, x + 16, y + up, z + far);
                line(x + far, y + up, z, x + far, y + up, z + 16);
            }
        }
        GL11.glEnd();
        GL11.glColor4f(1, 1, 1, 1);
        GlStateManager.disableBlend();
        GlStateManager.enableTexture();
    }

    private static void line(double x, double y, double z, double toX, double toY, double toZ) {
        GL11.glVertex3d(x, y, z);
        GL11.glVertex3d(toX, toY, toZ);
    }

    // The end of a fight

    private static final String[] SOUNDS = {"random.orb", "random.levelup", "note.pling", "random.anvil_land", "random.pop",
        "fireworks.blast", "ambient.weather.thunder"};
    private static LivingEntity dead;

    /** The player hit this a moment ago. */
    static void struck(LivingEntity what) {
        int which = Math.round(Plugins.get(kill, -1));
        if (which >= 0 && which < SOUNDS.length && what != dead && (what.getHealth() <= 0 || what.removed && what.deathTime > 0)) {
            dead = what;
            MinecraftClient.getInstance().getSoundManager()
                    .play(PositionedSoundInstance.master(new Identifier(SOUNDS[which]), 1));
        }
    }
}
