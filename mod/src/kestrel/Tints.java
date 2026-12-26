package kestrel;

import java.awt.image.BufferedImage;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Properties;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.block.material.Material;
import net.minecraft.block.material.MaterialColor;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.option.GameOptions;
import net.minecraft.client.particle.BlockLeakParticle;
import net.minecraft.client.particle.Particle;
import net.minecraft.client.particle.ParticleType;
import net.minecraft.client.render.BufferBuilder;
import net.minecraft.client.render.Camera;
import net.minecraft.client.render.GameRenderer;
import net.minecraft.client.render.model.BakedQuad;
import net.minecraft.entity.Entity;
import net.minecraft.entity.EntityType;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.effect.StatusEffectStrings;
import net.minecraft.entity.passive.SheepEntity;
import net.minecraft.item.BlockItem;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.util.DyeColor;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.MathHelper;
import net.minecraft.util.math.Vec3d;
import net.minecraft.world.BlockView;
import net.minecraft.world.World;
import net.minecraft.world.biome.Biome;

/**
 * The colors that resource packs bring: palettes for blocks, water, sky and fog by
 * biome and height, light by the time of day, and `color.properties` for everything
 * that Minecraft colors with a fixed number. Written from the public description of
 * OptiFine's and MCPatcher's files.
 */
public final class Tints {
    private static final int NEVER = -1;
    private static final String[] SKIES = {"-1", "0", "1"};

    /** A palette. It is read by several threads and never changes. */
    private static final class Palette {
        int[] colors;
        int wide;
        int high;
        /** Columns are biomes and rows are heights, instead of warmth and rain. */
        boolean grid;
        int fixed;
        int held = NEVER;
        int up;
        int spread;

        int at(int x, int y) {
            return colors[Math.max(0, Math.min(high - 1, y)) * wide + x] & 0xffffff;
        }

        int color(Biome biome, BlockPos pos) {
            if (colors == null) {
                return fixed;
            }
            if (grid) {
                int more = spread < 1 ? 0 : (int) ((MathHelper.hashCode(pos) >>> 16 & 0xffff) % (spread + 1));
                return at(biome.id % wide, pos.getY() - up + more);
            }
            double warm = MathHelper.clamp(biome.getTemperature(pos), 0, 1);
            double wet = MathHelper.clamp(biome.downfall, 0, 1) * warm;
            return at((int) ((1 - warm) * (wide - 1)), (int) ((1 - wet) * (high - 1)));
        }

        int usual() {
            return colors == null ? fixed : grid ? at(1 % wide, 64 - up) : at((wide - 1) / 2, (high - 1) / 2);
        }
    }

    private static final class All {
        final Map<Block, Palette[]> blocks = new HashMap<Block, Palette[]>();
        final Map<String, Palette> named = new HashMap<String, Palette>();
        final Map<String, int[]> rows = new HashMap<String, int[]>();
        final Map<String, BufferedImage> lights = new HashMap<String, BufferedImage>();
        Properties p = new Properties();
        int lily = NEVER;
    }

    private static final Block LEAVES = Block.get("leaves");
    private static final Block VINE = Block.get("vine");
    private static final Block GRASS = Block.get("grass");
    private static final Block TALL = Block.get("tallgrass");
    private static final Block DOUBLE = Block.get("double_plant");
    private static final Block REEDS = Block.get("reeds");
    private static final Block LILY = Block.get("waterlily");
    private static final Block WIRE = Block.get("redstone_wire");
    private static final Block PUMPKIN = Block.get("pumpkin_stem");
    private static final Block MELON = Block.get("melon_stem");

    private static volatile All now;
    /** What the game had before a pack changed it: where, which and what. */
    private static final List<Object[]> OLD = new ArrayList<Object[]>();
    private static int[] letters;

    private Tints() {}

    // Reading

    static void load() {
        undo();
        All all = new All();
        now = null;
        try {
            Properties p = Packs.only("color.properties");
            all.p = p == null ? all.p : p;
            boolean grid = "grid".equals(Packs.word(all.p, "palette.format", ""));
            for (String name : new String[] {"swampgrass", "swampfoliage", "pine", "birch", "water", "underwater",
                "underlava", "fog0", "sky0"}) {
                Palette map = palette(find("colormap/" + name + ".png"), find("colormap/" + name + ".properties"), all.p, grid);
                if (map != null) {
                    all.named.put(name, map);
                }
            }
            for (String name : new String[] {"redstone", "pumpkinstem", "melonstem", "lavadrop", "myceliumparticle",
                "xporb", "durability"}) {
                String path = find("colormap/" + name + ".png");
                if (path != null) {
                    BufferedImage read = Packs.image(path);
                    all.rows.put(name, read.getRGB(0, 0, read.getWidth(), read.getHeight(), null, 0, read.getWidth()));
                }
            }
            for (String world : SKIES) {
                for (String kind : new String[] {"", "_rain", "_thunder"}) {
                    String path = find("lightmap/world" + world + kind + ".png");
                    BufferedImage read = path == null ? null : Packs.image(path);
                    if (read != null && (read.getHeight() == 32 || read.getHeight() == 64)) {
                        all.lights.put(world + kind, read);
                    } else if (read != null) {
                        Hooks.say("Left out " + path + ". It is " + read.getHeight() + " high instead of 32 or 64.");
                    }
                }
            }
            blocks(all, grid);
            all.lily = color(all.p, "lilypad", NEVER);
            numbers(all.p);
        } catch (Exception problem) {
            Hooks.say("Some colors stay as they are. " + problem);
        }
        boolean any = !all.p.isEmpty() || !all.named.isEmpty() || !all.rows.isEmpty() || !all.lights.isEmpty()
                || !all.blocks.isEmpty();
        now = any ? all : null;
        if (any) {
            Hooks.say("Colors from resource packs: " + (all.named.size() + all.rows.size()) + " palettes, "
                    + all.blocks.size() + " blocks, " + all.lights.size() + " lightmaps.");
        }
    }

    private static String find(String name) {
        for (int i = Packs.ROOTS.length - 1; i >= 0; i--) {
            if (Packs.has(Packs.ROOTS[i] + name)) {
                return Packs.ROOTS[i] + name;
            }
        }
        return null;
    }

    private static Palette palette(String picture, String file, Properties all, boolean grid) throws IOException {
        if (picture == null && file == null) {
            return null;
        }
        Properties p = file == null ? new Properties() : Packs.read(file);
        Palette map = new Palette();
        String format = Packs.word(p, "format", grid ? "grid" : "vanilla");
        map.held = color(p, "color", NEVER);
        if (format.equals("fixed")) {
            map.fixed = map.held == NEVER ? 0xffffff : map.held;
            map.held = map.fixed;
            return map;
        }
        String source = p.getProperty("source");
        String from = source != null ? Packs.place(source, file, ".png") : picture;
        if (from == null) {
            throw new IOException("the picture of " + file + " is missing");
        }
        BufferedImage read = Packs.image(from);
        map.wide = read.getWidth();
        map.high = read.getHeight();
        map.colors = read.getRGB(0, 0, map.wide, map.high, null, 0, map.wide);
        map.grid = format.equals("grid");
        map.up = Packs.number(p, "yOffset", 0);
        map.spread = Packs.number(p, "yVariance", Packs.number(all, "yVariance", 0));
        return map;
    }

    private static void blocks(All all, boolean grid) {
        for (Object key : all.p.keySet()) {
            String name = String.valueOf(key);
            if (name.startsWith("palette.block.")) {
                try {
                    String at = Packs.place(name.substring(14), "optifine/color.properties", ".png");
                    at = at == null ? Packs.place(name.substring(14), "mcpatcher/color.properties", ".png") : at;
                    if (at != null) {
                        give(all, all.p.getProperty(name), palette(at, null, all.p, grid));
                    }
                } catch (Exception problem) {
                    Hooks.say("Left out " + name + ". " + problem);
                }
            }
        }
        for (String folder : new String[] {"colormap/custom/", "colormap/blocks/"}) {
            for (String path : Packs.files(folder, "")) {
                boolean file = path.endsWith(".properties");
                String base = path.replaceFirst("\\.[a-z]+$", "");
                // A picture with a file beside it belongs to the file.
                if (!file && (!path.endsWith(".png") || Packs.has(base + ".properties"))) {
                    continue;
                }
                try {
                    String own = Packs.has(base + ".png") ? base + ".png" : null;
                    Properties p = file ? Packs.read(path) : new Properties();
                    give(all, Packs.word(p, "blocks", base.substring(base.lastIndexOf('/') + 1)),
                            palette(own, file ? path : null, all.p, grid));
                } catch (Exception problem) {
                    Hooks.say("Left out " + path + ". " + problem);
                }
            }
        }
    }

    private static void give(All all, String names, Palette map) {
        Connect.Rule named = new Connect.Rule();
        for (String word : names.trim().split("\\s+")) {
            Connect.block(named, word, 0xffff);
        }
        for (Map.Entry<Block, Integer> each : named.blocks.entrySet()) {
            Palette[] kinds = all.blocks.get(each.getKey());
            if (kinds == null) {
                all.blocks.put(each.getKey(), kinds = new Palette[16]);
            }
            for (int i = 0; i < 16; i++) {
                kinds[i] = (each.getValue() >> i & 1) != 0 ? map : kinds[i];
            }
        }
    }

    private static int color(Properties p, String name, int usual) {
        String text = p.getProperty(name, "").trim();
        text = text.startsWith("#") ? text.substring(1) : text;
        if (text.isEmpty()) {
            return usual;
        }
        try {
            return Integer.parseInt(text, 16) & 0xffffff;
        } catch (NumberFormatException wrong) {
            Hooks.say("The color " + name + " isn't one: " + text + ".");
            return usual;
        }
    }

    // Numbers that the game keeps. A pack's take their place until the packs change.

    private static void put(Object of, Class<?> in, String field, int to) {
        if (to != NEVER) {
            OLD.add(new Object[] {of, in, field, Reach.<Integer>get(of, in, field)});
            Reach.set(of, in, field, to);
        }
    }

    private static void undo() {
        for (int i = OLD.size() - 1; i >= 0; i--) {
            Object[] each = OLD.get(i);
            Reach.set(each[0], (Class<?>) each[1], (String) each[2], each[3]);
        }
        OLD.clear();
        Reach.<Map<?, ?>>get(null, StatusEffectStrings.class, "q").clear();
        TextRenderer font = MinecraftClient.getInstance().textRenderer;
        if (font != null && letters != null) {
            System.arraycopy(letters, 0, Reach.<int[]>get(font, TextRenderer.class, "f"), 0, 32);
            letters = null;
        }
    }

    private static void numbers(Properties p) {
        if (p.isEmpty()) {
            return;
        }
        String[] effects = {"moveSpeed speed", "moveSlowdown slowness", "digSpeed haste", "digSlowDown mining_fatigue",
            "damageBoost strength", "heal instant_health", "harm instant_damage", "jump jump_boost", "confusion nausea",
            "regeneration", "resistance", "fireResistance fire_resistance", "waterBreathing water_breathing",
            "invisibility", "blindness", "nightVision night_vision", "hunger", "weakness", "poison", "wither",
            "healthBoost health_boost", "absorption", "saturation"};
        for (int i = 0; i < effects.length; i++) {
            for (String name : effects[i].split(" ")) {
                put(StatusEffect.STATUS_EFFECTS[i + 1], StatusEffect.class, "L", color(p, "potion." + name, NEVER));
            }
        }
        // In the order of their numbers, with every name that packs know them by.
        String[] maps = {"air", "grass", "sand", "cloth", "tnt", "ice", "iron", "foliage", "white snow", "clay", "dirt",
            "stone", "water", "wood", "quartz", "orange adobe", "magenta", "light_blue lightBlue", "yellow", "lime", "pink",
            "gray", "light_gray silver", "cyan", "purple", "blue", "brown", "green", "red", "black", "gold", "diamond",
            "lapis", "emerald", "podzol obsidian", "netherrack"};
        for (int i = 0; i < maps.length; i++) {
            for (String name : maps[i].split(" ")) {
                put(MaterialColor.COLORS[i], MaterialColor.class, "L", color(p, "map." + name, NEVER));
            }
        }
        for (EntityType.SpawnEggData egg : EntityType.SPAWN_EGGS.values()) {
            String own = creature(EntityType.getEntityName(egg.id));
            for (Object key : p.keySet()) {
                String name = String.valueOf(key);
                boolean shell = name.startsWith("egg.shell.");
                if ((shell || name.startsWith("egg.spots.")) && creature(name.substring(10)).equals(own)) {
                    put(egg, EntityType.SpawnEggData.class, shell ? "b" : "c", color(p, name, NEVER));
                }
            }
        }
        TextRenderer font = MinecraftClient.getInstance().textRenderer;
        int[] codes = font == null ? null : Reach.<int[]>get(font, TextRenderer.class, "f");
        if (codes != null) {
            letters = codes.clone();
            for (int i = 0; i < 32; i++) {
                codes[i] = color(p, "text.code." + i, codes[i]);
            }
        }
    }

    /** Packs write creatures as the game did in 1.8 or as it does now. */
    private static String creature(String name) {
        String plain = Packs.plain(String.valueOf(name));
        String[] others = {"pigzombie", "zombiepigman", "pigzombie", "zombifiedpiglin", "lavaslime", "magmacube", "ozelot",
            "ocelot", "entityhorse", "horse", "mushroomcow", "mooshroom", "snowman", "snowgolem", "villagergolem",
            "irongolem"};
        for (int i = 0; i < others.length; i += 2) {
            if (plain.equals(others[i + 1])) {
                return others[i];
            }
        }
        return plain;
    }

    // Blocks, on the threads that build terrain

    private static Palette map(All all, Block block, BlockState state) {
        Palette[] kinds = all.blocks.get(block);
        return kinds == null ? null : kinds[block.getData(state) & 15];
    }

    /** Whether this side of a block gets a color. */
    public static boolean tints(Object quad, Object block) {
        All all = now;
        return ((BakedQuad) quad).hasColor() || all != null && all.blocks.containsKey(block);
    }

    /** The color of a block at a place, instead of what the block says. */
    public static int color(Object of, Object in, Object at, int layer) {
        Block block = (Block) of;
        BlockView view = (BlockView) in;
        BlockPos pos = (BlockPos) at;
        All all = now;
        if (all == null) {
            return block.getBlockColor(view, pos, layer);
        }
        BlockState state = view.getBlockState(pos);
        Block there = state.getBlock();
        Palette map = there == block ? map(all, block, state) : null;
        if (map != null) {
            return mixed(map, view, pos, null, false);
        }
        if (layer < 0) {
            return 0xffffff;
        }
        int kind = there == block ? block.getData(state) : 0;
        if (block == LILY && all.lily != NEVER) {
            return all.lily;
        }
        int[] row = all.rows.get(block == WIRE ? "redstone" : block == PUMPKIN ? "pumpkinstem"
                : block == MELON ? "melonstem" : "");
        if (row != null) {
            return row[Math.min(kind, row.length - 1)] & 0xffffff;
        }
        if (block.getMaterial() == Material.WATER) {
            map = all.named.get("water");
        } else if (block == LEAVES && (kind & 3) == 1) {
            map = all.named.get("pine");
        } else if (block == LEAVES && (kind & 3) == 2) {
            map = all.named.get("birch");
        }
        if (map != null) {
            return mixed(map, view, pos, null, false);
        }
        boolean leaves = block == LEAVES && (kind & 3) == 0 || block == VINE;
        if (leaves || block == GRASS || block == TALL && kind != 0 || block == DOUBLE || block == REEDS) {
            Palette swamp = all.named.get(leaves ? "swampfoliage" : "swampgrass");
            if (swamp != null) {
                return mixed(null, view, pos, swamp, leaves);
            }
        }
        return block.getBlockColor(view, pos, layer);
    }

    /** The middle of the color here and around, as the game mixes its own. */
    private static int mixed(Palette map, BlockView view, BlockPos pos, Palette swamp, boolean leaves) {
        if (map != null && map.colors == null) {
            return map.fixed;
        }
        int r = 0;
        int g = 0;
        int b = 0;
        for (int i = 0; i < 9; i++) {
            BlockPos at = pos.add(i % 3 - 1, 0, i / 3 - 1);
            Biome biome = view.getBiome(at);
            int color = map != null ? map.color(biome, at) : (biome.id & 127) == 6 ? swamp.color(biome, at)
                    : leaves ? biome.getFoliageColor(at) : biome.getGrassColor(at);
            r += color >> 16 & 255;
            g += color >> 8 & 255;
            b += color & 255;
        }
        return r / 9 << 16 | g / 9 << 8 | b / 9;
    }

    /** The same for fluids and for the bits that fly off a block. */
    public static int blend(Object block, Object view, Object pos) {
        return color(block, view, pos, 0);
    }

    /** What an item that has a color in the game gets. */
    public static int item(Object item, Object stack, int layer) {
        All all = now;
        ItemStack held = (ItemStack) stack;
        if (all != null && item instanceof BlockItem) {
            Block block = ((BlockItem) item).getBlock();
            Palette[] kinds = all.blocks.get(block);
            Palette map = kinds == null ? null : kinds[held.getData() & 15];
            map = map != null || block != LEAVES ? map
                    : all.named.get((held.getData() & 3) == 1 ? "pine" : (held.getData() & 3) == 2 ? "birch" : "");
            if (map != null) {
                return map.held == NEVER ? map.usual() : map.held;
            }
            if (block == LILY && all.lily != NEVER) {
                return all.lily;
            }
        }
        return ((Item) item).getDisplayColor(held, layer);
    }

    // The sky, the fog and the light

    private static Entity camera() {
        return MinecraftClient.getInstance().getCameraEntity();
    }

    /** A palette's color around the camera, wide enough that a border between biomes doesn't show at once. */
    private static int around(Palette map) {
        Entity who = camera();
        BlockPos pos = new BlockPos(who.x, who.y, who.z);
        int r = 0;
        int g = 0;
        int b = 0;
        for (int i = 0; i < 25; i++) {
            BlockPos at = pos.add((i % 5 - 2) * 5, 0, (i / 5 - 2) * 5);
            int color = map.color(who.world.getBiome(at), at);
            r += color >> 16 & 255;
            g += color >> 8 & 255;
            b += color & 255;
        }
        return r / 25 << 16 | g / 25 << 8 | b / 25;
    }

    public static int sky(Object biome, float warmth, Object world) {
        All all = now;
        Palette map = all == null || ((World) world).dimension.getType() != 0 ? null : all.named.get("sky0");
        return map == null || camera() == null ? ((Biome) biome).getSkyColor(warmth) : around(map);
    }

    public static Vec3d fog(Object world, float part) {
        World in = (World) world;
        Vec3d usual = in.getFogColor(part);
        All all = now;
        if (all == null) {
            return usual;
        }
        int kind = in.dimension.getType();
        if (kind == 0) {
            Palette map = all.named.get("fog0");
            if (map == null || camera() == null) {
                return usual;
            }
            // The game's own is this color, darker by night.
            int to = around(map);
            return new Vec3d(usual.x * (to >> 16 & 255) / 192, usual.y * (to >> 8 & 255) / 216, usual.z * (to & 255) / 255);
        }
        int to = color(all.p, kind == 1 ? "fog.end" : "fog.nether", NEVER);
        return to == NEVER ? usual : new Vec3d((to >> 16 & 255) / 255.0, (to >> 8 & 255) / 255.0, (to & 255) / 255.0);
    }

    /** Under water or lava, before the game darkens the color of the fog. */
    public static void under(Object renderer) {
        All all = now;
        Entity who = camera();
        if (all == null || who == null) {
            return;
        }
        Material in = Camera.getSubmergedBlock(who.world, who, 1).getMaterial();
        Palette map = in == Material.WATER ? all.named.get("underwater") : in == Material.LAVA
                ? all.named.get("underlava") : null;
        if (map != null) {
            int to = around(map);
            Reach.set(renderer, GameRenderer.class, "Q", (to >> 16 & 255) / 255F);
            Reach.set(renderer, GameRenderer.class, "R", (to >> 8 & 255) / 255F);
            Reach.set(renderer, GameRenderer.class, "S", (to & 255) / 255F);
        }
    }

    /** The End's sky, a picture with one color over it. */
    public static BufferBuilder end(Object to, int r, int g, int b, int a) {
        All all = now;
        int color = all == null ? NEVER : color(all.p, "sky.end", NEVER);
        return color == NEVER ? ((BufferBuilder) to).color(r, g, b, a)
                : ((BufferBuilder) to).color(color >> 16 & 255, color >> 8 & 255, color & 255, a);
    }

    /** One of the two pictures in a lightmap's file: 16 colors where the time of day or the flicker is. */
    private static void axis(BufferedImage from, int row, float place, float part, float[] to) {
        float x = Math.max(0, Math.min(1, place)) * (from.getWidth() - 1);
        int left = (int) x;
        int right = Math.min(left + 1, from.getWidth() - 1);
        for (int i = 0; i < 16; i++) {
            int a = from.getRGB(left, row + i);
            int b = from.getRGB(right, row + i);
            for (int c = 0; c < 3; c++) {
                int shift = 16 - c * 8;
                to[i * 3 + c] += part * ((a >> shift & 255) * (1 - (x - left)) + (b >> shift & 255) * (x - left)) / 255;
            }
        }
    }

    /** Fills the game's table of light just before it goes to the graphics card. */
    public static void light(Object renderer, float part) {
        All all = now;
        World world = MinecraftClient.getInstance().world;
        if (all == null || all.lights.isEmpty() || world == null) {
            return;
        }
        String place = String.valueOf(world.dimension.getType());
        BufferedImage clear = all.lights.get(place);
        if (clear == null) {
            return;
        }
        float rain = world.getRainGradient(part);
        float thunder = world.getThunderGradient(part);
        BufferedImage wet = all.lights.get(place + "_rain");
        BufferedImage loud = all.lights.get(place + "_thunder");
        float loudPart = loud == null ? 0 : thunder;
        float wetPart = wet == null ? 0 : Math.max(0, rain - loudPart);
        // From night to day in all but the last column, which lightning has.
        float sun = world.getLightningTicksLeft() > 0 ? 1 : (world.method_3649(1) - 0.2F) / 0.8F * 0.93F;
        float torch = Reach.<Float>get(renderer, GameRenderer.class, "K") + 0.5F;
        float night = 0;
        if (MinecraftClient.getInstance().player.hasStatusEffect(StatusEffect.NIGHTVISION)) {
            int left = MinecraftClient.getInstance().player.getEffectInstance(StatusEffect.NIGHTVISION).getDuration();
            night = left > 200 ? 1 : 0.7F + MathHelper.sin((left - part) * (float) Math.PI * 0.2F) * 0.3F;
        }
        float[] sky = new float[48];
        float[] block = new float[48];
        BufferedImage[] from = {clear, wet, loud};
        float[] parts = {1 - wetPart - loudPart, wetPart, loudPart};
        boolean own = clear.getHeight() == 64;
        for (int i = 0; i < 3; i++) {
            if (parts[i] <= 0) {
                continue;
            }
            float dark = from[i].getHeight() == 64 ? night : 0;
            axis(from[i], 0, sun, parts[i] * (1 - dark), sky);
            axis(from[i], 16, torch, parts[i] * (1 - dark), block);
            if (dark > 0) {
                axis(from[i], 32, sun, parts[i] * dark, sky);
                axis(from[i], 48, torch, parts[i] * dark, block);
            }
        }
        float gamma = Plugins.gamma(MinecraftClient.getInstance().options.gamma);
        int[] to = Reach.get(renderer, GameRenderer.class, "H");
        float[] c = new float[3];
        for (int i = 0; i < 256; i++) {
            float most = 0;
            for (int k = 0; k < 3; k++) {
                c[k] = Math.min(1, sky[i / 16 * 3 + k] + block[i % 16 * 3 + k]);
                most = Math.max(most, c[k]);
            }
            int color = 255;
            for (int k = 0; k < 3; k++) {
                float one = !own && night > 0 && most > 0 ? c[k] * (1 - night) + c[k] / most * night : c[k];
                float less = 1 - one;
                one = one * (1 - gamma) + (1 - less * less * less * less) * gamma;
                color = color << 8 | (int) (Math.max(0, Math.min(1, one)) * 255);
            }
            to[i] = color;
        }
    }

    // Everything else with a color of its own

    private static float[] dye(DyeColor dye, String kind, String other) {
        All all = now;
        if (all != null) {
            for (String each : new String[] {kind, other}) {
                String name = dye.asString();
                int color = color(all.p, each + name, NEVER);
                color = color == NEVER && name.equals("silver") ? color(all.p, each + "light_gray", NEVER)
                        : color == NEVER && name.equals("light_blue") ? color(all.p, each + "lightBlue", NEVER) : color;
                if (color != NEVER) {
                    return new float[] {(color >> 16 & 255) / 255F, (color >> 8 & 255) / 255F, (color & 255) / 255F};
                }
            }
        }
        return SheepEntity.getDyedColor(dye);
    }

    public static float[] wool(Object dye) {
        return dye((DyeColor) dye, "sheep.", "sheep.");
    }

    public static float[] collar(Object dye) {
        return dye((DyeColor) dye, "collar.", "dye.");
    }

    public static float[] beam(Object dye) {
        return dye((DyeColor) dye, "dye.", "dye.");
    }

    public static int water(int usual) {
        return number("potion.water", usual);
    }

    public static int level(int usual) {
        return number("text.xpbar", usual);
    }

    public static int boss(int usual) {
        return number("text.boss", usual);
    }

    private static int number(String name, int usual) {
        All all = now;
        return all == null ? usual : color(all.p, name, usual);
    }

    public static int sign(Object font, String text, int x, int y, int color) {
        if (Still.silent()) {
            return 0;
        }
        return ((TextRenderer) font).draw(text, x, y, color == 0 ? number("text.sign", 0) : color);
    }

    public static int clouds(Object options) {
        All all = now;
        int usual = ((GameOptions) options).getCloudMode();
        String wanted = all == null || usual == 0 ? "" : Packs.word(all.p, "clouds", "").toLowerCase(Locale.ROOT);
        return wanted.equals("fast") ? 1 : wanted.equals("fancy") ? 2
                : wanted.equals("off") || wanted.equals("none") ? 0 : usual;
    }

    /** An orb's red says how far it is through its colors. */
    public static BufferBuilder orb(Object to, int r, int g, int b, int a) {
        All all = now;
        int[] row = all == null ? null : all.rows.get("xporb");
        if (row == null) {
            return ((BufferBuilder) to).color(r, g, b, a);
        }
        int color = row[Math.min(row.length - 1, Math.max(0, r) * row.length / 256)];
        return ((BufferBuilder) to).color(color >> 16 & 255, color >> 8 & 255, color & 255, a);
    }

    /** One part of a color of the bar that shows how worn an item is. */
    public static int worn(int high, int r, int g, int b, int part) {
        All all = now;
        int[] row = all == null || high != 1 || b != 0 || r + g != 255 ? null : all.rows.get("durability");
        int color = row == null ? r << 16 | g << 8 | b : row[Math.min(row.length - 1, g * row.length / 256)];
        return color >> 16 - part * 8 & 255;
    }

    /** A particle that the game just made. */
    public static void particle(Object made, int kind) {
        All all = now;
        if (all == null || made == null) {
            return;
        }
        Particle one = (Particle) made;
        if (kind == ParticleType.NETHER_PORTAL.getId()) {
            int color = color(all.p, "particle.portal", NEVER);
            if (color != NEVER) {
                paint(one, color, one.getBlue());
            }
        } else if (kind == ParticleType.TOWN_AURA.getId()) {
            int[] row = all.rows.get("myceliumparticle");
            if (row != null) {
                paint(one, row[(int) (Math.random() * row.length)], 1);
            }
        } else if (kind == ParticleType.WATER.getId() || kind == ParticleType.BUBBLE.getId()
                || kind == ParticleType.WATER_WAKE.getId() || kind == ParticleType.WATER_DROP.getId()) {
            int color = wet(all, one, 0xffffff);
            if (color != NEVER) {
                paint(one, color, 1);
            }
        }
    }

    private static void paint(Particle one, int color, float part) {
        one.setColor((color >> 16 & 255) / 255F * part, (color >> 8 & 255) / 255F * part, (color & 255) / 255F * part);
    }

    /** The color of water in the air, or -1 when no pack has one. */
    private static int wet(All all, Particle one, int usual) {
        int base = color(all.p, "particle.water", NEVER);
        Palette map = all.named.get("water");
        if (base == NEVER && map == null) {
            return NEVER;
        }
        base = base == NEVER ? usual : base;
        BlockPos at = new BlockPos(one.x, one.y, one.z);
        Biome biome = one.world.getBiome(at);
        int by = map == null ? biome.waterColor : map.color(biome, at);
        return (base >> 16 & 255) * (by >> 16 & 255) / 255 << 16 | (base >> 8 & 255) * (by >> 8 & 255) / 255 << 8
                | (base & 255) * (by & 255) / 255;
    }

    /** A drop that hangs and falls takes its color anew in every tick. */
    public static void drip(Object drop) {
        All all = now;
        if (all == null) {
            return;
        }
        Particle one = (Particle) drop;
        if (Reach.get(drop, BlockLeakParticle.class, "a") == Material.WATER) {
            int color = wet(all, one, 0x334cff);
            if (color != NEVER) {
                paint(one, color, 1);
            }
            return;
        }
        int[] row = all.rows.get("lavadrop");
        if (row != null) {
            int age = 40 - Reach.<Integer>get(drop, BlockLeakParticle.class, "az");
            paint(one, row[Math.max(0, Math.min(row.length - 1, age))], 1);
        }
    }

    /** The color in a banner, which the game takes from those of maps. */
    public static int banner(int usual) {
        for (DyeColor dye : DyeColor.values()) {
            MaterialColor own = dye.getMaterialColor();
            if (own.color != usual) {
                continue;
            }
            for (Object[] old : OLD) {
                usual = old[0] == own ? (Integer) old[3] : usual;
            }
            float[] rgb = dye(dye, "dye.", "dye.");
            return Arrays.equals(rgb, SheepEntity.getDyedColor(dye)) ? usual
                    : (int) (rgb[0] * 255) << 16 | (int) (rgb[1] * 255) << 8 | (int) (rgb[2] * 255);
        }
        return usual;
    }
}
