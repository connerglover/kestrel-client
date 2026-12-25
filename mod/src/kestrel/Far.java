package kestrel;

import java.io.File;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.block.BarrierBlock;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.block.FarmlandBlock;
import net.minecraft.block.GrassBlock;
import net.minecraft.block.LeavesBlock;
import net.minecraft.block.LogBlock;
import net.minecraft.block.SlabBlock;
import net.minecraft.block.SnowLayerBlock;
import net.minecraft.block.StairsBlock;
import net.minecraft.block.material.Material;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.model.BakedModel;
import net.minecraft.client.render.model.BakedQuad;
import net.minecraft.client.texture.Sprite;
import net.minecraft.client.texture.SpriteAtlasTexture;
import net.minecraft.entity.Entity;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Direction;
import net.minecraft.world.biome.Biome;
import net.minecraft.world.chunk.Chunk;
import net.minecraft.world.chunk.ChunkSection;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;

/** Tells Kestrel what terrain looks like from afar, for the view beyond the render distance. */
final class Far {
    private static final int SOLID = 1;
    private static final int LEAVES = 2;
    private static final int LOG = 3;
    private static final int WATER = 4;
    /** Chunks looked at in a frame, and passed on at most. */
    private static final int LOOKS = 64;
    private static final int SENDS = 2;
    /** Every so many frames one chunk is passed on again, since blocks change. */
    private static final int AGAIN = 10;

    private static final ByteBuffer OUT = ByteBuffer.allocateDirect(1 << 18).order(ByteOrder.nativeOrder());
    private static int range;
    private static Object world;
    private static Object pictures;
    /** The chunks that Kestrel has, by place. */
    private static final Map<Long, Chunk> told = new HashMap<Long, Chunk>();
    private static int next;
    private static int frame;

    private Far() {}

    static void step(MinecraftClient client, Entity eye, int wanted) {
        // The Nether has a roof, and the End nothing far away.
        boolean here = wanted > 0 && client.world.dimension.getType() == 0;
        if (!here) {
            if (range != 0) {
                world = null;
                told.clear();
            }
            range = 0;
            return;
        }
        int x = (int) Math.floor(eye.x) >> 4;
        int z = (int) Math.floor(eye.z) >> 4;
        Object now = client.getSpriteAtlasTexture().getSprite("minecraft:blocks/stone");
        OUT.clear();
        if (range == 0 || world != client.world || pictures != now) {
            if (range == 0 || pictures != now) {
                looks(client);
                pictures = now;
            }
            world = client.world;
            told.clear();
            OUT.putInt(2);
            Native.text(OUT, saved(client));
            OUT.putInt(x).putInt(z);
        }
        if (range != wanted) {
            range = wanted;
        }
        int far = client.options.viewDistance + 1;
        int wide = far * 2 + 1;
        int sent = 0;
        frame++;
        for (int i = 0; i < Math.min(LOOKS, wide * wide) && sent < SENDS; i++) {
            next = (next + 1) % (wide * wide);
            int cx = x - far + next % wide;
            int cz = z - far + next / wide;
            Chunk chunk = client.world.getChunk(cx, cz);
            if (chunk == null || chunk.isEmpty()) {
                continue;
            }
            long key = (long) cx << 32 | cz & 0xffffffffL;
            if (told.get(key) != chunk || i == 0 && frame % AGAIN == 0) {
                told.put(key, chunk);
                chunk(chunk, cx, cz);
                sent++;
            }
        }
        if (told.size() > wide * wide * 4) {
            // Only so that chunks the game let go of can leave its memory.
            told.clear();
        }
        if (OUT.position() > 0) {
            OUT.putInt(0);
            Native.far(OUT);
        }
    }

    /** Where the save of the player's own world is, or nothing on a server. */
    private static String saved(MinecraftClient client) {
        if (!client.isIntegratedServerRunning() || client.getServer() == null
                || client.getServer().worlds.length == 0 || client.getServer().worlds[0] == null) {
            return "";
        }
        File folder = client.getServer().worlds[0].getSaveHandler().getWorldFolder();
        return new File(folder, "region").getAbsolutePath();
    }

    private static void chunk(Chunk chunk, int x, int z) {
        ChunkSection[] parts = chunk.getBlockStorage();
        int used = 0;
        for (int y = 0; y < 16; y++) {
            used |= parts[y] == null ? 0 : 1 << y;
        }
        if (OUT.remaining() < Integer.bitCount(used) * 8192 + 300) {
            OUT.putInt(0);
            Native.far(OUT);
            OUT.clear();
        }
        OUT.putInt(3).putInt(x).putInt(z).putInt(used);
        for (int y = 0; y < 16; y++) {
            if ((used >> y & 1) != 0) {
                char[] states = parts[y].getBlockStates();
                OUT.asCharBuffer().put(states);
                OUT.position(OUT.position() + states.length * 2);
            }
        }
        OUT.put(chunk.getBiomeArray());
    }

    /** The color of every block from above and from the side, and of every biome. */
    private static void looks(MinecraftClient client) {
        SpriteAtlasTexture atlas = client.getSpriteAtlasTexture();
        Set<Sprite> all = new LinkedHashSet<Sprite>();
        try {
            for (Field f : SpriteAtlasTexture.class.getDeclaredFields()) {
                if (f.getType() == Map.class && !Modifier.isStatic(f.getModifiers())) {
                    f.setAccessible(true);
                    for (Object name : ((Map<?, ?>) f.get(atlas)).keySet()) {
                        all.add(atlas.getSprite((String) name));
                    }
                }
            }
        } catch (IllegalAccessException problem) {
            throw new IllegalStateException(problem);
        }
        read(client);
        Map<Sprite, Integer> colors = new HashMap<Sprite, Integer>();
        OUT.putInt(1);
        for (int id = 0; id < 256; id++) {
            Block block = Block.getById(id);
            for (int data = 0; data < 16; data++) {
                int kind = kind(block);
                if (kind == 0) {
                    OUT.putInt(0).putInt(0);
                    continue;
                }
                BlockState state;
                BakedModel model;
                try {
                    state = block.stateFromData(data);
                    model = client.getBlockRenderManager().getModels().getBakedModel(state);
                } catch (RuntimeException unused) {
                    // Not every number means something.
                    OUT.putInt(0).putInt(0);
                    continue;
                }
                Material material = block.getMaterial();
                int top;
                int side;
                int tint = 0;
                if (material == Material.WATER || material == Material.LAVA) {
                    String name = material == Material.WATER ? "water" : "lava";
                    top = side = color(atlas.getSprite("minecraft:blocks/" + name + "_still"), colors);
                    tint = kind == WATER ? 3 : 0;
                } else {
                    top = color(sprite(model, Direction.UP, all), colors);
                    // Snow is thin. From the side, the block below shows.
                    side = block instanceof SnowLayerBlock ? 0 : color(sprite(model, Direction.NORTH, all), colors);
                    if (block instanceof GrassBlock) {
                        tint = 1;
                    } else if (kind == LEAVES) {
                        // Oak leaves have the color of their biome. Spruce and birch have their own.
                        int own = block.getColor(state);
                        if (own == ((LeavesBlock) block).getColor()) {
                            tint = 2;
                        } else {
                            top = times(top, own);
                        }
                    }
                }
                OUT.putInt(kind << 24 | top).putInt(tint << 24 | side);
            }
        }
        sheet = null;
        BlockPos sea = new BlockPos(0, 64, 0);
        for (int id = 0; id < 256; id++) {
            Biome biome = Biome.getBiomeById(id, Biome.PLAINS);
            OUT.putInt(biome.getGrassColor(sea) & 0xffffff).putInt(biome.getFoliageColor(sea) & 0xffffff)
                    .putInt(biome.waterColor & 0xffffff);
        }
    }

    private static int kind(Block block) {
        if (block == null || block instanceof BarrierBlock) {
            return 0;
        }
        Material material = block.getMaterial();
        if (material == Material.WATER) {
            return WATER;
        }
        if (block instanceof LeavesBlock) {
            return LEAVES;
        }
        if (block instanceof LogBlock) {
            return LOG;
        }
        boolean fills = material == Material.LAVA || block instanceof SnowLayerBlock
                || block instanceof SlabBlock || block instanceof StairsBlock || block instanceof FarmlandBlock
                || material.blocksMovement() && material != Material.GLASS && block.isFullCube();
        return fills ? SOLID : 0;
    }

    /** What a side of a block shows. */
    private static Sprite sprite(BakedModel model, Direction side, Set<Sprite> all) {
        List<BakedQuad> quads = model.getByDirection(side);
        BakedQuad found = quads.isEmpty() ? null : quads.get(0);
        if (found == null) {
            for (BakedQuad each : model.getQuads()) {
                if (each.getFace() == side) {
                    found = each;
                    break;
                }
            }
        }
        if (found != null) {
            int[] corners = found.getVertexData();
            int size = corners.length / 4;
            float u = 0;
            float v = 0;
            for (int i = 0; i < 4; i++) {
                u += Float.intBitsToFloat(corners[i * size + 4]) / 4;
                v += Float.intBitsToFloat(corners[i * size + 5]) / 4;
            }
            for (Sprite each : all) {
                if (u >= each.getMinU() && u <= each.getMaxU() && v >= each.getMinV() && v <= each.getMaxV()) {
                    return each;
                }
            }
        }
        return model.getParticleSprite();
    }

    /** The sheet as the card has it, since the game lets go of its own copy. */
    private static ByteBuffer sheet;
    private static int wide;

    private static void read(MinecraftClient client) {
        client.getTextureManager().bindTexture(SpriteAtlasTexture.BLOCK_ATLAS_TEX);
        wide = GL11.glGetTexLevelParameteri(GL11.GL_TEXTURE_2D, 0, GL11.GL_TEXTURE_WIDTH);
        int tall = GL11.glGetTexLevelParameteri(GL11.GL_TEXTURE_2D, 0, GL11.GL_TEXTURE_HEIGHT);
        sheet = BufferUtils.createByteBuffer(wide * tall * 4);
        GL11.glPixelStorei(GL11.GL_PACK_ALIGNMENT, 4);
        GL11.glGetTexImage(GL11.GL_TEXTURE_2D, 0, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, sheet);
    }

    private static int color(Sprite sprite, Map<Sprite, Integer> known) {
        Integer old = known.get(sprite);
        if (old != null) {
            return old;
        }
        long[] sum = new long[3];
        int count = 0;
        for (int y = sprite.getY(); y < sprite.getY() + sprite.getHeight(); y++) {
            for (int x = sprite.getX(); x < sprite.getX() + sprite.getWidth(); x++) {
                int at = (y * wide + x) * 4;
                if (at + 4 <= sheet.capacity() && (sheet.get(at + 3) & 255) > 25) {
                    for (int i = 0; i < 3; i++) {
                        sum[i] += sheet.get(at + i) & 255;
                    }
                    count++;
                }
            }
        }
        int color = count == 0 ? 0x7f7f7f
                : (int) (sum[0] / count) << 16 | (int) (sum[1] / count) << 8 | (int) (sum[2] / count);
        known.put(sprite, color);
        return color;
    }

    private static int times(int a, int b) {
        int out = 0;
        for (int i = 0; i < 24; i += 8) {
            out |= (a >> i & 255) * (b >> i & 255) / 255 << i;
        }
        return out;
    }
}
