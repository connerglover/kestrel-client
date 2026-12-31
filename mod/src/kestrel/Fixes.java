package kestrel;

import com.mojang.authlib.GameProfile;
import java.awt.Graphics2D;
import java.awt.RenderingHints;
import java.awt.image.BufferedImage;
import java.io.BufferedOutputStream;
import java.io.DataOutputStream;
import java.io.File;
import java.io.FileFilter;
import java.net.IDN;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Queue;
import java.util.Set;
import java.util.concurrent.FutureTask;
import com.mojang.blaze3d.platform.GlStateManager;
import net.minecraft.block.LeavesBlock;
import net.minecraft.block.RedstoneTorchBlock;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.ChatScreen;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.network.ClientPlayNetworkHandler;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.client.render.entity.PlayerEntityRenderer;
import net.minecraft.client.texture.PlayerSkinTexture;
import net.minecraft.client.texture.Texture;
import net.minecraft.client.texture.TextureManager;
import net.minecraft.client.texture.TextureUtil;
import net.minecraft.entity.Entity;
import net.minecraft.nbt.NbtCompound;
import net.minecraft.nbt.NbtIo;
import net.minecraft.network.packet.s2c.play.PlayerSpawnS2CPacket;
import net.minecraft.util.FileIoCallback;
import net.minecraft.util.FileIoThread;
import net.minecraft.util.Identifier;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.ChunkPos;
import net.minecraft.util.math.Vec3d;
import net.minecraft.world.World;
import net.minecraft.world.chunk.RegionIo;
import net.minecraft.world.chunk.ThreadedAnvilChunkStorage;
import org.lwjgl.LWJGLException;
import org.lwjgl.input.Keyboard;
import org.lwjgl.input.Mouse;
import org.lwjgl.openal.AL;
import paulscode.sound.SoundSystem;

/** Mistakes of this version of the game that players run into, corrected. None changes what a server gets. */
public final class Fixes {
    private Fixes() {}

    /** Holes in leaves with fast graphics too, which the game only has with fancy ones. */
    static boolean leaves;

    public static void leaves(Object block, boolean fancy) {
        ((LeavesBlock) block).setGraphics(fancy || leaves);
    }

    // Chunks of the player's own worlds

    private static Map<ChunkPos, NbtCompound> waiting(Object storage) {
        return Reach.get(storage, ThreadedAnvilChunkStorage.class, "b");
    }

    /** The game forgot a chunk that changed again while it was being written. Now the newest always waits. */
    public static boolean queue(Object storage, Object place, Object data) {
        waiting(storage).put((ChunkPos) place, (NbtCompound) data);
        FileIoThread.getInstance().registerCallback((FileIoCallback) storage);
        return true;
    }

    /** Write the next one. It stays in the list until it is on the disk, since the game reads from there first. */
    public static boolean write(Object storage) {
        Map<ChunkPos, NbtCompound> all = waiting(storage);
        // The server also writes, when it stops.
        synchronized (storage) {
            if (all.isEmpty()) {
                return false;
            }
            ChunkPos place = all.keySet().iterator().next();
            NbtCompound data = all.get(place);
            if (data == null) {
                return true;
            }
            try {
                File folder = Reach.get(storage, ThreadedAnvilChunkStorage.class, "d");
                // Its many small pieces went to the compressor one by one.
                DataOutputStream out = new DataOutputStream(new BufferedOutputStream(RegionIo.write(folder, place.x, place.z), 8192));
                try {
                    NbtIo.write(data, out);
                } finally {
                    out.close();
                }
            } catch (Exception problem) {
                Hooks.say("Failed to save chunk " + place + ". " + problem);
            }
            // A newer one that came meanwhile stays.
            all.remove(place, data);
            return true;
        }
    }

    /**
     * The game closed the files of a world here while its server still wrote to them, and lost the chunk.
     * The server closes them itself once everything is written.
     */
    public static void closes(Object saves) {}

    /**
     * The game waits here for its server to send everyone away. The server also stops by itself when the
     * player leaves, and if it is the faster one nobody does this anymore: the game waited forever.
     */
    public static Object last(java.util.concurrent.Future<?> job) {
        net.minecraft.server.integrated.IntegratedServer server = MinecraftClient.getInstance().getServer();
        while (!job.isDone() && server != null && !server.isStopped()) {
            try {
                Thread.sleep(1);
            } catch (InterruptedException stop) {
                Thread.currentThread().interrupt();
                return null;
            }
        }
        return job.isDone() ? com.google.common.util.concurrent.Futures.getUnchecked(job) : null;
    }

    /** The place of a chunk in the game's table. Its own way puts many into the same one. */
    public static int hash(long place) {
        long mixed = place * 0x9E3779B97F4A7C15L;
        return (int) (mixed ^ mixed >>> 32);
    }

    // Tasks from the network

    /** The game clears the window first, and never looks at that again when it has a picture of its own. */
    public static void clear(int what) {
        if (!Between.first()) {
            GlStateManager.clear(what);
        }
    }

    private static final boolean FEW = Runtime.getRuntime().availableProcessors() < 4;

    /** The picture of all blocks is drawn without smoothing right now. */
    private static boolean sharp;

    /**
     * The game turns smoothing off for leaves and the like, and for the cracks in a block. Kestrel's blocks don't use it,
     * and mostly nothing has cracks. Switching costs more than drawing all players.
     */
    public static void sharp(Object picture, boolean blur, boolean mipmap) {
        sharp = kestrel.World.sharpens();
        if (sharp) {
            ((Texture) picture).pushFilter(blur, mipmap);
        }
    }

    public static void smooth(Object picture) {
        if (sharp) {
            sharp = false;
            ((Texture) picture).pop();
        }
    }

    public static void near(Object picture, boolean blur, boolean mipmap) {
        Crowd.near((Texture) picture, blur, mipmap);
    }

    public static void far(Object picture) {
        Crowd.far((Texture) picture);
    }

    /** The game lets other threads go first after each frame. They only need that when there are few cores. */
    public static void yield() {
        if (FEW) {
            Thread.yield();
        }
    }

    /** The game held the list while it worked through it, and the network had to wait. */
    public static boolean none(Queue<?> tasks) {
        if (Replay.due) {
            Replay.due = false;
            Replay.step(MinecraftClient.getInstance());
        }
        synchronized (tasks) {
            return tasks.isEmpty();
        }
    }

    public static Object next(Queue<?> tasks) {
        synchronized (tasks) {
            return tasks.poll();
        }
    }

    /** Whether a packet was still waiting when the player left. Hundreds of chunks could fail one by one then. */
    public static boolean late(Object task) {
        Object listener = Reach.get(task, task.getClass(), "b");
        if (!(listener instanceof ClientPlayNetworkHandler)) {
            return false;
        }
        return Reach.get(listener, ClientPlayNetworkHandler.class, "g") == null && (
                Reach.<Boolean>get(listener, ClientPlayNetworkHandler.class, "h") // It had a world.
                || !((ClientPlayNetworkHandler) listener).getClientConnection().isOpen());
    }

    public static double sky(Object world) {
        return Extras.sky(world);
    }

    /** The sun or moon is about to be drawn, after what a resource pack has for the sky. */
    public static void bind(Object textures, Object picture) {
        Skies.bind(textures, picture);
    }

    public static int slept(Object player) {
        return Parts.slept(player);
    }

    // Things that stayed in memory

    public static boolean closed(Object manager, Object id) {
        Map<Identifier, Texture> all = Reach.get(manager, TextureManager.class, "b");
        Texture old = all.remove((Identifier) id);
        if (old != null) {
            TextureUtil.deleteTexture(old.getGlId());
        }
        return true;
    }

    /** The player leaves a world, for another one or for the menu. */
    static void leave(MinecraftClient client, Object next) {
        if (client.gameRenderer != null && client.gameRenderer.getMapRenderer() != null) {
            client.gameRenderer.getMapRenderer().clearStateTextures();
        }
        skins(client);
        if (next == null) {
            Map<?, ?> torches = Reach.get(null, RedstoneTorchBlock.class, "b");
            torches.clear();
        }
    }

    /** Every player who ever came by left a skin and a cape. Those who are still listed keep theirs. */
    private static void skins(MinecraftClient client) {
        if (client.player == null || client.player.networkHandler == null) {
            return;
        }
        Set<Object> used = new HashSet<Object>();
        used.add(client.player.getSkinId());
        used.add(client.player.getCapeId());
        for (Object each : client.player.networkHandler.getPlayerList()) {
            // Straight from the entry: asking it for its skin would download one.
            used.add(Reach.get(each, PlayerListEntry.class, "e"));
            used.add(Reach.get(each, PlayerListEntry.class, "f"));
        }
        TextureManager textures = client.getTextureManager();
        Map<Identifier, Texture> all = Reach.get(textures, TextureManager.class, "b");
        for (Map.Entry<Identifier, Texture> each : new ArrayList<Map.Entry<Identifier, Texture>>(all.entrySet())) {
            if (each.getKey().getPath().startsWith("skins/") && each.getValue() instanceof PlayerSkinTexture
                    && !used.contains(each.getKey())) {
                textures.close(each.getKey());
            }
        }
    }

    /** The same as the list's own, which looks through all that go for each one that stays. */
    public static boolean drop(List<?> from, Collection<?> gone) {
        return !gone.isEmpty() && from.removeAll(gone.size() < 4 ? gone : new HashSet<Object>(gone));
    }

    /** Pictures of resource packs are shown small, and some are huge. */
    public static BufferedImage icon(BufferedImage own) {
        if (own == null || own.getWidth() <= 128 && own.getHeight() <= 128) {
            return own;
        }
        BufferedImage small = new BufferedImage(128, 128, BufferedImage.TYPE_INT_ARGB);
        Graphics2D g = small.createGraphics();
        g.setRenderingHint(RenderingHints.KEY_INTERPOLATION, RenderingHints.VALUE_INTERPOLATION_BILINEAR);
        g.drawImage(own, 0, 0, 128, 128, null);
        g.dispose();
        return small;
    }

    /** How bright each value of a color is, as the game counts it. */
    private static final double[] BRIGHT = new double[257];
    private static final byte[] NEAREST = new byte[4096];

    static {
        for (int i = 0; i < 256; i++) {
            BRIGHT[i] = Math.pow(i / 255., 2.2);
        }
        BRIGHT[256] = 9;
        for (int i = 0; i < NEAREST.length; i++) {
            NEAREST[i] = (byte) (Math.pow(i / 4096., 1 / 2.2) * 255);
        }
    }

    private static int value(double bright) {
        int near = NEAREST[Math.min(4095, (int) (bright * 4096))] & 255;
        // Powers of the same number differ in their last digits.
        while (BRIGHT[near + 1] <= bright + 1e-7) {
            near++;
        }
        return near;
    }

    /** Smaller versions of a picture. The game worked out eight powers for each pixel, most of the time that a pack took. */
    public static int[][] smaller(int levels, int width, int[][] frame) {
        int[][] all = new int[levels + 1][];
        all[0] = frame[0];
        boolean holes = false;
        // The game only looks at this many, and glass far away would look different otherwise.
        for (int i = 0; i < frame.length; i++) {
            holes |= frame[0][i] >>> 24 == 0;
        }
        for (int level = 1; level <= levels; level++) {
            if (frame[level] != null) {
                all[level] = frame[level];
                continue;
            }
            int[] from = all[level - 1];
            int[] to = new int[from.length / 4];
            int wide = width >> level;
            for (int i = 0; wide > 0 && i < to.length; i++) {
                int at = i % wide * 2 + i / wide * wide * 4;
                double a = 0;
                double r = 0;
                double g = 0;
                double b = 0;
                for (int n = 0; n < 4; n++) {
                    int pixel = from[at + (n & 1) + (n >> 1) * wide * 2];
                    if (!holes || pixel >>> 24 != 0) {
                        a += BRIGHT[pixel >>> 24];
                        r += BRIGHT[pixel >> 16 & 255];
                        g += BRIGHT[pixel >> 8 & 255];
                        b += BRIGHT[pixel & 255];
                    }
                }
                int solid = value(a / 4);
                to[i] = (holes && solid < 96 ? 0 : solid) << 24 | value(r / 4) << 16 | value(g / 4) << 8 | value(b / 4);
            }
            all[level] = to;
        }
        return all;
    }

    // Sound

    private static final List<String> paused = new ArrayList<String>();

    private static Set<String> sounds(Object system) {
        Map<String, ?> all = Reach.get(system, net.minecraft.client.sound.SoundSystem.class, "h");
        return all.keySet();
    }

    /** Only what plays is paused, so that a sound that is over doesn't start again after the pause. */
    public static boolean pause(Object system) {
        SoundSystem player = Reach.get(system, net.minecraft.client.sound.SoundSystem.class, "e");
        for (String name : sounds(system)) {
            if (player.playing(name)) {
                player.pause(name);
                paused.add(name);
            }
        }
        return true;
    }

    public static boolean resume(Object system) {
        SoundSystem player = Reach.get(system, net.minecraft.client.sound.SoundSystem.class, "e");
        Set<String> known = sounds(system);
        for (String name : paused) {
            if (known.contains(name)) {
                player.play(name);
            }
        }
        paused.clear();
        return true;
    }

    // While playing

    /** Whether a screen stays open in a portal. Chests have to close, and the chat doesn't. */
    public static boolean keeps(Object screen) {
        return screen instanceof ChatScreen || screen instanceof MenuScreen || ((Screen) screen).shouldPauseGame();
    }

    /** The finished picture goes on the screen. */
    public static void show(Object picture, int width, int height) {
        Colors.show(picture, width, height);
    }

    /** What is behind the player's back. Grass and flowers don't stop the camera. */
    public static BlockHitResult behind(World world, Vec3d from, Vec3d to) {
        return world.rayTrace(from, to, false, true, false);
    }

    /** A server showed a player whom it never listed, and the game failed at it. */
    public static GameProfile profile(Object entry, Object packet) {
        return entry != null ? ((PlayerListEntry) entry).getProfile()
                : new GameProfile(((PlayerSpawnS2CPacket) packet).getPlayerUuid(), "Player");
    }

    /** Some keyboards have keys beyond the ones the game knows. */
    public static boolean pressed(Object key) {
        int code = ((KeyBinding) key).getCode();
        return code < 0 ? code >= -100 && Mouse.isButtonDown(code + 100) : code > 0 && code < 256 && Keyboard.isKeyDown(code);
    }

    /** An address that can't exist is one that isn't found. */
    public static String ascii(String address) {
        try {
            return IDN.toASCII(address);
        } catch (IllegalArgumentException problem) {
            return "invalid.invalid";
        }
    }

    /** Above and below the world there is no light, and creatures there were black. */
    public static int light(Object who) {
        Entity e = (Entity) who;
        BlockPos at = new BlockPos(e.x, e.y + e.getEyeHeight(), e.z);
        return e.world.blockExists(at) ? e.world.getLight(at, 0) : 15 << 20;
    }

    /** The own hand stays in place while riding. */
    public static void arm(Object renderer) {
        ((PlayerEntityRenderer) renderer).getModel().riding = false;
        Shapes.hand(renderer);
    }

    /** Running in the air raises no dust. */
    public static boolean air(Object who) {
        return !((Entity) who).onGround;
    }

    /** Packs in folders of the pack folder count too. The first one of a name wins. */
    public static File[] packs(File folder, FileFilter fits) {
        Map<String, File> all = new LinkedHashMap<String, File>();
        packs(folder, fits, 3, all);
        return all.values().toArray(new File[0]);
    }

    private static void packs(File folder, FileFilter fits, int deep, Map<String, File> all) {
        File[] files = folder.listFiles();
        if (files == null) {
            return;
        }
        Arrays.sort(files);
        List<File> inside = new ArrayList<File>();
        for (File file : files) {
            if (fits.accept(file)) {
                if (!all.containsKey(file.getName())) {
                    all.put(file.getName(), file);
                }
            } else if (deep > 0 && file.isDirectory()) {
                inside.add(file);
            }
        }
        for (File file : inside) {
            packs(file, fits, deep - 1, all);
        }
    }

    /**
     * The device's own rate. With any other number the library hands over the end of a list, not its
     * start, and the driver reads what lies behind it. Now and then the game crashed there.
     */
    private static final int OWN = -1;

    /** Open the sound device that the player chose, or the computer's own if it is gone. */
    public static void speak() throws LWJGLException {
        String wanted = Speakers.wanted();
        if (!wanted.isEmpty()) {
            try {
                AL.create(wanted, OWN, 60, false);
                return;
            } catch (LWJGLException gone) {
                Hooks.say("The sound device " + wanted + " is not there. " + gone.getMessage());
            }
        }
        AL.create(null, OWN, 60, false);
    }

    /** Asking for errors makes the driver wait, twice in each frame. */
    public static boolean calm() {
        return true;
    }
}
