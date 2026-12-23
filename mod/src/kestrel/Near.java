package kestrel;

import net.minecraft.client.MinecraftClient;
import net.minecraft.world.chunk.Chunk;

/**
 * Loaded chunks by place, in front of the game's own list. Working out light
 * asks for the same few chunks many thousands of times, and searching the list
 * each time took most of that work.
 */
public final class Near {
    private static final int WIDE = 64;

    private Near() {
    }

    private static int slot(int x, int z) {
        return (z & WIDE - 1) * WIDE + (x & WIDE - 1);
    }

    /** The chunk, or null if the game has to look for it. */
    public static Object find(Object[] held, int x, int z) {
        Object found = held == null ? null : held[slot(x, z)];
        if (found != null) {
            Chunk chunk = (Chunk) found;
            if (chunk.chunkX == x && chunk.chunkZ == z) {
                return found;
            }
        }
        return null;
    }

    /** The game found a chunk. Only its main thread also lets go of them. */
    public static Object[] keep(Object[] held, Object chunk, int x, int z) {
        if (((Chunk) chunk).isEmpty() || !MinecraftClient.getInstance().isOnThread()) {
            return held;
        }
        Object[] all = held == null ? new Object[WIDE * WIDE] : held;
        all[slot(x, z)] = chunk;
        return all;
    }

    /** A chunk came or went. */
    public static void forget(Object[] held, int x, int z) {
        if (held != null) {
            held[slot(x, z)] = null;
        }
    }
}
