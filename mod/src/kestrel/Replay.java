// SPDX-License-Identifier: GPL-3.0-only
package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import com.mojang.authlib.GameProfile;
import io.netty.buffer.Unpooled;
import io.netty.channel.embedded.EmbeddedChannel;
import io.netty.util.concurrent.Future;
import io.netty.util.concurrent.GenericFutureListener;
import java.io.BufferedInputStream;
import java.io.DataInputStream;
import java.io.EOFException;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.zip.GZIPInputStream;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.network.ClientPlayNetworkHandler;
import net.minecraft.entity.player.ClientPlayerEntity;
import net.minecraft.client.render.ClientTickTracker;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.network.ClientConnection;
import net.minecraft.network.NetworkSide;
import net.minecraft.network.NetworkState;
import net.minecraft.network.Packet;
import net.minecraft.network.packet.c2s.play.SpectatorTeleportC2SPacket;
import net.minecraft.network.packet.s2c.play.*;
import net.minecraft.util.PacketByteBuf;
import net.minecraft.util.math.Vec3d;
import net.minecraft.world.World;
import net.minecraft.world.level.LevelInfo;
import org.lwjgl.input.Keyboard;

/**
 * Shows what Tape recorded. The game believes that it is a spectator on a server, but
 * what it hears comes from the file, and what it says goes nowhere.
 */
public final class Replay {
    /** About the recording player's own screen and hands, or about files of theirs. */
    private static final Set<Class<?>> PRIVATE = new HashSet<Class<?>>(Arrays.<Class<?>>asList(
            KeepAliveS2CPacket.class, CustomPayloadS2CPacket.class, DisconnectS2CPacket.class,
            PlayerAbilitiesS2CPacket.class, HealthUpdateS2CPacket.class, ExperienceBarUpdateS2CPacket.class,
            HeldItemChangeS2CPacket.class, OpenScreenS2CPacket.class, InventoryS2CPacket.class,
            ScreenHandlerSlotUpdateS2CPacket.class, ScreenHandlerPropertyUpdateS2CPacket.class,
            CloseScreenS2CPacket.class, ConfirmGuiActionS2CPacket.class, ResourcePackSendS2CPacket.class,
            SetCameraEntityS2CPacket.class, SignEditorOpenS2CPacket.class, StatsUpdateS2CPacket.class,
            CommandSuggestionsS2CPacket.class, CombatEventS2CPacket.class,
            // The names of these two are wrong: how packets are compressed, and below that someone picks up an item.
            ChunkLoadDistanceS2CPacket.class));
    /** Heard, seen or read once, so a jump leaves them out. */
    private static final Set<Class<?>> BRIEF = new HashSet<Class<?>>(Arrays.<Class<?>>asList(
            PlaySoundIdS2CPacket.class, WorldEventS2CPacket.class, ParticleS2CPacket.class, ExplosionS2CPacket.class,
            EntityAnimationS2CPacket.class, EntityStatusS2CPacket.class, EntitySpawnGlobalS2CPacket.class,
            TitleS2CPacket.class, ChatMessageS2CPacket.class, BlockActionS2CPacket.class,
            ChunkRenderDistanceCenterS2CPacket.class));
    /** No entity on a server has this number, or one near it. */
    private static final int CAMERA = Integer.MAX_VALUE - 1024;
    private static final int LARGEST = 16 << 20;
    /** How long a jump or a slow moment may hold up one frame, in nanoseconds. */
    private static final long PATIENCE = 40000000L;
    private static final float FLY = 0.05f;
    private static final int SETTLE = 4;
    /** So many frames, about two seconds, for the land around a new place. */
    private static final int WARM = 120;
    /** How far away someone can be to follow them with a click. */
    private static final int SIGHT = 128;
    /** How long before a clip's end and before other moments to start, in milliseconds. */
    private static final int CLIP = 30000;
    private static final int LEAD = 10000;

    private static File file;
    private static String name = "";
    private static String player = "";
    private static DataInputStream in;
    private static int length;
    private static int nextTime;
    private static byte[] next;
    private static ClientPlayNetworkHandler handler;
    private static UUID camera;
    private static double clock;
    private static long last;
    private static boolean paused;
    private static float speed = 1;
    /** Where a jump goes, or -1. */
    private static double target = -1;
    /** The first place that the server sent the player to in this world is where the camera starts. */
    private static boolean placed;
    /** Where the camera was before jumping back: x, y, z, yaw and pitch. */
    private static double[] back;
    /** Who the camera follows. */
    private static UUID follows;
    private static boolean own;
    /** Steps that go on after a jump, so that everyone gets to their place. */
    private static int settle;
    private static boolean held;
    private static boolean clicked;
    private static boolean told;

    /** Views on the way of the camera: when, x, y, z, yaw and pitch, by their time. */
    private static final List<double[]> path = new ArrayList<double[]>();
    /** Whether the camera flies along them. */
    private static boolean along;
    /** Deaths, wins and clips: when, in milliseconds, and what. */
    private static List<Object[]> marks = new ArrayList<Object[]>();
    /** Where the clip ends that the player went to, or -1. */
    private static double clip = -1;
    private static Film film;
    /** Where the video starts and ends, in milliseconds. */
    private static double from;
    private static double to;
    /** Frames until the land around the camera has been drawn. */
    private static int ready;
    private static float part;
    /** The world is where the next picture of the video needs it. */
    private static boolean shows;
    private static boolean hud;

    private Replay() {}

    static boolean on() {
        return handler != null;
    }

    static boolean skips(Packet<?> packet) {
        if (packet instanceof GameStateChangeS2CPacket) {
            // Only the weather. The others are about the player's bed, mode, credits and arrows.
            int what = ((GameStateChangeS2CPacket) packet).getChangeType();
            return what != 1 && what != 2 && what != 7 && what != 8;
        }
        return skips(packet.getClass());
    }

    static boolean skips(Class<?> packet) {
        return PRIVATE.contains(packet);
    }

    /** Nothing leaves through it. What a spectator would ask the server for is done here. */
    private static final class Deaf extends ClientConnection {
        Deaf() {
            super(NetworkSide.CLIENTBOUND);
        }

        @Override
        public void send(Packet packet) {
            MinecraftClient client = MinecraftClient.getInstance();
            if (client.world == null || !client.isOnThread()) {
                return;
            }
            if (packet instanceof SpectatorTeleportC2SPacket) {
                follow(client, Reach.<UUID>get(packet, SpectatorTeleportC2SPacket.class, "a"));
            }
        }

        @Override
        public void send(Packet packet, GenericFutureListener<? extends Future<? super Void>> first,
                GenericFutureListener<? extends Future<? super Void>>... more) {
            send(packet);
        }
    }

    static void watch(MinecraftClient client, File from) throws IOException {
        end(client);
        file = from;
        open();
        paused = false;
        speed = 1;
        clock = 0;
        target = -1;
        back = null;
        told = false;
        along = false;
        clip = -1;
        marks = Tape.marks(file);
        views();
        Deaf connection = new Deaf();
        new EmbeddedChannel(connection);
        connection.setState(NetworkState.PLAY);
        // A name of its own, so that nobody takes the camera for the player who recorded this.
        camera = UUID.randomUUID();
        handler = new ClientPlayNetworkHandler(client, null, connection, new GameProfile(camera, "Camera"));
        connection.setPacketListener(handler);
        client.setCurrentServerEntry(null);
        follows = null;
        own = true;
        last = System.nanoTime();
        while (client.world == null && next != null && nextTime < 60000) {
            apply(client, false);
        }
        if (client.world == null) {
            end(client);
            News.say("This replay has no world in it.");
        }
    }

    private static void open() throws IOException {
        close();
        DataInputStream from = new DataInputStream(new BufferedInputStream(new FileInputStream(file), 1 << 16));
        in = from;
        byte[] mark = new byte[Tape.MARK.length];
        from.readFully(mark);
        if (!Arrays.equals(mark, Tape.MARK)) {
            throw new IOException("That is not a replay.");
        }
        length = from.readInt();
        name = from.readUTF();
        player = from.readUTF();
        in = new DataInputStream(new BufferedInputStream(new GZIPInputStream(from, 1 << 16), 1 << 16));
        read();
    }

    private static void close() {
        next = null;
        if (in != null) {
            try {
                in.close();
            } catch (IOException problem) {
                // It was only read.
            }
            in = null;
        }
    }

    private static void read() {
        next = null;
        try {
            nextTime = in.readInt();
            int size = in.readInt();
            if (size < 0 || size > LARGEST) {
                throw new IOException("It is damaged.");
            }
            byte[] all = new byte[size];
            in.readFully(all);
            next = all;
        } catch (EOFException end) {
            // A game that crashed leaves a file without an end.
        } catch (IOException problem) {
            Hooks.say("The replay ends early. " + problem);
        }
    }

    /** The world is gone, or another replay starts. */
    private static void end(MinecraftClient client) {
        cut(client, null);
        close();
        handler = null;
        follows = null;
        ticker(client).speed = 1;
        News.next.add("replay", com.google.gson.JsonNull.INSTANCE);
    }

    private static ClientTickTracker ticker(MinecraftClient client) {
        return Reach.get(client, MinecraftClient.class, "Y");
    }

    /** Set after each frame. */
    static boolean due;

    /** Runs before every frame, where the game carries out what servers sent. */
    static void step(MinecraftClient client) {
        if (!on()) {
            return;
        }
        if (client.world == null || client.player == null) {
            end(client);
            return;
        }
        long now = System.nanoTime();
        double passed = Math.min(now - last, 1000000000L) / 1e6;
        last = now;
        try {
            if (client.currentScreen == null && film == null) {
                keys(client);
            }
            if (film != null && target < 0) {
                roll(client, now);
            } else if (target >= 0) {
                boolean there = until(client, target, true, now);
                if (there) {
                    clock = target;
                    target = -1;
                    settle = SETTLE;
                    last = System.nanoTime();
                }
            } else if (!paused) {
                clock = Math.min(length, clock + passed * speed);
                if (!until(client, clock, false, now)) {
                    // This computer can't keep up, so the replay waits for it.
                    clock = Math.min(clock, nextTime);
                }
                if (clock >= length) {
                    paused = true;
                }
            }
        } catch (IOException problem) {
            Hooks.say("The replay can't go on. " + problem);
            paused = true;
            target = -1;
        }
        look(client);
        // Everything but the camera follows the speed of the replay.
        float rate = paused || target >= 0 || film != null ? 1 : speed;
        ticker(client).speed = rate;
        client.player.abilities.setFlySpeed(FLY / rate);
        tell(client);
    }

    /** One picture of the video. Time passes by its pictures, however long they take. */
    private static void roll(MinecraftClient client, long now) throws IOException {
        if (ready > 0) {
            ready--;
            return;
        }
        ClientTickTracker ticker = ticker(client);
        ticker.ticksThisFrame = 0;
        ticker.tickDelta = part;
        if (shows) {
            // The last one was taken.
            clock += 1000.0 / Film.RATE * speed;
            part += 20f / Film.RATE * speed;
            shows = false;
            if (clock > to) {
                cut(client, "The video is in the folder replays.");
                paused = true;
                return;
            }
        }
        if (until(client, clock, false, now)) {
            shows = true;
            ticker.ticksThisFrame = (int) part;
            part -= (int) part;
            ticker.tickDelta = part;
        }
    }

    /** The game drew the world, and no menu yet. */
    static void drawn(MinecraftClient client) {
        if (film == null || !shows) {
            return;
        }
        try {
            if (!film.fits(client)) {
                cut(client, "The window changed its size, so the video ends there.");
                return;
            }
            film.add();
        } catch (IOException problem) {
            Hooks.say("The video ends early. " + problem);
            cut(client, "The video couldn't be saved. Is the disk full?");
        }
    }

    private static void film(MinecraftClient client) throws IOException {
        if (film != null) {
            cut(client, "The video ends where you stopped it. It is in the folder replays.");
            paused = true;
            return;
        }
        boolean flies = along && path.size() > 1;
        from = flies ? path.get(0)[0] : clock >= length ? 0 : clock;
        to = flies ? path.get(path.size() - 1)[0] : clips() ? clip : length;
        film = new Film(file.getParentFile(), file.getName().replace(Tape.END, ""), client.width, client.height);
        hud = client.options.hudHidden;
        client.options.hudHidden = true;
        paused = false;
        shows = false;
        ready = WARM;
        part = 0;
        if (clock != from) {
            go(client, from);
        }
    }

    /** Whether the replay is inside the clip that the player went to. */
    private static boolean clips() {
        double at = target >= 0 ? target : clock;
        return clip >= 0 && at < clip && at >= clip - CLIP - 1;
    }

    private static void cut(MinecraftClient client, String why) {
        if (film == null) {
            return;
        }
        Film done = film;
        film = null;
        client.options.hudHidden = hud;
        try {
            done.end();
        } catch (IOException problem) {
            Hooks.say("The video ends early. " + problem);
            why = "The video couldn't be saved. Is the disk full?";
        }
        if (why != null) {
            News.say(why);
        }
        since = 0;
    }

    /** Where the camera's way is kept, beside the replay. */
    static File way(File replay) {
        return new File(replay.getPath() + ".way");
    }

    private static void views() {
        path.clear();
        if (!way(file).isFile()) {
            return;
        }
        try {
            for (String line : java.nio.file.Files.readAllLines(way(file).toPath(), java.nio.charset.StandardCharsets.UTF_8)) {
                String[] words = line.split(" ");
                double[] one = new double[6];
                for (int i = 0; i < one.length; i++) {
                    one[i] = Double.parseDouble(words[i]);
                }
                path.add(one);
            }
        } catch (IOException problem) {
            path.clear();
            Hooks.say("The camera's way can't be read. " + problem);
        } catch (RuntimeException problem) {
            path.clear();
            Hooks.say("The camera's way can't be read. " + problem);
        }
    }

    /** Take the camera's place now into its way, or start the way over. */
    private static void view(MinecraftClient client, boolean clear) throws IOException {
        if (clear) {
            path.clear();
            along = false;
        } else {
            Entity eye = client.getCameraEntity();
            double at = target >= 0 ? target : clock;
            int i = 0;
            while (i < path.size() && path.get(i)[0] < at - 50) {
                i++;
            }
            if (i < path.size() && path.get(i)[0] < at + 50) {
                path.remove(i);
            }
            path.add(i, new double[] {at, eye.x, eye.y, eye.z, eye.yaw, eye.pitch});
        }
        StringBuilder text = new StringBuilder();
        for (double[] one : path) {
            for (double number : one) {
                text.append(number).append(' ');
            }
            text.append('\n');
        }
        java.nio.file.Files.write(way(file).toPath(), text.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
    }

    /** Where the camera is at this time: a curve through all of its views. */
    static double[] between(List<double[]> path, double time) {
        int last = path.size() - 1;
        int i = 0;
        while (i < last && path.get(i + 1)[0] <= time) {
            i++;
        }
        if (i == last || time <= path.get(0)[0]) {
            return path.get(i);
        }
        double[] a = path.get(i);
        double[] b = path.get(i + 1);
        double whole = b[0] - a[0];
        double t = (time - a[0]) / whole;
        double[] at = new double[6];
        at[0] = time;
        for (int k = 1; k < 6; k++) {
            // Turn the short way round.
            double end = k == 4 ? a[k] + turn(b[k] - a[k]) : b[k];
            double here = pace(path, i, k);
            double there = pace(path, i + 1, k);
            at[k] = (1 + 2 * t) * (1 - t) * (1 - t) * a[k] + t * (1 - t) * (1 - t) * whole * here
                    + t * t * (3 - 2 * t) * end - t * t * (1 - t) * whole * there;
        }
        at[5] = Math.max(-90, Math.min(90, at[5]));
        return at;
    }

    /** How fast the camera passes this view. It starts and ends at rest. */
    private static double pace(List<double[]> path, int i, int k) {
        if (i == 0 || i == path.size() - 1) {
            return 0;
        }
        double[] a = path.get(i - 1);
        double[] m = path.get(i);
        double[] b = path.get(i + 1);
        double by = k == 4 ? turn(m[k] - a[k]) + turn(b[k] - m[k]) : b[k] - a[k];
        return by / (b[0] - a[0]);
    }

    private static double turn(double degrees) {
        return degrees - 360 * Math.rint(degrees / 360);
    }

    /** Bring the world to this time. Answers whether it got there. */
    private static boolean until(MinecraftClient client, double time, boolean quiet, long since) throws IOException {
        while (next != null && nextTime <= time) {
            if (System.nanoTime() - since > PATIENCE) {
                return false;
            }
            apply(client, quiet);
        }
        return true;
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    private static void apply(MinecraftClient client, boolean quiet) {
        byte[] bytes = next;
        read();
        try {
            PacketByteBuf buffer = new PacketByteBuf(Unpooled.wrappedBuffer(bytes));
            Packet packet = NetworkState.PLAY.createPacket(NetworkSide.CLIENTBOUND, buffer.readVarInt());
            if (packet == null) {
                return;
            }
            packet.read(buffer);
            if (skips(packet) || quiet && BRIEF.contains(packet.getClass())
                    || film != null && packet instanceof PlaySoundIdS2CPacket) {
                return;
            }
            if (packet instanceof PlayerPositionLookS2CPacket) {
                if (!placed) {
                    placed = true;
                    packet.apply(handler);
                    if (back != null) {
                        client.player.updatePositionAndAngles(back[0], back[1], back[2], (float) back[3], (float) back[4]);
                    }
                }
                return;
            }
            Screen screen = client.currentScreen;
            if (packet instanceof GameJoinS2CPacket) {
                GameJoinS2CPacket join = (GameJoinS2CPacket) packet;
                // The game makes a new camera then. The old one belongs to the old world.
                client.player = null;
                packet = new GameJoinS2CPacket(CAMERA, LevelInfo.GameMode.SPECTATOR, false, join.getChunkLoadDistance(),
                        join.getDifficulty(), join.getMaxPlayers(), join.getGeneratorType(), false);
                packet.apply(handler);
                enters(client, screen);
                listed(client);
            } else if (packet instanceof PlayerRespawnS2CPacket) {
                PlayerRespawnS2CPacket to = (PlayerRespawnS2CPacket) packet;
                // After a death in the same world only the player starts again, not the camera.
                if (to.getDimensionId() != client.player.dimension) {
                    packet = new PlayerRespawnS2CPacket(to.getDimensionId(), to.getDifficulty(), to.getGeneratorType(),
                            LevelInfo.GameMode.SPECTATOR);
                    packet.apply(handler);
                    enters(client, screen);
                }
            } else {
                packet.apply(handler);
            }
        } catch (Throwable problem) {
            // The game itself goes on after a packet that it doesn't understand.
            if (!told) {
                told = true;
                Hooks.say("A part of the replay can't be shown. " + problem);
            }
        }
    }

    /** Another world opened. The game wants to show that it loads, and closes what is open. */
    private static void enters(MinecraftClient client, Screen before) {
        placed = false;
        boolean menu = before instanceof MenuScreen && ((MenuScreen) before).kind == MenuScreen.PAUSED;
        client.setScreen(menu ? before : null);
        Reach.set(handler, ClientPlayNetworkHandler.class, "h", true); // positionLookSetup
    }

    /** Spectators are those whom the list of players says so of. */
    private static void listed(MinecraftClient client) throws IOException {
        PacketByteBuf entry = new PacketByteBuf(Unpooled.buffer());
        entry.writeVarInt(0);
        entry.writeVarInt(1);
        entry.writeUUID(camera);
        entry.writeString("Camera");
        entry.writeVarInt(0);
        entry.writeVarInt(LevelInfo.GameMode.SPECTATOR.getId());
        entry.writeVarInt(0);
        entry.writeBoolean(false);
        PlayerListS2CPacket list = new PlayerListS2CPacket();
        list.read(entry);
        list.apply(handler);
    }

    private static void look(MinecraftClient client) {
        ClientPlayerEntity eye = client.player;
        if (along && path.size() > 1) {
            double[] at = between(path, target >= 0 ? target : clock);
            if (client.getCameraEntity() != eye) {
                client.setCameraEntity(eye);
            }
            eye.updatePositionAndAngles(at[1], at[2], at[3], (float) at[4], (float) at[5]);
            eye.prevTickX = at[1];
            eye.prevTickY = at[2];
            eye.prevTickZ = at[3];
            eye.velocityX = eye.velocityY = eye.velocityZ = 0;
            if (client.currentScreen == null && client.options.sneakKey.isPressed()) {
                along = false;
            }
            return;
        }
        if (own) {
            // At first the view is that of the player who recorded this.
            for (Object each : client.world.playerEntities) {
                PlayerEntity one = (PlayerEntity) each;
                if (one != eye && one.getGameProfile().getName().equals(player)) {
                    follows = one.getUuid();
                    own = false;
                }
            }
        }
        if (follows != null && client.currentScreen == null && client.options.sneakKey.isPressed()) {
            follow(client, null);
        }
        Entity to = follows == null ? eye : client.world.getPlayerByUuid(follows);
        if (to == null) {
            // They are away for a moment, such as after a death.
            to = eye;
        }
        if (client.getCameraEntity() != to) {
            client.setCameraEntity(to);
        }
        if (to != eye) {
            // Sounds and the land around go by the player.
            eye.updatePositionAndAngles(to.x, to.y, to.z, to.yaw, Math.max(-90, Math.min(90, to.pitch)));
            eye.velocityX = eye.velocityY = eye.velocityZ = 0;
        }
    }

    private static void follow(MinecraftClient client, UUID who) {
        own = false;
        along = false;
        follows = who;
        if (who == null && client.getCameraEntity() != client.player) {
            // Out of the head that the camera was in, and behind it.
            ClientPlayerEntity eye = client.player;
            Vec3d ahead = eye.getRotationVector(1);
            eye.updatePositionAndAngles(eye.x - ahead.x * 3, eye.y - ahead.y * 3 + 0.5, eye.z - ahead.z * 3, eye.yaw, eye.pitch);
            client.setCameraEntity(eye);
        }
    }

    private static void keys(MinecraftClient client) throws IOException {
        boolean left = Keyboard.isKeyDown(Keyboard.KEY_LEFT);
        boolean right = Keyboard.isKeyDown(Keyboard.KEY_RIGHT);
        boolean up = Keyboard.isKeyDown(Keyboard.KEY_UP);
        boolean down = Keyboard.isKeyDown(Keyboard.KEY_DOWN);
        boolean enter = Keyboard.isKeyDown(Keyboard.KEY_RETURN);
        boolean mark = Keyboard.isKeyDown(Keyboard.KEY_K);
        boolean any = left || right || up || down || enter || mark;
        boolean attack = client.options.attackKey.isPressed();
        if (attack && !clicked && client.getCameraEntity() == client.player) {
            aimed(client);
        }
        clicked = attack;
        if (mark && !held) {
            view(client, false);
            client.inGameHud.setOverlayMessage("View " + path.size() + " at " + time(target >= 0 ? target : clock), false);
        } else if (any && !held) {
            if (left || right) {
                go(client, clock + (left ? -10000 : 10000));
            } else if (enter) {
                pause(client);
            } else {
                speed = Math.max(0.125f, Math.min(8, up ? speed * 2 : speed / 2));
            }
            String now = time(target >= 0 ? target : clock) + " of " + time(length);
            client.inGameHud.setOverlayMessage(paused ? "Paused at " + now : now + (speed == 1 ? "" : ", speed " + pace()), false);
        }
        held = any;
    }

    /** Follow the player whom the camera looks at, also from far away. */
    private static void aimed(MinecraftClient client) {
        Vec3d from = client.player.getCameraPosVec(1);
        Vec3d ahead = client.player.getRotationVector(1);
        Vec3d to = from.add(ahead.x * SIGHT, ahead.y * SIGHT, ahead.z * SIGHT);
        double nearest = Double.MAX_VALUE;
        UUID who = null;
        for (Object each : client.world.playerEntities) {
            PlayerEntity one = (PlayerEntity) each;
            if (one != client.player && one.getBoundingBox().expand(0.3, 0.3, 0.3).method_585(from, to) != null
                    && one.squaredDistanceTo(client.player) < nearest) {
                nearest = one.squaredDistanceTo(client.player);
                who = one.getUuid();
            }
        }
        if (who != null) {
            follow(client, who);
        }
    }

    private static String pace() {
        return speed == (int) speed ? String.valueOf((int) speed) : String.valueOf(speed);
    }

    private static void pause(MinecraftClient client) {
        paused = !paused;
        if (!paused && clock >= length) {
            go(client, 0);
        }
    }

    private static void go(MinecraftClient client, double to) {
        to = Math.max(0, Math.min(length, to));
        // While it still jumps, the world is further than the clock.
        double at = target >= 0 && next != null ? nextTime : clock;
        if (to < at) {
            ClientPlayerEntity eye = client.player;
            back = new double[] {eye.x, eye.y, eye.z, eye.yaw, eye.pitch};
            try {
                open();
            } catch (IOException problem) {
                Hooks.say("The replay can't start again. " + problem);
                paused = true;
                return;
            }
            Reach.<Map<?, ?>>get(handler, ClientPlayNetworkHandler.class, "i").clear(); // playerListEntries
            clock = 0;
        } else {
            back = null;
        }
        target = to;
    }

    /** Go to shortly before something happened. */
    private static void before(MinecraftClient client, double when, String kind) {
        boolean clips = kind.equals("clip");
        clip = clips ? when : -1;
        paused = false;
        go(client, when - (clips ? CLIP : LEAD));
    }

    static void run(MinecraftClient client, String ask, JsonArray args) throws IOException {
        if (ask.equals("replay_watch")) {
            watch(client, new File(args.get(1).getAsString()));
        } else if (ask.equals("replay_moment")) {
            watch(client, new File(args.get(1).getAsString()));
            if (on()) {
                before(client, args.get(2).getAsDouble(), args.get(3).getAsString());
            }
        } else if (!on()) {
            return;
        } else if (film != null && !ask.equals("replay_film")) {
            // The video goes on as it began.
            return;
        } else if (ask.equals("replay_pause")) {
            pause(client);
        } else if (ask.equals("replay_go")) {
            go(client, args.get(1).getAsDouble() * length);
        } else if (ask.equals("replay_skip")) {
            go(client, (target >= 0 ? target : clock) + args.get(1).getAsDouble() * 1000);
        } else if (ask.equals("replay_to")) {
            int which = args.get(1).getAsInt();
            if (which >= 0 && which < marks.size()) {
                before(client, (Integer) marks.get(which)[0], (String) marks.get(which)[1]);
            }
        } else if (ask.equals("replay_speed")) {
            speed = Math.max(0.125f, Math.min(8, args.get(1).getAsFloat()));
        } else if (ask.equals("replay_follow")) {
            String who = args.get(1).getAsString();
            UUID found = null;
            for (Object each : client.world.playerEntities) {
                PlayerEntity one = (PlayerEntity) each;
                found = one != client.player && one.getGameProfile().getName().equals(who) ? one.getUuid() : found;
            }
            follow(client, found);
        } else if (ask.equals("replay_view")) {
            view(client, !args.get(1).getAsBoolean());
        } else if (ask.equals("replay_along")) {
            follow(client, null);
            along = path.size() > 1;
        } else if (ask.equals("replay_film")) {
            film(client);
        }
        since = 0;
    }

    private static long since;

    private static void tell(MinecraftClient client) {
        long now = System.currentTimeMillis();
        if (now - since < 100 || !(client.currentScreen instanceof MenuScreen)) {
            return;
        }
        since = now;
        JsonObject all = new JsonObject();
        double at = target >= 0 ? target : clock;
        all.addProperty("on", true);
        all.addProperty("name", name);
        all.addProperty("at", length == 0 ? 0 : at / length);
        all.addProperty("time", time(at));
        all.addProperty("whole", time(length));
        all.addProperty("paused", paused);
        all.addProperty("busy", target >= 0);
        all.addProperty("speed", speed);
        all.addProperty("views", path.size());
        all.addProperty("along", along);
        all.addProperty("filming", film != null);
        all.addProperty("clip", clips());
        JsonArray moments = new JsonArray();
        for (int i = 0; i < marks.size(); i++) {
            JsonObject one = new JsonObject();
            int when = (Integer) marks.get(i)[0];
            one.addProperty("id", i);
            one.addProperty("kind", (String) marks.get(i)[1]);
            one.addProperty("name", (marks.get(i)[1].equals("death") ? "Death" : marks.get(i)[1].equals("won") ? "Win"
                    : marks.get(i)[1].equals("lost") ? "Defeat" : "Clip") + " at " + time(when));
            one.addProperty("at", length == 0 ? 0 : Math.min(1, (double) when / length));
            moments.add(one);
        }
        all.add("moments", moments);
        all.addProperty("filmed", film == null || to <= from ? 0 : Math.max(0, Math.min(1, (at - from) / (to - from))));
        String follow = "";
        JsonArray players = new JsonArray();
        for (Object each : client.world.playerEntities) {
            PlayerEntity one = (PlayerEntity) each;
            if (one != client.player && players.size() < 40) {
                String called = one.getGameProfile().getName();
                players.add(new JsonPrimitive(called));
                follow = one.getUuid().equals(follows) ? called : follow;
            }
        }
        all.addProperty("follow", follow);
        all.add("players", players);
        News.next.add("replay", all);
    }

    private static String time(double ms) {
        int all = (int) (ms / 1000);
        return all / 60 + ":" + (all % 60 < 10 ? "0" : "") + all % 60;
    }

    /** Whether time stands still. */
    private static boolean stands() {
        return on() && (paused || target >= 0 || film != null && ready > 0) && settle <= 0;
    }

    /** The world is about to move everyone in it. Answers whether only the camera moved. */
    public static boolean still(Object in) {
        MinecraftClient client = MinecraftClient.getInstance();
        if (!on() || in != client.world) {
            return false;
        }
        if (!stands()) {
            settle--;
            return false;
        }
        for (Object each : client.world.loadedEntities) {
            Entity one = (Entity) each;
            one.prevX = one.prevTickX = one.x;
            one.prevY = one.prevTickY = one.y;
            one.prevZ = one.prevTickZ = one.z;
            one.prevYaw = one.yaw;
            one.prevPitch = one.pitch;
            if (one instanceof LivingEntity) {
                LivingEntity body = (LivingEntity) one;
                body.prevHeadYaw = body.headYaw;
                body.prevBodyYaw = body.bodyYaw;
            }
        }
        ((World) in).checkChunk(client.player);
        return true;
    }

    /** Whether time, weather and sparks wait as well. */
    public static boolean calm(Object in) {
        MinecraftClient client = MinecraftClient.getInstance();
        return stands() && (in == client.world || in == client.particleManager);
    }
}
