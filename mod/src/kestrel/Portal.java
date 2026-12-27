// SPDX-License-Identifier: GPL-3.0-only
package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import java.nio.ByteBuffer;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.ConfirmScreen;
import net.minecraft.client.gui.screen.ConnectScreen;
import net.minecraft.client.gui.screen.DisconnectedScreen;
import net.minecraft.client.gui.screen.DownloadingTerrainScreen;
import net.minecraft.client.gui.screen.ProgressScreen;
import net.minecraft.client.texture.Sprite;
import net.minecraft.client.texture.SpriteAtlasTexture;
import net.minecraft.client.util.Window;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL12;

/**
 * A Nether portal over the whole window, for ways that no flight can show: to a
 * server, and between the worlds of one. A hub looks different every time, so
 * the menu can't promise what comes next. It is made of the resource pack's own
 * portal and only drawn, so the game goes on below it. A trip to a server or
 * from one belongs to it from beginning to end, and the kestrel stays away.
 */
final class Portal {
    private static final int TUNNEL = 5;
    private static final int ACROSS = 24;
    private static final int DOWN = 14;
    /** It stays no longer than this once the player could play. */
    private static final double LONGEST = 1.2;
    /** Servers often send a player on right away. It doesn't open in between. */
    private static final double SETTLE = 0.6;
    /** The menu waits no longer than this for its place after a server. */
    private static final double RETURN = 4;

    /** How much of the window it covers, from 0 to 1, and whether that grows. */
    private static double level;
    private static boolean closing;
    private static double speed = 1;
    /** What to do once it covers everything. */
    private static Runnable then;
    /** The menu flies below it and says when to open it again. */
    private static boolean flight;
    private static long last;
    private static double clock;
    private static double ready;
    /** The last picture of a world that is already gone, while the portal grows over it. */
    private static int old;
    private static int wide;
    private static int high;
    private static boolean kept;
    /** The menu's last picture, over the world it leads to until that is built. From 1 to 0. */
    private static double held;
    /** The world is there, so that picture is over it. */
    private static boolean over;

    private Portal() {}

    static boolean on() {
        return level > 0 || closing;
    }

    /** Nobody can see through it. */
    static boolean covers() {
        return closing && level >= 1;
    }

    /** It is on its way over something, or stays there. */
    static boolean closing() {
        return closing;
    }

    /** On the way somewhere, so nothing else can start. */
    static boolean busy() {
        return closing && !flight;
    }

    static double level() {
        return level;
    }

    private static void close(double seconds) {
        if (!on()) {
            last = System.nanoTime();
        }
        closing = true;
        speed = 1 / seconds;
        ready = 0;
    }

    /** Close over the menu, and then do something. It opens by itself once there is a world, or none. */
    static void enter(Runnable next) {
        flight = false;
        then = next;
        close(1.5);
    }

    /** Close, if it isn't on its way already, and open again once the player is there. */
    static void shut() {
        if (!closing) {
            then = null;
            close(0.4);
        }
    }

    /** Close over a flight of the menu. */
    static void fly() {
        flight = true;
        close(0.8);
    }

    /** The menu's flight has somewhere to land. */
    static void land() {
        if (flight) {
            open();
        }
    }

    private static void open() {
        flight = false;
        then = null;
        closing = false;
        speed = 1 / 1.1;
        Way.arrive();
    }

    /** The world changes now. What the game drew last stays below until nobody can see it. */
    static void change(MinecraftClient client) {
        if (flight || closing || client.width < 1 || client.height < 1) {
            return;
        }
        client.getFramebuffer().bind(false);
        copy(client);
        client.getFramebuffer().unbind();
        held = 0;
        kept = true;
        close(0.4);
    }

    /** Remember the menu's place as it is now, for the world that opens. */
    static void hold(MinecraftClient client) {
        copy(client);
        held = 1;
        over = false;
    }

    /** The menu's place is gone. */
    static void lay() {
        over = held > 0;
    }

    static boolean over() {
        return held > 0 && over;
    }

    private static void copy(MinecraftClient client) {
        if (old == 0) {
            old = GL11.glGenTextures();
        }
        GlStateManager.bindTexture(old);
        if (wide != client.width || high != client.height) {
            wide = client.width;
            high = client.height;
            GL11.glTexImage2D(GL11.GL_TEXTURE_2D, 0, GL11.GL_RGB8, wide, high, 0, GL11.GL_RGB, GL11.GL_UNSIGNED_BYTE,
                    (ByteBuffer) null);
            for (int edge : new int[] {GL11.GL_TEXTURE_WRAP_S, GL11.GL_TEXTURE_WRAP_T}) {
                GL11.glTexParameteri(GL11.GL_TEXTURE_2D, edge, GL12.GL_CLAMP_TO_EDGE);
            }
            GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MIN_FILTER, GL11.GL_LINEAR);
            GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MAG_FILTER, GL11.GL_LINEAR);
        }
        GL11.glCopyTexSubImage2D(GL11.GL_TEXTURE_2D, 0, 0, 0, 0, 0, wide, high);
        GlStateManager.bindTexture(0);
    }

    static void drop() {
        level = held = 0;
        closing = flight = kept = false;
        then = null;
    }

    /** The player leaves a server. The menu shows another place than they were in, so it comes through here. */
    static void leave(MinecraftClient client) {
        change(client);
        if (closing && !flight) {
            speed = 1 / 0.7;
        }
    }

    /** Whether the player is where they were going, or nowhere. */
    private static boolean arrived(MinecraftClient client, double dt) {
        if (flight || client.currentScreen instanceof ConnectScreen
                || client.currentScreen instanceof DownloadingTerrainScreen
                || client.currentScreen instanceof ProgressScreen
                || client.world != null && client.currentScreen instanceof ConfirmScreen) {
            // The last two are a server's own pack.
            ready = 0;
            return false;
        }
        ready += dt;
        if (client.world == null) {
            return ready > 0.3 && !Stage.coming(client) || ready > RETURN;
        }
        if (ready < (client.isIntegratedServerRunning() ? 0.3 : SETTLE)) {
            return false;
        }
        // Something waits for an answer.
        return client.currentScreen != null || ready > LONGEST || Stage.built(client);
    }

    /** Runs with every picture, below the menu and above everything else. */
    static void draw(MinecraftClient client) {
        if (over()) {
            long now = System.nanoTime();
            if (Way.opening()) {
                last = now;
            }
            held -= Math.min(0.05, (now - last) / 1e9) / 0.4;
            last = now;
            if (held > 0) {
                begin(client);
                picture(client, held * held * (3 - 2 * held));
                end();
            }
        } else if (!Way.opening()) {
            held = 0;
        }
        if (!on()) {
            return;
        }
        if (kept && client.currentScreen instanceof DisconnectedScreen) {
            // That screen has a light of its own.
            drop();
            return;
        }
        long now = System.nanoTime();
        double dt = Math.min(0.05, (now - last) / 1e9);
        last = now;
        clock += dt;
        level = Math.max(0, Math.min(1, level + (closing ? dt : -dt) * speed));
        boolean shut = closing && level >= 1;
        if (shut) {
            kept = false;
            if (then != null) {
                Runnable next = then;
                then = null;
                ready = 0;
                next.run();
            } else if (arrived(client, dt)) {
                open();
            }
        }
        if (level > 0) {
            tunnel(client);
        }
    }

    /** How much of a point is covered. It closes from the edges in, and opens from the middle out. */
    static double cover(double level, double far) {
        double part = Math.max(0, Math.min(1, level * 1.7 - 0.7 * (1 - Math.min(1, far))));
        return part * part * (3 - 2 * part);
    }

    private static void color(double x, double y, double w, double h, double r, double g, double b, double strength) {
        double a = (x - w / 2) / (w / 2);
        double c = (y - h / 2) / (h / 2);
        double far = Math.sqrt((a * a + c * c) / 2);
        // The far end of the tunnel is dark.
        double light = 0.18 + 0.82 * Math.min(1, far * 1.25);
        GL11.glColor4d(r * light, g * light, b * light, strength * cover(level, far));
    }

    private static void begin(MinecraftClient client) {
        client.gameRenderer.setupHudMatrixMode();
        GlStateManager.disableDepthTest();
        GlStateManager.disableAlphaTest();
        GlStateManager.disableLighting();
        GlStateManager.disableFog();
        GlStateManager.disableCull();
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(770, 771, 1, 771);
        GlStateManager.shadeModel(GL11.GL_SMOOTH);
    }

    private static void end() {
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        GlStateManager.shadeModel(GL11.GL_FLAT);
        // The game remembers colors that it set itself.
        GlStateManager.color(0, 0, 0, 0);
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.enableAlphaTest();
        GlStateManager.enableCull();
    }

    /** What is in the texture, over the whole window. */
    private static void picture(MinecraftClient client, double strength) {
        Window window = new Window(client);
        GlStateManager.enableTexture();
        GlStateManager.bindTexture(old);
        GL11.glColor4d(1, 1, 1, strength);
        GL11.glBegin(GL11.GL_QUADS);
        for (int[] c : new int[][] {{0, 0}, {1, 0}, {1, 1}, {0, 1}}) {
            GL11.glTexCoord2f(c[0], c[1]);
            GL11.glVertex2d(c[0] * window.getScaledWidth(), (1 - c[1]) * window.getScaledHeight());
        }
        GL11.glEnd();
    }

    private static void tunnel(MinecraftClient client) {
        Window window = new Window(client);
        double w = window.getScaledWidth();
        double h = window.getScaledHeight();
        begin(client);
        if (kept) {
            picture(client, 1);
        }
        GlStateManager.disableTexture();
        GL11.glBegin(GL11.GL_QUADS);
        for (int i = 0; i < ACROSS * DOWN; i++) {
            for (int[] c : new int[][] {{0, 0}, {0, 1}, {1, 1}, {1, 0}}) {
                double x = (i % ACROSS + c[0]) * w / ACROSS;
                double y = (i / ACROSS + c[1]) * h / DOWN;
                color(x, y, w, h, 0.13, 0.03, 0.25, 1);
                GL11.glVertex2d(x, y);
            }
        }
        GL11.glEnd();
        GlStateManager.enableTexture();
        client.getTextureManager().bindTexture(SpriteAtlasTexture.BLOCK_ATLAS_TEX);
        Sprite portal = client.getSpriteAtlasTexture().getSprite("minecraft:blocks/portal");
        // Light adds up, so nearer rings glow over the ones behind them.
        GlStateManager.blendFuncSeparate(770, 1, 0, 1);
        double across = Math.sqrt(w * w + h * h) / 2;
        for (int i = 0; i < TUNNEL; i++) {
            // With reduced motion it stands still.
            double way = ((Stage.calm() ? 0 : clock * 0.17) + i / (double) TUNNEL) % 1;
            double size = h * 0.13 * Math.pow(2, way * 4);
            double turn = i * 0.61 + (Stage.calm() ? 0 : clock * 0.16 * (i % 2 == 0 ? 1 : -1));
            double strength = Math.sin(Math.PI * way) * 0.34;
            double cos = Math.cos(turn);
            double sin = Math.sin(turn);
            int many = (int) Math.ceil(across / size);
            GL11.glBegin(GL11.GL_QUADS);
            for (int a = -many; a < many; a++) {
                for (int b = -many; b < many; b++) {
                    for (int[] c : new int[][] {{0, 0}, {0, 1}, {1, 1}, {1, 0}}) {
                        double u = (a + c[0]) * size;
                        double v = (b + c[1]) * size;
                        double x = w / 2 + u * cos - v * sin;
                        double y = h / 2 + u * sin + v * cos;
                        color(x, y, w, h, 0.9, 0.7, 1, strength);
                        // A little inside, so that its neighbors on the sheet stay out.
                        GL11.glTexCoord2f(portal.getFrameU(0.02 + c[0] * 15.96), portal.getFrameV(0.02 + c[1] * 15.96));
                        GL11.glVertex2d(x, y);
                    }
                }
            }
            GL11.glEnd();
        }
        end();
    }
}
