package kestrel;

import org.lwjgl.opengl.Display;

/** Tells Kestrel what each part of a frame is for, so it can say where the time goes. */
public final class Speed {
    // The same numbers as in clock.rs.
    static final int GAME = 0;
    static final int SHADOWS = 2;
    static final int HUD = 6;
    static final int LIMIT = 7;
    static final int CARD = 8;
    /** A frame is over. */
    private static final int OVER = 100;
    /** The same, and it showed a HUD that was drawn before. */
    private static final int PLAYED = 101;
    static boolean played;

    private Speed() {}

    public static void mark(int part) {
        if (Hooks.ready) {
            Native.mark(part);
        }
    }

    /** The frame is finished and goes to the display. */
    static void over() {
        mark(played ? PLAYED : OVER);
        played = false;
        mark(CARD);
    }

    /** Wait until the frame rate limit allows the next frame. */
    public static void sync(int limit) {
        mark(LIMIT);
        Display.sync(limit);
        mark(GAME);
    }
}
