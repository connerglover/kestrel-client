package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import com.mojang.blaze3d.platform.GLX;
import java.util.Arrays;
import java.util.Locale;
import java.util.Map;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.client.ClientBrandRetriever;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.sound.SoundManager;
import net.minecraft.client.sound.SoundSystem;
import net.minecraft.entity.Entity;
import net.minecraft.entity.EntityType;
import net.minecraft.entity.mob.Monster;
import net.minecraft.entity.mob.MobEntity;
import net.minecraft.state.property.Property;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.MathHelper;
import net.minecraft.world.LightType;
import net.minecraft.world.LocalDifficulty;
import net.minecraft.world.World;
import net.minecraft.world.chunk.Chunk;
import net.minecraft.world.level.LevelGeneratorType;
import org.lwjgl.opengl.Display;
import org.lwjgl.opengl.GL11;

/**
 * Everything the F3 screen can say, each under the name of its switch in
 * plugins/client/debug.rs. Kestrel arranges it, in facts.rs.
 */
public final class Facts {
    private static long usedBefore;
    private static long usedAt;
    private static long rate;
    private static boolean was;
    private static Object in;

    static int open;
    static int graphs;
    static int plain;

    private Facts() {}

    /** Open the screen and its charts for whoever wants that. Runs with every frame. */
    static void step(MinecraftClient client, boolean plays) {
        if (!plays) {
            in = null;
            was = false;
            return;
        }
        if (in == null && Plugins.on(open)) {
            client.options.debugEnabled = true;
        }
        in = client.world;
        boolean now = client.options.debugEnabled;
        if (now && !was) {
            int which = (int) Plugins.get(graphs, 0);
            client.options.debugFpsEnabled |= (which & 1) != 0;
            client.options.debugProfilerEnabled |= (which & 2) != 0;
        }
        was = now;
    }

    /** Whether the crosshair stays, in place of the three lines that show the axes. */
    public static boolean keeps() {
        return Plugins.on(plain);
    }

    static JsonObject all(MinecraftClient client) {
        JsonObject all = new JsonObject();
        Entity eye = client.getCameraEntity();
        BlockPos at = new BlockPos(eye.x, eye.getBoundingBox().minY, eye.z);
        // Servers can keep these from players, and so can the players themselves.
        boolean less = client.player.getReducedDebugInfo() || client.options.reducedDebugInfo;

        all.addProperty("mc_version", "1.8.9 (" + client.getGameVersion() + "/" + ClientBrandRetriever.getClientModName() + ")");
        all.addProperty("mc_mode", word(client.interactionManager.getCurrentGameMode().getName()));

        int limit = client.options.maxFramerate;
        all.addProperty("fps_now", MinecraftClient.getCurrentFps() + " FPS"
                + (limit >= 260 ? "" : ", limit " + limit) + (client.options.vsync ? ", VSync" : ""));
        frames(all, client);

        int own = client.options.viewDistance;
        int shown = Terrain.distance(own);
        all.addProperty("gfx_view", own + " chunks" + (shown < own ? ", " + shown + " on this server" : ""));
        all.addProperty("gfx_detail", client.options.fancyGraphics ? "Fancy" : "Fast");
        all.addProperty("gfx_clouds", new String[] {"Off", "Fast", "Fancy"}[MathHelper.clamp(client.options.cloudMode, 0, 2)]);

        server(all, client);

        all.add("pos_inside", three(at.getX() & 15, at.getY() & 15, at.getZ() & 15));
        if (!less) {
            all.add("pos_exact", three(text("%.3f", eye.x), text("%.3f", eye.getBoundingBox().minY), text("%.3f", eye.z)));
            all.add("pos_block", three(at.getX(), at.getY(), at.getZ()));
            all.add("pos_chunk", three(at.getX() >> 4, at.getY() >> 4, at.getZ() >> 4));
            double x = eye.x - eye.prevX;
            double z = eye.z - eye.prevZ;
            all.addProperty("pos_speed", text("%.2f blocks/s", Math.sqrt(x * x + z * z) * 20));
        }

        // Such as "C: 120/3600 D: 12, pC: 000, pU: 0, aB: 5".
        String[] words = client.worldRenderer.getChunksDebugString().split("[ ,]+");
        for (int i = 0; i + 1 < words.length; i++) {
            String name = words[i].equals("C:") ? "chk_drawn" : words[i].equals("pC:") ? "chk_waiting"
                    : words[i].equals("pU:") ? "chk_uploads" : words[i].equals("aB:") ? "chk_buffers" : null;
            if (name != null) {
                all.addProperty(name, name.equals("chk_drawn") ? words[i + 1].replace("/", " of ")
                        : "" + Integer.parseInt(words[i + 1]));
            }
        }
        all.addProperty("chk_hidden", client.chunkCullingEnabled);
        String loaded = client.world.getDebugString();
        all.addProperty("chk_loaded", loaded.substring(loaded.lastIndexOf(' ') + 1));

        place(all, client, eye, at, less);
        creatures(all, client);

        SoundSystem sounds = Reach.get(client.getSoundManager(), SoundManager.class, "f");
        all.addProperty("snd_playing", "" + Reach.<Map<?, ?>>get(sounds, SoundSystem.class, "j").size());
        all.addProperty("hlp_frames", client.options.debugFpsEnabled ? "Shown" : "Hidden");
        all.addProperty("hlp_time", client.options.debugProfilerEnabled ? "Shown" : "Hidden");
        system(all, client);
        if (!less) {
            aim(all, client, eye);
        }
        return all;
    }

    private static void frames(JsonObject all, MinecraftClient client) {
        long[] took = client.getMetricsData().getSamples().clone();
        Arrays.sort(took);
        // The game keeps the last 240. Before that many there are empty ones.
        int first = 0;
        long sum = 0;
        for (int i = 0; i < took.length; i++) {
            first += took[i] <= 0 ? 1 : 0;
            sum += took[i];
        }
        if (first < took.length) {
            all.addProperty("fps_time", text("%.1f ms", sum / 1e6 / (took.length - first)));
            all.addProperty("fps_slow", text("%.1f ms", took[took.length - 1] / 1e6));
        }
    }

    private static void server(JsonObject all, MinecraftClient client) {
        if (client.isIntegratedServerRunning() && client.getServer() != null) {
            all.addProperty("srv_name", "Your own world");
            all.addProperty("srv_tick", text("%.1f ms of 50", MathHelper.average(client.getServer().lastTickLengths) / 1e6));
        } else if (client.getCurrentServerEntry() != null) {
            all.addProperty("srv_name", client.getCurrentServerEntry().address);
        }
        if (client.getNetworkHandler() == null) {
            return;
        }
        PlayerListEntry own = client.getNetworkHandler().getPlayerListEntry(client.player.getUuid());
        if (own != null && !client.isIntegratedServerRunning()) {
            all.addProperty("srv_ping", own.getLatency() + " ms");
        }
        all.addProperty("srv_players", "" + client.getNetworkHandler().getPlayerList().size());
        if (client.player.getServerBrand() != null) {
            all.addProperty("srv_brand", client.player.getServerBrand());
        }
    }

    private static void place(JsonObject all, MinecraftClient client, Entity eye, BlockPos at, boolean less) {
        World world = client.world;
        int type = world.dimension.getType();
        all.addProperty("loc_world", type == 0 ? "Overworld" : type == -1 ? "Nether" : type == 1 ? "The End" : "" + type);
        all.addProperty("loc_day", world.getTimeOfDay() / 24000 + ", " + world.getTimeOfDay() % 24000 + " ticks");
        if (less) {
            return;
        }
        String[] ways = {"South (towards positive Z)", "West (towards negative X)", "North (towards negative Z)",
            "East (towards positive X)"};
        all.addProperty("loc_facing", ways[eye.getHorizontalDirection().getHorizontal()]);
        all.addProperty("loc_turn", text("%.1f across, %.1f down", MathHelper.wrapDegrees(eye.yaw),
                MathHelper.wrapDegrees(eye.pitch)));
        if (!world.blockExists(at)) {
            return;
        }
        Chunk chunk = world.getChunk(at);
        if (at.getY() >= 0 && at.getY() < 256) {
            all.addProperty("loc_light", chunk.getLightLevel(at, 0) + " (" + chunk.getLightAtPos(LightType.SKY, at)
                    + " sky, " + chunk.getLightAtPos(LightType.BLOCK, at) + " block)");
        }
        all.addProperty("loc_high", "" + (chunk.getHighestBlockY(at) - 1));
        all.addProperty("loc_biome", chunk.getBiomeAt(at, world.getBiomeSource()).name);
        LocalDifficulty hard = world.getLocalDifficulty(at);
        if (client.isIntegratedServerRunning() && client.getServer() != null) {
            // Only one's own world has a seed that says so. A server keeps its own.
            all.addProperty("loc_slimes", type == 0 && slimes(client.getServer().getWorld(0).getSeed(), at));
        }
        all.addProperty("loc_hard", text("%.2f", hard.getLocalDifficulty()));
    }

    /** SlimeEntity asks its chunk the same. */
    private static boolean slimes(long seed, BlockPos at) {
        int x = at.getX() >> 4;
        int z = at.getZ() >> 4;
        return new java.util.Random(seed + x * x * 4987142 + x * 5947611 + z * z * 4392871L + z * 389711 ^ 987234911L)
                .nextInt(10) == 0;
    }

    private static void creatures(JsonObject all, MinecraftClient client) {
        // Such as "E: 3/40, B: 0, I: 37".
        String drawn = client.worldRenderer.getEntitiesDebugString();
        all.addProperty("ent_drawn", drawn.substring(3, drawn.indexOf(',')).replace("/", " of "));
        all.addProperty("ent_specks", client.particleManager.getDebugString());
        int monsters = 0;
        int animals = 0;
        for (Object each : client.world.getLoadedEntities()) {
            if (each instanceof Monster) {
                monsters++;
            } else if (each instanceof MobEntity) {
                animals++;
            }
        }
        all.addProperty("ent_monsters", "" + monsters);
        all.addProperty("ent_animals", "" + animals);
    }

    private static void system(JsonObject all, MinecraftClient client) {
        Runtime java = Runtime.getRuntime();
        long most = java.maxMemory();
        long taken = java.totalMemory();
        long used = taken - java.freeMemory();
        long now = System.nanoTime();
        if (now - usedAt > 1000000000L) {
            // Less than before means that Java just cleaned up, which says nothing about the rate.
            rate = used < usedBefore ? rate : (long) ((used - usedBefore) / Math.max(1, (now - usedAt) / 1e9));
            rate = usedAt == 0 ? 0 : rate;
            usedBefore = used;
            usedAt = now;
        }
        all.addProperty("sys_java", System.getProperty("java.version") + (client.is64Bit() ? " 64-bit" : " 32-bit"));
        all.addProperty("sys_memory", used * 100 / most + "%, " + (used >> 20) + " of " + (most >> 20) + " MB");
        all.addProperty("sys_taken", taken * 100 / most + "%, " + (taken >> 20) + " MB");
        all.addProperty("sys_rate", (rate >> 20) + " MB/s");
        all.addProperty("sys_cpu", GLX.getProcessor());
        all.addProperty("sys_gpu", GL11.glGetString(GL11.GL_RENDERER));
        all.addProperty("sys_screen", Display.getWidth() + " x " + Display.getHeight());
        all.addProperty("sys_driver", GL11.glGetString(GL11.GL_VERSION));
    }

    private static void aim(JsonObject all, MinecraftClient client, Entity eye) {
        BlockHitResult hit = client.result;
        if (hit == null) {
            return;
        }
        if (hit.type == BlockHitResult.Type.ENTITY && hit.entity != null) {
            String kind = EntityType.getEntityName(hit.entity);
            all.addProperty("aim_entity", kind == null ? "Player" : kind);
        }
        if (hit.type != BlockHitResult.Type.BLOCK || hit.getBlockPos() == null) {
            return;
        }
        BlockPos at = hit.getBlockPos();
        BlockState state = client.world.getBlockState(at);
        if (client.world.getGeneratorType() != LevelGeneratorType.DEBUG) {
            state = state.getBlock().getBlockState(state, client.world, at);
        }
        all.add("aim_block", three(at.getX(), at.getY(), at.getZ()));
        all.addProperty("aim_name", String.valueOf(Block.REGISTRY.getIdentifier(state.getBlock())));
        all.addProperty("aim_far", text("%.1f blocks", eye.getCameraPosVec(1).distanceTo(hit.pos)));
        JsonObject states = new JsonObject();
        for (Map.Entry<Property, Comparable> each : state.getPropertyMap().entrySet()) {
            Object value = each.getValue();
            if (value instanceof Boolean) {
                states.addProperty(each.getKey().getName(), (Boolean) value);
            } else {
                states.addProperty(each.getKey().getName(), String.valueOf(value));
            }
        }
        all.add("aim_states", states);
    }

    private static JsonArray three(Object x, Object y, Object z) {
        JsonArray all = new JsonArray();
        for (Object each : new Object[] {x, y, z}) {
            all.add(new JsonPrimitive(String.valueOf(each)));
        }
        return all;
    }

    private static String text(String how, Object... with) {
        return String.format(Locale.ROOT, how, with);
    }

    private static String word(String name) {
        return name.isEmpty() ? name : name.substring(0, 1).toUpperCase(Locale.ROOT) + name.substring(1);
    }
}
