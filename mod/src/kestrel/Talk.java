package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.GLX;
import com.mojang.blaze3d.platform.GlStateManager;
import java.awt.image.BufferedImage;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gl.Framebuffer;
import net.minecraft.client.option.GameOptions;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.text.ClickEvent;
import net.minecraft.text.Text;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;

/**
 * The messages, for Kestrel's own chat. The game keeps its list too, but only
 * draws it with its own HUD. What a click or the pointer finds in a message
 * stays here, so that the game answers it.
 */
final class Talk {
    /** What Kestrel's library calls the part of a message below the pointer. */
    static final int LINE = 6;
    private static final int MOST = 5000;

    /** The parts of each message, by its number. A part can take several runs. */
    private static final Map<Integer, List<Text>> PARTS = new LinkedHashMap<Integer, List<Text>>() {
        private static final long serialVersionUID = 1;

        @Override
        protected boolean removeEldestEntry(Map.Entry<Integer, List<Text>> eldest) {
            return size() > MOST;
        }
    };
    private static int last;
    private static int line = -1;
    private static int run;

    private Talk() {}

    static void add(MinecraftClient client, JsonObject news, Text text) {
        List<Text> parts = new ArrayList<Text>();
        JsonArray runs = new JsonArray();
        for (Object each : text) {
            Text part = (Text) each;
            String words = part.getStyle().asString() + part.computeValue();
            if (!client.options.chatColor) {
                words = words.replaceAll("\u00a7[0-9a-fA-F]", "");
            }
            ClickEvent click = part.getStyle().getClickEvent();
            boolean link = click != null && click.getAction() == ClickEvent.Action.OPEN_URL;
            for (JsonElement one : Views.spans(words, 0xffffff)) {
                if (link) {
                    one.getAsJsonObject().addProperty("under", true);
                }
                runs.add(one);
                parts.add(part);
            }
        }
        PARTS.put(++last, parts);
        news.addProperty("id", last);
        news.add("runs", runs);
    }

    static void clear() {
        PARTS.clear();
        Players.forget();
        Native.tell(Book.about("chat_cleared").toString());
    }

    static void over(int which, int part) {
        line = which;
        run = part;
    }

    /** The part of a message below the pointer, or nothing. */
    static Text pointed() {
        List<Text> parts = PARTS.get(line);
        return parts == null || run < 0 || run >= parts.size() ? null : parts.get(run);
    }

    /** How the player wants to see messages. */
    static void look(ByteBuffer b, GameOptions o) {
        b.putFloat(o.chatWidth * 280 + 40).putFloat(o.chatHeightUnfocused * 160 + 20)
                .putFloat(o.chatHeightFocused * 160 + 20).putFloat(o.chatScale).putFloat(o.chatOpacity * 0.9f + 0.1f);
        Native.on(o.chatVisibilityType == PlayerEntity.ChatVisibilityType.HIDDEN
                || Parts.chats(MinecraftClient.getInstance()));
    }

    // A picture of the chat

    private static final int ACROSS = 330;
    private static final int LINE_HIGH = 11;
    private static final int LARGER = 2;

    /** Draw messages with the game's letters on a dark ground, and copy that. Each has colors and words in turn. */
    static void picture(MinecraftClient client, List<String> messages) {
        TextRenderer font = client.textRenderer;
        // Every row has words with their place and color.
        List<List<Object[]>> rows = new ArrayList<List<Object[]>>();
        for (String message : messages) {
            String[] parts = message.split("\u001f", -1);
            List<Object[]> row = new ArrayList<Object[]>();
            rows.add(row);
            int x = 0;
            for (int i = 0; i + 1 < parts.length; i += 2) {
                int color = 0xFF000000 | Integer.parseInt(parts[i], 16);
                for (String word : parts[i + 1].split("(?<= )")) {
                    int wide = font.getStringWidth(word);
                    if (x > 0 && x + font.getStringWidth(word.trim()) > ACROSS) {
                        row = new ArrayList<Object[]>();
                        rows.add(row);
                        x = 8;
                    }
                    row.add(new Object[] {x, color, word});
                    x += wide;
                }
            }
        }
        int w = (ACROSS + 12) * LARGER;
        int h = (rows.size() * LINE_HIGH + 11) * LARGER;
        if (!GLX.supportsFbo()) {
            News.say("This graphics card can't make such a picture.");
            return;
        }
        Framebuffer sheet = new Framebuffer(w, h, true);
        GlStateManager.matrixMode(GL11.GL_PROJECTION);
        GlStateManager.pushMatrix();
        GlStateManager.loadIdentity();
        GlStateManager.ortho(0, w / LARGER, h / LARGER, 0, -10, 10);
        GlStateManager.matrixMode(GL11.GL_MODELVIEW);
        GlStateManager.pushMatrix();
        GlStateManager.loadIdentity();
        ByteBuffer pixels = BufferUtils.createByteBuffer(w * h * 4);
        try {
            sheet.setClearColor(0.07f, 0.085f, 0.11f, 1);
            sheet.clear();
            sheet.bind(true);
            GlStateManager.disableLighting();
            GlStateManager.disableDepthTest();
            GlStateManager.enableTexture();
            GlStateManager.enableBlend();
            GlStateManager.blendFuncSeparate(770, 771, 1, 0);
            for (int i = 0; i < rows.size(); i++) {
                for (Object[] word : rows.get(i)) {
                    font.draw((String) word[2], 6 + (Integer) word[0], 7 + i * LINE_HIGH, (Integer) word[1], true);
                }
            }
            GL11.glReadPixels(0, 0, w, h, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, pixels);
        } finally {
            GlStateManager.matrixMode(GL11.GL_PROJECTION);
            GlStateManager.popMatrix();
            GlStateManager.matrixMode(GL11.GL_MODELVIEW);
            GlStateManager.popMatrix();
            GlStateManager.color(1, 1, 1, 1);
            sheet.delete();
            client.getFramebuffer().bind(true);
        }
        BufferedImage picture = new BufferedImage(w, h, BufferedImage.TYPE_INT_RGB);
        for (int y = 0; y < h; y++) {
            for (int x = 0; x < w; x++) {
                int i = (x + (h - 1 - y) * w) * 4;
                picture.setRGB(x, y, (pixels.get(i) & 255) << 16 | (pixels.get(i + 1) & 255) << 8 | pixels.get(i + 2) & 255);
            }
        }
        Requests.copyPicture(client, null, picture);
    }
}
