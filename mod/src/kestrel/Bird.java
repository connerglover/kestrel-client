package kestrel;

import java.util.Map;
import java.util.Random;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.entity.EntityRenderDispatcher;
import net.minecraft.client.render.entity.EntityRenderer;
import net.minecraft.client.render.entity.model.EntityModel;
import net.minecraft.client.render.model.ModelPart;
import net.minecraft.client.texture.NativeImageBackedTexture;
import net.minecraft.entity.Entity;
import net.minecraft.nbt.NbtCompound;
import net.minecraft.util.Identifier;
import net.minecraft.world.World;
import org.lwjgl.opengl.GL11;

/** The kestrel on the player's shoulder in the main menu. No world ever has one. */
final class Bird extends Entity {
    static final int PERCH = 0;
    /** In one spot, as kestrels do before they dive. */
    static final int HOVER = 1;
    /** In front of the camera, on the way to another place. */
    static final int LEAD = 2;
    static final int LAND = 3;

    /** The player wants the place without it. */
    static boolean hidden;

    int mode = PERCH;
    /** Seconds in this mode, and how long to sit still. */
    double since;
    double wait = 7;
    private double clock;
    /** From 0, wings spread, to 1. */
    private double fold = 1;
    private double lean = -0.5;
    /** Turned around itself, then to the side and down, in radians. */
    private double turn;
    private double roll;
    private double dip;
    private double lookX;
    private double lookY;

    Bird(World world) {
        super(world);
        setBounds(0.6f, 0.6f);
        noClip = true;
        ignoreCameraFrustum = true;
    }

    @Override
    public boolean shouldRender(double x, double y, double z) {
        return !hidden;
    }

    @Override
    protected void initDataTracker() {}

    @Override
    protected void readCustomDataFromNbt(NbtCompound from) {}

    @Override
    protected void writeCustomDataToNbt(NbtCompound to) {}

    void mode(int to) {
        mode = to;
        since = 0;
    }

    void put(double x, double y, double z) {
        updatePosition(x, y, z);
        prevX = prevTickX = x;
        prevY = prevTickY = y;
        prevZ = prevTickZ = z;
    }

    /** Move on by `dt` seconds toward a spot. `facing` is where somebody's shoulder points. */
    void step(double dt, double[] spot, double facing, double lookX, double lookY) {
        clock += dt;
        since += dt;
        this.lookX = lookX;
        this.lookY = lookY;
        boolean air = mode != PERCH || Pet.now != null;
        double near = air ? 1 - Math.exp(-dt * (mode == LEAD ? 30 : 5)) : 1;
        double[] by = {(spot[0] - x) * near, (spot[1] - y) * near, (spot[2] - z) * near};
        put(x + by[0], y + by[1], z + by[2]);
        fold += ((air ? 0 : 1) - fold) * Math.min(1, dt * 9);
        lean += ((mode == HOVER ? -0.55 : air ? 0.05 : -0.5) - lean) * Math.min(1, dt * 6);
        double flat = Math.sqrt(by[0] * by[0] + by[2] * by[2]);
        if (!air) {
            turn = facing + 0.5;
            roll = dip = 0;
        } else if (mode == LEAD && flat > 1e-4) {
            double off = Math.atan2(by[0], by[2]) - turn;
            off = Math.atan2(Math.sin(off), Math.cos(off));
            turn += off * Math.min(1, dt * 7);
            roll = -off * 0.8;
            dip = -Math.atan2(by[1], flat) * 0.7;
        } else {
            if (Pet.now != null && mode != LEAD) {
                double off = facing + 0.5 - turn;
                turn += Math.atan2(Math.sin(off), Math.cos(off)) * Math.min(1, dt * 3);
            }
            roll *= 0.9;
            dip *= 0.9;
        }
    }

    /** Draws it with boxes, as the game does with its own creatures. */
    static final class Look extends EntityRenderer<Bird> {
        /** Of the texture, which fills itself up row by row. */
        private static final int WIDE = 256;
        private static final int TALL = 128;
        /** One step of the boxes, which are half as fine as they are written here. */
        private static final float STEP = 1 / 52f;
        private static final int BACK = 0;
        private static final int BREAST = 1;
        private static final int SLATE = 2;
        private static final int DARK = 3;
        private static final int PALE = 4;
        private static final int YELLOW = 5;
        private static final int TAIL = 6;
        private static final int WING = 7;
        private static final int TIP = 8;
        /** Color, color of its spots, and how many out of 100 are spots. */
        private static final int[][] PAINT = {{0xb9643a, 0x3a2a26, 16}, {0xecd0a4, 0x6b4a36, 13}, {0x8792a5, 0x707b8f, 16},
            {0x2b2c33, 0x3a3b44, 16}, {0xf0e2c8, 0xe4d2b2, 16}, {0xf2be3f, 0xd9a22e, 16}, {0x8d98aa, 0x24252c, 0},
            {0xb9643a, 0x33272a, 22}, {0x33323a, 0x4a4650, 16}};

        private final EntityModel owner = new EntityModel() {};
        private final Random random = new Random(6);
        private final int[] pixels = new int[WIDE * TALL];
        private int nextX;
        private int nextY;
        private int row;
        private final ModelPart body = part(0, 0, 0);
        private final ModelPart head = part(0, 2.2, 3.4);
        private final ModelPart[] tail = new ModelPart[3];
        private final ModelPart[] wings = new ModelPart[2];
        private final ModelPart[] flaps = new ModelPart[2];
        private final ModelPart[] outer = new ModelPart[2];
        private final ModelPart[] feet = new ModelPart[2];
        private final Identifier texture;

        private Look(EntityRenderDispatcher all) {
            super(all);
            box(body, 4.4, 4.6, 7, 0, 0, 0, BACK);
            box(body, 4, 2.6, 6.6, 0, -1.3, 0.5, BREAST);
            body.add(head);
            box(head, 3.6, 3.4, 3.6, 0, 1.3, 0.4, SLATE);
            box(head, 3, 1.2, 3.2, 0, -0.2, 0.7, PALE);
            for (int s = -1; s < 2; s += 2) {
                box(head, 0.5, 1, 1, s * 1.7, 1.7, 1.1, DARK);
                box(head, 0.5, 1.5, 0.5, s * 1.6, 0.3, 1.5, DARK);
            }
            box(head, 1, 0.5, 0.5, 0, 1.3, 2.4, YELLOW);
            box(head, 1, 1, 1, 0, 0.8, 2.8, DARK);
            for (int i = 0; i < 3; i++) {
                tail[i] = part((i - 1) * 0.9, -0.3 - (i == 1 ? 0 : 0.05), -3.2);
                box(tail[i], 1.5, 0.5, 6.5, 0, 0, -3, TAIL);
                body.add(tail[i]);
            }
            for (int i = 0; i < 2; i++) {
                int s = i * 2 - 1;
                wings[i] = part(s * 2, 1.3, 1.6);
                body.add(wings[i]);
                flaps[i] = part(0, 0, 0);
                wings[i].add(flaps[i]);
                box(flaps[i], 6, 0.5, 5, s * 3, 0, -1.4, WING);
                outer[i] = part(s * 6, 0, 0);
                flaps[i].add(outer[i]);
                box(outer[i], 5.5, 0.5, 4, s * 2.6, 0, -1.6, WING);
                box(outer[i], 3.5, 0.5, 2.5, s * 6.4, 0, -2, TIP);
                feet[i] = part(0, 0, 0);
                box(feet[i], 0.5, 2, 0.5, s * 1.1, -3.4, 0.6, YELLOW);
                body.add(feet[i]);
            }
            NativeImageBackedTexture picture = new NativeImageBackedTexture(WIDE, TALL);
            System.arraycopy(pixels, 0, picture.getPixels(), 0, pixels.length);
            picture.upload();
            texture = MinecraftClient.getInstance().getTextureManager().registerDynamicTexture("kestrel_bird", picture);
        }

        private static boolean known;

        /** Let the game know how to draw one. */
        @SuppressWarnings("unchecked")
        static void add(MinecraftClient client) {
            if (!known) {
                EntityRenderDispatcher all = client.getEntityRenderManager();
                Map<Class<?>, EntityRenderer<?>> renderers =
                        (Map<Class<?>, EntityRenderer<?>>) (Map<?, ?>) Reach.<Map<?, ?>>get(all, EntityRenderDispatcher.class, "k");
                renderers.put(Bird.class, new Look(all));
                known = true;
            }
        }

        private ModelPart part(double x, double y, double z) {
            ModelPart made = new ModelPart(owner);
            made.setTextureSize(WIDE, TALL);
            made.setPivot((float) x * 2, (float) y * 2, (float) z * 2);
            return made;
        }

        /** A box around its middle, with its own part of the texture. */
        private void box(ModelPart to, double wide, double tall, double deep, double x, double y, double z, int paint) {
            int w = (int) Math.round(wide * 2);
            int h = (int) Math.round(tall * 2);
            int d = (int) Math.round(deep * 2);
            int across = 2 * (w + d);
            if (nextX + across > WIDE) {
                nextX = 0;
                nextY += row;
                row = 0;
            }
            for (int v = 0; v < d + h; v++) {
                for (int u = 0; u < across; u++) {
                    // Bars near the end of the tail, which starts at the top of its picture.
                    boolean bar = paint == TAIL && v < d && v >= 1 && v < 4;
                    pixels[nextX + u + (nextY + v) * WIDE] = color(PAINT[paint], bar, u / 2, v / 2);
                }
            }
            to.setTextureOffset(nextX, nextY);
            to.addCuboid((float) (x * 2 - w / 2.0), (float) (y * 2 - h / 2.0), (float) (z * 2 - d / 2.0), w, h, d);
            nextX += across;
            row = Math.max(row, d + h);
        }

        private int color(int[] paint, boolean bar, int u, int v) {
            random.setSeed(u * 7919L + v * 104729L + paint[0]);
            random.nextInt();
            int from = bar || random.nextInt(100) < paint[2] ? paint[1] : paint[0];
            double shade = 1 - random.nextDouble() * 0.13;
            int out = 255;
            for (int shift = 16; shift >= 0; shift -= 8) {
                out = out << 8 | (int) ((from >> shift & 255) * shade);
            }
            return out;
        }

        @Override
        protected Identifier getTexture(Bird bird) {
            return texture;
        }

        @Override
        public void render(Bird b, double x, double y, double z, float yaw, float part) {
            if (Pet.now != null) {
                GL11.glPushMatrix();
                GL11.glTranslated(x, y, z);
                GL11.glRotated(Math.toDegrees(b.turn), 0, 1, 0);
                GL11.glRotated(Math.toDegrees(b.dip), 1, 0, 0);
                GL11.glRotated(Math.toDegrees(b.roll), 0, 0, 1);
                GL11.glColor4f(1, 1, 1, 1);
                Pet.now.draw(Stage.calm() ? 0 : b.clock * 20);
                GL11.glPopMatrix();
                return;
            }
            double t = b.clock;
            boolean air = b.mode != PERCH;
            // Short glides between bursts, as kestrels fly.
            double burst = b.mode == LEAD ? Math.max(0, Math.min(1, (Math.sin(t * 2.7) + 0.5) / 0.6)) : 1;
            double flap = Math.sin(t * (b.mode == HOVER ? 26 : 19)) * (0.15 + 0.6 * burst);
            double open = 1 - b.fold;
            for (int i = 0; i < 2; i++) {
                int s = i * 2 - 1;
                wings[i].posY = (float) (s * 1.38 * b.fold);
                flaps[i].posZ = (float) (s * (open * (flap + 0.12) - b.fold * 0.35));
                outer[i].posY = (float) (s * 0.34 * b.fold);
                outer[i].posZ = (float) (s * open * (flap * 0.7 - 0.05));
                // A folded wing hides its end below the rest.
                outer[i].visible = b.fold < 0.6;
                feet[i].visible = !air;
            }
            for (int i = 0; i < 3; i++) {
                tail[i].posY = (float) ((i - 1) * -0.28 * open * (b.mode == HOVER ? 1.3 : 0.5));
            }
            body.posX = (float) b.lean;
            head.posX = (float) (-b.lean + (air ? 0 : b.lookY * 0.5));
            // Birds turn their heads in jumps.
            head.posY = (float) (air ? 0 : Math.round(b.lookX * 3) / 3.0 + Math.sin(Math.floor(t * 0.7) * 9) * 0.45);
            head.posZ = (float) (air ? 0 : Math.sin(Math.floor(t * 0.5) * 5) * 0.14);
            GL11.glPushMatrix();
            GL11.glTranslated(x, y, z);
            GL11.glRotated(Math.toDegrees(b.turn), 0, 1, 0);
            GL11.glRotated(Math.toDegrees(b.dip), 1, 0, 0);
            GL11.glRotated(Math.toDegrees(b.roll), 0, 0, 1);
            bindTexture(texture);
            GL11.glColor4f(1, 1, 1, 1);
            body.render(STEP);
            GL11.glPopMatrix();
        }
    }
}
