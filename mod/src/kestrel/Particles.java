package kestrel;

import java.lang.reflect.Field;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.block.Blocks;
import net.minecraft.block.TorchBlock;
import net.minecraft.block.material.Material;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.particle.BlockDustParticle;
import net.minecraft.client.particle.FireworksSparkParticle;
import net.minecraft.client.particle.Particle;
import net.minecraft.client.texture.Sprite;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Direction;

/**
 * Tells Kestrel what the game wants to show as particles, so that it can show
 * smoke, splinters and sparks that look real instead. Notes, hearts and other
 * signs that mean something stay as the game draws them.
 */
public final class Particles {
    // Kinds of our own, after the last one of the game.
    private static final int FLASH = 100;
    private static final int STEP = 101;
    private static final int WADE = 102;

    /** So many fit into one description of the world. */
    private static final int MOST = 600;
    private static final int WICKS = 128;
    private static final int FAR = 64;
    /** Blocks around the player where torches are looked for. */
    private static final int ACROSS = 40;
    private static final int LAYERS = 24;

    /** Kestrel shows them right now. */
    static boolean on;
    private static int kind = -1;
    private static Field spriteField;
    private static Field stateField;
    private static final List<Particle> BORN = new ArrayList<Particle>();
    private static final List<Integer> KINDS = new ArrayList<Integer>();
    /** Where everyone last left a mark, by entity. */
    private static Map<Integer, double[]> marks = new HashMap<Integer, double[]>();
    private static final Map<BlockPos, float[]> TORCHES = new LinkedHashMap<BlockPos, float[]>();
    private static Object world;
    private static int layer;
    private static boolean left;

    private Particles() {
    }

    /** The game is about to make a particle of this kind. */
    public static void kind(int id) {
        kind = id;
    }

    /** The game adds a particle. Answers whether Kestrel takes it over. */
    public static boolean take(Object particle) {
        int id = kind;
        kind = -1;
        if (particle instanceof BlockDustParticle) {
            id = 37;
        } else if (particle instanceof FireworksSparkParticle.Explosion) {
            id = 3;
        } else if (particle instanceof FireworksSparkParticle.Flash) {
            id = FLASH;
        } else if (particle instanceof FireworksSparkParticle.FireworkParticle) {
            return false; // It has to keep going to set off the others.
        }
        if (!on || !taken(id)) {
            return false;
        }
        if (BORN.size() < MOST) {
            // Its color may only be set after this.
            BORN.add((Particle) particle);
            KINDS.add(id);
        }
        return true;
    }

    private static boolean taken(int id) {
        switch (id) {
            case 23: // note
            case 28: // footstep
            case 34: // heart
            case 35: // barrier
            case 40: // take
            case 41: // elder guardian
                return false;
            default:
                return id >= 0;
        }
    }

    /** Forget what belongs to another world or was never shown. */
    static void clear() {
        BORN.clear();
        KINDS.clear();
        TORCHES.clear();
        marks.clear();
    }

    /** What kind of thing it is, by how it breaks. The numbers are those of `stuff` in Kestrel. */
    private static int stuff(BlockState state) {
        Block block = state.getBlock();
        Material m = block.getMaterial();
        if (m == Material.GRASS || m == Material.DIRT || m == Material.CLAY) {
            return 1;
        }
        if (m == Material.SAND) {
            return 2;
        }
        if (m == Material.SNOW || m == Material.SNOW_LAYER) {
            return 3;
        }
        if (m == Material.WOOD) {
            return 4;
        }
        if (m == Material.IRON || m == Material.ANVIL) {
            return 5;
        }
        if (m == Material.GLASS || m == Material.REDSTONE_LAMP || m == Material.ICE || m == Material.PACKED_ICE) {
            return 6;
        }
        if (m == Material.FOLIAGE || m == Material.PLANT || m == Material.REPLACEABLE_PLANT
                || m == Material.CACTUS || m == Material.PUMPKIN) {
            return 7;
        }
        if (m == Material.WOOL || m == Material.CARPET || m == Material.COBWEB || m == Material.SPONGE
                || m == Material.CAKE) {
            return 8;
        }
        return m == Material.WATER ? 9 : 0;
    }

    private static void write(ByteBuffer b, int id, int stuff, double x, double y, double z,
            double vx, double vy, double vz, float red, float green, float blue, Sprite sprite) {
        b.putInt(id).putInt(stuff);
        double[] at = {x, y, z};
        for (double n : at) {
            b.putInt((int) Math.floor(n));
        }
        for (double n : at) {
            b.putFloat((float) (n - Math.floor(n)));
        }
        b.putFloat((float) vx).putFloat((float) vy).putFloat((float) vz);
        b.putFloat(red).putFloat(green).putFloat(blue);
        b.putFloat(sprite == null ? -1 : (sprite.getMinU() + sprite.getMaxU()) / 2);
        b.putFloat(sprite == null ? -1 : (sprite.getMinV() + sprite.getMaxV()) / 2);
    }

    /** Describe everything that happened since the last frame, and all flames of torches. */
    static void tell(MinecraftClient client, Entity eye, ByteBuffer b) throws IllegalAccessException {
        if (world != client.world) {
            world = client.world;
            clear();
        }
        if (!on) {
            clear();
            b.putInt(0).putInt(0);
            return;
        }
        if (spriteField == null) {
            stateField = World.field(BlockDustParticle.class, BlockState.class);
            spriteField = World.field(Particle.class, Sprite.class);
        }
        int place = b.position();
        int count = 0;
        b.putInt(0);
        for (int i = 0; i < BORN.size(); i++) {
            count += born(client.world, eye, BORN.get(i), KINDS.get(i), b) ? 1 : 0;
        }
        BORN.clear();
        KINDS.clear();
        count += steps(client.world, eye, b);
        b.putInt(place, count);
        torches(client.world, eye);
        b.putInt(TORCHES.size());
        for (Map.Entry<BlockPos, float[]> torch : TORCHES.entrySet()) {
            BlockPos at = torch.getKey();
            b.putInt(at.getX()).putInt(at.getY()).putInt(at.getZ());
            for (float n : torch.getValue()) {
                b.putFloat(n);
            }
        }
    }

    private static boolean born(ClientWorld world, Entity eye, Particle p, int id, ByteBuffer b)
            throws IllegalAccessException {
        double[] at = {p.x, p.y, p.z};
        if (eye.squaredDistanceTo(at[0], at[1], at[2]) > 96 * 96) {
            return false;
        }
        double[] speed = {p.velocityX, p.velocityY, p.velocityZ};
        float[] color = {p.getRed(), p.getGreen(), p.getBlue()};
        int stuff = 0;
        if (id == 25) {
            // This one starts at the end of its way.
            for (int i = 0; i < 3; i++) {
                at[i] -= speed[i];
            }
        } else if (id != 24) {
            for (int i = 0; i < 3; i++) {
                speed[i] *= 20;
            }
        }
        if (id == 37) {
            stuff = stuff((BlockState) stateField.get(p));
            // The game darkens them, since it has no light for them.
            for (int i = 0; i < 3; i++) {
                color[i] = Math.min(1, color[i] / 0.6f);
            }
        } else if (id == 36) {
            stuff = 8;
        } else if (id == 26) {
            BlockPos cell = new BlockPos(at[0], at[1], at[2]);
            if (light(world, cell)) {
                return false; // It burns all the time.
            }
        }
        boolean piece = id == 37 || id == 36 || id == 33;
        write(b, id, stuff, at[0], at[1], at[2], speed[0], speed[1], speed[2], color[0], color[1], color[2],
                piece ? (Sprite) spriteField.get(p) : null);
        return true;
    }

    /** Dust, grains and drops from everyone who walks nearby. */
    private static int steps(ClientWorld world, Entity eye, ByteBuffer b) {
        Map<Integer, double[]> now = new HashMap<Integer, double[]>();
        int count = 0;
        for (Object each : world.loadedEntities) {
            if (!(each instanceof LivingEntity)) {
                continue;
            }
            LivingEntity one = (LivingEntity) each;
            if (one.vehicle != null || one.isInvisible() || one.squaredDistanceTo(eye) > 24 * 24) {
                continue;
            }
            double[] last = marks.get(one.getEntityId());
            double[] here = {one.x, one.y, one.z};
            now.put(one.getEntityId(), last == null ? here : last);
            if (last == null) {
                continue;
            }
            double dx = here[0] - last[0];
            double dz = here[2] - last[2];
            double far = Math.sqrt(dx * dx + dz * dz);
            if (far < Math.max(0.35, Math.min(0.85, one.width * 1.4))) {
                continue;
            }
            now.put(one.getEntityId(), here);
            if (far > 4 || one.isSneaking() || count >= 24) {
                continue;
            }
            double vx = (one.x - one.prevX) * 20;
            double vz = (one.z - one.prevZ) * 20;
            BlockPos feet = new BlockPos(one.x, one.y + 0.05, one.z);
            if (world.getBlockState(feet).getBlock().getMaterial() == Material.WATER) {
                BlockPos top = feet;
                while (top.getY() < feet.getY() + one.height
                        && world.getBlockState(top.up()).getBlock().getMaterial() == Material.WATER) {
                    top = top.up();
                }
                // Nothing breaks the surface when all of it is below.
                if (top.getY() + 0.9 < one.y + one.height) {
                    write(b, WADE, 9, one.x, top.getY() + 0.9, one.z, vx, 0, vz, 1, 1, 1, null);
                    count++;
                }
                continue;
            }
            if (!one.onGround) {
                continue;
            }
            BlockPos ground = feet;
            BlockState state = world.getBlockState(feet);
            if (state.getBlock() != Blocks.SNOW_LAYER && state.getBlock() != Blocks.CARPET) {
                ground = new BlockPos(one.x, one.y - 0.2, one.z);
                state = world.getBlockState(ground);
            }
            Block block = state.getBlock();
            if (block == Blocks.AIR || block.getBlockType() < 0) {
                continue;
            }
            // Left and right foot, by turns.
            left = !left;
            double side = Math.min(0.13, one.width * 0.2) * (left ? 1 : -1);
            double x = one.x - dz / far * side;
            double z = one.z + dx / far * side;
            Sprite sprite = MinecraftClient.getInstance().getBlockRenderManager().getModels().getParticleSprite(state);
            int tint = block == Blocks.GRASS ? 0xffffff : block.getBlendColor(world, ground);
            boolean wet = world.hasRain(new BlockPos(one.x, one.y + 0.5, one.z));
            write(b, STEP, wet ? 9 : stuff(state), x, one.y + 0.03, z, vx, 0, vz,
                    (tint >> 16 & 255) / 255f, (tint >> 8 & 255) / 255f, (tint & 255) / 255f, sprite);
            count++;
        }
        marks = now;
        return count;
    }

    /** Remember the torch in this cell, if there is one. */
    private static boolean light(ClientWorld world, BlockPos at) {
        BlockState state = world.getBlockState(at);
        if (state.getBlock() != Blocks.TORCH) {
            return false;
        }
        if (TORCHES.size() < WICKS && !TORCHES.containsKey(at)) {
            Direction way = (Direction) state.get(TorchBlock.FACING);
            // As in the game, a bit lower: that is where its flame starts.
            float[] wick = {0.5f, 0.64f, 0.5f};
            if (way.getAxis().isHorizontal()) {
                wick[0] -= 0.27f * way.getOffsetX();
                wick[1] += 0.19f;
                wick[2] -= 0.27f * way.getOffsetZ();
            }
            TORCHES.put(at, wick);
        }
        return true;
    }

    private static void torches(ClientWorld world, Entity eye) {
        for (Iterator<BlockPos> all = TORCHES.keySet().iterator(); all.hasNext();) {
            BlockPos at = all.next();
            if (eye.squaredDistanceTo(at.getX(), at.getY(), at.getZ()) > FAR * FAR
                    || world.getBlockState(at).getBlock() != Blocks.TORCH) {
                all.remove();
            }
        }
        // The rest shows up one layer after the other, from the middle.
        layer = (layer + 1) % (LAYERS * 2);
        int y = (int) Math.floor(eye.y) + (layer % 2 == 0 ? layer / 2 : -(layer + 1) / 2);
        if (y < 0 || y > 255) {
            return;
        }
        int cx = (int) Math.floor(eye.x);
        int cz = (int) Math.floor(eye.z);
        BlockPos.Mutable at = new BlockPos.Mutable();
        for (int x = -ACROSS; x <= ACROSS; x++) {
            for (int z = -ACROSS; z <= ACROSS; z++) {
                at.setPosition(cx + x, y, cz + z);
                if (world.getBlockState(at).getBlock() == Blocks.TORCH) {
                    light(world, new BlockPos(cx + x, y, cz + z));
                }
            }
        }
    }
}
