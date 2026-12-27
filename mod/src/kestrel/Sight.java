package kestrel;

import java.util.Map;
import java.util.WeakHashMap;
import net.minecraft.block.entity.BannerBlockEntity;
import net.minecraft.block.entity.BlockEntity;
import net.minecraft.block.entity.ChestBlockEntity;
import net.minecraft.block.entity.EnderChestBlockEntity;
import net.minecraft.block.entity.SignBlockEntity;
import net.minecraft.block.entity.SkullBlockEntity;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.entity.EntityRenderer;
import net.minecraft.client.render.entity.LivingEntityRenderer;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Box;
import net.minecraft.util.math.MathHelper;

/**
 * Leaves out creatures behind solid ground. The game draws every one in a visible
 * section, also those on the other side of a wall. Their names stay, since the game
 * shows them through walls.
 */
public final class Sight {
    /** How long something that was seen isn't looked at again, in nanoseconds. */
    private static final long REST = 250000000L;
    /** The same for something hidden. Looking costs as much as drawing, so it only pays off now and then. */
    private static final long DARK = 40000000L;
    /** Closer things are always drawn. */
    private static final double NEAR = 4;
    /** When to look again. Below zero for those that were hidden. */
    private static final Map<Entity, Long> SEEN = new WeakHashMap<Entity, Long>();
    private static final long BEGAN = System.nanoTime();
    static int hidden;
    /** When the game last found each in the picture, also behind a wall. */
    private static final Map<Entity, Long> DRAWN = new WeakHashMap<Entity, Long>();

    /** Whether the player has this creature in view: no player, nothing invisible and nothing behind a wall. */
    static boolean seen(LivingEntity who) {
        MinecraftClient client = MinecraftClient.getInstance();
        Entity eye = client.getCameraEntity();
        Long when = DRAWN.get(who);
        return eye != null && when != null && System.nanoTime() - when < 500000000L && !who.isInvisible() && who.isAlive()
                && !(who instanceof net.minecraft.entity.player.PlayerEntity)
                && !(who instanceof net.minecraft.entity.decoration.ArmorStandEntity)
                && visible(client.world, who.getBoundingBox(), eye.x, eye.y + eye.getEyeHeight(), eye.z);
    }

    private Sight() {}

    /** Whether to draw it, once the game found it in the picture. The place is the camera's. */
    public static boolean draws(boolean usual, Object which, double x, double y, double z) {
        MinecraftClient client = MinecraftClient.getInstance();
        Entity entity = (Entity) which;
        if (usual) {
            DRAWN.put(entity, System.nanoTime());
        }
        if (Free.on()) {
            return usual && !Free.hides(entity);
        }
        if (usual && client.player != null && Extras.leaves(entity, x, y, z)) {
            return false;
        }
        // shortcut: only in first person, where the camera is the eye. Third person needs the camera's own place.
        if (!usual || !World.flat && !World.wanted || client.options.perspective != 0 || client.world == null
                || entity.ignoreCameraFrustum || client.getEntityRenderManager().getRenderHitboxes()
                || client.getCameraEntity() == null || client.player.isSpectator()) {
            return usual;
        }
        long now = System.nanoTime() - BEGAN;
        Long last = SEEN.get(entity);
        if (last == null || now > Math.abs(last)) {
            boolean shown = visible(client.world, entity.getBoundingBox(), x,
                    y + client.getCameraEntity().getEyeHeight(), z);
            // Not all of them in the same frame.
            last = shown ? now + REST : -now - DARK - entity.getEntityId() % 8 * 2000000L;
            SEEN.put(entity, last);
        }
        if (last > 0) {
            return true;
        }
        hidden++;
        EntityRenderer<Entity> by = client.getEntityRenderManager().getRenderer(entity);
        if (entity instanceof LivingEntity && by instanceof LivingEntityRenderer) {
            name(by, (LivingEntity) entity, x, y, z);
        }
        return false;
    }

    private static final Map<BlockEntity, Long> CHESTS = new WeakHashMap<BlockEntity, Long>();

    /** Whether a chest, sign, head or the like is behind solid ground. */
    static boolean walled(Object which) {
        MinecraftClient client = MinecraftClient.getInstance();
        Entity eye = client.getCameraEntity();
        if (!World.flat && !World.wanted || client.options.perspective != 0 || client.world == null || eye == null
                || client.player == null || client.player.isSpectator()
                || !(which instanceof ChestBlockEntity || which instanceof EnderChestBlockEntity
                || which instanceof SignBlockEntity || which instanceof SkullBlockEntity
                || which instanceof BannerBlockEntity)) {
            return false;
        }
        BlockEntity chest = (BlockEntity) which;
        long now = System.nanoTime() - BEGAN;
        Long last = CHESTS.get(chest);
        if (last == null || now > Math.abs(last)) {
            BlockPos at = chest.getPos();
            boolean shown = visible(client.world, new Box(at.getX(), at.getY(), at.getZ(), at.getX() + 1, at.getY() + 1,
                    at.getZ() + 1), eye.x, eye.y + eye.getEyeHeight(), eye.z);
            last = shown ? now + REST : -now - DARK - (at.getX() + at.getZ() & 7) * 2000000L;
            CHESTS.put(chest, last);
        }
        hidden += last > 0 ? 0 : 1;
        return last <= 0;
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static void name(EntityRenderer by, LivingEntity entity, double x, double y, double z) {
        float part = Plugins.part;
        ((LivingEntityRenderer) by).method_10256(entity,
                entity.prevTickX + (entity.x - entity.prevTickX) * part - x,
                entity.prevTickY + (entity.y - entity.prevTickY) * part - y,
                entity.prevTickZ + (entity.z - entity.prevTickZ) * part - z);
    }

    /** Whether a line from the eye reaches any of many points of the box. */
    static boolean visible(ClientWorld world, Box box, double x, double y, double z) {
        // Items in hands, armor and the steps between two ticks stand out a bit.
        Box around = box.expand(0.5, 0.25, 0.5);
        double dx = Math.max(0, Math.max(around.minX - x, x - around.maxX));
        double dy = Math.max(0, Math.max(around.minY - y, y - around.maxY));
        double dz = Math.max(0, Math.max(around.minZ - z, z - around.maxZ));
        double far = dx * dx + dy * dy + dz * dz;
        // The game divides by zero for an arrow that hits exactly where it is, so its place is no
        // number. No line ever gets there.
        if (!(far >= NEAR * NEAR && far < 1e9)) {
            return true;
        }
        int wide = steps(around.maxX - around.minX);
        int high = steps(around.maxY - around.minY);
        int deep = steps(around.maxZ - around.minZ);
        BlockPos.Mutable at = new BlockPos.Mutable();
        for (int j = high; j >= 0; j--) {
            for (int i = 0; i <= wide; i++) {
                for (int k = 0; k <= deep; k++) {
                    if (reaches(world, at, around, x, y, z, around.minX + (around.maxX - around.minX) * i / wide,
                            around.minY + (around.maxY - around.minY) * j / high,
                            around.minZ + (around.maxZ - around.minZ) * k / deep)) {
                        return true;
                    }
                }
            }
        }
        return false;
    }

    private static int steps(double size) {
        return Math.max(1, Math.min(8, MathHelper.ceil((float) (size / 0.5))));
    }

    /** Go from block to block along the line. Blocks that the box touches don't count. */
    private static boolean reaches(ClientWorld world, BlockPos.Mutable at, Box box, double x, double y, double z,
            double tox, double toy, double toz) {
        double dx = tox - x;
        double dy = toy - y;
        double dz = toz - z;
        int bx = MathHelper.floor(x);
        int by = MathHelper.floor(y);
        int bz = MathHelper.floor(z);
        int sx = dx > 0 ? 1 : -1;
        int sy = dy > 0 ? 1 : -1;
        int sz = dz > 0 ? 1 : -1;
        double ex = dx == 0 ? 9 : Math.abs(1 / dx);
        double ey = dy == 0 ? 9 : Math.abs(1 / dy);
        double ez = dz == 0 ? 9 : Math.abs(1 / dz);
        double nx = dx == 0 ? 9 : ((dx > 0 ? bx + 1 - x : x - bx) * ex);
        double ny = dy == 0 ? 9 : ((dy > 0 ? by + 1 - y : y - by) * ey);
        double nz = dz == 0 ? 9 : ((dz > 0 ? bz + 1 - z : z - bz) * ez);
        while (true) {
            if (nx <= ny && nx <= nz) {
                if (nx >= 1) {
                    return true;
                }
                nx += ex;
                bx += sx;
            } else if (ny <= nz) {
                if (ny >= 1) {
                    return true;
                }
                ny += ey;
                by += sy;
            } else {
                if (nz >= 1) {
                    return true;
                }
                nz += ez;
                bz += sz;
            }
            if (bx + 1 > box.minX && bx < box.maxX && by + 1 > box.minY && by < box.maxY && bz + 1 > box.minZ
                    && bz < box.maxZ) {
                return true;
            }
            if (world.getBlockState(at.setPosition(bx, by, bz)).getBlock().hasTransparency()) {
                return false;
            }
        }
    }
}
