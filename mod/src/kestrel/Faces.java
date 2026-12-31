package kestrel;

import com.google.common.collect.MapMaker;
import com.mojang.blaze3d.platform.GLX;
import com.mojang.blaze3d.platform.GlStateManager;
import java.nio.FloatBuffer;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Properties;
import net.minecraft.block.Block;
import net.minecraft.block.entity.BlockEntity;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.AbstractClientPlayerEntity;
import net.minecraft.client.render.block.entity.BlockEntityRenderDispatcher;
import net.minecraft.client.render.entity.model.EntityModel;
import net.minecraft.client.render.model.ModelPart;
import net.minecraft.client.texture.NativeImageBackedTexture;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.mob.SlimeEntity;
import net.minecraft.entity.passive.SheepEntity;
import net.minecraft.entity.passive.VillagerEntity;
import net.minecraft.entity.passive.WolfEntity;
import net.minecraft.util.Identifier;
import net.minecraft.util.math.BlockPos;
import net.minecraft.world.World;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;

/**
 * Creatures of one kind that don't all look the same, eyes that blink and parts that
 * glow, from the files that OptiFine, MCPatcher and Entity Texture Features read. The
 * game asks for a picture, and gets the one that this creature wears.
 */
public final class Faces {
    private static final String[] KINDS = {"textures/entity/", "textures/painting/", "textures/models/armor/"};
    /** Entity Texture Features blinks this often and long by itself, in ticks. */
    static final int OFTEN = 150;
    static final int LONG = 1;
    private static final String[] JOBS = {"farmer fisherman shepherd fletcher", "librarian cartographer",
        "cleric priest", "armorer weaponsmith toolsmith blacksmith smith", "butcher leatherworker"};

    /** One picture and what belongs to it. */
    static final class Look {
        Identifier picture;
        /** Drawn over it as bright as by day, or null. */
        Identifier glow;
        Look shut;
        Look half;
        int often;
        int lasts;
        // Only for skins of players: the pixels that shine, what hangs on the model, and whether one can see through it.
        int[] shine;
        ModelPart nose;
        ModelPart skirt;
        boolean sheer;
    }

    /** A picture of the game, and those that may take its place. */
    private static final class Kin {
        /** By their numbers, which start at 1 with the game's own. */
        final Map<Integer, Look> looks = new HashMap<Integer, Look>();
        final List<Integer> numbers = new ArrayList<Integer>();
        final List<Rule> rules = new ArrayList<Rule>();
        boolean ruled;
    }

    private static final class Rule {
        int[] numbers;
        int[] odds;
        String[] biomes;
        List<int[]> heights;
        String name;
        String[] jobs;
        String[] colors;
        String baby;
        List<int[]> health;
        boolean part;
        List<int[]> moon;
        List<int[]> time;
        String[] weather;
        List<int[]> sizes;
        String[] blocks;
    }

    /** What is known about a creature since it was first seen. */
    private static final class Seen {
        BlockPos at;
        String biome = "";
        String biomeId = "";
        int luck;
        final Map<Kin, int[]> chosen = new HashMap<Kin, int[]>();
    }

    private static Map<String, Kin> kins = new HashMap<String, Kin>();
    private static Map<Object, Seen> seen = new MapMaker().weakKeys().makeMap();
    /** Who is being drawn, and in what creature or block that sits. */
    private static final Object[] WHO = new Object[8];
    private static int deep;
    /** The glowing part of the picture that was bound last. */
    private static Identifier glow;
    /** What the skin that was bound last brings along, or null. */
    private static Look skin;
    /** Whether something that glows was bound since a block entity began, and whether that is drawn now. */
    private static boolean shines;
    private static boolean shining;
    /** Whether what glows is drawn over a creature now. */
    private static boolean laid;
    /** The picture that was bound last. */
    private static Identifier bound;
    /** Whether a picture is to be bound as it is. */
    private static boolean direct;
    /** Whether the armor below the other is drawn, that of the legs. */
    private static boolean inner;
    private static Identifier empty;
    private static final FloatBuffer BRIGHT = BufferUtils.createFloatBuffer(16);

    private Faces() {}

    static void forget() {
        kins = new HashMap<String, Kin>();
        seen = new MapMaker().weakKeys().makeMap();
    }

    /** The game is about to draw a creature or the like. */
    public static void begin(Object who) {
        if (deep < WHO.length) {
            WHO[deep] = who;
        }
        deep++;
        glow = null;
        skin = null;
        Shapes.begin();
    }

    public static boolean end(boolean drawn) {
        deep = Math.max(0, deep - 1);
        glow = null;
        Shapes.end();
        return drawn;
    }

    /** The same for a chest, a sign and other blocks that aren't part of the terrain. */
    public static void block(Object who) {
        begin(who);
        shines = false;
        Shapes.block((BlockEntity) who);
    }

    public static void blocked(Object dispatcher, Object who, double x, double y, double z, float part, int breaking) {
        // Once more with what glows, and nothing where nothing does.
        if (shines && !shining && breaking < 0) {
            shining = true;
            Still.glows = true;
            boolean blends = bright();
            try {
                ((BlockEntityRenderDispatcher) dispatcher).renderEntity((BlockEntity) who, x, y, z, part, breaking);
            } finally {
                shining = false;
                shines = false;
                dark(blends);
            }
        }
        end(true);
    }

    /** The picture that the game binds instead of this one. */
    public static Object swap(Object id) {
        bound = direct ? (Identifier) id : (Identifier) other(id);
        return bound;
    }

    private static Object other(Object id) {
        if (deep == 0 || deep > WHO.length) {
            return Windows.swap((Identifier) id);
        }
        Identifier usual = (Identifier) id;
        String path = usual.getPath();
        glow = null;
        skin = null;
        if (WHO[deep - 1] instanceof AbstractClientPlayerEntity && usual.equals(((AbstractClientPlayerEntity) WHO[deep - 1]).getCapeId())) {
            AbstractClientPlayerEntity player = (AbstractClientPlayerEntity) WHO[deep - 1];
            Look own = Skins.look(player, usual);
            if (own != null) {
                skin = now(own, player);
                glow = skin.glow;
                return skin.picture;
            }
        }
        for (String kind : KINDS) {
            if (path.startsWith(kind) && path.endsWith(".png")) {
                try {
                    if (kind == KINDS[2]) {
                        Identifier own = Wares.armor(usual, path);
                        path = own.getPath();
                        inner = path.contains("_layer_2");
                    }
                    Look look = look(WHO[deep - 1], path);
                    glow = look.glow;
                    shines |= glow != null;
                    return shining ? glow == null ? empty() : glow : look.picture == null ? id : look.picture;
                } catch (RuntimeException problem) {
                    Hooks.say("Creatures keep their usual looks in " + path + ". " + problem);
                    Kin plain = new Kin();
                    plain.looks.put(1, new Look());
                    plain.numbers.add(1);
                    kins.put(path, plain);
                    return id;
                }
            }
        }
        return shining ? empty() : id;
    }

    private static Identifier empty() {
        if (empty == null) {
            NativeImageBackedTexture clear = new NativeImageBackedTexture(1, 1);
            clear.upload();
            empty = MinecraftClient.getInstance().getTextureManager().registerDynamicTexture("kestrel_empty", clear);
        }
        return empty;
    }

    /** Binds a picture of a pack for good, or one that shows nothing for null. */
    static void bind(Identifier picture) {
        direct = true;
        try {
            MinecraftClient.getInstance().getTextureManager().bindTexture(picture == null ? empty() : picture);
        } finally {
            direct = false;
        }
    }

    static Identifier bound() {
        return bound;
    }

    static boolean laid() {
        return laid || shining;
    }

    static boolean inner() {
        return inner;
    }

    /** Something of this block glows. */
    static void shines() {
        shines = true;
    }

    /** What is drawn over a picture as bright as by day, or null. */
    static Identifier glow(Identifier picture) {
        return plain(picture.getPath()).glow;
    }

    /** Instead of the game's own call that draws a creature's shape in the picture that is bound. */
    public static void model(Object model, Object who, float a, float b, float c, float d, float e, float f) {
        EntityModel shape = (EntityModel) model;
        Entity body = (Entity) who;
        Identifier own = Shapes.wear(model, who, a, b, c, d, e, f);
        if (own != null) {
            bind(own);
            glow = glow(own);
            skin = null;
        }
        Look worn = skin;
        skin = null;
        List<?>[] before = worn == null ? null : Skins.on(model, worn);
        try {
            if (worn != null && worn.sheer) {
                GlStateManager.enableBlend();
                GlStateManager.blendFuncSeparate(GL11.GL_SRC_ALPHA, GL11.GL_ONE_MINUS_SRC_ALPHA, GL11.GL_ONE, GL11.GL_ZERO);
            }
            if (worn == null && glow == null) {
                Crowd.draw(shape, body, a, b, c, d, e, f);
            } else {
                Crowd.leave();
                shape.render(body, a, b, c, d, e, f);
            }
            if (worn != null && worn.sheer) {
                GlStateManager.disableBlend();
            }
            over(shape, body, a, b, c, d, e, f);
        } finally {
            Skins.off(model, before);
        }
        if (worn != null && worn.shine != null && !body.isInvisible()) {
            boolean blends = bright();
            bind(Skins.shine(worn.shine));
            GlStateManager.blendFunc(GL11.GL_SRC_COLOR, GL11.GL_ONE);
            laid = true;
            Shapes.again();
            shape.render(body, a, b, c, d, e, f);
            laid = false;
            GlStateManager.blendFunc(GL11.GL_SRC_ALPHA, GL11.GL_ONE_MINUS_SRC_ALPHA);
            dark(blends);
        }
        glow = null;
    }

    /** Once more with what glows, as bright as by day. */
    private static void over(EntityModel shape, Entity body, float a, float b, float c, float d, float e, float f) {
        Identifier over = glow;
        if (over == null && !Shapes.glows(shape) || body != null && body.isInvisible()) {
            return;
        }
        boolean blends = bright();
        bind(over);
        laid = true;
        try {
            Shapes.again();
            shape.render(body, a, b, c, d, e, f);
        } finally {
            laid = false;
            dark(blends);
        }
    }

    /** Draws something as bright as by day over what is there. */
    static void lit(Runnable what) {
        boolean blends = bright();
        try {
            what.run();
        } finally {
            dark(blends);
        }
    }

    /** As bright as by day, laid over what is there. Answers whether something was blended before. */
    private static boolean bright() {
        boolean blends = GL11.glIsEnabled(GL11.GL_BLEND);
        GlStateManager.activeTexture(GLX.lightmapTextureUnit);
        BRIGHT.clear();
        GL11.glGetFloat(GL11.GL_CURRENT_TEXTURE_COORDS, BRIGHT);
        GlStateManager.activeTexture(GLX.textureUnit);
        GLX.gl13MultiTexCoord2f(GLX.lightmapTextureUnit, 240, 240);
        GlStateManager.disableLighting();
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(GL11.GL_SRC_ALPHA, GL11.GL_ONE_MINUS_SRC_ALPHA, GL11.GL_SRC_ALPHA,
                GL11.GL_ONE_MINUS_SRC_ALPHA);
        GlStateManager.depthMask(false);
        GlStateManager.color(1, 1, 1, 1);
        return blends;
    }

    private static void dark(boolean blends) {
        GLX.gl13MultiTexCoord2f(GLX.lightmapTextureUnit, BRIGHT.get(0), BRIGHT.get(1));
        GlStateManager.enableLighting();
        GlStateManager.depthMask(true);
        if (!blends) {
            GlStateManager.disableBlend();
        }
        GlStateManager.color(1, 1, 1, 1);
    }

    // Who wears what

    private static Look look(Object who, String path) {
        Kin kin = kins.get(path);
        if (kin == null) {
            kins.put(path, kin = kin(path));
        }
        Look look = kin.looks.get(kin.numbers.size() == 1 && !kin.ruled ? kin.numbers.get(0) : number(who, kin));
        if (look == null) {
            look = kin.looks.get(1);
        }
        return now(look, who);
    }

    /** With its eyes open or closed. */
    private static Look now(Look look, Object who) {
        if (look.shut != null && who instanceof LivingEntity) {
            int phase = phase((LivingEntity) who, look);
            if (phase > 0) {
                return phase == 1 && look.half != null ? look.half : look.shut;
            }
        }
        return look;
    }

    /** 0 for open eyes, 1 for half closed ones and 2 for closed ones. */
    private static int phase(LivingEntity who, Look look) {
        if (who.isSleeping() || who.hasStatusEffect(StatusEffect.BLINDNESS)) {
            return 2;
        }
        return phase(who.ticksAlive, who.getEntityId(), look.often, look.lasts);
    }

    static int phase(int now, int luck, int often, int lasts) {
        int all = lasts * 2 + 1;
        int round = Math.max(all + 1, often);
        long time = (long) now + mixed(luck, 1) % round;
        int since = (int) (time % round) - mixed(luck, (int) (time / round) + 2) % (round - all);
        return since < 0 || since >= all ? 0 : Math.abs(since - lasts) * 2 > lasts ? 1 : 2;
    }

    /** A number that looks like chance and stays the same. */
    static int mixed(int from, int with) {
        long mixed = from * 0x9E3779B97F4A7C15L + with * 0xC2B2AE3D27D4EB4FL;
        mixed = (mixed ^ mixed >>> 31) * 0x94D049BB133111EBL;
        return (int) (mixed >>> 33);
    }

    /** The files of an animal's shape in `place`, by the same rules as its pictures. */
    static Object models(String place) {
        Kin kin = new Kin();
        kin.looks.put(1, new Look());
        kin.numbers.add(1);
        for (int i = 2; Packs.has(variant(place, i, ".jem")); i++) {
            kin.looks.put(i, new Look());
            kin.numbers.add(i);
        }
        if (Packs.has(place + ".properties")) {
            try {
                read(kin, Packs.read(place + ".properties"), place, "models.", ".jem");
                kin.ruled = true;
            } catch (Exception problem) {
                Hooks.say("Left out the rules of " + place + ". " + problem);
            }
        }
        return kin;
    }

    static java.util.Set<Integer> numbers(Object kin) {
        return ((Kin) kin).looks.keySet();
    }

    /** The number of the file for this body, and that of the rule which picked it or 0. */
    static int[] chosen(Object who, Object from) {
        Kin kin = (Kin) from;
        if (who == null || kin.numbers.size() == 1 && !kin.ruled) {
            return new int[] {1, 0};
        }
        int number = number(who, kin);
        return new int[] {number, seen.get(who).chosen.get(kin)[2]};
    }

    private static int number(Object who, Kin kin) {
        Seen known = seen.get(who);
        if (known == null) {
            seen.put(who, known = first(who));
        }
        // Rules may be about something that changes, such as health or the time.
        int now = MinecraftClient.getInstance().world == null ? 0 : (int) (MinecraftClient.getInstance().world.getLastUpdateTime() / 10);
        int[] chosen = known.chosen.get(kin);
        if (chosen != null && (chosen[1] == now || kin.rules.isEmpty())) {
            return chosen[0];
        }
        int number = 1;
        int by = 0;
        if (!kin.ruled) {
            number = kin.numbers.get(known.luck % kin.numbers.size());
        } else {
            for (Rule rule : kin.rules) {
                if (fits(rule, who, known)) {
                    number = pick(rule.numbers, rule.odds, known.luck);
                    by = kin.rules.indexOf(rule) + 1;
                    break;
                }
            }
        }
        known.chosen.put(kin, new int[] {number, now, by});
        return number;
    }

    /** `odds` add up from one to the next. */
    static int pick(int[] numbers, int[] odds, int luck) {
        int drawn = luck % odds[odds.length - 1];
        int i = 0;
        while (drawn >= odds[i]) {
            i++;
        }
        return numbers[i];
    }

    private static Seen first(Object who) {
        Seen known = new Seen();
        World world = null;
        if (who instanceof Entity) {
            Entity body = (Entity) who;
            world = body.world;
            known.at = new BlockPos(body);
            known.luck = mixed(body.getEntityId(), 0);
            // Only the game that keeps the world knows a number that stays when it is opened again.
            MinecraftClient client = MinecraftClient.getInstance();
            if (client.isInSingleplayer() && client.getServer() != null && world != null) {
                try {
                    Entity kept = client.getServer().getWorld(world.dimension.getType()).getEntityById(body.getEntityId());
                    if (kept != null) {
                        known.luck = mixed((int) kept.getUuid().getLeastSignificantBits(), 0);
                    }
                } catch (RuntimeException busy) {
                    // The world was changing just then.
                }
            }
        } else if (who instanceof BlockEntity) {
            world = ((BlockEntity) who).getEntityWorld();
            known.at = ((BlockEntity) who).getPos();
            known.luck = known.at == null ? 0 : mixed(known.at.hashCode(), 0);
        }
        if (known.at == null) {
            known.at = BlockPos.ORIGIN;
        }
        if (world != null) {
            net.minecraft.world.biome.Biome biome = world.getBiome(known.at);
            known.biome = biome.name;
            known.biomeId = "" + biome.id;
        }
        return known;
    }

    private static boolean fits(Rule r, Object who, Seen known) {
        if (!Packs.among(r.biomes, known.biome, known.biomeId) || !Packs.in(r.heights, known.at.getY())) {
            return false;
        }
        World world = who instanceof Entity ? ((Entity) who).world : ((BlockEntity) who).getEntityWorld();
        if (world != null) {
            if (!Packs.in(r.moon, world.getMoonPhase()) || !Packs.in(r.time, (int) (world.getTimeOfDay() % 24000))
                    || !Packs.among(r.weather, world.isThundering() ? "thunder" : world.isRaining() ? "rain" : "clear")) {
                return false;
            }
            if (r.blocks != null) {
                BlockPos at = who instanceof Entity ? new BlockPos(((Entity) who).x, ((Entity) who).y - 0.2, ((Entity) who).z)
                        : known.at;
                Block block = world.getBlockState(at).getBlock();
                if (!Packs.among(r.blocks, String.valueOf(Block.REGISTRY.getIdentifier(block)), "" + Block.getIdByBlock(block))) {
                    return false;
                }
            }
        }
        if (r.name != null && !Packs.says(r.name, who instanceof Entity && ((Entity) who).hasCustomName()
                ? ((Entity) who).getCustomName() : null)) {
            return false;
        }
        if (r.jobs != null && !(who instanceof VillagerEntity && job(r.jobs, ((VillagerEntity) who).profession()))) {
            return false;
        }
        if (r.colors != null) {
            String color = who instanceof SheepEntity ? ((SheepEntity) who).getColor().asString()
                    : who instanceof WolfEntity ? ((WolfEntity) who).getCollarColor().asString() : null;
            if (color == null || !Packs.among(r.colors, color, color.equals("silver") ? "light_gray" : color)) {
                return false;
            }
        }
        LivingEntity body = who instanceof LivingEntity ? (LivingEntity) who : null;
        if (r.baby != null && (body == null || body.isBaby() != r.baby.equals("true"))) {
            return false;
        }
        if (r.health != null && (body == null || !Packs.in(r.health, (int) Math.ceil(r.part
                ? body.getHealth() * 100 / body.getMaxHealth() : body.getHealth())))) {
            return false;
        }
        return r.sizes == null || who instanceof SlimeEntity && Packs.in(r.sizes, ((SlimeEntity) who).getSize() - 1);
    }

    /** What the villager does, by its name or number. Its exact trade isn't known here, so names of one group are the same. */
    static boolean job(String[] wanted, int job) {
        String known = job + " " + (job >= 0 && job < JOBS.length ? JOBS[job] : "none nitwit");
        for (int i = 0; i < wanted.length; i++) {
            wanted[i] = wanted[i].replaceAll("(?<=.):.*", "");
        }
        return Packs.among(wanted, known.split(" "));
    }

    // The files

    private static Kin kin(String path) {
        Kin kin = new Kin();
        String name = path.substring(0, path.length() - 4);
        String entity = name.startsWith(KINDS[0]) ? name.substring(KINDS[0].length()) : null;
        List<String> places = new ArrayList<String>();
        if (entity != null) {
            places.add("optifine/mob/" + entity);
            places.add("mcpatcher/mob/" + entity);
        }
        places.add("optifine/random/" + (name.startsWith("textures/") ? name.substring(9) : name));
        kin.looks.put(1, look(path));
        kin.numbers.add(1);
        for (String place : places) {
            Properties p = rules(place);
            for (int i = 2; Packs.has(variant(place, i)); i++) {
                kin.looks.put(i, look(variant(place, i)));
                kin.numbers.add(i);
            }
            if (p != null) {
                try {
                    read(kin, p, place, "textures.", ".png");
                    kin.ruled = true;
                } catch (RuntimeException problem) {
                    Hooks.say("Left out the rules of " + place + ". " + problem);
                }
            }
            if (kin.ruled || kin.numbers.size() > 1) {
                break;
            }
        }
        return kin;
    }

    private static String variant(String place, int number) {
        return variant(place, number, ".png");
    }

    static String variant(String place, int number, String end) {
        return place + (Character.isDigit(place.charAt(place.length() - 1)) ? "." : "") + number + end;
    }

    /** The rules for a picture. What belongs to it, such as `wolf_tame`, uses those of `wolf` without its own. */
    private static Properties rules(String place) {
        String by = place;
        while (true) {
            if (Packs.has(by + ".properties")) {
                try {
                    return by.equals(place) || Packs.has(variant(place, 2)) ? Packs.read(by + ".properties") : null;
                } catch (java.io.IOException problem) {
                    Hooks.say("Left out " + by + ".properties. " + problem);
                    return null;
                }
            }
            int line = by.lastIndexOf('_');
            if (line <= by.lastIndexOf('/')) {
                return null;
            }
            by = by.substring(0, line);
        }
    }

    private static void read(Kin kin, Properties p, String place, String which, String end) {
        for (int n = 1;; n++) {
            String numbers = Packs.word(p, which + n, Packs.word(p, "skins." + n, null));
            if (numbers == null) {
                return;
            }
            Rule r = new Rule();
            List<Integer> found = new ArrayList<Integer>();
            for (int[] each : Packs.ranges(numbers)) {
                for (int i = each[0]; i <= each[1] && found.size() < 4096; i++) {
                    if (i != 1 && !kin.looks.containsKey(i) && Packs.has(variant(place, i, end))) {
                        kin.looks.put(i, end.equals(".png") ? look(variant(place, i)) : new Look());
                    }
                    found.add(kin.looks.containsKey(i) ? i : 1);
                }
            }
            String[] odds = Packs.words(p, "weights." + n);
            r.numbers = new int[found.size()];
            r.odds = new int[found.size()];
            int sum = 0;
            for (int i = 0; i < r.numbers.length; i++) {
                r.numbers[i] = found.get(i);
                sum += odds != null && i < odds.length ? Math.max(0, Integer.parseInt(odds[i])) : 1;
                r.odds[i] = sum;
            }
            if (sum == 0) {
                throw new IllegalArgumentException("All weights of rule " + n + " are zero");
            }
            r.biomes = Packs.words(p, "biomes." + n);
            r.heights = Packs.ranges(p.getProperty("heights." + n));
            if (r.heights == null && (p.containsKey("minHeight." + n) || p.containsKey("maxHeight." + n))) {
                r.heights = new ArrayList<int[]>();
                r.heights.add(new int[] {Packs.number(p, "minHeight." + n, 0), Packs.number(p, "maxHeight." + n, 256)});
            }
            r.name = Packs.word(p, "name." + n, null);
            r.jobs = Packs.words(p, "professions." + n);
            r.colors = Packs.words(p, "colors." + n);
            r.colors = r.colors == null ? Packs.words(p, "collarColors." + n) : r.colors;
            r.baby = Packs.word(p, "baby." + n, null);
            String health = Packs.word(p, "health." + n, "");
            r.part = health.contains("%");
            r.health = Packs.ranges(health.replace("%", ""));
            r.moon = Packs.ranges(p.getProperty("moonPhase." + n));
            r.time = Packs.ranges(p.getProperty("dayTime." + n));
            r.weather = Packs.words(p, "weather." + n);
            r.sizes = Packs.ranges(p.getProperty("sizes." + n));
            r.blocks = Packs.words(p, "blocks." + n);
            kin.rules.add(r);
        }
    }

    private static Look look(String path) {
        Look look = plain(path);
        String name = path.substring(0, path.length() - 4);
        if (path.startsWith(KINDS[2])) {
            return look;
        }
        if (Packs.exists(name + "_blink.png")) {
            look.shut = plain(name + "_blink.png");
            look.half = Packs.exists(name + "_blink2.png") ? plain(name + "_blink2.png") : null;
            look.often = OFTEN;
            look.lasts = LONG;
            if (Packs.exists(name + "_blink.properties")) {
                try {
                    Properties p = Packs.read(name + "_blink.properties");
                    look.often = Math.max(2, Packs.number(p, "blinkFrequency", OFTEN));
                    look.lasts = Math.max(1, Packs.number(p, "blinkLength", LONG));
                } catch (Exception problem) {
                    Hooks.say("Left out " + name + "_blink.properties. " + problem);
                }
            }
        }
        return look;
    }

    private static Look plain(String path) {
        Look look = new Look();
        look.picture = new Identifier(path);
        String over = path.substring(0, path.length() - 4) + Packs.glows() + ".png";
        look.glow = Packs.exists(over) ? new Identifier(over) : null;
        return look;
    }
}
