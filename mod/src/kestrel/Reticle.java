// SPDX-License-Identifier: GPL-3.0-only
package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import java.awt.BasicStroke;
import java.awt.Color;
import java.awt.Graphics2D;
import java.awt.RenderingHints;
import java.awt.Shape;
import java.awt.geom.Arc2D;
import java.awt.geom.Ellipse2D;
import java.awt.geom.Line2D;
import java.awt.geom.Path2D;
import java.awt.image.BufferedImage;
import java.awt.image.DataBufferInt;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.MinecraftClient;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL13;
import org.lwjgl.opengl.GL20;

/** Round and slanted crosshairs with smooth edges. Each is a picture made for the pixels it covers. */
final class Reticle {
    /** What the player drew. The library's `sketch.rs` says how it is written. */
    static String code = "";

    /** The dark outline and the crosshair itself, kept until something about them changes. */
    private static final Reticle[] BOTH = {new Reticle(), new Reticle()};

    private String made;
    private int texture;
    private int side;

    /** How much of the window's middle a crosshair can cover, in pixels. */
    private static final int FIELD = 512;
    /**
     * Black where it is bright and white where it is dark. Both stand out as much at 0.179, but sunlit stone is
     * about that bright and would get both, so white goes up to 0.3. Each pixel goes by the eight by eight around it, so stripes switch but the grain of stone doesn't turn into specks. A red of 1 asks
     * for the other one, which the outline takes.
     */
    private static final String CONTRAST = "#version 120\n"
        + "uniform sampler2D mask, behind; uniform vec4 field; uniform float flat_;\n"
        + "void main() {\n"
        + "  float light = 0.0;\n"
        + "  for (int x = 0; x < 4; x++) for (int y = 0; y < 4; y++) {\n"
        + "    vec2 at = gl_FragCoord.xy + vec2(float(x), float(y)) * 2.0 - 3.0;\n"
        + "    light += dot(pow(texture2D(behind, (at - field.xy) / field.zw).rgb, vec3(2.2)), vec3(0.2126, 0.7152, 0.0722));\n"
        + "  }\n"
        + "  float white = light / 16.0 > 0.3 ? 0.0 : 1.0;\n"
        + "  float here = gl_Color.a * (flat_ > 0.5 ? 1.0 : texture2D(mask, gl_TexCoord[0].xy).a);\n"
        + "  gl_FragColor = vec4(vec3(abs(white - gl_Color.r)), 1.0) * here;\n"
        + "}";
    private static final String VERTEX = "#version 120\n"
        + "void main() { gl_TexCoord[0] = gl_MultiTexCoord0; gl_FrontColor = gl_Color; gl_Position = ftransform(); }";
    /** 0 before the first use, and -1 when the graphics driver doesn't take it. */
    private static int program;
    private static int behind;
    private static boolean copied;

    private Reticle() {}

    private static int left(MinecraftClient client) {
        return (client.width - Math.min(FIELD, client.width)) / 2;
    }

    private static int low(MinecraftClient client) {
        return (client.height - Math.min(FIELD, client.height)) / 2;
    }

    /** Remember what is behind the crosshair. */
    static void copy(MinecraftClient client) {
        int wide = Math.min(FIELD, client.width);
        int high = Math.min(FIELD, client.height);
        GlStateManager.activeTexture(GL13.GL_TEXTURE1);
        if (behind == 0) {
            behind = GL11.glGenTextures();
            GlStateManager.bindTexture(behind);
            GL11.glTexImage2D(GL11.GL_TEXTURE_2D, 0, GL11.GL_RGB8, FIELD, FIELD, 0, GL11.GL_RGB, GL11.GL_UNSIGNED_BYTE,
                    (ByteBuffer) null);
            GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MIN_FILTER, GL11.GL_LINEAR);
            GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MAG_FILTER, GL11.GL_LINEAR);
        }
        GlStateManager.bindTexture(behind);
        GL11.glCopyTexSubImage2D(GL11.GL_TEXTURE_2D, 0, 0, 0, left(client), low(client), wide, high);
        GlStateManager.activeTexture(GL13.GL_TEXTURE0);
        copied = true;
    }

    /** From here on, everything is black or white by what is behind it. Returns whether that works here. */
    static boolean contrast(MinecraftClient client) {
        if (program == 0) {
            program = Colors.make(VERTEX, CONTRAST, "a crosshair in black or white");
        }
        if (program < 0) {
            return false;
        }
        if (!copied) {
            copy(client);
        }
        copied = false;
        GlStateManager.activeTexture(GL13.GL_TEXTURE1);
        GlStateManager.bindTexture(behind);
        GlStateManager.activeTexture(GL13.GL_TEXTURE0);
        GL20.glUseProgram(program);
        GL20.glUniform1i(GL20.glGetUniformLocation(program, "mask"), 0);
        GL20.glUniform1i(GL20.glGetUniformLocation(program, "behind"), 1);
        GL20.glUniform4f(GL20.glGetUniformLocation(program, "field"), left(client), low(client), FIELD, FIELD);
        return true;
    }

    /** Whether what comes next has straight edges, and so no picture of its own. */
    static void flat(boolean flat) {
        GL20.glUniform1f(GL20.glGetUniformLocation(program, "flat_"), flat ? 1 : 0);
    }

    static void plain() {
        GL20.glUseProgram(0);
        GlStateManager.activeTexture(GL13.GL_TEXTURE1);
        GlStateManager.bindTexture(0);
        GlStateManager.activeTexture(GL13.GL_TEXTURE0);
    }

    /** Whether the drawing is made of lines, and not of points. */
    static boolean lines() {
        return code.startsWith("v");
    }

    /**
     * Draw a shape around the middle, where one unit is one pixel. The color has its strength in it already.
     * `more` is how far each side moves outwards for the outline.
     */
    static void draw(int shape, float size, float wide, float spread, float more, boolean dot) {
        Reticle one = BOTH[more > 0 ? 0 : 1];
        // Spreading passes through many sizes, so it goes in steps of a quarter of a pixel.
        spread = Math.round(spread * 4) / 4f;
        String key = shape + " " + size + " " + wide + " " + spread + " " + more + " " + dot + (shape == 7 ? code : "");
        GlStateManager.enableTexture();
        if (one.texture == 0) {
            one.texture = GL11.glGenTextures();
        }
        GlStateManager.bindTexture(one.texture);
        if (!key.equals(one.made)) {
            one.make(shape, size, wide, spread, more, dot);
            one.made = key;
        }
        float half = one.side / 2;
        GL11.glBegin(GL11.GL_QUADS);
        GL11.glTexCoord2f(0, 1);
        GL11.glVertex2f(-half, half);
        GL11.glTexCoord2f(1, 1);
        GL11.glVertex2f(half, half);
        GL11.glTexCoord2f(1, 0);
        GL11.glVertex2f(half, -half);
        GL11.glTexCoord2f(0, 0);
        GL11.glVertex2f(-half, -half);
        GL11.glEnd();
        GlStateManager.disableTexture();
    }

    private void make(int shape, float size, float wide, float spread, float more, boolean dot) {
        // For a drawing, the size is that of one of its 15 places.
        float far = (shape == 7 ? size * 7.5f * 1.42f : size * 1.42f) + wide * 2 + spread + more * 2;
        side = 2 * (int) Math.ceil(far + 2);
        BufferedImage image = new BufferedImage(side, side, BufferedImage.TYPE_INT_ARGB_PRE);
        Graphics2D g = image.createGraphics();
        g.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
        g.setRenderingHint(RenderingHints.KEY_STROKE_CONTROL, RenderingHints.VALUE_STROKE_PURE);
        g.setColor(Color.WHITE);
        g.translate(side / 2, side / 2);
        if (shape == 2) {
            g.fill(ring(0, 0, Math.max(1, size / 2) + more));
        } else if (shape == 3) {
            pen(g, wide, more, false);
            g.draw(ring(0, 0, size + wide / 2));
        } else if (shape == 5) {
            float low = size * 1.2f;
            Path2D arrow = new Path2D.Float();
            arrow.moveTo(-size, low);
            arrow.lineTo(0, 0);
            arrow.lineTo(size, low);
            arrow.lineTo(size - wide * 1.6f, low);
            arrow.lineTo(0, wide * 1.8f);
            arrow.lineTo(-size + wide * 1.6f, low);
            arrow.closePath();
            g.fill(arrow);
            if (more > 0) {
                g.setStroke(new BasicStroke(more * 2, BasicStroke.CAP_BUTT, BasicStroke.JOIN_MITER));
                g.draw(arrow);
            }
        } else {
            drawing(g, size, wide, spread, more);
        }
        if (dot && shape != 2 && shape != 7) {
            g.fill(ring(0, 0, wide / 2 + more));
        }
        g.dispose();
        int[] pixels = ((DataBufferInt) image.getRaster().getDataBuffer()).getData();
        ByteBuffer all = ByteBuffer.allocateDirect(pixels.length * 4).order(ByteOrder.nativeOrder());
        all.asIntBuffer().put(pixels);
        // White that is already as strong as it is covered, so the order of the colors doesn't matter.
        GL11.glPixelStorei(GL11.GL_UNPACK_ROW_LENGTH, 0);
        GL11.glPixelStorei(GL11.GL_UNPACK_SKIP_ROWS, 0);
        GL11.glPixelStorei(GL11.GL_UNPACK_SKIP_PIXELS, 0);
        GL11.glPixelStorei(GL11.GL_UNPACK_ALIGNMENT, 4);
        GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MIN_FILTER, GL11.GL_NEAREST);
        GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MAG_FILTER, GL11.GL_NEAREST);
        GL11.glTexImage2D(GL11.GL_TEXTURE_2D, 0, GL11.GL_RGBA8, side, side, 0, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, all);
    }

    private static Shape ring(double x, double y, double r) {
        return new Ellipse2D.Double(x - r, y - r, r * 2, r * 2);
    }

    private static void pen(Graphics2D g, float wide, float more, boolean square) {
        g.setStroke(new BasicStroke(wide + more * 2, square ? BasicStroke.CAP_SQUARE : BasicStroke.CAP_ROUND,
                BasicStroke.JOIN_ROUND));
    }

    private static void drawing(Graphics2D g, float cell, float wide, float spread, float more) {
        // Straight lines cover whole pixels, so they stay as sharp as the plain cross.
        wide = Math.max(1, Math.round(wide));
        float middle = wide % 2 == 0 ? 0 : 0.5f;
        g.translate(middle, middle);
        for (int[] m : marks()) {
            if (m[0] == 'l') {
                float x = snap(m[1], cell);
                float y = snap(m[2], cell);
                float toX = snap(m[3], cell);
                float toY = snap(m[4], cell);
                float right = away(m[1] + m[3] - 30, m[2] + m[4] - 30, spread);
                float down = away(m[2] + m[4] - 30, m[1] + m[3] - 30, spread);
                boolean straight = x == toX || y == toY;
                pen(g, wide, more, straight && wide < 3);
                // Without a length it is a dot.
                g.draw(new Line2D.Float(x + right, y + down, toX + right, toY + down));
            } else if (m[0] == 'o') {
                float right = away(m[1] * 2 - 30, m[2] * 2 - 30, spread);
                float down = away(m[2] * 2 - 30, m[1] * 2 - 30, spread);
                // One around the middle grows instead.
                float r = m[3] * cell / 2 + (m[1] == 15 && m[2] == 15 ? spread : 0);
                pen(g, wide, more, false);
                g.draw(ring(snap(m[1], cell) + right, snap(m[2], cell) + down, r));
            } else {
                float r = m[1] * cell / 2 + spread;
                pen(g, wide, more, false);
                // Java's angles go the other way around.
                g.draw(new Arc2D.Float(-r, -r, r * 2, r * 2, m[2] * -22.5f, m[3] * -22.5f, Arc2D.OPEN));
            }
        }
    }

    private static float snap(int at, float cell) {
        float place = (at - 15) * cell / 2;
        return Math.signum(place) * Math.round(Math.abs(place));
    }

    /** How far a mark moves along one direction, when it lies more that way than the other. */
    private static float away(int along, int across, float spread) {
        return Math.abs(along) >= Math.abs(across) ? Integer.signum(along) * spread : 0;
    }

    private static List<int[]> marks() {
        List<int[]> all = new ArrayList<int[]>();
        for (int at = 1; at < code.length();) {
            int[] one = new int[code.charAt(at) == 'l' ? 5 : 4];
            one[0] = code.charAt(at++);
            for (int i = 1; i < one.length && at < code.length(); i++) {
                one[i] = Character.digit(code.charAt(at++), 36);
            }
            all.add(one);
        }
        return all;
    }

    /** The points of an older drawing, one row after the other. */
    static boolean point(int x, int y) {
        int at = y * 15 + x;
        int digit = at / 4 < code.length() ? Character.digit(code.charAt(at / 4), 16) : 0;
        return (digit >> 3 - at % 4 & 1) != 0;
    }
}
