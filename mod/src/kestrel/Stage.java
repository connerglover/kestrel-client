package kestrel;

import com.google.gson.JsonObject;
import com.mojang.authlib.GameProfile;
import com.mojang.blaze3d.platform.GlStateManager;
import java.io.File;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.Calendar;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.block.Blocks;
import net.minecraft.block.material.Material;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.ClientPlayNetworkHandler;
import net.minecraft.client.network.ClientPlayerInteractionManager;
import net.minecraft.client.option.GameOptions;
import net.minecraft.client.render.WorldRenderer;
import net.minecraft.client.render.entity.PlayerModelPart;
import net.minecraft.client.sound.SoundCategory;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.player.ClientPlayerEntity;
import net.minecraft.entity.player.OtherClientPlayerEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.network.ClientConnection;
import net.minecraft.network.NetworkSide;
import net.minecraft.stat.StatHandler;
import net.minecraft.util.Identifier;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Box;
import net.minecraft.util.math.Vec3d;
import net.minecraft.world.Difficulty;
import net.minecraft.world.level.LevelGeneratorType;
import net.minecraft.world.level.LevelInfo;
import org.lwjgl.input.Mouse;

/**
 * The main menu shows the spot where the player stopped playing. The game draws it
 * itself, in the look the player chose, from a world that nobody plays in: for the
 * length of one picture the game gets that world and a camera without a body.
 */
final class Stage {
    /** Camera spots as steps from the player's feet, what to look at from there, and the field of view. */
    private static final double[] HOME = {-1.5, 1.75, 6.9, -1.1, 1.22, 0, 42};
    private static final double[] YOU = {0.35, 1.6, 4.2, 0, 0.98, 0, 40};
    private static final double[] BESIDE = {0, 2.6, 7.6, 0, 1.7, 0, 44};
    /** The least room for the player beside a page, as a part of the picture's height. */
    private static final double ROOM = 0.23;
    private static final double[] UP = {-3, 24, 26, 0, 27, -10, 58};
    private static final double[] DOWN = {4, 30, 34, 0, 7, -8, 56};
    private static final double[] SIDE = {-3.6, 2.3, 1.2, 0, 1.6, 0.2, 48};
    private static final double[] BEHIND = {-0.9, 2.15, -2.5, 0, 1.7, 3, 56};
    /** Ways to turn the player around, for the first one with room for the camera. */
    private static final int[] TURNS = {0, 30, -30, 60, -60, 90, -90, 135, -135, 180};
    private static final double BRIGHT = 1.6;
    /** How much of the way to the camera has to be free. With less, the menu's copy of the world gets a hole. */
    private static final double TIGHT = 0.6;
    /** How many places on the way of the camera are checked for blocks. */
    private static final int WAY = 6;
    /** Half the size of the space that the camera needs around it. */
    private static final double BODY = 0.15;
    private static final int IN = 0;
    private static final int OUT = 1;
    private static final int BOTH = 2;

    /** The player in the picture. It isn't the one who plays, so the game shows it from outside. */
    static final class Figure extends OtherClientPlayerEntity {
        /** Inside of the head there is nothing to see. */
        boolean hidden;

        Figure(ClientWorld world, GameProfile who) {
            super(world, who);
            noClip = true;
        }

        @Override
        public boolean hasSkinTexture() {
            return Skin.shown() != null;
        }

        // The names for the skin and the cape are swapped in this list of names.
        @Override
        public Identifier getCapeId() {
            return Skin.shown() == null ? super.getCapeId() : Skin.shown();
        }

        @Override
        public String getModel() {
            return Skin.shown() == null ? super.getModel() : Skin.slim() ? "slim" : "default";
        }

        @Override
        public Identifier getSkinId() {
            return Skin.cape();
        }

        @Override
        public boolean shouldRender(double x, double y, double z) {
            return !hidden;
        }

        @Override
        public boolean isPartVisible(PlayerModelPart part) {
            return MinecraftClient.getInstance().options.getEnabledPlayerModelParts().contains(part);
        }

        @Override
        public boolean isSpectator() {
            return false;
        }

        void age() {
            ticksAlive++;
            tickHandSwing();
            lastHandSwingProgress = handSwingProgress;
        }

        void stand(double x, double y, double z, double body, double head, double down) {
            updatePosition(x, y, z);
            prevX = prevTickX = x;
            prevY = prevTickY = y;
            prevZ = prevTickZ = z;
            yaw = prevYaw = bodyYaw = prevBodyYaw = (float) body;
            headYaw = prevHeadYaw = (float) head;
            pitch = prevPitch = (float) down;
        }
    }

    // What the player chose. See `ask`.
    private static String hours = "left";
    private static boolean sounds = true;
    private static boolean calm;

    /** The place on show, its world, and who stands in it. */
    private static Place at;
    private static ClientWorld world;
    private static Figure figure;
    private static Bird bird;
    private static ClientPlayerEntity eye;
    private static ClientPlayerInteractionManager hands;
    /** How far up and aside of the figure the player was, if they were in the air. */
    private static double[] lift = new double[3];
    /** The world the player just left. The game still has all of it. */
    private static Place left;
    private static ClientWorld leftWorld;
    /** The place needs a new picture. */
    private static boolean unseen;
    private static int frames;
    /** Nothing came from a file, so the game's own view distance fits. */
    private static boolean whole;

    /** Where the camera is, or on the way to: three for the place, three for the target, and the lens. */
    private static double[] now;
    private static List<double[]> path;
    private static double way;
    private static double seconds;
    private static int ease;
    private static double lens;
    private static Runnable then;
    /** Whether the place has no room for the camera, and whether that was made. */
    private static boolean tight;
    private static boolean dug;
    /** How far the camera is pulled in now, as a part of the way to the player. */
    private static double pulled;
    /** Degrees that the player is turned away from how they stood, so the camera has room. */
    private static double turned;
    /** From 1 to 0 while the player turns all the way around. */
    private static double spin;
    /** Where their body faces, and how far the head is turned from there. */
    private static double stood;
    private static double looked;
    private static double lit = 1;
    private static boolean closed;

    /** "", "fly" on the way to another place, or "play" on the way into the game. */
    private static String state = "";
    /** What hides the scene: "", "cloud", "dark" or "portal". */
    private static String veil = "";
    private static String spot = "home";
    /** Where the menu wants the camera, also while it is busy. */
    private static String aim = "home";
    private static boolean inside;
    /** Where to go, and what has arrived from there. */
    private static String wanted;
    private static volatile Place arrived;
    private static volatile String failed;
    private static boolean waiting;
    private static long waited;

    private static long last;
    private static double clock;
    private static double ticks;
    private static double easeX;
    private static double easeY;
    private static String told = "";

    private Stage() {}

    static boolean on() {
        return world != null;
    }

    /** The place on show, such as "world:FOLDER". */
    static String where() {
        return at == null ? "" : at.id;
    }

    /** The game slows down in its own main menu. This one moves. */
    public static int rate(int usual) {
        return on() ? MinecraftClient.getInstance().options.maxFramerate : usual;
    }

    /** The game changes worlds. Without a next one, the player is leaving. */
    static void change(MinecraftClient client, Object next) {
        if (next != null) {
            if (client.world != null && !Replay.on()) {
                Portal.change(client);
            }
            drop(client);
            Portal.lay();
        } else if (client.world != null && client.player != null && !Replay.on()) {
            left = null;
            try {
                boolean away = !client.isIntegratedServerRunning() && client.getCurrentServerEntry() != null;
                Place spawn = away ? Place.found(client, client.getCurrentServerEntry()) : null;
                left = spawn != null ? spawn : Place.here(client);
                leftWorld = left == null || spawn != null ? null : client.world;
                if (left != null && away && spawn == null) {
                    // The player left before the server's land was here.
                    left.save(client.world, client.getCurrentServerEntry());
                }
                if (spawn != null && Views.on) {
                    Portal.leave(client);
                }
            } catch (Throwable problem) {
                Hooks.say("This place isn't remembered. " + problem);
            }
        }
    }

    /** Give everything back to the game. */
    static void drop(MinecraftClient client) {
        if (world != null) {
            client.setCameraEntity(client.player);
        }
        world = leftWorld = null;
        at = left = null;
        eye = null;
        figure = null;
        bird = null;
        hands = null;
        path = null;
        then = null;
        now = null;
        arrived = null;
        wanted = failed = null;
        waiting = inside = false;
        state = veil = "";
        spot = "home";
        Sounds.place("");
    }

    // ---------- Places ----------

    private static ClientPlayNetworkHandler handler(MinecraftClient client) {
        return new ClientPlayNetworkHandler(client, null, new ClientConnection(NetworkSide.CLIENTBOUND),
                client.getSession().getProfile());
    }

    /** Show a place. `has` is a world that already holds it. */
    private static void show(MinecraftClient client, Place place, ClientWorld has) {
        try {
            build(client, place, has);
        } finally {
            client.world = null;
            client.player = null;
        }
    }

    private static void build(MinecraftClient client, Place place, ClientWorld has) {
        ClientPlayNetworkHandler handler = handler(client);
        ClientWorld next = has;
        if (has == null) {
            next = new ClientWorld(handler, new LevelInfo(0, LevelInfo.GameMode.CREATIVE, false, false,
                    LevelGeneratorType.DEFAULT), place.dimension, Difficulty.NORMAL, client.profiler);
        }
        eye = new ClientPlayerEntity(client, next, handler, new StatHandler()) {
            // It is where the camera is. A body below it would be in the ground, where the game dims the sky.
            @Override
            public float getEyeHeight() {
                return 0;
            }
        };
        eye.noClip = true;
        // Worlds ask for the player whenever something appears in them.
        client.world = next;
        client.player = eye;
        whole = has != null;
        if (!whole) {
            place.fill(next);
        }
        for (Entity each : new ArrayList<Entity>(next.getLoadedEntities())) {
            if (each instanceof PlayerEntity) {
                next.removeEntity(each);
            }
        }
        Skin.start(client);
        at = place;
        world = next;
        hands = new ClientPlayerInteractionManager(client, handler);
        figure = new Figure(next, client.getSession().getProfile());
        figure.inventory.selectedSlot = 0;
        figure.inventory.main[0] = place.wears[0];
        System.arraycopy(place.wears, 1, figure.inventory.armor, 0, 4);
        Bird.Look.add(client);
        bird = new Bird(next);
        next.setRainGradient(place.rain ? 1 : 0);
        next.setThunderGradient(place.thunder ? 1 : 0);
        time();
        client.particleManager.setWorld(next);
        if (has == null) {
            client.worldRenderer.setWorld(next);
        }
        land(next, place);
        closed = !next.hasDirectSunlight(new BlockPos(place.x, place.y + 1.6, place.z));
        face();
        stood = place.yaw + turned;
        looked = 0;
        figure.stand(place.x, place.y, place.z, stood, stood, 0);
        next.addEntity(-1, figure);
        double[] shoulder = perch();
        bird.put(shoulder[0], shoulder[1], shoulder[2]);
        next.addEntity(-2, bird);
        client.setCameraEntity(eye);
        Sounds.place(place.dimension == -1 ? "embers" : closed ? "cave" : place.rain ? "rain"
                : next.getBiome(new BlockPos(place.x, 0, place.z)).getTemperature(new BlockPos(place.x, place.y, place.z)) < 0.15f
                ? "snow" : next.getBiome(new BlockPos(place.x, 0, place.z)).getRainfall() <= 0 ? "dust" : "flies");
    }

    private static void time() {
        if (world == null) {
            return;
        }
        long time = at.time;
        if (hours.equals("clock")) {
            Calendar day = Calendar.getInstance();
            time = (day.get(Calendar.HOUR_OF_DAY) * 1000 + day.get(Calendar.MINUTE) * 1000 / 60 + 18000) % 24000;
        } else if (!hours.equals("left")) {
            time = hours.equals("day") ? 4000 : hours.equals("evening") ? 12300 : 17000;
        }
        world.setTimeOfDay(time);
    }

    /** Turn the player so that the camera in front of them isn't in a wall. */
    private static void face() {
        double best = -1;
        double found = 0;
        for (int turn : TURNS) {
            turned = turn;
            double free = Math.min(clear(spot(HOME)), clear(spot(YOU)));
            if (free > best + 0.05) {
                best = free;
                found = turn;
            }
            if (best > 0.95) {
                break;
            }
        }
        turned = found;
        tight = best < TIGHT;
        dug = false;
        pulled = 0;
    }

    /**
     * Someone who stopped in a shaft or a small room would have a wall in front of the
     * camera. Nobody plays in this world, so it gets a cave from the player to every
     * place where the camera stands. Their own world stays as it is.
     */
    private static void dig() {
        dug = true;
        double[] head = {at.x, at.y + 1.3, at.z};
        int count = 0;
        for (double[] kind : new double[][] {HOME, YOU, beside(0.2), beside(0.5)}) {
            double[] to = tight ? spot(kind) : pose(kind);
            for (int x = (int) Math.floor(Math.min(head[0], to[0]) - 3); x <= Math.max(head[0], to[0]) + 3; x++) {
                for (int z = (int) Math.floor(Math.min(head[2], to[2]) - 3); z <= Math.max(head[2], to[2]) + 3; z++) {
                    for (int y = Math.max(0, (int) Math.floor(at.y + 0.01)); y <= Math.max(head[1], to[1]) + 3; y++) {
                        BlockPos pos = new BlockPos(x, y, z);
                        Block block = world.getBlockState(pos).getBlock();
                        if (block.getMaterial() == Material.AIR || block.getMaterial().isFluid()) {
                            continue;
                        }
                        double[] cell = {x + 0.5, y + 0.5, z + 0.5};
                        // Rough walls, as in a cave, and the same ones each time.
                        double rough = ((x * 73856093 ^ y * 19349663 ^ z * 83492791) >>> 4 & 7) / 10d;
                        // Plants and leaves only go where they would cover the picture.
                        boolean soft = !block.getMaterial().blocksMovement() || block.getMaterial() == Material.FOLIAGE;
                        if (tight ? away(cell, head, to) < 1.5 + rough
                                : soft && (away(cell, to, to) < 2.4 || away(cell, head, to) < 1)) {
                            world.setBlockState(pos, Blocks.AIR.getDefaultState(), 2);
                            count++;
                        }
                    }
                }
            }
        }
        if (count > 0) {
            Hooks.say("The menu's copy of this place lost " + count + " blocks to make room for the camera.");
        }
    }

    /** How far a point is from the line between two others. */
    private static double away(double[] p, double[] a, double[] b) {
        double long2 = 0;
        double dot = 0;
        for (int i = 0; i < 3; i++) {
            long2 += (b[i] - a[i]) * (b[i] - a[i]);
            dot += (p[i] - a[i]) * (b[i] - a[i]);
        }
        double t = long2 == 0 ? 0 : Math.max(0, Math.min(1, dot / long2));
        double sum = 0;
        for (int i = 0; i < 3; i++) {
            sum += Math.pow(p[i] - a[i] - (b[i] - a[i]) * t, 2);
        }
        return Math.sqrt(sum);
    }

    /** Pull the camera toward the player until no block is around it, at once in and slowly out again. */
    private static void keep(double[] cam, double dt) {
        double[] head = {at.x, at.y + 1.62, at.z};
        double need = 0;
        while (need < 1 && !roomy(cam, head, need)) {
            need += 0.02;
        }
        // Inside a wall all the way: there is nothing better than where it was.
        need = need >= 1 ? 0 : need;
        double back = pulled + (need - pulled) * Math.min(1, dt * 4);
        pulled = need > pulled || !roomy(cam, head, back) ? need : back;
        for (int i = 0; i < 3; i++) {
            cam[i] += (head[i] - cam[i]) * pulled;
        }
    }

    private static boolean roomy(double[] cam, double[] head, double part) {
        double[] p = new double[3];
        for (int i = 0; i < 3; i++) {
            p[i] = cam[i] + (head[i] - cam[i]) * part;
        }
        for (int x = (int) Math.floor(p[0] - BODY); x <= Math.floor(p[0] + BODY); x++) {
            for (int y = (int) Math.floor(p[1] - BODY); y <= Math.floor(p[1] + BODY); y++) {
                for (int z = (int) Math.floor(p[2] - BODY); z <= Math.floor(p[2] + BODY); z++) {
                    Material stuff = world.getBlockState(new BlockPos(x, y, z)).getBlock().getMaterial();
                    if (stuff != Material.AIR && !stuff.isFluid()) {
                        return false;
                    }
                }
            }
        }
        return true;
    }

    /** The same for their whole body, so that no tree stands in front of an arm. */
    private static double clear(double[] to) {
        double[] left = from(-0.45, 0.8, 0, at.yaw + turned);
        double[] right = from(0.45, 0.8, 0, at.yaw + turned);
        return Math.min(free(to), Math.min(free(left, to), free(right, to)));
    }

    /** How much of the way from the player's head to the camera is free, from 0 to 1. */
    private static double free(double[] to) {
        return free(new double[] {at.x, at.y + 1.5, at.z}, to);
    }

    private static double free(double[] from, double[] to) {
        Vec3d head = new Vec3d(from[0], from[1], from[2]);
        Vec3d end = new Vec3d(to[0], to[1], to[2]);
        BlockHitResult hit = world.rayTrace(head, end, false, true, false);
        double length = head.distanceTo(end);
        return hit == null ? 1 : Math.max(0.05, (hit.pos.distanceTo(head) - 0.35) / length);
    }

    /** Steps from the player's feet, turned like the player. */
    private static double[] from(double x, double y, double z, double yaw) {
        double a = Math.toRadians(yaw);
        return new double[] {at.x + x * Math.cos(a) - z * Math.sin(a), at.y + y, at.z + z * Math.cos(a) + x * Math.sin(a)};
    }

    private static double[] spot(double[] kind) {
        double[] p = from(kind[0], kind[1], kind[2], at.yaw + turned);
        double[] l = from(kind[3], kind[4], kind[5], at.yaw + turned);
        MinecraftClient client = MinecraftClient.getInstance();
        double wide = client.width / (double) Math.max(1, client.height);
        return new double[] {p[0], p[1], p[2], l[0], l[1], l[2], kind[6] * (wide < 1.5 ? 1.15 : 1)};
    }

    /** The same, but in front of whatever is in the way. */
    private static double[] pose(double[] kind) {
        double[] out = spot(kind);
        double free = tight ? 1 : free(out);
        if (free < 1) {
            // Nearer, the player would leave the picture without a nearer target.
            double[] l = from(kind[3] * free, kind[4] + (1.5 - kind[4]) * (1 - free), kind[5], at.yaw + turned);
            double[] head = {at.x, at.y + 1.5, at.z};
            for (int i = 0; i < 3; i++) {
                out[i] = head[i] + (out[i] - head[i]) * free;
                out[i + 3] = l[i];
            }
        }
        return out;
    }

    /**
     * The way to a place. Both ends can be free with a block between them, which the camera
     * would go through, so it stays in front of that.
     */
    private static double[][] around(double[] end) {
        if (now == null || tight) {
            return new double[][] {end};
        }
        double[][] all = new double[WAY][];
        boolean blocked = false;
        double[] head = {at.x, at.y + 1.5, at.z};
        for (int i = 0; i < WAY; i++) {
            double part = (i + 1) / (double) WAY;
            all[i] = new double[7];
            for (int k = 0; k < 7; k++) {
                all[i][k] = now[k] + (end[k] - now[k]) * part;
            }
            double free = i == WAY - 1 ? 1 : free(all[i]);
            blocked |= free < 1;
            for (int k = 0; k < 3; k++) {
                all[i][k] = head[k] + (all[i][k] - head[k]) * free;
            }
        }
        return blocked ? all : new double[][] {end};
    }

    private static double[] pose(String name) {
        if (name.equals("settings") || name.startsWith("beside")) {
            return pose(beside(room(name)));
        }
        return pose(name.equals("you") ? YOU : HOME);
    }

    /** The number in "beside 220", which a theme writes, as a part of the picture. */
    private static double room(String name) {
        try {
            return Math.max(0, Math.min(1000, Integer.parseInt(name.replace("beside ", "")))) / 1000d;
        } catch (NumberFormatException none) {
            return 0.2;
        }
    }

    /**
     * The player in the middle of the free part on the right. The camera moves to the side
     * instead of turning, so this also holds when something makes it come nearer.
     */
    private static double[] beside(double room) {
        MinecraftClient client = MinecraftClient.getInstance();
        double wide = client.width / (double) Math.max(1, client.height);
        double[] kind = BESIDE.clone();
        // Half a player beside a page looks wrong, so they leave the picture then.
        double side = room * wide < ROOM ? 1.3 : 1 - room;
        double half = Math.tan(Math.toRadians(spot(kind)[6] / 2)) * wide * kind[2];
        kind[0] = kind[3] = -side * half;
        return kind;
    }

    /** Through the player's own eyes, as the game will show it. */
    private static double[] eyes() {
        double yaw = Math.toRadians(at.yaw);
        double pitch = Math.toRadians(at.pitch);
        double x = at.x + lift[0];
        double y = at.y + lift[1] + 1.62;
        double z = at.z + lift[2];
        return new double[] {x, y, z, x - Math.sin(yaw) * Math.cos(pitch) * 10, y - Math.sin(pitch) * 10,
            z + Math.cos(yaw) * Math.cos(pitch) * 10, MinecraftClient.getInstance().options.fov};
    }

    /** Nobody hovers in the menu. Whoever left in the air stands on the nearest ground below. */
    private static void land(ClientWorld world, Place place) {
        lift = new double[3];
        Block around = world.getBlockState(new BlockPos(place.x, place.y, place.z)).getBlock();
        if (around.getMaterial().isFluid() || around == Blocks.LADDER || around == Blocks.VINE) {
            return;
        }
        double[] best = null;
        double nearest = Double.MAX_VALUE;
        double sky = place.dimension == -1 ? place.y : 255;
        // Over water or nothing at all, the shore is somewhere else.
        for (int side = 0; side <= 48 && nearest > side * side; side += 4) {
            for (int i = -side; i <= side; i += 4) {
                for (int k = -side; k <= side; k += Math.abs(i) == side || side == 0 ? 4 : 2 * side) {
                    double y = ground(world, place.x + i, side == 0 ? place.y : sky, place.z + k, false);
                    if (y >= 0 && i * i + k * k < nearest) {
                        nearest = i * i + k * k;
                        best = new double[] {i, y, k};
                    }
                }
            }
        }
        if (best == null) {
            // Far out at sea they stand in the water.
            best = new double[] {0, ground(world, place.x, place.y, place.z, true), 0};
        }
        if (best[1] < 0 || nearest == 0 && place.y - best[1] < 0.01) {
            return;
        }
        lift = new double[] {-best[0], place.y - best[1], -best[2]};
        place.x += best[0];
        place.y = best[1];
        place.z += best[2];
    }

    /** The top of the first thing below that carries a player, or -1 with nothing there. So is a liquid, unless `wet`. */
    private static double ground(ClientWorld world, double x, double from, double z, boolean wet) {
        for (int y = (int) Math.floor(Math.min(from, 255)); y >= 0; y--) {
            double top = -1;
            for (int corner = 0; corner < 5; corner++) {
                BlockPos pos = new BlockPos(corner == 4 ? x : x + (corner % 2 - 0.5) * 0.58, y,
                        corner == 4 ? z : z + (corner / 2 - 0.5) * 0.58);
                BlockState state = world.getBlockState(pos);
                if (state.getBlock().getMaterial().isFluid()) {
                    return wet ? y : -1;
                }
                Box box = state.getBlock().getCollisionBox(world, pos, state);
                if (box != null && box.maxY <= from + 0.05) {
                    top = Math.max(top, box.maxY);
                }
            }
            if (top > from - 0.1 && top >= 0) {
                return top;
            }
            if (top >= 0 && open(world, new BlockPos(x, top + 0.5, z)) && open(world, new BlockPos(x, top + 1.5, z))) {
                return top;
            }
        }
        return -1;
    }

    private static boolean open(ClientWorld world, BlockPos pos) {
        BlockState state = world.getBlockState(pos);
        return state.getBlock().getCollisionBox(world, pos, state) == null;
    }

    private static double[] perch() {
        return from(0.37, 1.6, 0, at.yaw + turned);
    }

    // ---------- Moving ----------

    private static void go(double time, int how, Runnable done, double[]... spots) {
        path = new ArrayList<double[]>();
        path.add(now == null ? spots[0] : now);
        for (double[] each : spots) {
            path.add(each);
        }
        lens = path.get(0)[6];
        way = 0;
        seconds = calm ? 0.001 : time;
        ease = how;
        then = done;
    }

    private static double curve(double a, double b, double c, double d, double t) {
        return 0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t * t * t);
    }

    private static void move(double dt) {
        if (path == null) {
            return;
        }
        way = Math.min(1, way + dt / seconds);
        if (state.equals("fly") && ease == IN && way > 0.45 && !Portal.on()) {
            veil = closed || at.dimension != 0 ? "dark" : "cloud";
        }
        double t = ease == IN ? way * way : ease == OUT ? 1 - Math.pow(1 - way, 3)
                : way < 0.5 ? 4 * way * way * way : 1 - Math.pow(2 - 2 * way, 3) / 2;
        int steps = path.size() - 1;
        int i = Math.min(steps - 1, (int) (t * steps));
        double part = t * steps - i;
        double[] out = new double[7];
        for (int k = 0; k < 6; k++) {
            out[k] = curve(path.get(Math.max(0, i - 1))[k], path.get(i)[k], path.get(i + 1)[k],
                    path.get(Math.min(steps, i + 2))[k], part);
        }
        out[6] = lens + (path.get(steps)[6] - lens) * t;
        now = out;
        if (way >= 1) {
            path = null;
            Runnable next = then;
            then = null;
            if (next != null) {
                next.run();
            }
        }
    }

    /** Fly to another place, or show the first one. */
    static void travel(final String id) {
        if (inside || Portal.busy() || state.equals("play") || id.equals(wanted) || wanted == null && on() && id.equals(where())) {
            return;
        }
        wanted = id;
        if (state.equals("fly")) {
            return;
        }
        state = "fly";
        arrived = null;
        failed = null;
        waiting = false;
        fetch(id);
        if (!on()) {
            veil = "cloud";
            waiting = true;
            waited = System.nanoTime();
            return;
        }
        if (server(id) || server(where())) {
            Portal.fly();
        }
        Sounds.play("fly");
        Sounds.play("call");
        bird.mode(Bird.LEAD);
        spot = "home";
        Runnable hidden = new Runnable() {
            @Override
            public void run() {
                waiting = true;
                waited = System.nanoTime();
            }
        };
        go(1.15, IN, hidden, closed ? pose("settings") : pose(UP));
    }

    private static void fetch(final String id) {
        Requests.away(new Runnable() {
            @Override
            public void run() {
                try {
                    Place found = Place.load(id);
                    if (found == null) {
                        failed = id;
                    } else {
                        arrived = found;
                    }
                } catch (Throwable problem) {
                    Hooks.say("Could not show " + id + ". " + problem);
                    failed = id;
                }
            }
        });
    }

    /** Behind the clouds: put the next place there, and wait until enough of it can be seen. */
    private static void arrive(MinecraftClient client) {
        if (arrived != null && !arrived.id.equals(wanted)) {
            // The player changed their mind on the way.
            arrived = null;
            fetch(wanted);
        }
        if (failed != null) {
            boolean stay = failed.equals(wanted);
            failed = null;
            if (!stay) {
                fetch(wanted);
                return;
            }
            waiting = false;
            wanted = null;
            if (on()) {
                land();
            } else {
                state = veil = "";
            }
            return;
        }
        if (arrived != null) {
            Place next = arrived;
            arrived = null;
            show(client, next, null);
            now = closed ? pose("settings") : pose(DOWN);
            bird.put(now[0], now[1], now[2]);
            bird.mode(Bird.LEAD);
            waited = System.nanoTime();
            return;
        }
        if (on() && at.id.equals(wanted) && System.nanoTime() - waited > 350000000L && (built(client)
                || System.nanoTime() - waited > 4000000000L)) {
            waiting = false;
            wanted = null;
            land();
        }
    }

    private static void land() {
        veil = "";
        Portal.land();
        spot = aim;
        go(1.65, OUT, new Runnable() {
            @Override
            public void run() {
                settle();
            }
        }, pose(spot));
    }

    private static void settle() {
        state = "";
        bird.mode(Bird.LAND);
        Sounds.play("arrive");
        // Another page may have opened on the way.
        look(aim);
    }

    static boolean built(MinecraftClient client) {
        return unbuilt(client) < 8;
    }

    /** Whether the place that the player comes back to is still on its way. */
    static boolean coming(MinecraftClient client) {
        return !broken && (left != null || on() && inside && !built(client));
    }

    /** How many parts of the land near the player still have to be built. */
    static int unbuilt(MinecraftClient client) {
        return Reach.<Set<?>>get(client.worldRenderer, WorldRenderer.class, "l").size(); // chunksToRebuild
    }

    /** Into the player's eyes, and then into the game. */
    static void play(String id, final Runnable open) {
        if (state.equals("play") && !inside || Portal.busy()) {
            // It is on its way already.
            return;
        }
        Runnable done = new Runnable() {
            @Override
            public void run() {
                inside = on();
                open.run();
            }
        };
        boolean here = on() && !inside && state.isEmpty();
        if (server(id)) {
            // The place on show is where the player left, not where they will be.
            if (here) {
                state = "play";
                spot = "home";
                bird.mode(Bird.HOVER);
                go(1.7, IN, null, pose(SIDE));
            }
            Sounds.play("dive");
            Portal.enter(done);
        } else if (!here) {
            open.run();
        } else if (!id.equals(where())) {
            // Away from here, since the next picture is of another world.
            state = "play";
            spot = "home";
            bird.mode(Bird.LEAD);
            Sounds.play("fly");
            go(1.15, IN, done, closed ? pose("settings") : pose(UP));
            // The name of the next world is readable on this one.
            veil = "dark";
        } else {
            state = "play";
            spot = "home";
            bird.mode(Bird.HOVER);
            Sounds.play("dive");
            go(2.15, BOTH, done, pose(SIDE), pose(BEHIND), eyes());
        }
    }

    private static boolean server(String id) {
        return id.startsWith("server:");
    }

    static boolean calm() {
        return calm;
    }

    /** Show the place somebody left last, once it is known. */
    static void first(String id) {
        MinecraftClient client = MinecraftClient.getInstance();
        if (!on() && left == null && !broken && Requests.loading.isEmpty() && !client.isIntegratedServerRunning()) {
            travel(id);
        }
    }

    /** What the menu asks for. */
    static void ask(MinecraftClient client, String name, com.google.gson.JsonArray args) {
        String first = args.size() > 1 ? args.get(1).getAsString() : "";
        if (name.equals("home_go")) {
            travel(first);
        } else if (name.equals("home_step")) {
            travel(News.beside(wanted != null ? wanted : where(), (int) args.get(1).getAsDouble()));
        } else if (name.equals("home_look")) {
            look(first);
        } else if (name.equals("home_choice")) {
            quiet = args.get(6).getAsBoolean();
            choose(first, args.get(2).getAsBoolean() && !quiet, args.get(3).getAsFloat(), args.get(4).getAsString(),
                    args.get(5).getAsBoolean());
        }
    }

    /** Where the camera should stand for a page of the menu. */
    static void look(String to) {
        if (!to.equals("you")) {
            Skin.undo();
        }
        aim = to;
        if (!on() || !state.isEmpty() || spot.equals(to)) {
            return;
        }
        // Only the size of the window changed.
        boolean same = spot.startsWith("beside") && to.startsWith("beside");
        spot = to;
        if (!same) {
            Sounds.play("glide");
        }
        if (to.equals("you")) {
            wave();
        }
        go(1.05, BOTH, null, around(pose(to)));
    }

    /** All the way around, with the other skin on. */
    static void turn() {
        spin = calm || !on() ? 0 : 1;
        if (spin == 0) {
            Skin.change();
        }
    }

    static void wave() {
        if (figure != null) {
            figure.swingHand();
            if (bird.mode == Bird.PERCH) {
                bird.mode(Bird.HOVER);
            }
        }
    }

    /** The player listens to something else. */
    private static boolean quiet;

    static void choose(String hours, boolean sounds, float loud, String beside, boolean calm) {
        boolean other = !Stage.hours.equals(hours);
        Stage.hours = hours;
        Stage.sounds = sounds;
        Stage.calm = calm;
        Sounds.set(sounds, loud);
        Bird.hidden = beside.equals("nobody");
        Pet.choose(beside);
        if (other) {
            time();
        }
    }

    // ---------- Each picture ----------

    /** Answers whether the place is drawn, so the menu can leave its own background out. */
    static boolean draw(MinecraftClient client, boolean home) {
        if (!broken) {
            try {
                step(client, home);
            } catch (Throwable problem) {
                // The menu works without it.
                Hooks.say("The menu shows no place. " + problem);
                problem.printStackTrace();
                broken = true;
                drop(client);
                tell();
            }
        }
        return on();
    }

    private static boolean broken;

    private static void step(MinecraftClient client, boolean home) {
        // Coming back from a game, or from one that didn't open.
        if (left != null && (!Portal.closing() || Portal.covers())) {
            Place place = left;
            left = null;
            show(client, place, leftWorld);
            leftWorld = null;
            unseen = true;
            frames = 0;
            inside = true;
            now = eyes();
            figure.stand(at.x, at.y, at.z, at.yaw, at.yaw, at.pitch);
            state = "play";
            // On the shoulder it would fill the picture.
            double[] beside = from(1.5, 2.5, -0.4, at.yaw);
            bird.put(beside[0], beside[1], beside[2]);
            bird.mode(Bird.HOVER);
        }
        // The light goes out first, over what the player saw last.
        if (home && inside && Requests.loading.isEmpty() && !Way.leaving() && !Portal.closing()) {
            now = eyes();
            state = "play";
            veil = "";
            inside = false;
            figure.stand(at.x, at.y, at.z, at.yaw, at.yaw, at.pitch);
            stood = at.yaw;
            lit = 0;
            looked = 0;
            bird.mode(Bird.HOVER);
            Sounds.play("rise");
            go(1.9, BOTH, new Runnable() {
                @Override
                public void run() {
                    settle();
                }
            }, pose(BEHIND), pose(SIDE), pose(spot = aim));
        }
        long time = System.nanoTime();
        double dt = Math.min(0.05, (time - last) / 1e9);
        last = time;
        if (waiting) {
            arrive(client);
        }
        if (on() && now != null) {
            clock += dt;
            move(dt);
            // The picture for the list of worlds comes first, and shows the place as it is.
            if (!dug && !unseen) {
                dig();
            }
            picture(client, dt);
            // The first pictures of a shaded look are dark.
            if (unseen && ++frames > 8) {
                // The same view as in the game, but without the hand and the HUD.
                unseen = false;
                String name = at.id.substring(at.id.indexOf(':') + 1);
                Requests.picture(client, at.id.startsWith("world:")
                        ? new File(new File(News.saves(), name), Requests.PICTURE)
                        : new File(Place.file(name).getPath().replaceAll("dat$", "jpg")), 100);
            }
        }
        tell();
    }

    private static double[] minus(double[] a, int i, double[] b, int k) {
        return new double[] {a[i] - b[k], a[i + 1] - b[k + 1], a[i + 2] - b[k + 2]};
    }

    private static double[] unit(double[] a) {
        double n = Math.max(1e-9, Math.sqrt(a[0] * a[0] + a[1] * a[1] + a[2] * a[2]));
        return new double[] {a[0] / n, a[1] / n, a[2] / n};
    }

    private static double turn(double degrees) {
        return degrees - 360 * Math.floor((degrees + 180) / 360);
    }

    private static void picture(MinecraftClient client, double dt) {
        double mouseX = Mouse.isInsideWindow() || Hooks.after != null ? Views.mouseX * 2.0 / client.width - 1 : 0;
        double mouseY = Mouse.isInsideWindow() || Hooks.after != null ? Views.mouseY * 2.0 / client.height - 1 : 0;
        easeX += (mouseX - easeX) * Math.min(1, dt * 3.5);
        easeY += (mouseY - easeY) * Math.min(1, dt * 3.5);
        double sway = calm || state.equals("play") ? 0 : 1;
        double[] ahead = unit(minus(now, 3, now, 0));
        double[] right = unit(new double[] {-ahead[2], 0, ahead[0]});
        double[] up = {right[1] * ahead[2] - right[2] * ahead[1], right[2] * ahead[0] - right[0] * ahead[2],
            right[0] * ahead[1] - right[1] * ahead[0]};
        // The camera drifts a little and leans toward the mouse.
        double side = sway * (easeX * 0.22 + Math.sin(clock * 0.23) * 0.06);
        double[] cam = {now[0] + right[0] * side, now[1] + sway * (-easeY * 0.12 + Math.sin(clock * 0.31) * 0.035),
            now[2] + right[2] * side};
        keep(cam, dt);
        double[] toward = unit(new double[] {now[3] - cam[0], now[4] - cam[1], now[5] - cam[2]});
        eye.updatePosition(cam[0], cam[1], cam[2]);
        eye.prevX = eye.prevTickX = eye.x;
        eye.prevY = eye.prevTickY = eye.y;
        eye.prevZ = eye.prevTickZ = eye.z;
        eye.yaw = eye.prevYaw = (float) Math.toDegrees(Math.atan2(-toward[0], toward[2]));
        eye.pitch = eye.prevPitch = (float) -Math.toDegrees(Math.asin(toward[1]));
        // The game bends the view with this, as it does in a portal.
        eye.timeInPortal = eye.lastTimeInPortal = calm ? 0 : (float) Portal.level() * 0.85f;

        // The head follows the mouse, as if it were on a pane a little in front of the camera.
        double tall = Math.tan(Math.toRadians(now[6] / 2));
        double wide = tall * client.width / client.height;
        double[] head = {at.x, at.y + 1.62, at.z};
        double[] aim = new double[3];
        for (int i = 0; i < 3; i++) {
            aim[i] = ahead[i] + right[i] * easeX * wide - up[i] * easeY * tall;
        }
        aim = unit(aim);
        double far = Math.sqrt(Math.pow(cam[0] - head[0], 2) + Math.pow(cam[1] - head[1], 2) + Math.pow(cam[2] - head[2], 2));
        for (int i = 0; i < 3; i++) {
            aim[i] = aim[i] * far * 0.55 + cam[i] - head[i];
        }
        boolean playing = state.equals("play") || inside;
        // Back to how they stood while the camera moves in, and turned again on the way out.
        double body = at.yaw + (playing ? 0 : turned);
        body = stood + turn(body - stood) * Math.min(1, dt * 5);
        stood = body;
        double lookX = playing ? 0 : Math.max(-57, Math.min(57, turn(Math.toDegrees(Math.atan2(-aim[0], aim[2])) - body)));
        double lookY = playing ? at.pitch : Math.max(-34, Math.min(30, -Math.toDegrees(
                Math.atan2(aim[1], Math.sqrt(aim[0] * aim[0] + aim[2] * aim[2])))));
        double near = Math.min(1, dt * 9);
        looked += (lookX - looked) * near;
        double round = 0;
        if (spin > 0) {
            double before = spin;
            spin = Math.max(0, spin - dt * 1.7);
            if (before > 0.5 && spin <= 0.5) {
                Skin.change();
            }
            double part = 1 - spin;
            round = 360 * (part < 0.5 ? 4 * part * part * part : 1 - Math.pow(2 - 2 * part, 3) / 2);
        }
        figure.stand(at.x, at.y, at.z, body + round, body + round + looked, figure.pitch + (lookY - figure.pitch) * near);
        figure.hidden = Math.abs(cam[0] - head[0]) + Math.abs(cam[1] - head[1]) + Math.abs(cam[2] - head[2]) < 0.95;
        fly(dt, cam, ahead, right, up, body, lookX, lookY);

        GameOptions o = client.options;
        float fov = o.fov;
        float gamma = o.gamma;
        int view = o.viewDistance;
        int perspective = o.perspective;
        boolean hud = o.hudHidden;
        boolean bob = o.bobView;
        boolean debug = o.debugEnabled;
        ClientPlayerInteractionManager was = client.interactionManager;
        try {
            client.world = world;
            client.player = eye;
            client.interactionManager = hands;
            if (client.getCameraEntity() != eye) {
                client.setCameraEntity(eye);
            }
            o.fov = (float) now[6];
            // Nights are bright enough to see the player, and as dark as in the game once the camera is there.
            lit += ((playing ? 0 : 1) - lit) * Math.min(1, dt * 1.6);
            o.gamma = (float) (gamma + Math.max(0, BRIGHT - gamma) * lit);
            o.hudHidden = true;
            o.perspective = 0;
            o.bobView = false;
            o.debugEnabled = false;
            if (!whole) {
                o.viewDistance = Math.min(view, Place.REACH);
            }
            ticks = Math.min(3, ticks + dt * 20);
            while (ticks >= 1) {
                ticks--;
                tick(client);
            }
            world.checkChunk(bird, false);
            GlStateManager.enableDepthTest();
            // Behind the clouds nothing has to be smooth, so more of the place is built.
            client.gameRenderer.renderWorld((float) ticks, System.nanoTime() + (waiting ? 25000000L : 3000000L));
            client.gameRenderer.disableLightmap();
            GlStateManager.disableFog();
        } finally {
            client.world = null;
            client.player = null;
            client.interactionManager = was;
            client.result = null;
            client.targetedEntity = null;
            o.fov = fov;
            o.gamma = gamma;
            o.viewDistance = view;
            o.perspective = perspective;
            o.hudHidden = hud;
            o.bobView = bob;
            o.debugEnabled = debug;
        }
    }

    private static void fly(double dt, double[] cam, double[] ahead, double[] right, double[] up, double body,
            double lookX, double lookY) {
        // A pet with a lantern has no room on the shoulder and stays in the air beside it.
        double[] to = Pet.now == null ? from(0.37, 1.6, 0, body)
                : from(1.05, 2 + (calm ? 0 : Math.sin(clock * 1.3) * 0.05), -0.2, body);
        if (bird.mode == Bird.LEAD) {
            double x = 0.5 + Math.sin(clock * 2) * 0.35;
            double y = -0.3 + Math.sin(clock * 2.6) * 0.18;
            for (int i = 0; i < 3; i++) {
                to[i] = cam[i] + right[i] * x + up[i] * y + ahead[i] * 3.4;
            }
        } else if (bird.mode == Bird.HOVER) {
            to = from(1.5 + Math.sin(clock * 0.8) * 0.25, 2.5 + Math.sin(clock * 1.3) * 0.1, -0.4, body);
            if (bird.since > 5 && state.isEmpty()) {
                bird.mode(Bird.LAND);
            }
        } else if (bird.mode == Bird.LAND) {
            if (Math.abs(bird.x - to[0]) + Math.abs(bird.y - to[1]) + Math.abs(bird.z - to[2]) < 0.15) {
                bird.mode(Bird.PERCH);
                bird.wait = 9 + Math.random() * 12;
            }
        } else if (bird.since > bird.wait && !calm && state.isEmpty()) {
            bird.mode(Bird.HOVER);
        }
        bird.step(dt, to, -Math.toRadians(body), -Math.toRadians(lookX), Math.toRadians(lookY));
    }

    private static Field volumes;

    /** What the game does 20 times a second, as far as it only is for the eye. */
    @SuppressWarnings("unchecked")
    private static void tick(MinecraftClient client) {
        for (Entity each : world.getLoadedEntities()) {
            each.prevX = each.prevTickX = each.x;
            each.prevY = each.prevTickY = each.y;
            each.prevZ = each.prevTickZ = each.z;
            if (each instanceof LivingEntity && each != figure) {
                LivingEntity one = (LivingEntity) each;
                one.ticksAlive++;
                one.prevYaw = one.yaw;
                one.prevPitch = one.pitch;
                one.prevBodyYaw = one.bodyYaw;
                one.prevHeadYaw = one.headYaw;
                // Legs come to rest.
                one.field_6748 = one.field_6749;
                one.field_6749 *= 0.8f;
            }
        }
        figure.age();
        client.gameRenderer.tick();
        client.worldRenderer.tick();
        client.particleManager.tick();
        Map<SoundCategory, Float> loud = null;
        try {
            if (volumes == null) {
                volumes = World.field(GameOptions.class, Map.class);
            }
            if (!sounds) {
                // Water, fire and lava make their sounds together with their sparks.
                loud = (Map<SoundCategory, Float>) volumes.get(client.options);
                volumes.set(client.options, java.util.Collections.singletonMap(SoundCategory.MASTER, 0f));
            }
            client.getSoundManager().updateListenerPosition(eye, 1);
            world.spawnRandomParticles((int) Math.floor(at.x), (int) Math.floor(at.y), (int) Math.floor(at.z));
        } catch (IllegalAccessException impossible) {
            throw new IllegalStateException(impossible);
        } finally {
            if (loud != null) {
                try {
                    volumes.set(client.options, loud);
                } catch (IllegalAccessException impossible) {
                    throw new IllegalStateException(impossible);
                }
            }
        }
        // The place has sounds of its own, so no music over them.
        Sounds.hush(client, sounds || quiet);
    }

    private static final java.nio.ByteBuffer ROW = org.lwjgl.BufferUtils.createByteBuffer(16384 * 4);
    private static long measured;
    private static boolean lightTop;
    private static boolean lightLow;

    /** How bright the picture is behind the menu's words, so a theme can choose theirs. */
    static void measure(MinecraftClient client) {
        long time = System.currentTimeMillis();
        if (!on() || time - measured < 400 || client.width > 16384) {
            return;
        }
        measured = time;
        lightTop = bright(client, 0.92, 0.98, 1, lightTop);
        lightLow = bright(client, 0.06, 0.4, 0.46, lightLow);
    }

    /** Whether a part of the picture is light. It has to change clearly before the answer does. */
    private static boolean bright(MinecraftClient client, double low, double high, double wide, boolean was) {
        int count = Math.max(1, (int) (client.width * wide));
        double all = 0;
        int seen = 0;
        for (int row = 0; row < 4; row++) {
            ROW.clear();
            org.lwjgl.opengl.GL11.glReadPixels(0, (int) (client.height * (low + (high - low) * row / 3)), count, 1,
                    org.lwjgl.opengl.GL11.GL_RGBA, org.lwjgl.opengl.GL11.GL_UNSIGNED_BYTE, ROW);
            for (int x = 0; x < count; x += 8, seen++) {
                all += 0.2126 * linear(ROW.get(x * 4)) + 0.7152 * linear(ROW.get(x * 4 + 1))
                        + 0.0722 * linear(ROW.get(x * 4 + 2));
            }
        }
        return all / seen > (was ? 0.3 : 0.38);
    }

    private static double linear(byte part) {
        return Math.pow((part & 255) / 255.0, 2.2);
    }

    /** Let the menu know, once something is different. */
    static void tell() {
        JsonObject one = new JsonObject();
        one.addProperty("on", on());
        one.addProperty("id", wanted != null ? wanted : where());
        one.addProperty("state", state);
        one.addProperty("light_top", lightTop);
        one.addProperty("light_low", lightLow);
        one.addProperty("veil", Portal.on() ? "portal" : veil);
        String now = one.toString();
        if (!now.equals(told)) {
            told = now;
            News.next.add("stage", one);
        }
    }

    /** The menu opened again and knows nothing. */
    static void forget() {
        told = "";
    }
}
