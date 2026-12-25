package kestrel;

import java.util.Arrays;
import net.minecraft.block.Block;
import net.minecraft.util.math.BlockPos;
import net.minecraft.world.LightType;
import net.minecraft.world.World;
import net.minecraft.world.chunk.Chunk;
import net.minecraft.world.chunk.ChunkSection;

/**
 * Light that follows a block that changed. First all light that may have come
 * from there goes, then what is left of the lamps and the sky around fills the
 * hole again. Only places whose light really differs afterwards tell the world.
 */
public final class Lights {
    /** The server of the player's own world works on light in a thread of its own. */
    private static final ThreadLocal<Lights> OWN = new ThreadLocal<Lights>() {
        @Override
        protected Lights initialValue() {
            return new Lights();
        }
    };
    private static final int[] SIDES = {-1, 0, 0, 1, 0, 0, 0, -1, 0, 0, 1, 0, 0, 0, -1, 0, 0, 1};

    private final Chunk[] chunks = new Chunk[9];
    private final BlockPos.Mutable at = new BlockPos.Mutable();
    /** Places to look at: x and z from the middle plus 32 in 6 bits each, y in 8 and a light in 4. */
    private int[] dark = new int[4096];
    private int[] lit = new int[4096];
    /** Places that changed, with the light they had. */
    private int[] was = new int[4096];
    private int darks;
    private int lits;
    private int changes;
    private World world;
    private boolean sky;
    private LightType type;
    private int midX;
    private int midZ;
    private int left;
    private int top;

    private Lights() {}

    public static boolean follow(Object world, Object type, Object place) {
        World in = (World) world;
        BlockPos pos = (BlockPos) place;
        if (!in.isRegionLoaded(pos, 17, false)) {
            return false;
        }
        if (pos.getY() < 0 || pos.getY() > 255) {
            return true;
        }
        Lights own = OWN.get();
        if (own.world != null) { // Someone who hears of a change changes something else.
            own = new Lights();
        }
        own.world = in;
        try {
            own.run((LightType) type, pos.getX(), pos.getY(), pos.getZ());
        } finally {
            own.world = null;
            Arrays.fill(own.chunks, null);
        }
        return true;
    }

    private void run(LightType kind, int x, int y, int z) {
        type = kind;
        sky = kind == LightType.SKY;
        midX = x;
        midZ = z;
        left = (x >> 4) - 1;
        top = (z >> 4) - 1;
        darks = lits = changes = 0;
        int old = get(x, y, z);
        int now = wanted(x, y, z);
        if (now < old) {
            put(x, y, z, old, 0);
            dark = push(dark, darks++, pack(x, y, z, old));
            fade();
        } else {
            if (now > old) {
                put(x, y, z, old, now);
            }
            // Even if it is right already, what is beside it may not be.
            lit = push(lit, lits++, pack(x, y, z, now));
        }
        glow();
        tell();
    }

    /** Take away all light that got weaker from place to place, and note what stays beside it. */
    private void fade() {
        for (int i = 0; i < darks; i++) {
            int one = dark[i];
            int x = (one >> 14 & 63) - 32 + midX;
            int z = (one >> 8 & 63) - 32 + midZ;
            int y = one & 255;
            int level = one >> 20;
            int own = source(x, y, z);
            if (own > 0) {
                put(x, y, z, 0, own);
                lit = push(lit, lits++, pack(x, y, z, own));
            }
            for (int n = 0; n < 18; n += 3) {
                int nx = x + SIDES[n];
                int ny = y + SIDES[n + 1];
                int nz = z + SIDES[n + 2];
                if (ny < 0 || ny > 255) {
                    continue;
                }
                int beside = get(nx, ny, nz);
                if (beside == 0) {
                    continue;
                }
                if (beside < level) {
                    put(nx, ny, nz, beside, 0);
                    dark = push(dark, darks++, pack(nx, ny, nz, beside));
                } else {
                    lit = push(lit, lits++, pack(nx, ny, nz, beside));
                }
            }
        }
    }

    private void glow() {
        for (int i = 0; i < lits; i++) {
            int one = lit[i];
            int x = (one >> 14 & 63) - 32 + midX;
            int z = (one >> 8 & 63) - 32 + midZ;
            int y = one & 255;
            int level = one >> 20;
            // Something brighter got here, or the light that was noted is gone.
            if (level < 2 || get(x, y, z) != level) {
                continue;
            }
            for (int n = 0; n < 18; n += 3) {
                int nx = x + SIDES[n];
                int ny = y + SIDES[n + 1];
                int nz = z + SIDES[n + 2];
                if (ny < 0 || ny > 255 || Math.abs(nx - midX) > 15 || Math.abs(nz - midZ) > 15) {
                    continue;
                }
                int beside = get(nx, ny, nz);
                if (beside >= level) {
                    continue;
                }
                // Not only from here. The game fills whole columns from the sky and leaves what is beside them for later.
                int to = wanted(nx, ny, nz);
                if (to > beside) {
                    put(nx, ny, nz, beside, to);
                    lit = push(lit, lits++, pack(nx, ny, nz, to));
                }
            }
        }
    }

    private void tell() {
        for (int i = 0; i < changes; i++) {
            int one = was[i];
            int x = (one >> 14 & 63) - 32 + midX;
            int z = (one >> 8 & 63) - 32 + midZ;
            if (get(x, one & 255, z) != one >> 20) {
                world.onLightUpdate(new BlockPos(x, one & 255, z));
            }
        }
    }

    private int pack(int x, int y, int z, int light) {
        return light << 20 | x - midX + 32 << 14 | z - midZ + 32 << 8 | y;
    }

    private static int[] push(int[] list, int at, int one) {
        int[] all = at < list.length ? list : Arrays.copyOf(list, at * 2);
        all[at] = one;
        return all;
    }

    private Chunk chunk(int x, int z) {
        int i = ((z >> 4) - top) * 3 + (x >> 4) - left;
        Chunk chunk = chunks[i];
        return chunk != null ? chunk : (chunks[i] = world.getChunk(x >> 4, z >> 4));
    }

    private int get(int x, int y, int z) {
        Chunk chunk = chunk(x, z);
        ChunkSection part = chunk.getBlockStorage()[y >> 4];
        if (part == null) {
            return sky && chunk.hasDirectSunlight(at.setPosition(x, y, z)) ? 15 : 0;
        }
        return sky ? part.getSkyLight(x & 15, y & 15, z & 15) : part.getBlockLight(x & 15, y & 15, z & 15);
    }

    private void put(int x, int y, int z, int old, int now) {
        was = push(was, changes++, pack(x, y, z, old));
        chunk(x, z).setLightAtPos(type, at.setPosition(x, y, z), now);
    }

    private Block block(int x, int y, int z) {
        ChunkSection part = chunk(x, z).getBlockStorage()[y >> 4];
        return part == null ? net.minecraft.block.Blocks.AIR : part.getBlock(x & 15, y & 15, z & 15);
    }

    /** What a place has without its neighbors. */
    private int source(int x, int y, int z) {
        return sky ? chunk(x, z).hasDirectSunlight(at.setPosition(x, y, z)) ? 15 : 0 : block(x, y, z).getLightLevel();
    }

    /** How much weaker light gets on its way into a block. */
    private static int loss(Block block) {
        int loss = block.getOpacity();
        return loss < 1 || loss >= 15 && block.getLightLevel() > 0 ? 1 : loss;
    }

    private int wanted(int x, int y, int z) {
        int most = source(x, y, z);
        int loss = loss(block(x, y, z));
        for (int n = 0; n < 18 && most < 14 && loss < 15; n += 3) {
            int ny = y + SIDES[n + 1];
            if (ny >= 0) {
                most = Math.max(most, (ny > 255 ? sky ? 15 : 0 : get(x + SIDES[n], ny, z + SIDES[n + 2])) - loss);
            }
        }
        return most;
    }
}
