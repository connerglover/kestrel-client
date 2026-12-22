package kestrel;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import org.lwjgl.MemoryUtil;

/** Calls into Kestrel's own library. Values travel in one shared buffer, in order. */
final class Native {
    private static final ByteBuffer BLOCK = ByteBuffer.allocateDirect(1 << 16).order(ByteOrder.nativeOrder());
    private static final long AT = MemoryUtil.getAddress0(BLOCK);

    private Native() {}

    private static native int open(long at, int size);

    private static native int frame(long at, int size);

    private static native int input(long at, int size);

    static ByteBuffer begin() {
        BLOCK.clear();
        return BLOCK;
    }

    static void text(String text) {
        byte[] bytes = (text == null ? "" : text).getBytes(StandardCharsets.UTF_8);
        int length = Math.min(bytes.length, 1024);
        BLOCK.putInt(length).put(bytes, 0, length);
    }

    static void on(boolean value) {
        BLOCK.putInt(value ? 1 : 0);
    }

    private static int check(int answer) {
        BLOCK.clear();
        if (answer < 0) {
            byte[] text = new byte[Math.max(0, Math.min(BLOCK.getInt(), BLOCK.remaining()))];
            BLOCK.get(text);
            throw new IllegalStateException(new String(text, StandardCharsets.UTF_8));
        }
        return answer;
    }

    static void open() {
        check(open(AT, BLOCK.capacity()));
    }

    /** What the game has to do. Changed options can then be read from the buffer. */
    static int frame() {
        return check(frame(AT, BLOCK.capacity()));
    }

    static void input() {
        check(input(AT, BLOCK.capacity()));
    }
}
