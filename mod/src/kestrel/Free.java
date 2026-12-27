package kestrel;

import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.block.DoorBlock;
import net.minecraft.block.FenceGateBlock;
import net.minecraft.block.TrapdoorBlock;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.input.Input;
import net.minecraft.client.option.GameOptions;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.entity.Entity;
import net.minecraft.entity.player.ClientPlayerEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.nbt.NbtCompound;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Box;
import net.minecraft.util.math.Vec3d;
import net.minecraft.world.World;

/**
 * A camera that flies while the player stays. The player only stands there meanwhile, so a server is told nothing that
 * isn't so. Kestrel's library leaves its values out where a server's rules count, and then it ends.
 */
public final class Free {
    /** Bits of `free_set`, in the order that freecam.rs has. */
    private static final int PLAYER = 1, HAND = 2, BRIGHT = 4, HURT = 8, FREEZE = 16, TOUCH = 32, TRIPODS = 64;
    /** Blocks each second, as fast as flying in Creative. */
    private static final double SPEED = 10.9, RISE = 7.5;
    private static final double WIDE = 0.15;

    private static int camera, steer, style, speed, rise, through, view, set;

    private static final class Eye extends Entity {
        Eye(World world) {
            super(world);
            noClip = true;
        }

        @Override
        protected void initDataTracker() {}

        @Override
        protected void readCustomDataFromNbt(NbtCompound nbt) {}

        @Override
        protected void writeCustomDataToNbt(NbtCompound nbt) {}

        @Override
        public float getEyeHeight() {
            return 0;
        }

        void put(double toX, double toY, double toZ) {
            x = prevX = prevTickX = toX;
            y = prevY = prevTickY = toY;
            z = prevZ = prevTickZ = toZ;
            chunkX = (int) Math.floor(x / 16);
            chunkY = (int) Math.floor(y / 16);
            chunkZ = (int) Math.floor(z / 16);
            setBoundingBox(new Box(x - WIDE, y - WIDE, z - WIDE, x + WIDE, y + WIDE, z + WIDE));
        }
    }

    /** What the player does while the keys are for the camera. */
    private static final class Still extends Input {
        @Override
        public void tick() {
            // Before the player moves. The server of others would see someone hang in the air.
            if (has(FREEZE) && MinecraftClient.getInstance().isIntegratedServerRunning()) {
                player.velocityX = player.velocityY = player.velocityZ = 0;
                player.fallDistance = 0;
            }
        }
    }

    private static Eye eye;
    private static ClientPlayerEntity player;
    private static Input keys;
    private static final double[] pace = new double[3];
    private static int perspective;
    private static boolean steers;
    private static int hurt;
    private static long last;
    private static boolean pressed, turned, chosen;
    /** The nine cameras of this world, and which one is in use, or -1. */
    private static final double[][] tripods = new double[9][];
    private static World of;
    private static int tripod = -1;
    private static int asked = -1;
    private static boolean picking;

    private Free() {}

    static void places() {
        camera = Plugins.place("free_camera");
        steer = Plugins.place("free_steer");
        style = Plugins.place("free_style");
        speed = Plugins.place("free_speed");
        rise = Plugins.place("free_rise");
        through = Plugins.place("free_through");
        view = Plugins.place("free_view");
        set = Plugins.place("free_set");
    }

    static boolean on() {
        return eye != null;
    }

    private static boolean has(int bit) {
        return (Math.round(Plugins.get(set, 0)) & bit) != 0;
    }

    /** Whoever the hotbar and the hearts belong to. */
    static Entity body(MinecraftClient client) {
        return on() ? client.player : client.getCameraEntity();
    }

    static boolean bright() {
        return on() && has(BRIGHT);
    }

    /** With every frame. */
    static void frame(MinecraftClient client) {
        long now = System.nanoTime();
        double passed = Math.min(0.1, (now - last) / 1e9);
        last = now;
        if (client.world != of) {
            of = client.world;
            java.util.Arrays.fill(tripods, null);
        }
        boolean may = client.player != null && client.world != null && !Replay.on() && Plugins.get(set, -1) >= 0;
        if (on() && (!may || client.player != player || eye.world != client.world || client.player.getHealth() <= 0
                || client.getCameraEntity() != eye || has(HURT) && client.player.hurtTime > hurt)) {
            end(client);
        }
        if (!may) {
            pressed = turned = false;
            return;
        }
        hurt = client.player.hurtTime;
        boolean free = client.currentScreen == null;
        boolean down = free && Plugins.get(camera, 0) > 0;
        if (down && !pressed) {
            chosen = false;
        }
        if (asked >= 0) {
            chosen = true;
            tripod(client, asked);
            asked = -1;
        }
        // With the nine cameras a number can still follow, so it waits until the key is let go.
        if ((has(TRIPODS) ? pressed && !down && free : down && !pressed) && !chosen) {
            if (on()) {
                end(client);
            } else {
                begin(client, null);
            }
        }
        pressed = down;
        boolean other = free && Plugins.get(steer, 0) > 0;
        if (other && !turned && on()) {
            steers = !steers;
            player.input = steers ? keys : still();
            pace[0] = pace[1] = pace[2] = 0;
        }
        turned = other;
        if (on()) {
            if (!steers) {
                fly(client, free, passed);
            }
            BlockPos at = new BlockPos(eye);
            client.chunkCullingEnabled = !client.world.getBlockState(at).getBlock().isFullBlock();
        }
    }

    private static Input still() {
        Still still = new Still();
        // Someone who flies would sink with it.
        still.sneaking = keys.sneaking && !player.abilities.flying;
        return still;
    }

    private static void begin(MinecraftClient client, double[] at) {
        player = client.player;
        eye = new Eye(client.world);
        double x = player.x, y = player.y + player.getEyeHeight(), z = player.z;
        float yaw = player.yaw, pitch = player.pitch;
        if (at != null) {
            x = at[0];
            y = at[1];
            z = at[2];
            yaw = (float) at[3];
            pitch = (float) at[4];
        } else if (Plugins.get(view, 0) > 0) {
            boolean front = Plugins.get(view, 0) > 1;
            Vec3d ahead = player.getRotationVector(1);
            Vec3d from = new Vec3d(x, y, z);
            double far = front ? 4 : -4;
            Vec3d to = from.add(ahead.x * far, ahead.y * far, ahead.z * far);
            BlockHitResult hit = client.world.rayTrace(from, to);
            double part = hit == null ? 1 : Math.max(0, hit.pos.distanceTo(from) - 0.3) / 4;
            x += ahead.x * far * part;
            y += ahead.y * far * part;
            z += ahead.z * far * part;
            if (front) {
                yaw += 180;
                pitch = -pitch;
            }
        }
        eye.put(x, y, z);
        eye.yaw = eye.prevYaw = yaw;
        eye.pitch = eye.prevPitch = pitch;
        keys = player.input;
        player.input = still();
        client.interactionManager.cancelBlockBreaking();
        steers = false;
        pace[0] = pace[1] = pace[2] = 0;
        perspective = client.options.perspective;
        client.options.perspective = 0;
        client.setCameraEntity(eye);
    }

    private static void end(MinecraftClient client) {
        keep();
        tripod = -1;
        if (player.input instanceof Still) {
            player.input = keys;
        }
        if (client.getCameraEntity() == eye && client.player != null) {
            client.setCameraEntity(client.player);
        }
        client.options.perspective = perspective;
        client.chunkCullingEnabled = true;
        eye = null;
        player = null;
        keys = null;
    }

    private static void keep() {
        if (tripod >= 0 && eye.world == of) {
            tripods[tripod] = new double[] {eye.x, eye.y, eye.z, eye.yaw, eye.pitch};
        }
    }

    private static void tripod(MinecraftClient client, int which) {
        if (on() && tripod == which) {
            end(client);
            return;
        }
        if (on()) {
            end(client);
        }
        begin(client, tripods[which]);
        tripod = which;
        client.inGameHud.setOverlayMessage("Camera " + (which + 1), false);
    }

    private static void fly(MinecraftClient client, boolean free, double passed) {
        GameOptions o = client.options;
        double ahead = !free ? 0 : (o.forwardKey.isPressed() ? 1 : 0) - (o.backKey.isPressed() ? 1 : 0);
        double side = !free ? 0 : (o.rightKey.isPressed() ? 1 : 0) - (o.leftKey.isPressed() ? 1 : 0);
        double up = !free ? 0 : (o.jumpKey.isPressed() ? 1 : 0) - (o.sneakKey.isPressed() ? 1 : 0);
        double fast = SPEED * Plugins.get(speed, 1) * (o.sprintKey.isPressed() ? 2 : 1) / Math.max(1, Math.hypot(ahead, side));
        double a = Math.toRadians(eye.yaw);
        double[] want = {(-Math.sin(a) * ahead - Math.cos(a) * side) * fast,
            up * RISE * Plugins.get(rise, 1) * (o.sprintKey.isPressed() ? 2 : 1),
            (Math.cos(a) * ahead - Math.sin(a) * side) * fast};
        double near = 1 - Math.exp(-passed * (Plugins.get(style, 0) > 0 ? 3.5 : 40));
        double[] at = {eye.x, eye.y, eye.z};
        for (int i = 0; i < 3; i++) {
            pace[i] += (want[i] - pace[i]) * near;
        }
        int solid = Math.round(Plugins.get(through, 0));
        int steps = solid == 0 ? 1 : 1 + (int) (Math.max(Math.abs(pace[1]), Math.hypot(pace[0], pace[2])) * passed / 0.2);
        // Out of a block that it is in already, it may go anywhere.
        boolean stuck = solid != 0 && blocked(client.world, at, solid);
        for (int s = 0; s < steps; s++) {
            for (int i = 0; i < 3; i++) {
                double before = at[i];
                at[i] += pace[i] * passed / steps;
                if (solid != 0 && !stuck && blocked(client.world, at, solid)) {
                    at[i] = before;
                    pace[i] = 0;
                }
            }
        }
        eye.put(at[0], at[1], at[2]);
    }

    private static boolean blocked(World world, double[] at, int solid) {
        Box own = new Box(at[0] - WIDE, at[1] - WIDE, at[2] - WIDE, at[0] + WIDE, at[1] + WIDE, at[2] + WIDE);
        for (int x = (int) Math.floor(own.minX); x <= Math.floor(own.maxX); x++) {
            // Fences are higher than their block.
            for (int y = (int) Math.floor(own.minY) - 1; y <= Math.floor(own.maxY); y++) {
                for (int z = (int) Math.floor(own.minZ); z <= Math.floor(own.maxZ); z++) {
                    BlockPos pos = new BlockPos(x, y, z);
                    BlockState state = world.getBlockState(pos);
                    Block block = state.getBlock();
                    if (solid == 1 && (!block.getMaterial().isOpaque() || block instanceof DoorBlock
                            || block instanceof TrapdoorBlock || block instanceof FenceGateBlock)) {
                        continue;
                    }
                    Box box = block.getCollisionBox(world, pos, state);
                    if (box != null && box.intersects(own)) {
                        return true;
                    }
                }
            }
        }
        return false;
    }

    /** The mouse moved. Says whether that was for the camera. */
    static boolean turns(float x, float y) {
        if (!on() || steers) {
            return false;
        }
        eye.yaw = eye.prevYaw = eye.yaw + x * 0.15f;
        eye.pitch = eye.prevPitch = Math.max(-90, Math.min(90, eye.pitch - y * 0.15f));
        return true;
    }

    // Called by the game

    /** Whether a player moves by themselves and tells the server where they are. */
    public static boolean camera(Object who) {
        return on() ? who == player : who == MinecraftClient.getInstance().getCameraEntity();
    }

    /** A key went down. Says whether that picks one of the nine cameras, and nothing else. */
    public static boolean takes(int code) {
        if (!pressed || !has(TRIPODS)) {
            return false;
        }
        KeyBinding[] all = MinecraftClient.getInstance().options.hotbarKeys;
        for (int i = 0; i < all.length; i++) {
            if (code != 0 && all[i].getCode() == code) {
                asked = i;
                return true;
            }
        }
        return false;
    }

    /** The game leaves the own player out where they aren't the camera. */
    public static boolean main(Object who) {
        return ((PlayerEntity) who).isMainPlayer() && !(on() && who == player);
    }

    /** Whoever the game's own hotbar and hearts belong to. */
    public static Entity owner(Object client) {
        return body((MinecraftClient) client);
    }

    /** Clicks do nothing while the player only watches. */
    public static boolean idle() {
        return on() && !steers && !has(TOUCH);
    }

    /** The game looks for what the crosshair is on. That stays what the player looks at. */
    public static boolean aims(Object renderer, float part) {
        if (!on() || picking) {
            return false;
        }
        MinecraftClient client = MinecraftClient.getInstance();
        if (idle()) {
            Vec3d at = new Vec3d(player.x, player.y, player.z);
            client.result = new BlockHitResult(BlockHitResult.Type.MISS, at, null, new BlockPos(at));
            client.targetedEntity = null;
            return true;
        }
        picking = true;
        Reach.set(client, MinecraftClient.class, "ad", player);
        try {
            ((net.minecraft.client.render.GameRenderer) renderer).updateTargetedEntity(part);
        } finally {
            Reach.set(client, MinecraftClient.class, "ad", eye);
            picking = false;
        }
        return true;
    }

    public static boolean handless() {
        return on() && !has(HAND);
    }

    static boolean hides(Object who) {
        // From inside the own head there is nothing to see but its back.
        return who == player && (!has(PLAYER) || player.getBoundingBox().expand(0.4, 0.4, 0.4).contains(new Vec3d(eye.x, eye.y, eye.z)));
    }
}
