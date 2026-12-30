package kestrel;

import java.nio.IntBuffer;
import net.minecraft.client.MinecraftClient;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL14;
import org.lwjgl.opengl.GL15;
import org.lwjgl.opengl.GL20;
import org.lwjgl.opengl.GL30;
import org.lwjgl.opengl.GL33;
import org.lwjgl.opengl.GL40;
import org.lwjgl.opengl.GL42;
import org.lwjgl.opengl.GL43;
import org.lwjgl.opengl.GL45;
import org.lwjgl.opengl.GLContext;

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

    /** The pictures go in squares of this many pixels, and those with nothing on them are left out. */
    private static final int SIDE = 16;
    /** One group for each square. Each of its members looks at four by four pixels, four at once. */
    private static final String FIND = "#version 430\n"
        + "layout(local_size_x = " + SIDE / 4 + ", local_size_y = " + SIDE / 4 + ") in;\n"
        + "layout(std430, binding = 0) buffer Squares { uint corners, times, first, base, squares[]; };\n"
        + "uniform usampler2D black, white;\n"
        + "shared uint any;\n"
        + "void main() {\n"
        + "  if (gl_LocalInvocationIndex == 0u) any = 0u;\n"
        + "  barrier();\n"
        + "  vec2 size = vec2(textureSize(black, 0));\n"
        + "  uint found = 0u;\n"
        + "  for (int i = 0; i < 4; i++) {\n"
        // Between four pixels, so the card reads all of them.
        + "    vec2 at = min(vec2(gl_GlobalInvocationID.xy * 4u) + vec2(i % 2, i / 2) * 2.0 + 1.0, size - 1.0) / size;\n"
        + "    uvec4 b = textureGather(black, at) & 0xffffffu, w = ~textureGather(white, at) & 0xffffffu;\n"
        + "    b |= w;\n"
        + "    found |= b.x | b.y | b.z | b.w;\n"
        + "  }\n"
        + "  if (found != 0u) atomicOr(any, 1u);\n"
        + "  barrier();\n"
        + "  if (gl_LocalInvocationIndex == 0u && any != 0u) {\n"
        + "    squares[atomicAdd(corners, 4u) / 4u] = gl_WorkGroupID.x | gl_WorkGroupID.y << 16;\n"
        + "  }\n"
        + "}";
    private static final String VERTEX = "#version 430 compatibility\n"
        + "layout(std430, binding = 0) readonly buffer Squares { uint corners, times, first, base, squares[]; };\n"
        + "uniform sampler2D black;\n"
        + "void main() {\n"
        + "  uint square = squares[gl_VertexID / 4], corner = uint(gl_VertexID) % 4u;\n"
        + "  vec2 at = vec2(square & 0xffffu, square >> 16) + vec2(corner == 1u || corner == 2u, corner > 1u);\n"
        + "  gl_Position = vec4(at * " + SIDE + ".0 / vec2(textureSize(black, 0)) * 2.0 - 1.0, 0.0, 1.0);\n"
        + "}";
    private static final String FRAGMENT = "#version 430 compatibility\n"
        + "uniform sampler2D black, white;\n"
        + "layout(location = 0, index = 0) out vec4 adds;\n"
        + "layout(location = 0, index = 1) out vec4 leaves;\n"
        + "void main() {\n"
        + "  ivec2 at = ivec2(gl_FragCoord.xy);\n"
        + "  adds = texelFetch(black, at, 0);\n"
        + "  leaves = vec4(texelFetch(white, at, 0).rgb - adds.rgb, 1.0);\n"
        + "}";
    /** Neither the game nor Kestrel's blocks use these places for pictures. */
    private static final int PLACE = 4;
    /** 0 before the first use, and -1 when the graphics driver doesn't take it. */
    private static int program;
    private static int finds;
    /** Over black and over white, for the HUD and then for the hand. */
    private static final int[] pictures = new int[4];
    /** The pictures again, for the program that looks for used squares. Each pixel is one number there. */
    private static final int[] numbers = new int[4];
    private static final int[] frames = new int[4];
    /** The draw command, and then the used squares. One for the HUD and one for the hand. */
    private static final int[] squares = new int[2];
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
            finds = GLContext.getCapabilities().OpenGL45 ? finder() : -1;
            program = finds < 0 ? -1 : Colors.make(VERTEX, FRAGMENT, "the HUD as one picture");
            if (program < 0) {
                return;
            }
            for (int each : new int[] {finds, program}) {
                GL20.glUseProgram(each);
                GL20.glUniform1i(GL20.glGetUniformLocation(each, "black"), PLACE);
                GL20.glUniform1i(GL20.glGetUniformLocation(each, "white"), PLACE + 1);
            }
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
            fill(1);
            held = true;
        }
    }

    /** The HUD is 0, and the hand 1. */
    private static void fill(int which) {
        for (int i = 0; i < 2; i++) {
            GL30.glBindFramebuffer(GL30.GL_FRAMEBUFFER, frames[which * 2 + i]);
            GL11.glClearColor(i, i, i, 1);
            GL11.glClear(GL11.GL_COLOR_BUFFER_BIT | GL11.GL_DEPTH_BUFFER_BIT);
            // This also sets the color back to what the game knows.
            GL11.glClearColor(0, 0, 0, 0);
            if (which == 0) {
                Between.all(!Between.inverts);
            } else {
                Between.replay();
            }
        }
        GL45.glNamedBufferSubData(squares[which], 0, NONE);
        use(numbers, which);
        GL20.glUseProgram(finds);
        GL43.glDispatchCompute((wide + SIDE - 1) / SIDE, (tall + SIDE - 1) / SIDE, 1);
        GL20.glUseProgram(0);
        GL42.glMemoryBarrier(GL42.GL_COMMAND_BARRIER_BIT | GL43.GL_SHADER_STORAGE_BARRIER_BIT);
        MinecraftClient.getInstance().getFramebuffer().bind(false);
    }

    /** No corners yet, once. */
    private static final IntBuffer NONE = (IntBuffer) BufferUtils.createIntBuffer(4).put(new int[] {0, 1, 0, 0}).flip();

    private static void use(int[] from, int which) {
        GL45.glBindTextureUnit(PLACE, from[which * 2]);
        GL45.glBindTextureUnit(PLACE + 1, from[which * 2 + 1]);
        GL30.glBindBufferBase(GL43.GL_SHADER_STORAGE_BUFFER, 0, squares[which]);
    }

    private static int finder() {
        int shader = GL20.glCreateShader(GL43.GL_COMPUTE_SHADER);
        GL20.glShaderSource(shader, FIND);
        GL20.glCompileShader(shader);
        int made = GL20.glCreateProgram();
        GL20.glAttachShader(made, shader);
        GL20.glLinkProgram(made);
        GL20.glDeleteShader(shader);
        if (GL20.glGetProgrami(made, GL20.GL_LINK_STATUS) == 0) {
            Hooks.say("The graphics driver can't look for the HUD. " + GL20.glGetProgramInfoLog(made, 2000));
            GL20.glDeleteProgram(made);
            return -1;
        }
        return made;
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
            GL11.glDeleteTextures(numbers[i]);
            pictures[i] = GL45.glCreateTextures(GL11.GL_TEXTURE_2D);
            GL45.glTextureStorage2D(pictures[i], 1, GL11.GL_RGBA8, width, height);
            // A view needs a name that was never used.
            numbers[i] = GL11.glGenTextures();
            GL43.glTextureView(numbers[i], GL11.GL_TEXTURE_2D, pictures[i], GL30.GL_R32UI, 0, 1, 0, 1);
            GL45.glTextureParameteri(numbers[i], GL11.GL_TEXTURE_MIN_FILTER, GL11.GL_NEAREST);
            GL45.glTextureParameteri(numbers[i], GL11.GL_TEXTURE_MAG_FILTER, GL11.GL_NEAREST);
            if (frames[i] == 0) {
                frames[i] = GL30.glGenFramebuffers();
            }
            GL30.glBindFramebuffer(GL30.GL_FRAMEBUFFER, frames[i]);
            GL30.glFramebufferTexture2D(GL30.GL_FRAMEBUFFER, GL30.GL_COLOR_ATTACHMENT0, GL11.GL_TEXTURE_2D, pictures[i], 0);
            GL30.glFramebufferRenderbuffer(GL30.GL_FRAMEBUFFER, GL30.GL_DEPTH_ATTACHMENT, GL30.GL_RENDERBUFFER, depth);
        }
        for (int i = 0; i < squares.length; i++) {
            if (squares[i] == 0) {
                squares[i] = GL45.glCreateBuffers();
            }
            GL45.glNamedBufferData(squares[i], 16 + 4L * ((width + SIDE - 1) / SIDE) * ((height + SIDE - 1) / SIDE), GL15.GL_DYNAMIC_COPY);
        }
    }

    /** Lay the HUD over the frame, and the hand before that. OpenGL is as `Between.settle` leaves it, before and after. */
    static void lay(boolean hand) {
        GL11.glDisable(GL11.GL_DEPTH_TEST);
        GL11.glDisable(GL11.GL_ALPHA_TEST);
        GL11.glEnable(GL11.GL_BLEND);
        GL11.glBlendFunc(GL11.GL_ONE, GL33.GL_SRC1_COLOR);
        GL20.glUseProgram(program);
        for (int which = hand ? 1 : 0; which >= 0; which--) {
            use(pictures, which);
            GL15.glBindBuffer(GL40.GL_DRAW_INDIRECT_BUFFER, squares[which]);
            GL40.glDrawArraysIndirect(GL11.GL_QUADS, 0);
        }
        GL15.glBindBuffer(GL40.GL_DRAW_INDIRECT_BUFFER, 0);
        GL20.glUseProgram(0);
        GL14.glBlendFuncSeparate(770, 771, 1, 0);
        GL11.glDisable(GL11.GL_BLEND);
        GL11.glEnable(GL11.GL_ALPHA_TEST);
        GL11.glEnable(GL11.GL_DEPTH_TEST);
    }
}
