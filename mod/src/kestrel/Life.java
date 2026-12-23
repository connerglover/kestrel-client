package kestrel;

import java.io.File;
import java.io.RandomAccessFile;
import net.minecraft.client.MinecraftClient;

/**
 * Tells the launcher whether the game is open and how it ended, even when the
 * launcher was closed meanwhile. The lock goes away with the process.
 */
final class Life {
    private static RandomAccessFile file;

    private Life() {}

    /** Runs before the game. Nothing here may keep it from starting. */
    static void begin() {
        String launch = System.getenv("KESTREL_LAUNCH");
        if (launch == null) {
            return;
        }
        try {
            RandomAccessFile lock = new RandomAccessFile(new File(new File(launch).getParentFile(), "game.lock"), "rw");
            // The launcher looks at it for a moment now and then.
            for (int i = 0; lock.getChannel().tryLock() == null; i++) {
                if (i == 20) {
                    lock.close();
                    return;
                }
                Thread.sleep(20);
            }
            file = lock;
            write("open");
            Runtime.getRuntime().addShutdownHook(new Thread("Kestrel's goodbye") {
                @Override
                public void run() {
                    end();
                }
            });
        } catch (Throwable problem) {
            Hooks.say("The launcher can't follow this game. " + problem);
        }
    }

    private static void write(String text) throws Exception {
        file.setLength(0);
        file.seek(0);
        file.write(text.getBytes("US-ASCII"));
    }

    private static void end() {
        try {
            // The game stops this before it closes, but not before it crashes.
            MinecraftClient client = MinecraftClient.getInstance();
            if (client != null && !Reach.<Boolean>get(client, MinecraftClient.class, "B")) {
                write("closed");
            }
        } catch (Throwable problem) {
            Hooks.say("Could not note how the game ended. " + problem);
        }
    }
}
