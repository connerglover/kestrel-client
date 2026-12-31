package kestrel;

import java.lang.reflect.Constructor;
import java.util.ArrayList;
import java.util.BitSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.BaseFrustum;
import net.minecraft.client.render.BuiltChunkStorage;
import net.minecraft.client.render.CullingCameraView;
import net.minecraft.client.render.WorldRenderer;
import net.minecraft.client.render.chunk.ChunkBuilder;
import net.minecraft.client.render.world.AbstractChunkRenderManager;
import net.minecraft.client.world.BuiltChunk;
import net.minecraft.client.world.ChunkAssemblyHelper;
import net.minecraft.entity.Entity;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Direction;
import net.minecraft.util.math.MathHelper;
import net.minecraft.world.chunk.Chunk;
import net.minecraft.world.chunk.ClientChunkProvider;
import org.lwjgl.util.vector.Vector3f;

/**
 * Finds the sections of terrain in the picture. The game's own search makes
 * several objects for every section each time the camera moves, which takes most
 * of a frame when the player sees far. This one finds the same sections in the
 * same order.
 */
public final class Terrain {
    private static final Class<?> IN = WorldRenderer.class;
    private static final Direction[] SIDES = Direction.values();
    /** Nothing was entered from here. */
    private static final int START = -1;

    static BuiltChunkStorage storage;
    /** What the game keeps for each visible section, made once. */
    private static Object[] infos;
    private static Constructor<?> maker;
    /** The search that came to a section last, and which section is next. */
    private static int[] seen;
    private static int turn;
    static int[] queue;
    static int count;
    /** The answer of the last search, in the order of the queue. */
    static List<Object> found;
    /** The way into each section of the queue, and every way that led there. */
    private static byte[] entered;
    private static byte[] ways;

    /** Which sides the eye can look out of its own section through. */
    private static Set<Direction> open;
    private static BlockPos openAt;
    private static ChunkAssemblyHelper openIn;

    private static final double[] planes = new double[24];
    private static final double[] offset = new double[3];

    /** The setting's place, and how far the server sends chunks, or 0 while that isn't known. */
    static int match;
    private static int sent;
    private static Object sentIn;
    private static boolean settled;
    private static long looked;
    private static int last;
    private static int same;

    private Terrain() {}

    /** Takes the place of the player's render distance where the game keeps or searches terrain. */
    public static int distance(int own) {
        return sent > 0 && Plugins.on(match) ? Math.min(own, sent) : own;
    }

    /**
     * Finds out how far the server sends chunks. 1.8.9 servers don't say, so this looks at what came.
     * A change builds all terrain again, so it only becomes less when nothing new comes, once in each world and after it grew.
     */
    static void server(MinecraftClient client, boolean plays) {
        if (!plays || client.isIntegratedServerRunning() || Replay.on()) {
            sent = 0;
            sentIn = null;
            return;
        }
        long now = System.nanoTime();
        if (sentIn != client.world) {
            sentIn = client.world;
            settled = false;
            last = same = 0;
        } else if (now - looked < 500000000L) {
            return;
        }
        looked = now;
        List<Chunk> all = Reach.get(client.world.getChunkProvider(), ClientChunkProvider.class, "d");
        int[] places = new int[all.size() * 2];
        int n = 0;
        for (Chunk chunk : all) {
            places[n++] = chunk.chunkX;
            places[n++] = chunk.chunkZ;
        }
        int far = reach(places, MathHelper.floor(client.player.x) >> 4, MathHelper.floor(client.player.z) >> 4);
        same = far == last ? same + 1 : 0;
        if (sent > 0 && Math.min(far, last) > sent) {
            sent = Math.min(far, last);
            // After a long teleport, the old chunks are still here for a moment.
            settled = false;
            same = 0;
        } else if (!settled && far > 0 && same >= 6) {
            settled = true;
            sent = far;
        }
        last = far;
    }

    /**
     * How far to look so that every chunk shows. One more than the server's distance, since the
     * player can be a chunk away from where the server last counted from.
     */
    static int reach(int[] places, int x, int z) {
        if (places.length == 0) {
            return 0;
        }
        int[] least = {Integer.MAX_VALUE, Integer.MAX_VALUE};
        int[] most = {Integer.MIN_VALUE, Integer.MIN_VALUE};
        for (int i = 0; i < places.length; i++) {
            least[i & 1] = Math.min(least[i & 1], places[i]);
            most[i & 1] = Math.max(most[i & 1], places[i]);
        }
        int half = (Math.max(most[0] - least[0], most[1] - least[1]) + 1) / 2 + 1;
        int away = Math.max(Math.max(most[0] - x, x - least[0]), Math.max(most[1] - z, z - least[1]));
        // Some servers leave out empty chunks, and then the player isn't in the middle.
        return Math.max(2, away > half + 1 ? away : half);
    }

    private static <T> T get(Object of, String name) {
        return Reach.get(of, IN, name);
    }

    /** Takes the place of the game's setupTerrain. Answers whether it did. */
    public static boolean setup(Object of, Object eye, double part, Object view, boolean spectator) {
        if (!World.wanted && !World.flat || !(view instanceof CullingCameraView) || get(of, "V") != null) {
            return false;
        }
        some = null;
        WorldRenderer renderer = (WorldRenderer) of;
        MinecraftClient client = MinecraftClient.getInstance();
        Entity entity = (Entity) eye;
        if (distance(client.options.viewDistance) != Terrain.<Integer>get(of, "P")) {
            renderer.reload();
        }
        BuiltChunkStorage chunks = get(of, "o");
        double x = entity.x - Terrain.<Double>get(of, "C");
        double y = entity.y - Terrain.<Double>get(of, "D");
        double z = entity.z - Terrain.<Double>get(of, "E");
        if (Terrain.<Integer>get(of, "F") != entity.chunkX || Terrain.<Integer>get(of, "G") != entity.chunkY
                || Terrain.<Integer>get(of, "H") != entity.chunkZ || x * x + y * y + z * z > 16) {
            Reach.set(of, IN, "C", entity.x);
            Reach.set(of, IN, "D", entity.y);
            Reach.set(of, IN, "E", entity.z);
            Reach.set(of, IN, "F", entity.chunkX);
            Reach.set(of, IN, "G", entity.chunkY);
            Reach.set(of, IN, "H", entity.chunkZ);
            chunks.updateCameraPosition(entity.x, entity.z);
        }
        x = entity.prevTickX + (entity.x - entity.prevTickX) * part;
        y = entity.prevTickY + (entity.y - entity.prevTickY) * part;
        z = entity.prevTickZ + (entity.z - entity.prevTickZ) * part;
        Terrain.<AbstractChunkRenderManager>get(of, "O").setViewPos(x, y, z);

        Set<BuiltChunk> waiting = get(of, "l");
        BlockPos head = new BlockPos(x, y + entity.getEyeHeight(), z);
        boolean look = found == null || get(of, "m") != found || opened
                || (World.flat ? !head.equals(from) || !covers(5, 0.5, new double[] {x, y, z})
                : entity.x != Terrain.<Double>get(of, "I") || entity.y != Terrain.<Double>get(of, "J")
                || entity.z != Terrain.<Double>get(of, "K") || entity.pitch != Terrain.<Double>get(of, "L")
                || entity.yaw != Terrain.<Double>get(of, "M"));
        Reach.set(of, IN, "I", entity.x);
        Reach.set(of, IN, "J", entity.y);
        Reach.set(of, IN, "K", entity.z);
        Reach.set(of, IN, "L", (double) entity.pitch);
        Reach.set(of, IN, "M", (double) entity.yaw);
        int[] at = {MathHelper.floor(x / 16), MathHelper.floor(y / 16), MathHelper.floor(z / 16)};
        if (look) {
            from = head;
            opened = false;
            search(client, renderer, chunks, entity, part, view, spectator, head, at);
            Reach.set(of, IN, "m", found);
        }

        ChunkBuilder builder = get(of, "N");
        builder.clear();
        if (!look && !dirty && waiting.isEmpty()) {
            // Thousands of sections, and none of them waits.
            return true;
        }
        dirty = false;
        Set<BuiltChunk> next = new LinkedHashSet<BuiltChunk>();
        for (int i = 0; i < count; i++) {
            BuiltChunk chunk = chunks.chunks[queue[i]];
            if (!chunk.method_10173() && (waiting.isEmpty() || !waiting.contains(chunk))) {
                continue;
            }
            BlockPos pos = chunk.getPos();
            if (Math.abs(at[0] * 16 - pos.getX()) <= 16 && Math.abs(at[1] * 16 - pos.getY()) <= 16
                    && Math.abs(at[2] * 16 - pos.getZ()) <= 16) {
                builder.upload(chunk);
                chunk.method_10162(false);
            } else {
                next.add(chunk);
            }
        }
        next.addAll(waiting);
        Reach.set(of, IN, "l", next);
        Reach.set(of, IN, "ac", false);
        return true;
    }

    /** How far around the picture a search looks, in degrees and blocks, so that its answer holds for a while. */
    private static final double SIDE = Math.tan(Math.toRadians(10));
    private static final double ROOM = 1;
    private static BlockPos from;
    /** Whether a section changed since all of them were asked. */
    private static volatile boolean dirty;

    /**
     * Whether a section can be seen through differently since the last search, or the game wants a new one. It also asks
     * for one after each section it built, which changes nothing about where the others are.
     */
    private static volatile boolean opened;

    /** Whether a section was built since `World` asked all visible ones. */
    static volatile boolean fresh;

    public static void look() {
        opened = true;
    }

    /** A section was built. An empty one says nothing else to the game. */
    public static void built(Object section, Object made) {
        BuiltChunk chunk = (BuiltChunk) section;
        ChunkAssemblyHelper old = chunk.method_10170();
        ChunkAssemblyHelper now = (ChunkAssemblyHelper) made;
        // The game does this next, but the search must not come in between.
        chunk.field_11070 = now;
        fresh = true;
        for (Direction from : SIDES) {
            for (Direction to : SIDES) {
                if (old.isVisibleThrough(from, to) != now.isVisibleThrough(from, to)) {
                    opened = true;
                    return;
                }
            }
        }
    }

    public static void dirty() {
        dirty = true;
    }

    /** The camera of the last search: its view, lens and place. */
    private static final float[] sight = new float[18];
    private static final double[] stood = new double[3];

    /** Turn the four sides of the picture outward. Nothing is too near or too far. */
    private static void widen() {
        for (int side = 0; side < 16; side += 4) {
            for (int axis = 0; axis < 3; axis++) {
                planes[side + axis] += planes[20 + axis] * SIDE;
            }
            planes[side + 3] += ROOM;
        }
        for (int i = 16; i < 24; i++) {
            planes[i] = i % 4 == 3 ? 1 : 0;
        }
        System.arraycopy(Eye.VIEW, 0, sight, 0, 16);
        sight[16] = Eye.LENS[0];
        sight[17] = Eye.LENS[5];
    }

    /** Whether the last search still has everything that the camera sees now, after it turned and moved this much at most. */
    static boolean covers(double degrees, double blocks, double[] at) {
        double same = 0;
        double then = 0;
        double now = 0;
        for (int i = 0; i < 12; i++) {
            if (i % 4 < 3) {
                same += sight[i] * Eye.VIEW[i];
                then += sight[i] * sight[i];
                now += Eye.VIEW[i] * Eye.VIEW[i];
            }
        }
        double x = at[0] - stood[0];
        double y = at[1] - stood[1];
        double z = at[2] - stood[2];
        // Nausea stretches the view, and then every frame needs its own search.
        return Math.abs(then - 3) < 0.01 && Math.abs(now - 3) < 0.01
                && (same - 1) / 2 > Math.cos(Math.toRadians(degrees))
                && x * x + y * y + z * z < blocks * blocks
                && Eye.LENS[0] > sight[16] * 0.98 && Eye.LENS[5] > sight[17] * 0.98;
    }

    private static void fit(BuiltChunkStorage chunks) {
        if (storage == chunks) {
            return;
        }
        storage = chunks;
        int all = chunks.chunks.length;
        infos = new Object[all];
        seen = new int[all];
        queue = new int[all];
        entered = new byte[all];
        ways = new byte[all];
        turn = 0;
        openAt = null;
    }

    private static Object info(WorldRenderer renderer, int i) {
        if (infos[i] == null) {
            try {
                if (maker == null) {
                    for (Constructor<?> each : Class.forName(IN.getName() + "$a", false, IN.getClassLoader())
                            .getDeclaredConstructors()) {
                        if (each.getParameterTypes().length == 4) {
                            each.setAccessible(true);
                            maker = each;
                        }
                    }
                }
                infos[i] = maker.newInstance(renderer, storage.chunks[i], null, 0);
            } catch (ReflectiveOperationException problem) {
                throw new IllegalStateException(problem);
            }
        }
        return infos[i];
    }

    private static void search(MinecraftClient client, WorldRenderer renderer, BuiltChunkStorage chunks,
            Entity entity, double part, Object view, boolean spectator, BlockPos head, int[] at) {
        fit(chunks);
        BaseFrustum frustum = Reach.get(view, CullingCameraView.class, "a");
        for (int i = 0; i < 24; i++) {
            planes[i] = frustum.homogeneousCoordinates[i / 4][i % 4];
        }
        if (World.flat) {
            widen();
        }
        String[] names = {"b", "c", "d"};
        for (int i = 0; i < 3; i++) {
            offset[i] = Reach.<Double>get(view, CullingCameraView.class, names[i]);
            stood[i] = offset[i];
        }
        int wide = Reach.<Integer>get(chunks, BuiltChunkStorage.class, "d");
        int deep = Reach.<Integer>get(chunks, BuiltChunkStorage.class, "e");
        int far = distance(client.options.viewDistance);
        found = new ArrayList<Object>(1024);
        boolean hides = client.chunkCullingEnabled;
        turn++;
        int end = 0;
        int hx = head.getX() >> 4;
        int hy = head.getY() >> 4;
        int hz = head.getZ() >> 4;
        if (hy >= 0 && hy < 16) {
            int i = index(hx, hy, hz, wide, deep);
            BuiltChunk chunk = chunks.chunks[i];
            if (!head.equals(openAt) || openIn != chunk.method_10170()) {
                openAt = head;
                openIn = chunk.method_10170();
                open = Reach.call(renderer, IN, "c", new Class<?>[] {BlockPos.class}, head);
            }
            boolean shut = open.isEmpty();
            if (open.size() == 1) {
                Vector3f way = Reach.call(renderer, IN, "a", new Class<?>[] {Entity.class, double.class}, entity,
                        part);
                shut = open.contains(Direction.getFacing(way.x, way.y, way.z).getOpposite());
            }
            if (shut && !spectator) {
                seen[i] = turn;
                queue[0] = i;
                count = 1;
                found.add(info(renderer, i));
                return;
            }
            if (spectator && client.world.getBlockState(head).getBlock().hasTransparency()) {
                hides = false;
            }
            seen[i] = turn;
            entered[0] = START;
            ways[0] = 0;
            queue[end++] = i;
        } else {
            // From above or below the world, sight comes in through all of its first layer.
            int layer = head.getY() > 0 ? 15 : 0;
            for (int x = -far; x <= far; x++) {
                for (int z = -far; z <= far; z++) {
                    int i = index(x, layer, z, wide, deep);
                    if (seen[i] != turn && inside(chunks.chunks[i].getPos())) {
                        seen[i] = turn;
                        entered[end] = START;
                        ways[end] = 0;
                        queue[end++] = i;
                    }
                }
            }
        }
        for (int now = 0; now < end; now++) {
            int i = queue[now];
            BuiltChunk chunk = chunks.chunks[i];
            found.add(info(renderer, i));
            BlockPos pos = chunk.getPos();
            int cx = pos.getX() >> 4;
            int cy = pos.getY() >> 4;
            int cz = pos.getZ() >> 4;
            ChunkAssemblyHelper made = chunk.method_10170();
            for (int side = 0; side < 6; side++) {
                if (hides && ((ways[now] >> (side ^ 1) & 1) != 0
                        || entered[now] != START && !made.isVisibleThrough(SIDES[entered[now] ^ 1], SIDES[side]))) {
                    continue;
                }
                int way = (side & 1) * 2 - 1;
                int x = side > 3 ? cx + way : cx;
                int y = side < 2 ? cy + way : cy;
                int z = side == 2 || side == 3 ? cz + way : cz;
                if (y < 0 || y > 15 || Math.abs(x - at[0]) > far || Math.abs(z - at[2]) > far) {
                    continue;
                }
                int to = index(x, y, z, wide, deep);
                if (seen[to] == turn) {
                    continue;
                }
                seen[to] = turn;
                if (inside(chunks.chunks[to].getPos())) {
                    entered[end] = (byte) side;
                    ways[end] = (byte) (ways[now] | 1 << side);
                    queue[end++] = to;
                }
            }
        }
        count = end;
    }

    /** Sparrow has those already, see `World.layers`. */
    public static List<?> glass(List<?> all) {
        return World.plain ? java.util.Collections.emptyList() : all;
    }

    private static List<Object> some;

    /**
     * The visible sections with creatures, chests or the like in them. The game
     * would look through all it sees, twice.
     */
    public static List<?> busy(List<?> all) {
        if (!World.flat || all != found || World.things.length != storage.chunks.length) {
            return all;
        }
        if (some != null) {
            return some;
        }
        int wide = Reach.<Integer>get(storage, BuiltChunkStorage.class, "d");
        int deep = Reach.<Integer>get(storage, BuiltChunkStorage.class, "e");
        WorldRenderer renderer = MinecraftClient.getInstance().worldRenderer;
        // Sections in the picture have this turn's number. A bit marks those already listed.
        BitSet listed = new BitSet(infos.length);
        some = new ArrayList<Object>();
        for (Object each : MinecraftClient.getInstance().world.loadedEntities) {
            Entity entity = (Entity) each;
            if (entity.chunkY < 0 || entity.chunkY > 15) {
                continue;
            }
            int i = index(entity.chunkX, entity.chunkY, entity.chunkZ, wide, deep);
            if (seen[i] == turn && !listed.get(i)) {
                listed.set(i);
                some.add(info(renderer, i));
            }
        }
        for (int i = World.busy.nextSetBit(0); i >= 0; i = World.busy.nextSetBit(i + 1)) {
            if (!listed.get(i)) {
                some.add(info(renderer, i));
            }
        }
        return some;
    }

    private static int index(int x, int y, int z, int wide, int deep) {
        x %= wide;
        z %= deep;
        return ((z < 0 ? z + deep : z) * 16 + y) * wide + (x < 0 ? x + wide : x);
    }

    /** Whether a section is in the picture. Only its corner that is farthest inside each plane counts. */
    private static boolean inside(BlockPos pos) {
        double x = pos.getX() - offset[0];
        double y = pos.getY() - offset[1];
        double z = pos.getZ() - offset[2];
        for (int i = 0; i < 24; i += 4) {
            double a = planes[i];
            double b = planes[i + 1];
            double c = planes[i + 2];
            if (a * (a > 0 ? x + 16 : x) + b * (b > 0 ? y + 16 : y) + c * (c > 0 ? z + 16 : z) + planes[i + 3] <= 0) {
                return false;
            }
        }
        return true;
    }
}
