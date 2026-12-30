package kestrel;

import java.awt.image.BufferedImage;
import java.io.IOException;
import java.io.InputStream;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;
import java.util.Arrays;
import java.util.BitSet;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.Set;
import javax.imageio.ImageIO;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.block.Blocks;
import net.minecraft.block.LeavesBlock;
import net.minecraft.block.PistonBlock;
import net.minecraft.block.PistonHeadBlock;
import net.minecraft.block.entity.BeaconBlockEntity;
import net.minecraft.block.entity.BlockEntity;
import net.minecraft.block.entity.EndPortalBlockEntity;
import net.minecraft.block.entity.PistonBlockEntity;
import net.minecraft.block.material.Material;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.particle.ParticleType;
import net.minecraft.client.render.BlockBreakingInfo;
import net.minecraft.client.render.BufferBuilder;
import net.minecraft.client.render.BuiltChunkStorage;
import net.minecraft.client.render.Camera;
import net.minecraft.client.render.GameRenderer;
import net.minecraft.client.render.RenderLayer;
import net.minecraft.client.render.VertexFormats;
import net.minecraft.client.render.WorldRenderer;
import net.minecraft.client.render.block.BlockRenderManager;
import net.minecraft.client.render.block.entity.BlockEntityRenderDispatcher;
import net.minecraft.client.render.model.BakedModel;
import net.minecraft.client.render.entity.EntityRenderDispatcher;
import net.minecraft.client.resource.AnimationMetadata;
import net.minecraft.client.texture.NativeImageBackedTexture;
import net.minecraft.client.texture.Sprite;
import net.minecraft.client.texture.SpriteAtlasTexture;
import net.minecraft.client.texture.Texture;
import net.minecraft.client.world.BuiltChunk;
import net.minecraft.client.world.ChunkAssemblyHelper;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.entity.EndCrystalEntity;
import net.minecraft.entity.Entity;
import net.minecraft.entity.ExperienceOrbEntity;
import net.minecraft.entity.FallingBlockEntity;
import net.minecraft.entity.LightningBoltEntity;
import net.minecraft.entity.ItemEntity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.boss.dragon.EnderDragonEntity;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.mob.BlazeEntity;
import net.minecraft.entity.mob.EndermanEntity;
import net.minecraft.entity.mob.MagmaCubeEntity;
import net.minecraft.entity.mob.SpiderEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.entity.projectile.FireballEntity;
import net.minecraft.entity.projectile.SmallFireballEntity;
import net.minecraft.client.render.item.HeldItemRenderer;
import net.minecraft.item.ArmorItem;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.util.Identifier;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Direction;
import net.minecraft.util.math.Vec3d;
import net.minecraft.world.biome.Biome;
import net.minecraft.world.chunk.Chunk;
import net.minecraft.world.chunk.ChunkSection;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL12;
import org.lwjgl.opengl.GL20;
import org.lwjgl.opengl.GLContext;
import org.lwjgl.util.vector.Matrix4f;
import org.lwjgl.util.vector.Vector4f;
import com.mojang.blaze3d.platform.GLX;
import com.mojang.blaze3d.platform.GlStateManager;

/**
 * Tells Kestrel about the world and lets it draw the ground, water and sky.
 * The game still draws everything else, onto an empty picture that Kestrel
 * then lights and places. All of this runs on the game's drawing thread.
 */
public final class World {
    /** Sections along each side of the part that light is traced through. */
    private static final int WIDE = 16;
    /** Bytes that one described section needs. */
    private static final int SECTION = 4 * 4 + 8192 + 4096;

    /** The player chose a look with light of Kestrel's. */
    static boolean wanted;
    /** Kestrel draws the blocks of Minecraft's own picture. */
    static boolean flat;
    /** That is happening right now. */
    static boolean plain;
    // What the shader wants of Minecraft's own picture. See options.rs.
    static boolean fog = true;
    static boolean clearWater;
    static boolean sky = true;
    static boolean weather = true;
    static boolean vignette = true;
    static boolean moving = true;
    /** The game's fog is off for what it draws now. */
    private static boolean clear;
    /** Lightning looks real. */
    private static boolean bolts;
    /** Which of the two Kestrel has the block pictures for. */
    private static boolean flatly;
    /** Kestrel has the block pictures and hears about changes. */
    private static boolean open;
    /** The game's own OpenGL draws Kestrel's blocks, so nothing goes to another device. */
    static boolean grounded;
    /** The look has the far view, which only Kestrel's own device can draw. */
    private static boolean farther;
    /** What OpenGL calls the sheet of block pictures and the light of each pair of levels. */
    static final int[] pictures = new int[2];
    /** The game is drawing for Kestrel right now. */
    private static boolean drawing;
    private static Thread thread;

    private static ByteBuffer feed;
    private static final FloatBuffer PROJECTION = BufferUtils.createFloatBuffer(16);
    private static final FloatBuffer SUN = BufferUtils.createFloatBuffer(16);
    private static final FloatBuffer VIEW = BufferUtils.createFloatBuffer(16);

    private static Field storageField;
    private static Field waitingField;
    private static Field lightField;
    private static Field cracksField;
    private static Field[] distanceFields;

    // Camera settings of the look.
    private static float distance;
    private static float shoulder;
    private static float bobbing;
    private static boolean inHand;
    private static boolean hand;
    private static float handFov;
    private static float range;
    private static final float[] steps = new float[4];
    private static boolean bobbed;
    private static boolean moved;
    private static Object marker;
    private static final Map<Sprite, Integer> frames = new IdentityHashMap<Sprite, Integer>();
    private static NativeImageBackedTexture none;
    /** What OpenGL calls the game's own light while `none` replaces it. */
    private static int light = -1;
    private static Field nameField;
    private static int splashes;
    /** Fire looks real, and how high it burns in front of the eyes. */
    private static boolean flames;
    private static float burning;
    /** Torches and the like shine while somebody holds them or they lie around. */
    private static boolean carried;
    /** Kestrel draws the falling rain. */
    private static boolean rain;
    /** Blocks on their way, one buffer for each of the game's layers. */
    private static final BufferBuilder[] MOVING = new BufferBuilder[4];
    private static boolean moves;
    /** As many as `common.wgsl` has room for. */
    private static final int LIGHTS = 24;
    private static final float[][] lights = new float[LIGHTS][];
    private static final double[] lightsFar = new double[LIGHTS];
    private static int lightCount;

    private static ClientWorld world;
    private static BuiltChunkStorage storage;
    private static final Direction[] SIDES = Direction.values();
    private static ChunkAssemblyHelper[] built;
    private static long[] places;
    /** Which sections have chests, signs or the like. */
    static boolean[] things = {};
    /** Those of the visible sections. */
    static final BitSet busy = new BitSet();
    /** The visible sections that Kestrel knows, and which other section is checked next. */
    private static Object told;
    private static int later;
    private static final RenderLayer[] LAYERS = RenderLayer.values();
    private static int west;
    private static int north;
    private static final Chunk[] known = new Chunk[WIDE * WIDE];
    private static final boolean[] stale = new boolean[WIDE * WIDE * 16];

    private World() {}

    static void stop() {
        wanted = false;
        flat = false;
        grounded = false;
        Particles.on = false;
        plain = false;
        if (drawing) {
            drawing = false;
            relight(false);
            MinecraftClient.getInstance().getEntityRenderManager().setRenderShadows(true);
            MinecraftClient.getInstance().worldRenderer.reload();
        }
    }

    /** Fields are found by type, since their names differ in the finished game. */
    static Field field(Class<?> owner, Class<?> type) {
        for (Field f : owner.getDeclaredFields()) {
            if (f.getType() == type && !Modifier.isStatic(f.getModifiers())) {
                f.setAccessible(true);
                return f;
            }
        }
        throw new IllegalStateException(owner.getName() + " looks different than expected.");
    }

    /** thirdPersonDistance and its last value share a type, so they go by name. */
    private static Field named(String name) throws NoSuchFieldException {
        Field f = GameRenderer.class.getDeclaredField(name);
        f.setAccessible(true);
        return f;
    }

    private static BuiltChunkStorage storage(MinecraftClient client) throws IllegalAccessException {
        return (BuiltChunkStorage) storageField.get(client.worldRenderer);
    }

    /** The game is about to draw its world. */
    public static void begin(float part) {
        inHand = false;
        drawing = false;
        plain = false;
        if (!wanted && !flat) {
            if (open && flatly) {
                // The game doesn't have these blocks itself.
                MinecraftClient.getInstance().worldRenderer.reload();
            }
            open = false;
            grounded = false;
            Particles.on = false;
            return;
        }
        MinecraftClient client = MinecraftClient.getInstance();
        Entity eye = client.getCameraEntity();
        if (client.world == null || eye == null) {
            return;
        }
        try {
            if (thread == null) {
                storageField = field(WorldRenderer.class, BuiltChunkStorage.class);
                waitingField = WorldRenderer.class.getDeclaredField("l"); // chunksToRebuild
                waitingField.setAccessible(true);
                distanceFields = new Field[] {named("q"), named("r")};
                cracksField = WorldRenderer.class.getDeclaredField("x"); // blockBreakingInfos
                cracksField.setAccessible(true);
                lightField = field(GameRenderer.class, NativeImageBackedTexture.class);
                nameField = field(net.minecraft.client.texture.AbstractTexture.class, int.class);
                // The game asks for errors several times a frame, only to write them to
                // its log. Each time it waits until the driver has done everything.
                Field errors = MinecraftClient.class.getDeclaredField("U"); // glErrors
                errors.setAccessible(true);
                errors.setBoolean(client, false);
                fogField = GlStateManager.class.getDeclaredField("g"); // FOG
                fogField.setAccessible(true);
                betweenField = Sprite.class.getDeclaredField("b"); // The picture between two frames
                betweenField.setAccessible(true);
                fogFields = new Field[] {named("Q"), named("R"), named("S")};
                pixelsField = named("H"); // lightmapTexturePixels
                feed = ByteBuffer.allocateDirect(1 << 20).order(ByteOrder.nativeOrder());
                thread = Thread.currentThread();
            }
            Object now = client.getSpriteAtlasTexture().getSprite("minecraft:blocks/stone");
            if (!open || marker != now || flatly != flat) {
                flatly = flat;
                if (flat) {
                    sheet(client);
                } else {
                    grounded = false;
                    pictures(client);
                }
                marker = now;
                open = true;
                storage = null;
                world = null;
                // Every mesh is made again, and Kestrel hears about each one.
                client.worldRenderer.reload();
            }
            if (flat) {
                Particles.on = false;
                plain = true;
                World.part = part;
                ByteBuffer lens = Native.lens();
                camera(lens);
                if (lens.getFloat(FAR) > 0 != farther) {
                    farther = !farther;
                    // The other way to draw needs every mesh again.
                    open = false;
                }
                Far.step(client, eye, (int) lens.getFloat(FAR));
                pictures[0] = client.getSpriteAtlasTexture().getGlId();
                pictures[1] = ((NativeImageBackedTexture) lightField.get(client.gameRenderer)).getGlId();
                Between.start(eye, part);
                return;
            }
            changes(client, eye);
            moving(client, eye, part);
            ByteBuffer lens = Native.lens();
            camera(lens);
            boolean shadows = lens.getFloat() > 0;
            range = lens.getFloat();
            rain = lens.getFloat() > 0 && client.world.getRainGradient(part) > 0 && rainy(client.world, eye);
            Particles.on = lens.getFloat() > 0;
            flames = lens.getFloat() > 0;
            parts = lens.getFloat() > 0;
            carried = lens.getFloat() > 0;
            bolts = lens.getFloat() > 0;
            burning = 0;
            drawing = true;
            stage = 0;
            ends = 0;
            fires = 0;
            // Real shadows replace the round ones wherever there is a sun.
            client.getEntityRenderManager().setRenderShadows(
                    !shadows || client.world.dimension.getType() == -1);
            relight(true);
            Far.step(client, eye, (int) lens.getFloat(FAR));
        } catch (Throwable problem) {
            Hooks.stop(problem);
        }
    }

    /** Where the far view is in what Kestrel says about the camera. */
    private static final int FAR = 13 * 4;

    private static void camera(ByteBuffer lens) {
        distance = lens.getFloat();
        shoulder = lens.getFloat();
        bobbing = lens.getFloat();
        hand = lens.getFloat() > 0;
        handFov = lens.getFloat();
    }

    /** The game cleared its picture to the color of the sky. */
    public static void clear() {
        if (drawing) {
            GlStateManager.clearColor(0, 0, 0, 0);
            GL11.glClear(GL11.GL_COLOR_BUFFER_BIT);
        }
        Between.stop();
    }

    /** The game's camera is in place. */
    public static void camera() {
        if (Eye.known()) {
            PROJECTION.clear();
            PROJECTION.put(Eye.LENS).clear();
            VIEW.clear();
            VIEW.put(Eye.VIEW).clear();
        } else if (drawing || plain) {
            GL11.glGetFloat(GL11.GL_PROJECTION_MATRIX, PROJECTION);
            GL11.glGetFloat(GL11.GL_MODELVIEW_MATRIX, VIEW);
        }
        Between.keep(Between.SKY);
    }

    /** Whether Kestrel draws the sky, clouds and other things the game should skip. */
    public static boolean skip() {
        return drawing;
    }

    /** Whether the game should leave out its sky. */
    public static boolean skyless() {
        return drawing || !sky;
    }

    /** Whether the game should leave out its lightning. */
    public static boolean struck() {
        return drawing && bolts;
    }

    /** Whether the corners stay as bright as the rest. */
    public static boolean bare() {
        if (vignette) {
            return false;
        }
        // The game leaves this to whatever it draws there.
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        return true;
    }

    /** Whether the pictures of water, fire and the like stand still. */
    public static boolean still() {
        return !moving;
    }

    /** The game shows flames in front of eyes that burn. Kestrel has real ones. */
    public static boolean burns() {
        if (!drawing || !flames) {
            return false;
        }
        burning = Plugins.flames();
        return true;
    }

    /** Kestrel adds its own fog. */
    public static void fog() {
        clear = false;
        if (drawing) {
            GlStateManager.disableFog();
        } else if (!World.fog || clearWater) {
            MinecraftClient client = MinecraftClient.getInstance();
            Entity eye = client.getCameraEntity();
            if (client.world == null || eye instanceof LivingEntity
                    && ((LivingEntity) eye).hasStatusEffect(StatusEffect.BLINDNESS)) {
                return;
            }
            Material in = Camera.getSubmergedBlock(client.world, eye, part).getMaterial();
            if (in == Material.WATER && clearWater) {
                GlStateManager.fogDensity(0.01f);
            } else if (in != Material.WATER && in != Material.LAVA && !World.fog) {
                GlStateManager.disableFog();
                clear = true;
            }
        }
    }

    /** The game collects the sections of each layer first. Kestrel has them already. */
    public static boolean layers(Object layer) {
        if (!plain || layer == RenderLayer.TRANSLUCENT) {
            return false;
        }
        net.minecraft.client.render.DiffuseLighting.disable();
        return layer(layer);
    }

    /** Solid blocks only leave their depth, so they still hide what is behind them. */
    public static boolean layer(Object layer) {
        if (plain) {
            // One call draws all solid ones, so the others have nothing left to do.
            if (layer == RenderLayer.SOLID) {
                flat(false);
            } else if (layer == RenderLayer.TRANSLUCENT) {
                flat(true);
            }
            return true;
        }
        if (!drawing) {
            return false;
        }
        if (layer == RenderLayer.TRANSLUCENT) {
            return true;
        }
        GlStateManager.colorMask(false, false, false, false);
        return false;
    }

    private static Field fogField;
    private static Field[] fogFields;
    private static Field pixelsField;
    private static final Field[] FOG = new Field[4];
    private static final int FOG_KINDS = 3;

    /** The game's things have a picture of their own on the card already. */
    private static void flat(boolean water) {
        MinecraftClient client = MinecraftClient.getInstance();
        try {
            if (!water) {
                visible(client);
                send();
                fog(client);
                Between.stop();
                look(client, client.getCameraEntity(), part);
                Between.keep(Between.SOLID);
            } else {
                Between.stop();
                water();
                Between.keep(Between.CLOSE);
            }
        } catch (Throwable problem) {
            Hooks.stop(problem);
        }
    }

    /** Draw the blocks as the game's camera sees them now. */
    static void look(MinecraftClient client, Entity eye, float part) throws IllegalAccessException {
        ByteBuffer b = Native.begin();
        b.putInt(client.width).putInt(client.height);
        for (int i = 0; i < 32; i++) {
            b.putFloat((i < 16 ? PROJECTION : VIEW).get(i % 16));
        }
        double[] at = at(eye, part);
        for (double n : at) {
            b.putInt((int) Math.floor(n));
        }
        for (double n : at) {
            b.putFloat((float) (n - Math.floor(n)));
        }
        b.putInt(0);
        for (float n : HAZE) {
            b.putFloat(n);
        }
        if (grounded) {
            b.putInt(pictures[0]).putInt(pictures[1]);
        } else {
            b.asIntBuffer().put((int[]) pixelsField.get(client.gameRenderer));
        }
        clears = Native.flat(false) != 0;
    }

    /** Whether any water, ice or the like is in the picture. */
    private static boolean clears;

    /** Draw it over what is there. */
    static void water() {
        if (clears) {
            Native.begin();
            Native.flat(true);
        }
    }

    /** The game's fog as it told OpenGL: color and kind, then start, end, density and how it is measured. */
    private static final float[] HAZE = new float[8];

    private static void fog(MinecraftClient client) throws ReflectiveOperationException {
        Object fog = fogField.get(null);
        if (FOG[0] == null) {
            String[] names = {"b", "c", "d", "e"}; // mode, density, start, end
            for (int i = 0; i < 4; i++) {
                FOG[i] = fog.getClass().getDeclaredField(names[i]);
                FOG[i].setAccessible(true);
            }
        }
        for (int i = 0; i < 3; i++) {
            HAZE[i] = fogFields[i].getFloat(client.gameRenderer);
        }
        int mode = FOG[0].getInt(fog);
        HAZE[3] = clear || mode == GL11.GL_LINEAR ? 1 : mode == GL11.GL_EXP ? 2 : FOG_KINDS;
        HAZE[4] = clear ? 1e8f : FOG[2].getFloat(fog);
        HAZE[5] = clear ? 2e8f : FOG[3].getFloat(fog);
        HAZE[6] = clear ? 0 : FOG[1].getFloat(fog);
        HAZE[7] = !clear && GLContext.getCapabilities().GL_NV_fog_distance ? 1 : 0;
    }

    /** Where `Crowd` finds the way back from the camera to the world, the light from two sides, and the fog. */
    static void crowd(int back, int first, int second, int fog, int range) {
        Matrix4f view = new Matrix4f();
        VIEW.clear();
        view.load(VIEW);
        VIEW.clear();
        for (int i = 0; i < 2; i++) {
            // DiffuseLighting.enableNormally
            float side = i == 0 ? 0.2f : -0.2f, long_ = (float) Math.sqrt(1.53);
            Vector4f to = Matrix4f.transform(view, new Vector4f(side / long_, 1 / long_, (i == 0 ? -0.7f : 0.7f) / long_, 0), null);
            GL20.glUniform3f(i == 0 ? first : second, to.x, to.y, to.z);
        }
        view.invert();
        FloatBuffer numbers = BufferUtils.createFloatBuffer(16);
        view.store(numbers);
        numbers.flip();
        GL20.glUniformMatrix4(back, false, numbers);
        GL20.glUniform4f(fog, HAZE[0], HAZE[1], HAZE[2], HAZE[3]);
        GL20.glUniform4f(range, HAZE[4], HAZE[5], HAZE[6], HAZE[7]);
    }

    /** Kestrel has this mesh, so the game doesn't need to give it to OpenGL too. */
    public static boolean had(Object made) {
        if (!open || !flatly || !flat) {
            return false;
        }
        ((BufferBuilder) made).reset();
        return true;
    }

    /** Where the game draws from. */
    static double[] at(Entity eye, float part) {
        return new double[] {
            eye.prevTickX + (eye.x - eye.prevTickX) * part,
            eye.prevTickY + (eye.y - eye.prevTickY) * part,
            eye.prevTickZ + (eye.z - eye.prevTickZ) * part,
        };
    }

    public static void layered() {
        if (drawing) {
            GlStateManager.colorMask(true, true, true, true);
        }
    }

    /**
     * While the game draws for Kestrel its things get no light of their own,
     * because Kestrel lights them. The hand is drawn later and needs it back.
     */
    private static void relight(boolean plain) {
        try {
            Object map = lightField.get(MinecraftClient.getInstance().gameRenderer);
            // Another picture takes the place of the game's own. Changing that one
            // twice a frame would wait for the graphics driver each time.
            if (plain) {
                if (none == null) {
                    none = new NativeImageBackedTexture(16, 16);
                    int[] pixels = none.getPixels();
                    for (int i = 0; i < pixels.length; i++) {
                        // Things that light themselves are marked, since Kestrel
                        // can't see the light they were drawn with.
                        pixels[i] = i % 16 == 15 ? GLOWING : -1;
                    }
                    none.upload();
                }
                if (light < 0) {
                    light = ((NativeImageBackedTexture) map).getGlId();
                }
                nameField.setInt(map, none.getGlId());
            } else if (light >= 0) {
                nameField.setInt(map, light);
                light = -1;
            }
        } catch (IllegalAccessException impossible) {
            throw new IllegalStateException(impossible);
        }
    }

    /**
     * How opaque a solid thing is says what it is made of. `game.wgsl` knows
     * the same numbers.
     */
    private static final int GLOWING = 251 << 24 | 0xffffff;
    private static final float IRON = 244 / 255f;
    private static final float GOLD = 241 / 255f;
    private static final float DIAMOND = 238 / 255f;
    private static float metal = 1;

    /** Armor of this material is drawn next. */
    public static void worn(Object material) {
        switch ((ArmorItem.Material) material) {
            case CHAIN:
            case IRON:
                metal = IRON;
                break;
            case GOLD:
                metal = GOLD;
                break;
            case DIAMOND:
                metal = DIAMOND;
                break;
            default:
                metal = 1;
        }
    }

    public static void armor(float r, float g, float b, float a) {
        GlStateManager.color(r, g, b, drawing ? a * metal : a);
    }

    /**
     * Mushrooms on a mooshroom. Smaller copies of their picture for far away have
     * half transparent rims, which would not count as solid things.
     */
    public static void mushrooms(int face) {
        GlStateManager.cullFace(face);
        Texture blocks = MinecraftClient.getInstance().getTextureManager()
                .getTexture(SpriteAtlasTexture.BLOCK_ATLAS_TEX);
        if (face == GL11.GL_FRONT) {
            plainMushrooms = drawing;
            if (drawing) {
                blocks.pushFilter(false, false);
            }
        } else if (plainMushrooms) {
            plainMushrooms = false;
            blocks.pop();
        }
    }

    private static boolean plainMushrooms;

    /** The shimmer of enchanted armor must not hide what it is made of. */
    public static void glint(boolean start) {
        if (again) {
            Native.hand(start ? 2 : 3);
        } else if (drawing) {
            GlStateManager.colorMask(true, true, true, !start);
        }
    }

    /** Burning ends of torches that are items: where they are, then where they point. */
    private static final int TORCHES = 32;
    private static final float[] ENDS = new float[TORCHES * 6];
    private static int ends;
    /** What is being drawn: 0 the world, 1 its shadows, 2 the hand. */
    private static int stage;
    private static final FloatBuffer MODEL = BufferUtils.createFloatBuffer(16);

    /** The hand is being drawn once more, to know what it is made of. */
    private static boolean again;
    /** Whether the look needs to know that. */
    private static boolean parts;

    /** The game is about to draw the hand. */
    public static void arm(Object holder, float part) {
        if (!drawing || stage != 2 || again || !parts || !hand) {
            return;
        }
        again = true;
        GlStateManager.pushMatrix();
        try {
            Native.hand(1);
            try {
                ((HeldItemRenderer) holder).renderArmHoldingItem(part);
            } finally {
                Native.hand(0);
            }
        } catch (Throwable problem) {
            Hooks.stop(problem);
        } finally {
            GlStateManager.popMatrix();
            again = false;
        }
    }

    /** The game draws an item with the matrix that is set now. */
    public static void item(Object stack) {
        if (!drawing || stage == 1 || again || ends >= TORCHES || stack == null
                || ((ItemStack) stack).getItem() != Item.fromBlock(Blocks.TORCH)) {
            return;
        }
        GL11.glGetFloat(GL11.GL_MODELVIEW_MATRIX, MODEL);
        int at = ends++ * 6;
        for (int row = 0; row < 3; row++) {
            // The wood ends in the middle of the item's picture.
            ENDS[at + row] = (MODEL.get(row) + MODEL.get(4 + row) + MODEL.get(8 + row)) / 2 + MODEL.get(12 + row);
            ENDS[at + 3 + row] = MODEL.get(4 + row);
        }
    }

    /** Fires around creatures: place seen from the player's feet, and size. */
    private static final int FIRES = 128;
    private static final float[] BURNING = new float[FIRES * 4];
    private static int fires;

    /** A creature burns here. Answers whether Kestrel draws that instead of the game. */
    public static boolean burns(Object creature, double x, double y, double z) {
        if (!drawing || !Particles.on || stage == 2) {
            return false;
        }
        Entity each = (Entity) creature;
        // One fire is about a third as wide as it is tall. Wide creatures take a few.
        float size = Math.min(each.width * 4.2f, each.height * 1.5f);
        boolean wide = each.width * 4.2f > size * 1.3f;
        for (int i = 0; stage == 0 && i < (wide ? 5 : 1) && fires < FIRES; i++) {
            float side = i == 0 ? 0 : each.width * 0.36f;
            int at = fires++ * 4;
            BURNING[at] = (float) x + (i % 2 == 0 ? side : -side);
            BURNING[at + 1] = (float) y + size * 0.24f;
            BURNING[at + 2] = (float) z + (i < 3 ? side : -side);
            BURNING[at + 3] = size;
        }
        return true;
    }

    /** Tell where they are, seen from the player's feet or from the hand's eye, and start over. */
    private static void ends(ByteBuffer b, boolean world) {
        b.putInt(ends);
        for (int i = 0; i < ends * 6; i += 3) {
            for (int axis = 0; axis < 3; axis++) {
                float sum = world ? 0 : ENDS[i + axis];
                for (int row = 0; world && row < 3; row++) {
                    sum += VIEW.get(axis * 4 + row) * (ENDS[i + row] - (i % 6 == 0 ? VIEW.get(12 + row) : 0));
                }
                b.putFloat(sum);
            }
        }
        ends = 0;
    }

    /** Eyes that shine in the dark keep their mark. */
    public static void eyes(int from, int to) {
        if (drawing && from == GL11.GL_ONE && to == GL11.GL_ONE) {
            GlStateManager.blendFuncSeparate(from, to, GL11.GL_SRC_ALPHA, GL11.GL_ONE_MINUS_SRC_ALPHA);
        } else {
            GlStateManager.blendFunc(from, to);
        }
    }

    /**
     * The shell of a slime. What is seen through it stays solid, so Kestrel lights
     * slimes like everything else.
     */
    public static void shell(int from, int to) {
        if (drawing) {
            GlStateManager.blendFuncSeparate(from, to, GL11.GL_ONE, GL11.GL_ONE_MINUS_SRC_ALPHA);
        } else {
            GlStateManager.blendFunc(from, to);
        }
    }

    /** Walking moves the camera as much as the look wants. */
    public static void bob(boolean start) {
        Entity eye = MinecraftClient.getInstance().getCameraEntity();
        // The hand keeps its own steps.
        float wanted = (ours() ? bobbing : 1) * (inHand ? 1 : Plugins.get(Extras.bob, 1));
        if (!(eye instanceof PlayerEntity) || (start ? wanted == 1 : !bobbed)) {
            return;
        }
        PlayerEntity p = (PlayerEntity) eye;
        bobbed = start;
        if (start) {
            steps[0] = p.strideDistance;
            steps[1] = p.prevStrideDistance;
            steps[2] = p.field_6752;
            steps[3] = p.field_6753;
        }
        float amount = start ? wanted : 1;
        p.strideDistance = steps[0] * amount;
        p.prevStrideDistance = steps[1] * amount;
        p.field_6752 = steps[2] * amount;
        p.field_6753 = steps[3] * amount;
    }

    /** Only the hand asks without the player's own setting. */
    public static float fov(float fov, boolean own) {
        return ours() && !own ? Math.min(fov * handFov / 70, 170) : own ? fov / Plugins.zoom() : fov;
    }

    /** Whether the look hides the hand. */
    public static boolean handless() {
        return ours() && !hand || Free.handless();
    }

    /** The camera is the way the player set it in Kestrel. */
    private static boolean ours() {
        return drawing || plain;
    }

    /** The game is about to move its camera behind or in front of the player. */
    public static void place(float part) {
        MinecraftClient client = MinecraftClient.getInstance();
        int view = client.options.perspective;
        if (!ours() && !moved) {
            return;
        }
        try {
            float back = 4;
            if (ours() && view > 0) {
                Entity eye = client.getCameraEntity();
                double yaw = Math.toRadians(eye.prevYaw + (eye.yaw - eye.prevYaw) * part);
                double pitch = Math.toRadians(eye.prevPitch + (eye.pitch - eye.prevPitch) * part);
                double turn = view == 2 ? -1 : 1;
                // Back along the view, and to its right.
                double x = turn * (Math.sin(yaw) * Math.cos(pitch) * distance - Math.cos(yaw) * shoulder);
                double y = turn * Math.sin(pitch) * distance;
                double z = turn * (-Math.cos(yaw) * Math.cos(pitch) * distance - Math.sin(yaw) * shoulder);
                double free = free(client.world, new Vec3d(
                        eye.prevX + (eye.x - eye.prevX) * part,
                        eye.prevY + (eye.y - eye.prevY) * part + eye.getEyeHeight(),
                        eye.prevZ + (eye.z - eye.prevZ) * part), x, y, z);
                back = (float) (distance * free);
                Eye.move((float) (-shoulder * free), 0, 0);
            }
            for (Field f : distanceFields) {
                f.setFloat(client.gameRenderer, back);
            }
            moved = ours();
        } catch (Throwable problem) {
            Hooks.stop(problem);
        }
    }

    /** How much of the way, from 0 to 1, has no block in it. */
    private static double free(ClientWorld world, Vec3d from, double x, double y, double z) {
        double length = Math.sqrt(x * x + y * y + z * z);
        double free = 1;
        for (int i = 0; i < 8; i++) {
            // Look around the path as well, so a wall's corner can't cut into view.
            double a = from.x + ((i & 1) * 2 - 1) * 0.1;
            double b = from.y + ((i >> 1 & 1) * 2 - 1) * 0.1;
            double c = from.z + ((i >> 2) * 2 - 1) * 0.1;
            Vec3d start = new Vec3d(a, b, c);
            BlockHitResult hit = Fixes.behind(world, start, new Vec3d(a + x, b + y, c + z));
            if (hit != null) {
                free = Math.min(free, start.distanceTo(hit.pos) / length);
            }
        }
        return free;
    }

    /** The game drew everything but the hand. What follows goes in a layer of its own. */
    public static void keep(float part) {
        if (!drawing) {
            Between.hand();
            return;
        }
        MinecraftClient client = MinecraftClient.getInstance();
        try {
            Entity eye = client.getCameraEntity();
            ByteBuffer b = Native.begin();
            b.putInt(client.width).putInt(client.height);
            for (FloatBuffer matrix : new FloatBuffer[] {PROJECTION, VIEW}) {
                for (int i = 0; i < 16; i++) {
                    b.putFloat(matrix.get(i));
                }
            }
            double[] at = at(eye, part);
            for (double n : at) {
                b.putInt((int) Math.floor(n));
            }
            for (double n : at) {
                b.putFloat((float) (n - Math.floor(n)));
            }
            b.putFloat(client.world.getSkyAngle(part));
            Block around = Camera.getSubmergedBlock(client.world, eye, part);
            Material inside = around.getMaterial();
            // Spectators can be inside of solid blocks and see through all of them.
            b.putInt(inside == Material.WATER ? 1 : inside == Material.LAVA ? 2 : around.hasTransparency() ? 3 : 0);
            b.putFloat(client.world.getRainGradient(part));
            b.putInt(client.world.dimension.getType());
            b.putFloat(blind(client, eye)).putFloat(Plugins.seeing(nightSight(eye, part)));
            cracks(client, b);
            Native.text(held(client, eye));
            b.putInt(rain ? 1 : 0);
            lights(client, eye, part, b);
            b.putFloat(client.world.getThunderGradient(part));
            bolts(client, b);
            Particles.tell(client, eye, b);
            ends(b, true);
            b.putInt(fires);
            for (int i = 0; i < fires * 4; i++) {
                b.putFloat(BURNING[i]);
            }
            fires = 0;
            stage = 1;
            // Clearing depth only works while it can be written.
            GlStateManager.depthMask(true);
            if (Native.keep() > 0) {
                Speed.mark(Speed.SHADOWS);
                try {
                    shadows(client, eye, part, Native.block());
                } finally {
                    Native.leave();
                    Speed.mark(Speed.GAME);
                }
            }
            GlStateManager.clearColor(0, 0, 0, 0);
            GL11.glClear(GL11.GL_COLOR_BUFFER_BIT);
            stage = 2;
        } catch (Throwable problem) {
            Hooks.stop(problem);
        }
    }

    /** How the game's lens shapes the hand. Asking OpenGL for it would wait for the driver. */
    private static final float[] LENS = new float[4];

    /** The game sets the lens for the hand. */
    public static void lens(float fov, float aspect, float near, float far) {
        inHand = true;
        org.lwjgl.util.glu.Project.gluPerspective(fov, aspect, near, far);
        double wide = 1 / Math.tan(Math.toRadians(fov / 2));
        LENS[0] = (float) (wide / aspect);
        LENS[1] = (float) wide;
        LENS[2] = (near + far) / (near - far);
        LENS[3] = 2 * near * far / (near - far);
    }

    /** The hand is drawn too, so Kestrel can put everything together. */
    public static void finish() {
        Between.drawn();
        if (!drawing) {
            return;
        }
        drawing = false;
        relight(false);
        MinecraftClient.getInstance().getEntityRenderManager().setRenderShadows(true);
        try {
            ByteBuffer b = Native.begin();
            for (float n : LENS) {
                b.putFloat(n);
            }
            b.putFloat(burning);
            ends(b, false);
            Native.world();
        } catch (Throwable problem) {
            Hooks.stop(problem);
        }
    }

    /** Warm biomes stay dry and cold ones get snow, which the game draws itself. */
    private static boolean rainy(ClientWorld world, Entity eye) {
        BlockPos at = new BlockPos(eye);
        Biome biome = world.getBiome(at);
        return biome.getRainfall() > 0 && biome.getTemperature(at) >= 0.15f;
    }

    /** Whether Kestrel draws the rain, so the game should not. */
    public static boolean rained() {
        return drawing && rain || !weather;
    }

    /** Rain on the ground. Kestrel shows it as rings and shine. */
    public static void splash(Object world, Object type, double x, double y, double z,
            double a, double b, double c, int[] more) {
        boolean hidden = wanted && rain && type == ParticleType.WATER_DROP;
        // A few of them still splash, if drops look real.
        if (!hidden || Particles.on && ++splashes % 4 == 0) {
            ((ClientWorld) world).addParticle((ParticleType) type, x, y, z, a, b, c, more);
        }
    }

    /**
     * Blocks that a piston pushes or that fall belong to no section. Kestrel
     * gets their shapes anew for each picture, so they look like all others.
     */
    private static void moving(MinecraftClient client, Entity eye, float part) {
        if (moves) {
            room(4);
            feed.putInt(9);
            moves = false;
        }
        int[] corner = {(int) Math.floor(eye.x) >> 4, Math.max(0, Math.min(15, (int) eye.y >> 4)),
            (int) Math.floor(eye.z) >> 4};
        for (BlockEntity each : client.world.blockEntities) {
            if (!(each instanceof PistonBlockEntity)) {
                continue;
            }
            PistonBlockEntity piston = (PistonBlockEntity) each;
            BlockPos at = piston.getPos();
            BlockState state = piston.getPushedBlock();
            Block block = state.getBlock();
            float way = piston.getAmountExtended(part);
            if (block.getMaterial() == Material.AIR || way >= 1 || far(eye, at.getX(), at.getY(), at.getZ()) > 128 * 128) {
                continue;
            }
            double x = piston.getRenderOffsetX(part);
            double y = piston.getRenderOffsetY(part);
            double z = piston.getRenderOffsetZ(part);
            if (block == Blocks.PISTON_HEAD && way < 0.5f) {
                carry(client, corner, state.with(PistonHeadBlock.SHORT, true), at, x, y, z, true);
            } else if (piston.isSource() && !piston.isExtending()) {
                PistonHeadBlock.PistonHeadType kind = block == Blocks.STICKY_PISTON
                        ? PistonHeadBlock.PistonHeadType.STICKY : PistonHeadBlock.PistonHeadType.DEFAULT;
                carry(client, corner, Blocks.PISTON_HEAD.getDefaultState()
                        .with(PistonHeadBlock.TYPE, kind)
                        .with(PistonHeadBlock.FACING, state.get(PistonBlock.DIRECTION))
                        .with(PistonHeadBlock.SHORT, way >= 0.5f), at, x, y, z, true);
                carry(client, corner, state.with(PistonBlock.EXTENDED, true), at, 0, 0, 0, true);
            } else {
                carry(client, corner, state, at, x, y, z, false);
            }
        }
        for (Entity each : client.world.loadedEntities) {
            if (!(each instanceof FallingBlockEntity) || each.squaredDistanceTo(eye) > 128 * 128) {
                continue;
            }
            BlockState state = ((FallingBlockEntity) each).getBlockState();
            BlockPos at = new BlockPos(each);
            // The block may still be in its old place.
            if (state == null || state.getBlock().getBlockType() != 3 || state == client.world.getBlockState(at)) {
                continue;
            }
            carry(client, corner, state, at,
                    each.prevTickX + (each.x - each.prevTickX) * part - 0.5 - at.getX(),
                    each.prevTickY + (each.y - each.prevTickY) * part - at.getY(),
                    each.prevTickZ + (each.z - each.prevTickZ) * part - 0.5 - at.getZ(), false);
        }
        if (!moves) {
            return;
        }
        send();
        for (int i = 0; i < 4; i++) {
            BufferBuilder corners = MOVING[i];
            if (corners == null || corners.getVertexCount() == 0) {
                continue;
            }
            corners.offset(0, 0, 0);
            corners.end();
            Native.mesh(corner[0], corner[1], corner[2], 4 + i, corners.getByteBuffer(),
                    corners.getVertexCount() * corners.getFormat().getVertexSize());
            corners.reset();
        }
    }

    private static double far(Entity eye, double x, double y, double z) {
        return eye.squaredDistanceTo(x, y, z);
    }

    private static void carry(MinecraftClient client, int[] corner, BlockState state, BlockPos at,
            double x, double y, double z, boolean cull) {
        if (state.getBlock().getBlockType() != 3) {
            return;
        }
        int layer = state.getBlock().getRenderLayerType().ordinal();
        BufferBuilder to = MOVING[layer];
        if (to == null) {
            to = MOVING[layer] = new BufferBuilder(1 << 16);
        }
        if (to.getVertexCount() == 0) {
            to.begin(GL11.GL_QUADS, VertexFormats.BLOCK);
        }
        to.offset(x - corner[0] * 16, y - corner[1] * 16, z - corner[2] * 16);
        BlockRenderManager all = client.getBlockRenderManager();
        all.getModelRenderer().render(client.world, all.getModel(state, client.world, at), state, at, to, cull);
        moves = true;
    }

    /** Lightning by its number: when it struck, in nanoseconds. */
    private static final Map<Integer, Long> STRUCK = new LinkedHashMap<Integer, Long>();
    private static final Map<Integer, double[]> WHERE = new LinkedHashMap<Integer, double[]>();

    /** The game forgets a bolt after a few ticks. Its light takes a little longer to fade. */
    private static void bolts(MinecraftClient client, ByteBuffer b) {
        long now = System.nanoTime();
        for (Object each : client.world.entities) {
            if (each instanceof LightningBoltEntity) {
                Entity bolt = (Entity) each;
                if (!STRUCK.containsKey(bolt.getEntityId())) {
                    STRUCK.put(bolt.getEntityId(), now);
                    WHERE.put(bolt.getEntityId(), new double[] {bolt.x, bolt.y, bolt.z});
                }
            }
        }
        // The game may keep the entity for longer than its light lasts here.
        for (Integer id : new java.util.ArrayList<Integer>(STRUCK.keySet())) {
            if (now - STRUCK.get(id) > 5000000000L) {
                STRUCK.remove(id);
                WHERE.remove(id);
            }
        }
        java.util.List<Integer> shown = new java.util.ArrayList<Integer>();
        for (Integer id : STRUCK.keySet()) {
            if (now - STRUCK.get(id) < 1200000000L && shown.size() < 8) {
                shown.add(id);
            }
        }
        b.putInt(shown.size());
        for (Integer id : shown) {
            double[] at = WHERE.get(id);
            for (double n : at) {
                b.putInt((int) Math.floor(n));
            }
            for (double n : at) {
                b.putFloat((float) (n - Math.floor(n)));
            }
            b.putFloat((now - STRUCK.get(id)) / 1e9f).putInt(id * 7919 + 13);
        }
    }

    /** Creatures and other things that light up what is around them, nearest first. */
    private static void lights(MinecraftClient client, Entity eye, float part, ByteBuffer b) {
        lightCount = 0;
        for (Entity each : client.world.loadedEntities) {
            double away = each.squaredDistanceTo(eye);
            if (away > 64 * 64 || each.isInvisible()) {
                continue;
            }
            float middle = each.height / 2;
            // Reach, then color.
            if (each instanceof BlazeEntity) {
                shine(each, part, away, middle, false, 13, 5, 2.6f, 0.7f);
            } else if (each instanceof MagmaCubeEntity) {
                float size = each.width;
                shine(each, part, away, middle, false, 5 + 2 * size, 1.4f * size, 0.45f * size, 0.08f * size);
            } else if (each instanceof FireballEntity || each instanceof SmallFireballEntity || each.isOnFire()) {
                shine(each, part, away, middle, false, 11, 4, 1.7f, 0.4f);
            } else if (each instanceof EndCrystalEntity) {
                shine(each, part, away, 1, false, 12, 3, 1.2f, 2.8f);
            } else if (each instanceof EndermanEntity) {
                shine(each, part, away, 2.55f, true, 8, 1.5f, 0.45f, 2.2f);
            } else if (each instanceof SpiderEntity) {
                shine(each, part, away, each.height * 0.6f, true, 7, 2.2f, 0.12f, 0.08f);
            } else if (each instanceof EnderDragonEntity) {
                shine(each, part, away, middle, false, 16, 2.4f, 0.8f, 3);
            } else if (each instanceof ExperienceOrbEntity) {
                shine(each, part, away, middle, false, 3, 0.25f, 0.5f, 0.05f);
            } else if (carried && each instanceof ItemEntity) {
                float[] l = glow(((ItemEntity) each).getItemStack());
                if (l != null) {
                    shine(each, part, away, 0.4f, false, l[0], l[1], l[2], l[3]);
                }
            }
            if (carried && each instanceof LivingEntity) {
                float[] l = glow(((LivingEntity) each).getStackInHand());
                if (l != null) {
                    boolean own = each == eye && client.options.perspective == 0;
                    double[] at = place(each, part, own ? each.getEyeHeight() - 0.2f : each.height * 0.65f);
                    // Nearer than the hand looks, or the light would end up behind a
                    // wall that the player stands at.
                    double ahead = own ? 0.15 : 0.45;
                    double aside = own ? 0.2 : 0.4;
                    double yaw = Math.toRadians(each.prevYaw + (each.yaw - each.prevYaw) * part);
                    at[0] -= Math.sin(yaw) * ahead + Math.cos(yaw) * aside;
                    at[2] += Math.cos(yaw) * ahead - Math.sin(yaw) * aside;
                    add(at, new double[3], away, l[0], l[1], l[2], l[3]);
                }
            }
        }
        b.putInt(lightCount);
        for (int i = 0; i < lightCount; i++) {
            float[] l = lights[i];
            for (int k = 0; k < 3; k++) {
                b.putInt((int) l[k]);
            }
            for (int k = 3; k < 13; k++) {
                b.putFloat(l[k]);
            }
        }
    }

    /** How far an item lights up its surroundings, and its color, or null. */
    private static float[] glow(ItemStack stack) {
        if (stack == null) {
            return null;
        }
        Item item = stack.getItem();
        if (item == Items.LAVA_BUCKET) {
            return new float[] {14, 8, 3, 0.6f};
        }
        if (item == Items.BLAZE_ROD) {
            return new float[] {8, 3, 1.5f, 0.4f};
        }
        if (item == Items.NETHER_STAR) {
            return new float[] {9, 2, 2.3f, 2.6f};
        }
        Block block = Block.getBlockFromItem(item);
        if (block == null || block == Blocks.AIR) {
            return null;
        }
        if (block == Blocks.TORCH) {
            return new float[] {15, 6.5f, 3.7f, 1.45f};
        }
        if (block == Blocks.REDSTONE_TORCH) {
            return new float[] {8, 4, 0.4f, 0.2f};
        }
        if (block == Blocks.SEA_LANTERN || block == Blocks.BEACON) {
            return new float[] {15, 5, 7, 7.4f};
        }
        // Brown mushrooms and the like glow too faintly to light up a room.
        int level = block.getLightLevel();
        return level < 7 ? null : new float[] {level, level * 0.55f, level * 0.36f, level * 0.16f};
    }

    /** A point this far above somebody's feet, as they are drawn now. */
    private static double[] place(Entity from, float part, float up) {
        return new double[] {
            from.prevTickX + (from.x - from.prevTickX) * part,
            from.prevTickY + (from.y - from.prevTickY) * part + up,
            from.prevTickZ + (from.z - from.prevTickZ) * part,
        };
    }

    private static void shine(Entity from, float part, double away, float up, boolean eyes,
            float reach, float red, float green, float blue) {
        double[] at = place(from, part, up);
        double[] toward = {0, 0, 0};
        if (eyes) {
            LivingEntity head = (LivingEntity) from;
            double yaw = Math.toRadians(head.prevHeadYaw + (head.headYaw - head.prevHeadYaw) * part);
            double pitch = Math.toRadians(from.prevPitch + (from.pitch - from.prevPitch) * part);
            toward[0] = -Math.sin(yaw) * Math.cos(pitch);
            toward[1] = -Math.sin(pitch);
            toward[2] = Math.cos(yaw) * Math.cos(pitch);
            // A spider's eyes are farther out than an enderman's.
            double out = from instanceof SpiderEntity ? from.width * 0.7 : 0.3;
            for (int i = 0; i < 3; i++) {
                at[i] += toward[i] * out;
            }
        }
        add(at, toward, away, reach, red, green, blue);
    }

    private static void add(double[] at, double[] toward, double away, float reach, float red, float green, float blue) {
        if (lightCount == LIGHTS && away >= lightsFar[LIGHTS - 1]) {
            return;
        }
        float[] made = new float[13];
        for (int i = 0; i < 3; i++) {
            made[i] = (float) Math.floor(at[i]);
            made[3 + i] = (float) (at[i] - Math.floor(at[i]));
            made[10 + i] = (float) toward[i];
        }
        made[6] = reach;
        made[7] = red;
        made[8] = green;
        made[9] = blue;
        int place = Math.min(lightCount, LIGHTS - 1);
        for (; place > 0 && lightsFar[place - 1] > away; place--) {
            lights[place] = lights[place - 1];
            lightsFar[place] = lightsFar[place - 1];
        }
        lights[place] = made;
        lightsFar[place] = away;
        lightCount = Math.min(lightCount + 1, LIGHTS);
    }

    private static float blind(MinecraftClient client, Entity eye) {
        if (!(eye instanceof LivingEntity)
                || !((LivingEntity) eye).hasStatusEffect(StatusEffect.BLINDNESS)) {
            return 0;
        }
        // Sight comes back over the last second.
        int left = ((LivingEntity) eye).getEffectInstance(StatusEffect.BLINDNESS).getDuration();
        float far = client.options.viewDistance * 16;
        return left < 20 ? 5 + (far - 5) * (1 - left / 20f) : 5;
    }

    private static float nightSight(Entity eye, float part) {
        if (!(eye instanceof LivingEntity)
                || !((LivingEntity) eye).hasStatusEffect(StatusEffect.NIGHTVISION)) {
            return 0;
        }
        // It flickers before it ends.
        int left = ((LivingEntity) eye).getEffectInstance(StatusEffect.NIGHTVISION).getDuration();
        return left > 200 ? 1 : 0.7f + (float) Math.sin((left - part) * Math.PI * 0.2) * 0.3f;
    }

    /** The picture of what the player holds, to know how it shines. */
    private static String held(MinecraftClient client, Entity eye) {
        ItemStack stack = eye instanceof PlayerEntity ? ((PlayerEntity) eye).getMainHandStack() : null;
        if (stack == null) {
            return "";
        }
        BakedModel model = client.getItemRenderer().getModels().getModel(stack);
        Sprite sprite = model == null ? null : model.getParticleSprite();
        return sprite == null ? "" : sprite.getName();
    }

    /** Whether the game draws blocks itself, or cracks in them. */
    static boolean sharpens() {
        try {
            return !plain || !((Map<?, ?>) cracksField.get(MinecraftClient.getInstance().worldRenderer)).isEmpty();
        } catch (IllegalAccessException problem) {
            return true;
        }
    }

    private static void cracks(MinecraftClient client, ByteBuffer b) throws IllegalAccessException {
        int start = b.position();
        int count = 0;
        b.putInt(0);
        for (Object each : ((Map<?, ?>) cracksField.get(client.worldRenderer)).values()) {
            BlockBreakingInfo info = (BlockBreakingInfo) each;
            if (count < 8 && info.getStage() >= 0 && info.getStage() < 10) {
                BlockPos at = info.getPos();
                b.putInt(at.getX()).putInt(at.getY()).putInt(at.getZ()).putInt(info.getStage());
                count++;
            }
        }
        b.putInt(start, count);
    }

    /** Draw creatures, chests and the like again, the way the sun sees them. */
    private static void shadows(MinecraftClient client, Entity eye, float part, ByteBuffer matrix) {
        SUN.clear();
        for (int i = 0; i < 16; i++) {
            SUN.put(matrix.getFloat());
        }
        SUN.flip();
        EntityRenderDispatcher all = client.getEntityRenderManager();
        boolean hud = client.options.hudHidden;
        boolean boxes = all.getRenderHitboxes();
        GL11.glMatrixMode(GL11.GL_PROJECTION);
        GL11.glPushMatrix();
        GL11.glLoadMatrix(SUN);
        GL11.glMatrixMode(GL11.GL_MODELVIEW);
        GL11.glPushMatrix();
        GL11.glLoadIdentity();
        GlStateManager.enableDepthTest();
        GlStateManager.enableAlphaTest();
        GlStateManager.disableBlend();
        client.gameRenderer.enableLightmap();
        GlStateManager.enablePolyOffset();
        GlStateManager.polygonOffset(1.5f, 4);
        try {
            // Names over heads must not cast shadows.
            client.options.hudHidden = true;
            Still.on = false;
            all.setRenderHitboxes(false);
            double far = range * range;
            for (Entity each : client.world.loadedEntities) {
                if (!each.isInvisible() && each.squaredDistanceTo(eye) < far) {
                    all.renderEntity(each, part);
                }
            }
            for (BlockEntity each : client.world.blockEntities) {
                if (each instanceof BeaconBlockEntity || each instanceof EndPortalBlockEntity) {
                    continue;
                }
                BlockPos at = each.getPos();
                if (eye.squaredDistanceTo(at.getX(), at.getY(), at.getZ()) < far) {
                    BlockEntityRenderDispatcher.INSTANCE.renderEntity(each, part, -1);
                }
            }
        } finally {
            client.options.hudHidden = hud;
            Still.on = true;
            all.setRenderHitboxes(boxes);
            GlStateManager.polygonOffset(0, 0);
            GlStateManager.disablePolyOffset();
            client.gameRenderer.disableLightmap();
            GL11.glMatrixMode(GL11.GL_PROJECTION);
            GL11.glPopMatrix();
            GL11.glMatrixMode(GL11.GL_MODELVIEW);
            GL11.glPopMatrix();
            GlStateManager.depthMask(true);
            GlStateManager.color(1, 1, 1, 1);
        }
    }

    /** The game finished a mesh of blocks. */
    public static void mesh(Object layer, Object made, Object where) {
        if (!open || Thread.currentThread() != thread) {
            return;
        }
        MinecraftClient client = MinecraftClient.getInstance();
        if (client.world == null) {
            return;
        }
        try {
            follow(client);
            send();
            BufferBuilder corners = (BufferBuilder) made;
            BlockPos at = ((BuiltChunk) where).getPos();
            Native.mesh(at.getX() >> 4, at.getY() >> 4, at.getZ() >> 4, ((RenderLayer) layer).ordinal(),
                    corners.getByteBuffer(), corners.getVertexCount() * corners.getFormat().getVertexSize());
        } catch (Throwable problem) {
            Hooks.stop(problem);
        }
    }

    /** Blocks or light changed between two corners. */
    public static void changed(int x, int y, int z, int x2, int y2, int z2) {
        if (!open) {
            return;
        }
        for (int i = Math.max(0, (x >> 4) - west); i <= Math.min(WIDE - 1, (x2 >> 4) - west); i++) {
            for (int k = Math.max(0, (z >> 4) - north); k <= Math.min(WIDE - 1, (z2 >> 4) - north); k++) {
                for (int j = Math.max(0, y >> 4); j <= Math.min(15, y2 >> 4); j++) {
                    stale[(k * WIDE + i) * 16 + j] = true;
                }
            }
        }
    }

    /** The sheet of block pictures with its smaller copies, just as the card has it. */
    private static void sheet(MinecraftClient client) {
        frames.clear();
        feed.clear();
        grounded = Native.ground();
        if (grounded) {
            return;
        }
        client.getTextureManager().bindTexture(SpriteAtlasTexture.BLOCK_ATLAS_TEX);
        int wide = GL11.glGetTexLevelParameteri(GL11.GL_TEXTURE_2D, 0, GL11.GL_TEXTURE_WIDTH);
        int tall = GL11.glGetTexLevelParameteri(GL11.GL_TEXTURE_2D, 0, GL11.GL_TEXTURE_HEIGHT);
        int levels = GL11.glGetTexParameteri(GL11.GL_TEXTURE_2D, GL12.GL_TEXTURE_MAX_LEVEL) + 1;
        levels = Math.max(1, Math.min(levels, client.options.mipmapLevels + 1));
        int size = 0;
        for (int i = 0; i < levels; i++) {
            size += (wide >> i) * (tall >> i) * 4;
        }
        ByteBuffer pixels = BufferUtils.createByteBuffer(size);
        GL11.glPixelStorei(GL11.GL_PACK_ALIGNMENT, 4);
        for (int i = 0; i < levels; i++) {
            GL11.glGetTexImage(GL11.GL_TEXTURE_2D, i, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, pixels);
            pixels.position(pixels.position() + (wide >> i) * (tall >> i) * 4);
        }
        pixels.clear();
        ByteBuffer about = ByteBuffer.allocateDirect(4096).order(ByteOrder.nativeOrder());
        about.putInt(wide).putInt(tall).putInt(levels);
        Native.atlas(about, pixels);
    }

    /** What the game just wrote to its sheet. */
    private static void write(Sprite sprite, int[][] levels) {
        int bytes = 0;
        int count = 0;
        for (int[] level : levels) {
            if (level.length > 0) {
                bytes += level.length * 4;
                count++;
            }
        }
        if (bytes > feed.capacity() / 2) {
            return;
        }
        room(bytes + 32);
        feed.putInt(11).putInt(sprite.getX()).putInt(sprite.getY())
                .putInt(sprite.getWidth()).putInt(sprite.getHeight()).putInt(count);
        for (int i = 0; i < count; i++) {
            feed.asIntBuffer().put(levels[i]);
            feed.position(feed.position() + levels[i].length * 4);
        }
    }

    /** An animated block picture may have moved on. */
    public static void sprite(Object which, int frame, Object about) {
        Sprite sprite = (Sprite) which;
        if (open && flatly) {
            if (grounded) {
                return;
            }
            moved(sprite, frame, (AnimationMetadata) about);
            return;
        }
        Integer old = open ? frames.get(sprite) : null;
        if (old == null) {
            return;
        }
        int now = ((AnimationMetadata) about).getIndex(frame);
        if (now == old || now < 0 || now >= sprite.getSize()) {
            return;
        }
        frames.put(sprite, now);
        int[] pixels = sprite.method_5831(now)[0];
        int wide = sprite.getWidth();
        int tall = sprite.getHeight();
        if (pixels.length != wide * tall || pixels.length * 4 > feed.capacity() / 2) {
            return;
        }
        try {
            room(pixels.length * 4 + 2048);
            feed.putInt(3);
            Native.text(feed, sprite.getName());
            feed.putInt(wide).putInt(tall);
            feed.asIntBuffer().put(pixels);
            feed.position(feed.position() + pixels.length * 4);
        } catch (Throwable problem) {
            Hooks.stop(problem);
        }
    }

    private static void moved(Sprite sprite, int frame, AnimationMetadata about) {
        try {
            int now = about.getIndex(frame);
            Integer old = frames.get(sprite);
            int[][] between = about.shouldInterpolate() ? (int[][]) betweenField.get(sprite) : null;
            if (between != null) {
                write(sprite, between);
            } else if ((old == null || old != now) && now >= 0 && now < sprite.getSize()) {
                write(sprite, sprite.method_5831(now));
            }
            frames.put(sprite, now);
        } catch (Throwable problem) {
            Hooks.stop(problem);
        }
    }

    private static Field betweenField;
    private static float part;

    private static void room(int bytes) {
        if (feed.remaining() < bytes + 4) {
            send();
        }
    }

    private static void send() {
        if (feed.position() > 0) {
            feed.putInt(0);
            Native.feed(feed);
            feed.clear();
        }
    }

    /** Pass on the sheet of block pictures, as the game has it now. */
    private static void pictures(MinecraftClient client) throws IllegalAccessException {
        SpriteAtlasTexture atlas = client.getSpriteAtlasTexture();
        Map<String, Sprite> all = new LinkedHashMap<String, Sprite>();
        for (Field f : SpriteAtlasTexture.class.getDeclaredFields()) {
            if (f.getType() == Map.class && !Modifier.isStatic(f.getModifiers())) {
                f.setAccessible(true);
                for (Object name : ((Map<?, ?>) f.get(atlas)).keySet()) {
                    Sprite sprite = atlas.getSprite((String) name);
                    if (!sprite.getName().startsWith(Wares.SHEET)) {
                        all.put(sprite.getName(), sprite);
                    }
                }
            }
        }
        client.getTextureManager().bindTexture(SpriteAtlasTexture.BLOCK_ATLAS_TEX);
        int wide = GL11.glGetTexLevelParameteri(GL11.GL_TEXTURE_2D, 0, GL11.GL_TEXTURE_WIDTH);
        int tall = GL11.glGetTexLevelParameteri(GL11.GL_TEXTURE_2D, 0, GL11.GL_TEXTURE_HEIGHT);
        if ((long) wide * tall > 1 << 28) {
            throw new IllegalStateException("This resource pack is too large for Kestrel's looks.");
        }
        ByteBuffer pixels = BufferUtils.createByteBuffer(wide * tall * 4);
        GL11.glPixelStorei(GL11.GL_PACK_ALIGNMENT, 4);
        GL11.glGetTexImage(GL11.GL_TEXTURE_2D, 0, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, pixels);

        ByteBuffer about = ByteBuffer.allocateDirect(4096 + all.size() * 1100).order(ByteOrder.nativeOrder());
        for (int id = 0; id < 256; id++) {
            Block block = Block.getById(id);
            if (block == null || id == 0) {
                about.putInt(0x666666);
                continue;
            }
            boolean solid = block.isFullCube() && block.hasTransparency() || block instanceof LeavesBlock;
            int color = block.getMaterialColor(block.getDefaultState()).color;
            about.putInt((solid ? 1 << 24 : 0) | (color == 0 ? 0x666666 : color));
        }
        about.putInt(wide).putInt(tall).putInt(all.size());
        frames.clear();
        for (Sprite s : all.values()) {
            Native.text(about, s.getName());
            about.putInt(s.getX()).putInt(s.getY()).putInt(s.getWidth()).putInt(s.getHeight());
            if (s.getSize() > 1) {
                frames.put(s, -1);
            }
        }
        feed.clear();
        Native.atlas(about, pixels);
        for (Sprite s : all.values()) {
            if (s.getName().contains("blocks/") || s.getName().contains("items/")) {
                map(client, s, "_n", 0);
                map(client, s, "_s", 1);
            }
        }
    }

    /** Resource packs can say how each pixel leans and shines, in pictures next to the usual one. */
    private static void map(MinecraftClient client, Sprite sprite, String end, int kind) {
        Identifier usual = new Identifier(sprite.getName());
        Identifier where = new Identifier(usual.getNamespace(), "textures/" + usual.getPath() + end + ".png");
        BufferedImage picture;
        try {
            InputStream file = client.getResourceManager().getResource(where).getInputStream();
            try {
                picture = ImageIO.read(file);
            } finally {
                file.close();
            }
        } catch (IOException missing) {
            return;
        }
        if (picture == null) {
            return;
        }
        // Only the first moment of moving pictures counts.
        int edge = Math.min(picture.getWidth(), picture.getHeight());
        if (edge > 2048) {
            return;
        }
        ByteBuffer b = ByteBuffer.allocateDirect(edge * edge * 4 + 2048).order(ByteOrder.nativeOrder());
        b.putInt(8);
        Native.text(b, sprite.getName());
        b.putInt(kind).putInt(edge).putInt(edge);
        b.asIntBuffer().put(picture.getRGB(0, 0, edge, edge, null, 0, edge));
        b.position(b.position() + edge * edge * 4);
        b.putInt(0);
        Native.feed(b);
    }

    /** Start over when the game does, for example after a change of view distance. */
    private static void follow(MinecraftClient client) throws IllegalAccessException {
        BuiltChunkStorage now = storage(client);
        if (now != storage) {
            storage = now;
            int count = now == null ? 0 : now.chunks.length;
            built = new ChunkAssemblyHelper[count];
            places = new long[count];
            things = new boolean[count];
            told = null;
            later = 0;
            Arrays.fill(places, Long.MIN_VALUE);
            room(4);
            feed.putInt(6);
        }
        if (client.world != world) {
            world = client.world;
            Arrays.fill(known, null);
            Arrays.fill(stale, true);
        }
    }

    private static void changes(MinecraftClient client, Entity eye) throws IllegalAccessException {
        unseen(client, eye, meshes(client));
        ground(client, eye);
        send();
    }

    /** Pass on which sections the game has built, moved or emptied. */
    private static BuiltChunk[] meshes(MinecraftClient client) throws IllegalAccessException {
        follow(client);
        BuiltChunk[] chunks = storage == null ? new BuiltChunk[0] : storage.chunks;
        for (int i = 0; i < chunks.length; i++) {
            section(chunks[i], i);
        }
        return chunks;
    }

    /** The same for what the player sees now. The rest only holds memory, so it takes turns. */
    private static void visible(MinecraftClient client) throws IllegalAccessException {
        follow(client);
        if (storage == null) {
            return;
        }
        BuiltChunk[] chunks = storage.chunks;
        // There are thousands, and between two frames nothing happens to most of them.
        if (told != Terrain.found || Terrain.fresh) {
            Terrain.fresh = false;
            busy.clear();
            for (int n = 0; n < Terrain.count; n++) {
                int i = Terrain.queue[n];
                section(chunks[i], i);
                if (things[i]) {
                    busy.set(i);
                }
            }
        }
        for (int n = Math.min(chunks.length, 256); n > 0; n--) {
            later = (later + 1) % chunks.length;
            if (section(chunks[later], later)) {
                Terrain.fresh = true;
            }
        }
        if (told != Terrain.found) {
            told = Terrain.found;
            room(8 + Terrain.count * 8);
            feed.putInt(12).putInt(Terrain.count);
            for (int n = 0; n < Terrain.count; n++) {
                BlockPos pos = chunks[Terrain.queue[n]].getPos();
                feed.putInt(pos.getX() & ~15 | pos.getY() >> 4).putInt(pos.getZ() >> 4);
            }
        }
    }

    /** Answers whether it changed. */
    private static boolean section(BuiltChunk chunk, int i) {
        BlockPos pos = chunk.getPos();
        long place = pos == null ? Long.MIN_VALUE : pos.asLong();
        if (place != places[i]) {
            if (places[i] != Long.MIN_VALUE) {
                BlockPos old = BlockPos.fromLong(places[i]);
                room(16);
                feed.putInt(4).putInt(old.getX() >> 4).putInt(old.getY() >> 4).putInt(old.getZ() >> 4);
            }
            places[i] = place;
            built[i] = null;
        }
        ChunkAssemblyHelper now = chunk.field_11070;
        if (now == built[i]) {
            return false;
        }
        built[i] = now;
        things[i] = !now.getBlockEntities().isEmpty();
        if (now == ChunkAssemblyHelper.UNSUPPORTED || pos == null) {
            return true;
        }
        int used = 0;
        for (RenderLayer layer : LAYERS) {
            used |= now.method_10149(layer) ? 0 : 1 << layer.ordinal();
        }
        room(44);
        feed.putInt(5).putInt(pos.getX() >> 4).putInt(pos.getY() >> 4).putInt(pos.getZ() >> 4).putInt(used);
        if (plain) {
            return true;
        }
        // Which sides can be seen from each other through it, six bits for each side.
        long through = 0;
        for (Direction from : SIDES) {
            for (Direction to : SIDES) {
                if (now.isVisibleThrough(from, to)) {
                    through |= 1L << from.getId() * 6 + to.getId();
                }
            }
        }
        feed.putInt(10).putInt(pos.getX() >> 4).putInt(pos.getY() >> 4).putInt(pos.getZ() >> 4)
                .putInt((int) through).putInt((int) (through >>> 32));
        return true;
    }

    /**
     * The game only builds what has been in view. Blocks above or behind the player still throw
     * shadows and show up in reflections, so the nearest ones join the queue, a few each frame.
     */
    @SuppressWarnings("unchecked")
    private static void unseen(MinecraftClient client, Entity eye, BuiltChunk[] chunks)
            throws IllegalAccessException {
        Set<BuiltChunk> waiting = (Set<BuiltChunk>) waitingField.get(client.worldRenderer);
        for (int n = waiting.size(); n < 4; n++) {
            BuiltChunk best = null;
            double least = 96 * 96;
            for (BuiltChunk chunk : chunks) {
                BlockPos pos = chunk.getPos();
                if (pos == null || !chunk.method_10173()) { // needsRebuild
                    continue;
                }
                double x = pos.getX() + 8 - eye.x;
                double y = pos.getY() + 8 - eye.y;
                double z = pos.getZ() + 8 - eye.z;
                double far = x * x + y * y + z * z;
                if (far >= least || pos.getY() < 0 || pos.getY() > 255 || waiting.contains(chunk)) {
                    continue;
                }
                Chunk column = client.world.getChunk(pos.getX() >> 4, pos.getZ() >> 4);
                if (!column.isEmpty() && column.getBlockStorage()[pos.getY() >> 4] != null) {
                    best = chunk;
                    least = far;
                }
            }
            if (best == null) {
                return;
            }
            waiting.add(best);
        }
    }

    /** Keep the blocks and light around the player up to date, a little each frame. */
    private static void ground(MinecraftClient client, Entity eye) {
        int x = ((int) Math.floor(eye.x) >> 4) - WIDE / 2;
        int z = ((int) Math.floor(eye.z) >> 4) - WIDE / 2;
        if (Math.abs(x - west) > 1 || Math.abs(z - north) > 1) {
            Chunk[] old = known.clone();
            boolean[] was = stale.clone();
            Arrays.fill(known, null);
            Arrays.fill(stale, true);
            for (int k = 0; k < WIDE; k++) {
                for (int i = 0; i < WIDE; i++) {
                    int a = i + x - west;
                    int b = k + z - north;
                    if (a >= 0 && a < WIDE && b >= 0 && b < WIDE) {
                        known[k * WIDE + i] = old[b * WIDE + a];
                        System.arraycopy(was, (b * WIDE + a) * 16, stale, (k * WIDE + i) * 16, 16);
                    }
                }
            }
            west = x;
            north = z;
        }
        room(12);
        feed.putInt(7).putInt(west).putInt(north);
        int left = 96;
        for (int n = 0; n < WIDE * WIDE && left > 0; n++) {
            // Nearest columns first.
            int slot = ORDER[n];
            Chunk chunk = client.world.getChunk(west + slot % WIDE, north + slot / WIDE);
            if (chunk.isEmpty()) {
                chunk = null;
            }
            if (chunk != known[slot]) {
                known[slot] = chunk;
                Arrays.fill(stale, slot * 16, slot * 16 + 16, true);
            }
            for (int y = 0; y < 16; y++) {
                if (stale[slot * 16 + y]) {
                    stale[slot * 16 + y] = false;
                    left -= section(chunk, west + slot % WIDE, y, north + slot / WIDE);
                }
            }
        }
    }

    private static final byte[] DARK = new byte[2048];
    private static final int[] ORDER = order();

    private static int[] order() {
        Integer[] all = new Integer[WIDE * WIDE];
        for (int i = 0; i < all.length; i++) {
            all[i] = i;
        }
        Arrays.sort(all, new java.util.Comparator<Integer>() {
            private int far(int slot) {
                int x = slot % WIDE * 2 - WIDE;
                int z = slot / WIDE * 2 - WIDE;
                return x * x + z * z;
            }

            @Override
            public int compare(Integer a, Integer b) {
                return far(a) - far(b);
            }
        });
        int[] out = new int[all.length];
        for (int i = 0; i < out.length; i++) {
            out[i] = all[i];
        }
        return out;
    }

    /** Returns how much work this was. */
    private static int section(Chunk chunk, int x, int y, int z) {
        room(SECTION);
        ChunkSection part = chunk == null ? null : chunk.getBlockStorage()[y];
        boolean sky = MinecraftClient.getInstance().world.dimension.getType() == 0;
        if (part == null) {
            feed.putInt(2).putInt(x).putInt(y).putInt(z).putInt(sky ? 15 : 0);
            return 1;
        }
        feed.putInt(1).putInt(x).putInt(y).putInt(z);
        char[] states = part.getBlockStates();
        feed.asCharBuffer().put(states);
        feed.position(feed.position() + states.length * 2);
        feed.put(part.getBlockLight().getValue());
        // The Nether and End keep no sky light.
        feed.put(part.getSkyLight() == null ? DARK : part.getSkyLight().getValue());
        return 2;
    }
}
