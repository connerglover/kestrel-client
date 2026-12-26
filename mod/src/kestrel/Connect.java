package kestrel;

import java.awt.image.BufferedImage;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Properties;
import java.util.TreeSet;
import java.util.concurrent.ConcurrentHashMap;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import javax.imageio.ImageIO;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.BufferBuilder;
import net.minecraft.client.render.RenderLayer;
import net.minecraft.client.render.TextureStitcher;
import net.minecraft.client.render.block.BlockModelShapes;
import net.minecraft.client.render.model.BakedModel;
import net.minecraft.client.render.model.BakedQuad;
import net.minecraft.client.render.model.BasicBakedModel;
import net.minecraft.client.resource.AnimationMetadata;
import net.minecraft.client.resource.FallbackResourceManager;
import net.minecraft.client.texture.Sprite;
import net.minecraft.client.texture.SpriteAtlasTexture;
import net.minecraft.resource.AbstractFileResourcePack;
import net.minecraft.resource.ReloadableResourceManagerImpl;
import net.minecraft.resource.Resource;
import net.minecraft.resource.ResourceManager;
import net.minecraft.util.Identifier;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Direction;
import net.minecraft.util.math.MathHelper;
import net.minecraft.world.BlockView;

/**
 * Joins the pictures of blocks that stand together. Glass does it by itself, and
 * resource packs bring rules of their own in the files that OptiFine reads. The
 * right pieces go into the block's shape before the game builds its terrain, so
 * every shader gets them.
 */
public final class Connect {
    /** Most graphics cards keep this many pictures in one texture. See tiles.rs. */
    private static final int MOST = 2048;
    private static final String PACKS = "assets/minecraft/";
    private static final String BLOCKS = "minecraft:blocks/";
    private static final Pattern NUMBERS = Pattern.compile("(\\d+)(?:-(\\d+))?");
    private static final Direction[] SIDES = Direction.values();
    private static final String[] COLORS = {"", "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink",
        "gray", "silver", "cyan", "purple", "blue", "brown", "green", "red", "black"};
    /**
     * What each of the 47 pieces is joined to, read from the template in OptiFine's
     * documentation: left 1, right 2, up 4, down 8, and the corners up left 16, up
     * right 32, down left 64 and down right 128.
     */
    private static final int[] PIECES = {0, 2, 3, 1, 10, 9, 14, 11, 47, 143, 95, 63, 8, 138, 203, 73, 6, 5, 7, 13, 31,
        79, 207, 175, 12, 174, 255, 93, 142, 75, 46, 139, 127, 191, 111, 159, 4, 38, 55, 21, 39, 29, 23, 77, 223, 239, 15};
    private static final byte[] PIECE = new byte[256];

    static {
        for (int i = 0; i < PIECES.length; i++) {
            PIECE[PIECES[i]] = (byte) i;
        }
    }

    private static final BakedQuad[] NONE = {};

    static volatile boolean on = true;
    private static volatile All now;

    private Connect() {}

    private enum Way { CTM, COMPACT, HORIZONTAL, VERTICAL, TOP, RANDOM, REPEAT, FIXED, INNER }

    static final class Rule {
        int id;
        Way way;
        String file = "";
        int weight;
        /** A piece that is missing leaves the block's own picture. */
        Sprite[] tiles;
        final List<String> pictures = new ArrayList<String>();
        /** For each block, one bit for each of its 16 kinds. */
        final Map<Block, Integer> blocks = new HashMap<Block, Integer>();
        boolean byPicture;
        /** Only the same kind of the same block belongs together. */
        boolean sameKind;
        boolean seams;
        int faces = 63;
        int wide = 1;
        int high = 1;
        int[] odds;
        int turns = 1;
        int low = Integer.MIN_VALUE;
        int top = Integer.MAX_VALUE;
        List<String> biomes;
    }

    /** One face of a shape, and where its picture points in the world. */
    private static final class Cut {
        Sprite sprite;
        Rule[] rules = {};
        Direction across;
        Direction down;
        float[] place = new float[4];
        /** How often a natural picture is turned and flipped: 0 or 1, 2 or 4 ways, and 8 more with a flip. */
        int turns;
        Sprite glow;
        final Map<Integer, BakedQuad[]> made = new ConcurrentHashMap<Integer, BakedQuad[]>();
    }

    /** A side that shines by itself. */
    private static final class Lit extends BakedQuad {
        Lit(int[] data, Direction face) {
            super(data, -1, face);
        }
    }

    private static final class All {
        final Map<String, Integer> turns = new HashMap<String, Integer>();
        /** Where the pictures of rules come from, and the glowing part of each picture. */
        final Map<String, String> files = new HashMap<String, String>();
        final Map<String, Sprite> glows = new HashMap<String, Sprite>();
        final Map<Block, Boolean> lit = new ConcurrentHashMap<Block, Boolean>();
        final Map<BakedModel, List<BakedQuad>> items = new HashMap<BakedModel, List<BakedQuad>>();
        Meadow meadow;
        final Map<String, List<Rule>> pictures = new HashMap<String, List<Rule>>();
        final Map<Block, List<Rule>> blocks = new HashMap<Block, List<Rule>>();
        final Map<BakedQuad, Cut> cuts = new ConcurrentHashMap<BakedQuad, Cut>();
        final Map<BakedModel, Boolean> touched = new ConcurrentHashMap<BakedModel, Boolean>();
        Sprite[] sheet;
        int wide;
        int high;
        int cell;
        int added;
        int rules;
        BlockModelShapes shapes;
    }

    /** Instead of the game's own call that places all pictures on one sheet. */
    public static void stitch(Object stitcher, Object atlas, Object resources) {
        Layers.forget();
        Packs.forget();
        TextureStitcher to = (TextureStitcher) stitcher;
        now = null;
        All all = new All();
        try {
            Map<?, ?> known = Reach.get(atlas, SpriteAtlasTexture.class, "j");
            all.added = known.size();
            int mip = Reach.<Integer>get(atlas, SpriteAtlasTexture.class, "n");
            List<Rule> rules = packed(all, to, mip, (ResourceManager) resources);
            glass(all, to, mip, (ResourceManager) resources);
            if (!rules.isEmpty()) {
                Hooks.say("Connected textures: " + rules.size() + " rules from resource packs.");
            }
        } catch (Exception problem) {
            Hooks.say("Could not read connected textures. " + problem);
        }
        try {
            Wares.stitch(to, Reach.<Integer>get(atlas, SpriteAtlasTexture.class, "n"));
        } catch (RuntimeException problem) {
            Hooks.say("Items keep their usual looks. " + problem);
        }
        try {
            if (Packs.any()) {
                glows(all, to, atlas);
                natural(all);
                all.meadow = Meadow.read();
            }
        } catch (Exception problem) {
            Hooks.say("Could not read all looks of blocks. " + problem);
        }
        Tints.load();
        to.stitch();
        all.wide = to.getWidth();
        all.high = to.getHeight();
        List<?> sprites = to.getStitchedSprites();
        int least = 16;
        for (Object one : sprites) {
            least = Math.min(least, Math.min(((Sprite) one).getWidth(), ((Sprite) one).getHeight()));
        }
        all.cell = Math.max(1, Integer.highestOneBit(least));
        int row = (all.wide + all.cell - 1) / all.cell;
        all.sheet = new Sprite[row * ((all.high + all.cell - 1) / all.cell)];
        for (Object one : sprites) {
            Sprite s = (Sprite) one;
            for (int y = s.getY() / all.cell; y * all.cell < s.getY() + s.getHeight(); y++) {
                Arrays.fill(all.sheet, y * row + s.getX() / all.cell,
                        y * row + (s.getX() + s.getWidth() - 1) / all.cell + 1, s);
            }
        }
        if (all.meadow != null) {
            all.meadow.find(sprites);
        }
        now = all;
    }

    /** The glowing parts of all pictures so far. */
    private static void glows(All all, TextureStitcher to, Object atlas) {
        int mip = Reach.<Integer>get(atlas, SpriteAtlasTexture.class, "n");
        Map<String, String> files = Wares.sheets();
        files.putAll(all.files);
        for (Object name : Reach.<Map<?, ?>>get(atlas, SpriteAtlasTexture.class, "j").keySet()) {
            String own = String.valueOf(name);
            if (own.startsWith("minecraft:")) {
                files.put(own, "textures/" + own.substring(10) + ".png");
            }
        }
        for (Map.Entry<String, String> each : files.entrySet()) {
            String file = each.getValue();
            String over = file.substring(0, file.length() - 4) + Packs.glows() + ".png";
            if (Packs.exists(over)) {
                Sprite made = Wares.sprite(each.getKey() + "#glow", over, to, mip);
                if (made != null) {
                    all.glows.put(each.getKey(), made);
                    all.added++;
                }
            }
        }
    }

    private static void natural(All all) {
        Properties p = Packs.only("natural.properties");
        if (p == null) {
            return;
        }
        for (Object key : p.keySet()) {
            String way = p.getProperty(String.valueOf(key)).trim();
            int turns = way.startsWith("4") ? 4 : way.startsWith("2") ? 2 : 1;
            if (way.endsWith("F")) {
                turns += 8;
            }
            if (turns > 1) {
                all.turns.put(picture(String.valueOf(key)), turns);
            }
        }
    }

    /** Glowing parts lie over a block, which only works where pictures can have holes. */
    public static Object layer(Object of) {
        Block block = (Block) of;
        RenderLayer usual = block.getRenderLayerType();
        All all = now;
        if (all == null || all.glows.isEmpty() || usual != RenderLayer.SOLID) {
            return usual;
        }
        Boolean lit = all.lit.get(block);
        if (lit == null) {
            lit = false;
            for (int kind = 0; !lit && kind < 16; kind++) {
                try {
                    BakedModel model = shapes(all).getBakedModel(block.stateFromData(kind));
                    for (int i = 0; i <= SIDES.length; i++) {
                        for (BakedQuad quad : quads(i < SIDES.length ? model.getByDirection(SIDES[i]) : model.getQuads())) {
                            Cut cut = cut(all, quad);
                            lit |= cut.glow != null || lit(all, Arrays.asList(cut.rules));
                        }
                    }
                } catch (RuntimeException unknown) {
                    // This block doesn't have so many kinds.
                }
            }
            lit |= all.blocks.containsKey(block) && lit(all, all.blocks.get(block));
            all.lit.put(block, lit);
        }
        return lit ? RenderLayer.CUTOUT_MIPPED : usual;
    }

    private static boolean lit(All all, List<Rule> rules) {
        for (Rule rule : rules) {
            for (int i = 0; rule.tiles != null && i < rule.tiles.length; i++) {
                if (rule.tiles[i] != null && all.glows.containsKey(rule.tiles[i].getName())) {
                    return true;
                }
            }
        }
        return false;
    }

    /** Just before a side goes to its place: one that glows gets all light and no shade. */
    public static void shine(Object to, double x, double y, double z, Object quad) {
        BufferBuilder all = (BufferBuilder) to;
        if (quad instanceof Lit) {
            all.faceTexture2(240 << 16 | 240, 240 << 16 | 240, 240 << 16 | 240, 240 << 16 | 240);
            all.putQuadColor(1F, 1F, 1F);
        }
        all.postProcessFacePosition(x, y, z);
    }

    /** What glows on an item. */
    static List<BakedQuad> glowing(BakedModel model) {
        All all = now;
        if (all == null || all.glows.isEmpty()) {
            return Collections.emptyList();
        }
        List<BakedQuad> found = all.items.get(model);
        if (found == null) {
            found = new ArrayList<BakedQuad>();
            for (int i = 0; i <= SIDES.length; i++) {
                for (BakedQuad quad : quads(i < SIDES.length ? model.getByDirection(SIDES[i]) : model.getQuads())) {
                    BakedQuad lit = lit(all, quad);
                    if (lit != null) {
                        found.add(lit);
                    }
                }
            }
            all.items.put(model, found);
        }
        return found;
    }

    /** The same side with only what glows, or null. */
    private static BakedQuad lit(All all, BakedQuad quad) {
        Cut cut = cut(all, quad);
        if (cut.glow == null) {
            return null;
        }
        BakedQuad[] made = cut.made.get(-1);
        if (made == null) {
            Sprite from = cut.sprite;
            int[] data = quad.getVertexData().clone();
            for (int i = 0; i < 4; i++) {
                float x = (at(data, i, 4) - from.getMinU()) / (from.getMaxU() - from.getMinU());
                float y = (at(data, i, 5) - from.getMinV()) / (from.getMaxV() - from.getMinV());
                picture(data, i, cut.glow, x, y);
            }
            cut.made.put(-1, made = new BakedQuad[] {new Lit(data, quad.getFace())});
        }
        return made[0];
    }

    private static void picture(int[] data, int corner, Sprite with, float x, float y) {
        data[corner * 7 + 4] = Float.floatToRawIntBits(with.getMinU() + (with.getMaxU() - with.getMinU()) * x);
        data[corner * 7 + 5] = Float.floatToRawIntBits(with.getMinV() + (with.getMaxV() - with.getMinV()) * y);
    }

    /** The picture of this side turned or flipped, as its place says. */
    private static BakedQuad turned(Cut cut, BakedQuad quad, BlockPos at) {
        if (cut.turns < 2 || quad.getFace() == null) {
            return quad;
        }
        int drawn = (int) (mixed(at, quad.getFace().getId()) >>> 33);
        int turns = cut.turns & 7;
        int turn = (drawn & 3) % turns * (4 / turns);
        boolean flip = cut.turns > 7 && (drawn & 4) != 0;
        if (turn == 0 && !flip) {
            return quad;
        }
        Integer key = -2 - turn - (flip ? 4 : 0);
        BakedQuad[] made = cut.made.get(key);
        if (made == null) {
            Sprite from = cut.sprite;
            int[] data = quad.getVertexData().clone();
            for (int i = 0; i < 4; i++) {
                float x = (at(data, i, 4) - from.getMinU()) / (from.getMaxU() - from.getMinU());
                float y = (at(data, i, 5) - from.getMinV()) / (from.getMaxV() - from.getMinV());
                x = flip ? 1 - x : x;
                for (int t = 0; t < turn; t++) {
                    float old = x;
                    x = y;
                    y = 1 - old;
                }
                picture(data, i, from, x, y);
            }
            cut.made.put(key, made = new BakedQuad[] {new BakedQuad(data, quad.getColorIndex(), quad.getFace())});
        }
        return made[0];
    }

    private static long mixed(BlockPos at, int side) {
        long mixed = MathHelper.hashCode(at) ^ side * 0x9E3779B97F4A7C15L;
        return (mixed ^ mixed >>> 31) * 0x94D049BB133111EBL;
    }

    /** Grass and the like, whose sides are green down to the block that goes on below them. */
    private static final class Meadow {
        private static final String[] NAMES = {"grass_top", "mycelium_top", "dirt_podzol_top", "snow", "grass_side"};
        private static final String[] KEYS = {"grass", "mycelium", "podzol", "snow", "grass_side"};
        private static final Block GRASS = Block.get("grass");
        private static final Block MYCELIUM = Block.get("mycelium");
        private static final Block DIRT = Block.get("dirt");
        private static final Block SNOW = Block.get("snow");
        private static final Block LAYER = Block.get("snow_layer");
        final boolean[] on = new boolean[6];
        final String[] names = new String[5];
        final Sprite[] sprites = new Sprite[5];
        boolean layers;

        static Meadow read() {
            Properties p = Packs.only("bettergrass.properties");
            if (p == null) {
                return null;
            }
            Meadow made = new Meadow();
            for (int i = 0; i < 3; i++) {
                made.on[i] = !p.getProperty(KEYS[i], "true").trim().equals("false");
                made.on[i + 3] = !p.getProperty(KEYS[i] + ".snow", "true").trim().equals("false");
            }
            made.layers = p.getProperty("grass.multilayer", "").trim().equals("true");
            for (int i = 0; i < 5; i++) {
                made.names[i] = picture(p.getProperty("texture." + KEYS[i], NAMES[i]).trim());
            }
            return made;
        }

        void find(List<?> all) {
            for (Object one : all) {
                String name = ((Sprite) one).getName();
                for (int i = 0; i < 5; i++) {
                    if (name.equals(names[i]) || sprites[i] == null && name.equals(BLOCKS + NAMES[i])) {
                        sprites[i] = (Sprite) one;
                    }
                }
            }
        }

        private static int kind(BlockState state) {
            Block block = state.getBlock();
            return block == GRASS ? 0 : block == MYCELIUM ? 1 : block == DIRT && (block.getData(state) & 3) == 2 ? 2 : -1;
        }

        private static boolean snow(BlockView in, BlockPos at) {
            Block block = in.getBlockState(at).getBlock();
            return block == SNOW || block == LAYER;
        }

        /** The pictures of a side, or null for the usual ones. */
        Sprite[] side(BlockState own, BlockView in, BlockPos at, Direction face) {
            int kind = face.getOffsetY() != 0 ? -1 : kind(own);
            if (kind < 0) {
                return null;
            }
            BlockPos beside = at.offset(face);
            if (snow(in, at.up())) {
                return on[kind + 3] && snow(in, beside) ? new Sprite[] {sprites[3]} : null;
            }
            if (!on[kind] || kind(in.getBlockState(beside.down())) != kind || snow(in, beside)) {
                return null;
            }
            return kind == 0 && layers ? new Sprite[] {sprites[4], sprites[0]} : new Sprite[] {sprites[kind]};
        }
    }

    private static List<BakedQuad> meadow(All all, List<BakedQuad> old, BlockState own, BlockView in, BlockPos at,
            Direction side) {
        Sprite[] with = all.meadow == null || old.isEmpty() ? null : all.meadow.side(own, in, at, side);
        if (with == null) {
            return old;
        }
        BakedQuad quad = old.get(0);
        Cut cut = cut(all, quad);
        if (cut.across == null || with[0] == null || with[with.length - 1] == null) {
            return old;
        }
        BakedQuad[] made = cut.made.get(with[0] == all.meadow.sprites[3] ? -10 : -11);
        if (made == null) {
            made = new BakedQuad[with.length];
            for (int i = 0; i < with.length; i++) {
                BakedQuad one = part(quad, cut, with[i], 0, 1, 0, 1);
                made[i] = new BakedQuad(one.getVertexData(), with[i] == all.meadow.sprites[0] ? 0 : -1, one.getFace());
            }
            cut.made.put(with[0] == all.meadow.sprites[3] ? -10 : -11, made);
        }
        return Arrays.asList(made);
    }

    private static Sprite add(All all, TextureStitcher to, int mip, String name, BufferedImage picture)
            throws IOException {
        int edge = picture.getWidth();
        if (all.added >= MOST || edge != picture.getHeight() || Integer.lowestOneBit(edge) < 1 << mip) {
            return null;
        }
        Sprite made = new Sprite(name) {};
        BufferedImage[] sizes = new BufferedImage[mip + 1];
        sizes[0] = picture;
        made.method_7009(sizes, (AnimationMetadata) null);
        made.method_7013(mip);
        to.add(made);
        all.added++;
        return made;
    }

    /** The upper square, since pieces don't move. */
    private static BufferedImage read(ResourceManager from, String path) throws IOException {
        Resource found = from.getResource(new Identifier(path));
        InputStream in = found.getInputStream();
        try {
            BufferedImage read = ImageIO.read(in);
            if (read == null) {
                throw new IOException(path + " isn't a picture.");
            }
            int edge = Math.min(read.getWidth(), read.getHeight());
            BufferedImage out = new BufferedImage(edge, edge, BufferedImage.TYPE_INT_ARGB);
            out.setRGB(0, 0, edge, edge, read.getRGB(0, 0, edge, edge, null, 0, edge), 0, edge);
            return out;
        } finally {
            in.close();
        }
    }

    /** The five pieces of clear glass, made from the pack's own picture. */
    private static void glass(All all, TextureStitcher to, int mip, ResourceManager from) {
        for (String color : COLORS) {
            String name = color.isEmpty() ? "glass" : "glass_" + color;
            Rule edge = new Rule();
            edge.way = Way.INNER;
            edge.pictures.add(BLOCKS + (color.isEmpty() ? "glass_pane_top" : "glass_pane_top_" + color));
            list(all, edge);
            if (all.pictures.containsKey(BLOCKS + name)) {
                continue;
            }
            try {
                BufferedImage own = read(from, "textures/blocks/" + name + ".png");
                Rule rule = new Rule();
                rule.way = Way.COMPACT;
                rule.sameKind = true;
                rule.tiles = new Sprite[5];
                for (int i = 1; i < 5; i++) {
                    rule.tiles[i] = add(all, to, mip, BLOCKS + name + "#" + i, open(own, i));
                    if (rule.tiles[i] == null) {
                        return;
                    }
                }
                rule.pictures.add(BLOCKS + name);
                list(all, rule);
            } catch (IOException missing) {
                // The game says so itself.
            }
        }
    }

    /**
     * Glass without some of its edges: 1 has none, 2 has left and right, 3 has top
     * and bottom, and 4 only has the corners.
     */
    private static BufferedImage open(BufferedImage own, int piece) {
        int edge = own.getWidth();
        // shortcut: an edge wider than a 16th of the picture stays partly visible. Measure it if a pack needs that.
        int rim = Math.max(1, edge / 16);
        BufferedImage out = new BufferedImage(edge, edge, BufferedImage.TYPE_INT_ARGB);
        for (int y = 0; y < edge; y++) {
            for (int x = 0; x < edge; x++) {
                int inX = Math.max(rim, Math.min(edge - 1 - rim, x));
                int inY = Math.max(rim, Math.min(edge - 1 - rim, y));
                boolean corner = piece == 4 && inX != x && inY != y;
                out.setRGB(x, y, own.getRGB(piece == 2 || corner ? x : inX, piece == 3 || corner ? y : inY));
            }
        }
        return out;
    }

    private static void list(All all, Rule rule) {
        rule.id = all.rules++;
        for (String name : rule.pictures) {
            List<Rule> known = all.pictures.get(name);
            if (known == null) {
                all.pictures.put(name, known = new ArrayList<Rule>());
            }
            known.add(rule);
        }
        for (Block block : rule.blocks.keySet()) {
            List<Rule> known = all.blocks.get(block);
            if (known == null) {
                all.blocks.put(block, known = new ArrayList<Rule>());
            }
            known.add(rule);
        }
    }

    // Rules from resource packs.

    private static List<Rule> packed(All all, TextureStitcher to, int mip, ResourceManager from) {
        List<Rule> rules = new ArrayList<Rule>();
        for (String path : Packs.files("ctm/", ".properties")) {
            try {
                Rule rule = rule(all, to, mip, from, path);
                if (rule != null) {
                    rules.add(rule);
                }
            } catch (Exception problem) {
                Hooks.say("Left out " + path + ". " + problem);
            }
        }
        Collections.sort(rules, new java.util.Comparator<Rule>() {
            @Override
            public int compare(Rule a, Rule b) {
                return a.weight != b.weight ? (a.weight > b.weight ? -1 : 1) : a.file.compareTo(b.file);
            }
        });
        for (Rule rule : rules) {
            list(all, rule);
        }
        return rules;
    }

    private static String[] words(String text) {
        String clean = text.trim();
        return clean.isEmpty() ? new String[0] : clean.split("[\\s,]+");
    }

    /** `stone`, `blocks/stone` or `textures/blocks/stone.png` as the game calls it. */
    private static String picture(String word) {
        String name = word.endsWith(".png") ? word.substring(0, word.length() - 4) : word;
        name = name.startsWith("minecraft:") ? name.substring(10) : name;
        name = name.startsWith("textures/") ? name.substring(9) : name;
        return "minecraft:" + (name.contains("/") ? name : "blocks/" + name);
    }

    /** `35`, `35:1-3`, `stone` or `minecraft:stained_glass:color=red,blue`. */
    static void block(Rule rule, String word, int kinds) {
        String[] parts = (word.startsWith("minecraft:") ? word.substring(10) : word).split(":");
        Block block = NUMBERS.matcher(parts[0]).matches() ? Block.getById(Integer.parseInt(parts[0]))
                : Block.get(parts[0]);
        if (block == null) {
            return;
        }
        for (int i = 1; i < parts.length; i++) {
            int equals = parts[i].indexOf('=');
            if (equals < 0) {
                kinds &= bits(parts[i]);
                continue;
            }
            List<String> values = Arrays.asList(parts[i].substring(equals + 1).split(","));
            for (int kind = 0; kind < 16; kind++) {
                boolean fits = false;
                try {
                    BlockState state = block.stateFromData(kind);
                    for (Object one : state.getPropertyMap().entrySet()) {
                        String[] said = String.valueOf(one).split("=");
                        Map.Entry<?, ?> entry = (Map.Entry<?, ?>) one;
                        String name = ((net.minecraft.state.property.Property<?>) entry.getKey()).getName();
                        fits |= name.equals(parts[i].substring(0, equals)) && values.contains(said[said.length - 1]);
                    }
                } catch (RuntimeException unknown) {
                    // This block doesn't have so many kinds.
                }
                if (!fits) {
                    kinds &= ~(1 << kind);
                }
            }
        }
        Integer old = rule.blocks.get(block);
        rule.blocks.put(block, old == null ? kinds : old | kinds);
    }

    private static int bits(String text) {
        int bits = 0;
        Matcher m = NUMBERS.matcher(text);
        while (m.find()) {
            int last = Integer.parseInt(m.group(2) == null ? m.group(1) : m.group(2));
            for (int i = Integer.parseInt(m.group(1)); i <= Math.min(15, last); i++) {
                bits |= 1 << i;
            }
        }
        return bits;
    }

    private static Rule rule(All all, TextureStitcher to, int mip, ResourceManager from, String path)
            throws IOException {
        Properties p = new Properties();
        InputStream in = from.getResource(new Identifier(path)).getInputStream();
        try {
            p.load(in);
        } finally {
            in.close();
        }
        Rule rule = new Rule();
        rule.file = path.substring(path.lastIndexOf('/') + 1, path.length() - 11);
        String way = p.getProperty("method", "ctm").trim().toLowerCase();
        int least;
        if (way.equals("ctm") || way.equals("glass")) {
            rule.way = Way.CTM;
            least = 47;
        } else if (way.equals("ctm_compact")) {
            rule.way = Way.COMPACT;
            least = 5;
        } else if (way.equals("horizontal") || way.equals("bookshelf")) {
            rule.way = Way.HORIZONTAL;
            least = 4;
        } else if (way.equals("vertical")) {
            rule.way = Way.VERTICAL;
            least = 4;
        } else if (way.equals("top") || way.equals("sandstone")) {
            rule.way = Way.TOP;
            least = 1;
        } else if (way.equals("random")) {
            rule.way = Way.RANDOM;
            least = 1;
        } else if (way.equals("fixed")) {
            rule.way = Way.FIXED;
            least = 1;
        } else if (way.equals("repeat") || way.equals("pattern")) {
            rule.way = Way.REPEAT;
            rule.wide = Packs.number(p, "width", 0);
            rule.high = Packs.number(p, "height", 0);
            least = rule.wide * rule.high;
            if (rule.wide < 1 || rule.high < 1 || least > 4096) {
                throw new IOException("Its pattern has no size.");
            }
        } else {
            throw new IOException("Kestrel doesn't know the method " + way + ".");
        }

        int kinds = p.containsKey("metadata") ? bits(p.getProperty("metadata")) : 0xffff;
        for (String word : words(p.getProperty("matchTiles", ""))) {
            rule.pictures.add(picture(word));
        }
        for (String word : p.getProperty("matchBlocks", "").trim().split("\\s+")) {
            for (String one : word.contains("=") ? new String[] {word} : words(word)) {
                block(rule, one, kinds);
            }
        }
        if (!p.containsKey("matchTiles") && !p.containsKey("matchBlocks")) {
            Matcher old = Pattern.compile("block(\\d+)[a-z]?").matcher(rule.file);
            if (old.matches()) {
                block(rule, old.group(1), kinds);
            } else if (rule.file.startsWith("block_")) {
                block(rule, rule.file.substring(6), kinds);
            } else {
                rule.pictures.add(picture(rule.file));
            }
        }
        if (rule.pictures.isEmpty() && rule.blocks.isEmpty()) {
            return null;
        }
        String join = p.getProperty("connect", rule.pictures.isEmpty() ? "block" : "tile").trim();
        rule.byPicture = join.equals("tile");
        rule.sameKind = join.equals("state") || p.containsKey("metadata");
        rule.seams = p.getProperty("innerSeams", "").trim().equals("true");
        rule.weight = Packs.number(p, "weight", 0);
        rule.low = Packs.number(p, "minHeight", rule.low);
        rule.top = Packs.number(p, "maxHeight", rule.top);
        Matcher heights = NUMBERS.matcher(p.getProperty("heights", "").trim());
        if (heights.matches()) {
            rule.low = Integer.parseInt(heights.group(1));
            rule.top = heights.group(2) == null ? rule.low : Integer.parseInt(heights.group(2));
        }
        if (p.containsKey("biomes")) {
            rule.biomes = Arrays.asList(words(p.getProperty("biomes").toLowerCase()));
        }
        if (p.containsKey("faces")) {
            rule.faces = 0;
            for (String word : words(p.getProperty("faces").toLowerCase())) {
                Direction one = Direction.byName(word.equals("top") ? "up" : word.equals("bottom") ? "down" : word);
                rule.faces |= word.equals("all") ? 63 : word.equals("sides") ? 60 : one == null ? 0 : 1 << one.getId();
            }
        }
        String same = p.getProperty("symmetry", "none").trim();
        rule.turns = same.equals("all") ? 6 : same.equals("opposite") ? 2 : 1;

        List<String> names = new ArrayList<String>();
        for (String word : words(p.getProperty("tiles", least == 47 ? "0-46" : least == 1 ? "0" : "0-" + (least - 1)))) {
            Matcher numbers = NUMBERS.matcher(word);
            if (numbers.matches()) {
                int last = Integer.parseInt(numbers.group(2) == null ? numbers.group(1) : numbers.group(2));
                for (int i = Integer.parseInt(numbers.group(1)); i <= last && names.size() < MOST; i++) {
                    names.add(String.valueOf(i));
                }
            } else {
                names.add(word);
            }
        }
        if (names.size() < least) {
            throw new IOException("It has " + names.size() + " of " + least + " pictures.");
        }
        if (rule.way == Way.RANDOM) {
            String[] odds = words(p.getProperty("weights", ""));
            rule.odds = new int[names.size()];
            int sum = 0;
            for (int i = 0; i < rule.odds.length; i++) {
                sum += i < odds.length ? Math.max(0, Integer.parseInt(odds[i])) : 1;
                rule.odds[i] = sum;
            }
            if (sum == 0) {
                throw new IOException("All of its weights are zero.");
            }
        } else {
            names = names.subList(0, least);
        }
        // Rules about materials go by the part before the hash.
        String base = rule.pictures.isEmpty()
                ? BLOCKS + ((Identifier) Block.REGISTRY.getIdentifier(rule.blocks.keySet().iterator().next())).getPath()
                : rule.pictures.get(0);
        String folder = path.substring(0, path.lastIndexOf('/') + 1);
        rule.tiles = new Sprite[names.size()];
        Map<String, Sprite> known = new HashMap<String, Sprite>();
        for (int i = 0; i < rule.tiles.length; i++) {
            String name = names.get(i);
            if (name.startsWith("<")) {
                continue;
            }
            if (!known.containsKey(name)) {
                String file = name.endsWith(".png") ? name : name + ".png";
                file = file.startsWith("./") ? folder + file.substring(2)
                        : file.startsWith("~/") ? path.substring(0, path.indexOf('/') + 1) + file.substring(2)
                        : file.contains("/") ? file : folder + file;
                Sprite made = null;
                try {
                    made = add(all, to, mip, base + "#" + path + "/" + name, read(from, file));
                    if (made != null) {
                        all.files.put(made.getName(), file);
                    }
                } catch (IOException missing) {
                    Hooks.say("Connected textures: " + file + " is missing.");
                }
                known.put(name, made);
            }
            rule.tiles[i] = known.get(name);
        }
        return rule;
    }

    // Choosing the pieces, on the threads that build terrain.

    /** The shape of a block at a place, with its pictures joined to those around it. */
    public static Object model(Object made, Object state, Object view, Object pos) {
        All all = now;
        if (all == null || !on || pos == null || made == null) {
            return made;
        }
        BakedModel model = (BakedModel) made;
        BlockState own = (BlockState) state;
        Block block = own.getBlock();
        List<Rule> more = all.blocks.get(block);
        Boolean touched = all.touched.get(model);
        if (touched == null) {
            touched = all.meadow != null && Meadow.kind(own) >= 0;
            for (int i = 0; i <= SIDES.length; i++) {
                for (Object quad : i < SIDES.length ? model.getByDirection(SIDES[i]) : model.getQuads()) {
                    Cut cut = cut(all, (BakedQuad) quad);
                    touched |= cut.rules.length > 0 || cut.turns > 1 || cut.glow != null;
                }
            }
            all.touched.put(model, touched);
        }
        if (!touched && more == null) {
            return made;
        }
        BlockView in = (BlockView) view;
        BlockPos at = (BlockPos) pos;
        List<List<BakedQuad>> sides = new ArrayList<List<BakedQuad>>(SIDES.length);
        boolean changed = false;
        for (Direction side : SIDES) {
            List<BakedQuad> old = quads(model.getByDirection(side));
            // Despite its name, this says whether the side shows.
            boolean shows = !old.isEmpty() && block.isSideInvisible(in, at.offset(side), side);
            List<BakedQuad> fresh = shows ? join(all, meadow(all, old, own, in, at, side), more, own, in, at) : old;
            changed |= fresh != old;
            sides.add(fresh);
        }
        List<BakedQuad> old = quads(model.getQuads());
        List<BakedQuad> rest = old.isEmpty() ? old : join(all, old, more, own, in, at);
        if (!changed && rest == old) {
            return made;
        }
        return new BasicBakedModel(rest, sides, model.useAmbientOcclusion(), model.hasDepth(),
                model.getParticleSprite(), model.getTransformation());
    }

    @SuppressWarnings("unchecked")
    private static List<BakedQuad> quads(List<?> all) {
        return (List<BakedQuad>) all;
    }

    private static List<BakedQuad> join(All all, List<BakedQuad> old, List<Rule> more, BlockState own, BlockView in,
            BlockPos at) {
        List<BakedQuad> fresh = null;
        for (int i = 0; i < old.size(); i++) {
            BakedQuad quad = old.get(i);
            Cut cut = cut(all, quad);
            BakedQuad[] pieces = null;
            if (cut.across != null) {
                for (int r = 0; pieces == null && r < cut.rules.length; r++) {
                    pieces = pieces(all, cut.rules[r], cut, quad, own, in, at);
                }
                for (int r = 0; pieces == null && more != null && r < more.size(); r++) {
                    pieces = pieces(all, more.get(r), cut, quad, own, in, at);
                }
            }
            if (pieces == null && (cut.turns > 1 || cut.glow != null)) {
                pieces = new BakedQuad[] {quad};
            }
            if (pieces != null && fresh == null) {
                fresh = new ArrayList<BakedQuad>(old.subList(0, i));
            }
            if (fresh != null) {
                if (pieces == null) {
                    fresh.add(quad);
                } else {
                    for (BakedQuad piece : pieces) {
                        BakedQuad one = turned(cut(all, piece), piece, at);
                        fresh.add(one);
                        BakedQuad lit = lit(all, one);
                        if (lit != null) {
                            fresh.add(lit);
                        }
                    }
                }
            }
        }
        return fresh == null ? old : fresh;
    }

    private static Sprite under(All all, float u, float v) {
        int x = (int) (u * all.wide) / all.cell;
        int y = (int) (v * all.high) / all.cell;
        int i = y * ((all.wide + all.cell - 1) / all.cell) + x;
        return x < 0 || y < 0 || i >= all.sheet.length ? null : all.sheet[i];
    }

    private static float at(int[] data, int corner, int which) {
        return Float.intBitsToFloat(data[corner * 7 + which]);
    }

    private static Cut cut(All all, BakedQuad quad) {
        Cut cut = all.cuts.get(quad);
        if (cut != null) {
            return cut;
        }
        cut = new Cut();
        int[] data = quad.getVertexData();
        float left = 1;
        float right = 0;
        float top = 1;
        float bottom = 0;
        for (int i = 0; i < 4; i++) {
            left = Math.min(left, at(data, i, 4));
            right = Math.max(right, at(data, i, 4));
            top = Math.min(top, at(data, i, 5));
            bottom = Math.max(bottom, at(data, i, 5));
        }
        cut.sprite = under(all, (left + right) / 2, (top + bottom) / 2);
        cut.place = new float[] {left, right, top, bottom};
        List<Rule> rules = cut.sprite == null ? null : all.pictures.get(cut.sprite.getName());
        if (rules != null) {
            cut.rules = rules.toArray(new Rule[0]);
        }
        if (cut.sprite != null) {
            Integer turns = all.turns.get(cut.sprite.getName());
            cut.turns = turns == null ? 0 : turns;
            cut.glow = all.glows.get(cut.sprite.getName());
        }
        int[] corners = corners(data, cut.place);
        if (corners != null) {
            cut.across = towards(data, corners[0], corners[1]);
            cut.down = towards(data, corners[0], corners[2]);
        }
        all.cuts.put(quad, cut);
        return cut;
    }

    /** The upper left, upper right and lower left corners of the picture. */
    private static int[] corners(int[] data, float[] place) {
        int[] found = {-1, -1, -1, -1};
        for (int i = 0; i < 4; i++) {
            boolean right = at(data, i, 4) * 2 > place[0] + place[1];
            boolean low = at(data, i, 5) * 2 > place[2] + place[3];
            found[(right ? 1 : 0) + (low ? 2 : 0)] = i;
        }
        for (int one : found) {
            if (one < 0) {
                return null;
            }
        }
        return found;
    }

    private static Direction towards(int[] data, int from, int to) {
        return Direction.getFacing(at(data, to, 0) - at(data, from, 0), at(data, to, 1) - at(data, from, 1),
                at(data, to, 2) - at(data, from, 2));
    }

    private static boolean joined(All all, Rule rule, Cut cut, BlockState own, BlockView in, BlockPos to,
            Direction face) {
        return same(all, rule, cut, own, in, to, face)
                && !(rule.seams && same(all, rule, cut, own, in, to.offset(face), face));
    }

    private static boolean same(All all, Rule rule, Cut cut, BlockState own, BlockView in, BlockPos to,
            Direction face) {
        BlockState there = in.getBlockState(to);
        Block block = own.getBlock();
        if (there.getBlock() == block) {
            if (!rule.sameKind && !rule.byPicture || block.getData(there) == block.getData(own)) {
                return true;
            }
        }
        if (!rule.byPicture || there.getBlock().getBlockType() != 3) {
            return false;
        }
        for (BakedQuad quad : quads(shapes(all).getBakedModel(there).getByDirection(face))) {
            if (cut(all, quad).sprite == cut.sprite) {
                return true;
            }
        }
        return false;
    }

    private static int along(BlockPos at, Direction way, int size) {
        int on = at.getX() * way.getOffsetX() + at.getY() * way.getOffsetY() + at.getZ() * way.getOffsetZ();
        boolean back = way.getOffsetX() + way.getOffsetY() + way.getOffsetZ() < 0;
        return ((back ? on - 1 : on) % size + size) % size;
    }

    private static BakedQuad[] pieces(All all, Rule rule, Cut cut, BakedQuad quad, BlockState own, BlockView in,
            BlockPos at) {
        Direction face = quad.getFace();
        if (face == null || (rule.faces >> face.getId() & 1) == 0 || at.getY() < rule.low || at.getY() > rule.top) {
            return null;
        }
        Integer kinds = rule.blocks.get(own.getBlock());
        if (!rule.blocks.isEmpty() && (kinds == null || (kinds >> own.getBlock().getData(own) & 1) == 0)) {
            return null;
        }
        if (rule.biomes != null
                && !rule.biomes.contains(in.getBiome(at).name.toLowerCase().replace(" ", ""))) {
            return null;
        }
        int piece = 0;
        switch (rule.way) {
            case INNER:
                return covered(all, quad, own, in, at, face) ? NONE : null;
            case TOP:
                if (face.getOffsetY() != 0 || !joined(all, rule, cut, own, in, at.up(), face)) {
                    return null;
                }
                break;
            case RANDOM:
                int drawn = (int) ((mixed(at, face.getId() / rule.turns) >>> 33) % rule.odds[rule.odds.length - 1]);
                while (drawn >= rule.odds[piece]) {
                    piece++;
                }
                break;
            case REPEAT:
                piece = along(at, cut.down, rule.high) * rule.wide + along(at, cut.across, rule.wide);
                break;
            case FIXED:
                break;
            default:
                piece = around(all, rule, cut, own, in, at, face);
        }
        if (rule.way != Way.COMPACT) {
            if (rule.tiles[piece] == null) {
                return null;
            }
        } else if (piece == 0 && rule.tiles[0] == null) {
            return null;
        }
        Integer key = rule.id << 12 | piece;
        BakedQuad[] made = cut.made.get(key);
        if (made == null) {
            if (rule.way == Way.COMPACT) {
                made = quarters(rule, cut, quad, piece);
            } else {
                BakedQuad one = part(quad, cut, rule.tiles[piece], 0, 1, 0, 1);
                made = new BakedQuad[] {one};
            }
            cut.made.put(key, made);
        }
        return made;
    }

    /** Whether the same block next to it hides this edge of a pane. */
    private static boolean covered(All all, BakedQuad quad, BlockState own, BlockView in, BlockPos at,
            Direction face) {
        BlockPos to = at.offset(face);
        BlockState there = in.getBlockState(to);
        Block block = own.getBlock();
        if (there.getBlock() != block || block.getData(there) != block.getData(own)) {
            return false;
        }
        BakedModel model = shapes(all).getBakedModel(block.getBlockState(there, in, to));
        Direction back = face.getOpposite();
        return covered(quad, face, quads(model.getQuads())) || covered(quad, face, quads(model.getByDirection(back)));
    }

    private static boolean covered(BakedQuad quad, Direction face, List<BakedQuad> by) {
        float[] own = bounds(quad);
        for (BakedQuad other : by) {
            if (other.getFace() != face.getOpposite()) {
                continue;
            }
            float[] theirs = bounds(other);
            boolean fits = true;
            for (int axis = 0; axis < 3; axis++) {
                int way = axis == 0 ? face.getOffsetX() : axis == 1 ? face.getOffsetY() : face.getOffsetZ();
                fits &= way == 0 ? own[axis] >= theirs[axis] - 0.001F && own[axis + 3] <= theirs[axis + 3] + 0.001F
                        : Math.abs(own[axis] - way - theirs[axis]) < 0.001F;
            }
            if (fits) {
                return true;
            }
        }
        return false;
    }

    private static float[] bounds(BakedQuad quad) {
        int[] data = quad.getVertexData();
        float[] out = {9, 9, 9, -9, -9, -9};
        for (int i = 0; i < 4; i++) {
            for (int axis = 0; axis < 3; axis++) {
                out[axis] = Math.min(out[axis], at(data, i, axis));
                out[axis + 3] = Math.max(out[axis + 3], at(data, i, axis));
            }
        }
        return out;
    }

    private static BlockModelShapes shapes(All all) {
        if (all.shapes == null) {
            all.shapes = MinecraftClient.getInstance().getBlockRenderManager().getModels();
        }
        return all.shapes;
    }

    private static int around(All all, Rule rule, Cut cut, BlockState own, BlockView in, BlockPos at, Direction face) {
        BlockPos[] to = {at.offset(cut.across.getOpposite()), at.offset(cut.across), at.offset(cut.down.getOpposite()),
            at.offset(cut.down)};
        int bits = 0;
        for (int i = 0; i < 4; i++) {
            boolean asked = rule.way == Way.HORIZONTAL ? i < 2 : rule.way != Way.VERTICAL || i > 1;
            if (asked && joined(all, rule, cut, own, in, to[i], face)) {
                bits |= 1 << i;
            }
        }
        if (rule.way == Way.HORIZONTAL || rule.way == Way.VERTICAL) {
            // Joined on one side is an end, on both the middle, and on none a piece alone.
            boolean first = (bits & 5) != 0;
            boolean second = (bits & 10) != 0;
            return first && second ? 1 : rule.way == Way.HORIZONTAL ? (second ? 0 : first ? 2 : 3)
                    : first ? 0 : second ? 2 : 3;
        }
        for (int i = 0; i < 4; i++) {
            int sides = 1 << (i & 1) | 4 << (i >> 1);
            if ((bits & sides) == sides) {
                BlockPos corner = to[2 + (i >> 1)].offset((i & 1) == 0 ? cut.across.getOpposite() : cut.across);
                if (joined(all, rule, cut, own, in, corner, face)) {
                    bits |= 16 << i;
                }
            }
        }
        if (rule.way == Way.CTM) {
            return PIECE[bits];
        }
        int quarters = 0;
        for (int i = 0; i < 4; i++) {
            boolean beside = (bits & 1 << (i & 1)) != 0;
            boolean above = (bits & 4 << (i >> 1)) != 0;
            int piece = beside && above ? (bits & 16 << i) != 0 ? 1 : 4 : beside ? 3 : above ? 2 : 0;
            quarters |= piece << i * 3;
        }
        return quarters;
    }

    private static BakedQuad[] quarters(Rule rule, Cut cut, BakedQuad quad, int code) {
        int first = code & 7;
        if (code == first * 0x249) {
            return new BakedQuad[] {part(quad, cut, rule.tiles[first], 0, 1, 0, 1)};
        }
        List<BakedQuad> made = new ArrayList<BakedQuad>(4);
        for (int i = 0; i < 4; i++) {
            float left = (i & 1) / 2F;
            float top = (i >> 1) / 2F;
            BakedQuad one = part(quad, cut, rule.tiles[code >> i * 3 & 7], left, left + 0.5F, top, top + 0.5F);
            if (one != null) {
                made.add(one);
            }
        }
        return made.toArray(new BakedQuad[0]);
    }

    /** The part of a face that shows this part of its picture, with another picture. */
    private static BakedQuad part(BakedQuad quad, Cut cut, Sprite to, float left, float right, float top,
            float bottom) {
        Sprite from = cut.sprite;
        Sprite with = to == null ? from : to;
        int[] old = quad.getVertexData();
        int[] corners = corners(old, cut.place);
        float u = from.getMinU();
        float v = from.getMinV();
        float wide = from.getMaxU() - u;
        float high = from.getMaxV() - v;
        float l = (cut.place[0] - u) / wide;
        float r = (cut.place[1] - u) / wide;
        float t = (cut.place[2] - v) / high;
        float b = (cut.place[3] - v) / high;
        float[] in = {Math.max(l, left), Math.min(r, right), Math.max(t, top), Math.min(b, bottom)};
        if (in[0] >= in[1] || in[2] >= in[3]) {
            return null;
        }
        int[] data = old.clone();
        for (int i = 0; i < 4; i++) {
            int corner = corners[i];
            float x = in[i & 1];
            float y = in[2 + (i >> 1)];
            for (int axis = 0; axis < 3; axis++) {
                float start = at(old, corners[0], axis);
                float moved = start + (at(old, corners[1], axis) - start) * ((x - l) / (r - l))
                        + (at(old, corners[2], axis) - start) * ((y - t) / (b - t));
                data[corner * 7 + axis] = Float.floatToRawIntBits(moved);
            }
            data[corner * 7 + 4] = Float.floatToRawIntBits(with.getMinU() + (with.getMaxU() - with.getMinU()) * x);
            data[corner * 7 + 5] = Float.floatToRawIntBits(with.getMinV() + (with.getMaxV() - with.getMinV()) * y);
        }
        return new BakedQuad(data, quad.getColorIndex(), quad.getFace());
    }
}
