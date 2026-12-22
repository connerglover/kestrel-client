package kestrel;

import java.awt.image.BufferedImage;
import java.io.File;
import java.nio.ByteBuffer;
import java.util.Arrays;
import javax.imageio.ImageIO;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.GameMenuScreen;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.world.level.LevelGeneratorType;
import net.minecraft.world.level.LevelInfo;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;

/**
 * Plays by itself: makes a world, saves pictures of the HUD and menu, measures
 * frames and quits. Set -Dkestrel.trial=FOLDER on a test build.
 */
public final class Trial implements Runnable {
    private final File folder;
    private int step;
    private long since = System.nanoTime();
    private long last;
    private final long[] times = new long[4000];
    private int count;

    private Trial(File folder) {
        this.folder = folder;
    }

    public static void start() {
        String folder = System.getProperty("kestrel.trial");
        if (folder != null) {
            Hooks.after = new Trial(new File(folder));
        }
    }

    private void next() {
        step++;
        count = 0;
        since = System.nanoTime();
    }

    private void picture(MinecraftClient client, String name) {
        int w = client.width;
        int h = client.height;
        ByteBuffer b = BufferUtils.createByteBuffer(w * h * 4);
        GL11.glReadPixels(0, 0, w, h, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, b);
        BufferedImage image = new BufferedImage(w, h, BufferedImage.TYPE_INT_RGB);
        for (int y = 0; y < h; y++) {
            for (int x = 0; x < w; x++) {
                int i = (x + (h - 1 - y) * w) * 4;
                image.setRGB(x, y, (b.get(i) & 255) << 16 | (b.get(i + 1) & 255) << 8 | b.get(i + 2) & 255);
            }
        }
        try {
            ImageIO.write(image, "png", new File(folder, name + ".png"));
        } catch (Exception e) {
            Hooks.say("No picture. " + e);
        }
        Hooks.say("Trial picture " + name + ", OpenGL error " + GL11.glGetError());
    }

    private void measure(String name) {
        long[] all = Arrays.copyOf(times, count);
        Arrays.sort(all);
        if (count > 0) {
            Hooks.say(String.format("Trial %s: %d frames, middle %.2f ms, slowest 1%% %.2f ms", name, count,
                    all[count / 2] / 1e6, all[count * 99 / 100] / 1e6));
        }
    }

    @Override
    public void run() {
        MinecraftClient client = MinecraftClient.getInstance();
        long now = System.nanoTime();
        if (count < times.length && last != 0) {
            times[count++] = now - last;
        }
        last = now;
        double seconds = (now - since) / 1e9;
        client.options.pauseOnLostFocus = false;
        switch (step) {
            case 0:
                // Out of the way of whoever is using this computer, and of their input.
                org.lwjgl.opengl.Display.setLocation(-4000, 100);
                if (seconds > 1) {
                    client.options.vsync = false;
                    org.lwjgl.opengl.Display.setVSyncEnabled(false);
                    client.options.maxFramerate = 260;
                    String name = "trial-" + System.currentTimeMillis();
                    client.startIntegratedServer(name, name,
                            new LevelInfo(12345, LevelInfo.GameMode.CREATIVE, true, false, LevelGeneratorType.DEFAULT));
                    next();
                }
                break;
            case 1:
                if (client.player != null && client.currentScreen == null) {
                    next();
                }
                break;
            case 2:
                if (seconds > 6) {
                    count = 0;
                    KeyBinding.setKeyPressed(client.options.leftKey.getCode(), true);
                    next();
                }
                break;
            case 3:
                if (seconds > 3) {
                    measure("HUD on");
                    picture(client, "hud");
                    KeyBinding.setKeyPressed(client.options.leftKey.getCode(), false);
                    client.options.hudHidden = true;
                    next();
                }
                break;
            case 4:
                if (seconds > 3) {
                    measure("HUD off");
                    client.options.hudHidden = false;
                    client.setScreen(new GameMenuScreen());
                    Hooks.say("Trial menu is " + client.currentScreen.getClass().getName());
                    next();
                }
                break;
            case 5:
                if (seconds > 3) {
                    measure("menu");
                    picture(client, "menu");
                    // Tab to Settings, open it and look at it before leaving.
                    for (int key : new int[] {15, 15, 28}) {
                        Native.begin().putInt(3).putInt(key).putInt(0).putInt(0);
                        Native.input();
                    }
                    next();
                }
                break;
            case 6:
                if (seconds > 1) {
                    picture(client, "settings");
                    Native.begin().putInt(3).putInt(1).putInt(0).putInt(0);
                    Native.input();
                    next();
                }
                break;
            case 7:
                if (seconds > 0.3) {
                    // Escape, the way the keyboard would send it.
                    Native.begin().putInt(3).putInt(1).putInt(0).putInt(0);
                    Native.input();
                    next();
                }
                break;
            case 8:
                if (seconds > 1) {
                    Hooks.say("Trial after Escape the screen is " + client.currentScreen);
                    client.scheduleStop();
                    next();
                }
                break;
            default:
                break;
        }
    }
}
