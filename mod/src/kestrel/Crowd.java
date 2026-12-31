package kestrel;

import com.mojang.blaze3d.platform.GLX;
import com.mojang.blaze3d.platform.GlStateManager;
import java.lang.reflect.Field;
import java.nio.FloatBuffer;
import java.nio.IntBuffer;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.client.render.ModelBox;
import net.minecraft.client.render.entity.EntityRenderer;
import net.minecraft.client.render.entity.model.BiPedModel;
import net.minecraft.client.render.entity.model.EntityModel;
import net.minecraft.client.render.model.BakedModel;
import net.minecraft.client.render.model.BakedQuad;
import net.minecraft.client.render.model.ModelPart;
import net.minecraft.client.texture.Texture;
import net.minecraft.client.util.TexturedQuad;
import net.minecraft.client.util.math.TexturePosition;
import net.minecraft.entity.Entity;
import net.minecraft.item.ItemStack;
import net.minecraft.util.math.Direction;
import net.minecraft.util.math.Vec3d;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL14;
import org.lwjgl.opengl.GL15;
import org.lwjgl.opengl.GL20;
import org.lwjgl.opengl.GL30;
import org.lwjgl.opengl.GL31;
import org.lwjgl.opengl.GL33;
import org.lwjgl.opengl.GL40;
import org.lwjgl.opengl.GL43;
import org.lwjgl.opengl.GLContext;

/**
 * Players, their armor and others with that shape, all at once. The game moves OpenGL's camera to each arm and leg and
 * draws a list there. Here the graphics card keeps each shape, and gets one place for each arm and leg. The places are
 * worked out as `ModelPart.render` does it, and the light as `DiffuseLighting` sets it. Those that are hurt, or that one
 * can see through, stay with the game.
 */
public final class Crowd {
    /** For tests, which compare with and without. */
    static boolean off;
    /** The game goes through its creatures. */
    private static boolean open;
    /** They aren't drawn yet. */
    private static boolean begun;
    /** A shape is being put together, so its places come here and not to OpenGL. */
    private static boolean on;

    /** Numbers of one corner: where it is on the picture, which way it faces, and where it is. */
    static final int CORNER = 8;
    /** Numbers of one part: its place, color, where its picture is, and its light. */
    private static final int[] PLACED = {4, 4, 4, 4, 3, 3, 3};
    private static final int PART = 25;
    private static final int COMMAND = 4;
    /** Corners that the card has room for at first, and at most. Then everything is given to it again. */
    private static final int ROOM = 1 << 18;
    private static final int MOST = 1 << 22;

    private static final String VERTEX = "#version 430 compatibility\n"
        + "layout(location = 0) in vec2 uv;\n"
        + "layout(location = 1) in vec3 normal;\n"
        + "layout(location = 2) in vec3 corner;\n"
        + "layout(location = 3) in vec4 rowX;\n"
        + "layout(location = 4) in vec4 rowY;\n"
        + "layout(location = 5) in vec4 rowZ;\n"
        + "layout(location = 6) in vec4 color;\n"
        + "layout(location = 7) in vec3 rowU;\n"
        + "layout(location = 8) in vec3 rowV;\n"
        + "layout(location = 9) in vec3 light;\n"
        + "uniform mat4 back;\n"
        + "uniform vec3 first, second;\n"
        + "flat out vec4 tint;\n"
        + "out vec2 at;\n"
        + "flat out vec2 lamp;\n"
        + "out vec3 eye;\n"
        // What shines is drawn only where the armor under it is, to the last bit.
        + "invariant gl_Position;\n"
        + "void main() {\n"
        + "  vec4 c = vec4(corner, 1.0);\n"
        + "  vec4 seen = gl_ModelViewMatrix * (back * vec4(dot(rowX, c), dot(rowY, c), dot(rowZ, c), 1.0));\n"
        + "  gl_Position = gl_ProjectionMatrix * seen;\n"
        + "  eye = seen.xyz;\n"
        + "  vec3 n = normalize(vec3(dot(rowX.xyz, normal), dot(rowY.xyz, normal), dot(rowZ.xyz, normal)));\n"
        + "  float lit = 0.4 + 0.6 * max(dot(n, first), 0.0) + 0.6 * max(dot(n, second), 0.0);\n"
        + "  tint = vec4(min(color.rgb * (light.z > 0.5 ? lit : 1.0), 1.0), color.a);\n"
        + "  at = vec2(dot(rowU, vec3(uv, 1.0)), dot(rowV, vec3(uv, 1.0)));\n"
        + "  lamp = (light.xy + 8.0) / 256.0;\n"
        + "}";
    private static final String FRAGMENT = "#version 430 compatibility\n"
        + "uniform sampler2D picture, lamps;\n"
        // As in plain.wgsl: the color and kind, then start, end, density, and 1 if it counts from the eye.
        + "uniform vec4 fog, range;\n"
        + "flat in vec4 tint;\n"
        + "in vec2 at;\n"
        + "flat in vec2 lamp;\n"
        + "in vec3 eye;\n"
        + "void main() {\n"
        + "  vec4 seen = texture(picture, at) * tint;\n"
        + "  seen.rgb *= texture(lamps, lamp).rgb;\n"
        + "  float away = mix(abs(eye.z), length(eye), range.w), thick = range.z * away, clear = 1.0;\n"
        + "  if (fog.w == 1.0) clear = (range.y - away) / (range.y - range.x);\n"
        + "  else if (fog.w == 2.0) clear = exp(-thick);\n"
        + "  else if (fog.w == 3.0) clear = exp(-thick * thick);\n"
        + "  gl_FragColor = vec4(mix(fog.rgb, seen.rgb, clamp(clear, 0.0, 1.0)), seen.a);\n"
        + "}";

    /** 0 before the first use, and -1 when the graphics driver doesn't take it. */
    private static int program;
    private static int back;
    private static int first;
    private static int second;
    private static int fog;
    private static int range;
    private static int arrays;
    private static int shapes;
    private static int places;
    private static int commands;
    /** Reads a picture without smoothing. */
    private static int sharp;

    // The shapes on the card, and those that aren't there yet. A shape is its first corner and how many it has.
    private static final Map<ModelPart, long[]> PARTS = new IdentityHashMap<ModelPart, long[]>();
    private static final Map<BakedModel, long[]> ITEMS = new IdentityHashMap<BakedModel, long[]>();
    private static final List<float[]> FRESH = new ArrayList<float[]>();
    private static int room;
    private static int sent;
    private static int corners;
    /** Shapes from before this changed are gone. */
    static int age;

    /** What is drawn with the same picture and in the same way, one after the other. */
    private static final class Kind {
        int picture;
        /** SHAPE, ITEM or SHINE. */
        int rank;
        int from;
        int to;
        int[] draws = new int[64];
        int used;
    }

    /** Creatures and chests. */
    private static final int SHAPE = 0;
    /** Items, whose picture isn't smooth, and lets through what is behind it. */
    private static final int ITEM = 1;
    /** What shines on something that is there already, so that has to be first. */
    private static final int SHINE = 2;
    private static final List<Kind> KINDS = new ArrayList<Kind>();
    private static int kinds;
    private static float[] all = new float[256 * PART];
    private static int parts;
    /** The last shape stayed with the game, so what shines on it does too. */
    private static boolean left;
    private static FloatBuffer numbers = BufferUtils.createFloatBuffer(all.length);
    private static IntBuffer orders = BufferUtils.createIntBuffer(256 * COMMAND);

    /** Columns of three rows, as OpenGL has them but without the last row. */
    private static final float[][] STACK = new float[16][12];
    private static int deep;
    private static final FloatBuffer PLACE = BufferUtils.createFloatBuffer(16);
    // Of the shape that is being put together.
    private static Kind kind;
    private static final float[] LOOK = new float[PART - 12];
    private static float lampX;
    private static float lampY;

    // How the game left OpenGL after the creatures. In between its lists do the same.
    private static boolean wasBlending;
    private static int wasFrom;
    private static int wasTo;
    private static boolean wasCulling;
    private static int wasBound;

    /** A name over someone. It has to lie over all of them, so it waits. */
    private static final class Name {
        Object renderer;
        Object who;
        String text;
        double x;
        double y;
        double z;
        int far;
        float lampX;
        float lampY;
    }

    private static final List<Name> NAMES = new ArrayList<Name>();

    /** What the game knows of OpenGL. */
    private static final Object LIT = state("b");
    private static final Object BLEND = state("e");
    private static final Object DEPTH = state("f");
    private static final Object CULL = state("h");
    private static final Object[] PICTURES = (Object[]) state("p");
    private static final Object COLOR = state("t");
    private static final Field IS_ON = field(LIT, "b");
    private static final Field BLENDS = field(BLEND, "a");
    private static final Field FROM = field(BLEND, "b");
    private static final Field TO = field(BLEND, "c");
    private static final Field DEPTH_IS = field(DEPTH, "c");
    private static final Field CULLS = field(CULL, "a");
    private static final Field SHOWS = field(PICTURES[0], "a");
    private static final Field BOUND = field(PICTURES[0], "b");
    private static final Field[] COLORS = {field(COLOR, "a"), field(COLOR, "b"), field(COLOR, "c"), field(COLOR, "d")};

    private Crowd() {}

    private static Object state(String name) {
        return Reach.get(null, GlStateManager.class, name);
    }

    private static Field field(Object of, String name) {
        try {
            Field found = of.getClass().getDeclaredField(name);
            found.setAccessible(true);
            return found;
        } catch (NoSuchFieldException problem) {
            throw new IllegalStateException(problem);
        }
    }

    /** The game is about to go through its creatures. This is only worth it if the frame is used again. */
    public static void begin() {
        kinds = parts = 0;
        begun = true;
        NAMES.clear();
        open = !off && program >= 0 && Between.keeps() && !Shapes.any() && !Wares.any() && ready();
        left = true;
        if (open && corners > MOST) {
            Layers.forget();
        }
    }

    private static boolean ready() {
        if (program != 0) {
            return true;
        }
        program = GLContext.getCapabilities().OpenGL43 ? Colors.make(VERTEX, FRAGMENT, "players all at once") : -1;
        if (program < 0) {
            return false;
        }
        back = GL20.glGetUniformLocation(program, "back");
        first = GL20.glGetUniformLocation(program, "first");
        second = GL20.glGetUniformLocation(program, "second");
        fog = GL20.glGetUniformLocation(program, "fog");
        range = GL20.glGetUniformLocation(program, "range");
        GL20.glUseProgram(program);
        GL20.glUniform1i(GL20.glGetUniformLocation(program, "lamps"), 1);
        GL20.glUseProgram(0);
        places = GL15.glGenBuffers();
        commands = GL15.glGenBuffers();
        sharp = GL33.glGenSamplers();
        GL33.glSamplerParameteri(sharp, GL11.GL_TEXTURE_MIN_FILTER, GL11.GL_NEAREST);
        GL33.glSamplerParameteri(sharp, GL11.GL_TEXTURE_MAG_FILTER, GL11.GL_NEAREST);
        return true;
    }

    /** In place of `shape.render`. */
    static void draw(EntityModel shape, Entity body, float a, float b, float c, float d, float e, float f) {
        if (!open || on || !(shape instanceof BiPedModel) || !takes(false)) {
            left = true;
            shape.render(body, a, b, c, d, e, f);
            return;
        }
        left = false;
        seen();
        on = true;
        try {
            shape.render(body, a, b, c, d, e, f);
        } finally {
            on = false;
        }
    }

    /** Start from where OpenGL's camera is. */
    private static void seen() {
        PLACE.clear();
        GL11.glGetFloat(GL11.GL_MODELVIEW_MATRIX, PLACE);
        deep = 0;
        for (int i = 0; i < 12; i++) {
            STACK[0][i] = PLACE.get(i / 3 * 4 + i % 3);
        }
    }

    /** The game is at its chests, and there is room for those that don't move. */
    static boolean open() {
        return open;
    }

    /** A shape that doesn't move, with one picture and one light, and its place as seen from the camera. */
    static void still(int picture, int light, long[] shape, double x, double y, double z) {
        seen();
        on = true;
        move((float) x, (float) y, (float) z);
        on = false;
        Arrays.fill(LOOK, 0, 4, 1);
        Arrays.fill(LOOK, 4, 10, 0);
        LOOK[4] = LOOK[8] = LOOK[12] = 1;
        LOOK[10] = light % 65536;
        LOOK[11] = light / 65536;
        kind = kind(picture, SHAPE, 0, 0);
        add(shape);
    }

    /** The picture of all items, which the game wants without smoothing before it draws one itself. */
    private static Texture waits;
    private static boolean near;

    static void near(Texture picture, boolean blur, boolean mipmap) {
        if (open && !blur && !mipmap) {
            waits = picture;
        } else {
            near = true;
            picture.pushFilter(blur, mipmap);
        }
    }

    static void far(Texture picture) {
        waits = null;
        if (near) {
            near = false;
            picture.pop();
        }
    }

    /** ItemRenderer.renderBakedItemModel. Answers whether that is done already. */
    public static boolean item(Object model, int color, Object stack) {
        long[] shape = open && takes(true) ? shape((BakedModel) model, color == -1 ? (ItemStack) stack : null) : null;
        left = shape == null;
        if (!left) {
            LOOK[0] = (color >> 16 & 255) / 255f;
            LOOK[1] = (color >> 8 & 255) / 255f;
            LOOK[2] = (color & 255) / 255f;
            LOOK[3] = (color >>> 24) / 255f;
            seen();
            add(shape);
        } else if (waits != null) {
            near = true;
            waits.pushFilter(false, false);
            waits = null;
        }
        return !left;
    }

    /** An item's shape, or null if it has colors of its own. */
    private static long[] shape(BakedModel model, ItemStack stack) {
        long[] known = ITEMS.get(model);
        if (known == null) {
            List<BakedQuad> sides = new ArrayList<BakedQuad>();
            for (Direction direction : Direction.values()) {
                sides.addAll(model.getByDirection(direction));
            }
            sides.addAll(model.getQuads());
            float[] made = new float[sides.size() * 4 * CORNER];
            int n = 0;
            long tinted = 0;
            for (BakedQuad side : sides) {
                int[] from = side.getVertexData();
                tinted |= side.hasColor() ? 1L << side.getColorIndex() : 0;
                for (int i = 0; i < 4; i++) {
                    made[n++] = Float.intBitsToFloat(from[i * 7 + 4]);
                    made[n++] = Float.intBitsToFloat(from[i * 7 + 5]);
                    made[n++] = side.getFace().getOffsetX();
                    made[n++] = side.getFace().getOffsetY();
                    made[n++] = side.getFace().getOffsetZ();
                    for (int j = 0; j < 3; j++) {
                        made[n++] = Float.intBitsToFloat(from[i * 7 + j]);
                    }
                }
            }
            long[] at = keep(made);
            known = new long[] {at[0], at[1], tinted};
            ITEMS.put(model, known);
        }
        for (int i = 0; stack != null && known[2] >> i != 0; i++) {
            // Every part of a flat item could have a color, and most have white.
            if ((known[2] >> i & 1) != 0 && (Tints.item(stack.getItem(), stack, i) & 0xffffff) != 0xffffff) {
                return null;
            }
        }
        return known;
    }

    /** The game draws a shape itself, so what shines on it stays with the game too. */
    static void leave() {
        left = true;
    }

    /** Find out how the game would draw now. Answers whether that is one of the ways that are known here. */
    private static boolean takes(boolean item) {
        try {
            boolean shines = DEPTH_IS.getInt(DEPTH) == GL11.GL_EQUAL;
            boolean blends = IS_ON.getBoolean(BLENDS.get(BLEND));
            boolean mixes = item && blends && !shines;
            if (mixes && (FROM.getInt(BLEND) != GL11.GL_SRC_ALPHA || TO.getInt(BLEND) != GL11.GL_ONE_MINUS_SRC_ALPHA)) {
                return false;
            }
            if (blends != (shines || mixes) || shines && left || IS_ON.getBoolean(SHOWS.get(PICTURES[2]))
                    || !IS_ON.getBoolean(SHOWS.get(PICTURES[1])) || !IS_ON.getBoolean(SHOWS.get(PICTURES[0]))
                    || !item && COLORS[0].getFloat(COLOR) < 0) {
                return false;
            }
            for (int i = 0; i < 4; i++) {
                LOOK[i] = COLORS[i].getFloat(COLOR);
            }
            Arrays.fill(LOOK, 4, 10, 0);
            LOOK[4] = LOOK[8] = 1;
            if (shines) {
                PLACE.clear();
                GL11.glGetFloat(GL11.GL_TEXTURE_MATRIX, PLACE);
                for (int i = 0; i < 2; i++) {
                    LOOK[4 + i * 3] = PLACE.get(i);
                    LOOK[5 + i * 3] = PLACE.get(4 + i);
                    LOOK[6 + i * 3] = PLACE.get(12 + i);
                }
            }
            LOOK[10] = lampX;
            LOOK[11] = lampY;
            LOOK[12] = IS_ON.getBoolean(LIT) ? 1 : 0;
            kind = kind(BOUND.getInt(PICTURES[0]), shines ? SHINE : item ? ITEM : SHAPE, FROM.getInt(BLEND), TO.getInt(BLEND));
            return true;
        } catch (IllegalAccessException problem) {
            throw new IllegalStateException(problem);
        }
    }

    private static Kind kind(int picture, int rank, int from, int to) {
        for (int i = 0; i < kinds; i++) {
            Kind one = KINDS.get(i);
            if (one.picture == picture && one.rank == rank && (rank != SHINE || one.from == from && one.to == to)) {
                return one;
            }
        }
        if (kinds == KINDS.size()) {
            KINDS.add(new Kind());
        }
        Kind one = KINDS.get(kinds++);
        one.picture = picture;
        one.rank = rank;
        one.from = from;
        one.to = to;
        one.used = 0;
        return one;
    }

    /** ModelPart.render. Answers whether that is done already. */
    public static boolean part(Object which, float scale) {
        Shapes.part();
        if (!on) {
            return false;
        }
        ModelPart part = (ModelPart) which;
        if (part.hide || !part.visible) {
            return true;
        }
        push();
        move(part.offsetX, part.offsetY, part.offsetZ);
        move(part.pivotX * scale, part.pivotY * scale, part.pivotZ * scale);
        turn(part.posZ, 0, 3);
        turn(part.posY, 6, 0);
        turn(part.posX, 3, 6);
        long[] shape = Layers.shape(part);
        add(shape == null ? shape(part, scale) : shape);
        if (part.modelList != null) {
            for (int i = 0; i < part.modelList.size(); i++) {
                part(part.modelList.get(i), scale);
            }
        }
        pop();
        return true;
    }

    private static void add(long[] shape) {
        if (shape[1] == 0) {
            return;
        }
        if ((parts + 1) * PART > all.length) {
            all = Arrays.copyOf(all, all.length * 2);
        }
        float[] m = STACK[deep];
        int n = parts * PART;
        for (int row = 0; row < 3; row++) {
            for (int column = 0; column < 4; column++) {
                all[n++] = m[column * 3 + row];
            }
        }
        System.arraycopy(LOOK, 0, all, n, LOOK.length);
        if (kind.used + COMMAND > kind.draws.length) {
            kind.draws = Arrays.copyOf(kind.draws, kind.draws.length * 2);
        }
        kind.draws[kind.used] = (int) shape[1];
        kind.draws[kind.used + 1] = 1;
        kind.draws[kind.used + 2] = (int) shape[0];
        kind.draws[kind.used + 3] = parts++;
        kind.used += COMMAND;
    }

    private static long[] shape(ModelPart part, float scale) {
        long[] known = PARTS.get(part);
        if (known != null) {
            return known;
        }
        int sides = 0;
        for (ModelBox box : part.cuboids) {
            sides += Reach.<TexturedQuad[]>get(box, ModelBox.class, "i").length;
        }
        float[] made = new float[sides * 4 * CORNER];
        int n = 0;
        for (ModelBox box : part.cuboids) {
            for (TexturedQuad side : Reach.<TexturedQuad[]>get(box, ModelBox.class, "i")) {
                // TexturedQuad.draw
                TexturePosition[] at = side.positions;
                Vec3d out = at[1].position.reverseSubtract(at[2].position)
                        .crossProduct(at[1].position.reverseSubtract(at[0].position)).normalize();
                float turned = Reach.<Boolean>get(side, TexturedQuad.class, "c") ? -1 : 1;
                for (TexturePosition corner : at) {
                    made[n++] = corner.u;
                    made[n++] = corner.v;
                    made[n++] = (float) out.x * turned;
                    made[n++] = (float) out.y * turned;
                    made[n++] = (float) out.z * turned;
                    made[n++] = (float) (corner.position.x * scale);
                    made[n++] = (float) (corner.position.y * scale);
                    made[n++] = (float) (corner.position.z * scale);
                }
            }
        }
        known = keep(made);
        PARTS.put(part, known);
        return known;
    }

    /** The card gets this shape with the next frame. */
    static long[] keep(float[] shape) {
        FRESH.add(shape);
        long[] at = {corners, shape.length / CORNER};
        corners += at[1];
        return at;
    }

    /** Resource packs changed, or there are too many shapes. Only `Layers.forget` calls this, as it has some too. */
    static void forget() {
        PARTS.clear();
        ITEMS.clear();
        FRESH.clear();
        corners = sent = 0;
        age++;
    }

    /** The game went through its creatures, chests and the like. */
    static void end() {
        open = false;
        if (!begun) {
            return;
        }
        begun = false;
        if (!Between.keeps() && parts == 0 && NAMES.isEmpty()) {
            return;
        }
        Between.stop();
        try {
            wasBlending = IS_ON.getBoolean(BLENDS.get(BLEND));
            wasFrom = FROM.getInt(BLEND);
            wasTo = TO.getInt(BLEND);
            wasCulling = IS_ON.getBoolean(CULLS.get(CULL));
            wasBound = BOUND.getInt(PICTURES[0]);
            send();
            draw();
        } catch (IllegalAccessException problem) {
            throw new IllegalStateException(problem);
        }
        Between.keep(Between.NAMES);
        for (Name name : NAMES) {
            GLX.gl13MultiTexCoord2f(GLX.lightmapTextureUnit, name.lampX, name.lampY);
            Reach.call(name.renderer, EntityRenderer.class, "a", LABEL, name.who, name.text, name.x, name.y, name.z, name.far);
        }
        NAMES.clear();
    }

    private static final Class<?>[] LABEL = {Entity.class, String.class, double.class, double.class, double.class, int.class};

    /** EntityRenderer.renderLabelIfPresent. Answers whether it waits. */
    public static boolean label(Object renderer, Object who, String text, double x, double y, double z, int far) {
        if (!open) {
            return false;
        }
        Name name = new Name();
        name.renderer = renderer;
        name.who = who;
        name.text = text;
        name.x = x;
        name.y = y;
        name.z = z;
        name.far = far;
        name.lampX = lampX;
        name.lampY = lampY;
        NAMES.add(name);
        return true;
    }

    /** GLX.gl13MultiTexCoord2f: how bright it is where something stands. */
    public static void light(float x, float y) {
        lampX = x;
        lampY = y;
    }

    private static void send() {
        if (parts == 0) {
            return;
        }
        if (corners > room) {
            int old = shapes;
            room = Math.max(ROOM, corners * 2);
            shapes = GL15.glGenBuffers();
            GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, shapes);
            GL15.glBufferData(GL15.GL_ARRAY_BUFFER, room * CORNER * 4L, GL15.GL_STATIC_DRAW);
            if (sent > 0) {
                GL15.glBindBuffer(GL31.GL_COPY_READ_BUFFER, old);
                GL31.glCopyBufferSubData(GL31.GL_COPY_READ_BUFFER, GL15.GL_ARRAY_BUFFER, 0, 0, sent * CORNER * 4L);
                GL15.glBindBuffer(GL31.GL_COPY_READ_BUFFER, 0);
            }
            if (old != 0) {
                GL15.glDeleteBuffers(old);
                GL30.glDeleteVertexArrays(arrays);
            }
            arrays = GL30.glGenVertexArrays();
            GL30.glBindVertexArray(arrays);
            place(0, 2, CORNER, 0, 0);
            place(1, 3, CORNER, 2, 0);
            place(2, 3, CORNER, 5, 0);
            GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, places);
            for (int i = 0, at = 0; i < PLACED.length; at += PLACED[i++]) {
                place(3 + i, PLACED[i], PART, at, 1);
            }
            GL30.glBindVertexArray(0);
        }
        if (!FRESH.isEmpty()) {
            FloatBuffer fresh = BufferUtils.createFloatBuffer((corners - sent) * CORNER);
            for (float[] one : FRESH) {
                fresh.put(one);
            }
            fresh.flip();
            GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, shapes);
            GL15.glBufferSubData(GL15.GL_ARRAY_BUFFER, sent * CORNER * 4L, fresh);
            sent = corners;
            FRESH.clear();
        }
        if (numbers.capacity() < parts * PART) {
            numbers = BufferUtils.createFloatBuffer(all.length);
        }
        numbers.clear();
        numbers.put(all, 0, parts * PART).flip();
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, places);
        GL15.glBufferData(GL15.GL_ARRAY_BUFFER, numbers, GL15.GL_STREAM_DRAW);
        GL15.glBindBuffer(GL15.GL_ARRAY_BUFFER, 0);
        if (orders.capacity() < parts * COMMAND) {
            orders = BufferUtils.createIntBuffer(parts * 2 * COMMAND);
        }
        orders.clear();
        // What shines comes last, since it needs all of the armor.
        for (int rank = SHAPE; rank <= SHINE; rank++) {
            for (int i = 0; i < kinds; i++) {
                Kind one = KINDS.get(i);
                if (one.rank == rank) {
                    orders.put(one.draws, 0, one.used);
                }
            }
        }
        orders.flip();
        GL15.glBindBuffer(GL40.GL_DRAW_INDIRECT_BUFFER, commands);
        GL15.glBufferData(GL40.GL_DRAW_INDIRECT_BUFFER, orders, GL15.GL_STREAM_DRAW);
        GL15.glBindBuffer(GL40.GL_DRAW_INDIRECT_BUFFER, 0);
        GL20.glUseProgram(program);
        World.crowd(back, first, second, fog, range);
        GL20.glUseProgram(0);
    }

    private static void place(int which, int count, int stride, int at, int each) {
        GL20.glEnableVertexAttribArray(which);
        GL20.glVertexAttribPointer(which, count, GL11.GL_FLOAT, false, stride * 4, at * 4L);
        GL33.glVertexAttribDivisor(which, each);
    }

    /** Draw all of them, from where the camera is now. Afterwards OpenGL is as the game and its lists left it. */
    static void draw() {
        if (parts == 0) {
            return;
        }
        GL20.glUseProgram(program);
        GL30.glBindVertexArray(arrays);
        GL15.glBindBuffer(GL40.GL_DRAW_INDIRECT_BUFFER, commands);
        GL11.glDisable(GL11.GL_CULL_FACE);
        GL11.glDisable(GL11.GL_BLEND);
        long at = 0;
        int now = SHAPE;
        for (int rank = SHAPE; rank <= SHINE; rank++) {
            for (int i = 0; i < kinds; i++) {
                Kind one = KINDS.get(i);
                if (one.rank != rank) {
                    continue;
                }
                if (rank != now) {
                    now = rank;
                    GL11.glEnable(GL11.GL_BLEND);
                    GL14.glBlendFuncSeparate(GL11.GL_SRC_ALPHA, GL11.GL_ONE_MINUS_SRC_ALPHA, 1, 0);
                    GL33.glBindSampler(0, rank == ITEM ? sharp : 0);
                    if (rank == SHINE) {
                        GL11.glDepthFunc(GL11.GL_EQUAL);
                        GL11.glDepthMask(false);
                    }
                }
                if (rank == SHINE) {
                    GL11.glBlendFunc(one.from, one.to);
                }
                GL11.glBindTexture(GL11.GL_TEXTURE_2D, one.picture);
                GL43.glMultiDrawArraysIndirect(GL11.GL_QUADS, at, one.used / COMMAND, 0);
                at += one.used * 4L;
            }
        }
        if (now != SHAPE) {
            GL33.glBindSampler(0, 0);
            GL11.glDepthFunc(GL11.GL_LEQUAL);
            GL11.glDepthMask(true);
            GL11.glBlendFunc(wasFrom, wasTo);
        }
        if (wasBlending) {
            GL11.glEnable(GL11.GL_BLEND);
        } else {
            GL11.glDisable(GL11.GL_BLEND);
        }
        if (wasCulling) {
            GL11.glEnable(GL11.GL_CULL_FACE);
        }
        GL11.glBindTexture(GL11.GL_TEXTURE_2D, wasBound);
        GL15.glBindBuffer(GL40.GL_DRAW_INDIRECT_BUFFER, 0);
        GL30.glBindVertexArray(0);
        GL20.glUseProgram(0);
    }

    // What a shape does to the camera itself. These are the first thing in GlStateManager's functions, and answer whether
    // OpenGL has nothing to do.

    public static boolean push() {
        if (on) {
            System.arraycopy(STACK[deep], 0, STACK[deep + 1], 0, 12);
            deep++;
        }
        return on;
    }

    public static boolean pop() {
        if (on) {
            deep--;
        }
        return on;
    }

    public static boolean move(float x, float y, float z) {
        if (on && (x != 0 || y != 0 || z != 0)) {
            float[] m = STACK[deep];
            for (int i = 0; i < 3; i++) {
                m[9 + i] += m[i] * x + m[3 + i] * y + m[6 + i] * z;
            }
        }
        return on;
    }

    public static boolean size(float x, float y, float z) {
        if (on) {
            float[] m = STACK[deep];
            for (int i = 0; i < 3; i++) {
                m[i] *= x;
                m[3 + i] *= y;
                m[6 + i] *= z;
            }
        }
        return on;
    }

    /** Turn from one axis to the other. */
    private static void turn(float angle, int from, int to) {
        if (angle == 0) {
            return;
        }
        float[] m = STACK[deep];
        float sin = (float) Math.sin(angle);
        float cos = (float) Math.cos(angle);
        for (int i = 0; i < 3; i++) {
            float a = m[from + i];
            float b = m[to + i];
            m[from + i] = a * cos + b * sin;
            m[to + i] = b * cos - a * sin;
        }
    }
}
