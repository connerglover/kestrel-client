package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.JsonElement;
import com.google.gson.JsonPrimitive;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Random;
import net.minecraft.block.Blocks;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.ClientTickTracker;
import net.minecraft.entity.Entity;
import net.minecraft.entity.mob.ZombieEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.entity.player.ServerPlayerEntity;
import net.minecraft.entity.projectile.AbstractArrowEntity;
import net.minecraft.item.ArmorItem;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.nbt.NbtCompound;
import net.minecraft.server.integrated.IntegratedServer;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Box;
import net.minecraft.util.math.Vec3d;
import net.minecraft.world.Difficulty;
import net.minecraft.world.World;
import net.minecraft.world.level.LevelInfo;

/**
 * Aim practice in a small world of its own. It is an offline world that no list
 * shows, and nothing here ever runs in another world or on a server.
 */
final class Practice {
    /** Beside the player's worlds, so that no list of them has it. */
    static final String WORLD = "../kestrel places/practice";
    /** Grass at 4, and nothing on it. */
    static final String LAND = "3;minecraft:bedrock,2*minecraft:dirt,minecraft:grass;1;";
    private static final String[] LEVELS = {"Easy", "Normal", "Hard"};
    private static final int READY = 60;
    private static final int GROUND = 4;
    /** The ledge for block clutches: its middle, its top and how far it goes from the middle. */
    private static final int LEDGE = 200;
    private static final int TOP = 60;
    private static final int WIDE = 2;
    private static final int DEEP = 12;
    private static final Random CHANCE = new Random();

    /** The one that goes on, or null. Its numbers belong to whoever holds its lock. */
    private static Practice now;
    private static JsonObject best;

    private final String mode;
    private final String level;
    private final int hard;
    private final int seconds;

    private boolean made;
    /** Nothing counts any more, and then the menu shows how it went. */
    private boolean over;
    private boolean told;
    private int ticks;
    private int seen = -1;
    private final List<Target> targets = new ArrayList<Target>();

    // Bow
    private final Map<Integer, double[]> flying = new HashMap<Integer, double[]>();
    private int hits;
    private int arrows;
    private int row;
    private int longestRow;
    private boolean ding;

    // Tracking
    private long then;
    private long whole;
    private long on;
    private long streak;
    private long longest;
    private int attacks;
    private int clicks;
    private int clicksOn;

    // Block clutch
    private int saves;
    private int placed;
    private int wait = 40;
    /** Steps since the player was knocked off, or -1 while they wait for it. */
    private int fell = -1;
    private int stood;
    private boolean beyond;
    private boolean first;
    private final List<Integer> firsts = new ArrayList<Integer>();

    private Practice(String mode, String level, int seconds) {
        this.mode = mode;
        this.level = level;
        this.hard = Math.max(0, Arrays.asList(LEVELS).indexOf(level));
        this.seconds = seconds;
    }

    /** Someone who walks around to be aimed at. The game's own mind for it is off. */
    private static final class Target {
        ZombieEntity body;
        double heading;
        double up;
        double side = 1;
    }

    static boolean here(MinecraftClient client) {
        return client.isIntegratedServerRunning() && client.getServer() != null
                && WORLD.equals(client.getServer().getLevelName());
    }

    // ---------- What the menu asks for ----------

    static void ask(MinecraftClient client, String name, JsonArray args) {
        if (name.equals("practice_start")) {
            now = new Practice(args.get(1).getAsString(), args.get(2).getAsString(), (int) args.get(3).getAsDouble());
            Requests.practice(client);
        } else if (name.equals("practice_again") && here(client) && now != null) {
            now = new Practice(now.mode, now.level, now.seconds);
            tell(null);
            client.setScreen(null);
        } else if (name.equals("practice_leave") && here(client)) {
            Hooks.leave();
        }
    }

    /** What the menu shows: the best of each kind, and how the last one went. */
    static void tell(JsonObject result) {
        JsonObject all = new JsonObject();
        JsonObject list = new JsonObject();
        for (Map.Entry<String, JsonElement> one : best().entrySet()) {
            list.add(one.getKey(), one.getValue().getAsJsonObject().get("text"));
        }
        all.add("best", list);
        if (result != null) {
            all.add("result", result);
        }
        News.next.add("practice", all);
    }

    private static File file() {
        return new File(MinecraftClient.getInstance().runDirectory, "kestrel-practice.json");
    }

    private static JsonObject best() {
        if (best == null) {
            best = new JsonObject();
            if (file().isFile()) {
                try {
                    JsonObject read = new JsonParser().parse(
                            new String(Files.readAllBytes(file().toPath()), StandardCharsets.UTF_8)).getAsJsonObject();
                    for (Map.Entry<String, JsonElement> one : read.entrySet()) {
                        one.getValue().getAsJsonObject().get("score").getAsInt();
                        one.getValue().getAsJsonObject().get("text").getAsString();
                    }
                    best = read;
                } catch (Exception problem) {
                    Hooks.say("Could not read " + file().getName() + ". " + problem);
                    file().renameTo(new File(file().getPath() + ".damaged-" + System.currentTimeMillis()));
                }
            }
        }
        return best;
    }

    private String key() {
        return mode + " " + level + " " + seconds;
    }

    private int record() {
        JsonElement had = best().get(key());
        return had == null ? 0 : had.getAsJsonObject().get("score").getAsInt();
    }

    /** Whether this is the best so far. Keeps it then. */
    private boolean keep(int score, String text) {
        if (score <= record()) {
            return false;
        }
        JsonObject one = new JsonObject();
        one.addProperty("score", score);
        one.addProperty("text", text);
        best().add(key(), one);
        try {
            Path part = new File(file().getPath() + ".part").toPath();
            Files.write(part, best().toString().getBytes(StandardCharsets.UTF_8));
            Files.move(part, file().toPath(), StandardCopyOption.REPLACE_EXISTING);
        } catch (Exception problem) {
            Hooks.say("Could not save " + file().getName() + ". " + problem);
        }
        return true;
    }

    // ---------- With the game ----------

    /** Runs with every frame. */
    static void frame(MinecraftClient client) {
        if (now == null || client.world == null || client.player == null || Replay.on()) {
            return;
        }
        if (!here(client)) {
            now = null;
            return;
        }
        now.play(client);
    }

    private void play(final MinecraftClient client) {
        long time = System.nanoTime();
        long took = then == 0 ? 0 : Math.min(time - then, 250000000L);
        then = time;
        if (client.isPaused() || told) {
            return;
        }
        synchronized (this) {
            if (ding) {
                ding = false;
                client.player.playSound("random.successful_hit", 0.3f, 0.6f);
            }
            if (mode.equals("tracking") && made && ticks >= READY) {
                follow(client, took);
            }
            attacks = Plugins.attacks;
        }
        if (client.player.ticksAlive == seen) {
            return;
        }
        if (seen < 0) {
            client.player.inventory.selectedSlot = 0;
        }
        seen = client.player.ticksAlive;
        // The game takes the difficulty from this side, and there are no targets on Peaceful.
        client.world.getLevelProperties().setDifficulty(Difficulty.EASY);
        final IntegratedServer server = client.getServer();
        boolean ends;
        synchronized (this) {
            ends = made && seconds > 0 && ticks >= READY + seconds * 20 || over;
            over = told = ends;
        }
        if (ends) {
            tell(result());
            client.setScreen(new MenuScreen(MenuScreen.PAUSED));
            return;
        }
        server.submit(new Runnable() {
            @Override
            public void run() {
                List<ServerPlayerEntity> players = server.getPlayerManager().getPlayers();
                if (now == Practice.this && !players.isEmpty()) {
                    synchronized (Practice.this) {
                        step(server.worlds[0], players.get(0));
                    }
                }
            }
        });
    }

    /** One of the server's steps. */
    private void step(World world, ServerPlayerEntity player) {
        if (over) {
            return;
        }
        if (!made) {
            make(world, player);
            made = true;
        }
        player.setHealth(player.getMaxHealth());
        player.getHungerManager().setFoodLevel(20);
        player.fallDistance = 0;
        ticks++;
        if (mode.equals("clutch")) {
            clutch(world, player);
            return;
        }
        if (Math.abs(player.x - 0.5) > 4 || Math.abs(player.z - 0.5) > 4) {
            player.networkHandler.requestTeleport(0.5, GROUND, 0.5, player.yaw, player.pitch);
        }
        for (Target target : targets) {
            if (mode.equals("bow")) {
                walk(target);
            } else {
                strafe(target, player);
            }
            place(target);
        }
        if (mode.equals("bow")) {
            shots(world, player);
        }
    }

    private void make(World world, ServerPlayerEntity player) {
        for (Object each : new ArrayList<Object>(world.loadedEntities)) {
            if (!(each instanceof PlayerEntity)) {
                ((Entity) each).remove();
            }
        }
        for (String rule : new String[] {"doMobSpawning", "doDaylightCycle", "doMobLoot"}) {
            world.getGameRules().setGameRule(rule, "false");
        }
        world.setTimeOfDay(6000);
        world.getLevelProperties().setDifficulty(Difficulty.EASY);
        world.getLevelProperties().setRaining(false);
        world.getLevelProperties().setClearWeatherTime(1000000);
        player.setGameMode(LevelInfo.GameMode.SURVIVAL);
        player.inventory.clear();
        if (mode.equals("clutch")) {
            for (int x = -WIDE; x <= WIDE; x++) {
                for (int z = -WIDE; z <= WIDE; z++) {
                    world.setBlockState(new BlockPos(LEDGE + x, TOP - 1, z), Blocks.QUARTZ_BLOCK.getDefaultState());
                }
            }
            back(world, player, 0, 35);
            return;
        }
        player.networkHandler.requestTeleport(0.5, GROUND, 0.5, 0, 0);
        if (mode.equals("bow")) {
            ItemStack bow = new ItemStack(Items.BOW);
            NbtCompound more = new NbtCompound();
            more.putBoolean("Unbreakable", true);
            bow.setNbt(more);
            player.inventory.setInvStack(0, bow);
            player.inventory.setInvStack(9, new ItemStack(Items.ARROW, 64));
        }
        int count = mode.equals("bow") ? 3 : 1;
        for (int i = 0; i < count; i++) {
            Target target = new Target();
            target.body = new ZombieEntity(world);
            target.body.setAiDisabled(true);
            target.body.setSilent(true);
            target.body.setPersistent();
            dress(target.body, i == 1 ? 0xd9a441 : 0xc4493a);
            target.heading = CHANCE.nextDouble() * Math.PI * 2;
            target.body.refreshPositionAndAngles(count == 1 ? 0.5 : (i - 1) * 9, GROUND, count == 1 ? 3.5 : 18 + i * 8, 180, 0);
            // Their land may not be loaded yet.
            target.body.teleporting = true;
            world.spawnEntity(target.body);
            targets.add(target);
        }
    }

    /** Clothes, so that it looks like a player. A head that can't wear out keeps the sun off. */
    private static void dress(ZombieEntity body, int color) {
        ItemStack head = new ItemStack(Items.SKULL, 1, 3);
        body.setArmorSlot(4, head);
        Item[] rest = {Items.LEATHER_BOOTS, Items.LEATHER_LEGGINGS, Items.LEATHER_CHESTPLATE};
        for (int i = 0; i < rest.length; i++) {
            ItemStack one = new ItemStack(rest[i]);
            ((ArmorItem) rest[i]).setColor(one, i == 2 ? color : 0x2f3b4c);
            body.setArmorSlot(i + 1, one);
        }
    }

    // ---------- Bow and tracking ----------

    private void walk(Target target) {
        double speed = new double[] {0.1, 0.17, 0.25}[hard];
        if (CHANCE.nextDouble() < new double[] {0.01, 0.025, 0.05}[hard]) {
            target.heading += (CHANCE.nextDouble() - 0.5) * Math.PI * 1.5;
        }
        double x = target.body.x + Math.cos(target.heading) * speed;
        double z = target.body.z + Math.sin(target.heading) * speed;
        double far = Math.sqrt(x * x + z * z);
        if (far < 15 || far > 40 || z < Math.abs(x)) {
            // Back to the middle of where they may go.
            target.heading = Math.atan2(28 - target.body.z, -target.body.x) + (CHANCE.nextDouble() - 0.5);
            x = target.body.x + Math.cos(target.heading) * speed;
            z = target.body.z + Math.sin(target.heading) * speed;
        }
        move(target, x, z, target.heading, new double[] {0, 0.012, 0.03}[hard]);
    }

    private void strafe(Target target, PlayerEntity player) {
        double speed = new double[] {0.13, 0.2, 0.27}[hard];
        if (CHANCE.nextDouble() < new double[] {0.025, 0.05, 0.09}[hard]) {
            target.side = -target.side;
        }
        double x = target.body.x - player.x;
        double z = target.body.z - player.z;
        double far = Math.max(0.01, Math.sqrt(x * x + z * z));
        x /= far;
        z /= far;
        double nearer = Math.max(-speed, Math.min(speed, (3 - far) * 0.3));
        move(target, target.body.x - z * target.side * speed + x * nearer,
                target.body.z + x * target.side * speed + z * nearer, Math.atan2(-z, -x),
                new double[] {0, 0.01, 0.04}[hard]);
    }

    /** Where it goes next, with a jump now and then like the game's own. */
    private void move(Target target, double x, double z, double looks, double jumps) {
        ZombieEntity body = target.body;
        double y = body.y;
        if (y <= GROUND && CHANCE.nextDouble() < jumps) {
            target.up = 0.42;
        }
        if (y > GROUND || target.up > 0) {
            y = Math.max(GROUND, y + target.up);
            target.up = y <= GROUND ? 0 : (target.up - 0.08) * 0.98;
        }
        float yaw = (float) Math.toDegrees(looks) - 90;
        body.updatePositionAndAngles(x, y, z, yaw, 0);
        body.setHeadYaw(yaw);
        body.bodyYaw = yaw;
    }

    /** After it moved: count what hit it, and make it whole again. */
    private void place(Target target) {
        ZombieEntity body = target.body;
        if (body.getHealth() < body.getMaxHealth()) {
            if (mode.equals("bow") && ticks >= READY) {
                hits++;
                arrows++;
                row++;
                longestRow = Math.max(longestRow, row);
                ding = true;
            }
            body.setHealth(body.getMaxHealth());
        }
        // The next arrow counts right away.
        body.timeUntilRegen = 0;
        body.velocityX = body.velocityY = body.velocityZ = 0;
    }

    /** An arrow counts once it hit someone or came to rest. */
    private void shots(World world, ServerPlayerEntity player) {
        Map<Integer, double[]> still = new HashMap<Integer, double[]>();
        for (Object each : new ArrayList<Object>(world.loadedEntities)) {
            if (!(each instanceof AbstractArrowEntity) || ((Entity) each).removed) {
                continue;
            }
            Entity arrow = (Entity) each;
            double[] was = flying.get(arrow.getEntityId());
            if (was != null && was[0] == arrow.x && was[1] == arrow.y && was[2] == arrow.z) {
                arrow.remove();
                if (ticks >= READY) {
                    arrows++;
                    row = 0;
                }
            } else {
                still.put(arrow.getEntityId(), new double[] {arrow.x, arrow.y, arrow.z});
            }
        }
        flying.clear();
        flying.putAll(still);
        ItemStack left = player.inventory.main[9];
        if (left == null || left.count < 64) {
            player.inventory.setInvStack(9, new ItemStack(Items.ARROW, 64));
        }
    }

    /** Whether the crosshair is on the target in this frame, where the frame shows it. */
    private void follow(MinecraftClient client, long took) {
        float part = Reach.<ClientTickTracker>get(client, MinecraftClient.class, "Y").tickDelta;
        Vec3d eye = client.player.getCameraPosVec(part);
        Vec3d look = client.player.getRotationVector(part);
        Vec3d end = new Vec3d(eye.x + look.x * 8, eye.y + look.y * 8, eye.z + look.z * 8);
        boolean at = false;
        for (Object each : client.world.loadedEntities) {
            if (each instanceof ZombieEntity) {
                Entity body = (Entity) each;
                Box box = body.getBoundingBox();
                double x = (body.prevX - body.x) * (1 - part);
                double y = (body.prevY - body.y) * (1 - part);
                double z = (body.prevZ - body.z) * (1 - part);
                // The game itself makes everyone a tenth of a block larger for the crosshair.
                Box shown = new Box(box.minX + x - 0.1, box.minY + y - 0.1, box.minZ + z - 0.1,
                        box.maxX + x + 0.1, box.maxY + y + 0.1, box.maxZ + z + 0.1);
                at |= shown.contains(eye) || shown.method_585(eye, end) != null;
            }
        }
        whole += took;
        streak = at ? streak + took : 0;
        on += at ? took : 0;
        longest = Math.max(longest, streak);
        int more = Plugins.attacks - attacks;
        clicks += more;
        clicksOn += at ? more : 0;
    }

    // ---------- Block clutch ----------

    /** Back onto the ledge, which is as it was. */
    private void back(World world, ServerPlayerEntity player, float yaw, float pitch) {
        for (int x = -16; x <= 16; x++) {
            for (int z = -16; z <= 16; z++) {
                for (int y = -DEEP - 4; y <= 6; y++) {
                    BlockPos at = new BlockPos(LEDGE + x, TOP + y, z);
                    boolean ledge = y == -1 && Math.abs(x) <= WIDE && Math.abs(z) <= WIDE;
                    if (ledge != (world.getBlockState(at).getBlock() == Blocks.QUARTZ_BLOCK)) {
                        world.setBlockState(at, (ledge ? Blocks.QUARTZ_BLOCK : Blocks.AIR).getDefaultState());
                    } else if (!ledge && !world.isAir(at)) {
                        world.setBlockState(at, Blocks.AIR.getDefaultState());
                    }
                }
            }
        }
        wool(player);
        player.networkHandler.requestTeleport(LEDGE + 0.5, TOP, 0.5, yaw, pitch);
        fell = -1;
        wait = 25 + CHANCE.nextInt(40);
    }

    /** Fill the wool up again. Says how many blocks were used. */
    private static int wool(ServerPlayerEntity player) {
        ItemStack held = player.inventory.main[0];
        int left = held == null || held.getItem() != Item.fromBlock(Blocks.WOOL) ? 0 : held.count;
        if (left < 64) {
            player.inventory.setInvStack(0, new ItemStack(Blocks.WOOL, 64, 11));
        }
        return Math.max(0, 64 - left);
    }

    private static boolean above(Entity player) {
        return Math.abs(player.x - LEDGE - 0.5) < WIDE + 0.8 && Math.abs(player.z - 0.5) < WIDE + 0.8;
    }

    private void clutch(World world, ServerPlayerEntity player) {
        int used = wool(player);
        if (fell < 0) {
            if (ticks < READY) {
                wait = Math.max(wait, 10);
            }
            if (player.y < TOP - 1 || used > 0) {
                // Too early. It doesn't count.
                back(world, player, player.yaw, player.pitch);
            } else if (--wait <= 0 && player.onGround) {
                // A hit in the face knocks you backward. Harder ones come from the sides too.
                double turn = (CHANCE.nextDouble() - 0.5) * Math.PI * new double[] {0, 0.5, 2}[hard];
                double way = Math.toRadians(player.yaw) + turn;
                double strong = new double[] {0.6, 0.72, 0.85}[hard];
                player.velocityX = Math.sin(way) * strong;
                player.velocityY = 0.4;
                player.velocityZ = -Math.cos(way) * strong;
                player.velocityModified = true;
                fell = stood = 0;
                beyond = first = false;
            }
            return;
        }
        fell++;
        placed += used;
        if (used > 0 && !first) {
            first = true;
            firsts.add(fell);
        }
        beyond |= !above(player);
        if (player.y < TOP - DEEP) {
            over = true;
            return;
        }
        stood = player.onGround && fell > 4 ? stood + 1 : 0;
        if (stood >= 8) {
            saves += beyond ? 1 : 0;
            back(world, player, player.yaw, player.pitch);
        }
    }

    // ---------- What it shows ----------

    private static int percent(long part, long all) {
        return all == 0 ? 0 : (int) Math.round(100.0 * part / all);
    }

    /** The small boxes over the game, or null. */
    static JsonArray boxes(MinecraftClient client) {
        if (now == null || !here(client)) {
            return null;
        }
        JsonArray all = new JsonArray();
        for (String one : now.words()) {
            all.add(new JsonPrimitive(one));
        }
        return all;
    }

    private synchronized String[] words() {
        if (ticks < READY) {
            return new String[] {"Get ready"};
        }
        int left = Math.max(0, seconds - (ticks - READY) / 20);
        String clock = left / 60 + ":" + String.format(Locale.ENGLISH, "%02d", left % 60);
        if (mode.equals("bow")) {
            return new String[] {clock, hits + (hits == 1 ? " hit" : " hits"), percent(hits, arrows) + "%"};
        }
        if (mode.equals("tracking")) {
            return new String[] {clock, percent(on, whole) + "% on target"};
        }
        return new String[] {"Save " + (saves + 1), "Best " + Math.max(saves, record())};
    }

    private synchronized JsonObject result() {
        JsonObject all = new JsonObject();
        JsonArray numbers = new JsonArray();
        boolean better;
        String name;
        if (mode.equals("bow")) {
            name = "Bow";
            better = keep(hits, hits + " of " + arrows + (arrows == 1 ? " arrow" : " arrows"));
            number(numbers, "" + hits, "Hits");
            number(numbers, "" + arrows, "Arrows");
            number(numbers, percent(hits, arrows) + "%", "Arrows that hit");
            number(numbers, "" + longestRow, "Hits in a row");
        } else if (mode.equals("tracking")) {
            name = "Tracking";
            better = keep(percent(on, whole), percent(on, whole) + "% on target");
            number(numbers, percent(on, whole) + "%", "Time on target");
            number(numbers, String.format(Locale.ENGLISH, "%.1f s", longest / 1e9), "Longest without a slip");
            number(numbers, "" + clicksOn, "Clicks on target");
            number(numbers, String.format(Locale.ENGLISH, "%.1f", clicks / Math.max(1, whole / 1e9)), "Clicks a second");
        } else {
            name = "Block clutch";
            int before = record();
            better = keep(saves, saves + (saves == 1 ? " save" : " saves in a row"));
            Collections.sort(firsts);
            number(numbers, "" + saves, "Saves in a row");
            number(numbers, "" + Math.max(saves, before), "Your best");
            number(numbers, firsts.isEmpty() ? "None"
                    : String.format(Locale.ENGLISH, "%.2f s", firsts.get(firsts.size() / 2) / 20.0), "Usual time to the first block");
            number(numbers, "" + placed, "Blocks placed");
        }
        all.addProperty("name", name + ", " + level.toLowerCase(Locale.ENGLISH));
        all.addProperty("better", better);
        all.add("numbers", numbers);
        return all;
    }

    private static void number(JsonArray to, String value, String name) {
        JsonObject one = new JsonObject();
        one.addProperty("value", value);
        one.addProperty("name", name);
        to.add(one);
    }
}
