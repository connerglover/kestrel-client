package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.GlStateManager;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import net.minecraft.block.entity.BeaconBlockEntity;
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
import net.minecraft.client.gui.widget.TextFieldWidget;
import net.minecraft.client.resource.language.I18n;
import net.minecraft.enchantment.Enchantment;
import net.minecraft.enchantment.EnchantmentHelper;
import net.minecraft.entity.attribute.EntityAttributes;
import net.minecraft.entity.data.Trader;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.effect.StatusEffectInstance;
import net.minecraft.entity.passive.HorseBaseEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.inventory.Inventory;
import net.minecraft.inventory.slot.Slot;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.item.itemgroup.ItemGroup;
import net.minecraft.network.packet.c2s.play.CustomPayloadC2SPacket;
import net.minecraft.screen.AnvilScreenHandler;
import net.minecraft.screen.EnchantingScreenHandler;
import net.minecraft.screen.VillagerScreenHandler;
import net.minecraft.text.Text;
import net.minecraft.util.Formatting;
import net.minecraft.util.PacketByteBuf;
import net.minecraft.village.TradeOffer;
import net.minecraft.village.TraderOfferList;

/**
 * Screens with items. The game keeps its own screen open and carries out every
 * click with its own rules. Sparrow's theme only says where each slot is, so a
 * click there is passed on as a click on the same slot in the game's screen.
 */
final class Boxes {
    /**
     * Slots stand far away from anything else that the game's screens react to,
     * such as the tabs around the creative inventory.
     */
    private static final int AWAY = 2000;
    private static final int STEP = 20;
    private static final int WIDE = 4000;
    /** Outside the window, where a click drops the held item. */
    private static final int OUTSIDE = -900;
    private static final Class<?>[] POINT = {int.class, int.class, int.class};
    private static final Class<?>[] CLICK = {Slot.class, int.class, int.class, int.class};

    /** Pictures that the theme can ask for by number. */
    private static final List<ItemStack> ICONS = new ArrayList<ItemStack>();
    private static final Set<Integer> FAINT = new HashSet<Integer>();
    private static int pressed = -1;
    private static long since;

    private Boxes() {}

    static boolean owns(Object screen) {
        Class<?> c = screen == null ? null : screen.getClass();
        if (Windows.wants(screen)) {
            return false;
        }
        return c == SurvivalInventoryScreen.class || c == CreativeInventoryScreen.class
                || c == CraftingTableScreen.class || c == ChestScreen.class || c == DispenserScreen.class
                || c == HopperScreen.class || c == FurnaceScreen.class || c == BrewingStandScreen.class
                || c == EnchantingScreen.class || c == AnvilScreen.class || c == BeaconScreen.class
                || c == VillagerTradingScreen.class || c == HorseScreen.class;
    }

    static void opened() {
        Recipes.opened();
        pressed = -1;
        took = false;
    }

    // ---------- What the theme hears ----------

    private static JsonObject slot(List<Slot> all, int i) {
        JsonObject one = new JsonObject();
        one.addProperty("id", i);
        one.addProperty("full", all.get(i).hasStack());
        return one;
    }

    private static JsonArray slots(List<Slot> all, int from, int to) {
        JsonArray list = new JsonArray();
        for (int i = from; i < to; i++) {
            list.add(slot(all, i));
        }
        return list;
    }

    private static int icon(ItemStack stack) {
        return icon(stack, false);
    }

    /** `faint` for something that isn't there. */
    static int icon(ItemStack stack, boolean faint) {
        ICONS.add(stack);
        if (faint) {
            FAINT.add(ICONS.size() - 1);
        }
        return ICONS.size() - 1;
    }

    static boolean faint(int icon) {
        return FAINT.contains(icon);
    }

    static ItemStack icon(int which) {
        return which >= 0 && which < ICONS.size() ? ICONS.get(which) : null;
    }

    /** What a picture stands for, when that isn't the item itself. */
    static String tabName(Screen screen, int icon) {
        return screen instanceof CreativeInventoryScreen && icon < ItemGroup.itemGroups.length
                ? I18n.translate(ItemGroup.itemGroups[icon].getTranslationKey()) : null;
    }

    private static String name(ItemStack stack) {
        return Formatting.strip(stack.getCustomName());
    }

    private static String clock(int ticks) {
        int seconds = (ticks + 19) / 20;
        return seconds >= 60 ? seconds / 60 + " min" + (seconds % 60 == 0 ? "" : " " + seconds % 60 + " s")
                : seconds + " s";
    }

    static JsonObject tell(MinecraftClient client, HandledScreen screen) {
        ICONS.clear();
        FAINT.clear();
        first = 0;
        lay(screen);
        List<Slot> all = screen.screenHandler.slots;
        PlayerEntity player = client.player;
        JsonObject view = new JsonObject();
        view.addProperty("title", "");
        view.addProperty("levels", player.experienceLevel);
        // Only there may one click move several things.
        view.addProperty("own", client.isIntegratedServerRunning());
        view.addProperty("said", Recipes.said());
        int own = all.size() - 36;
        if (screen instanceof CreativeInventoryScreen) {
            creative((CreativeInventoryScreen) screen, view);
            effects(player, view);
            return view;
        }
        view.add("bag", slots(all, own, own + 27));
        view.add("hot", slots(all, own + 27, own + 36));
        if (screen instanceof SurvivalInventoryScreen) {
            view.addProperty("kind", "inventory");
            view.addProperty("guard", player.inventory.getArmorProtectionValue());
            view.add("wear", slots(all, 5, 9));
            view.add("craft", slots(all, 1, 5));
            view.add("result", slot(all, 0));
            effects(player, view);
        } else if (screen instanceof CraftingTableScreen) {
            view.addProperty("kind", "crafting");
            view.addProperty("title", I18n.translate("container.crafting"));
            view.add("craft", slots(all, 1, 10));
            view.add("result", slot(all, 0));
            Recipes.crafting(all, view);
        } else if (screen instanceof EnchantingScreen) {
            enchanting(player, (EnchantingScreenHandler) screen.screenHandler, all, view);
        } else if (screen instanceof AnvilScreen) {
            anvil(player, (AnvilScreen) screen, all, view);
        } else if (screen instanceof VillagerTradingScreen) {
            trading(player, (VillagerTradingScreen) screen, all, view);
        } else if (screen instanceof HorseScreen) {
            horse((HorseScreen) screen, all, view);
            view.addProperty("sorts", client.isIntegratedServerRunning() && all.size() > 38);
        } else {
            Inventory inside = all.get(0).inventory;
            view.addProperty("title", Formatting.strip(inside.getName().asUnformattedString()));
            view.add("slots", slots(all, 0, own));
            if (screen instanceof FurnaceScreen) {
                furnace(inside, all, view);
            } else if (screen instanceof BrewingStandScreen) {
                int left = inside.getProperty(0);
                view.addProperty("kind", "brewing");
                view.addProperty("at", left > 0 ? 1 - left / 400f : 0);
                view.addProperty("left", left > 0 ? clock(left) : "");
                Recipes.brewing(inside, all, view);
            } else if (screen instanceof BeaconScreen) {
                beacon(inside, view);
            } else {
                view.addProperty("kind", screen instanceof DispenserScreen ? "dispenser"
                        : screen instanceof HopperScreen ? "hopper" : "chest");
                view.addProperty("sorts", client.isIntegratedServerRunning());
                if (screen instanceof ChestScreen && Hypixel.here) {
                    view.add("menu", Hypixel.menu(client, inside));
                }
            }
        }
        return view;
    }

    static String name(StatusEffectInstance effect) {
        int level = effect.getAmplifier();
        return I18n.translate(effect.getTranslationKey())
                + (level > 0 && level < 4 ? " " + new String[] {"II", "III", "IV"}[level - 1] : "");
    }

    private static void effects(PlayerEntity player, JsonObject view) {
        JsonArray list = new JsonArray();
        for (Object each : player.getStatusEffectInstances()) {
            StatusEffectInstance effect = (StatusEffectInstance) each;
            JsonObject one = new JsonObject();
            one.addProperty("id", effect.getEffectId());
            one.addProperty("name", name(effect));
            one.addProperty("left", StatusEffect.getFormattedDuration(effect));
            list.add(one);
        }
        view.add("effects", list);
    }

    private static void furnace(Inventory inside, List<Slot> all, JsonObject view) {
        int burning = inside.getProperty(0);
        int fuel = Math.max(1, inside.getProperty(1) == 0 ? 200 : inside.getProperty(1));
        int done = inside.getProperty(2);
        int needed = inside.getProperty(3);
        view.addProperty("kind", "furnace");
        view.addProperty("burn", Math.min(1, burning / (float) fuel));
        view.addProperty("at", needed > 0 ? done / (float) needed : 0);
        ItemStack in = all.get(0).getStack();
        view.addProperty("left", in != null && done > 0 && needed > 0
                ? clock(needed - done + (in.count - 1) * needed) : "");
        Recipes.furnace(inside, view);
    }

    private static void enchanting(PlayerEntity player, EnchantingScreenHandler handler, List<Slot> all,
            JsonObject view) {
        view.addProperty("kind", "enchanting");
        view.addProperty("title", I18n.translate("container.enchant"));
        view.add("item", slot(all, 0));
        view.add("lapis", slot(all, 1));
        boolean free = player.abilities.creativeMode;
        int lapis = handler.getLapisCount();
        JsonArray offers = new JsonArray();
        for (int i = 0; i < 3; i++) {
            int level = handler.enchantmentId[i];
            int hint = handler.enchantmentLevel[i];
            if (level <= 0) {
                continue;
            }
            Enchantment known = hint < 0 ? null : Enchantment.byRawId(hint & 255);
            int cost = i + 1;
            String why = free ? "" : player.experienceLevel < level ? "You need level " + level
                    : lapis < cost ? "You need " + cost + " lapis lazuli" : "";
            JsonObject one = new JsonObject();
            one.addProperty("id", i);
            one.addProperty("name", known == null ? "Unknown enchantment"
                    : known.getTranslatedName((hint & 65280) >> 8));
            one.addProperty("note", !why.isEmpty() ? why : "Possibly more");
            one.addProperty("open", why.isEmpty());
            one.addProperty("cost", cost);
            one.addProperty("level", level);
            one.addProperty("icon", icon(new ItemStack(Items.DYE, cost, 4), !why.isEmpty()));
            offers.add(one);
        }
        view.add("offers", offers);
        ItemStack in = all.get(0).getStack();
        view.addProperty("note", in == null ? "Put in an item and lapis lazuli."
                : in.hasEnchantments() || in.getItem() == Items.ENCHANTED_BOOK ? "This item is already enchanted."
                : !in.isEnchantable() ? "This item can't be enchanted." : "");
        view.addProperty("full", all.get(0).hasStack());
    }

    private static void anvil(PlayerEntity player, AnvilScreen screen, List<Slot> all, JsonObject view) {
        int cost = ((AnvilScreenHandler) screen.screenHandler).repairCost;
        boolean costly = cost >= 40 && !player.abilities.creativeMode;
        view.addProperty("kind", "anvil");
        view.addProperty("title", I18n.translate("container.repair"));
        view.add("slots", slots(all, 0, 2));
        view.add("result", slot(all, 2));
        view.addProperty("full", all.get(0).hasStack());
        view.addProperty("cost", cost);
        view.addProperty("costly", costly);
        view.addProperty("open", all.get(2).hasStack() && all.get(2).canTakeItems(player));
        ItemStack in = all.get(0).getStack();
        boolean short_of = cost > player.experienceLevel && !player.abilities.creativeMode;
        boolean nothing = in != null && cost == 0;
        view.addProperty("note", in == null ? "" : costly ? "Too expensive. An anvil takes 39 levels at most."
                : nothing && all.get(1).hasStack() ? "These two don't go together."
                : nothing ? "Type a new name, or add the same item, its material or an enchanted book."
                : "Costs " + cost + (cost == 1 ? " level" : " levels"));
        view.addProperty("warn", costly || nothing && all.get(1).hasStack() || short_of);
        if (in != named) {
            // A new item starts with the name it has, like in the game's own field.
            named = in;
            Views.set("named", in == null ? "" : in.getCustomName());
        }
    }

    private static ItemStack named;

    private static void beacon(Inventory inside, JsonObject view) {
        int levels = inside.getProperty(0);
        int first = inside.getProperty(1);
        int second = inside.getProperty(2);
        view.addProperty("kind", "beacon");
        view.addProperty("levels", levels);
        JsonArray powers = new JsonArray();
        for (int tier = 0; tier < 3; tier++) {
            for (StatusEffect effect : BeaconBlockEntity.EFFECTS[tier]) {
                JsonObject one = new JsonObject();
                one.addProperty("id", effect.id);
                one.addProperty("name", I18n.translate(effect.getTranslationKey()));
                one.addProperty("on", effect.id == first);
                one.addProperty("open", tier < levels);
                one.addProperty("tier", tier + 1);
                powers.add(one);
            }
        }
        view.add("powers", powers);
        JsonArray more = new JsonArray();
        for (int i = 0; i < 2; i++) {
            StatusEffect effect = i == 0 ? BeaconBlockEntity.EFFECTS[3][0]
                    : first > 0 ? StatusEffect.STATUS_EFFECTS[first] : null;
            if (effect != null) {
                JsonObject one = new JsonObject();
                one.addProperty("id", effect.id);
                one.addProperty("name", I18n.translate(effect.getTranslationKey()) + (i == 0 ? "" : " II"));
                one.addProperty("on", levels >= 4 && effect.id == second);
                one.addProperty("open", levels >= 4 && first > 0);
                more.add(one);
            }
        }
        view.add("more", more);
        view.addProperty("note", levels < 1 ? "Build a pyramid below the beacon to give it power."
                : first <= 0 ? "Choose a power."
                : I18n.translate(StatusEffect.STATUS_EFFECTS[first].getTranslationKey())
                        + (levels < 4 || second <= 0 ? "" : second == first ? " II"
                        : " and " + I18n.translate(StatusEffect.STATUS_EFFECTS[second].getTranslationKey()))
                        + " within " + (levels * 10 + 10) + " blocks");
        view.addProperty("open", inside.getInvStack(0) != null && first > 0);
    }

    private static JsonObject goods(ItemStack stack, boolean faint) {
        JsonObject one = new JsonObject();
        one.addProperty("icon", icon(stack, faint));
        one.addProperty("name", name(stack));
        one.addProperty("count", stack.count);
        return one;
    }

    /** What an enchanted book is about. */
    private static String enchantment(ItemStack stack) {
        if (stack.getItem() == Items.ENCHANTED_BOOK) {
            for (java.util.Map.Entry<Integer, Integer> one : EnchantmentHelper.get(stack).entrySet()) {
                Enchantment known = Enchantment.byRawId(one.getKey());
                if (known != null) {
                    return known.getTranslatedName(one.getValue());
                }
            }
        }
        return null;
    }

    private static boolean same(ItemStack a, ItemStack b) {
        return a != null && b != null && a.getItem() == b.getItem() && a.getData() == b.getData();
    }

    /** How many of something lie in the trade and in the inventory. */
    private static int has(List<Slot> all, ItemStack cost) {
        int count = 0;
        for (int i = 0; i < all.size(); i++) {
            count += i != 2 && same(cost, all.get(i).getStack()) ? all.get(i).getStack().count : 0;
        }
        return count;
    }

    /** Bring back what lies in the trade, then put in as much as fits of what this one costs. */
    private static void pay(MinecraftClient client, HandledScreen screen, TradeOffer offer) {
        List<Slot> all = screen.screenHandler.slots;
        if (client.player.inventory.getCursorStack() != null) {
            return;
        }
        ItemStack[] costs = {offer.getFirstStack(), offer.getSecondStack()};
        for (int to = 0; to < 2; to++) {
            if (all.get(to).hasStack() && !same(costs[to], all.get(to).getStack())) {
                click(client, screen, to, 1);
            }
        }
        for (ItemStack cost : costs) {
            if (cost != null && has(all, cost) < cost.count) {
                return;
            }
        }
        for (int to = 0; to < 2; to++) {
            for (int from = 3; from < all.size(); from++) {
                ItemStack there = all.get(to).getStack();
                if (same(costs[to], all.get(from).getStack())
                        && (there == null || fitting(there, all.get(from).getStack()) && there.count < there.getMaxCount())) {
                    move(client, screen, from, to);
                }
            }
        }
    }

    private static void trading(PlayerEntity player, VillagerTradingScreen screen, List<Slot> all, JsonObject view) {
        Trader trader = screen.getTrader();
        Text title = trader.getName();
        view.addProperty("kind", "trading");
        view.addProperty("title", title == null ? "" : Formatting.strip(title.asUnformattedString()));
        view.add("slots", slots(all, 0, 2));
        view.add("result", slot(all, 2));
        int page = Reach.<Integer>get(screen, VillagerTradingScreen.class, "z");
        JsonArray offers = new JsonArray();
        TraderOfferList list = trader.getOffers(player);
        for (int i = 0; list != null && i < list.size(); i++) {
            TradeOffer offer = list.get(i);
            JsonObject one = new JsonObject();
            one.addProperty("id", i);
            one.addProperty("on", i == page);
            one.addProperty("open", !offer.isDisabled());
            ItemStack[] costs = {offer.getFirstStack(), offer.getSecondStack()};
            int left = Math.max(0, offer.getMaxUses() - offer.getUses());
            int enough = left;
            int within = left;
            String note = "Sold out";
            for (int c = 1; c >= 0; c--) {
                if (costs[c] != null) {
                    int has = has(all, costs[c]);
                    int put = has(all.subList(0, 2), costs[c]);
                    enough = Math.min(enough, has / costs[c].count);
                    within = Math.min(within, put / costs[c].count);
                    if (has < costs[c].count && left > 0) {
                        note = "You have " + has + " of " + costs[c].count;
                    }
                }
            }
            boolean faint = enough == 0;
            one.addProperty("enough", !faint);
            one.addProperty("note", faint ? note : "Enough for " + enough);
            one.add("first", goods(costs[0], faint));
            if (offer.hasSecondStack()) {
                one.add("second", goods(costs[1], faint));
            }
            one.add("result", goods(offer.getResult(), faint));
            String gives = enchantment(offer.getResult());
            one.addProperty("name", gives == null ? name(offer.getResult()) : gives);
            if (i == page) {
                view.addProperty("note", left == 0 ? "Sold out. Other trades can open it again."
                        : within > 0 ? "Take it. " + left + " more until it is sold out."
                        : enough > 0 ? "Put in what it costs" + (MinecraftClient.getInstance().isIntegratedServerRunning()
                                ? ", or choose it again." : ".")
                        : "You don't have enough for this.");
            }
            offers.add(one);
        }
        view.add("offers", offers);
        view.addProperty("page", page);
    }

    private static void horse(HorseScreen screen, List<Slot> all, JsonObject view) {
        HorseBaseEntity horse = Reach.get(screen, HorseScreen.class, "x");
        view.addProperty("kind", "horse");
        view.addProperty("title", Formatting.strip(horse.getName().asUnformattedString()));
        view.add("saddle", slot(all, 0));
        if (horse.drawHoverEffect()) {
            view.add("armor", slot(all, 1));
        }
        view.add("slots", slots(all, 2, all.size() - 36));
        JsonArray facts = new JsonArray();
        double health = horse.getMaxHealth();
        double speed = horse.initializeAttribute(EntityAttributes.GENERIC_MOVEMENT_SPEED).getValue();
        double jump = horse.getJumpStrength();
        // Bred horses reach at most 30 health, 0.3375 speed and 1 jump strength.
        Object[][] each = {{"Health", (horse.getHealth() + 0.5) / 30, Math.round(horse.getHealth()) + " of " + Math.round(health)},
            {"Speed", speed / 0.3375, String.format("%.1f blocks a second", speed * 43.17)},
            {"Jump", jump, String.format("%.1f blocks",
                    -0.1817584952 * jump * jump * jump + 3.689713992 * jump * jump + 2.128599134 * jump - 0.343930367)}};
        for (Object[] fact : each) {
            JsonObject one = new JsonObject();
            one.addProperty("name", (String) fact[0]);
            one.addProperty("at", Math.max(0, Math.min(1, ((Number) fact[1]).floatValue())));
            one.addProperty("value", (String) fact[2]);
            facts.add(one);
        }
        view.add("facts", facts);
    }

    // The game's screen stays on its page with the player's own items, where every
    // slot works as always. The items to choose from are a list beside it.
    private static final List<ItemStack> goods = new ArrayList<ItemStack>();
    private static ItemGroup shown = ItemGroup.BUILDING_BLOCKS;
    private static String words = "";
    private static CreativeInventoryScreen filled;
    /** The first of the pictures that belongs to an item of the list. */
    private static int first;
    /** Whether the last click took something from the list, until it is let go. */
    private static boolean took;

    private static void tab(CreativeInventoryScreen screen, ItemGroup to) {
        Reach.call(screen, CreativeInventoryScreen.class, "b", new Class<?>[] {ItemGroup.class}, to);
    }

    /** Let the game fill its list, and keep it when its own items are back. */
    private static void fill(CreativeInventoryScreen screen) {
        tab(screen, shown);
        if (shown == ItemGroup.SEARCH) {
            Reach.<TextFieldWidget>get(screen, CreativeInventoryScreen.class, "A").setText(words);
            Reach.call(screen, CreativeInventoryScreen.class, "h", new Class<?>[0]);
        }
        goods.clear();
        goods.addAll(Reach.<List<ItemStack>>get(screen.screenHandler, screen.screenHandler.getClass(), "a"));
        tab(screen, ItemGroup.INVENTORY);
        lay(screen);
        filled = screen;
    }

    private static void creative(CreativeInventoryScreen screen, JsonObject view) {
        if (filled != screen) {
            if (shown == ItemGroup.SEARCH) {
                shown = ItemGroup.BUILDING_BLOCKS;
            }
            words = "";
            fill(screen);
        }
        List<Slot> all = screen.screenHandler.slots;
        view.addProperty("kind", "creative");
        view.addProperty("title", I18n.translate(shown.getTranslationKey()));
        view.addProperty("searching", shown == ItemGroup.SEARCH);
        JsonArray tabs = new JsonArray();
        for (ItemGroup group : ItemGroup.itemGroups) {
            int icon = icon(group.getIcon());
            if (group != ItemGroup.INVENTORY) {
                JsonObject one = new JsonObject();
                one.addProperty("id", group.getIndex());
                one.addProperty("name", I18n.translate(group.getTranslationKey()));
                one.addProperty("icon", icon);
                one.addProperty("on", group == shown);
                one.addProperty("search", group == ItemGroup.SEARCH);
                tabs.add(one);
            }
        }
        view.add("tabs", tabs);
        first = ICONS.size();
        JsonArray list = new JsonArray();
        for (ItemStack stack : goods) {
            JsonObject one = new JsonObject();
            one.addProperty("id", icon(stack));
            list.add(one);
        }
        view.add("goods", list);
        view.addProperty("guard", MinecraftClient.getInstance().player.inventory.getArmorProtectionValue());
        view.add("wear", slots(all, 5, 9));
        view.add("bag", slots(all, 9, 36));
        view.add("hot", slots(all, 36, 45));
        view.add("bin", slot(all, 45));
    }

    /** Whether a picture is one of the items to choose from. */
    static boolean listed(int icon) {
        return first > 0 && icon >= first;
    }

    private static ItemStack good(HandledScreen screen, int x, int y) {
        int icon = screen instanceof CreativeInventoryScreen ? Views.over(Views.ICON, x, y) : -1;
        return listed(icon) ? icon(icon) : null;
    }

    /** Take an item from the list with the game's own rules for its pages of items. */
    private static void take(HandledScreen screen, ItemStack stack, int button, int action) {
        Class<?> in = CreativeInventoryScreen.class;
        Inventory own = Reach.get(null, in, "v");
        ItemStack before = own.getInvStack(0);
        own.setInvStack(0, stack);
        Reach.set(null, in, "w", ItemGroup.BUILDING_BLOCKS.getIndex());
        try {
            Reach.call(screen, HandledScreen.class, "a", CLICK, new Slot(own, 0, 0, 0), 0, button, action);
        } finally {
            Reach.set(null, in, "w", ItemGroup.INVENTORY.getIndex());
            own.setInvStack(0, before);
        }
    }

    // ---------- Clicks and keys ----------

    /** Give each slot a place of its own that no other part of the screen uses. */
    private static void lay(HandledScreen screen) {
        Class<?> in = HandledScreen.class;
        Reach.set(screen, in, "i", 0);
        Reach.set(screen, in, "r", 0);
        Reach.set(screen, in, "f", WIDE);
        Reach.set(screen, in, "g", WIDE);
        List<Slot> all = screen.screenHandler.slots;
        for (int i = 0; i < all.size(); i++) {
            all.get(i).x = AWAY + i % 40 * STEP;
            all.get(i).y = AWAY + i / 40 * STEP;
        }
    }

    /** The slot below a point in the window's pixels. */
    static Slot at(HandledScreen screen, int x, int y) {
        int i = Views.over(Views.SLOT, x, y);
        i = i < 0 ? Views.over(Views.PRESS, x, y) : i;
        List<Slot> all = screen.screenHandler.slots;
        return i >= 0 && i < all.size() ? all.get(i) : null;
    }

    /** On a server's page each click can buy something, so only real ones count there. */
    private static boolean paged(int x, int y) {
        return Views.over(Views.PRESS, x, y) >= 0;
    }

    static void mouse(HandledScreen screen, int x, int y, int button, boolean down) {
        lay(screen);
        Slot slot = at(screen, x, y);
        int[] to = slot != null ? new int[] {slot.x + 8, slot.y + 8}
                : Views.over(Views.WINDOW, x, y) >= 0 ? new int[] {AWAY / 2, AWAY / 2}
                : new int[] {OUTSIDE, OUTSIDE};
        Reach.set(screen, HandledScreen.class, "u", slot);
        ItemStack good = button >= 0 && slot == null ? good(screen, x, y) : null;
        if (good != null && down) {
            took = true;
            int pick = MinecraftClient.getInstance().options.pickItemKey.getCode() + 100;
            take(screen, good, button, button == pick ? 3 : shift() ? 1 : 0);
            return;
        }
        if (button >= 0) {
            if (sweep == DROP && !down) {
                // Everything is already where it belongs.
                sweep = 0;
                pressed = -1;
                return;
            }
            sweep = 0;
        } else if (sweep != 0 && slot != swept) {
            sweep(screen, slot);
        }
        if (took && button >= 0) {
            took = down;
            if (!down) {
                return;
            }
        }
        if (button >= 0 && down) {
            pressed = button;
            since = MinecraftClient.getTime();
            if (button == 0 && pretend && paged(x, y) && slot != null) {
                // The game looks at the real key.
                press(screen, slot, 0, 1);
                return;
            }
            if (button == 0 && slot != null && slot.hasStack() && carried() == null && Plugins.on(quick) && !paged(x, y)
                    && !MinecraftClient.getInstance().options.touchscreen) {
                sweep = shift() ? MOVE : GATHER;
                swept = slot;
                if (pretend) {
                    // The game looks at the real key.
                    press(screen, slot, 0, 1);
                    return;
                }
            }
            if (button == 1 && slot != null && Plugins.on(quick) && !paged(x, y) && takes(slot, carried())
                    && !(screen instanceof CreativeInventoryScreen)
                    && !MinecraftClient.getInstance().options.touchscreen) {
                sweep = DROP;
                sweep(screen, slot);
                return;
            }
            Reach.call(screen, Screen.class, "a", POINT, to[0], to[1], button);
        } else if (button >= 0) {
            pressed = -1;
            Reach.call(screen, Screen.class, "b", POINT, to[0], to[1], button);
        } else if (pressed >= 0) {
            Reach.call(screen, Screen.class, "a", new Class<?>[] {int.class, int.class, int.class, long.class},
                    to[0], to[1], pressed, MinecraftClient.getTime() - since);
        }
    }

    // Holding the button and passing over slots, and the wheel

    static int quick;
    private static final int MOVE = 1;
    private static final int GATHER = 2;
    /** One item for each slot, and one more each time the pointer comes back to it. */
    private static final int DROP = 3;
    /** What the slots do that the pointer passes. */
    private static int sweep;
    private static Slot swept;
    /** The self-running test holds Shift. */
    static boolean pretend;

    private static boolean shift() {
        return pretend || Screen.hasShiftDown();
    }

    private static ItemStack carried() {
        return MinecraftClient.getInstance().player.inventory.getCursorStack();
    }

    private static void press(HandledScreen screen, Slot slot, int button, int action) {
        Reach.call(screen, HandledScreen.class, "a", CLICK, slot, slot.id, button, action);
    }

    /** Whether one of these can go into the slot. */
    private static boolean takes(Slot slot, ItemStack held) {
        ItemStack there = slot.getStack();
        return held != null && slot.canInsert(held) && (there == null
                || fitting(held, there) && there.count < Math.min(there.getMaxCount(), slot.getMaxStackAmount()));
    }

    private static void sweep(HandledScreen screen, Slot slot) {
        swept = slot;
        if (sweep == DROP) {
            if (slot != null && takes(slot, carried())) {
                press(screen, slot, 1, 0);
            }
            return;
        }
        if (slot == null || paged(Views.mouseX, Views.mouseY) || !slot.hasStack() || !slot.canTakeItems(MinecraftClient.getInstance().player)) {
            return;
        }
        ItemStack held = carried();
        if (sweep == MOVE && held == null) {
            press(screen, slot, 0, 1);
        } else if (sweep == GATHER && fitting(held, slot.getStack()) && slot.canInsert(held)
                && held.count + slot.getStack().count <= held.getMaxCount()) {
            // Everything goes into the slot and then back into the hand.
            press(screen, slot, 0, 0);
            press(screen, slot, 0, 0);
        }
    }

    /** The two parts of a screen that items go between, or 0. */
    private static int part(HandledScreen screen, int i) {
        if (screen instanceof SurvivalInventoryScreen) {
            return i < 9 || i > 44 ? 0 : i < 36 ? 1 : 2;
        }
        return i < screen.screenHandler.slots.size() - 36 ? 1 : 2;
    }

    /** One step of the wheel over a slot: down gives one item to the other part, and up takes one from there. */
    static void wheel(HandledScreen screen, int x, int y, boolean gives) {
        Slot slot = at(screen, x, y);
        if (slot == null || paged(x, y) || !slot.hasStack() || carried() != null || !Plugins.on(quick)
                || screen instanceof CreativeInventoryScreen) {
            return;
        }
        List<Slot> all = screen.screenHandler.slots;
        ItemStack stack = slot.getStack();
        int here = part(screen, all.indexOf(slot));
        Slot other = null;
        for (int i = 0; i < all.size(); i++) {
            Slot one = all.get(i);
            ItemStack there = one.getStack();
            boolean fits = fitting(stack, there);
            if (here == 0 || part(screen, i) != 3 - here || !one.canInsert(stack)) {
                continue;
            }
            if (fits && (!gives || there.count < Math.min(there.getMaxCount(), one.getMaxStackAmount()))) {
                other = one;
                break;
            }
            if (gives && there == null && other == null) {
                other = one;
            }
        }
        Slot from = gives ? slot : other;
        Slot to = gives ? other : slot;
        if (other == null || !from.canTakeItems(MinecraftClient.getInstance().player) || !slot.canInsert(stack)
                || to.hasStack() && to.getStack().count >= to.getStack().getMaxCount()) {
            return;
        }
        press(screen, from, 0, 0);
        press(screen, to, 1, 0);
        if (carried() != null) {
            press(screen, from, 0, 0);
        }
    }

    /** The same keys as in the game's own screens. Answers whether it was one of them. */
    static boolean key(MinecraftClient client, final HandledScreen screen, int code) {
        if (code == client.options.inventoryKey.getCode()) {
            Views.close();
            return true;
        }
        if (screen instanceof CreativeInventoryScreen && code == client.options.chatKey.getCode()) {
            find((CreativeInventoryScreen) screen, null);
            return true;
        }
        ItemStack good = good(screen, Views.mouseX, Views.mouseY);
        if (good != null) {
            for (int i = 0; i < 9; i++) {
                if (code == client.options.hotbarKeys[i].getCode()) {
                    take(screen, good, i, 2);
                    return true;
                }
            }
            if (code == client.options.pickItemKey.getCode() || code == client.options.dropKey.getCode()) {
                take(screen, good, Screen.hasControlDown() ? 1 : 0, code == client.options.dropKey.getCode() ? 4 : 3);
                return true;
            }
        }
        Slot slot = Reach.get(screen, HandledScreen.class, "u");
        if (Reach.<Boolean>call(screen, HandledScreen.class, "b", new Class<?>[] {int.class}, code)) {
            return true;
        }
        if (slot != null && slot.hasStack()) {
            if (code == client.options.pickItemKey.getCode()) {
                Reach.call(screen, HandledScreen.class, "a", CLICK, slot, slot.id, 0, 3);
                return true;
            }
            if (code == client.options.dropKey.getCode()) {
                Reach.call(screen, HandledScreen.class, "a", CLICK, slot, slot.id, Screen.hasControlDown() ? 1 : 0, 4);
                return true;
            }
        }
        return false;
    }

    /** Search all items. Without words, only put the cursor there. */
    private static void find(CreativeInventoryScreen screen, String said) {
        words = said == null ? "" : said;
        shown = ItemGroup.SEARCH;
        fill(screen);
        if (said == null) {
            Views.set("find", "");
            Views.set("finding", true);
        }
    }

    /** The same click as with the mouse, or with Shift when `action` is 1. */
    static void click(MinecraftClient client, HandledScreen screen, int slot, int action) {
        client.interactionManager.clickSlot(screen.screenHandler.syncId, slot, 0, action, client.player);
    }

    /** Move what lies in one slot to another. What was there, or didn't fit, comes back. */
    private static void move(MinecraftClient client, HandledScreen screen, int from, int to) {
        click(client, screen, from, 0);
        click(client, screen, to, 0);
        if (client.player.inventory.getCursorStack() != null) {
            click(client, screen, from, 0);
        }
    }

    private static boolean fitting(ItemStack a, ItemStack b) {
        return a != null && b != null && a.isStackable() && a.getItem() == b.getItem() && a.getData() == b.getData()
                && ItemStack.equalsIgnoreDamage(a, b);
    }

    private static int order(ItemStack a, ItemStack b) {
        int by = name(a).compareToIgnoreCase(name(b));
        by = by != 0 ? by : net.minecraft.item.Item.getRawId(a.getItem()) - net.minecraft.item.Item.getRawId(b.getItem());
        by = by != 0 ? by : a.getData() - b.getData();
        return by != 0 ? by : b.count - a.count;
    }

    /** Join stacks and put them in the order of their names, all with clicks of the game's own. */
    private static void sort(MinecraftClient client, HandledScreen screen, int start) {
        List<Slot> all = screen.screenHandler.slots;
        int own = all.size() - 36;
        for (int to = start; to < own; to++) {
            for (int from = to + 1; from < own; from++) {
                ItemStack there = all.get(to).getStack();
                if (fitting(there, all.get(from).getStack()) && there.count < there.getMaxCount()) {
                    move(client, screen, from, to);
                }
            }
        }
        for (int to = start; to < own; to++) {
            int best = to;
            for (int i = to + 1; i < own; i++) {
                ItemStack one = all.get(i).getStack();
                ItemStack now = all.get(best).getStack();
                if (one != null && (now == null || order(one, now) < 0)) {
                    best = i;
                }
            }
            if (best != to) {
                move(client, screen, best, to);
            }
        }
    }

    private static void send(MinecraftClient client, String channel, PacketByteBuf with) {
        client.getNetworkHandler().sendPacket(new CustomPayloadC2SPacket(channel, with));
    }

    private static PacketByteBuf letter() {
        return new PacketByteBuf(io.netty.buffer.Unpooled.buffer());
    }

    /** Whether what is in it can be put in order or taken at once. */
    static boolean sorts(MinecraftClient client, Screen screen) {
        return client.isIntegratedServerRunning() && (screen instanceof ChestScreen || screen instanceof DispenserScreen
                || screen instanceof HopperScreen || screen instanceof HorseScreen && ((HandledScreen) screen).screenHandler.slots.size() > 38)
                && client.player.inventory.getCursorStack() == null;
    }

    /** A button of the theme. */
    static void press(MinecraftClient client, HandledScreen screen, String what, int which) {
        if (what.equals("tab") && screen instanceof CreativeInventoryScreen && which < ItemGroup.itemGroups.length) {
            if (ItemGroup.itemGroups[which] == ItemGroup.SEARCH) {
                find((CreativeInventoryScreen) screen, null);
            } else {
                shown = ItemGroup.itemGroups[which];
                fill((CreativeInventoryScreen) screen);
                Views.set("find", "");
            }
        } else if ((what.equals("sort") || what.equals("all")) && sorts(client, screen)) {
            // What an animal wears stays on it.
            int start = screen instanceof HorseScreen ? 2 : 0;
            if (what.equals("sort")) {
                sort(client, screen, start);
            } else {
                for (int i = start; i < screen.screenHandler.slots.size() - 36; i++) {
                    if (screen.screenHandler.slots.get(i).hasStack()) {
                        click(client, screen, i, 1);
                        if (screen.screenHandler.slots.get(i).hasStack()) {
                            Recipes.say("Your inventory is full. The rest stays here.");
                        }
                    }
                }
            }
        } else if (what.equals("lay") && screen instanceof CraftingTableScreen && client.isIntegratedServerRunning()) {
            Recipes.lay(client, screen, which);
        } else if (what.equals("steep") && screen instanceof BrewingStandScreen && client.isIntegratedServerRunning()) {
            Recipes.steep(client, screen, which);
        } else if (what.equals("offer") && screen instanceof EnchantingScreen) {
            // The game checks the price again here and on the server.
            if (which < 3 && ((EnchantingScreenHandler) screen.screenHandler).onButtonClick(client.player, which)) {
                client.interactionManager.clickButton(screen.screenHandler.syncId, which);
            }
        } else if (what.equals("offer") && screen instanceof VillagerTradingScreen) {
            TraderOfferList offers = ((VillagerTradingScreen) screen).getTrader().getOffers(client.player);
            if (offers != null && which < offers.size()) {
                Reach.set(screen, VillagerTradingScreen.class, "z", which);
                ((VillagerScreenHandler) screen.screenHandler).setRecipeIndex(which);
                PacketByteBuf letter = letter();
                letter.writeInt(which);
                send(client, "MC|TrSel", letter);
                if (client.isIntegratedServerRunning()) {
                    pay(client, screen, offers.get(which));
                }
            }
        } else if (screen instanceof BeaconScreen) {
            Inventory inside = screen.screenHandler.slots.get(0).inventory;
            if (what.equals("power")) {
                inside.setProperty(1, which);
                // Regeneration stays chosen beside another power.
                if (inside.getProperty(2) != StatusEffect.REGENERATION.id) {
                    inside.setProperty(2, which);
                }
            } else if (what.equals("more")) {
                inside.setProperty(2, which);
            } else if (what.equals("start") && inside.getInvStack(0) != null && inside.getProperty(1) > 0) {
                PacketByteBuf letter = letter();
                letter.writeInt(inside.getProperty(1));
                letter.writeInt(inside.getProperty(2));
                send(client, "MC|Beacon", letter);
                Views.close();
            }
        }
    }

    static void typed(HandledScreen screen, String field, String text) {
        if (field.equals("find") && screen instanceof CreativeInventoryScreen) {
            find((CreativeInventoryScreen) screen, text);
        } else if (field.equals("named") && screen instanceof AnvilScreen
                && screen.screenHandler.slots.get(0).hasStack()) {
            TextFieldWidget own = Reach.get(screen, AnvilScreen.class, "w");
            own.setText(text);
            Reach.call(screen, AnvilScreen.class, "a", new Class<?>[0]);
        }
    }

    // ---------- Pictures ----------

    /** Items fill most of a slot, in whole steps so that they stay sharp. */
    private static float fit(float wide) {
        return Math.max(1, Math.min(Math.round(wide * 0.85f / 16), (int) (wide - 2) / 16));
    }

    /** Draw one slot's contents the way the game's own screen does. */
    static void slot(HandledScreen screen, int which, float wide, float high) {
        List<Slot> all = screen.screenHandler.slots;
        if (which < 0 || which >= all.size()) {
            return;
        }
        Slot slot = all.get(which);
        float size = fit(wide);
        GlStateManager.translate(Math.round((wide - 16 * size) / 2), Math.round((high - 16 * size) / 2), 0);
        GlStateManager.scale(size, size, 1);
        GlStateManager.translate(-slot.x, -slot.y, 0);
        Reach.call(screen, HandledScreen.class, "a", new Class<?>[] {Slot.class}, slot);
        ItemStack goes = slot.hasStack() ? null : example(screen, which);
        if (goes != null) {
            GlStateManager.translate(slot.x, slot.y, 0);
            MinecraftClient.getInstance().getItemRenderer().renderInGuiWithOverrides(goes, 0, 0);
            fade(0xb40c1016);
        }
    }

    /** What belongs into a slot that takes only some things. */
    private static ItemStack example(HandledScreen screen, int which) {
        return screen instanceof FurnaceScreen ? which == 1 ? new ItemStack(Items.COAL) : null
                : screen instanceof BrewingStandScreen ? which < 3 ? new ItemStack(Items.POTION)
                        : which == 3 ? new ItemStack(Items.NETHER_WART) : null
                : screen instanceof EnchantingScreen ? which == 1 ? new ItemStack(Items.DYE, 1, 4) : null
                : screen instanceof BeaconScreen ? which == 0 ? new ItemStack(Items.DIAMOND) : null
                : !(screen instanceof HorseScreen) ? null : which == 0 ? new ItemStack(Items.SADDLE)
                : which == 1 ? new ItemStack(Items.IRON_HORSE_ARMOR) : null;
    }

    /** Cover the item that was just drawn with a color, but nothing around it. */
    static void fade(int color) {
        GlStateManager.disableLighting();
        GlStateManager.enableDepthTest();
        GlStateManager.depthFunc(org.lwjgl.opengl.GL11.GL_GREATER);
        net.minecraft.client.gui.DrawableHelper.fill(0, 0, 16, 16, color);
        GlStateManager.depthFunc(org.lwjgl.opengl.GL11.GL_LEQUAL);
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.enableLighting();
    }

    /** The item that the pointer carries. `size` is how large one of its pixels is. */
    static boolean held(MinecraftClient client, HandledScreen screen, float x, float y, float size) {
        ItemStack stack = client.player.inventory.getCursorStack();
        if (stack == null) {
            return false;
        }
        String count = null;
        Set<?> over = Reach.get(screen, HandledScreen.class, "s");
        if (Reach.<Boolean>get(screen, HandledScreen.class, "t") && over.size() > 1) {
            stack = stack.copy();
            stack.count = Reach.<Integer>get(screen, HandledScreen.class, "I");
            count = stack.count == 0 ? Formatting.YELLOW + "0" : null;
        }
        GlStateManager.pushMatrix();
        GlStateManager.translate(x, y, 0);
        GlStateManager.scale(size, size, 1);
        GlStateManager.translate(-8, -8, 0);
        Reach.call(screen, HandledScreen.class, "a",
                new Class<?>[] {ItemStack.class, int.class, int.class, String.class}, stack, 0, 0, count);
        GlStateManager.popMatrix();
        return true;
    }

    /** The slot size decides how large the held item is. */
    static float size(float wide) {
        return fit(wide);
    }

    static HorseBaseEntity animal(HandledScreen screen) {
        return screen instanceof HorseScreen ? Reach.<HorseBaseEntity>get(screen, HorseScreen.class, "x") : null;
    }
}
