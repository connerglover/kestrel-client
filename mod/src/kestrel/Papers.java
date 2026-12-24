package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.CreditsScreen;
import net.minecraft.client.gui.screen.FatalErrorScreen;
import net.minecraft.client.gui.screen.OutOfMemoryScreen;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.screen.ingame.BookEditScreen;
import net.minecraft.client.gui.widget.ButtonWidget;
import net.minecraft.item.ItemStack;
import net.minecraft.nbt.NbtCompound;
import net.minecraft.nbt.NbtList;
import net.minecraft.text.ClickEvent;
import net.minecraft.text.LiteralText;
import net.minecraft.text.Text;
import net.minecraft.util.Formatting;

/** Books, the text at the end of the game and the game's own error messages. */
final class Papers {
    /** How many lines of the credits can be on screen at once. */
    private static final int LINES = 64;
    private static final Class<?>[] NONE = {};

    /** What each word of the open page does when it is clicked. */
    private static final List<Text> WORDS = new ArrayList<Text>();
    private static int shown;
    private static int ticks;
    private static long since;

    private Papers() {}

    static boolean owns(Object screen) {
        Class<?> c = screen.getClass();
        return c == BookEditScreen.class || c == CreditsScreen.class || c == OutOfMemoryScreen.class
                || c == FatalErrorScreen.class;
    }

    static void opened(Screen screen) {
        shown = -1;
        ticks = -1;
        if (screen instanceof BookEditScreen) {
            Views.set("book_title", "");
        }
    }

    private static <T> T book(Object screen, String field) {
        return Reach.<T>get(screen, BookEditScreen.class, field);
    }

    static JsonObject tell(MinecraftClient client, Screen screen) {
        JsonObject view = new JsonObject();
        view.addProperty("title", "");
        if (screen instanceof BookEditScreen) {
            book(screen, view);
        } else if (screen instanceof CreditsScreen) {
            credits(screen, view);
        } else {
            boolean memory = screen instanceof OutOfMemoryScreen;
            view.addProperty("kind", "note");
            view.addProperty("title", memory ? "Minecraft ran out of memory"
                    : Formatting.strip(Reach.<String>get(screen, FatalErrorScreen.class, "a")));
            view.addProperty("note", memory ? "The world was closed so that it stays intact. If the game feels odd "
                    + "from here on, start it again. Giving it more memory in the launcher can help."
                    : Formatting.strip(Reach.<String>get(screen, FatalErrorScreen.class, "f")));
            JsonArray buttons = new JsonArray();
            for (Object each : Reach.<List<?>>get(screen, Screen.class, "n")) {
                JsonObject one = new JsonObject();
                one.addProperty("id", ((ButtonWidget) each).id);
                one.addProperty("name", ((ButtonWidget) each).message);
                buttons.add(one);
            }
            view.add("buttons", buttons);
        }
        return view;
    }

    private static void book(Screen screen, JsonObject view) {
        boolean write = Papers.<Boolean>book(screen, "i");
        int page = Papers.<Integer>book(screen, "x");
        NbtList pages = book(screen, "y");
        view.addProperty("kind", "book");
        view.addProperty("write", write);
        view.addProperty("signing", Papers.<Boolean>book(screen, "s"));
        view.addProperty("page", page + 1);
        view.addProperty("pages", Papers.<Integer>book(screen, "w"));
        NbtCompound tag = write ? null : Papers.<ItemStack>book(screen, "h").getNbt();
        view.addProperty("title", tag == null ? "" : Formatting.strip(tag.getString("title")));
        view.addProperty("by", tag == null ? "" : Formatting.strip(tag.getString("author")));
        String now = pages == null || page >= pages.size() ? "" : pages.getString(page);
        if (write) {
            if (shown != page) {
                Views.set("leaf", now);
            }
        } else {
            WORDS.clear();
            view.add("lines", read(now));
        }
        shown = page;
    }

    /** The words of a page, one list for each line that the writer began. */
    private static JsonArray read(String page) {
        Text text;
        try {
            text = Text.Serializer.deserialize(page);
        } catch (RuntimeException plain) {
            text = new LiteralText(page);
        }
        JsonArray lines = new JsonArray();
        JsonArray line = new JsonArray();
        if (text != null) {
            for (Object each : text) {
                Text part = (Text) each;
                String[] rows = (part.getStyle().asString() + part.computeValue()).split("\n", -1);
                for (int i = 0; i < rows.length; i++) {
                    if (i > 0) {
                        lines.add(entry(line));
                        line = new JsonArray();
                    }
                    for (com.google.gson.JsonElement piece : Views.spans(rows[i], 0)) {
                        JsonObject span = piece.getAsJsonObject();
                        // One element for each word, so that lines can break between them.
                        for (String word : span.get("text").getAsString().split("(?<= )")) {
                            JsonObject one = new JsonObject();
                            one.addProperty("id", WORDS.size());
                            one.addProperty("text", word);
                            one.addProperty("color", ink(part.getStyle().getColor()));
                            one.addProperty("bold", span.get("bold").getAsBoolean());
                            ClickEvent click = part.getStyle().getClickEvent();
                            one.addProperty("link", click != null);
                            if (click != null && click.getAction() == ClickEvent.Action.CHANGE_PAGE) {
                                one.addProperty("page", click.getValue());
                            }
                            WORDS.add(part);
                            line.add(one);
                        }
                    }
                }
            }
        }
        lines.add(entry(line));
        return lines;
    }

    /** A line that only leads to another page becomes one piece, like in a table of contents. */
    private static JsonArray entry(JsonArray line) {
        StringBuilder all = new StringBuilder();
        JsonObject first = null;
        for (com.google.gson.JsonElement each : line) {
            JsonObject one = each.getAsJsonObject();
            String text = one.get("text").getAsString();
            all.append(text);
            if (!text.trim().isEmpty()) {
                if (!one.has("page") || first != null && !one.get("page").equals(first.get("page"))) {
                    return line;
                }
                first = first == null ? one : first;
            }
        }
        if (first == null) {
            return line;
        }
        first.addProperty("text", all.toString().trim());
        first.addProperty("whole", true);
        JsonArray single = new JsonArray();
        single.add(first);
        return single;
    }

    /** Colors that can be read on paper. */
    private static String ink(Formatting color) {
        int which = color == null ? -1 : color.getColorIndex();
        int[] all = {0x000000, 0x1b2f9e, 0x1d6b2a, 0x17686b, 0x9e2222, 0x7a2791, 0x9a5b00, 0x5c5c5c, 0x3f3f3f, 0x3340c4,
            0x2b7d35, 0x1a7f83, 0xb93333, 0xa0359c, 0x7d6a00, 0x6b6b6b};
        return String.format("#%06x", which < 0 ? 0x2a241c : all[which]);
    }

    private static void credits(Screen screen, JsonObject view) {
        int now = Reach.<Integer>get(screen, CreditsScreen.class, "h");
        if (now != ticks) {
            ticks = now;
            since = System.nanoTime();
        }
        List<?> all = Reach.get(screen, CreditsScreen.class, "i");
        // The game moves half a pixel for each tick, and a line has 12.
        float at = (now + Math.min(1, (System.nanoTime() - since) / 5e7f)) / 24;
        view.addProperty("kind", "credits");
        view.addProperty("at", at);
        JsonArray lines = new JsonArray();
        for (int i = Math.max(0, (int) at - LINES); all != null && i < Math.min(all.size(), (int) at + 1); i++) {
            String text = (String) all.get(i);
            boolean title = text.startsWith("[C]");
            if (text.isEmpty()) {
                continue;
            }
            text = title ? text.substring(3) : text;
            // The credits are gray and white, the talk before them has other colors.
            boolean center = title || text.startsWith("\u00a77") || text.startsWith("\u00a7f");
            JsonObject one = new JsonObject();
            one.addProperty("at", i);
            one.addProperty("center", center);
            one.addProperty("head", title || text.startsWith("\u00a77"));
            one.add("words", Views.spans(text.replace("\t", ""), 0xffffff));
            lines.add(one);
        }
        view.add("lines", lines);
    }

    static void press(MinecraftClient client, Screen screen, String what, int which) {
        if (screen instanceof BookEditScreen) {
            Class<?> in = BookEditScreen.class;
            int page = Papers.<Integer>book(screen, "x");
            int pages = Papers.<Integer>book(screen, "w");
            if (what.equals("back") && page > 0) {
                Reach.set(screen, in, "x", page - 1);
            } else if (what.equals("next")) {
                if (page == pages - 1 && Papers.<Boolean>book(screen, "i")) {
                    // A new page, up to the 50 that the game allows.
                    Reach.call(screen, in, "g", NONE);
                }
                if (page < Papers.<Integer>book(screen, "w") - 1) {
                    Reach.set(screen, in, "x", page + 1);
                }
            } else if (what.equals("sign")) {
                Reach.set(screen, in, "s", true);
            } else if (what.equals("edit")) {
                Reach.set(screen, in, "s", false);
            } else if (what.equals("finish") && !Papers.<String>book(screen, "z").trim().isEmpty()) {
                Reach.call(screen, in, "a", new Class<?>[] {boolean.class}, true);
                client.setScreen(null);
            } else if (what.equals("word") && which < WORDS.size()) {
                Reach.call(screen, Screen.class, "a", new Class<?>[] {Text.class}, WORDS.get(which));
            }
        } else if (screen instanceof CreditsScreen) {
            Reach.call(screen, CreditsScreen.class, "a", NONE);
        } else {
            for (Object each : new ArrayList<Object>(Reach.<List<?>>get(screen, Screen.class, "n"))) {
                if (((ButtonWidget) each).id == which) {
                    Reach.call(screen, Screen.class, "a", new Class<?>[] {ButtonWidget.class}, each);
                    return;
                }
            }
        }
    }

    static void typed(MinecraftClient client, Screen screen, String field, String text) {
        if (!(screen instanceof BookEditScreen) || !Papers.<Boolean>book(screen, "i")) {
            return;
        }
        if (field.equals("book_title")) {
            Reach.set(screen, BookEditScreen.class, "z", text.substring(0, Math.min(15, text.length())));
            Reach.set(screen, BookEditScreen.class, "r", true);
            return;
        }
        // As much as fits on a page of the finished book.
        String old = Reach.<String>call(screen, BookEditScreen.class, "h", NONE);
        if (text.length() < 256 && client.textRenderer.wrapLines(text + "_", 118).size() <= 14) {
            Reach.call(screen, BookEditScreen.class, "a", new Class<?>[] {String.class}, text);
        } else {
            Views.set("leaf", old);
        }
    }

    static void leave(MinecraftClient client, Screen screen) {
        if (screen instanceof BookEditScreen) {
            if (Papers.<Boolean>book(screen, "s")) {
                Reach.set(screen, BookEditScreen.class, "s", false);
                return;
            }
            // Keeps what was written. The game's own Escape would throw it away.
            Reach.call(screen, BookEditScreen.class, "a", new Class<?>[] {boolean.class}, false);
            client.setScreen(null);
        } else if (screen instanceof CreditsScreen) {
            Reach.call(screen, CreditsScreen.class, "a", NONE);
        }
    }
}
