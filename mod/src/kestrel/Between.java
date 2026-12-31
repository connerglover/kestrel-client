package kestrel;

import com.mojang.blaze3d.platform.GLX;
import com.mojang.blaze3d.platform.GlStateManager;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.reflect.Method;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawableHelper;
import net.minecraft.client.render.GameRenderer;
import net.minecraft.entity.Entity;
import org.lwjgl.opengl.Display;
import org.lwjgl.opengl.GL11;

/**
 * Frames between two pictures of the screen. The game draws everything once for each picture that the screen can show,
 * and OpenGL keeps what it was told for creatures, the sky, the hand and the HUD. When the game is faster than the
 * screen, the frames in between use that again, with a new camera and the terrain drawn from there.
 */
public final class Between {
    // What is kept, in the order it is drawn. Sparrow's own blocks, players, water and HUD come between these.
    private static final int CLEAR = 0;
    static final int SKY = 1;
    static final int THINGS = 2;
    static final int SOLID = 3;
    static final int NAMES = 4;
    static final int CLOSE = 5;
    static final int HAND = 6;
    static final int GAME_HUD = 7;
    static final int CROSS = 8;
    static final int REST = 9;
    static final int ITEMS = 10;
    private static final int WORLD = (1 << HAND + 1) - 1;
    private static final int HUD = (1 << ITEMS + 1) - (1 << GAME_HUD);
    /** Creatures move at least this often a second, even if the screen is slower. */
    private static final int LEAST = 240;

    /** For tests, which compare with and without. */
    static boolean on = true;
    static int count;

    private static int lists;
    /** Which part is being kept, or -1. */
    private static int now = -1;
    /** The parts that are there, and whether this frame keeps its own. */
    private static int kept;
    private static boolean keeps;
    private static boolean huds;
    /** The crosshair turns around what is behind it. */
    static boolean inverts;
    static boolean between;
    /** The hand is still missing in this frame. */
    private static boolean held;
    /** This frame is drawn into the window, and not into the game's picture. */
    static boolean window;

    private static long since;
    /** The HUD changes this often, in nanoseconds. That is 60 times a second, and right after each tick. */
    private static final long STAYS = 16000000;
    private static long hudSince;
    private static int hudTick;
    private static int hudSize;
    private static int used;
    private static long pace;
    // What a frame in between has to have in common with the one before.
    private static Object world;
    private static Object eye;
    private static int tick;
    private static int size;
    private static int view;
    private static double x;
    private static double y;
    private static double z;

    /** GameRenderer.setupCamera */
    private static final MethodHandle CAMERA;

    static {
        try {
            Method camera = GameRenderer.class.getDeclaredMethod("a", float.class, int.class);
            camera.setAccessible(true);
            CAMERA = MethodHandles.lookup().unreflect(camera);
        } catch (ReflectiveOperationException problem) {
            throw new IllegalStateException(problem);
        }
    }

    private Between() {}

    /** A frame starts, and the window is in use. Answers whether it can stay that way until the world is drawn. */
    static boolean first() {
        MinecraftClient client = MinecraftClient.getInstance();
        window = on && Hooks.ready && (kept & WORLD) == WORLD && suits(client, client.gameRenderer) && !Colors.on();
        return window;
    }

    /** The game is about to draw its world. Answers whether that is done already. */
    public static boolean world(Object renderer, float part) {
        boolean first = window;
        window = false;
        if (early(renderer, part, first)) {
            return true;
        }
        if (first) {
            MinecraftClient.getInstance().getFramebuffer().bind(true);
        }
        return false;
    }

    private static boolean early(Object renderer, float part, boolean first) {
        between = false;
        huds = false;
        stop();
        keeps = false;
        MinecraftClient client = MinecraftClient.getInstance();
        if (!on || !Hooks.ready || !suits(client, (GameRenderer) renderer)) {
            kept = 0;
            used = 0;
            return false;
        }
        long time = System.nanoTime();
        boolean early = time - since < pace;
        if (early && (kept & WORLD) == WORLD && same(client)) {
            try {
                if (draw(client, (GameRenderer) renderer, part, first)) {
                    between = true;
                    used++;
                    count++;
                    return true;
                }
            } catch (Throwable problem) {
                Hooks.stop(problem);
                return false;
            }
        }
        // Without a frame that comes early there is nothing to keep it for.
        keeps = early || used > 0;
        used = 0;
        kept &= HUD;
        since = time;
        pace = 1000000000L / Math.max(LEAST, Display.getDisplayMode().getFrequency());
        world = client.world;
        eye = client.getCameraEntity();
        tick = client.player.ticksAlive;
        size = client.width << 16 | client.height;
        view = client.options.perspective;
        return false;
    }

    /** Whether nothing goes on that needs every frame for itself. */
    private static boolean suits(MinecraftClient client, GameRenderer renderer) {
        return World.grounded && client.world != null && client.player != null && client.currentScreen == null
                && !client.options.anaglyph3d && !client.player.isSpectator() && renderer.getShader() == null
                && !Replay.on() && !Plugins.blurs();
    }

    private static boolean same(MinecraftClient client) {
        return world == client.world && eye == client.getCameraEntity() && tick == client.player.ticksAlive
                && size == (client.width << 16 | client.height) && view == client.options.perspective;
    }

    private static boolean draw(MinecraftClient client, GameRenderer renderer, float part, boolean first) throws Throwable {
        CAMERA.invokeExact(renderer, part, 2);
        World.camera();
        double[] at = World.at((Entity) eye, part);
        // Terrain that wasn't in the picture could be now.
        if (!Terrain.covers(9, 0.95, at)) {
            Eye.leave();
            return false;
        }
        settle(0.5f);
        if (!Colors.on()) {
            // Nothing is done to the picture before it goes to the window, so it doesn't need one of its own.
            window = true;
        }
        if (window && !first) {
            GLX.advancedBindFramebuffer(GLX.framebuffer, 0);
        }
        GL11.glPushAttrib(GL11.GL_ALL_ATTRIB_BITS);
        GL11.glCallList(lists + CLEAR);
        World.look(client, (Entity) eye, part);
        // The sky only goes where no blocks are, which is as far away as anything can be.
        GL11.glDepthRange(1, 1);
        GL11.glCallList(lists + SKY);
        GL11.glDepthRange(0, 1);
        Eye.load();
        Eye.leave();
        // Everything was placed as seen from where the camera was then.
        GL11.glTranslated(x - at[0], y - at[1], z - at[2]);
        GL11.glCallList(lists + THINGS);
        GL11.glCallList(lists + SOLID);
        Crowd.draw();
        GL11.glCallList(lists + NAMES);
        World.water();
        GL11.glCallList(lists + CLOSE);
        // The hand moves with the camera, so it is the same picture as before. It goes over the world with the HUD.
        held = Overlay.held && Overlay.ready && (kept & HUD) == HUD && !inverts && !client.options.hudHidden;
        if (!held) {
            GL11.glCallList(lists + HAND);
        }
        GL11.glPopAttrib();
        return true;
    }

    /** The game set up what it draws its world with. */
    static void start(Entity eye, float part) {
        if (!keeps) {
            return;
        }
        double[] at = World.at(eye, part);
        x = at[0];
        y = at[1];
        z = at[2];
        settle(0.5f);
        keep(CLEAR);
    }

    /** This frame is used again. */
    static boolean keeps() {
        return keeps;
    }

    /** What the game draws from here on is this part. */
    static void keep(int part) {
        stop();
        if (!keeps || part >= GAME_HUD && !huds || part > CLEAR && part < GAME_HUD && (kept & 1 << part - 1) == 0) {
            return;
        }
        if (lists == 0) {
            lists = GL11.glGenLists(ITEMS + 1);
        }
        // Only compiling is a little faster, but the game and Sparrow ask OpenGL where they are in between.
        GL11.glNewList(lists + part, GL11.GL_COMPILE_AND_EXECUTE);
        now = part;
    }

    /** Sparrow does something of its own next, or the part is over. */
    static void stop() {
        if (now >= 0) {
            GL11.glEndList();
            kept |= 1 << now;
            now = -1;
        }
    }

    /** The game draws the hand next, and that is all there is in the world. */
    static void hand() {
        if (now == CLOSE) {
            stop();
            settle(0.1f);
            keep(HAND);
        }
    }

    /** The world is done. */
    static void drawn() {
        boolean hand = now == HAND;
        stop();
        Overlay.held = false;
        if (hand && Overlay.ready) {
            Overlay.hold(size >> 16, size & 0xffff);
        }
    }

    /** The hand alone, as it was kept. */
    static void replay() {
        hud(HAND);
    }

    /** Before the terrain, where the camera is as it was at the start. */
    public static void terrain() {
        if (now == SKY) {
            keep(THINGS);
        }
    }

    /** This frame does something that OpenGL can't keep, so it isn't used again. */
    public static void spoil() {
        if (now >= 0) {
            stop();
            keeps = false;
            kept = 0;
        }
    }

    /**
     * Drawing into something else than the game's picture isn't kept. The game's own is in use already while something is
     * kept, and choosing it again would end up in the list. A frame that goes to the window doesn't use it at all.
     * Answers whether to leave that out.
     */
    public static boolean bound(Object to) {
        boolean own = to == MinecraftClient.getInstance().getFramebuffer();
        if (!own) {
            spoil();
        }
        return own && (now >= 0 || window);
    }

    /** In place of glNewList, which can't be inside of another one. */
    public static void list(int name, int how) {
        spoil();
        GL11.glNewList(name, how);
    }

    /** The crosshair may turn around what is behind it, so it is a part of its own. */
    static void cross() {
        if (now == GAME_HUD) {
            stop();
            inverts = false;
            // Black or white is chosen as often as the HUD is drawn, so copying the picture isn't a part of the list.
            Plugins.behind();
            next(CROSS);
        }
    }

    /** From the crosshair on. The game doesn't repeat what it set before, and now it could be missing. */
    static void next(int part) {
        stop();
        settle(0.1f);
        keep(part);
        MinecraftClient.getInstance().getTextureManager().bindTexture(DrawableHelper.GUI_ICONS_TEXTURE);
        GlStateManager.enableBlend();
    }

    /** GlStateManager.blendFuncSeparate and blendFunc */
    public static void blends(int from, int to) {
        if (now == CROSS && !Plugins.crosses && from == GL11.GL_SRC_ALPHA) {
            // The game does this right after its own crosshair.
            next(REST);
        }
        // Only 0, 1, and parts of what is drawn can be laid over something else later.
        if (now >= GAME_HUD && (from == GL11.GL_DST_COLOR || from == GL11.GL_ONE_MINUS_DST_COLOR
                || from == GL11.GL_DST_ALPHA || from == GL11.GL_ONE_MINUS_DST_ALPHA
                || to == GL11.GL_DST_ALPHA || to == GL11.GL_ONE_MINUS_DST_ALPHA)) {
            inverts |= now == CROSS;
            Overlay.sees |= now != CROSS;
        }
    }

    /** Everything of the HUD, as it was kept. */
    static void all(boolean cross) {
        hud(GAME_HUD);
        if (cross) {
            hud(CROSS);
        }
        settle(0.1f);
        GL11.glPushAttrib(GL11.GL_ALL_ATTRIB_BITS);
        GL11.glCallList(lists + REST);
        Native.laid();
        GL11.glCallList(lists + ITEMS);
        GL11.glPopAttrib();
    }

    private static void hud(int part) {
        settle(0.1f);
        GL11.glPushAttrib(GL11.GL_ALL_ATTRIB_BITS);
        GL11.glCallList(lists + part);
        GL11.glPopAttrib();
    }

    /** The game is about to draw its HUD. Answers whether that is done already. */
    public static boolean hud() {
        boolean stays = keeps && since - hudSince < STAYS && tick == hudTick && size == hudSize;
        if (!between && !(stays && (kept & HUD) == HUD)) {
            if (keeps) {
                huds = true;
                Overlay.ready = Overlay.sees = false;
                hudSince = since;
                hudTick = tick;
                hudSize = size;
                settle(0.1f);
                keep(GAME_HUD);
            }
            return false;
        }
        if ((kept & HUD) != HUD) {
            return false;
        }
        Plugins.ran = Speed.played = true;
        if (Overlay.ready) {
            if (inverts) {
                // shortcut: a pumpkin or a portal goes over it here, but below it in the game. Needs a second picture.
                MinecraftClient.getInstance().gameRenderer.setupHudMatrixMode();
                hud(CROSS);
            }
            settle(0.1f);
            Overlay.lay(between && held);
        } else {
            all(true);
        }
        return true;
    }

    /** Sparrow drew its HUD. That can only be used again if it doesn't depend on what is behind it. */
    static void items(boolean again) {
        if (again) {
            keep(ITEMS);
        } else if (huds) {
            huds = false;
            kept &= WORLD;
        }
    }

    /** The HUD is done. */
    static void done() {
        stop();
        if (huds && keeps && (kept & HUD) == HUD) {
            Overlay.take(size >> 16, size & 0xffff);
        }
        huds = false;
    }

    /**
     * What the game leaves out of a part depends on what was set before it. So both kinds of frames start the same, for
     * OpenGL and for what the game remembers of it.
     */
    private static void settle(float alpha) {
        GlStateManager.disableLighting();
        GlStateManager.disableLight(0);
        GlStateManager.disableLight(1);
        GlStateManager.disableColorMaterial();
        GlStateManager.colorMaterial(GL11.GL_FRONT_AND_BACK, GL11.GL_AMBIENT_AND_DIFFUSE);
        GlStateManager.enableDepthTest();
        GlStateManager.depthFunc(GL11.GL_LEQUAL);
        GlStateManager.depthMask(true);
        GlStateManager.disableBlend();
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        GlStateManager.disableFog();
        GlStateManager.fogMode(GL11.GL_LINEAR);
        GlStateManager.fogStart(0);
        GlStateManager.fogEnd(1);
        GlStateManager.fogDensity(1);
        GlStateManager.enableCull();
        GlStateManager.cullFace(GL11.GL_BACK);
        GlStateManager.disablePolyOffset();
        GlStateManager.polygonOffset(0, 0);
        GlStateManager.disableColorLogic();
        GlStateManager.disableNormalize();
        GlStateManager.disableRescaleNormal();
        GlStateManager.shadeModel(GL11.GL_FLAT);
        GlStateManager.colorMask(true, true, true, true);
        GlStateManager.clearColor(0, 0, 0, 0);
        GlStateManager.clearDepth(1);
        GlStateManager.enableAlphaTest();
        GlStateManager.alphaFunc(GL11.GL_GREATER, alpha);
        GlStateManager.activeTexture(GLX.lightmapTextureUnit);
        GlStateManager.bindTexture(World.pictures[1]);
        GlStateManager.disableTexture();
        GlStateManager.activeTexture(GLX.textureUnit);
        GlStateManager.bindTexture(World.pictures[0]);
        GlStateManager.enableTexture();
        GlStateManager.color(1, 1, 1, 1);
        // Drawing with colors changes this without the game knowing.
        GL11.glColor4f(1, 1, 1, 1);
    }
}
