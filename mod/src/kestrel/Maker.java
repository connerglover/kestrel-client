package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.JsonPrimitive;
import java.util.List;
import java.util.Locale;
import java.util.Random;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.block.Blocks;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.util.Formatting;
import net.minecraft.world.biome.Biome;
import net.minecraft.world.gen.CustomizedWorldProperties;
import net.minecraft.world.gen.FlatWorldHelper;
import net.minecraft.world.gen.layer.FlatWorldLayer;

/**
 * The layers of a flat world and the terrain of a customized one. Both live in
 * the same preset code that the game reads, which the theme keeps in `c_code`.
 */
final class Maker {
    /** What a new layer can be made of. */
    private static final Block[] BLOCKS = {Blocks.GRASS, Blocks.DIRT, Blocks.STONE, Blocks.COBBLESTONE,
        Blocks.BEDROCK, Blocks.SAND, Blocks.SANDSTONE, Blocks.GRAVEL, Blocks.CLAY, Blocks.PLANKS, Blocks.LOG,
        Blocks.BRICKS, Blocks.STONE_BRICKS, Blocks.QUARTZ_BLOCK, Blocks.GLASS, Blocks.WOOL, Blocks.SNOW, Blocks.ICE,
        Blocks.WATER, Blocks.LAVA, Blocks.OBSIDIAN, Blocks.NETHERRACK, Blocks.SOULSAND, Blocks.GLOWSTONE,
        Blocks.END_STONE};

    /** Heading, then each control: name in the code, label, smallest and largest value. */
    private static final Object[][] TERRAIN = {
        {"Land", "seaLevel", "Sea level", 1, 255, "fixedBiome", "Biome", -1, 37, "biomeSize", "Biome size", 1, 8,
            "riverSize", "River size", 1, 5, "useLavaOceans", "Lava oceans", 0, 0},
        {"Places", "useCaves", "Caves", 0, 0, "useRavines", "Ravines", 0, 0, "useStrongholds", "Strongholds", 0, 0,
            "useVillages", "Villages", 0, 0, "useMineShafts", "Mineshafts", 0, 0, "useTemples", "Temples", 0, 0,
            "useMonuments", "Ocean monuments", 0, 0, "useDungeons", "Dungeons", 0, 0,
            "dungeonChance", "Number of dungeons", 1, 100, "useWaterLakes", "Water lakes", 0, 0,
            "waterLakeChance", "Water lake rarity", 1, 100, "useLavaLakes", "Lava lakes", 0, 0,
            "lavaLakeChance", "Lava lake rarity", 10, 100},
        {"Dirt", "dirt"}, {"Gravel", "gravel"}, {"Granite", "granite"}, {"Diorite", "diorite"},
        {"Andesite", "andesite"}, {"Coal ore", "coal"}, {"Iron ore", "iron"}, {"Gold ore", "gold"},
        {"Redstone ore", "redstone"}, {"Diamond ore", "diamond"},
        {"Lapis lazuli ore", "lapisSize", "Vein size", 1, 50, "lapisCount", "Veins per chunk", 0, 40,
            "lapisCenterHeight", "Middle height", 0, 255, "lapisSpread", "Spread", 0, 255},
        {"Shape of the land", "coordinateScale", "Coordinate scale", 1, 6000, "heightScale", "Height scale", 1, 6000,
            "baseSize", "Base height", 1, 25, "stretchY", "Height stretch", 0.01, 50,
            "mainNoiseScaleX", "Main noise, X", 1, 5000, "mainNoiseScaleY", "Main noise, Y", 1, 5000,
            "mainNoiseScaleZ", "Main noise, Z", 1, 5000, "depthNoiseScaleX", "Depth noise, X", 1, 2000,
            "depthNoiseScaleZ", "Depth noise, Z", 1, 2000, "depthNoiseScaleExponent", "Depth noise strength", 0.01, 20,
            "upperLimitScale", "Upper limit", 1, 5000, "lowerLimitScale", "Lower limit", 1, 5000,
            "biomeDepthWeight", "Biome depth weight", 1, 20, "biomeDepthOffset", "Biome depth offset", 0, 20,
            "biomeScaleWeight", "Biome scale weight", 1, 20, "biomeScaleOffset", "Biome scale offset", 0, 20},
    };
    private static final String[] VEIN = {"Size", "Vein size", "Count", "Veins per chunk", "MinHeight",
        "Lowest height", "MaxHeight", "Highest height"};

    private static FlatWorldHelper flat;
    private static JsonObject terrain;
    private static JsonObject usual;

    private Maker() {}

    static void run(String name, JsonArray args) {
        String first = args.size() > 1 ? args.get(1).getAsString() : "";
        if (name.equals("maker_open")) {
            boolean layers = first.equals("flat");
            String code = args.get(2).getAsString();
            flat = layers ? FlatWorldHelper.getHelper(code) : null;
            usual = parse("");
            terrain = layers ? null : parse(code.startsWith("{") ? code : "");
            // The player's own text stays as it is until something here changes.
            tell(layers ? null : code.startsWith("{") ? null : "");
            return;
        }
        if (flat != null) {
            layers(name, args);
            flat.updateLayerLevel();
            tell(flat.toString());
        } else if (terrain != null) {
            Random random = new Random();
            for (Object[] group : TERRAIN) {
                Object[] all = controls(group);
                for (int i = 0; i < all.length; i += 4) {
                    String id = (String) all[i];
                    double from = ((Number) all[i + 2]).doubleValue();
                    double to = ((Number) all[i + 3]).doubleValue();
                    boolean mine = id.equals(first);
                    if (name.equals("maker_reset") && (mine || first.isEmpty())) {
                        terrain.add(id, usual.get(id));
                    } else if (from == to) {
                        if (mine && name.equals("maker_flip")) {
                            terrain.addProperty(id, !terrain.get(id).getAsBoolean());
                        } else if (name.equals("maker_random")) {
                            terrain.addProperty(id, random.nextBoolean());
                        }
                    } else if (mine && name.equals("maker_slide") || name.equals("maker_random")) {
                        double at = mine ? args.get(2).getAsDouble() : random.nextDouble();
                        double value = from + (to - from) * Math.max(0, Math.min(1, at));
                        terrain.add(id, whole(id) ? new JsonPrimitive(Math.round(value))
                                : new JsonPrimitive(Math.round(value * 1000) / 1000.0));
                    }
                }
            }
            // The game's own reader has the last word on what is allowed.
            terrain = parse(terrain.toString());
            tell(terrain.toString());
        }
    }

    private static JsonObject parse(String code) {
        String text = CustomizedWorldProperties.Builder.fromJson(code).toString();
        return new JsonParser().parse(text).getAsJsonObject();
    }

    /** Values without a fraction in the game's code. */
    private static boolean whole(String id) {
        return !id.endsWith("Scale") && !id.contains("Noise") && !id.equals("baseSize") && !id.equals("stretchY")
                && !id.startsWith("biomeDepth") && !id.startsWith("biomeScale");
    }

    /** The four values of one control in a row, for a whole group. */
    private static Object[] controls(Object[] group) {
        if (group.length > 2) {
            return java.util.Arrays.copyOfRange(group, 1, group.length);
        }
        Object[] all = new Object[16];
        for (int i = 0; i < 4; i++) {
            all[i * 4] = group[1] + VEIN[i * 2];
            all[i * 4 + 1] = VEIN[i * 2 + 1];
            all[i * 4 + 2] = i == 0 ? 1 : 0;
            all[i * 4 + 3] = i == 0 ? 50 : i == 1 ? 40 : 255;
        }
        return all;
    }

    private static void layers(String name, JsonArray args) {
        List<FlatWorldLayer> all = layers();
        int at = args.size() > 1 ? args.get(1).getAsInt() : 0;
        if (name.equals("maker_add") && at >= 0 && at < BLOCKS.length && height() < 256) {
            all.add(new FlatWorldLayer(3, 1, BLOCKS[at], 0));
        } else if (at < 0 || at >= all.size()) {
            return;
        } else if (name.equals("maker_layer")) {
            FlatWorldLayer old = all.get(at);
            int count = Math.min(args.get(2).getAsInt(), 256 - height() + old.getThickness());
            if (count < 1) {
                all.remove(at);
            } else {
                BlockState state = old.getBlockState();
                all.set(at, new FlatWorldLayer(3, count, state.getBlock(), state.getBlock().getData(state)));
            }
        } else if (name.equals("maker_move")) {
            int to = at + args.get(2).getAsInt();
            if (to >= 0 && to < all.size()) {
                java.util.Collections.swap(all, at, to);
            }
        }
    }

    @SuppressWarnings("unchecked")
    private static List<FlatWorldLayer> layers() {
        return (List<FlatWorldLayer>) (List<?>) flat.getLayers();
    }

    private static int height() {
        int all = 0;
        for (FlatWorldLayer layer : layers()) {
            all += layer.getThickness();
        }
        return all;
    }

    private static JsonObject block(int id, Block block, int data) {
        // Water and lava have no item of their own.
        ItemStack stack = block == Blocks.WATER || block == Blocks.FLOWING_WATER ? new ItemStack(Items.WATER_BUCKET)
                : block == Blocks.LAVA || block == Blocks.FLOWING_LAVA ? new ItemStack(Items.LAVA_BUCKET)
                : Item.fromBlock(block) == null ? null : new ItemStack(Item.fromBlock(block), 1, data);
        JsonObject one = new JsonObject();
        one.addProperty("id", id);
        one.addProperty("name", stack != null && Item.fromBlock(block) == stack.getItem() ? stack.getCustomName()
                : Formatting.strip(block.getTranslatedName()));
        one.addProperty("item", stack == null ? 0 : Item.getRawId(stack.getItem()));
        one.addProperty("data", stack == null ? 0 : stack.getData());
        return one;
    }

    private static void tell(String code) {
        JsonObject maker = new JsonObject();
        if (flat != null) {
            JsonArray all = new JsonArray();
            List<FlatWorldLayer> layers = layers();
            for (int i = layers.size() - 1; i >= 0; i--) {
                BlockState state = layers.get(i).getBlockState();
                JsonObject one = block(i, state.getBlock(), state.getBlock().getData(state));
                one.addProperty("count", layers.get(i).getThickness());
                all.add(one);
            }
            maker.add("layers", all);
            JsonArray blocks = new JsonArray();
            for (int i = 0; i < BLOCKS.length; i++) {
                blocks.add(block(i, BLOCKS[i], 0));
            }
            maker.add("blocks", blocks);
            maker.addProperty("height", height());
        } else {
            JsonArray groups = new JsonArray();
            for (Object[] group : TERRAIN) {
                Object[] all = controls(group);
                JsonArray controls = new JsonArray();
                for (int i = 0; i < all.length; i += 4) {
                    controls.add(control((String) all[i], (String) all[i + 1], ((Number) all[i + 2]).doubleValue(),
                            ((Number) all[i + 3]).doubleValue()));
                }
                JsonObject one = new JsonObject();
                one.addProperty("label", (String) group[0]);
                one.add("controls", controls);
                groups.add(one);
            }
            maker.add("groups", groups);
        }
        News.next.add("maker", maker);
        if (code != null) {
            Views.set("c_code", code);
        }
    }

    private static JsonObject control(String id, String label, double from, double to) {
        JsonElement now = terrain.get(id);
        JsonObject one = new JsonObject();
        one.addProperty("id", id);
        one.addProperty("label", label);
        one.addProperty("changed", !String.valueOf(now).equals(String.valueOf(usual.get(id))));
        one.addProperty("toggle", from == to);
        if (from == to) {
            one.addProperty("on", now.getAsBoolean());
            return one;
        }
        double value = now.getAsDouble();
        one.addProperty("at", (value - from) / (to - from));
        one.addProperty("text", id.equals("fixedBiome") ? biome((int) value)
                : whole(id) ? String.valueOf(Math.round(value))
                : String.format(Locale.ENGLISH, value < 100 ? "%.2f" : "%.0f", value));
        return one;
    }

    private static String biome(int id) {
        // The game leaves out the Nether, and continues after it.
        Biome biome = id < 0 ? null : Biome.getBiomes()[Math.min(id, 39)];
        return biome == null ? "All" : biome.name;
    }
}
