package kestrel;

import net.minecraft.client.gl.Framebuffer;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL20;

/**
 * Moves colors that a color-blind player can't tell apart to ones they can. It happens as the finished picture goes on
 * the screen, so screenshots and recordings of the game itself keep their colors.
 */
public final class Colors {
    static int kind = -1, help = -1;
    private static final String VERTEX = "#version 120\n"
        + "void main() { gl_TexCoord[0] = gl_MultiTexCoord0; gl_Position = ftransform(); }";
    /** What each kind of eye sees, by Machado, Oliveira and Fernandes (2009). What is lost goes to the other colors. */
    private static final String FRAGMENT = "#version 120\n"
        + "uniform sampler2D all; uniform int kind; uniform float help;\n"
        + "void main() {\n"
        + "  vec3 c = pow(texture2D(all, gl_TexCoord[0].xy).rgb, vec3(2.2));\n"
        + "  mat3 eye = kind == 1 ? mat3(0.152286, 0.114503, -0.003882, 1.052583, 0.786281, -0.048116, -0.204868, 0.099216, 1.051998)\n"
        + "    : kind == 2 ? mat3(0.367322, 0.280085, -0.011820, 0.860646, 0.672501, 0.042940, -0.227968, 0.047413, 0.968881)\n"
        + "    : mat3(1.255528, -0.078411, 0.004733, -0.076749, 0.930809, 0.691367, -0.178779, 0.147602, 0.303900);\n"
        + "  vec3 lost = c - eye * c;\n"
        + "  vec3 moved = kind == 3 ? vec3(lost.r + 0.7 * lost.b, lost.g + 0.7 * lost.b, 0.0)\n"
        + "    : vec3(0.0, 0.7 * lost.r + lost.g, 0.7 * lost.r + lost.b);\n"
        + "  gl_FragColor = vec4(pow(clamp(c + moved * help, 0.0, 1.0), vec3(1.0 / 2.2)), 1.0);\n"
        + "}";
    /** 0 before the first use, and -1 when the graphics driver doesn't take it. */
    private static int program;

    private Colors() {}

    static boolean on() {
        return Plugins.get(kind, 0) >= 1 && program >= 0;
    }

    /** In place of `Framebuffer.draw`. */
    public static void show(Object picture, int width, int height) {
        if (Between.window) {
            Between.window = false;
            return;
        }
        Framebuffer all = (Framebuffer) picture;
        int now = (int) Plugins.get(kind, 0);
        if (now > 0 && program == 0) {
            program = make(VERTEX, FRAGMENT, "the colors for color-blind players");
        }
        if (now <= 0 || program < 0) {
            all.draw(width, height);
            return;
        }
        GL20.glUseProgram(program);
        GL20.glUniform1i(GL20.glGetUniformLocation(program, "kind"), now);
        GL20.glUniform1f(GL20.glGetUniformLocation(program, "help"), (float) Plugins.get(help, 1));
        all.draw(width, height);
        GL20.glUseProgram(0);
    }

    /** A program of the graphics card, or -1 when its driver doesn't take it. */
    static int make(String vertex, String fragment, String what) {
        int made = GL20.glCreateProgram();
        String[] parts = {vertex, fragment};
        for (int i = 0; i < 2; i++) {
            int part = GL20.glCreateShader(i == 0 ? GL20.GL_VERTEX_SHADER : GL20.GL_FRAGMENT_SHADER);
            GL20.glShaderSource(part, parts[i]);
            GL20.glCompileShader(part);
            GL20.glAttachShader(made, part);
            GL20.glDeleteShader(part);
        }
        GL20.glLinkProgram(made);
        if (GL20.glGetProgrami(made, GL20.GL_LINK_STATUS) == GL11.GL_TRUE) {
            return made;
        }
        System.out.println("[Kestrel] Could not add " + what + ". " + GL20.glGetProgramInfoLog(made, 500));
        GL20.glDeleteProgram(made);
        return -1;
    }
}
