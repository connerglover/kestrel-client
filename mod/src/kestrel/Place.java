package kestrel;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.ByteArrayInputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.RandomAccessFile;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.zip.Deflater;
import java.util.zip.GZIPInputStream;
import java.util.zip.GZIPOutputStream;
import java.util.zip.InflaterInputStream;
import net.minecraft.block.entity.BlockEntity;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.DownloadingTerrainScreen;
import net.minecraft.client.network.ClientPlayNetworkHandler;
import net.minecraft.client.network.ServerInfo;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.entity.Entity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.item.ItemStack;
import net.minecraft.nbt.NbtCompound;
import net.minecraft.nbt.NbtIo;
import net.minecraft.nbt.NbtList;
import net.minecraft.world.World;
import net.minecraft.world.chunk.Chunk;
import net.minecraft.world.chunk.ThreadedAnvilChunkStorage;

/**
 * Where somebody stopped playing, and what is around it. Worlds have all of it in
 * their own files, which are only read. What a server showed goes in a file of its own.
 */
final class Place {
    /** Chunks in each direction. */
    static final int REACH = 8;
    private static final String FOLDER = "kestrel places";
    /** Turns chunks into data and back, as the game does it for its saves. */
    private static final ThreadedAnvilChunkStorage FORMAT = new ThreadedAnvilChunkStorage(new File("."));

    /** "world:FOLDER" or "server:ADDRESS". */
    final String id;
    double x;
    double y;
    double z;
    float yaw;
    float pitch;
    int dimension;
    long time;
    boolean rain;
    boolean thunder;
    /** What is in the hand, then boots to helmet. */
    final ItemStack[] wears = new ItemStack[5];
    private final List<NbtCompound> chunks = new ArrayList<NbtCompound>();

    private Place(String id) {
        this.id = id;
    }

    static File file(String address) {
        return new File(new File(MinecraftClient.getInstance().runDirectory, FOLDER),
                address.toLowerCase(java.util.Locale.ROOT).replaceAll("[^a-z0-9.-]", "_") + ".dat");
    }

    /** Where the player is now, or null if that isn't a world anybody could come back to. */
    static Place here(MinecraftClient client) {
        PlayerEntity player = client.player;
        ServerInfo server = client.getCurrentServerEntry();
        boolean own = client.isIntegratedServerRunning() && client.getServer() != null;
        if (player.getHealth() <= 0 || !own && server == null || Practice.here(client)) {
            return null;
        }
        Place p = new Place(own ? "world:" + client.getServer().getLevelName() : "server:" + server.address);
        p.stand(client);
        return p;
    }

    private void stand(MinecraftClient client) {
        PlayerEntity player = client.player;
        Place p = this;
        p.x = player.x;
        p.y = player.y;
        p.z = player.z;
        p.yaw = player.yaw;
        p.pitch = player.pitch;
        p.dimension = client.world.dimension.getType();
        p.time = client.world.getTimeOfDay();
        p.rain = client.world.getRainGradient(1) > 0.5f;
        p.thunder = client.world.getThunderGradient(1) > 0.5f;
        p.wears[0] = player.inventory.getMainHandStack();
        System.arraycopy(player.inventory.armor, 0, p.wears, 1, 4);
    }

    // ---------- Where a server let the player in ----------

    /** Servers are kept as the player found them, usually their hub, and not where the player gave up. */
    private static Object visit;
    private static ClientWorld around;
    private static Place spawn;
    private static NbtList seen;
    private static int next;
    private static long since;
    private static volatile Object kept;

    /** Runs with every frame of a world, and does a little of the work each time. */
    static void watch(final MinecraftClient client) {
        final ClientPlayNetworkHandler handler = client.getNetworkHandler();
        final ServerInfo server = client.getCurrentServerEntry();
        if (handler == null || server == null || client.isIntegratedServerRunning() || client.player == null) {
            return;
        }
        if (visit != handler) {
            visit = handler;
            around = null;
            spawn = null;
        }
        if (around != null && next < 0) {
            // It is on its way to the file, and the worlds after it don't count.
            return;
        }
        if (around != client.world) {
            // The server says where the player is before anything else counts.
            if (client.currentScreen instanceof DownloadingTerrainScreen || client.player.getHealth() <= 0
                    || client.world.getChunk((int) Math.floor(client.player.x) >> 4,
                            (int) Math.floor(client.player.z) >> 4).isEmpty()) {
                return;
            }
            around = client.world;
            spawn = new Place("server:" + server.address);
            spawn.stand(client);
            seen = new NbtList();
            next = 0;
            since = System.currentTimeMillis();
        }
        // The rest of the land and its people take a moment to arrive.
        if (System.currentTimeMillis() - since < 4000) {
            return;
        }
        int side = 2 * REACH + 1;
        for (int i = 0; i < 2 && next < side * side; i++, next++) {
            spawn.add(client.world, seen, next / side - REACH, next % side - REACH);
        }
        if (next < side * side) {
            return;
        }
        next = -1;
        Requests.picture(client);
        final NbtCompound all = spawn.data(server, seen);
        spawn = null;
        seen = null;
        Requests.away(new Runnable() {
            @Override
            public void run() {
                try {
                    write(all, file(server.address));
                    kept = handler;
                } catch (Exception problem) {
                    Hooks.say("This server isn't remembered. " + problem);
                }
            }
        });
    }

    /** Whether the server the player is on is remembered already. */
    static boolean known(MinecraftClient client) {
        return kept != null && kept == client.getNetworkHandler();
    }

    /** What to show after leaving a server: where it let the player in, or else what it showed last. */
    static Place found(MinecraftClient client, ServerInfo server) throws IOException {
        return known(client) ? load("server:" + server.address) : null;
    }

    void save(ClientWorld world, ServerInfo server) throws IOException {
        NbtList list = new NbtList();
        for (int i = -REACH; i <= REACH; i++) {
            for (int k = -REACH; k <= REACH; k++) {
                add(world, list, i, k);
            }
        }
        write(data(server, list), file(server.address));
    }

    /** Write down one chunk, counted from the one the player is in. */
    private void add(ClientWorld world, NbtList list, int i, int k) {
        Chunk chunk = world.getChunk(((int) Math.floor(x) >> 4) + i, ((int) Math.floor(z) >> 4) + k);
        if (chunk.isEmpty()) {
            return;
        }
        NbtCompound one = new NbtCompound();
        try {
            Reach.call(FORMAT, ThreadedAnvilChunkStorage.class, "a",
                    new Class<?>[] {Chunk.class, World.class, NbtCompound.class}, chunk, world, one);
        } catch (RuntimeException problem) {
            // Something in it can't be written down. The rest can.
            return;
        }
        list.add(one);
    }

    private NbtCompound data(ServerInfo server, NbtList list) {
        NbtCompound all = new NbtCompound();
        all.putInt("version", 1);
        all.putString("address", server.address);
        all.putString("name", server.name);
        all.putLong("when", System.currentTimeMillis());
        all.putDouble("x", x);
        all.putDouble("y", y);
        all.putDouble("z", z);
        all.putFloat("yaw", yaw);
        all.putFloat("pitch", pitch);
        all.putInt("dimension", dimension);
        all.putLong("time", time);
        all.putBoolean("rain", rain);
        all.putBoolean("thunder", thunder);
        NbtList worn = new NbtList();
        for (ItemStack stack : wears) {
            worn.add(stack == null ? new NbtCompound() : stack.toNbt(new NbtCompound()));
        }
        all.put("wears", worn);
        all.put("chunks", list);
        return all;
    }

    private static void write(NbtCompound all, File to) throws IOException {
        to.getParentFile().mkdirs();
        File part = new File(to.getPath() + ".part");
        try (DataOutputStream out = new DataOutputStream(new BufferedOutputStream(
                new GZIPOutputStream(new FileOutputStream(part), 1 << 16) {
                    {
                        // The game waits for this, so it has to be quick.
                        def.setLevel(Deflater.BEST_SPEED);
                    }
                }, 1 << 16))) {
            NbtIo.write(all, out);
        }
        java.nio.file.Files.move(part.toPath(), to.toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
    }

    /** Read a place, away from the game's thread. Null if nobody has been there. */
    static Place load(String id) throws IOException {
        Place p = new Place(id);
        String name = id.substring(id.indexOf(':') + 1);
        return (id.startsWith("server:") ? p.server(file(name)) : p.world(new File(News.saves(), name))) ? p : null;
    }

    private boolean server(File file) throws IOException {
        if (!file.isFile()) {
            return false;
        }
        NbtCompound all;
        try (DataInputStream in = new DataInputStream(new BufferedInputStream(
                new GZIPInputStream(new FileInputStream(file), 1 << 16), 1 << 16))) {
            all = NbtIo.read(in);
        }
        if (all.getInt("version") != 1) {
            return false;
        }
        x = all.getDouble("x");
        y = all.getDouble("y");
        z = all.getDouble("z");
        yaw = all.getFloat("yaw");
        pitch = all.getFloat("pitch");
        dimension = all.getInt("dimension");
        time = all.getLong("time");
        rain = all.getBoolean("rain");
        thunder = all.getBoolean("thunder");
        NbtList worn = all.getList("wears", 10);
        for (int i = 0; i < wears.length && i < worn.size(); i++) {
            wears[i] = ItemStack.fromNbt(worn.getCompound(i));
        }
        NbtList list = all.getList("chunks", 10);
        for (int i = 0; i < list.size(); i++) {
            chunks.add(list.getCompound(i));
        }
        return !chunks.isEmpty();
    }

    private boolean world(File folder) throws IOException {
        NbtCompound level;
        try (InputStream in = new FileInputStream(new File(folder, "level.dat"))) {
            level = NbtIo.readCompressed(in).getCompound("Data");
        }
        if (!level.contains("Player", 10)) {
            return false;
        }
        NbtCompound player = level.getCompound("Player");
        NbtList at = player.getList("Pos", 6);
        x = at.getDouble(0);
        y = at.getDouble(1);
        z = at.getDouble(2);
        NbtList turned = player.getList("Rotation", 5);
        yaw = turned.getFloat(0);
        pitch = turned.getFloat(1);
        dimension = player.getInt("Dimension");
        time = level.getLong("DayTime");
        rain = level.getBoolean("raining");
        thunder = level.getBoolean("thundering");
        NbtList items = player.getList("Inventory", 10);
        for (int i = 0; i < items.size(); i++) {
            int slot = items.getCompound(i).getByte("Slot") & 255;
            int to = slot == player.getInt("SelectedItemSlot") ? 0 : slot >= 100 && slot < 104 ? slot - 99 : -1;
            if (to >= 0) {
                wears[to] = ItemStack.fromNbt(items.getCompound(i));
            }
        }
        File region = new File(dimension == 0 ? folder : new File(folder, "DIM" + dimension), "region");
        Map<File, RandomAccessFile> open = new HashMap<File, RandomAccessFile>();
        try {
            int cx = (int) Math.floor(x) >> 4;
            int cz = (int) Math.floor(z) >> 4;
            for (int i = cx - REACH; i <= cx + REACH; i++) {
                for (int k = cz - REACH; k <= cz + REACH; k++) {
                    File file = new File(region, "r." + (i >> 5) + "." + (k >> 5) + ".mca");
                    if (!open.containsKey(file)) {
                        // The game's own reader would make files that are missing.
                        open.put(file, file.isFile() ? new RandomAccessFile(file, "r") : null);
                    }
                    if (open.get(file) != null) {
                        chunk(open.get(file), (i & 31) + (k & 31) * 32);
                    }
                }
            }
        } finally {
            for (RandomAccessFile file : open.values()) {
                if (file != null) {
                    file.close();
                }
            }
        }
        return !chunks.isEmpty();
    }

    /** One chunk of a region file: a table of places in the file, then packed data. */
    private void chunk(RandomAccessFile file, int slot) throws IOException {
        if (file.length() < 8192) {
            return;
        }
        file.seek(slot * 4);
        int where = file.readInt();
        long at = (long) (where >>> 8) * 4096;
        if (where == 0 || at + 5 > file.length()) {
            return;
        }
        file.seek(at);
        int size = file.readInt() - 1;
        int kind = file.readByte();
        if (size <= 0 || size > (where & 255) * 4096 || at + 5 + size > file.length()) {
            return;
        }
        byte[] packed = new byte[size];
        file.readFully(packed);
        InputStream raw = new ByteArrayInputStream(packed);
        try (DataInputStream in = new DataInputStream(new BufferedInputStream(
                kind == 1 ? new GZIPInputStream(raw) : new InflaterInputStream(raw)))) {
            chunks.add(NbtIo.read(in).getCompound("Level"));
        } catch (IOException broken) {
            // A hole in the ground is better than no place at all.
        }
    }

    /** Put everything in a world that has nothing yet. */
    void fill(ClientWorld world) {
        int number = -100;
        for (NbtCompound one : chunks) {
            Chunk from;
            try {
                from = Reach.call(FORMAT, ThreadedAnvilChunkStorage.class, "a",
                        new Class<?>[] {World.class, NbtCompound.class}, world, one);
            } catch (RuntimeException broken) {
                continue;
            }
            int cx = one.getInt("xPos");
            int cz = one.getInt("zPos");
            world.handleChunk(cx, cz, true);
            Chunk to = world.getChunk(cx, cz);
            to.setLevelChunkSections(from.getBlockStorage());
            to.setBiomeArray(from.getBiomeArray());
            to.setLevelHeightmap(from.getLevelHeightmap());
            to.setTerrainPopulated(true);
            to.setLightPopulated(true);
            for (BlockEntity each : from.getBlockEntities().values()) {
                world.setBlockEntity(each.getPos(), each);
            }
            for (Iterable<Entity> layer : from.getEntities()) {
                for (Entity each : new ArrayList<Entity>(com.google.common.collect.Lists.newArrayList(layer))) {
                    world.addEntity(--number, each);
                }
            }
        }
        // All of it is in the world now.
        chunks.clear();
    }
}
