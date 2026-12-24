package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import net.minecraft.block.entity.FurnaceBlockEntity;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.ingame.HandledScreen;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.effect.StatusEffectInstance;
import net.minecraft.entity.effect.StatusEffectStrings;
import net.minecraft.inventory.Inventory;
import net.minecraft.inventory.slot.Slot;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.item.PotionItem;
import net.minecraft.recipe.RecipeDispatcher;
import net.minecraft.recipe.ShapedRecipeType;
import net.minecraft.recipe.ShapelessRecipeType;
import net.minecraft.recipe.SmeltingRecipeRegistry;
import net.minecraft.util.Formatting;

/**
 * What can be made from what the player has, by the game's own recipes. Laying
 * one out moves items with ordinary clicks, and only in the player's own worlds.
 */
final class Recipes {
    /** The number that recipes use for any kind of an item, such as any wood. */
    private static final int ANY = 32767;

    /** One that the player can make: what comes out and what goes into each of the nine places. */
    private static final class Way {
        ItemStack out;
        ItemStack[] in;
        String needs;
    }

    private static final List<Way> ways = new ArrayList<Way>();
    private static List<ItemStack> steeps;
    /** What the list was made from. */
    private static int seen;
    private static String said = "";
    private static long until;

    private Recipes() {}

    static void opened() {
        seen = 0;
        until = 0;
    }

    static String clock(int ticks) {
        int seconds = (ticks + 19) / 20;
        return String.format("%d:%02d", seconds / 60, seconds % 60);
    }

    private static void note(JsonObject view, String text, boolean warn) {
        view.addProperty("note", text);
        view.addProperty("warn", warn);
    }

    private static String name(ItemStack stack) {
        return Formatting.strip(stack.getCustomName());
    }

    private static boolean suits(ItemStack wanted, ItemStack has) {
        return has != null && wanted.getItem() == has.getItem()
                && (wanted.getData() == ANY || wanted.getData() == has.getData());
    }

    // ---------- Crafting ----------

    /** What a recipe wants in each of the nine places, or null for those that depend on what lies there. */
    private static ItemStack[] places(Object recipe) {
        ItemStack[] in = new ItemStack[9];
        if (recipe.getClass() == ShapedRecipeType.class) {
            int wide = Reach.<Integer>get(recipe, ShapedRecipeType.class, "a");
            int high = Reach.<Integer>get(recipe, ShapedRecipeType.class, "b");
            ItemStack[] all = Reach.get(recipe, ShapedRecipeType.class, "c");
            for (int i = 0; i < all.length; i++) {
                in[(i / wide + (high == 1 ? 1 : 0)) * 3 + i % wide + (wide == 1 ? 1 : 0)] = all[i];
            }
            return in;
        }
        if (recipe.getClass() == ShapelessRecipeType.class) {
            List<ItemStack> all = Reach.get(recipe, ShapelessRecipeType.class, "b");
            for (int i = 0; i < all.size(); i++) {
                in[all.size() == 1 ? 4 : i] = all.get(i);
            }
            return in;
        }
        return null;
    }

    /** What the player could use: slots 1 to 9 are the grid, the rest is the inventory. */
    private static void look(List<Slot> all) {
        int now = 1;
        for (int i = 1; i < all.size(); i++) {
            ItemStack stack = all.get(i).getStack();
            now = now * 31 + (stack == null ? 0
                    : (Item.getRawId(stack.getItem()) * 31 + stack.getData()) * 67 + stack.count);
        }
        if (now == seen) {
            return;
        }
        seen = now;
        ways.clear();
        Set<String> names = new HashSet<String>();
        for (Object recipe : RecipeDispatcher.getInstance().getAllRecipes()) {
            ItemStack[] in = places(recipe);
            if (in == null) {
                continue;
            }
            int[] left = new int[all.size()];
            for (int i = 1; i < left.length; i++) {
                left[i] = all.get(i).hasStack() ? all.get(i).getStack().count : 0;
            }
            // Places that take only one kind choose first.
            List<String> uses = new ArrayList<String>();
            List<Integer> counts = new ArrayList<Integer>();
            boolean enough = true;
            for (int round = 0; round < 2; round++) {
                for (int i = 0; i < 9 && enough; i++) {
                    if (in[i] == null || in[i].getData() == ANY != (round == 1)) {
                        continue;
                    }
                    int from = 1;
                    while (from < left.length && (left[from] == 0 || !suits(in[i], all.get(from).getStack()))) {
                        from++;
                    }
                    enough = from < left.length;
                    if (enough) {
                        left[from]--;
                        String use = name(all.get(from).getStack());
                        int at = uses.indexOf(use);
                        if (at < 0) {
                            uses.add(use);
                            counts.add(1);
                        } else {
                            counts.set(at, counts.get(at) + 1);
                        }
                    }
                }
            }
            Way way = new Way();
            way.out = ((net.minecraft.recipe.RecipeType) recipe).getOutput();
            if (!enough || way.out == null || !names.add(name(way.out))) {
                continue;
            }
            way.in = in;
            StringBuilder needs = new StringBuilder();
            for (int i = 0; i < uses.size(); i++) {
                needs.append(i == 0 ? "" : ", ").append(counts.get(i)).append(' ').append(uses.get(i));
            }
            way.needs = needs.toString();
            ways.add(way);
        }
    }

    static void crafting(List<Slot> all, JsonObject view) {
        look(all);
        JsonArray list = new JsonArray();
        for (int i = 0; i < ways.size(); i++) {
            JsonObject one = new JsonObject();
            one.addProperty("id", i);
            one.addProperty("icon", Boxes.icon(ways.get(i).out, false));
            one.addProperty("name", name(ways.get(i).out));
            one.addProperty("needs", ways.get(i).needs);
            list.add(one);
        }
        view.add("recipes", list);
    }

    /** Something to tell the player for a moment. */
    static String said() {
        return MinecraftClient.getTime() < until ? said : "";
    }

    static void say(String text) {
        said = text;
        until = MinecraftClient.getTime() + 3000;
    }

    private static boolean laid(List<Slot> all, ItemStack[] in) {
        for (int i = 0; i < 9; i++) {
            ItemStack there = all.get(i + 1).getStack();
            if (in[i] == null ? there != null : !suits(in[i], there)) {
                return false;
            }
        }
        return true;
    }

    /** Put one item into every place of a recipe. Once it lies there, one more. */
    static void lay(MinecraftClient client, HandledScreen screen, int which) {
        if (which >= ways.size() || client.player.inventory.getCursorStack() != null) {
            return;
        }
        ItemStack[] in = ways.get(which).in;
        List<Slot> all = screen.screenHandler.slots;
        if (!laid(all, in)) {
            for (int i = 1; i < 10; i++) {
                if (all.get(i).hasStack()) {
                    Boxes.click(client, screen, i, 1);
                }
                if (all.get(i).hasStack()) {
                    say("Your inventory is full.");
                    return;
                }
            }
        }
        for (int i = 0; i < 9; i++) {
            ItemStack there = all.get(i + 1).getStack();
            if (in[i] != null && (there == null || there.count < there.getMaxCount())
                    && !one(client, screen, there == null ? in[i] : there, i + 1)) {
                say("You don't have enough for one more.");
                return;
            }
        }
    }

    /** Move one item from the inventory to a slot. */
    private static boolean one(MinecraftClient client, HandledScreen screen, ItemStack wanted, int to) {
        List<Slot> all = screen.screenHandler.slots;
        for (int from = all.size() - 36; from < all.size(); from++) {
            ItemStack stack = all.get(from).getStack();
            if (suits(wanted, stack)) {
                Boxes.click(client, screen, from, 0);
                client.interactionManager.clickSlot(screen.screenHandler.syncId, to, 1, 0, client.player);
                if (client.player.inventory.getCursorStack() != null) {
                    Boxes.click(client, screen, from, 0);
                }
                return true;
            }
        }
        return false;
    }

    // ---------- Smelting ----------

    static void furnace(Inventory inside, JsonObject view) {
        ItemStack in = inside.getInvStack(0);
        ItemStack fuel = inside.getInvStack(1);
        ItemStack out = inside.getInvStack(2);
        ItemStack makes = in == null ? null : SmeltingRecipeRegistry.getInstance().getResult(in);
        int needed = inside.getProperty(3) > 0 ? inside.getProperty(3) : 200;
        int done = inside.getProperty(2);
        int heat = inside.getProperty(0) + (fuel == null ? 0 : fuel.count * FurnaceBlockEntity.getBurnTime(fuel));
        int lasts = (heat + done) / needed;
        if (in == null) {
            note(view, "Put in something to smelt or cook.", false);
        } else if (makes == null) {
            note(view, "This can't be smelted or cooked.", true);
        } else if (out != null && (!out.equalsIgnoreNbt(makes) || out.count + makes.count > out.getMaxCount())) {
            note(view, "Take out what is done first.", true);
        } else if (lasts == 0) {
            note(view, "It needs fuel.", true);
        } else if (lasts < in.count) {
            note(view, "The fuel is enough for " + lasts + " of " + in.count + ".", true);
        } else {
            note(view, "Done in " + clock(in.count * needed - done), false);
        }
    }

    // ---------- Brewing ----------

    /** What a bottle becomes, or -1 when nothing happens. The same rules as in the game's brewing stand. */
    private static int brew(int data, ItemStack with) {
        if (with == null || !with.getItem().hasStatusEffectString(with)) {
            return -1;
        }
        int to = StatusEffectStrings.getStatusEffectData(data, with.getItem().getStatusEffectString(with));
        if (!PotionItem.isThrowable(data) && PotionItem.isThrowable(to)) {
            return to;
        }
        List<?> before = Items.POTION.getPotionEffects(data);
        List<?> after = Items.POTION.getPotionEffects(to);
        boolean changes = (data <= 0 || before != after)
                && (before == null || !before.equals(after) && after != null) && data != to;
        return changes ? to : -1;
    }

    private static ItemStack bottle(int data) {
        return new ItemStack(Items.POTION, 1, data);
    }

    private static String effect(int data) {
        List<?> all = Items.POTION.getPotionEffects(data);
        if (all == null || all.isEmpty()) {
            return "";
        }
        StatusEffectInstance first = (StatusEffectInstance) all.get(0);
        return Boxes.name(first) + (first.getDuration() > 1 ? ", " + StatusEffect.getFormattedDuration(first) : "");
    }

    private static List<ItemStack> steeps() {
        if (steeps == null) {
            steeps = new ArrayList<ItemStack>();
            // The first ones are what most potions start with.
            List<ItemStack> all = new ArrayList<ItemStack>(Arrays.asList(new ItemStack(Items.NETHER_WART)));
            for (Object item : Item.REGISTRY) {
                all.add(new ItemStack((Item) item));
            }
            all.add(new ItemStack(Items.RAW_FISH, 1, 3));
            for (ItemStack one : all) {
                if (one.getItem().hasStatusEffectString(one)
                        && (steeps.isEmpty() || one.getItem() != Items.NETHER_WART)) {
                    steeps.add(one);
                }
            }
        }
        return steeps;
    }

    private static JsonArray list(List<Slot> all, int data) {
        JsonArray list = new JsonArray();
        List<ItemStack> every = steeps();
        for (int i = 0; i < every.size(); i++) {
            ItemStack with = every.get(i);
            int to = brew(data, with);
            // Awkward potions do nothing by themselves, but most others need one.
            if (to < 0 || to != 16 && effect(to).isEmpty()) {
                continue;
            }
            int have = 0;
            for (Slot slot : all.subList(all.size() - 36, all.size())) {
                have += suits(with, slot.getStack()) ? slot.getStack().count : 0;
            }
            JsonObject one = new JsonObject();
            one.addProperty("id", i);
            one.addProperty("first", Boxes.icon(with, have == 0));
            one.addProperty("icon", Boxes.icon(bottle(to), have == 0));
            one.addProperty("name", name(bottle(to)));
            one.addProperty("needs", name(with) + ", " + (have > 0 ? "you have " + have : "you have none"));
            one.addProperty("effect", effect(to));
            one.addProperty("open", have > 0);
            list.add(one);
        }
        return list;
    }

    static void brewing(Inventory inside, List<Slot> all, JsonObject view) {
        ItemStack with = inside.getInvStack(3);
        ItemStack first = null;
        int makes = -1;
        for (int i = 0; i < 3; i++) {
            ItemStack one = inside.getInvStack(i);
            if (one != null && one.getItem() == Items.POTION) {
                first = first == null ? one : first;
                makes = makes < 0 ? brew(one.getData(), with) : makes;
            }
        }
        int data = first == null ? 0 : first.getData();
        view.addProperty("with", name(bottle(data)));
        view.add("recipes", list(all, data));
        if (data == 0) {
            view.add("later", list(all, 16));
        }
        int left = inside.getProperty(0);
        if (first == null) {
            note(view, "Put in bottles of water.", false);
        } else if (with == null) {
            note(view, "Add an ingredient.", false);
        } else if (makes < 0) {
            note(view, "This does nothing with these bottles.", true);
        } else {
            String does = effect(makes);
            note(view, "Makes " + name(bottle(makes)) + (does.isEmpty() ? "" : " (" + does + ")")
                    + " in " + clock(left > 0 ? left : 400), false);
        }
    }

    /** Put one of an ingredient into the brewing stand. */
    static void steep(MinecraftClient client, HandledScreen screen, int which) {
        List<Slot> all = screen.screenHandler.slots;
        if (which >= steeps().size() || client.player.inventory.getCursorStack() != null) {
            return;
        }
        ItemStack with = steeps().get(which);
        ItemStack there = all.get(3).getStack();
        if (there != null && !suits(with, there)) {
            Boxes.click(client, screen, 3, 1);
        }
        if (!all.get(3).hasStack() || suits(with, all.get(3).getStack())
                && all.get(3).getStack().count < there.getMaxCount()) {
            one(client, screen, with, 3);
        }
    }
}
