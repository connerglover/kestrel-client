// SPDX-License-Identifier: GPL-3.0-only
package kestrel;

import com.google.gson.JsonObject;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import io.netty.channel.Channel;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelInboundHandlerAdapter;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.RandomAccessFile;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicLong;
import java.util.zip.GZIPOutputStream;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.ClientLoginNetworkHandler;
import net.minecraft.entity.player.ClientPlayerEntity;
import net.minecraft.client.network.ServerInfo;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.network.ClientConnection;
import net.minecraft.network.NetworkSide;
import net.minecraft.network.NetworkState;
import net.minecraft.network.Packet;
import net.minecraft.network.packet.s2c.play.ChunkLoadDistanceS2CPacket;
import net.minecraft.network.packet.s2c.play.EntitiesDestroyS2CPacket;
import net.minecraft.network.packet.s2c.play.EntityAnimationS2CPacket;
import net.minecraft.network.packet.s2c.play.EntityEquipmentUpdateS2CPacket;
import net.minecraft.network.packet.s2c.play.EntityPositionS2CPacket;
import net.minecraft.network.packet.s2c.play.EntitySetHeadYawS2CPacket;
import net.minecraft.network.packet.s2c.play.EntityTrackerUpdateS2CPacket;
import net.minecraft.network.packet.s2c.play.PlayerSpawnS2CPacket;
import net.minecraft.util.PacketByteBuf;

/**
 * Records a world from the moment the player joins: what the server sends, and the
 * player themselves in the same words, since servers don't send that. Replay shows
 * it again. The file starts with a plain head that replays.rs reads as well.
 */
public final class Tape extends ChannelInboundHandlerAdapter {
    static final String END = ".replay";
    static final byte[] MARK = {'K', 'R', 'E', 'P', 'L', 'A', 'Y', '1'};
    /** Waiting to be written. More means that the disk can't keep up. */
    private static final long MOST = 64 << 20;
    /** Shorter ones aren't kept, in milliseconds. */
    private static final int LEAST = 3000;
    private static final int SAVE = 5;

    /** The packet with each number. Object stands for none. */
    private static final Map<Integer, Class<?>> KINDS = new ConcurrentHashMap<Integer, Class<?>>();

    /** What the player wants, from the plugin for it. */
    static volatile boolean servers;
    static volatile boolean worlds;
    static volatile int keep = 20;

    private static volatile Tape now;
    /** Runs when the game closes. */
    private static Thread last;

    private final LinkedBlockingQueue<byte[]> waiting = new LinkedBlockingQueue<byte[]>();
    private final AtomicLong held = new AtomicLong();
    private final File file;
    private final String name;
    private final String player;
    private final Thread writer;
    private volatile boolean over;
    private volatile int time;
    private double clock;
    private long then;
    private boolean told;

    /** The world, player and moment that were recorded last, and what was last said about the player. */
    private ClientWorld world;
    private ClientPlayerEntity me;
    private int age;
    private boolean swung;
    private int swing;
    private final byte[][] said = new byte[8][];

    private Tape(File file, String name, String player) {
        this.file = file;
        this.name = name;
        this.player = player;
        writer = new Thread("Kestrel replay") {
            @Override
            public void run() {
                write();
            }
        };
        writer.setDaemon(true);
    }

    static File folder() {
        return new File(MinecraftClient.getInstance().runDirectory, "replays");
    }

    /** A connection starts to play. This runs on the thread that hears the server, before the first packet. */
    public static void begins(Object connection, Object state) {
        ClientConnection to = (ClientConnection) connection;
        if (state != NetworkState.PLAY || !(to.getPacketListener() instanceof ClientLoginNetworkHandler)) {
            return;
        }
        MinecraftClient client = MinecraftClient.getInstance();
        boolean own = client.isIntegratedServerRunning();
        if (!(own ? worlds : servers) || Practice.here(client)) {
            return;
        }
        try {
            ServerInfo server = client.getCurrentServerEntry();
            String name = own ? client.getServer().getServerName() : server == null ? "Server"
                    : server.name == null || server.name.isEmpty() ? server.address : server.name;
            File folder = folder();
            folder.mkdirs();
            clean(folder);
            String day = new SimpleDateFormat("yyyy-MM-dd_HH.mm.ss", Locale.ENGLISH).format(new Date());
            Tape tape = new Tape(new File(folder, day + END), name, client.getSession().getUsername());
            Channel channel = Reach.get(to, ClientConnection.class, "k");
            // The game can't write down every packet that it read, so those of servers are taken as they come.
            channel.pipeline().addBefore(own ? "packet_handler" : "decoder", "kestrel_replay", tape);
            if (last == null) {
                last = new Thread("Kestrel's last replay") {
                    @Override
                    public void run() {
                        close();
                    }
                };
                Runtime.getRuntime().addShutdownHook(last);
            }
            now = tape;
            tape.writer.start();
        } catch (Throwable problem) {
            Hooks.say("No replay of this. " + problem);
        }
    }

    /** Make room for a new one. */
    private static void clean(File folder) {
        String[] all = folder.list((in, name) -> name.endsWith(END));
        if (all == null) {
            return;
        }
        // They are named by date.
        Arrays.sort(all);
        for (int i = 0; i <= all.length - keep; i++) {
            File old = new File(folder, all[i]);
            boolean clip = false;
            for (Object[] mark : marks(old)) {
                clip |= mark[1].equals("clip");
            }
            if (!clip) {
                old.delete();
                Replay.way(old).delete();
                beside(old).delete();
            }
        }
    }

    /** Where the moments of a replay are kept, a line for each. */
    private static File beside(File replay) {
        return new File(replay.getPath() + ".marks");
    }

    /** The moments of a replay: when, in milliseconds, and what. */
    static List<Object[]> marks(File replay) {
        List<Object[]> all = new ArrayList<Object[]>();
        if (beside(replay).isFile()) {
            try {
                for (String line : Files.readAllLines(beside(replay).toPath(), StandardCharsets.UTF_8)) {
                    String[] words = line.split(" ");
                    if (words.length == 2) {
                        all.add(new Object[] {Integer.parseInt(words[0]), words[1]});
                    }
                }
            } catch (IOException problem) {
                Hooks.say("The moments of a replay can't be read. " + problem);
            } catch (NumberFormatException problem) {
                Hooks.say("The moments of a replay can't be read. " + problem);
            }
        }
        return all;
    }

    /** Remember what happens now, such as a death. Several stand in a line each. */
    static void mark(String kinds) {
        Tape tape = now;
        boolean kept = false;
        if (tape != null && !tape.over) {
            try (FileOutputStream out = new FileOutputStream(beside(tape.file), true)) {
                for (String kind : kinds.split("\n")) {
                    out.write((tape.time + " " + kind + "\n").getBytes(StandardCharsets.UTF_8));
                }
                kept = true;
            } catch (IOException problem) {
                Hooks.say("The replay can't remember this moment. " + problem);
            }
        }
        if (("\n" + kinds + "\n").contains("\nclip\n")) {
            JsonObject news = Book.about("clip");
            news.addProperty("kept", kept);
            Native.tell(news.toString());
        }
    }

    @Override
    public void channelRead(ChannelHandlerContext to, Object message) throws Exception {
        if (message instanceof Packet) {
            put((Packet<?>) message);
        } else if (message instanceof ByteBuf && !over) {
            raw((ByteBuf) message);
        }
        super.channelRead(to, message);
    }

    @Override
    public void channelInactive(ChannelHandlerContext to) throws Exception {
        over = true;
        super.channelInactive(to);
    }

    private void raw(ByteBuf message) {
        try {
            PacketByteBuf buffer = new PacketByteBuf(message.duplicate());
            int id = buffer.readVarInt();
            Class<?> kind = KINDS.get(id);
            if (kind == null) {
                Packet<?> packet = NetworkState.PLAY.createPacket(NetworkSide.CLIENTBOUND, id);
                kind = packet == null ? Object.class : packet.getClass();
                KINDS.put(id, kind);
            }
            if (kind == ChunkLoadDistanceS2CPacket.class) {
                // What follows is compressed, in a way that starts behind this place.
                over = true;
                Hooks.say("The replay ends here, since the server changed how it sends.");
            } else if (kind != Object.class && !Replay.skips(kind)) {
                byte[] all = new byte[message.readableBytes()];
                message.getBytes(message.readerIndex(), all);
                put(all);
            }
        } catch (Throwable problem) {
            miss(problem);
        }
    }

    private void miss(Throwable problem) {
        if (!told) {
            told = true;
            Hooks.say("The replay misses something. " + problem);
        }
    }

    private static byte[] bytes(Packet<?> packet) throws IOException {
        PacketByteBuf buffer = new PacketByteBuf(Unpooled.buffer());
        buffer.writeVarInt(NetworkState.PLAY.getRawId(NetworkSide.CLIENTBOUND, packet));
        packet.write(buffer);
        byte[] all = new byte[buffer.readableBytes()];
        buffer.readBytes(all);
        return all;
    }

    private void put(Packet<?> packet) {
        if (over || Replay.skips(packet)) {
            return;
        }
        try {
            put(bytes(packet));
        } catch (Throwable problem) {
            miss(problem);
        }
    }

    private synchronized void put(byte[] what) {
        byte[] all = new byte[what.length + 8];
        java.nio.ByteBuffer.wrap(all).putInt(time).putInt(what.length).put(what);
        if (held.addAndGet(all.length) > MOST) {
            over = true;
            Hooks.say("The replay ends here, since the disk is too slow for it.");
            return;
        }
        waiting.add(all);
    }

    private void write() {
        try (RandomAccessFile out = new RandomAccessFile(file, "rw")) {
            DataOutputStream head = new DataOutputStream(new FileOutputStream(out.getFD()));
            head.write(MARK);
            head.writeInt(0);
            head.writeUTF(name);
            head.writeUTF(player);
            GZIPOutputStream all = new GZIPOutputStream(head, 1 << 16, true);
            long saved = System.nanoTime();
            while (true) {
                byte[] next = waiting.poll(200, TimeUnit.MILLISECONDS);
                if (next != null) {
                    held.addAndGet(-next.length);
                    all.write(next);
                }
                boolean end = next == null && over;
                if (end || System.nanoTime() - saved > SAVE * 1000000000L) {
                    // What is there so far can be watched even if the game never gets to the end.
                    saved = System.nanoTime();
                    if (end) {
                        all.finish();
                    } else {
                        all.flush();
                    }
                    long at = out.getFilePointer();
                    out.seek(MARK.length);
                    out.writeInt(time);
                    out.seek(at);
                }
                if (end) {
                    break;
                }
            }
        } catch (Exception problem) {
            over = true;
            Hooks.say("The replay stopped. " + problem);
        }
        if (time < LEAST) {
            file.delete();
            beside(file).delete();
        }
    }

    /** The game closes. Wait a moment for the end of the file. */
    private static void close() {
        Tape tape = now;
        if (tape != null) {
            tape.over = true;
            try {
                tape.writer.join(2000);
            } catch (InterruptedException stopped) {
                Thread.currentThread().interrupt();
            }
        }
    }

    /** Runs with every frame, on the game's thread. */
    static void step(MinecraftClient client) {
        Tape tape = now;
        if (tape == null) {
            return;
        }
        if (tape.over) {
            now = null;
            return;
        }
        long at = System.nanoTime();
        if (tape.then != 0 && !client.isPaused()) {
            tape.clock += Math.min(at - tape.then, 1000000000L) / 1e6;
            tape.time = (int) tape.clock;
        }
        tape.then = at;
        if (client.player != null && client.world != null) {
            tape.see(client);
        }
    }

    /** Put down where the player is and what they do, whenever it changed. */
    private void see(MinecraftClient client) {
        ClientPlayerEntity player = client.player;
        if (player != me || client.world != world) {
            if (player.networkHandler.getPlayerListEntry(player.getUuid()) == null) {
                // Nobody can appear before the list has them.
                return;
            }
            if (client.world == world && me != null) {
                put(new EntitiesDestroyS2CPacket(me.getEntityId()));
            }
            world = client.world;
            me = player;
            Arrays.fill(said, null);
            put(new PlayerSpawnS2CPacket(player));
        } else if (player.ticksAlive == age) {
            return;
        }
        age = player.ticksAlive;
        int id = player.getEntityId();
        if (player.vehicle == null) {
            say(0, new EntityPositionS2CPacket(player));
        }
        say(1, new EntitySetHeadYawS2CPacket(player, (byte) (player.headYaw * 256 / 360)));
        say(2, new EntityTrackerUpdateS2CPacket(id, player.getDataTracker(), true));
        for (int slot = 0; slot < 5; slot++) {
            say(3 + slot, new EntityEquipmentUpdateS2CPacket(id, slot,
                    slot == 0 ? player.inventory.getMainHandStack() : player.inventory.armor[slot - 1]));
        }
        if (player.handSwinging && (!swung || player.handSwingTicks < swing)) {
            put(new EntityAnimationS2CPacket(player, 0));
        }
        swung = player.handSwinging;
        swing = player.handSwingTicks;
    }

    private void say(int which, Packet<?> packet) {
        try {
            byte[] now = bytes(packet);
            if (!over && !Arrays.equals(now, said[which])) {
                said[which] = now;
                put(now);
            }
        } catch (IOException problem) {
            miss(problem);
        }
    }
}
