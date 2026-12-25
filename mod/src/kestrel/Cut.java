package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import java.nio.charset.StandardCharsets;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.WorldRenderer;
import net.minecraft.entity.Entity;
import net.minecraft.network.packet.c2s.play.CustomPayloadC2SPacket;
import net.minecraft.network.packet.s2c.play.CustomPayloadS2CPacket;
import net.minecraft.util.PacketByteBuf;
import net.minecraft.util.math.Box;
import org.lwjgl.opengl.GL11;

/**
 * The outline of what the player selected with WorldEdit. A server with WorldEdit
 * tells it to clients that ask on the channel WECUI. Without the plugin nothing is asked.
 */
public final class Cut {
    private static final String CHANNEL = "WECUI";
    static int color;
    private static Object seen;
    private static boolean asked;
    /** The lowest and highest corner. NaN until the server said it. */
    private static final double[] low = new double[3];
    private static final double[] high = new double[3];
    private static final double[] middle = new double[3];

    static {
        clear();
    }

    private Cut() {}

    private static void clear() {
        java.util.Arrays.fill(low, Double.NaN);
        java.util.Arrays.fill(high, Double.NaN);
    }

    /** Tell the server once that this client can show it. */
    static void tick(MinecraftClient client) {
        Object server = client.getNetworkHandler();
        if (server != seen) {
            seen = server;
            asked = false;
            clear();
        }
        if (!Plugins.on(color) || server == null || asked || client.isInSingleplayer()) {
            return;
        }
        asked = true;
        send(client, "REGISTER", CHANNEL);
        send(client, CHANNEL, "v|3");
    }

    private static void send(MinecraftClient client, String channel, String text) {
        client.getNetworkHandler().sendPacket(new CustomPayloadC2SPacket(channel,
                new PacketByteBuf(Unpooled.wrappedBuffer(text.getBytes(StandardCharsets.UTF_8)))));
    }

    /** The server sent something for a channel. */
    public static void heard(Object packet) {
        CustomPayloadS2CPacket p = (CustomPayloadS2CPacket) packet;
        if (CHANNEL.equals(p.getChannel()) && MinecraftClient.getInstance().isOnThread()) {
            ByteBuf from = p.getPayload().duplicate();
            byte[] bytes = new byte[Math.min(from.readableBytes(), 1024)];
            from.readBytes(bytes);
            say(new String(bytes, StandardCharsets.UTF_8));
        }
    }

    /** One line of WorldEdit's protocol. Shapes other than boxes get the box around them. */
    static void say(String line) {
        String[] w = line.split("\\|");
        double[] n = new double[w.length];
        for (int i = 1; i < w.length; i++) {
            try {
                n[i] = Double.parseDouble(w[i]);
            } catch (NumberFormatException word) {
                n[i] = Double.NaN;
            }
        }
        if (w[0].equals("s")) {
            clear();
        } else if (w[0].equals("p") && w.length > 4) {
            if (n[1] == 0) {
                // The first corner of a box begins it again, and the second one follows.
                System.arraycopy(n, 2, middle, 0, 3);
                clear();
                grow(n[2], n[3], n[4]);
            } else {
                if (n[1] == 1) {
                    clear();
                    grow(middle[0], middle[1], middle[2]);
                }
                grow(n[2], n[3], n[4]);
            }
        } else if (w[0].equals("p2") && w.length > 3) {
            grow(n[2], Double.NaN, n[3]);
        } else if (w[0].equals("mm") && w.length > 2) {
            low[1] = n[1];
            high[1] = n[2];
        } else if (w[0].equals("cyl") && w.length > 5) {
            grow(n[1] - n[4], Double.NaN, n[3] - n[5]);
            grow(n[1] + n[4], Double.NaN, n[3] + n[5]);
        } else if (w[0].equals("e") && w.length > 4) {
            if (n[1] == 0) {
                System.arraycopy(n, 2, middle, 0, 3);
            } else {
                grow(middle[0] - n[2], middle[1] - n[3], middle[2] - n[4]);
                grow(middle[0] + n[2], middle[1] + n[3], middle[2] + n[4]);
            }
        }
    }

    private static void grow(double x, double y, double z) {
        double[] p = {x, y, z};
        for (int i = 0; i < 3; i++) {
            if (p[i] == p[i]) {
                low[i] = low[i] == low[i] ? Math.min(low[i], p[i]) : p[i];
                high[i] = high[i] == high[i] ? Math.max(high[i], p[i]) : p[i];
            }
        }
    }

    static void draw(float part) {
        MinecraftClient client = MinecraftClient.getInstance();
        Entity eye = client.getCameraEntity();
        double sum = low[0] + low[1] + low[2] + high[0] + high[1] + high[2];
        if (!Plugins.on(color) || eye == null || sum != sum) {
            return;
        }
        double x = eye.prevTickX + (eye.x - eye.prevTickX) * part;
        double y = eye.prevTickY + (eye.y - eye.prevTickY) * part;
        double z = eye.prevTickZ + (eye.z - eye.prevTickZ) * part;
        Box box = new Box(low[0], low[1], low[2], high[0] + 1, high[1] + 1, high[2] + 1).expand(0.01, 0.01, 0.01).offset(-x, -y, -z);
        // Black can't be told from "off", so it is counted from 1.
        int c = (int) Plugins.get(color, 1) - 1;
        GlStateManager.disableTexture();
        GlStateManager.disableLighting();
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        GlStateManager.depthMask(false);
        GlStateManager.color(1, 1, 1, 1);
        GL11.glLineWidth(2);
        // Weaker where something is in front of it.
        for (int i = 0; i < 2; i++) {
            if (i == 0) {
                GlStateManager.disableDepthTest();
            } else {
                GlStateManager.enableDepthTest();
            }
            // Straight to OpenGL, since other lines did the same and the game may think it is set already.
            GL11.glColor4f((c >> 16 & 255) / 255f, (c >> 8 & 255) / 255f, (c & 255) / 255f, i == 0 ? 0.25f : 0.9f);
            WorldRenderer.drawBox(box);
        }
        GL11.glLineWidth(1);
        GlStateManager.depthMask(true);
        GlStateManager.disableBlend();
        GlStateManager.enableTexture();
        GL11.glColor4f(1, 1, 1, 1);
    }
}
