package kestrel;

import java.awt.image.BufferedImage;
import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.Iterator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import javax.imageio.ImageIO;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.AbstractClientPlayerEntity;
import net.minecraft.client.render.entity.model.PlayerEntityModel;
import net.minecraft.client.render.model.ModelPart;
import net.minecraft.client.texture.NativeImageBackedTexture;
import net.minecraft.client.texture.PlayerSkinTexture;
import net.minecraft.client.texture.Texture;
import net.minecraft.client.texture.TextureManager;
import net.minecraft.util.Identifier;

/**
 * What players draw into the unused corners of their own skins for Entity Texture Features:
 * pixels that glow or shine, see-through parts, eyes that blink, longer jackets and noses.
 * Only skins with its marker have any of that. Written from its public guide and sample skins.
 */
final class Skins {
    /** The marker is a square of 16 pixels with four free ones in the middle, for what glows and what shines. */
    private static final int[] MARKER = {
        0x7f0000, 0xff0000, 0x00ff00, 0x007f00, 0xff0000, -1, -1, 0x00ff00,
        0x0000ff, -1, -1, 0xffffff, 0x00007f, 0x0000ff, 0xffffff, 0x7f7f7f};
    private static final int[] FREE = {1, 17, 1, 18, 2, 17, 2, 18};
    private static final int GLOWS = 0xff00ff;
    private static final int SHINES = 0x00ffff;
    /** The colors that stand for 1 to 8. */
    private static final List<Integer> GUIDE = Arrays.asList(0xff00ff, 0x00ffff, 0xff0000, 0x00ff00, 0x7f4000, 0x0000ff,
            0xff7f00, 0xffff22);
    /** Where the parts below the outer layer are: x, y, width and height. */
    private static final int[][] BODY = {{8, 0, 16, 8}, {0, 8, 32, 8}, {4, 16, 8, 4}, {0, 20, 56, 12}, {20, 16, 16, 4},
        {44, 16, 8, 4}, {20, 48, 8, 4}, {36, 48, 8, 4}, {16, 52, 32, 12}};
    private static final int NOSE = 0x905e43;
    private static final Identifier VILLAGER = new Identifier("textures/entity/villager/villager.png");
    private static final Identifier GLINT = new Identifier("textures/misc/enchanted_item_glint.png");
    private static final int MOST = 64;

    /** A skin with everything that belongs to it, or one without anything special. */
    private static final class Skin {
        Object texture;
        Object picture;
        /** As it is, and without what can be seen through. Null for a usual skin. */
        Faces.Look look;
        Faces.Look solid;
        final List<Identifier> made = new ArrayList<Identifier>();
        final List<ModelPart> parts = new ArrayList<ModelPart>();
    }

    private static final Map<Identifier, Skin> ALL = new LinkedHashMap<Identifier, Skin>(16, 0.75f, true);
    private static int[] glint;
    /** Shows what shines, changed for each skin that does. */
    private static NativeImageBackedTexture shine;
    private static Identifier shineId;

    private Skins() {}

    static void forget() {
        for (Skin skin : ALL.values()) {
            drop(skin);
        }
        ALL.clear();
        glint = null;
    }

    private static void drop(Skin skin) {
        TextureManager textures = MinecraftClient.getInstance().getTextureManager();
        for (Identifier id : skin.made) {
            textures.close(id);
        }
        for (ModelPart part : skin.parts) {
            Shapes.drop(part);
        }
    }

    /** What this player's skin brings, or null for nothing. */
    static Faces.Look look(AbstractClientPlayerEntity who, Identifier id) {
        MinecraftClient client = MinecraftClient.getInstance();
        Texture texture = client.getTextureManager().getTexture(id);
        // A skin that is still being downloaded shows another one until then.
        Object picture = texture instanceof PlayerSkinTexture ? Reach.get(texture, PlayerSkinTexture.class, "l") : null;
        if (texture == null || picture == null && (texture instanceof PlayerSkinTexture || !id.getPath().startsWith("textures/"))) {
            return null;
        }
        Skin skin = ALL.get(id);
        if (skin == null || skin.texture != texture || skin.picture != picture) {
            if (skin != null) {
                drop(skin);
            } else if (ALL.size() >= MOST) {
                Iterator<Skin> oldest = ALL.values().iterator();
                drop(oldest.next());
                oldest.remove();
            }
            skin = new Skin();
            skin.texture = texture;
            skin.picture = picture;
            ALL.put(id, skin);
            try {
                read(skin, id, (BufferedImage) picture);
            } catch (Exception problem) {
                Hooks.say("A skin keeps its usual look. " + problem);
            }
        }
        // Nobody gets harder to see for the other team.
        boolean enemy = client.player != null && client.player != who && who.getScoreboardTeam() != null
                && !who.isInSameTeam(client.player);
        return enemy ? skin.solid : skin.look;
    }

    private static void read(Skin skin, Identifier id, BufferedImage usual) throws IOException {
        if (usual == null) {
            usual = Packs.image(id.getPath());
        }
        if (usual.getWidth() != 64 || usual.getHeight() != 64) {
            return;
        }
        int[] shown = pixels(usual);
        for (int i = 0; i < 16; i++) {
            if (MARKER[i] >= 0 && (shown[(16 + i / 4) * 64 + i % 4] & 0xffffff) != MARKER[i]) {
                return;
            }
        }
        // The game's copy has lost what can be seen through, and the file still has it.
        File file = usual == skin.picture ? Reach.<File>get(skin.texture, PlayerSkinTexture.class, "i") : null;
        BufferedImage first = file != null && file.isFile() ? ImageIO.read(file) : usual;
        int[] raw = first == null || first.getWidth() != 64 || first.getHeight() != 64 ? shown : pixels(first);
        long seen = 0;
        int count = 0;
        for (int[] at : BODY) {
            for (int i = 0; i < at[2] * at[3]; i++) {
                seen += raw[(at[1] + i / at[2]) * 64 + at[0] + i % at[2]] >>> 24;
                count++;
            }
        }
        int[] solid = shown.clone();
        for (int[] at : BODY) {
            for (int i = 0; i < at[2] * at[3]; i++) {
                solid[(at[1] + i / at[2]) * 64 + at[0] + i % at[2]] |= 0xff000000;
            }
        }
        skin.solid = look(skin, raw, solid);
        boolean clear = seen < 255L * count && seen >= 255L * count * 2 / 5;
        if (clear) {
            int[] sheer = solid.clone();
            for (int[] at : BODY) {
                for (int i = 0; i < at[2] * at[3]; i++) {
                    int place = (at[1] + i / at[2]) * 64 + at[0] + i % at[2];
                    sheer[place] = raw[place];
                }
            }
            skin.look = look(skin, raw, sheer);
            for (Faces.Look each : new Faces.Look[] {skin.look, skin.look.half, skin.look.shut}) {
                if (each != null) {
                    each.sheer = true;
                }
            }
        } else {
            skin.look = skin.solid;
        }
    }

    private static int[] pixels(BufferedImage from) {
        return from.getRGB(0, 0, 64, 64, null, 0, 64);
    }

    /** The number that a pixel of the choices stands for, or 0. */
    private static int choice(int[] raw, int row) {
        int pixel = raw[(16 + row) * 64 + 52];
        return pixel >>> 24 == 0 ? 0 : GUIDE.indexOf(pixel & 0xffffff) + 1;
    }

    private static Faces.Look look(Skin skin, int[] raw, int[] shown) {
        Set<Integer> glows = marked(raw, GLOWS);
        Set<Integer> shines = marked(raw, SHINES);
        List<ModelPart> head = new ArrayList<ModelPart>();
        ModelPart skirt = skirt(skin, raw, shown, glows);
        for (int layer = 8; layer <= 40; layer += 32) {
            boolean nose = true;
            for (int i = 0; i < 6; i++) {
                int pixel = raw[(13 + i / 2) * 64 + layer + 3 + i % 2];
                nose &= pixel >>> 24 > 25 && (pixel & 0xffffff) == NOSE;
            }
            if (nose && head.isEmpty()) {
                List<float[]> sides = new ArrayList<float[]>();
                Shapes.box(new float[] {-1, -3, -6, 2, 4, 2}, 0, Shapes.uv(24, 0, 2, 4, 2), 64, sides);
                head.add(Shapes.made(sides, VILLAGER, null));
                for (int i = 0; layer == 40 && i < 6; i++) {
                    shown[(13 + i / 2) * 64 + layer + 3 + i % 2] = 0;
                }
            }
        }
        Faces.Look look = plain(skin, shown, glows, shines);
        int blink = choice(raw, 0);
        int eyes = choice(raw, 3);
        if (blink == 1 || blink == 2) {
            look.shut = plain(skin, face(shown, raw, 0, 32), glows, shines);
            look.half = blink == 2 ? plain(skin, face(shown, raw, 24, 56), glows, shines) : null;
        } else if (blink >= 3 && blink <= 5 && eyes > 0) {
            int rows = blink == 3 ? 1 : blink == 4 ? 2 : 4;
            look.shut = plain(skin, eyes(shown, raw, eyes, rows, 12, 16), glows, shines);
            look.half = rows == 1 ? null
                    : plain(skin, rows == 2 ? eyes(shown, raw, eyes, 2, 12, 18) : eyes(shown, raw, eyes, 4, 36, 16), glows, shines);
        }
        skin.parts.addAll(head);
        if (skirt != null) {
            skin.parts.add(skirt);
        }
        for (Faces.Look each : new Faces.Look[] {look, look.half, look.shut}) {
            if (each != null) {
                each.often = Faces.OFTEN;
                each.lasts = Faces.LONG;
                each.nose = head.isEmpty() ? null : head.get(0);
                each.skirt = skirt;
            }
        }
        return look;
    }

    private static Faces.Look plain(Skin skin, int[] shown, Set<Integer> glows, Set<Integer> shines) {
        Faces.Look look = new Faces.Look();
        look.picture = picture(skin, shown);
        int[] glow = only(shown, glows);
        look.glow = glow == null ? null : picture(skin, glow);
        look.shine = only(shown, shines);
        return look;
    }

    private static Identifier picture(Skin skin, int[] pixels) {
        BufferedImage image = new BufferedImage(64, 64, BufferedImage.TYPE_INT_ARGB);
        image.setRGB(0, 0, 64, 64, pixels, 0, 64);
        Identifier id = MinecraftClient.getInstance().getTextureManager().registerDynamicTexture("kestrel_skin",
                new NativeImageBackedTexture(image));
        skin.made.add(id);
        return id;
    }

    /** The colors in the box that a color of the marker picks. */
    private static Set<Integer> marked(int[] raw, int color) {
        Set<Integer> found = new HashSet<Integer>();
        for (int box = 0; box < 4; box++) {
            if ((raw[FREE[box * 2 + 1] * 64 + FREE[box * 2]] & 0xffffff) == color) {
                for (int i = 0; i < 64; i++) {
                    int pixel = raw[(16 + box * 8 + i / 8) * 64 + 56 + i % 8];
                    if (pixel >>> 24 != 0) {
                        found.add(pixel & 0xffffff);
                    }
                }
                return found;
            }
        }
        return found;
    }

    /** Only the pixels with these colors, or null if there are none. */
    private static int[] only(int[] shown, Set<Integer> colors) {
        int[] kept = new int[shown.length];
        boolean any = false;
        for (int i = 0; i < shown.length && !colors.isEmpty(); i++) {
            // What stands in the boxes is no part of the skin.
            if (shown[i] >>> 24 > 25 && colors.contains(shown[i] & 0xffffff) && !(i % 64 >= 56 && i / 64 >= 16 && i / 64 < 48)) {
                kept[i] = shown[i];
                any = true;
            }
        }
        return any ? kept : null;
    }

    private static int[] face(int[] shown, int[] raw, int from, int over) {
        int[] made = shown.clone();
        copy(raw, from, 0, made, 8, 8, 8, 8);
        boolean empty = true;
        for (int i = 0; i < 64; i++) {
            empty &= raw[i / 8 * 64 + over + i % 8] >>> 24 == 0;
        }
        if (!empty) {
            copy(raw, over, 0, made, 40, 8, 8, 8);
        }
        return made;
    }

    private static int[] eyes(int[] shown, int[] raw, int row, int rows, int x, int y) {
        int[] made = shown.clone();
        copy(raw, x, y, made, 8, 7 + row, 8, Math.min(rows, 9 - row));
        return made;
    }

    private static void copy(int[] from, int x, int y, int[] to, int atX, int atY, int wide, int tall) {
        for (int i = 0; i < wide * tall; i++) {
            to[(atY + i / wide) * 64 + atX + i % wide] = from[(y + i / wide) * 64 + x + i % wide];
        }
    }

    /** The jacket goes on over the legs, with what is at the top of the legs' outer layer. */
    private static ModelPart skirt(Skin skin, int[] raw, int[] shown, Set<Integer> glows) {
        int style = choice(raw, 1);
        int tall = choice(raw, 2);
        if (style == 0 || tall == 0) {
            return null;
        }
        int[] legs = new int[64 * 64];
        copy(raw, 0, 32, legs, 0, 32, 16, 16);
        copy(raw, 0, 48, legs, 0, 48, 16, 16);
        Identifier picture = picture(skin, legs);
        int[] glow = only(legs, glows);
        float out = (style - 1) % 4 >= 2 ? 0.5f : 0.25f;
        boolean top = style <= 4;
        List<float[]> sides = new ArrayList<float[]>();
        // Up, down, north, south, west and east. West is to the left of the player.
        Shapes.box(new float[] {-4 - out, 12.25f, -2 - out, 4 + out, tall, 4 + out * 2}, 0, new float[][] {
            top ? new float[] {8, 36, 4, 32} : null, null, {4, 36, 8, 36 + tall}, {12, 36, 16, 36 + tall}, null,
            {0, 36, 4, 36 + tall}}, 64, sides);
        Shapes.box(new float[] {0, 12.25f, -2 - out, 4 + out, tall, 4 + out * 2}, 0, new float[][] {
            top ? new float[] {8, 52, 4, 48} : null, null, {4, 52, 8, 52 + tall}, {12, 52, 16, 52 + tall},
            {8, 52, 12, 52 + tall}, null}, 64, sides);
        if (style % 2 == 0) {
            int[] nothing = new int[64 * 64];
            copy(nothing, 0, 0, shown, 0, 36, 16, tall);
            copy(nothing, 0, 0, shown, 0, 52, 16, tall);
            if (top) {
                copy(nothing, 0, 0, shown, 4, 32, 4, 4);
                copy(nothing, 0, 0, shown, 4, 48, 4, 4);
            }
        }
        return Shapes.made(sides, picture, glow == null ? null : picture(skin, glow));
    }

    /** Hangs the nose and the longer jacket on the model while it is drawn. Answers what to give to `off`. */
    static List<?>[] on(Object model, Faces.Look look) {
        if (!(model instanceof PlayerEntityModel) || look.nose == null && look.skirt == null) {
            return null;
        }
        PlayerEntityModel m = (PlayerEntityModel) model;
        List<?>[] before = {m.head.modelList, m.jacket.modelList};
        m.head.modelList = more(m.head.modelList, look.nose);
        m.jacket.modelList = more(m.jacket.modelList, look.skirt);
        return before;
    }

    @SuppressWarnings("unchecked")
    static void off(Object model, List<?>[] before) {
        if (before != null) {
            ((PlayerEntityModel) model).head.modelList = (List<ModelPart>) before[0];
            ((PlayerEntityModel) model).jacket.modelList = (List<ModelPart>) before[1];
        }
    }

    private static List<ModelPart> more(List<ModelPart> all, ModelPart one) {
        if (one == null) {
            return all;
        }
        List<ModelPart> made = all == null ? new ArrayList<ModelPart>() : new ArrayList<ModelPart>(all);
        made.add(one);
        return made;
    }

    /** The glint of enchanted things, only on these pixels and where it is now. */
    static Identifier shine(int[] pixels) {
        if (glint == null) {
            try {
                BufferedImage from = Packs.image(GLINT.getPath());
                glint = new int[64 * 64];
                for (int i = 0; i < glint.length; i++) {
                    glint[i] = from.getRGB(i % 64 * from.getWidth() / 64, i / 64 * from.getHeight() / 64) >> 8 & 255;
                }
            } catch (IOException missing) {
                glint = new int[64 * 64];
            }
        }
        if (shine == null) {
            shine = new NativeImageBackedTexture(64, 64);
            shineId = MinecraftClient.getInstance().getTextureManager().registerDynamicTexture("kestrel_shine", shine);
        }
        long now = System.currentTimeMillis();
        int first = (int) (now / 60 % 64);
        int second = (int) (now / 90 % 64);
        int[] to = shine.getPixels();
        for (int i = 0; i < pixels.length; i++) {
            int light = 0;
            if (pixels[i] != 0) {
                int x = i % 64;
                int y = i / 64;
                light = Math.min(255, glint[(y * 2 & 63) * 64 + (x * 2 + y + first & 63)]
                        + glint[(y * 2 & 63) * 64 + (x * 2 - y - second & 63)]);
            }
            // The same purple as on items.
            to[i] = 0xff000000 | light / 2 << 16 | light / 4 << 8 | light * 4 / 5;
        }
        shine.upload();
        return shineId;
    }
}
