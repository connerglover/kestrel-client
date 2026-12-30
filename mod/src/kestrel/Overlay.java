package kestrel;

import net.minecraft.client.MinecraftClient;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL14;
import org.lwjgl.opengl.GL20;
import org.lwjgl.opengl.GL30;
import org.lwjgl.opengl.GL33;
import org.lwjgl.opengl.GL45;

/**
 * The HUD as one picture for the frames in between, and the hand as another. Each is drawn over black and over white.
 * What it adds is the first, and how much of the world shows through is the second without the first, for each color.
 */
final class Overlay {
    /** The kept HUD is in the pictures. */
    static boolean ready;
    /** Something in the HUD turns around what is behind it, which can't be kept like this. */
    static boolean sees;
    /** The hand is in its pictures. */
    static boolean held;

    /** The picture goes in squares of this many pixels, and those without a HUD are left out. */
    private static final int SIDE = 32;
    private static final String ALL = "#version 330 compatibility\nvoid main() { gl_Position = gl_Vertex; }";
    private static final String FIND = "#version 330 compatibility\n"
        + "uniform sampler2D black, white;\n"
        + "void main() {\n"
        + "  ivec2 at = ivec2(gl_FragCoord.xy) * " + SIDE + ", end = min(at + " + SIDE + ", textureSize(black, 0));\n"
        + "  for (int y = at.y; y < end.y; y++) for (int x = at.x; x < end.x; x++) {\n"
        + "    if (texelFetch(black, ivec2(x, y), 0).rgb != vec3(0.0) || texelFetch(white, ivec2(x, y), 0).rgb != vec3(1.0)) {\n"
        + "      gl_FragColor = vec4(1.0);\n"
        + "      return;\n"
        + "    }\n"
        + "  }\n"
        + "  gl_FragColor = vec4(0.0);\n"
        + "}";
    private static final String VERTEX = "#version 330 compatibility\n"
        + "uniform sampler2D black, used, holds;\nuniform bool hand;\n"
        + "void main() {\n"
        + "  int square = gl_VertexID / 4, corner = gl_VertexID % 4, wide = textureSize(used, 0).x;\n"
        + "  ivec2 at = ivec2(square % wide, square / wide);\n"
        + "  vec2 to = vec2(at + ivec2(corner == 1 || corner == 2, corner > 1)) * " + SIDE + ".0;\n"
        + "  bool any = texelFetch(used, at, 0).r > 0.5 || hand && texelFetch(holds, at, 0).r > 0.5;\n"
        + "  gl_Position = any ? vec4(to / vec2(textureSize(black, 0)) * 2.0 - 1.0, 0.0, 1.0) : vec4(0.0);\n"
        + "}";
    private static final String FRAGMENT = "#version 330 compatibility\n"
        + "uniform sampler2D black, white, dark, light;\nuniform bool hand;\n"
        + "layout(location = 0, index = 0) out vec4 adds;\n"
        + "layout(location = 0, index = 1) out vec4 leaves;\n"
        + "void main() {\n"
        + "  ivec2 at = ivec2(gl_FragCoord.xy);\n"
        + "  adds = texelFetch(black, at, 0);\n"
        + "  leaves = vec4(texelFetch(white, at, 0).rgb - adds.rgb, 1.0);\n"
        + "  if (hand) {\n"
        + "    vec3 b = texelFetch(dark, at, 0).rgb;\n"
        + "    adds.rgb += leaves.rgb * b;\n"
        + "    leaves.rgb *= texelFetch(light, at, 0).rgb - b;\n"
        + "  }\n"
        + "}";
    /** Neither the game nor Kestrel's blocks use these places for pictures. */
    private static final int PLACE = 4;
    /** 0 before the first use, and -1 when the graphics driver doesn't take it. */
    private static int program;
    private static int finds;
    private static int hand;
    /** Over black, over white, and which squares are used, for the HUD and then for the hand. */
    private static final String[] NAMES = {"black", "white", "used", "dark", "light", "holds"};
    private static final int[] pictures = new int[6];
    private static final int[] frames = new int[6];
    private static int depth;
    private static int wide;
    private static int tall;

    private Overlay() {}

    /** Draw the HUD that was just kept into the pictures. */
    static void take(int width, int height) {
        if (sees || program < 0) {
            return;
        }
        if (program == 0) {
            finds = Colors.make(ALL, FIND, "where the HUD is");
            program = finds < 0 ? -1 : Colors.make(VERTEX, FRAGMENT, "the HUD as one picture");
            if (program < 0) {
                return;
            }
            for (int each : new int[] {finds, program}) {
                GL20.glUseProgram(each);
                for (int i = 0; i < NAMES.length; i++) {
                    GL20.glUniform1i(GL20.glGetUniformLocation(each, NAMES[i]), PLACE + i);
                }
            }
            hand = GL20.glGetUniformLocation(program, "hand");
            GL20.glUseProgram(0);
        }
        if (width != wide || height != tall) {
            make(width, height);
            held = false;
        }
        fill(0);
        ready = true;
    }

    /** Draw the hand that was just kept into its pictures. */
    static void hold(int width, int height) {
        if (width == wide && height == tall) {
            fill(3);
            held = true;
        }
    }

    /** The HUD from 0 on, or the hand from 3 on. */
    private static void fill(int first) {
        for (int i = 0; i < 2; i++) {
            GL30.glBindFramebuffer(GL30.GL_FRAMEBUFFER, frames[first + i]);
            GL11.glClearColor(i, i, i, 1);
            GL11.glClear(GL11.GL_COLOR_BUFFER_BIT | GL11.GL_DEPTH_BUFFER_BIT);
            // This also sets the color back to what the game knows.
            GL11.glClearColor(0, 0, 0, 0);
            if (first == 0) {
                Between.all(!Between.inverts);
            } else {
                Between.replay();
            }
        }
        set(true);
        // The program that looks for used squares knows its pictures by the first two names.
        GL45.glBindTextureUnit(PLACE, pictures[first]);
        GL45.glBindTextureUnit(PLACE + 1, pictures[first + 1]);
        GL11.glDisable(GL11.GL_BLEND);
        GL11.glViewport(0, 0, squares(wide), squares(tall));
        GL30.glBindFramebuffer(GL30.GL_FRAMEBUFFER, frames[first + 2]);
        GL20.glUseProgram(finds);
        GL11.glBegin(GL11.GL_TRIANGLES);
        GL11.glVertex2f(-1, -1);
        GL11.glVertex2f(3, -1);
        GL11.glVertex2f(-1, 3);
        GL11.glEnd();
        GL20.glUseProgram(0);
        set(false);
        GL11.glViewport(0, 0, wide, tall);
        MinecraftClient.getInstance().getFramebuffer().bind(false);
    }

    private static int squares(int length) {
        return (length + SIDE - 1) / SIDE;
    }

    private static void make(int width, int height) {
        wide = width;
        tall = height;
        if (depth == 0) {
            depth = GL30.glGenRenderbuffers();
        }
        GL30.glBindRenderbuffer(GL30.GL_RENDERBUFFER, depth);
        GL30.glRenderbufferStorage(GL30.GL_RENDERBUFFER, GL14.GL_DEPTH_COMPONENT24, width, height);
        GL30.glBindRenderbuffer(GL30.GL_RENDERBUFFER, 0);
        for (int i = 0; i < pictures.length; i++) {
            GL11.glDeleteTextures(pictures[i]);
            pictures[i] = GL45.glCreateTextures(GL11.GL_TEXTURE_2D);
            GL45.glTextureStorage2D(pictures[i], 1, GL11.GL_RGBA8, i % 3 < 2 ? width : squares(width),
                i % 3 < 2 ? height : squares(height));
            if (frames[i] == 0) {
                frames[i] = GL30.glGenFramebuffers();
            }
            GL30.glBindFramebuffer(GL30.GL_FRAMEBUFFER, frames[i]);
            GL30.glFramebufferTexture2D(GL30.GL_FRAMEBUFFER, GL30.GL_COLOR_ATTACHMENT0, GL11.GL_TEXTURE_2D, pictures[i], 0);
            if (i % 3 == 2) {
                continue;
            }
            GL30.glFramebufferRenderbuffer(GL30.GL_FRAMEBUFFER, GL30.GL_DEPTH_ATTACHMENT, GL30.GL_RENDERBUFFER, depth);
        }
    }

    /** Lay the pictures over the frame. Before and after this, OpenGL is as `Between.settle` leaves it. */
    static void lay(boolean both) {
        set(true);
        GL11.glBlendFunc(GL11.GL_ONE, GL33.GL_SRC1_COLOR);
        GL20.glUseProgram(program);
        GL20.glUniform1i(hand, both ? 1 : 0);
        GL11.glDrawArrays(GL11.GL_QUADS, 0, squares(wide) * squares(tall) * 4);
        GL20.glUseProgram(0);
        GL14.glBlendFuncSeparate(770, 771, 1, 0);
        set(false);
    }

    private static void set(boolean own) {
        if (own) {
            for (int i = 0; i < pictures.length; i++) {
                GL45.glBindTextureUnit(PLACE + i, pictures[i]);
            }
        }
        for (int what : new int[] {GL11.GL_DEPTH_TEST, GL11.GL_ALPHA_TEST, GL11.GL_CULL_FACE}) {
            if (own) {
                GL11.glDisable(what);
            } else {
                GL11.glEnable(what);
            }
        }
        if (own) {
            GL11.glEnable(GL11.GL_BLEND);
        } else {
            GL11.glDisable(GL11.GL_BLEND);
        }
    }
}
