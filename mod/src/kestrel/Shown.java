package kestrel;

import net.minecraft.client.MinecraftClient;
import org.lwjgl.opengl.Display;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL30;

/**
 * Finished pictures go to the screen from a thread of their own, see shown.rs. Until then the game draws into a picture
 * that stands for its window. That only helps when nothing else holds the game back.
 */
public final class Shown {
    /** For tests, which compare with and without. */
    static boolean on = true;
    /** What stands for the window: 0 is the window itself. */
    static int frame;
    /** The library is there, and this computer has enough cores for one more busy thread. */
    private static final boolean CAN = Runtime.getRuntime().availableProcessors() >= 8
            && System.getProperty("os.name", "").startsWith("Windows");

    private Shown() {}

    /** GLX.advancedBindFramebuffer: the game means its window with 0. */
    public static int bound(int name) {
        return name == 0 ? frame : name;
    }

    /** In place of Display.update. */
    static void update() {
        if (!CAN || !Hooks.ready) {
            if (frame != 0) {
                leave();
            }
            Display.update();
            return;
        }
        MinecraftClient client = MinecraftClient.getInstance();
        boolean wanted = on && client.world != null && !client.options.vsync && client.options.maxFramerate >= 260
                && Display.isVisible();
        int next = Native.shown(wanted ? Display.getWidth() : 0, Display.getHeight());
        boolean taken = frame != 0;
        frame = next == Integer.MIN_VALUE ? 0 : Math.abs(next);
        if (taken) {
            Display.processMessages();
        } else {
            Display.update();
        }
        if (taken || frame != 0) {
            GL30.glBindFramebuffer(GL30.GL_FRAMEBUFFER, frame);
        }
    }

    /** The window is about to be made again. */
    static void leave() {
        if (CAN && Native.loaded) {
            if (frame != 0) {
                GL30.glBindFramebuffer(GL30.GL_FRAMEBUFFER, 0);
                GL11.glClear(GL11.GL_COLOR_BUFFER_BIT);
            }
            frame = 0;
            Native.shown(-1, 0);
        }
    }
}
