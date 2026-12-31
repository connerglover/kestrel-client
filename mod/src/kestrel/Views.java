package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import com.mojang.blaze3d.platform.GlStateManager;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.DrawableHelper;
import net.minecraft.client.gui.hud.ChatHud;
import net.minecraft.client.gui.screen.ChatScreen;
import net.minecraft.client.gui.screen.ConfirmChatLinkScreen;
import net.minecraft.client.gui.screen.ConfirmScreen;
import net.minecraft.client.gui.screen.ConnectScreen;
import net.minecraft.client.gui.screen.DisconnectedScreen;
import net.minecraft.client.gui.screen.DownloadingTerrainScreen;
import net.minecraft.client.gui.screen.ProgressScreen;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.network.ServerInfo;
import net.minecraft.client.gui.screen.SleepingChatScreen;
import net.minecraft.client.gui.screen.TitleScreen;
import net.minecraft.client.gui.screen.ingame.CommandBlockScreen;
import net.minecraft.client.gui.screen.ingame.HandledScreen;
import net.minecraft.client.gui.screen.ingame.SignEditScreen;
import net.minecraft.client.gui.screen.ingame.SurvivalInventoryScreen;
import net.minecraft.client.gui.widget.ButtonWidget;
import net.minecraft.client.gui.widget.TextFieldWidget;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.resource.language.I18n;
import net.minecraft.block.entity.SignBlockEntity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.inventory.slot.Slot;
import net.minecraft.item.ItemStack;
import net.minecraft.nbt.StringNbtReader;
import net.minecraft.network.packet.c2s.play.RequestCommandCompletionsC2SPacket;
import net.minecraft.text.HoverEvent;
import net.minecraft.text.LiteralText;
import net.minecraft.text.Text;
import net.minecraft.util.Formatting;
import org.lwjgl.input.Keyboard;

/**
 * What the game opens while someone plays: items, chat, signs and messages.
 * The game's own screen stays open and keeps its rules. Only its look and its
 * input come from Kestrel, as long as the theme has a look for them.
 */
final class Views {
    // What the theme leaves room for, by the number that Kestrel's library uses.
    static final int SLOT = 2;
    static final int ICON = 3;
    private static final int HEAD = 4;
    private static final int FIGURE = 5;
    static final int WINDOW = 7;
    /** A click there is a click on a slot. */
    static final int PRESS = 13;
    /** Pages for a server's menu count its slots from here, as the newer game does. */
    static final int PAGE = 300;

    /** Whether the theme in use has a look for these. */
    static boolean on;
    /** Whether the theme's text field takes the letters. */
    static boolean typing;
    /** Whether the player is changing the theme right now. */
    static boolean editing;
    static int mouseX;
    static int mouseY;

    private static Object open;
    private static String last = "";
    private static String lastTip = "";
    private static final List<float[]> PLACES = new ArrayList<float[]>();
    /** Among the keys: a click on a message. */
    private static final int CLICK = -1;
    private static final List<Integer> KEYS = new ArrayList<Integer>();

    private Views() {}

    static boolean owns(Object screen) {
        if (!on || !Hooks.ready || screen == null) {
            return false;
        }
        Class<?> c = screen.getClass();
        return Boxes.owns(screen) || Papers.owns(screen) || c == ChatScreen.class || c == SleepingChatScreen.class
                || c == SignEditScreen.class || c == CommandBlockScreen.class || c == ConfirmScreen.class
                || c == ConfirmChatLinkScreen.class || c == ConnectScreen.class || c == DisconnectedScreen.class
                || c == DownloadingTerrainScreen.class || c == ProgressScreen.class;
    }

    /** Put a value into one of the theme's own names, such as the text of a field. */
    static void set(String name, Object to) {
        if (!News.next.has("set")) {
            News.next.add("set", new JsonObject());
        }
        JsonObject all = News.next.getAsJsonObject("set");
        all.add(name, to instanceof Boolean ? new JsonPrimitive((Boolean) to) : new JsonPrimitive(String.valueOf(to)));
    }

    /** Leave the open screen, the way Escape does in the game. */
    static void close() {
        KEYS.add(Keyboard.KEY_ESCAPE);
    }

    // ---------- What the theme hears ----------

    static String text(Text text) {
        return text == null ? "" : text.asFormattedString();
    }

    private static final int[] COLORS = {0x5f6675, 0x6f8fff, 0x55c46a, 0x45b8b8, 0xe05a5a, 0xc070dd, 0xffb84d,
        0xb9bfcc, 0x8d95a5, 0x8a9bff, 0x7be08a, 0x7fe3e3, 0xff8585, 0xff9bf0, 0xffee7d, 0xffffff};

    /** The game's own. */
    private static final int[] CLASSIC = {0x000000, 0x0000aa, 0x00aa00, 0x00aaaa, 0xaa0000, 0xaa00aa, 0xffaa00,
        0xaaaaaa, 0x555555, 0x5555ff, 0x55ff55, 0x55ffff, 0xff5555, 0xff55ff, 0xffff55, 0xffffff};
    /** Letters of one width, for text that nobody can read. */
    private static final String MAGIC = "ABCDEFGHJKLMNOPQRSTUVWXYZabcdeghjmnopqrsuvwxyz0123456789";

    /** Lines of text with the game's color codes, as pieces of one color each. */
    static JsonArray spans(String text, int usual) {
        text = Names.hide(text);
        JsonArray list = new JsonArray();
        int color = usual;
        boolean bold = false;
        boolean struck = false;
        boolean under = false;
        boolean slanted = false;
        boolean magic = false;
        int[] colors = Parts.classic ? CLASSIC : COLORS;
        StringBuilder now = new StringBuilder();
        for (int i = 0; i <= text.length(); i++) {
            boolean code = i < text.length() - 1 && text.charAt(i) == '\u00a7';
            if (i == text.length() || code) {
                if (now.length() > 0) {
                    JsonObject one = new JsonObject();
                    one.addProperty("text", now.toString());
                    one.addProperty("color", String.format("#%06x", color));
                    one.addProperty("bold", bold);
                    one.addProperty("struck", struck);
                    if (under) {
                        one.addProperty("under", true);
                    }
                    if (slanted) {
                        one.addProperty("slanted", true);
                    }
                    list.add(one);
                    now.setLength(0);
                }
                if (i == text.length()) {
                    break;
                }
                char c = Character.toLowerCase(text.charAt(++i));
                int which = "0123456789abcdef".indexOf(c);
                if (which >= 0 || c == 'r') {
                    color = which < 0 ? usual : colors[which];
                    bold = struck = under = slanted = magic = false;
                } else {
                    bold |= c == 'l';
                    struck |= c == 'm';
                    under |= c == 'n';
                    slanted |= c == 'o';
                    magic |= c == 'k';
                }
            } else {
                char c = text.charAt(i);
                if (c > 126) {
                    // Servers put letters that the game has no picture for between others, such as emoji.
                    if (MinecraftClient.getInstance().textRenderer.getCharWidth(c) == 0) {
                        continue;
                    }
                    Parts.letter(c);
                }
                now.append(magic && c > ' ' ? MAGIC.charAt((int) (Math.random() * MAGIC.length())) : c);
            }
        }
        return list;
    }

    private static JsonArray lines(List<String> all) {
        JsonArray lines = new JsonArray();
        for (String line : all) {
            lines.add(spans(line, 0xffffff));
        }
        return lines;
    }

    /** Runs with every frame, before Kestrel draws. */
    static void tell(MinecraftClient client) {
        Screen screen = client.currentScreen;
        boolean fresh = open != screen;
        if (fresh) {
            open = screen;
            last = lastTip = "";
            PLACES.clear();
            KEYS.clear();
            News.next.add("tip", JsonNull.INSTANCE);
            opened(client, screen);
        }
        JsonObject view = screen instanceof HandledScreen ? Boxes.tell(client, (HandledScreen) screen)
                : Papers.owns(screen) ? Papers.tell(client, screen)
                : describe(client, screen);
        view.addProperty("home", client.world == null);
        String now = view.toString();
        if (!now.equals(last)) {
            last = now;
            News.next.add("view", view);
        }
        JsonArray tip = lines(tip(client, screen));
        String said = tip.toString();
        if (!said.equals(lastTip)) {
            lastTip = said;
            News.next.add("tip", tip.size() == 0 ? JsonNull.INSTANCE : tip);
        }
    }

    /** The game opens or saves a world and draws nothing itself in the meantime. */
    static void wait(MinecraftClient client, String title, String note, float at) {
        JsonObject view = new JsonObject();
        view.addProperty("kind", "wait");
        view.addProperty("way", "open");
        view.addProperty("title", title);
        view.addProperty("note", note);
        view.addProperty("at", at);
        way(client, view);
    }

    /** Show how far something is, over whatever the game draws or doesn't draw. */
    static void way(MinecraftClient client, JsonObject view) {
        open = null;
        view.addProperty("home", client.world == null);
        String now = view.toString();
        if (!now.equals(last)) {
            last = now;
            News.next.add("view", view);
            News.next.add("tip", JsonNull.INSTANCE);
        }
    }

    static boolean hasTip() {
        return lastTip.length() > 2;
    }

    static void closed() {
        open = null;
        PLACES.clear();
        KEYS.clear();
    }

    private static void opened(MinecraftClient client, Screen screen) {
        if (screen instanceof HandledScreen) {
            Boxes.opened();
            set("find", "");
            set("finding", false);
            set("seeking_recipe", "");
        } else if (screen instanceof ChatScreen) {
            said = field(screen).getText();
            back = 0;
            quiet();
            set("said", said);
            if (said.startsWith("/")) {
                typed(client, screen, "said", said);
            }
        } else if (screen instanceof SignEditScreen) {
            SignBlockEntity sign = sign(screen);
            for (int i = 0; i < 4; i++) {
                set("line" + i, sign.text[i] == null ? "" : sign.text[i].asUnformattedString());
            }
        } else if (screen instanceof CommandBlockScreen) {
            set("order", "");
            order = null;
        } else if (Papers.owns(screen)) {
            Papers.opened(screen);
        }
    }

    private static SignBlockEntity sign(Screen screen) {
        return Reach.get(screen, SignEditScreen.class, "a");
    }

    private static TextFieldWidget field(Screen screen) {
        return Reach.get(screen, ChatScreen.class, "a");
    }

    private static String order;

    private static JsonObject describe(MinecraftClient client, Screen screen) {
        JsonObject view = new JsonObject();
        view.addProperty("title", "");
        if (screen instanceof ChatScreen) {
            view.addProperty("kind", "chat");
            view.addProperty("sleeping", screen instanceof SleepingChatScreen);
            JsonArray all = new JsonArray();
            // The list keeps the chosen one in sight.
            int from = Math.max(0, Math.min(idea - 3, ideas.size() - 7));
            for (int i = from; i < Math.min(ideas.size(), from + 7); i++) {
                JsonObject one = new JsonObject();
                one.addProperty("id", i);
                one.addProperty("text", ideas.get(i));
                one.addProperty("note", usage(ideas.get(i)));
                one.addProperty("on", i == idea);
                all.add(one);
            }
            view.add("ideas", all);
            view.addProperty("more", ideas.size() - all.size());
        } else if (screen instanceof SignEditScreen) {
            view.addProperty("kind", "sign");
        } else if (screen instanceof CommandBlockScreen) {
            TextFieldWidget input = Reach.get(screen, CommandBlockScreen.class, "f");
            TextFieldWidget output = Reach.get(screen, CommandBlockScreen.class, "g");
            if (order == null && !input.getText().isEmpty()) {
                set("order", input.getText());
            }
            order = input.getText();
            view.addProperty("kind", "command");
            view.addProperty("result", output.getText().equals("-") ? "" : output.getText());
            view.addProperty("keeps", Reach.<Boolean>get(screen, CommandBlockScreen.class, "t"));
        } else if (screen instanceof ConfirmChatLinkScreen) {
            view.addProperty("kind", "link");
            view.addProperty("link", Reach.<String>get(screen, ConfirmChatLinkScreen.class, "t"));
            view.addProperty("warn", Reach.<Boolean>get(screen, ConfirmChatLinkScreen.class, "u"));
        } else if (screen instanceof ConfirmScreen) {
            boolean pack = pack(client, screen);
            view.addProperty("kind", pack ? "pack" : "ask");
            view.addProperty("title", pack ? "Use the pack from " + client.getCurrentServerEntry().name + "?"
                    : Formatting.strip(Reach.<String>get(screen, ConfirmScreen.class, "f")));
            view.addProperty("note", Formatting.strip(Reach.<String>get(screen, ConfirmScreen.class, "r")));
            view.addProperty("yes", Reach.<String>get(screen, ConfirmScreen.class, "g"));
            view.addProperty("no", Reach.<String>get(screen, ConfirmScreen.class, "h"));
            view.addProperty("wait", Reach.<Integer>get(screen, ConfirmScreen.class, "t") > 0);
        } else if (screen instanceof DisconnectedScreen) {
            view = Lost.tell(client, (DisconnectedScreen) screen);
        } else {
            view = Way.tell(client);
        }
        return view;
    }

    // ---------- What the pointer is over ----------

    /** Remember where something is, so that the pointer can find it. */
    static void place(int what, int id, float[] at, float[] clip) {
        float left = Math.max(at[0], clip[0]);
        float top = Math.max(at[1], clip[1]);
        PLACES.add(new float[] {what, id, left, top, Math.min(at[0] + at[2], clip[0] + clip[2]),
            Math.min(at[1] + at[3], clip[1] + clip[3])});
    }

    /** Which slot, picture or window is at a place, or -1. */
    static int over(int what, int x, int y) {
        for (float[] p : PLACES) {
            if (p[0] == what && x >= p[2] && y >= p[3] && x < p[4] && y < p[5]) {
                return (int) p[1];
            }
        }
        return -1;
    }

    /** The middle of a slot, picture or window on screen. */
    static int[] middle(int what, int id) {
        for (float[] p : PLACES) {
            if (p[0] == what && p[1] == id) {
                return new int[] {(int) (p[2] + p[4]) / 2, (int) (p[3] + p[5]) / 2};
            }
        }
        return new int[] {0, 0};
    }

    /** The nearest slot in a direction, for the cross of a controller. */
    static int[] next(int x, int y, int right, int down) {
        int[] best = null;
        float least = Float.MAX_VALUE;
        for (float[] p : PLACES) {
            float across = (p[2] + p[4]) / 2 - x, below = (p[3] + p[5]) / 2 - y;
            float ahead = across * right + below * down;
            float far = ahead + 3 * Math.abs(right != 0 ? below : across);
            if (p[0] == SLOT && ahead > 4 && far < least) {
                least = far;
                best = new int[] {(int) (p[2] + p[4]) / 2, (int) (p[3] + p[5]) / 2};
            }
        }
        return best;
    }

    /** The slot that is this close or closer, for the pointer of a controller when it stops. */
    static int[] near(int x, int y) {
        int[] best = null;
        double least = 1;
        for (float[] p : PLACES) {
            double far = Math.hypot((p[2] + p[4]) / 2 - x, (p[3] + p[5]) / 2 - y) / Math.max(1, p[4] - p[2]);
            if (p[0] == SLOT && far < least) {
                least = far;
                best = new int[] {(int) (p[2] + p[4]) / 2, (int) (p[3] + p[5]) / 2};
            }
        }
        return best;
    }

    private static List<String> about(MinecraftClient client, ItemStack stack) {
        List<String> all = new ArrayList<String>();
        for (Object line : stack.getTooltip(client.player, client.options.advancedItemTooltips)) {
            all.add((all.isEmpty() ? stack.getRarity().formatting : Formatting.GRAY) + (String) line);
        }
        net.minecraft.nbt.NbtCompound tag = stack.getNbt();
        if (tag != null && (tag.contains("HideFlags") || tag.getCompound("display").contains("Lore"))) {
            // Whoever made this item says themselves what it does.
            return all;
        }
        String up = "" + Formatting.GRAY + Formatting.BLUE + "+";
        for (int i = all.size() - 1; i > 0; i--) {
            if (all.get(i).startsWith(up)) {
                all.set(i, Formatting.GREEN + all.get(i).substring(up.length() - 1));
                if (all.get(i - 1).equals(Formatting.GRAY.toString())) {
                    all.remove(i - 1);
                }
            }
        }
        if (stack.getItem() instanceof net.minecraft.item.ArmorItem) {
            all.add(Formatting.GREEN + "+" + ((net.minecraft.item.ArmorItem) stack.getItem()).protection + " Armor");
        } else if (stack.getItem() instanceof net.minecraft.item.FoodItem) {
            float fills = ((net.minecraft.item.FoodItem) stack.getItem()).getHungerPoints(stack) / 2f;
            all.add(Formatting.GRAY + "Fills " + (fills == (int) fills ? "" + (int) fills : "" + fills) + " hunger");
        }
        if (stack.isDamageable() && !client.options.advancedItemTooltips) {
            all.add(Formatting.GRAY.toString() + (stack.getMaxDamage() - stack.getDamage()) + " of " + stack.getMaxDamage()
                    + " uses left");
        }
        return all;
    }

    private static List<String> tip(MinecraftClient client, Screen screen) {
        if (editing) {
            return Collections.emptyList();
        }
        if (screen instanceof HandledScreen) {
            if (client.player.inventory.getCursorStack() != null) {
                return Collections.emptyList();
            }
            Slot slot = Boxes.at((HandledScreen) screen, mouseX, mouseY);
            if (slot != null) {
                return slot.hasStack() ? about(client, slot.getStack()) : Collections.<String>emptyList();
            }
            int icon = over(ICON, mouseX, mouseY);
            ItemStack stack = Boxes.icon(icon);
            if (stack != null) {
                String name = Boxes.tabName(screen, icon);
                return name == null ? about(client, stack) : Collections.singletonList(name);
            }
        } else if (screen instanceof ChatScreen) {
            Text text = Talk.pointed();
            HoverEvent event = text == null ? null : text.getStyle().getHoverEvent();
            if (event != null) {
                return about(client, event);
            }
        }
        return Collections.emptyList();
    }

    private static List<String> about(MinecraftClient client, HoverEvent event) {
        String value = event.getValue().asUnformattedString();
        try {
            if (event.getAction() == HoverEvent.Action.SHOW_ITEM) {
                ItemStack stack = ItemStack.fromNbt(StringNbtReader.parse(value));
                return stack == null ? Collections.<String>emptyList() : about(client, stack);
            }
            if (event.getAction() == HoverEvent.Action.SHOW_ACHIEVEMENT) {
                net.minecraft.stat.Stat stat = net.minecraft.stat.Stats.getAStat(value);
                if (stat == null) {
                    return Collections.emptyList();
                }
                List<String> all = new ArrayList<String>();
                all.add(text(stat.getText()));
                if (stat instanceof net.minecraft.advancement.Achievement) {
                    all.add(Formatting.GRAY + ((net.minecraft.advancement.Achievement) stat).getDescription());
                }
                return all;
            }
            if (event.getAction() == HoverEvent.Action.SHOW_ENTITY) {
                net.minecraft.nbt.NbtCompound entity = StringNbtReader.parse(value);
                List<String> all = new ArrayList<String>();
                all.add(entity.getString("name"));
                if (entity.contains("type", 8)) {
                    all.add(Formatting.GRAY + entity.getString("type"));
                }
                return all;
            }
        } catch (net.minecraft.nbt.NbtException broken) {
            return Collections.emptyList();
        }
        return java.util.Arrays.asList(text(event.getValue()).split("\n"));
    }

    // ---------- Pictures ----------

    static void start() {
        PLACES.clear();
        Talk.over(-1, 0);
    }

    /** Draw into a place that the theme left. One unit is one of the window's pixels. */
    static void draw(MinecraftClient client, int what, int id, float[] at, float[] clip) {
        Screen screen = client.currentScreen;
        if (what == SLOT && screen instanceof HandledScreen) {
            Boxes.slot((HandledScreen) screen, id, at[2], at[3]);
        } else if (what == ICON) {
            ItemStack stack = Boxes.icon(id);
            if (stack != null) {
                // Items to choose from stand in a cell like the slots do.
                float size = Boxes.listed(id) ? Boxes.size(at[2]) : at[2] / 16;
                GlStateManager.translate(Math.round((at[2] - 16 * size) / 2), Math.round((at[3] - 16 * size) / 2), 0);
                GlStateManager.scale(size, size, 1);
                GlStateManager.enableDepthTest();
                client.getItemRenderer().renderInGuiWithOverrides(stack, 0, 0);
                if (Boxes.faint(id)) {
                    Boxes.fade(0x801a222c);
                }
                client.getItemRenderer().renderGuiItemOverlay(client.textRenderer, stack, 0, 0, null);
            }
        } else if (what == HEAD) {
            PlayerListEntry who = Players.head(id);
            if (who != null) {
                net.minecraft.util.Identifier skin = who.getSkinTexture();
                // Someone who left the server has none anymore. See Fixes.leave.
                if (skin.getPath().startsWith("skins/") && client.getTextureManager().getTexture(skin) == null) {
                    skin = net.minecraft.client.util.DefaultSkinHelper.getTexture(who.getProfile().getId());
                }
                client.getTextureManager().bindTexture(skin);
                GlStateManager.disableLighting();
                GlStateManager.color(1, 1, 1, 1);
                DrawableHelper.drawTexture(0, 0, 8, 8, 8, 8, (int) at[2], (int) at[3], 64, 64);
                GlStateManager.enableBlend();
                DrawableHelper.drawTexture(0, 0, 40, 8, 8, 8, (int) at[2], (int) at[3], 64, 64);
                GlStateManager.enableLighting();
            }
        } else if (what == FIGURE && client.player != null) {
            LivingEntity who = client.player;
            if (screen instanceof HandledScreen && Boxes.animal((HandledScreen) screen) != null) {
                who = Boxes.animal((HandledScreen) screen);
            }
            // A horse holds its head higher than the game says it is tall.
            boolean horse = who instanceof net.minecraft.entity.passive.HorseBaseEntity;
            float size = Math.min(at[3] / (who.height * (horse ? 1.75f : 1.24f)), at[2] / (who.width * 1.5f));
            GlStateManager.translate(0, 0, 100);
            GlStateManager.enableDepthTest();
            // The game expects the distance to the pointer at its own scale.
            float near = 30 / size;
            SurvivalInventoryScreen.renderEntity((int) (at[2] / 2), (int) (at[3] / 2 + size * who.height * (horse ? 0.7f : 0.52f)),
                    (int) size, (at[0] + at[2] / 2 - mouseX) * near,
                    (at[1] + at[3] / 2 - size * who.height * 0.36f - mouseY) * near, who);
            GlStateManager.enableRescaleNormal();
            net.minecraft.client.render.DiffuseLighting.enable();
        }
    }

    /** What follows the pointer, above everything else. */
    static void finish(MinecraftClient client) {
        settle();
        if (client.currentScreen instanceof HandledScreen) {
            float wide = 46;
            for (float[] p : PLACES) {
                if (p[0] == SLOT) {
                    wide = p[4] - p[2];
                    break;
                }
            }
            Boxes.held(client, (HandledScreen) client.currentScreen, mouseX, mouseY, Boxes.size(wide));
        }
    }

    // ---------- Input ----------

    /** `button` is -1 while the pointer only moves. */
    static void mouse(MinecraftClient client, int x, int y, int button, boolean down, int wheel) {
        Screen screen = client.currentScreen;
        if (open != screen || editing) {
            return;
        }
        if (screen instanceof HandledScreen) {
            Boxes.mouse((HandledScreen) screen, x, y, button, down);
            if (wheel != 0) {
                Boxes.wheel((HandledScreen) screen, x, y, wheel < 0);
            }
        } else if (screen instanceof ChatScreen) {
            // Kestrel says what is below the pointer with the next picture.
            clicked |= button == 0 && down;
        }
    }

    private static boolean clicked;
    private static Text picked;

    /** What the pointer clicked in a message, now that this is known. */
    static void settle() {
        if (clicked && (picked = Talk.pointed()) != null) {
            KEYS.add(CLICK);
        }
        clicked = false;
    }

    private static void follow(Screen screen, Text text) {
        TextFieldWidget field = field(screen);
        field.setText(said);
        Reach.call(screen, Screen.class, "a", new Class<?>[] {Text.class}, text);
        if (!field.getText().equals(said)) {
            // Shift and a click puts a name into the message.
            said = field.getText();
            set("said", said);
        }
    }

    /** Answers whether the game took the key. Otherwise it goes to the theme. */
    static boolean key(MinecraftClient client, int code) {
        Screen screen = client.currentScreen;
        if (open != screen || editing) {
            return false;
        }
        if (screen instanceof HandledScreen) {
            return !typing && code != Keyboard.KEY_ESCAPE && Boxes.key(client, (HandledScreen) screen, code);
        }
        if (screen instanceof ChatScreen && (code == Keyboard.KEY_TAB || code == Keyboard.KEY_UP
                || code == Keyboard.KEY_DOWN)) {
            // After the letters before it.
            KEYS.add(code);
            return true;
        }
        return false;
    }

    /** Runs 20 times a second, after what the theme asked for. */
    static void work(MinecraftClient client) {
        List<Integer> all = new ArrayList<Integer>(KEYS);
        KEYS.clear();
        for (int code : all) {
            Screen screen = client.currentScreen;
            if (screen != open || screen == null) {
                return;
            }
            if (code == Keyboard.KEY_ESCAPE) {
                leave(client, screen);
            } else if (screen instanceof ChatScreen) {
                if (code == CLICK) {
                    follow(screen, picked);
                } else if (code == Keyboard.KEY_TAB) {
                    complete(client);
                } else {
                    int way = code == Keyboard.KEY_UP ? -1 : 1;
                    if (ideas.size() > 1) {
                        idea = (idea + way + (idea < 0 && way < 0 ? 1 : 0) + ideas.size()) % ideas.size();
                        use(idea);
                    } else {
                        history(client.inGameHud.getChatHud(), way);
                    }
                }
            }
        }
    }

    private static void leave(MinecraftClient client, Screen screen) {
        if (screen instanceof HandledScreen) {
            client.player.closeHandledScreen();
        } else if (screen instanceof SleepingChatScreen) {
            Reach.call(screen, SleepingChatScreen.class, "f", new Class<?>[0]);
        } else if (screen instanceof SignEditScreen) {
            sign(screen).markDirty();
            client.setScreen(null);
        } else if (screen instanceof ChatScreen || screen instanceof CommandBlockScreen) {
            client.setScreen(null);
        } else if (screen instanceof ConfirmScreen) {
            press(client, screen, "no", 0);
        } else if (Papers.owns(screen)) {
            Papers.leave(client, screen);
        } else if (screen instanceof ConnectScreen) {
            press(client, screen, "cancel", 0);
        } else if (screen instanceof DisconnectedScreen) {
            client.setScreen(new TitleScreen());
        }
    }

    /** What a theme asked for with one of its `view_` actions. */
    static void run(MinecraftClient client, String name, JsonArray args) {
        Screen screen = client.currentScreen;
        if (screen == null || screen != open) {
            return;
        }
        if (name.equals("view_close")) {
            leave(client, screen);
        } else if (name.equals("view_press")) {
            String[] words = args.get(1).getAsString().split(" ");
            press(client, screen, words[0], words.length > 1 ? Integer.parseInt(words[1]) : 0);
        } else if (name.equals("view_text")) {
            typed(client, screen, args.get(1).getAsString(), args.get(2).getAsString());
        } else if (name.equals("view_send")) {
            send(client, screen, args.get(1).getAsString());
        }
    }

    /** Whether this is the question about a server's resource pack. */
    private static boolean pack(MinecraftClient client, Screen screen) {
        return screen.getClass() == ConfirmScreen.class && client.getCurrentServerEntry() != null
                && I18n.translate("multiplayer.texturePrompt.line1").equals(Reach.<String>get(screen, ConfirmScreen.class, "f"));
    }

    private static void button(Screen screen, Class<?> in, String field) {
        ButtonWidget button = Reach.get(screen, in, field);
        Reach.call(screen, Screen.class, "a", new Class<?>[] {ButtonWidget.class}, button);
    }

    private static void press(MinecraftClient client, Screen screen, String what, int which) {
        if (screen instanceof HandledScreen) {
            Boxes.press(client, (HandledScreen) screen, what, which);
        } else if (Papers.owns(screen)) {
            Papers.press(client, screen, what, which);
        } else if (screen instanceof ChatScreen && what.equals("idea") && which < ideas.size()) {
            use(which);
            quiet();
        } else if (screen instanceof CommandBlockScreen && what.equals("keep")) {
            button(screen, CommandBlockScreen.class, "s");
        } else if (screen instanceof ConfirmScreen) {
            // The same numbers as the game's own buttons.
            if (what.equals("copy")) {
                Screen.setClipboard(Reach.<String>get(screen, ConfirmChatLinkScreen.class, "t"));
            }
            Object asked = Reach.get(screen, ConfirmScreen.class, "a");
            int id = Reach.<Integer>get(screen, ConfirmScreen.class, "i");
            ServerInfo from = pack(client, screen) ? client.getCurrentServerEntry() : null;
            ((net.minecraft.client.gui.widget.IdentifiableBooleanConsumer) asked).confirmResult(what.equals("yes"), id);
            if (from != null && which == 0) {
                // The game would never ask again.
                from.setResourcePackState(ServerInfo.ResourcePackState.PROMPT);
                net.minecraft.client.option.ServerList.updateServerListEntry(from);
            }
        } else if (screen instanceof ConnectScreen) {
            Reach.call(screen, Screen.class, "a", new Class<?>[] {ButtonWidget.class}, new ButtonWidget(0, 0, 0, ""));
        } else if (screen instanceof DisconnectedScreen) {
            Lost.press(client, screen, what, which);
        }
    }

    private static void typed(MinecraftClient client, Screen screen, String field, String text) {
        if (screen instanceof HandledScreen) {
            Boxes.typed((HandledScreen) screen, field, text);
        } else if (Papers.owns(screen)) {
            Papers.typed(client, screen, field, text);
        } else if (screen instanceof ChatScreen) {
            said = text;
            back = 0;
            quiet();
            boolean command = text.startsWith("/") && text.indexOf(' ') < 0;
            if (command && client.isIntegratedServerRunning()) {
                // Only the player's own world answers without being asked with Tab.
                waiting = false;
                if (commands.isEmpty()) {
                    ask(client, "/");
                } else {
                    narrow();
                }
            }
        } else if (screen instanceof SignEditScreen && field.startsWith("line")) {
            int line = Math.max(0, Math.min(3, field.charAt(4) - '0'));
            String fits = client.textRenderer.trimToWidth(text, 90);
            if (!fits.equals(text)) {
                set(field, fits);
            }
            sign(screen).text[line] = new LiteralText(fits);
        } else if (screen instanceof CommandBlockScreen) {
            Reach.<TextFieldWidget>get(screen, CommandBlockScreen.class, "f").setText(text);
        }
    }

    private static void send(MinecraftClient client, Screen screen, String text) {
        if (screen instanceof ChatScreen) {
            if (!text.trim().isEmpty()) {
                screen.sendMessage(text.trim());
            }
            if (screen instanceof SleepingChatScreen) {
                said = "";
                quiet();
                set("said", "");
            } else if (client.currentScreen == screen) {
                client.setScreen(null);
            }
        } else if (screen instanceof DisconnectedScreen) {
            Lost.send(client, text);
        } else if (screen instanceof CommandBlockScreen) {
            typed(client, screen, "order", text);
            button(screen, CommandBlockScreen.class, "i");
        }
    }

    // ---------- Chat ----------

    private static String said = "";
    private static String draft = "";
    /** How many messages back the field shows. */
    private static int back;
    private static List<String> ideas = new ArrayList<String>();
    private static int idea = -1;
    /** What comes before the word that is being completed. */
    private static String before = "";
    private static final List<String> commands = new ArrayList<String>();
    /** Whether Tab asked, so that the first answer goes into the message. */
    private static boolean waiting;
    private static net.minecraft.client.world.ClientWorld asked;

    private static void quiet() {
        ideas = new ArrayList<String>();
        idea = -1;
        waiting = false;
    }

    private static void history(ChatHud chat, int way) {
        List<?> all = chat.getMessageHistory();
        int to = Math.max(0, Math.min(all.size(), back - way));
        if (to == back) {
            return;
        }
        if (back == 0) {
            draft = said;
        }
        back = to;
        said = back == 0 ? draft : (String) all.get(all.size() - back);
        set("said", said);
    }

    private static void ask(MinecraftClient client, String text) {
        if (asked != client.world) {
            asked = client.world;
            commands.clear();
        }
        client.player.networkHandler.sendPacket(new RequestCommandCompletionsC2SPacket(text,
                client.result == null ? null : client.result.getBlockPos()));
    }

    private static void narrow() {
        ideas = new ArrayList<String>();
        idea = -1;
        before = "";
        for (String command : commands) {
            if (command.toLowerCase(Locale.ENGLISH).startsWith(said.toLowerCase(Locale.ENGLISH))) {
                ideas.add(command);
            }
        }
    }

    private static void use(int which) {
        idea = which;
        said = before + ideas.get(which);
        set("said", said);
    }

    private static void complete(MinecraftClient client) {
        if (ideas.isEmpty()) {
            waiting = true;
            before = said.substring(0, said.lastIndexOf(' ') + 1);
            List<String> known = Hypixel.ideas(client, said);
            if (known.isEmpty()) {
                ask(client, said);
            } else {
                suggested(known.toArray(new String[0]));
            }
        } else {
            use((idea + (Screen.hasShiftDown() ? ideas.size() - 1 : 1)) % ideas.size());
            if (ideas.size() == 1) {
                quiet();
            }
        }
    }

    /** The server answered with ways to finish the message. */
    static void suggested(String[] all) {
        if (!(open instanceof ChatScreen)) {
            return;
        }
        if (!waiting) {
            if (all.length > 0 && all[0].startsWith("/") && commands.isEmpty()) {
                Collections.addAll(commands, all);
                Collections.sort(commands);
                if (said.startsWith("/") && said.indexOf(' ') < 0) {
                    narrow();
                }
            }
            return;
        }
        waiting = false;
        ideas = new ArrayList<String>();
        for (String one : all) {
            if (!one.isEmpty()) {
                ideas.add(one);
            }
        }
        idea = -1;
        if (!ideas.isEmpty()) {
            use(0);
        }
        if (ideas.size() == 1) {
            quiet();
        }
    }

    /** What comes after a command, from the game's own help. */
    private static String usage(String command) {
        if (!command.startsWith("/")) {
            return "";
        }
        String key = "commands." + command.substring(1) + ".usage";
        String text = I18n.translate(key);
        return text.equals(key) ? "" : text.replaceFirst("^/?" + java.util.regex.Pattern.quote(command.substring(1)) + " ?", "");
    }
}
