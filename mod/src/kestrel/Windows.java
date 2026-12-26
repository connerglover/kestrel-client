package kestrel;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Properties;
import net.minecraft.block.Block;
import net.minecraft.block.Blocks;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.screen.ingame.AnvilScreen;
import net.minecraft.client.gui.screen.ingame.BeaconScreen;
import net.minecraft.client.gui.screen.ingame.BrewingStandScreen;
import net.minecraft.client.gui.screen.ingame.ChestScreen;
import net.minecraft.client.gui.screen.ingame.CraftingTableScreen;
import net.minecraft.client.gui.screen.ingame.CreativeInventoryScreen;
import net.minecraft.client.gui.screen.ingame.DispenserScreen;
import net.minecraft.client.gui.screen.ingame.EnchantingScreen;
import net.minecraft.client.gui.screen.ingame.FurnaceScreen;
import net.minecraft.client.gui.screen.ingame.HandledScreen;
import net.minecraft.client.gui.screen.ingame.HopperScreen;
import net.minecraft.client.gui.screen.ingame.HorseScreen;
import net.minecraft.client.gui.screen.ingame.SurvivalInventoryScreen;
import net.minecraft.client.gui.screen.ingame.VillagerTradingScreen;
import net.minecraft.entity.Entity;
import net.minecraft.entity.passive.HorseBaseEntity;
import net.minecraft.entity.passive.VillagerEntity;
import net.minecraft.inventory.Inventory;
import net.minecraft.util.Identifier;
import net.minecraft.text.Nameable;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.math.BlockPos;
import net.minecraft.world.biome.Biome;

/**
 * Pictures of chests, furnaces and other containers that depend on which one is open,
 * from the files in `gui/container` that OptiFine reads.
 */
final class Windows {
    private static final Object[][] KINDS = {
        {AnvilScreen.class, "anvil", "anvil", null}, {BeaconScreen.class, "beacon", "beacon", "w"},
        {BrewingStandScreen.class, "brewing_stand", "brewing_stand", "w"}, {ChestScreen.class, "chest", "generic_54", "w"},
        {CraftingTableScreen.class, "crafting", "crafting_table", null}, {DispenserScreen.class, "dispenser", "dispenser", "u"},
        {EnchantingScreen.class, "enchantment", "enchanting_table", "I"}, {FurnaceScreen.class, "furnace", "furnace", "w"},
        {HopperScreen.class, "hopper", "hopper", "w"}, {HorseScreen.class, "horse", "horse", "w"},
        {VillagerTradingScreen.class, "villager", "villager", null}, {CreativeInventoryScreen.class, "creative", null, null},
        {SurvivalInventoryScreen.class, "inventory", "inventory", null},
    };

    private static final class Rule {
        String container;
        final Map<String, Identifier> pictures = new HashMap<String, Identifier>();
        String name;
        String[] biomes;
        List<int[]> heights;
        final Map<String, String> flags = new HashMap<String, String>();
        List<int[]> levels;
        String[] jobs;
        String[] variants;
    }

    private static List<Rule> rules;
    private static Screen open;
    private static Rule now;

    private Windows() {}

    static void forget() {
        rules = null;
        open = null;
        now = null;
    }

    static Object swap(Identifier id) {
        if (rules != null && rules.isEmpty()) {
            return id;
        }
        String path = id.getPath();
        if (!path.startsWith("textures/gui/") || !wants(MinecraftClient.getInstance().currentScreen)) {
            return id;
        }
        Identifier own = now.pictures.get(path);
        return own == null ? id : own;
    }

    /** Whether a pack has pictures for this very container. Then it shows as Minecraft draws it, since they are made for that. */
    static boolean wants(Object screen) {
        if (!(screen instanceof HandledScreen) || rules != null && rules.isEmpty()) {
            return false;
        }
        try {
            if (rules == null) {
                rules = read();
            }
            // How strong a beacon is comes after it opened.
            if (screen != open || screen instanceof BeaconScreen) {
                now = find((Screen) screen, screen != open);
                open = (Screen) screen;
            }
        } catch (RuntimeException problem) {
            Hooks.say("Containers keep their usual pictures. " + problem);
            rules = new ArrayList<Rule>();
            now = null;
        }
        return now != null;
    }

    private static BlockPos at = BlockPos.ORIGIN;
    private static Block block;
    private static Entity whose;

    private static Rule find(Screen screen, boolean fresh) {
        MinecraftClient client = MinecraftClient.getInstance();
        Object[] kind = null;
        for (Object[] each : KINDS) {
            if (((Class<?>) each[0]).isInstance(screen)) {
                kind = each;
                break;
            }
        }
        if (kind == null || client.world == null || client.player == null) {
            return null;
        }
        if (fresh) {
            // What the player looks at when it opens is what they opened.
            BlockHitResult hit = client.result;
            boolean there = hit != null && hit.type == BlockHitResult.Type.BLOCK;
            at = there ? hit.getBlockPos() : new BlockPos(client.player);
            block = there ? client.world.getBlockState(at).getBlock() : null;
            whose = screen instanceof HorseScreen ? Reach.<Entity>get(screen, HorseScreen.class, "x")
                    : hit != null && hit.type == BlockHitResult.Type.ENTITY ? hit.entity : null;
        }
        Object holder = kind[3] == null ? null : Reach.get(screen, (Class<?>) kind[0], (String) kind[3]);
        String name = holder instanceof Nameable ? ((Nameable) holder).getName().asUnformattedString() : null;
        Biome biome = client.world.getBiome(at);
        for (Rule r : rules) {
            if (r.container.equals(kind[1]) && Packs.says(r.name, name) && Packs.among(r.biomes, biome.name, "" + biome.id)
                    && Packs.in(r.heights, at.getY()) && more(r, holder)) {
                return r;
            }
        }
        return null;
    }

    private static boolean more(Rule r, Object holder) {
        if (r.container.equals("chest")) {
            boolean large = ((Inventory) holder).getInvSize() > 27;
            return flag(r, "large", large) && flag(r, "trapped", block == Blocks.TRAPPED_CHEST)
                    && flag(r, "ender", block == Blocks.ENDERCHEST) && flag(r, "christmas", christmas());
        }
        if (r.container.equals("beacon")) {
            return Packs.in(r.levels, ((Inventory) holder).getProperty(0));
        }
        if (r.container.equals("dispenser")) {
            return Packs.among(r.variants, block == Blocks.DROPPER ? "dropper" : "dispenser");
        }
        if (r.container.equals("horse")) {
            int type = whose instanceof HorseBaseEntity ? ((HorseBaseEntity) whose).getType() : 0;
            return Packs.among(r.variants, type == 1 ? "donkey" : type == 2 ? "mule" : "horse");
        }
        return r.jobs == null || whose instanceof VillagerEntity && Faces.job(r.jobs, ((VillagerEntity) whose).profession());
    }

    private static boolean flag(Rule r, String name, boolean is) {
        String wanted = r.flags.get(name);
        return wanted == null || wanted.equals("true") == is;
    }

    /** The days when the game wraps its chests. */
    private static boolean christmas() {
        java.util.Calendar today = java.util.Calendar.getInstance();
        int day = today.get(java.util.Calendar.DATE);
        return today.get(java.util.Calendar.MONTH) == java.util.Calendar.DECEMBER && day >= 24 && day <= 26;
    }

    private static List<Rule> read() {
        List<Rule> all = new ArrayList<Rule>();
        for (String path : Packs.files("gui/container/", ".properties")) {
            try {
                Rule r = rule(Packs.read(path), path);
                if (r != null) {
                    all.add(r);
                }
            } catch (Exception problem) {
                Hooks.say("Left out " + path + ". " + problem);
            }
        }
        if (!all.isEmpty()) {
            Hooks.say("Containers: " + all.size() + " rules from resource packs.");
        }
        return all;
    }

    private static Rule rule(Properties p, String path) {
        Rule r = new Rule();
        r.container = Packs.word(p, "container", "");
        String usual = null;
        boolean known = false;
        for (Object[] each : KINDS) {
            if (each[1].equals(r.container)) {
                known = true;
                usual = (String) each[2];
            }
        }
        if (!known) {
            return null; // Such as shulker boxes, which this version doesn't have.
        }
        for (String key : p.stringPropertyNames()) {
            if (!key.equals("texture") && !key.startsWith("texture.")) {
                continue;
            }
            String from = Packs.place(p.getProperty(key), path, ".png");
            if (from == null) {
                Hooks.say(path + " names a picture that is missing, " + p.getProperty(key));
                continue;
            }
            String to = key.equals("texture") ? usual == null ? null : "container/" + usual : key.substring(8);
            if (to != null) {
                r.pictures.put("textures/gui/" + (to.endsWith(".png") ? to : to + ".png"), new Identifier(from));
            }
        }
        r.name = Packs.word(p, "name", null);
        r.biomes = Packs.words(p, "biomes");
        r.heights = Packs.ranges(p.getProperty("heights"));
        for (String flag : new String[] {"large", "trapped", "christmas", "ender"}) {
            if (p.containsKey(flag)) {
                r.flags.put(flag, p.getProperty(flag).trim().toLowerCase(java.util.Locale.ROOT));
            }
        }
        r.levels = Packs.ranges(p.getProperty("levels"));
        r.jobs = Packs.words(p, "professions");
        r.variants = Packs.words(p, "variants");
        return r;
    }
}
