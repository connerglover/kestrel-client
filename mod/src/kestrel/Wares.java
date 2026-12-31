package kestrel;

import com.google.common.collect.MapMaker;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.blaze3d.platform.GlStateManager;
import java.awt.Graphics2D;
import java.awt.image.BufferedImage;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Properties;
import java.util.Set;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.BufferBuilder;
import net.minecraft.client.render.Tessellator;
import net.minecraft.client.render.TextureStitcher;
import net.minecraft.client.render.VertexFormats;
import net.minecraft.client.render.entity.model.EntityModel;
import net.minecraft.client.render.item.ItemRenderer;
import net.minecraft.client.render.model.BakedModel;
import net.minecraft.client.render.model.BakedModelManager;
import net.minecraft.client.render.model.BakedQuad;
import net.minecraft.client.render.model.BakedQuadFactory;
import net.minecraft.client.render.model.BasicBakedModel;
import net.minecraft.client.render.model.ModelRotation;
import net.minecraft.client.render.model.json.BlockModel;
import net.minecraft.client.render.model.json.ItemModelGenerator;
import net.minecraft.client.render.model.json.ModelElement;
import net.minecraft.client.render.model.json.ModelElementFace;
import net.minecraft.client.resource.AnimationMetadata;
import net.minecraft.client.texture.Sprite;
import net.minecraft.client.texture.SpriteAtlasTexture;
import net.minecraft.enchantment.Enchantment;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.effect.StatusEffectInstance;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.item.PotionItem;
import net.minecraft.nbt.NbtCompound;
import net.minecraft.nbt.NbtElement;
import net.minecraft.nbt.NbtList;
import net.minecraft.nbt.NbtString;
import net.minecraft.util.Identifier;
import net.minecraft.util.math.Direction;
import net.minecraft.util.registry.Registry;
import org.lwjgl.opengl.GL11;

/**
 * Items that look different by their name, damage, enchantments or anything else they
 * carry, from the files in `cit` that OptiFine and MCPatcher read.
 */
public final class Wares {
    /** The names of the pictures on the game's sheet start with this. Kestrel's terrain doesn't need them. */
    static final String SHEET = "minecraft:cit#";
    private static final int ITEM = 0;
    private static final int ARMOR = 1;
    private static final int SHINE = 2;

    static final class Rule {
        int kind;
        String file = "";
        int weight;
        final Set<Item> items = new HashSet<Item>();
        /** By the name of the picture they replace, which is empty for all of them. */
        final Map<String, String> pictures = new LinkedHashMap<String, String>();
        final Map<String, String> models = new LinkedHashMap<String, String>();
        List<int[]> damage;
        boolean part;
        int mask;
        List<int[]> size;
        Set<Integer> spells;
        List<int[]> levels;
        final Map<String[], String> data = new LinkedHashMap<String[], String>();
        /** For potions that a folder names: the effect, and whether they are thrown. */
        String potion;
        boolean thrown;
        String blend;
        float speed;
        float turned;
        int layer;
        final Map<BakedModel, BakedModel> made = new IdentityHashMap<BakedModel, BakedModel>();
    }

    private static final class Known {
        Object data;
        int damage;
        int size;
        final Rule[] rules = new Rule[2];
        final boolean[] asked = new boolean[2];
    }

    private static List<Rule> all = Collections.emptyList();
    private static final Map<String, Sprite> SHEETS = new HashMap<String, Sprite>();
    private static final Map<String, JsonObject> MODELS = new HashMap<String, JsonObject>();
    private static Map<Object, Known> known = new MapMaker().weakKeys().makeMap();
    private static Map<BakedModel, String> names;
    private static ItemStack drawn;
    private static ItemStack worn;

    private Wares() {}

    // What the game asks for

    /** The shape that this item gets instead of its usual one. */
    public static Object model(Object model, Object stack) {
        if (all.isEmpty() || stack == null || model == null) {
            return model;
        }
        try {
            Rule rule = rule((ItemStack) stack, ITEM);
            if (rule == null) {
                return model;
            }
            BakedModel usual = (BakedModel) model;
            BakedModel made = rule.made.get(usual);
            if (made == null) {
                try {
                    made = make(rule, usual);
                } catch (Exception problem) {
                    made = usual;
                    Hooks.say("Left out the item " + rule.file + ". " + problem);
                }
                rule.made.put(usual, made);
                rule.made.put(made, made);
            }
            return made;
        } catch (Exception problem) {
            all = Collections.emptyList();
            Hooks.say("Items keep their usual looks. " + problem);
            return model;
        }
    }

    /** The game is about to draw this item, and maybe its shine after that. */
    static boolean any() {
        return !all.isEmpty();
    }

    public static void draws(Object stack) {
        drawn = (ItemStack) stack;
    }

    /** The same for a piece of armor. */
    public static void wears(Object who, int slot) {
        worn = all.isEmpty() ? null : ((LivingEntity) who).getArmorSlot(slot - 1);
    }

    static Identifier armor(Identifier usual, String path) {
        Rule rule = all.isEmpty() || worn == null ? null : rule(worn, ARMOR);
        if (rule == null) {
            return usual;
        }
        String own = rule.pictures.get(path.substring(path.lastIndexOf('/') + 1, path.length() - 4));
        own = own == null ? rule.pictures.get("") : own;
        return own == null ? usual : new Identifier(own);
    }

    /** The shine of an enchanted item. Answers whether a pack has one of its own for it. */
    public static boolean shine(Object renderer, Object model) {
        List<Rule> found = shines(drawn);
        if (found.isEmpty()) {
            return false;
        }
        GlStateManager.depthMask(false);
        GlStateManager.depthFunc(514);
        GlStateManager.disableLighting();
        Sprite sprite = ((BakedModel) model).getParticleSprite();
        float wide = 1 / Math.max(1e-4f, sprite.getMaxU() - sprite.getMinU());
        float high = 1 / Math.max(1e-4f, sprite.getMaxV() - sprite.getMinV());
        for (Rule each : found) {
            lay(each, wide, high);
            Reach.call(renderer, ItemRenderer.class, "a", new Class<?>[] {BakedModel.class, int.class}, model, -1);
            lift();
        }
        Skies.blend("alpha", 1);
        GlStateManager.blendFunc(770, 771);
        GlStateManager.enableLighting();
        GlStateManager.depthFunc(515);
        GlStateManager.depthMask(true);
        MinecraftClient.getInstance().getTextureManager().bindTexture(SpriteAtlasTexture.BLOCK_ATLAS_TEX);
        return true;
    }

    /** The same for armor that someone wears. */
    public static boolean shines(Object who, Object model, float a, float b, float c, float d, float e, float f) {
        List<Rule> found = shines(worn);
        if (found.isEmpty()) {
            return false;
        }
        GlStateManager.depthMask(false);
        GlStateManager.depthFunc(514);
        GlStateManager.disableLighting();
        for (Rule each : found) {
            lay(each, 1, 1);
            ((EntityModel) model).render((Entity) who, a, b, c, d, e, f);
            lift();
        }
        GlStateManager.blendFunc(770, 771);
        GlStateManager.disableBlend();
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.enableLighting();
        GlStateManager.depthFunc(515);
        GlStateManager.depthMask(true);
        return true;
    }

    private static void lay(Rule rule, float wide, float high) {
        MinecraftClient.getInstance().getTextureManager().bindTexture(new Identifier(rule.pictures.get("")));
        Skies.blend(rule.blend, 1);
        GlStateManager.matrixMode(GL11.GL_TEXTURE);
        GlStateManager.pushMatrix();
        GlStateManager.loadIdentity();
        GlStateManager.scale(wide, high, 1);
        GlStateManager.translate(rule.speed * (MinecraftClient.getTime() % 24000) / 24000f, 0, 0);
        GlStateManager.rotate(rule.turned, 0, 0, 1);
        GlStateManager.matrixMode(GL11.GL_MODELVIEW);
    }

    private static void lift() {
        GlStateManager.matrixMode(GL11.GL_TEXTURE);
        GlStateManager.popMatrix();
        GlStateManager.matrixMode(GL11.GL_MODELVIEW);
    }

    /** The best rule of every layer. */
    private static List<Rule> shines(ItemStack stack) {
        if (all.isEmpty() || stack == null) {
            return Collections.emptyList();
        }
        Map<Integer, Rule> found = new java.util.TreeMap<Integer, Rule>();
        for (Rule rule : all) {
            if (rule.kind == SHINE && !found.containsKey(rule.layer) && fits(rule, stack)) {
                found.put(rule.layer, rule);
            }
        }
        return new ArrayList<Rule>(found.values());
    }

    private static Rule rule(ItemStack stack, int kind) {
        Known about = known.get(stack);
        if (about == null || about.data != stack.getNbt() || about.damage != stack.getDamage() || about.size != stack.count) {
            about = new Known();
            about.data = stack.getNbt();
            about.damage = stack.getDamage();
            about.size = stack.count;
            known.put(stack, about);
        }
        if (!about.asked[kind]) {
            about.asked[kind] = true;
            for (Rule rule : all) {
                if (rule.kind == kind && fits(rule, stack)) {
                    about.rules[kind] = rule;
                    break;
                }
            }
        }
        return about.rules[kind];
    }

    // Which rule fits

    private static boolean fits(Rule r, ItemStack stack) {
        if (!r.items.isEmpty() && !r.items.contains(stack.getItem())) {
            return false;
        }
        if (r.potion != null) {
            return potion(r, stack);
        }
        if (r.damage != null) {
            int damage = r.mask == 0 ? stack.getDamage() : stack.getDamage() & r.mask;
            if (r.part) {
                damage = stack.getMaxDamage() == 0 ? 0 : damage * 100 / stack.getMaxDamage();
            }
            if (!Packs.in(r.damage, damage)) {
                return false;
            }
        }
        if (!Packs.in(r.size, stack.count)) {
            return false;
        }
        if ((r.spells != null || r.levels != null) && !enchanted(r, stack)) {
            return false;
        }
        for (Map.Entry<String[], String> each : r.data.entrySet()) {
            if (!says(stack.getNbt(), each.getKey(), 0, each.getValue())) {
                return false;
            }
        }
        return true;
    }

    private static boolean enchanted(Rule r, ItemStack stack) {
        NbtList spells = stack.getItem() == Items.ENCHANTED_BOOK && stack.getNbt() != null
                ? stack.getNbt().getList("StoredEnchantments", 10) : stack.getEnchantments();
        for (int i = 0; spells != null && i < spells.size(); i++) {
            NbtCompound one = spells.getCompound(i);
            if ((r.spells == null || r.spells.contains((int) one.getShort("id"))) && Packs.in(r.levels, one.getShort("lvl"))) {
                return true;
            }
        }
        return false;
    }

    private static boolean potion(Rule r, ItemStack stack) {
        int data = stack.getData();
        if (PotionItem.isThrowable(data) != r.thrown) {
            return false;
        }
        List<StatusEffectInstance> does = ((PotionItem) Items.POTION).getCustomPotionEffects(stack);
        if (does == null || does.isEmpty()) {
            return r.potion.equals(data == 0 ? "water" : "other");
        }
        StatusEffect first = StatusEffect.STATUS_EFFECTS[does.get(0).getEffectId()];
        return first != null && first.getTranslationKey().toLowerCase(Locale.ROOT).equals("potion." + r.potion);
    }

    /** Whether something in an item's data is what a rule wants. `*` stands for any of a list. */
    static boolean says(NbtElement in, String[] path, int at, String wanted) {
        if (at == path.length) {
            if (in == null) {
                return Packs.says(wanted, null);
            }
            String text = in instanceof NbtString ? ((NbtString) in).asString() : in.toString();
            if (in instanceof NbtElement.AbstractNbtNumber) {
                text = text.replaceAll("[bslfdL]$", "");
                if (wanted.startsWith("#")) {
                    return wanted.equalsIgnoreCase(String.format("#%06x", ((NbtElement.AbstractNbtNumber) in).intValue()));
                }
                if (wanted.startsWith("range:")) {
                    return Packs.in(Packs.ranges(wanted), ((NbtElement.AbstractNbtNumber) in).intValue());
                }
            }
            if (wanted.startsWith("raw:")) {
                return in.toString().equals(wanted.substring(4));
            }
            // Packs write names with their colors or without.
            boolean not = wanted.startsWith("!");
            String rule = not ? wanted.substring(1) : wanted;
            return not != (Packs.says(rule, text) || Packs.says(rule, text.replaceAll("\u00a7.", "")));
        }
        String step = path[at];
        if (in instanceof NbtCompound) {
            NbtCompound all = (NbtCompound) in;
            if (step.equals("*")) {
                for (String key : all.getKeys()) {
                    if (says(all.get(key), path, at + 1, wanted)) {
                        return true;
                    }
                }
                return false;
            }
            return says(all.contains(step) ? all.get(step) : null, path, at + 1, wanted);
        }
        if (in instanceof NbtList) {
            NbtList all = (NbtList) in;
            if (step.equals("count")) {
                return Packs.says(wanted, "" + all.size());
            }
            for (int i = 0; i < all.size(); i++) {
                if ((step.equals("*") || step.equals("" + i)) && says(all.get(i), path, at + 1, wanted)) {
                    return true;
                }
            }
            return !step.equals("*") && Packs.says(wanted, null);
        }
        return Packs.says(wanted, null);
    }

    // The files, while the game puts all pictures on one sheet

    static void stitch(TextureStitcher to, int mip) {
        all = Collections.emptyList();
        known = new MapMaker().weakKeys().makeMap();
        names = null;
        SHEETS.clear();
        MODELS.clear();
        List<Rule> found = new ArrayList<Rule>();
        for (String path : Packs.files("cit/", ".properties")) {
            try {
                Rule rule = rule(Packs.read(path), path);
                if (rule != null) {
                    found.add(rule);
                }
            } catch (Exception problem) {
                Hooks.say("Left out " + path + ". " + problem);
            }
        }
        for (int i = 0; i < 2; i++) {
            for (String path : Packs.files("cit/potion/" + (i == 0 ? "normal/" : "splash/"), ".png")) {
                Rule rule = new Rule();
                rule.items.add(Items.POTION);
                rule.thrown = i == 1;
                rule.potion = path.substring(path.lastIndexOf('/') + 1, path.length() - 4).toLowerCase(Locale.ROOT);
                rule.pictures.put("", path);
                rule.file = path;
                found.add(rule);
            }
        }
        Collections.sort(found, new Comparator<Rule>() {
            @Override
            public int compare(Rule a, Rule b) {
                return a.weight != b.weight ? (a.weight > b.weight ? -1 : 1) : a.file.compareTo(b.file);
            }
        });
        for (Rule rule : found) {
            if (rule.kind != ITEM) {
                continue;
            }
            for (String picture : rule.pictures.values()) {
                sheet(picture, to, mip);
            }
            for (String model : rule.models.values()) {
                textures(model, to, mip, 0);
            }
        }
        if (!found.isEmpty()) {
            Hooks.say("Items: " + found.size() + " rules from resource packs, with " + SHEETS.size() + " pictures.");
        }
        all = found;
    }

    private static Rule rule(Properties p, String path) throws IOException {
        Rule r = new Rule();
        r.file = path.substring(path.lastIndexOf('/') + 1, path.length() - 11);
        String kind = Packs.word(p, "type", "item").toLowerCase(Locale.ROOT);
        if (kind.equals("elytra") || Packs.word(p, "hand", "any").equals("off")) {
            return null; // This version has neither.
        }
        r.kind = kind.equals("armor") ? ARMOR : kind.equals("enchantment") ? SHINE : ITEM;
        String[] items = Packs.words(p, "items");
        items = items == null ? Packs.words(p, "matchItems") : items;
        if (items == null && r.kind != SHINE) {
            items = new String[] {r.file};
        }
        for (String word : items == null ? new String[0] : items) {
            Item item = word.matches("\\d+") ? Item.byRawId(Integer.parseInt(word)) : Item.REGISTRY.get(new Identifier(word));
            if (item != null) {
                r.items.add(item);
            }
        }
        if (items != null && r.items.isEmpty()) {
            return null; // Such as items of newer versions.
        }
        for (String key : p.stringPropertyNames()) {
            String value = p.getProperty(key).trim();
            boolean picture = key.equals("texture") || key.startsWith("texture.") || key.equals("tile") || key.startsWith("tile.");
            if (picture || key.equals("model") || key.startsWith("model.")) {
                String own = Packs.place(value, path, picture ? ".png" : ".json");
                if (own == null && !picture) {
                    own = Packs.place("models/" + value, path, ".json");
                }
                if (own == null) {
                    Hooks.say(path + " names something that is missing, " + value);
                    continue;
                }
                String of = key.indexOf('.') < 0 ? "" : key.substring(key.indexOf('.') + 1);
                of = of.substring(of.lastIndexOf('/') + 1);
                (picture ? r.pictures : r.models).put(of, own);
            } else if (key.startsWith("nbt.")) {
                r.data.put(key.substring(4).split("\\."), value);
            }
        }
        if (r.pictures.isEmpty() && r.models.isEmpty()) {
            String own = Packs.place("./" + r.file, path, ".png");
            if (own == null) {
                throw new IOException("It has no picture");
            }
            r.pictures.put("", own);
        }
        if (r.kind == SHINE && !r.pictures.containsKey("")) {
            throw new IOException("It has no picture");
        }
        String damage = Packs.word(p, "damage", "");
        r.part = damage.contains("%");
        r.damage = Packs.ranges(damage.replace("%", ""));
        r.mask = Packs.number(p, "damageMask", 0);
        r.size = Packs.ranges(p.getProperty("stackSize"));
        String[] spells = Packs.words(p, "enchantments");
        spells = spells == null ? Packs.words(p, "enchantmentIDs") : spells;
        if (spells != null) {
            r.spells = new HashSet<Integer>();
            for (String word : spells) {
                Enchantment one = word.matches("\\d+") ? Enchantment.byRawId(Integer.parseInt(word)) : Enchantment.getByName(word);
                r.spells.add(one == null ? -1 : one.id);
            }
        }
        r.levels = Packs.ranges(p.getProperty("enchantmentLevels"));
        r.weight = Packs.number(p, "weight", 0);
        r.blend = Packs.word(p, "blend", "add").toLowerCase(Locale.ROOT);
        r.speed = Float.parseFloat(Packs.word(p, "speed", "0"));
        r.turned = Float.parseFloat(Packs.word(p, "rotation", "0"));
        r.layer = Packs.number(p, "layer", 0);
        return r;
    }

    /** Put a picture on the sheet, moving if it does. */
    private static void sheet(String path, TextureStitcher to, int mip) {
        if (!SHEETS.containsKey(path)) {
            SHEETS.put(path, sprite(SHEET + path, path, to, mip));
        }
    }

    /** The files of the pictures that items got here, with the names they have on the sheet. */
    static Map<String, String> sheets() {
        Map<String, String> found = new HashMap<String, String>();
        for (Map.Entry<String, Sprite> each : SHEETS.entrySet()) {
            if (each.getValue() != null) {
                found.put(SHEET + each.getKey(), each.getKey());
            }
        }
        return found;
    }

    /** A picture of any size on the sheet, or null when it can't be read. */
    static Sprite sprite(String name, String path, TextureStitcher to, int mip) {
        try {
            BufferedImage picture = Packs.image(path);
            AnimationMetadata moves = MinecraftClient.getInstance().getResourceManager().getResource(new Identifier(path))
                    .getMetadata("animation");
            int wide = picture.getWidth();
            int high = picture.getHeight();
            int fine = 1 << mip;
            // Smaller copies for far away need sizes that can be halved.
            int side = Math.max(fine, ((moves == null ? Math.max(wide, high) : wide) + fine - 1) / fine * fine);
            int tall = moves == null ? side : (int) ((long) high * side / wide);
            if (side != wide || tall != high) {
                BufferedImage fits = new BufferedImage(side, tall, BufferedImage.TYPE_INT_ARGB);
                Graphics2D draw = fits.createGraphics();
                draw.drawImage(picture, 0, 0, side, tall, null);
                draw.dispose();
                picture = fits;
            }
            Sprite made = new Sprite(name) {};
            BufferedImage[] sizes = new BufferedImage[mip + 1];
            sizes[0] = picture;
            made.method_7009(sizes, moves);
            made.method_7013(mip);
            to.add(made);
            return made;
        } catch (Exception problem) {
            Hooks.say("Left out " + path + ". " + problem);
            return null;
        }
    }

    /** The glowing parts of the item that was just drawn, over it and as bright as by day. */
    public static void glow(Object model) {
        List<BakedQuad> lit = Connect.glowing((BakedModel) model);
        if (lit.isEmpty()) {
            return;
        }
        Faces.lit(new Lit(lit));
    }

    private static final class Lit implements Runnable {
        private final List<BakedQuad> quads;

        Lit(List<BakedQuad> quads) {
            this.quads = quads;
        }

        @Override
        public void run() {
            Tessellator all = Tessellator.getInstance();
            BufferBuilder to = all.getBuffer();
            to.begin(7, VertexFormats.BLOCK_NORMALS);
            for (BakedQuad quad : quads) {
                to.putArray(quad.getVertexData());
                to.putQuadColor(-1);
                to.putNormal(quad.getFace().getOffsetX(), quad.getFace().getOffsetY(), quad.getFace().getOffsetZ());
            }
            all.draw();
        }
    }

    /** The pictures that a pack's own shape needs, and those of the shapes it is made from. */
    private static void textures(String model, TextureStitcher to, int mip, int deep) {
        JsonObject read = shape(model);
        if (read == null || deep > 16) {
            return;
        }
        if (read.has("textures")) {
            for (Map.Entry<String, JsonElement> each : read.getAsJsonObject("textures").entrySet()) {
                String own = own(each.getValue().getAsString(), model);
                if (own != null) {
                    sheet(own, to, mip);
                }
            }
        }
        if (read.has("parent")) {
            String next = parent(read.get("parent").getAsString(), model);
            if (next.startsWith(Packs.ROOTS[0]) || next.startsWith(Packs.ROOTS[1])) {
                textures(next, to, mip, deep + 1);
            }
        }
    }

    /** A picture that only the pack's own files name, or null for one of the game's. */
    private static String own(String name, String by) {
        if (name.startsWith("#")) {
            return null;
        }
        String found = Packs.place(name, by, ".png");
        return found != null && !found.startsWith("textures/blocks/") && !found.startsWith("textures/items/") ? found : null;
    }

    private static String parent(String name, String by) {
        if (name.contains("builtin/")) {
            return name.substring(name.indexOf("builtin/"));
        }
        String usual = "models/" + (name.startsWith("minecraft:") ? name.substring(10) : name) + ".json";
        if (!name.startsWith(".") && Packs.exists(usual)) {
            return usual;
        }
        String found = Packs.place(name, by, ".json");
        return found == null ? usual : found;
    }

    private static JsonObject shape(String path) {
        if (!MODELS.containsKey(path)) {
            JsonObject read = null;
            try {
                InputStream in = Packs.open(path);
                try {
                    read = new JsonParser().parse(new InputStreamReader(in, "UTF-8")).getAsJsonObject();
                } finally {
                    in.close();
                }
            } catch (Exception problem) {
                Hooks.say("Left out the shape " + path + ". " + problem);
            }
            MODELS.put(path, read);
        }
        return MODELS.get(path);
    }

    // The shapes

    /** A shape as the game keeps them, whose parents are read the same way. */
    private static final class Chain {
        BlockModel model;
        boolean flat;
        final Map<String, String> textures = new LinkedHashMap<String, String>();
    }

    private static Chain chain(String path, int deep) {
        Chain out = new Chain();
        if (path.startsWith("builtin/") || deep > 16) {
            out.flat = path.equals("builtin/generated");
            out.model = BlockModel.create("{\"elements\":[{\"from\":[0,0,0],\"to\":[16,16,16],"
                    + "\"faces\":{\"down\":{\"uv\":[0,0,16,16],\"texture\":\"\"}}}]}");
            return out;
        }
        JsonObject read = shape(path);
        if (read == null) {
            return null;
        }
        JsonObject copy = new JsonParser().parse(read.toString()).getAsJsonObject();
        Chain above = copy.has("parent") ? chain(parent(copy.get("parent").getAsString(), path), deep + 1) : null;
        if (copy.has("parent") && above == null) {
            return null;
        }
        if (above != null) {
            out.flat = above.flat && !copy.has("elements");
            out.textures.putAll(above.textures);
            if (copy.has("elements")) {
                copy.remove("parent"); // The game allows only one of them.
            }
        }
        if (copy.has("textures")) {
            JsonObject named = copy.getAsJsonObject("textures");
            for (Map.Entry<String, JsonElement> each : read.getAsJsonObject("textures").entrySet()) {
                String own = own(each.getValue().getAsString(), path);
                String name = own == null ? each.getValue().getAsString() : "cit#" + own;
                named.addProperty(each.getKey(), name);
                out.textures.put(each.getKey(), name);
            }
        }
        out.model = BlockModel.create(copy.toString());
        if (above != null && copy.has("parent")) {
            Reach.set(out.model, BlockModel.class, "d", above.model);
        }
        return out;
    }

    private static BakedModel make(Rule rule, BakedModel usual) {
        String name = names().get(usual);
        if (name == null) {
            return usual;
        }
        String own = rule.models.get(name);
        own = own == null ? rule.models.get("") : own;
        // A pack may have a shape for the whole bow only, or one for each step of drawing it.
        if (own != null && rule.pictures.isEmpty() || rule.models.containsKey(name)) {
            Chain chain = chain(own, 0);
            return chain == null ? usual : bake(chain, chain.model, true);
        }
        Chain chain = chain(own == null ? "models/item/" + name + ".json" : own, 0);
        if (chain == null || chain.textures.isEmpty()) {
            return usual;
        }
        JsonObject with = new JsonObject();
        JsonObject named = new JsonObject();
        boolean changed = false;
        for (Map.Entry<String, String> each : chain.textures.entrySet()) {
            String now = each.getValue();
            String picture = rule.pictures.get(now.substring(now.lastIndexOf('/') + 1));
            picture = picture == null ? rule.pictures.get(name) : picture;
            picture = picture == null ? rule.pictures.get("") : picture;
            if (picture != null && SHEETS.get(picture) != null && !now.startsWith("#")) {
                named.addProperty(each.getKey(), "cit#" + picture);
                changed = true;
            }
        }
        if (!changed) {
            return usual;
        }
        if (rule.potion != null) {
            // The picture is the whole bottle, without another one below it.
            chain = chain("models/item/apple.json", 0);
            named = new JsonObject();
            named.addProperty("layer0", "cit#" + rule.pictures.get(""));
        }
        with.addProperty("parent", "builtin/generated");
        with.add("textures", named);
        BlockModel child = BlockModel.create(with.toString());
        Reach.set(child, BlockModel.class, "d", chain.model);
        return bake(chain, child, rule.potion == null);
    }

    private static BakedModel bake(Chain chain, BlockModel model, boolean tints) {
        SpriteAtlasTexture atlas = MinecraftClient.getInstance().getSpriteAtlasTexture();
        BlockModel shape = chain.flat ? new ItemModelGenerator().method_10065(atlas, model) : model;
        if (shape == null) {
            shape = model;
        }
        BasicBakedModel.Builder made = new BasicBakedModel.Builder(shape);
        made.setParticle(sprite(atlas, shape, "particle"));
        BakedQuadFactory quads = new BakedQuadFactory();
        for (Object one : shape.getElements()) {
            ModelElement element = (ModelElement) one;
            for (Object side : element.faces.keySet()) {
                ModelElementFace face = (ModelElementFace) element.faces.get(side);
                BakedQuad quad = quads.bake(element.from, element.to, face, sprite(atlas, shape, face.textureId), (Direction) side,
                        ModelRotation.X0_Y0, element.rotation, false, element.shade);
                quad = tints ? quad : new BakedQuad(quad.getVertexData(), -1, quad.getFace());
                if (face.cullFace == null) {
                    made.addQuad(quad);
                } else {
                    made.addQuad(face.cullFace, quad);
                }
            }
        }
        return made.build();
    }

    private static Sprite sprite(SpriteAtlasTexture atlas, BlockModel shape, String name) {
        return atlas.getSprite(new Identifier(shape.resolveTexture(name)).toString());
    }

    /** What the game's own shapes are called, such as `bow_pulling_0`. */
    private static Map<BakedModel, String> names() {
        if (names == null) {
            Map<BakedModel, String> found = new IdentityHashMap<BakedModel, String>();
            BakedModelManager shapes = MinecraftClient.getInstance().getItemRenderer().getModels().getModelManager();
            Registry<?, ?> kept = Reach.get(shapes, BakedModelManager.class, "a");
            for (Object id : ((net.minecraft.util.registry.MutableRegistry<?, ?>) kept).keySet()) {
                if (id.toString().endsWith("#inventory")) {
                    @SuppressWarnings("unchecked")
                    Object model = ((Registry<Object, Object>) kept).get(id);
                    found.put((BakedModel) model, ((Identifier) id).getPath());
                }
            }
            names = found;
        }
        return names;
    }
}
