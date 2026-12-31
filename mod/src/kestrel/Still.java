package kestrel;

import com.mojang.blaze3d.platform.GLX;
import com.mojang.blaze3d.platform.GlStateManager;
import java.nio.FloatBuffer;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.block.entity.BlockEntity;
import net.minecraft.block.entity.ChestBlockEntity;
import net.minecraft.block.entity.EnderChestBlockEntity;
import net.minecraft.block.entity.SignBlockEntity;
import net.minecraft.block.entity.SkullBlockEntity;
import net.minecraft.client.render.ModelBox;
import net.minecraft.client.render.block.entity.BlockEntityRenderDispatcher;
import net.minecraft.client.render.model.ModelPart;
import net.minecraft.client.util.TexturedQuad;
import net.minecraft.client.util.math.TexturePosition;
import net.minecraft.text.Text;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Vec3d;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;

/**
 * Chests, signs and heads that don't move. The game draws each of them anew in
 * every frame. Here the graphics driver records those of a section of the world
 * once and repeats them until one of them changes. Banners wave, so they aren't
 * part of this.
 */
public final class Still {
    /** Frames that a section has to stay the same before it's recorded. Also loads its textures and shapes before. */
    private static final int CALM = 10;
    /** The skins of heads arrive late, so their sections are recorded again after this long, in nanoseconds. */
    private static final long SKINS = 2000000000L;
    /** Frames after which a section that isn't in view is dropped. */
    private static final int GONE = 600;

    private static final Map<BlockPos, Section> SECTIONS = new HashMap<BlockPos, Section>();
    private static Object world;
    private static int frame;
    /** False while the sun's view is drawn, which has its own rules. */
    static boolean on = true;
    /** Whether a pack makes one of them glow. That is laid over with what OpenGL has at the time, which can't be recorded. */
    static boolean glows;

    private Still() {}

    private static final class Section {
        List<BlockEntity> before = new ArrayList<BlockEntity>();
        List<BlockEntity> now = new ArrayList<BlockEntity>();
        long sum;
        long sumBefore;
        int calm;
        int seen;
        int list;
        /** The same for `Crowd`, or null if something is written on a sign here. */
        List<Piece> pieces;
        boolean heads;
        long made;
    }

    /** What has the same picture and light. */
    private static final class Piece {
        int picture;
        int light;
        float[] corners;
        long[] shape;
        int age = -1;
    }

    /** Whether this one is kept for later in the frame, instead of being drawn by the game right now. */
    static boolean holds(Object what, int breaking) {
        BlockEntityRenderDispatcher by = BlockEntityRenderDispatcher.INSTANCE;
        if (!on || breaking >= 0 || !World.flat && !World.wanted || !(what instanceof BlockEntity)
                || glows || Shapes.any()) {
            return false;
        }
        BlockEntity each = (BlockEntity) what;
        if (each.getEntityWorld() == null || each.getEntityWorld() != by.world
                || each.getSquaredDistance(by.cameraX, by.cameraY, by.cameraZ) >= each.getSquaredRenderDistance()) {
            return false;
        }
        long looks = looks(each);
        if (looks == 0) {
            return false;
        }
        if (world != by.world) {
            forget();
            world = by.world;
        }
        BlockPos at = each.getPos();
        BlockPos key = new BlockPos(at.getX() >> 4, at.getY() >> 4, at.getZ() >> 4);
        Section section = SECTIONS.get(key);
        if (section == null) {
            SECTIONS.put(key, section = new Section());
        }
        section.now.add(each);
        section.sum = section.sum * 31 + looks;
        section.sum = section.sum * 31 + by.world.getLight(at, 0);
        section.heads |= each instanceof SkullBlockEntity && ((SkullBlockEntity) each).getSkullType() == 3;
        section.seen = frame;
        return true;
    }

    /** A number that changes when it looks different, or 0 when it moves or is something else. */
    private static long looks(BlockEntity each) {
        if (each instanceof ChestBlockEntity) {
            ChestBlockEntity chest = (ChestBlockEntity) each;
            chest.checkNeighborChests();
            if (moves(chest) || moves(chest.neighborChestNorth) || moves(chest.neighborChestWest)) {
                return 0;
            }
            int sides = (chest.neighborChestNorth == null ? 0 : 1) + (chest.neighborChestEast == null ? 0 : 2)
                    + (chest.neighborChestSouth == null ? 0 : 4) + (chest.neighborChestWest == null ? 0 : 8);
            // Without a direction, the game first has to find one.
            return chest.getDataValue() == 0 ? 0 : 1 + chest.getDataValue() + sides * 16 + chest.getChestType() * 256;
        }
        if (each instanceof EnderChestBlockEntity) {
            EnderChestBlockEntity chest = (EnderChestBlockEntity) each;
            return chest.animationProgress != 0 || chest.lastAnimationProgress != 0 ? 0 : 1 + chest.getDataValue();
        }
        if (each instanceof SignBlockEntity) {
            SignBlockEntity sign = (SignBlockEntity) each;
            if (sign.lineBeingEdited >= 0) {
                return 0;
            }
            long all = System.identityHashCode(sign.getBlock());
            for (Object line : sign.text) {
                all = all * 31 + System.identityHashCode(line);
            }
            return (all * 31 + sign.getDataValue()) * 2 + 1;
        }
        if (each instanceof SkullBlockEntity) {
            SkullBlockEntity skull = (SkullBlockEntity) each;
            return ((System.identityHashCode(skull.getOwner()) * 31L + skull.getSkullType()) * 31 + skull.getRotation() * 16
                    + skull.getDataValue()) * 2 + 1;
        }
        return 0;
    }

    private static boolean moves(ChestBlockEntity chest) {
        return chest != null && (chest.animationAngle != 0 || chest.animationAnglePrev != 0);
    }

    /** The game went through all of them. */
    public static void draws() {
        repeat();
        Crowd.end();
    }

    private static void repeat() {
        if (SECTIONS.isEmpty() || !on) {
            return;
        }
        BlockEntityRenderDispatcher by = BlockEntityRenderDispatcher.INSTANCE;
        long time = System.nanoTime();
        boolean recorded = false;
        for (Iterator<Map.Entry<BlockPos, Section>> all = SECTIONS.entrySet().iterator(); all.hasNext();) {
            Map.Entry<BlockPos, Section> entry = all.next();
            Section each = entry.getValue();
            if (each.seen != frame) {
                if (frame - each.seen > GONE) {
                    drop(each);
                    all.remove();
                }
                continue;
            }
            boolean same = each.sum == each.sumBefore && each.now.equals(each.before);
            each.calm = same ? each.calm + 1 : 0;
            if (!same || each.heads && time - each.made > SKINS && !recorded) {
                drop(each);
            }
            // One in a frame, since recording takes longer than drawing.
            if (each.calm >= CALM && each.list == 0 && !recorded) {
                recorded = true;
                each.made = time;
                record(by, entry.getKey(), each);
            }
            if (each.list == 0) {
                for (BlockEntity one : each.now) {
                    if (!Sight.walled(one)) {
                        light(by, one);
                        BlockPos at = one.getPos();
                        by.renderEntity(one, at.getX() - BlockEntityRenderDispatcher.CAMERA_X,
                                at.getY() - BlockEntityRenderDispatcher.CAMERA_Y,
                                at.getZ() - BlockEntityRenderDispatcher.CAMERA_Z, Plugins.part, -1);
                    }
                }
            } else if (each.pieces != null && Crowd.open()) {
                BlockPos key = entry.getKey();
                for (Piece piece : each.pieces) {
                    if (piece.age != Crowd.age) {
                        piece.shape = Crowd.keep(piece.corners);
                        piece.age = Crowd.age;
                    }
                    Crowd.still(piece.picture, piece.light, piece.shape, key.getX() * 16 - BlockEntityRenderDispatcher.CAMERA_X,
                            key.getY() * 16 - BlockEntityRenderDispatcher.CAMERA_Y,
                            key.getZ() * 16 - BlockEntityRenderDispatcher.CAMERA_Z);
                }
            } else {
                BlockPos key = entry.getKey();
                ready();
                GL11.glPushMatrix();
                GL11.glTranslated(key.getX() * 16 - BlockEntityRenderDispatcher.CAMERA_X,
                        key.getY() * 16 - BlockEntityRenderDispatcher.CAMERA_Y,
                        key.getZ() * 16 - BlockEntityRenderDispatcher.CAMERA_Z);
                GL11.glCallList(each.list);
                GL11.glPopMatrix();
                settle();
            }
            List<BlockEntity> before = each.before;
            each.before = each.now;
            each.now = before;
            each.now.clear();
            each.sumBefore = each.sum;
            each.sum = 0;
            each.heads = false;
        }
        frame++;
    }

    /** One frame's worth of a section: all of its shapes as one for each picture, and then what's written on signs. */
    private static void record(BlockEntityRenderDispatcher by, BlockPos key, Section each) {
        SHAPES.clear();
        ready();
        GL11.glPushMatrix();
        GL11.glLoadIdentity();
        try {
            for (BlockEntity one : each.now) {
                shining = by.world.getLight(one.getPos(), 0);
                through = one instanceof SkullBlockEntity;
                what = BAKE;
                draw(by, key, one);
            }
        } finally {
            what = 0;
            GL11.glPopMatrix();
        }
        each.pieces = pieces(each);
        int list = GL11.glGenLists(1);
        if (list == 0) {
            return;
        }
        ready();
        Between.list(list, GL11.GL_COMPILE);
        try {
            for (Map.Entry<Long, List<float[]>> shape : SHAPES.entrySet()) {
                boolean inside = (shape.getKey() & 1) != 0;
                if (inside) {
                    GL11.glDisable(GL11.GL_CULL_FACE);
                }
                GL11.glBindTexture(GL11.GL_TEXTURE_2D, (int) (shape.getKey() >> 1));
                GL11.glBegin(GL11.GL_QUADS);
                for (float[] c : shape.getValue()) {
                    GLX.gl13MultiTexCoord2f(GLX.lightmapTextureUnit, c[8], c[9]);
                    GL11.glNormal3f(c[5], c[6], c[7]);
                    GL11.glTexCoord2f(c[3], c[4]);
                    GL11.glVertex3f(c[0], c[1], c[2]);
                }
                GL11.glEnd();
                if (inside) {
                    GL11.glEnable(GL11.GL_CULL_FACE);
                }
            }
            GL11.glBindTexture(GL11.GL_TEXTURE_2D, 0);
            what = WRITE;
            for (BlockEntity one : each.now) {
                if (one instanceof SignBlockEntity && written((SignBlockEntity) one)) {
                    light(by, one);
                    draw(by, key, one);
                }
            }
            ready();
        } finally {
            what = 0;
            GL11.glEndList();
            settle();
            SHAPES.clear();
        }
        each.list = list;
    }

    private static List<Piece> pieces(Section each) {
        for (BlockEntity one : each.now) {
            if (one instanceof SignBlockEntity && written((SignBlockEntity) one)) {
                return null;
            }
        }
        List<Piece> all = new ArrayList<Piece>();
        for (Map.Entry<Long, List<float[]>> shape : SHAPES.entrySet()) {
            Map<Integer, List<float[]>> lights = new LinkedHashMap<Integer, List<float[]>>();
            for (float[] c : shape.getValue()) {
                int light = (int) c[9] * 65536 + (int) c[8];
                List<float[]> same = lights.get(light);
                if (same == null) {
                    lights.put(light, same = new ArrayList<float[]>());
                }
                same.add(c);
            }
            for (Map.Entry<Integer, List<float[]>> same : lights.entrySet()) {
                Piece piece = new Piece();
                piece.picture = (int) (shape.getKey() >> 1);
                piece.light = same.getKey();
                piece.corners = new float[same.getValue().size() * Crowd.CORNER];
                int n = 0;
                for (float[] c : same.getValue()) {
                    for (int from : ORDER) {
                        piece.corners[n++] = c[from];
                    }
                }
                all.add(piece);
            }
        }
        return all;
    }

    /** Where `Crowd` wants the numbers of a corner. */
    private static final int[] ORDER = {3, 4, 5, 6, 7, 0, 1, 2};

    private static void draw(BlockEntityRenderDispatcher by, BlockPos key, BlockEntity one) {
        BlockPos at = one.getPos();
        by.renderEntity(one, at.getX() - key.getX() * 16, at.getY() - key.getY() * 16, at.getZ() - key.getZ() * 16, 0, -1);
    }

    private static boolean written(SignBlockEntity sign) {
        for (Text line : sign.text) {
            if (line != null && !line.asUnformattedString().isEmpty()) {
                return true;
            }
        }
        return false;
    }

    private static final int BAKE = 1;
    private static final int WRITE = 2;
    /** What is recorded right now: shapes or writing. */
    private static int what;
    private static int shining;
    private static boolean through;
    /** Corners by the picture on them, twice its number, plus 1 for those that are seen from inside too. */
    private static final Map<Long, List<float[]>> SHAPES = new LinkedHashMap<Long, List<float[]>>();
    private static final FloatBuffer MATRIX = BufferUtils.createFloatBuffer(16);

    /** Whether text is left out, since only shapes are wanted. */
    static boolean silent() {
        return what == BAKE;
    }

    /** The game is about to draw a part of a model. Answers whether that was all for it. */
    static boolean takes(Object part) {
        if (what != BAKE) {
            return what == WRITE;
        }
        long key = GL11.glGetInteger(GL11.GL_TEXTURE_BINDING_2D) * 2L + (through ? 1 : 0);
        List<float[]> to = SHAPES.get(key);
        if (to == null) {
            SHAPES.put(key, to = new ArrayList<float[]>());
        }
        MATRIX.clear();
        GL11.glGetFloat(GL11.GL_MODELVIEW_MATRIX, MATRIX);
        for (Object box : ((ModelPart) part).cuboids) {
            for (TexturedQuad side : Reach.<TexturedQuad[]>get(box, ModelBox.class, "i")) {
                TexturePosition[] corners = side.positions;
                Vec3d a = corners[1].position.reverseSubtract(corners[0].position);
                Vec3d b = corners[1].position.reverseSubtract(corners[2].position);
                Vec3d out = b.crossProduct(a).normalize();
                float turned = Reach.<Boolean>get(side, TexturedQuad.class, "c") ? -1 : 1;
                float[] n = turn(out.x * turned, out.y * turned, out.z * turned, 0);
                float size = (float) Math.sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]);
                for (TexturePosition corner : corners) {
                    float[] at = turn(corner.position.x / 16, corner.position.y / 16, corner.position.z / 16, 1);
                    to.add(new float[] {at[0], at[1], at[2], corner.u, corner.v, n[0] / size, n[1] / size, n[2] / size,
                        shining % 65536, shining / 65536});
                }
            }
        }
        return true;
    }

    private static float[] turn(double x, double y, double z, int place) {
        float[] to = new float[3];
        for (int i = 0; i < 3; i++) {
            to[i] = (float) (MATRIX.get(i) * x + MATRIX.get(4 + i) * y + MATRIX.get(8 + i) * z + MATRIX.get(12 + i) * place);
        }
        return to;
    }

    private static void light(BlockEntityRenderDispatcher by, BlockEntity one) {
        int light = by.world.getLight(one.getPos(), 0);
        GLX.gl13MultiTexCoord2f(GLX.lightmapTextureUnit, light % 65536, light / 65536);
        GlStateManager.color(1, 1, 1, 1);
    }

    /** What every recording starts and ends with. The game only sets what it believes to be different. */
    private static void ready() {
        GlStateManager.enableDepthTest();
        GlStateManager.depthFunc(GL11.GL_LEQUAL);
        GlStateManager.depthMask(true);
        GlStateManager.enableAlphaTest();
        GlStateManager.enableCull();
        GlStateManager.disableBlend();
        GlStateManager.disableRescaleNormal();
        GlStateManager.clearColor();
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.bindTexture(0);
    }

    /** Whatever was recorded isn't what was set, so what the game believes has to become true again. */
    private static void settle() {
        GL11.glBindTexture(GL11.GL_TEXTURE_2D, 0);
        GL11.glColor4f(1, 1, 1, 1);
    }

    private static void drop(Section each) {
        if (each.list != 0) {
            GL11.glDeleteLists(each.list, 1);
            each.list = 0;
        }
    }

    /** The packs may have changed. */
    static void forget() {
        for (Section each : SECTIONS.values()) {
            drop(each);
        }
        SECTIONS.clear();
        glows = false;
    }
}
