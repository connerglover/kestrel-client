package kestrel;

import com.google.common.collect.MapMaker;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.blaze3d.platform.GlStateManager;
import java.io.IOException;
import java.io.InputStreamReader;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.IdentityHashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TreeSet;
import net.minecraft.block.Block;
import net.minecraft.block.entity.BlockEntity;
import net.minecraft.block.entity.ChestBlockEntity;
import net.minecraft.client.render.ClientTickTracker;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.AbstractClientPlayerEntity;
import net.minecraft.client.render.BufferBuilder;
import net.minecraft.client.render.Tessellator;
import net.minecraft.client.render.VertexFormats;
import net.minecraft.client.render.block.entity.BlockEntityRenderDispatcher;
import net.minecraft.client.render.entity.EntityRenderer;
import net.minecraft.client.render.entity.LivingEntityRenderer;
import net.minecraft.client.render.entity.PlayerEntityRenderer;
import net.minecraft.client.render.entity.model.BiPedModel;
import net.minecraft.client.render.entity.model.EntityModel;
import net.minecraft.client.render.model.ModelPart;
import net.minecraft.entity.Entity;
import net.minecraft.entity.EntityType;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.mob.EndermanEntity;
import net.minecraft.entity.mob.GhastEntity;
import net.minecraft.entity.mob.GuardianEntity;
import net.minecraft.entity.mob.SkeletonEntity;
import net.minecraft.entity.mob.ZombieEntity;
import net.minecraft.entity.passive.HorseBaseEntity;
import net.minecraft.entity.passive.OcelotEntity;
import net.minecraft.entity.passive.TameableEntity;
import net.minecraft.entity.passive.WolfEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.util.Identifier;
import net.minecraft.util.math.BlockPos;
import org.lwjgl.opengl.GL11;

/**
 * The shapes that resource packs give creatures, chests and the like, and how they move, from
 * the files that OptiFine and Entity Model Features read. Each part of a pack hangs below the
 * part of the game's own model that it belongs to. So what the game does with its parts, such
 * as holding an item, goes on as before.
 */
public final class Shapes {
    /**
     * The names that packs use for the parts of each of the game's models, by the official names of the
     * class and its fields. A plus is for what the game draws as one with that part: it is hung there too.
     */
    private static final String[] PARTS = {
        "bbj head=e headwear=f body=g right_arm=h left_arm=i right_leg=j left_leg=k",
        "bbr left_sleeve=a right_sleeve=b left_pants=c right_pants=d jacket=v cloak=w ear=x",
        "bat right=a left=b waist=c base=d",
        "bav head=a body=b right_wing=c left_wing=d outer_right_wing=e outer_left_wing=f",
        "baw stick=a* head=b",
        "bax bottom=a0 back=a1 front=a2 right=a3 left=a4",
        "bbn bottom=a0 back=a1 front=a2 right=a3 left=a4 dirt=a5",
        "bay cover_right=a cover_left=b pages_right=c pages_left=d flipping_page_right=e flipping_page_left=f book_spine=g",
        "baz lid=a base=b knob=c",
        "bba head=a body=b right_leg=c left_leg=d right_wing=e left_wing=f bill=g chin=h",
        "bbc head=a armor=b body=c leg1=d leg2=e leg3=f leg4=g",
        "bbt head=a body=b leg1=c leg2=d leg3=e leg4=f",
        "bbf body=a tentacle=b*",
        "bbg body=a eye=b spine=c* tail=d*",
        "bch head=a body=b right_arm=c left_arm=d right_leg=e left_leg=f",
        "bbl segment=a* core=b",
        "bbp back_left_leg=a back_right_leg=b front_left_leg=c front_right_leg=d tail=e tail2=f head=g body=h",
        "bbu left_foot=a right_foot=b left_thigh=c right_thigh=d body=e left_arm=f right_arm=g head=h right_ear=i left_ear=j"
            + " tail=k nose=l",
        "bbx board=a stick=b",
        "bby body=a* wing=b*",
        "bcc body=a right_eye=b left_eye=c mouth=d",
        "bcd body=a body_bottom=b head=c right_hand=d left_hand=e",
        "bce head=a neck=b body=c leg1=d leg2=e leg3=f leg4=g leg5=h leg6=i leg7=j leg8=k",
        "bcf body=a tentacle=b*",
        "bci head=a body=b arms=c right_leg=d left_leg=e nose=f headwear=+a headwear2=+a bodywear=+b",
        "bck mole=h headwear=i headwear2=+i",
        "bcl body=a* head=b*",
        "bcm head=a body=b leg1=c leg2=d leg3=e leg4=f tail=g mane=h",
        "bco head=a neck=b neck1=b spine=b jaw=c body=d rear_leg=e back_right_leg=e front_leg=f front_right_leg=f"
            + " rear_leg_tip=g back_right_shin=g front_leg_tip=h front_right_shin=h rear_foot=i back_right_foot=i"
            + " front_foot=j front_right_foot=j wing=k right_wing=k wing_tip=l right_wing_tip=l",
        "bbe body=d*",
        "bcp cube=a glass=b outer_glass=b base=c",
        "bbh head=a upper_mouth=b mouth=b lower_mouth=c horse_left_ear=d left_ear=d horse_right_ear=e right_ear=e"
            + " mule_left_ear=f mule_right_ear=g neck=h horse_face_ropes=i mane=j body=k tail_base=l tail=l tail_middle=m"
            + " tail_tip=n back_left_leg=o back_left_shin=v back_left_hoof=w back_right_leg=x back_right_shin=y"
            + " back_right_hoof=z front_left_leg=A front_left_shin=B front_left_hoof=C front_right_leg=D front_right_shin=E"
            + " front_right_hoof=F mule_left_chest=G left_chest=G mule_right_chest=H right_chest=H horse_saddle_bottom=I"
            + " horse_saddle_front=J horse_saddle_back=K horse_left_saddle_rope=L horse_left_saddle_metal=M"
            + " horse_right_saddle_rope=N horse_right_saddle_metal=O horse_left_face_metal=P horse_right_face_metal=Q"
            + " horse_left_rein=R horse_right_rein=S",
        "bbm knot=a",
        "bbz head=a",
        "bbi headwear=b",
        "bau slate=a stand=b top=c",
    };
    /** The names of the files where they aren't the game's own names for a creature, the first that a pack has counts. */
    private static final String[] KINDS = {
        "PigZombie zombie_pigman zombified_piglin", "LavaSlime magma_cube", "EnderDragon dragon ender_dragon",
        "WitherBoss wither", "MushroomCow mooshroom", "SnowMan snow_golem snowman", "VillagerGolem iron_golem",
        "LeashKnot lead_knot", "EnderCrystal end_crystal ender_crystal", "MinecartRideable minecart",
        "MinecartChest chest_minecart minecart", "MinecartFurnace furnace_minecart minecart",
        "MinecartHopper hopper_minecart minecart", "MinecartTNT tnt_minecart minecart",
        "MinecartSpawner spawner_minecart minecart", "MinecartCommandBlock command_block_minecart minecart",
    };
    private static final String[] HEADS = {"skeleton", "wither_skeleton", "zombie", "player", "creeper"};
    private static final String[] HORSES = {"horse", "donkey", "mule", "zombie_horse", "skeleton_horse"};
    private static final String SPOTS = " tx ty tz rx ry rz sx sy sz visible visible_boxes ";
    private static final String FACES = "Up Down North South West East";
    /** What the parts of packs belong to instead of a real model, which picks parts of its own for arrows. */
    private static final EntityModel NOBODY = new EntityModel() {};

    /** Whether any pack has shapes, or null before anyone looked. */
    private static Boolean any;
    private static Map<String, Kind> kinds = new HashMap<String, Kind>();
    private static Map<EntityModel, Fitted> fitted = new MapMaker().weakKeys().makeMap();
    private static Map<Object, Mind> minds = new MapMaker().weakKeys().makeMap();
    private static final Map<String, float[]> SHARED = new HashMap<String, float[]>();
    /** A list that draws nothing. */
    private static int nothing;
    private static final List<Integer> LISTS = new ArrayList<Integer>();

    /** The models that wait for the game to have posed them. */
    private static final List<Worn> WAITING = new ArrayList<Worn>();
    /** Those that were moved since the creature began, to put back. */
    private static final List<Worn> MOVED = new ArrayList<Worn>();
    /** Whether the creature was drawn already, and this is only a layer over it. */
    private static boolean drawn;
    private static boolean layer;
    /** What the model wears that was drawn last. */
    private static Worn lately;
    /** The renderer whose shadow was changed, and what it was. */
    private static Object shadow;
    private static float shadowSize;
    private static float shadowDark;
    private static int skull;

    // What the sums know
    private static Object who;
    private static float swing;
    private static float speed;
    private static float age;
    private static float yaw;
    private static float pitch;
    private static int rule;
    private static int frame;
    private static long last;
    private static float passed;
    private static float part;

    private Shapes() {}

    /** All files of one creature: its shape, and others that may take its place. */
    private static final class Kind {
        Object kin;
        final Map<Integer, Model> models = new HashMap<Integer, Model>();
    }

    /** A file, read. */
    private static final class Model {
        String path;
        Identifier picture;
        float[] size;
        float shadow = -1;
        final List<JsonObject> parts = new ArrayList<JsonObject>();
    }

    /** What a creature remembers from one frame to the next. */
    private static final class Mind {
        final Map<String, float[]> values = new HashMap<String, float[]>();
        final Map<Worn, float[]> sums = new IdentityHashMap<Worn, float[]>();
        final Map<Worn, Integer> frames = new IdentityHashMap<Worn, Integer>();
    }

    /** A part of the game, with what it was before. */
    private static final class Kept {
        ModelPart part;
        int list;
        List<ModelPart> children;
    }

    /** One of the game's models, and what it wears now. */
    private static final class Fitted {
        final List<Kept> parts = new ArrayList<Kept>();
        /** The place of each name in the list above. Below 0 for one that is hung there besides, from -1 down. */
        final Map<String, Integer> names = new LinkedHashMap<String, Integer>();
        final Map<Model, Worn> made = new IdentityHashMap<Model, Worn>();
        Worn now;
        float wide;
        float tall;

        void wear(Worn next) {
            if (next == now) {
                return;
            }
            for (int i = 0; i < parts.size(); i++) {
                Kept kept = parts.get(i);
                Reach.set(kept.part, ModelPart.class, "u", next == null ? kept.list : nothing());
                kept.part.modelList = next == null ? kept.children
                        : new ArrayList<ModelPart>(Arrays.asList((ModelPart) next.holders.get(i)));
            }
            now = next;
        }
    }

    /** A pack's model on one of the game's. */
    private static final class Worn {
        Model model;
        final List<Shape> holders = new ArrayList<Shape>();
        /** By the names of the game's parts: what moves, and what has a size. */
        final Map<String, ModelPart> named = new HashMap<String, ModelPart>();
        final Map<String, Shape> sized = new HashMap<String, Shape>();
        final List<Shape> own = new ArrayList<Shape>();
        final List<Sums> sums = new ArrayList<Sums>();
        final List<Sums.Place> goals = new ArrayList<Sums.Place>();
        final Map<ModelPart, float[]> before = new IdentityHashMap<ModelPart, float[]>();
        boolean glows;
        int rule;
    }

    /** The game set out to draw the next frame. */
    static void tick() {
        if (any != Boolean.TRUE) {
            return;
        }
        long now = System.nanoTime();
        MinecraftClient client = MinecraftClient.getInstance();
        passed = client.isPaused() ? 0 : Math.min(1, (now - last) / 1e9f);
        last = now;
        frame = (frame + 1) % 27720;
        part = Reach.<ClientTickTracker>get(client, MinecraftClient.class, "Y").tickDelta;
    }

    static void forget() {
        for (Fitted one : fitted.values()) {
            one.wear(null);
        }
        fitted = new MapMaker().weakKeys().makeMap();
        minds = new MapMaker().weakKeys().makeMap();
        kinds = new HashMap<String, Kind>();
        for (int list : LISTS) {
            GL11.glDeleteLists(list, 1);
        }
        LISTS.clear();
        any = null;
    }

    /** Whether a pack has any. */
    static boolean any() {
        return !none();
    }

    private static boolean none() {
        if (any == null) {
            any = !Packs.files("cem/", ".jem").isEmpty();
        }
        return !any;
    }

    private static int nothing() {
        if (nothing == 0) {
            nothing = GL11.glGenLists(1);
            GL11.glNewList(nothing, GL11.GL_COMPILE);
            GL11.glEndList();
        }
        return nothing;
    }

    /** Whether the game's own list of a part stands for a pack's shape, so nothing else may be drawn for it. */
    static boolean covers(int list) {
        return nothing != 0 && list == nothing;
    }

    // While the game draws

    /** The next creature. */
    static void begin() {
        drawn = false;
    }

    /**
     * The game is about to draw this model. Answers the picture that the pack gives it, or null for the usual one.
     */
    static Identifier wear(Object which, Object body, float swing, float speed, float age, float yaw, float pitch, float scale) {
        lately = null;
        if (none()) {
            return null;
        }
        EntityModel model = (EntityModel) which;
        try {
            Object renderer = body == null ? null
                    : MinecraftClient.getInstance().getEntityRenderManager().getRenderer((Entity) body);
            boolean main = !(renderer instanceof LivingEntityRenderer)
                    || ((LivingEntityRenderer<?>) renderer).getModel() == model;
            Worn worn = put(model, body, names(model, body, main), scale);
            if (worn == null) {
                return null;
            }
            facts(body, worn, swing, speed, age, yaw, pitch);
            layer = main && drawn;
            if (!main || drawn) {
                return null;
            }
            drawn = true;
            if (worn.model.shadow >= 0) {
                shade(true, worn.model.shadow);
            }
            return worn.model.picture;
        } catch (RuntimeException problem) {
            stop(problem);
            return null;
        }
    }

    /** The own arm is about to be drawn, which stays as still as the game's own. */
    public static void hand(Object renderer) {
        if (none()) {
            return;
        }
        try {
            EntityModel model = ((PlayerEntityRenderer) renderer).getModel();
            layer = false;
            put(model, MinecraftClient.getInstance().player, names(model, MinecraftClient.getInstance().player, true), 0.0625f);
        } catch (RuntimeException problem) {
            stop(problem);
        }
    }

    private static void stop(RuntimeException problem) {
        Hooks.say("The shapes of resource packs are left out. " + problem);
        forget();
        any = false;
    }

    /** A chest, sign and the like is about to be drawn. */
    static void block(BlockEntity body) {
        if (none()) {
            return;
        }
        try {
            Object by = BlockEntityRenderDispatcher.INSTANCE.getRenderer(body);
            String kind = by == null ? "" : by.getClass().getName();
            layer = false;
            if (kind.equals("bhe")) { // ChestBlockEntityRenderer
                String name = ((ChestBlockEntity) body).getChestType() == 1 ? "trapped_chest" : "chest";
                block(by, "i", body, name);
                block(by, "j", body, name + "_large");
            } else if (kind.equals("bhg")) { // EnderChestBlockEntityRenderer
                block(by, "d", body, "ender_chest");
            } else if (kind.equals("bhj")) { // SignBlockEntityRenderer
                block(by, "d", body, "sign");
            } else if (kind.equals("bha")) { // BannerBlockEntityRenderer
                block(by, "e", body, "banner");
            } else if (kind.equals("bhf")) { // EnchantingTableBlockEntityRenderer
                block(by, "d", body, "book", "enchanting_book", "enchanting_table_book");
            }
        } catch (RuntimeException problem) {
            stop(problem);
        }
    }

    private static void block(Object by, String field, BlockEntity body, String... names) {
        Worn worn = put(Reach.<EntityModel>get(by, by.getClass(), field), body, names, 0.0625f);
        if (worn != null) {
            float now = body.getEntityWorld() == null ? 0 : body.getEntityWorld().getLastUpdateTime() % 27720 + part;
            facts(body, worn, 0, 0, now, 0, 0);
        }
    }

    /** What head is about to be drawn, by the game's number. */
    public static void skull(int kind) {
        skull = kind;
    }

    private static void facts(Object body, Worn worn, float a, float b, float c, float d, float e) {
        who = body;
        swing = a;
        speed = b;
        age = c;
        yaw = d;
        pitch = e;
        rule = worn.rule;
        lately = worn;
        WAITING.add(worn);
    }

    /** The same model is about to be drawn once more, for what glows. */
    static void again() {
        if (lately != null) {
            WAITING.add(lately);
        }
    }

    /** Whether a part of what this model wears has a picture that glows. */
    static boolean glows(Object model) {
        Fitted fit = any == Boolean.TRUE ? fitted.get(model) : null;
        return fit != null && fit.now != null && fit.now.glows;
    }

    /** The game draws a part of any model, so it has posed the model by now. */
    public static void part() {
        if (WAITING.isEmpty()) {
            return;
        }
        Worn[] all = WAITING.toArray(new Worn[0]);
        WAITING.clear();
        for (Worn worn : all) {
            try {
                move(worn);
                if (who instanceof BlockEntity && worn.model.picture != null) {
                    Faces.bind(Faces.laid() ? Faces.glow(worn.model.picture) : worn.model.picture);
                }
                if (who instanceof BlockEntity && worn.glows) {
                    Faces.shines();
                }
            } catch (RuntimeException problem) {
                stop(problem);
                return;
            }
        }
    }

    private static void move(Worn worn) {
        if (worn.sums.isEmpty()) {
            return;
        }
        Mind mind = who == null ? null : minds.get(who);
        if (mind == null && who != null) {
            minds.put(who, mind = new Mind());
        }
        // Drawn again in the same frame it looks the same, and what it counts goes on once.
        float[] sums = mind == null ? null : mind.sums.get(worn);
        boolean again = sums != null && mind.frames.get(worn) == frame;
        if (sums == null) {
            sums = new float[worn.sums.size()];
        }
        if (mind != null) {
            mind.sums.put(worn, sums);
            mind.frames.put(worn, frame);
        }
        MOVED.add(worn);
        for (int i = 0; i < sums.length; i++) {
            if (!again) {
                float value = worn.sums.get(i).get();
                sums[i] = Float.isNaN(value) || Float.isInfinite(value) ? 0 : value;
            }
            worn.goals.get(i).set(sums[i]);
        }
    }

    /** The creature is drawn. The game expects its parts where it left them. */
    static void end() {
        WAITING.clear();
        for (Worn worn : MOVED) {
            for (Map.Entry<ModelPart, float[]> each : worn.before.entrySet()) {
                ModelPart part = each.getKey();
                for (int i = 0; i < 6; i++) {
                    spot(part, i, each.getValue()[i]);
                }
            }
            worn.before.clear();
        }
        MOVED.clear();
        if (shadow != null) {
            Reach.set(shadow, EntityRenderer.class, "c", shadowSize);
            Reach.set(shadow, EntityRenderer.class, "d", shadowDark);
            shadow = null;
        }
    }

    private static void shade(boolean size, float to) {
        if (!(who instanceof Entity)) {
            return;
        }
        Object renderer = MinecraftClient.getInstance().getEntityRenderManager().getRenderer((Entity) who);
        if (shadow == null) {
            shadow = renderer;
            shadowSize = Reach.<Float>get(renderer, EntityRenderer.class, "c");
            shadowDark = Reach.<Float>get(renderer, EntityRenderer.class, "d");
        }
        if (shadow == renderer) {
            Reach.set(renderer, EntityRenderer.class, size ? "c" : "d", to);
        }
    }

    // Who wears what

    private static String[] names(EntityModel model, Object body, boolean main) {
        if (body == null) {
            return skull >= 0 && skull < HEADS.length && model.getClass().getName().matches("bbz|bbi")
                    ? new String[] {"head_" + HEADS[skull]} : new String[0];
        }
        String[] names;
        String known = EntityType.getEntityName((Entity) body);
        if (body instanceof PlayerEntity) {
            names = body instanceof AbstractClientPlayerEntity && ((AbstractClientPlayerEntity) body).getModel().equals("slim")
                    ? new String[] {"player_slim", "player"} : new String[] {"player"};
        } else if (body instanceof SkeletonEntity && ((SkeletonEntity) body).getType() == 1) {
            names = new String[] {"wither_skeleton"};
        } else if (body.getClass() == ZombieEntity.class && ((ZombieEntity) body).isVillager()) {
            names = new String[] {"zombie_villager"};
        } else if (body instanceof GuardianEntity && ((GuardianEntity) body).isElder()) {
            names = new String[] {"elder_guardian"};
        } else if (body instanceof HorseBaseEntity) {
            int type = ((HorseBaseEntity) body).getType();
            names = new String[] {HORSES[type >= 0 && type < HORSES.length ? type : 0]};
        } else if (body instanceof OcelotEntity) {
            names = ((OcelotEntity) body).isTamed() ? new String[] {"cat", "ocelot"} : new String[] {"ocelot"};
        } else {
            known = known == null ? body.getClass().getSimpleName() : known;
            names = new String[] {known.replaceAll("([a-z])([A-Z])", "$1_$2").toLowerCase(Locale.ROOT)};
            for (String kind : KINDS) {
                if (kind.startsWith(known + " ")) {
                    names = kind.substring(known.length() + 1).split(" ");
                }
            }
        }
        if (main) {
            return names;
        }
        String more = names[0].equals("sheep") ? "_wool" : names[0].equals("pig") ? "_saddle"
                : names[0].equals("creeper") ? "_charge" : names[0].equals("slime") ? "_outer"
                : names[0].equals("wither") ? "_armor"
                : model instanceof BiPedModel ? Faces.inner() ? "_inner_armor" : "_outer_armor" : null;
        if (more == null) {
            return new String[0];
        }
        String[] layers = new String[names.length];
        for (int i = 0; i < names.length; i++) {
            layers[i] = names[i] + more;
        }
        return layers;
    }

    /** Puts the pack's shape for this body on the model, or takes off what it wears. */
    private static Worn put(EntityModel model, Object body, String[] names, float scale) {
        Model wanted = null;
        int ruled = 0;
        for (String name : names) {
            Kind kind = kinds.get(name);
            if (kind == null) {
                kinds.put(name, kind = kind(name));
            }
            if (kind.kin != null) {
                int[] chosen = Faces.chosen(body, kind.kin);
                wanted = kind.models.get(chosen[0]);
                ruled = chosen[1];
                break;
            }
        }
        Fitted fit = fitted.get(model);
        if (wanted == null) {
            if (fit != null) {
                fit.wear(null);
            }
            return null;
        }
        if (fit == null) {
            fitted.put(model, fit = fit(model, scale));
        }
        Worn worn = fit.made.get(wanted);
        if (worn == null) {
            fit.made.put(wanted, worn = worn(fit, wanted));
        }
        worn.rule = ruled;
        fit.wear(worn);
        return worn;
    }

    private static Kind kind(String name) {
        Kind kind = new Kind();
        for (int i = Packs.ROOTS.length - 1; i >= 0; i--) {
            for (String place : new String[] {Packs.ROOTS[i] + "cem/" + name, Packs.ROOTS[i] + "cem/" + name + "/" + name}) {
                if (!Packs.has(place + ".jem") && !Packs.has(place + ".properties") && !Packs.has(place + "2.jem")) {
                    continue;
                }
                Object kin = Faces.models(place);
                for (int number : Faces.numbers(kin)) {
                    String path = number == 1 ? place + ".jem" : Faces.variant(place, number, ".jem");
                    if (Packs.has(path)) {
                        try {
                            kind.models.put(number, model(path));
                        } catch (Exception problem) {
                            Hooks.say("Left out " + path + ". " + problem);
                        }
                    }
                }
                kind.kin = kin;
                return kind;
            }
        }
        return kind;
    }

    private static Fitted fit(EntityModel model, float scale) {
        Fitted fit = new Fitted();
        fit.wide = model.textureWidth;
        fit.tall = model.textureHeight;
        List<ModelPart> parts = new ArrayList<ModelPart>();
        for (Class<?> in = model.getClass(); in != EntityModel.class; in = in.getSuperclass()) {
            for (String line : PARTS) {
                String[] words = line.split(" ");
                if (!words[0].equals(in.getName())) {
                    continue;
                }
                for (int i = 1; i < words.length; i++) {
                    int is = words[i].indexOf('=');
                    String name = words[i].substring(0, is);
                    String field = words[i].substring(is + 1);
                    boolean more = field.startsWith("+");
                    field = more ? field.substring(1) : field;
                    Object found = Reach.get(model, in, field.substring(0, 1));
                    String which = field.substring(1);
                    if (found instanceof ModelPart[]) {
                        ModelPart[] all = (ModelPart[]) found;
                        for (int n = 0; n < all.length; n++) {
                            if (which.equals("*") || which.equals("" + n)) {
                                name(fit, parts, which.equals("*") ? name + (n + 1) : name, all[n], false);
                            }
                        }
                    } else {
                        name(fit, parts, name, (ModelPart) found, more);
                    }
                }
            }
        }
        for (ModelPart part : parts) {
            // The game writes the list of a part when it first draws it. Moving to one does that and draws nothing.
            boolean shown = part.visible;
            boolean hidden = part.hide;
            part.visible = true;
            part.hide = false;
            GlStateManager.pushMatrix();
            part.preRender(scale);
            GlStateManager.popMatrix();
            part.visible = shown;
            part.hide = hidden;
            Kept kept = new Kept();
            kept.part = part;
            kept.list = Reach.<Integer>get(part, ModelPart.class, "u");
            kept.children = part.modelList;
            fit.parts.add(kept);
        }
        return fit;
    }

    private static void name(Fitted fit, List<ModelPart> parts, String name, ModelPart part, boolean more) {
        if (part == null || fit.names.containsKey(name)) {
            return;
        }
        int at = parts.indexOf(part);
        if (at < 0) {
            at = parts.size();
            parts.add(part);
        }
        fit.names.put(name, more ? -1 - at : at);
    }

    // The files

    private static JsonObject json(String path) throws IOException {
        InputStreamReader in = new InputStreamReader(Packs.open(path), "UTF-8");
        try {
            return new JsonParser().parse(in).getAsJsonObject();
        } finally {
            in.close();
        }
    }

    private static Model model(String path) throws IOException {
        JsonObject from = json(path);
        Model model = new Model();
        model.path = path;
        model.picture = picture(from, path);
        model.size = from.has("textureSize") ? numbers(from, "textureSize", 2) : null;
        model.shadow = from.has("shadowSize") ? from.get("shadowSize").getAsFloat() : -1;
        Map<String, JsonObject> known = new HashMap<String, JsonObject>();
        for (JsonElement each : list(from, "models")) {
            JsonObject own = each.getAsJsonObject();
            JsonObject whole = new JsonObject();
            // What it is based on, then its file, and what stands here goes before both.
            JsonObject base = own.has("baseId") ? known.get(own.get("baseId").getAsString()) : null;
            if (base != null) {
                add(whole, base);
            }
            if (own.has("model")) {
                String file = Packs.place(own.get("model").getAsString(), path, ".jpm");
                if (file == null) {
                    Hooks.say("Left out a part of " + path + ". There is no " + own.get("model").getAsString());
                    continue;
                }
                add(whole, json(file));
                whole.addProperty("from", file);
            }
            add(whole, own);
            if (whole.has("id")) {
                known.put(whole.get("id").getAsString(), whole);
            }
            model.parts.add(whole);
        }
        return model;
    }

    private static void add(JsonObject to, JsonObject from) {
        for (Map.Entry<String, JsonElement> each : from.entrySet()) {
            to.add(each.getKey(), each.getValue());
        }
    }

    private static Identifier picture(JsonObject from, String by) {
        String path = from.has("texture") ? Packs.place(from.get("texture").getAsString(), by, ".png") : null;
        return path == null ? null : new Identifier(path);
    }

    private static List<JsonElement> list(JsonObject from, String name) {
        List<JsonElement> all = new ArrayList<JsonElement>();
        if (from.has(name)) {
            JsonElement found = from.get(name);
            if (found.isJsonArray()) {
                for (JsonElement each : found.getAsJsonArray()) {
                    all.add(each);
                }
            } else {
                all.add(found);
            }
        }
        return all;
    }

    private static float[] numbers(JsonObject from, String name, int count) {
        float[] all = new float[count];
        if (from.has(name)) {
            JsonArray found = from.get(name).getAsJsonArray();
            if (found.size() != count) {
                throw new IllegalArgumentException(name + " needs " + count + " numbers");
            }
            for (int i = 0; i < count; i++) {
                all[i] = found.get(i).getAsFloat();
            }
        }
        return all;
    }

    private static String word(JsonObject from, String name) {
        return from.has(name) ? from.get(name).getAsString() : "";
    }

    // The parts

    private static Worn worn(Fitted fit, Model model) {
        Worn worn = new Worn();
        worn.model = model;
        worn.glows = model.picture != null && Faces.glow(model.picture) != null;
        for (Kept kept : fit.parts) {
            Shape holder = new Shape();
            holder.list = kept.list;
            if (kept.children != null) {
                holder.inside.addAll(kept.children);
            }
            worn.holders.add(holder);
        }
        for (Map.Entry<String, Integer> each : fit.names.entrySet()) {
            int at = each.getValue();
            Shape holder = worn.holders.get(at < 0 ? -1 - at : at);
            if (at < 0) {
                Shape more = new Shape();
                holder.inside.add(more);
                worn.named.put(each.getKey(), more);
                worn.sized.put(each.getKey(), more);
            } else {
                worn.named.put(each.getKey(), fit.parts.get(at).part);
                worn.sized.put(each.getKey(), holder);
            }
        }
        float[] size = model.size == null ? new float[] {fit.wide, fit.tall} : model.size;
        TreeSet<String> unknown = new TreeSet<String>();
        List<Object[]> sums = new ArrayList<Object[]>();
        for (JsonObject from : model.parts) {
            String name = word(from, "part");
            Shape holder = worn.sized.get(name);
            if (holder == null) {
                unknown.add(name);
                continue;
            }
            if (!from.has("attach") || !from.get("attach").getAsBoolean()) {
                holder.list = 0;
                // The game's own parts that have names of their own stay, and so does what packs hung there.
                for (int i = holder.inside.size() - 1; i >= 0; i--) {
                    if (!(holder.inside.get(i) instanceof Shape) && !worn.named.containsValue(holder.inside.get(i))) {
                        holder.inside.remove(i);
                    }
                }
            }
            try {
                Shape own = shape(from, from.has("from") ? word(from, "from") : model.path, model.path, size, worn);
                holder.inside.add(own);
                worn.own.add(own);
                for (JsonElement group : list(from, "animations")) {
                    for (Map.Entry<String, JsonElement> each : group.getAsJsonObject().entrySet()) {
                        sums.add(new Object[] {own, name, each.getKey(), each.getValue().getAsString()});
                    }
                }
            } catch (RuntimeException problem) {
                Hooks.say("Left out the shape of " + name + " in " + model.path + ". " + problem);
            }
        }
        if (!unknown.isEmpty()) {
            Hooks.say("This version of Minecraft has no " + unknown + " for " + model.path + ".");
        }
        // Sums may be about parts that come after them.
        for (Object[] each : sums) {
            final Spots spots = new Spots(worn, (Shape) each[0], (String) each[1]);
            try {
                Sums.Place goal = spots.find((String) each[2]);
                if (goal == null) {
                    throw new IllegalArgumentException("There is no " + each[2]);
                }
                worn.sums.add(Sums.read((String) each[3], spots));
                worn.goals.add(goal);
            } catch (RuntimeException problem) {
                while (worn.sums.size() > worn.goals.size()) {
                    worn.sums.remove(worn.sums.size() - 1);
                }
                Hooks.say("Left out " + each[2] + " in " + model.path + ". " + problem.getMessage());
            }
        }
        return worn;
    }

    private static Shape shape(JsonObject from, String by, String or, float[] size, Worn worn) {
        Shape shape = new Shape();
        shape.id = word(from, "id");
        size = from.has("textureSize") ? numbers(from, "textureSize", 2) : size;
        shape.picture = picture(from, by);
        shape.picture = shape.picture == null ? picture(from, or) : shape.picture;
        if (shape.picture != null) {
            shape.glow = Faces.glow(shape.picture);
            worn.glows |= shape.glow != null;
        }
        String turned = word(from, "invertAxis").toLowerCase(Locale.ROOT);
        boolean[] flips = {turned.contains("x"), turned.contains("y"), turned.contains("z")};
        float[] move = numbers(from, "translate", 3);
        float[] turn = numbers(from, "rotate", 3);
        for (int i = 0; i < 3; i++) {
            spot(shape, i, flips[i] ? -move[i] : move[i]);
            spot(shape, i + 3, (float) Math.toRadians(flips[i] ? -turn[i] : turn[i]));
        }
        if (from.has("scale")) {
            shape.sx = shape.sy = shape.sz = from.get("scale").getAsFloat();
        }
        String mirror = word(from, "mirrorTexture").toLowerCase(Locale.ROOT);
        List<float[]> sides = new ArrayList<float[]>();
        for (JsonElement each : list(from, "boxes")) {
            box(each.getAsJsonObject(), flips, mirror.contains("u"), mirror.contains("v"), size, sides);
        }
        draw(shape, sides);
        LISTS.add(shape.list);
        for (String name : new String[] {"submodel", "submodels"}) {
            for (JsonElement each : list(from, name)) {
                shape.inside.add(shape(each.getAsJsonObject(), by, or, size, worn));
            }
        }
        return shape;
    }

    private static void draw(Shape shape, List<float[]> sides) {
        if (sides.isEmpty()) {
            return;
        }
        shape.list = GL11.glGenLists(1);
        GL11.glNewList(shape.list, GL11.GL_COMPILE);
        BufferBuilder to = Tessellator.getInstance().getBuffer();
        to.begin(GL11.GL_QUADS, VertexFormats.ENTITY);
        for (float[] side : sides) {
            for (int i = 0; i < 20; i += 5) {
                to.vertex(side[i] / 16, side[i + 1] / 16, side[i + 2] / 16).texture(side[i + 3], side[i + 4])
                        .normal(side[20], side[21], side[22]).next();
            }
        }
        Tessellator.getInstance().draw();
        GL11.glEndList();
    }

    static void drop(ModelPart made) {
        GL11.glDeleteLists(((Shape) made).list, 1);
    }

    /** A part with a picture of its own, for `drop` once it isn't needed. */
    static ModelPart made(List<float[]> sides, Identifier picture, Identifier glow) {
        Shape shape = new Shape();
        shape.picture = picture;
        shape.glow = glow;
        draw(shape, sides);
        return shape;
    }

    /** Six sides, each with four corners from its top left on: where they are, and where in the picture. Then where it looks. */
    private static void box(JsonObject from, boolean[] flips, boolean mirrorU, boolean mirrorV, float[] size, List<float[]> to) {
        float[] c = numbers(from, "coordinates", 6);
        float all = from.has("sizeAdd") ? from.get("sizeAdd").getAsFloat() : 0;
        float[] more = numbers(from, "sizesAdd", 3);
        float[][] at = new float[3][];
        for (int i = 0; i < 3; i++) {
            float low = flips[i] ? -c[i] - c[i + 3] : c[i];
            at[i] = new float[] {low - all - more[i], low + c[i + 3] + all + more[i]};
        }
        if (mirrorU) {
            at[0] = new float[] {at[0][1], at[0][0]};
        }
        if (mirrorV) {
            at[1] = new float[] {at[1][1], at[1][0]};
        }
        float[][] uv = new float[6][];
        if (from.has("textureOffset")) {
            float[] o = numbers(from, "textureOffset", 2);
            float u = o[0];
            float v = o[1];
            float w = (float) Math.floor(c[3]);
            float h = (float) Math.floor(c[4]);
            float d = (float) Math.floor(c[5]);
            uv = uv(u, v, w, h, d);
        } else {
            String[] sides = FACES.split(" ");
            String[] others = "Up Down Front Back Left Right".split(" ");
            for (int i = 0; i < 6; i++) {
                String name = from.has("uv" + sides[i]) ? "uv" + sides[i] : "uv" + others[i];
                uv[i] = from.has(name) ? numbers(from, name, 4) : null;
            }
        }
        sides(at, uv, size, mirrorU, mirrorV, to);
    }

    /** How the game lays the six sides of a box out from one corner. */
    static float[][] uv(float u, float v, float w, float h, float d) {
        return new float[][] {{u + d + w, v + d, u + d, v}, {u + d + w + w, v, u + d + w, v + d},
            {u + d, v + d, u + d + w, v + d + h}, {u + d + w + d, v + d, u + d + w + d + w, v + d + h},
            {u + d + w, v + d, u + d + w + d, v + d + h}, {u, v + d, u + d, v + d + h}};
    }

    /** The same from places that are known: where it starts, and how large it is. */
    static void box(float[] c, float out, float[][] uv, float size, List<float[]> to) {
        float[][] at = new float[3][];
        for (int i = 0; i < 3; i++) {
            at[i] = new float[] {c[i] - out, c[i] + c[i + 3] + out};
        }
        sides(at, uv, new float[] {size, size}, false, false, to);
    }

    private static void sides(float[][] at, float[][] uv, float[] size, boolean mirrorU, boolean mirrorV, List<float[]> to) {
        // For each side the ends of x, y and z at its corners, from top left to bottom left, bottom right and top right.
        int[][] corners = {{1, 0, 0, 1, 0, 1, 0, 0, 1, 0, 0, 0}, {1, 1, 1, 1, 1, 0, 0, 1, 0, 0, 1, 1},
            {0, 0, 0, 0, 1, 0, 1, 1, 0, 1, 0, 0}, {1, 0, 1, 1, 1, 1, 0, 1, 1, 0, 0, 1},
            {1, 0, 0, 1, 1, 0, 1, 1, 1, 1, 0, 1}, {0, 0, 1, 0, 1, 1, 0, 1, 0, 0, 0, 0}};
        int[][] looks = {{0, -1, 0}, {0, 1, 0}, {0, 0, -1}, {0, 0, 1}, {1, 0, 0}, {-1, 0, 0}};
        for (int side = 0; side < 6; side++) {
            if (uv[side] == null) {
                continue;
            }
            float[] made = new float[23];
            for (int i = 0; i < 4; i++) {
                // A mirrored side is seen from behind, so its corners go the other way around.
                int corner = mirrorU != mirrorV ? 3 - i : i;
                for (int axis = 0; axis < 3; axis++) {
                    made[i * 5 + axis] = at[axis][corners[side][corner * 3 + axis]];
                }
                made[i * 5 + 3] = uv[side][corner < 2 ? 0 : 2] / size[0];
                made[i * 5 + 4] = uv[side][corner == 1 || corner == 2 ? 3 : 1] / size[1];
            }
            made[20] = looks[side][0] * (mirrorU ? -1 : 1);
            made[21] = looks[side][1] * (mirrorV ? -1 : 1);
            made[22] = looks[side][2];
            to.add(made);
        }
    }

    /** A part of a pack, or what holds those that belong to one of the game's parts. */
    private static final class Shape extends ModelPart {
        String id = "";
        int list;
        float sx = 1;
        float sy = 1;
        float sz = 1;
        boolean shown = true;
        boolean boxes = true;
        Identifier picture;
        Identifier glow;
        final List<ModelPart> inside = new ArrayList<ModelPart>();

        Shape() {
            super(NOBODY);
            NOBODY.parts.clear();
        }

        @Override
        public void render(float scale) {
            if (!shown || layer && picture != null) {
                return;
            }
            GlStateManager.pushMatrix();
            GlStateManager.translate(pivotX * scale, pivotY * scale, pivotZ * scale);
            if (posZ != 0) {
                GlStateManager.rotate(posZ * 57.295776f, 0, 0, 1);
            }
            if (posY != 0) {
                GlStateManager.rotate(posY * 57.295776f, 0, 1, 0);
            }
            if (posX != 0) {
                GlStateManager.rotate(posX * 57.295776f, 1, 0, 0);
            }
            if (sx != 1 || sy != 1 || sz != 1) {
                GlStateManager.scale(sx, sy, sz);
            }
            Identifier before = Faces.bound();
            if (picture != null) {
                Faces.bind(Faces.laid() ? glow : picture);
            }
            if (boxes && list != 0) {
                GlStateManager.callList(list);
            }
            for (int i = 0; i < inside.size(); i++) {
                inside.get(i).render(scale);
            }
            if (picture != null) {
                Faces.bind(before);
            }
            GlStateManager.popMatrix();
        }

        Shape find(String wanted) {
            for (ModelPart part : inside) {
                Shape found = !(part instanceof Shape) ? null : ((Shape) part).id.equals(wanted) ? (Shape) part
                        : ((Shape) part).find(wanted);
                if (found != null) {
                    return found;
                }
            }
            return null;
        }
    }

    private static void spot(ModelPart part, int which, float to) {
        switch (which) {
            case 0: part.pivotX = to; break;
            case 1: part.pivotY = to; break;
            case 2: part.pivotZ = to; break;
            case 3: part.posX = to; break;
            case 4: part.posY = to; break;
            default: part.posZ = to; break;
        }
    }

    private static float spot(ModelPart part, int which) {
        return which == 0 ? part.pivotX : which == 1 ? part.pivotY : which == 2 ? part.pivotZ : which == 3 ? part.posX
                : which == 4 ? part.posY : part.posZ;
    }

    // What sums read and write

    /** The names in the sums of one part. */
    private static final class Spots implements Sums.Names {
        final Worn worn;
        final Shape own;
        final String part;

        Spots(Worn worn, Shape own, String part) {
            this.worn = worn;
            this.own = own;
            this.part = part;
        }

        @Override
        public Sums.Place find(String name) {
            int dot = name.lastIndexOf('.');
            String end = name.substring(dot + 1);
            for (String kept : new String[] {"var.", "varb.", "global_var.", "global_varb."}) {
                if (name.startsWith(kept)) {
                    return new Memory(name, kept.startsWith("global"));
                }
            }
            if (name.startsWith("render.")) {
                return new Shade(end);
            }
            if (dot < 0) {
                return Fact.known(name) ? new Fact(name) : null;
            }
            String[] path = name.substring(0, dot).split(":");
            ModelPart at;
            Shape sized;
            if (path[0].equals("this")) {
                at = sized = own;
            } else {
                String first = path[0].equals("part") ? part : path[0];
                at = worn.named.get(first);
                sized = worn.sized.get(first);
                for (Shape each : worn.own) {
                    if (sized == null) {
                        at = sized = each.id.equals(first) ? each : each.find(first);
                    }
                }
            }
            for (int i = 1; i < path.length && sized != null; i++) {
                at = sized = sized.find(path[i]);
            }
            int which = Arrays.asList(SPOTS.trim().split(" ")).indexOf(end);
            return sized == null || which < 0 ? null : new Spot(worn, at, sized, which);
        }
    }

    private static final class Spot implements Sums.Place {
        final Worn worn;
        final ModelPart at;
        final Shape sized;
        final int which;

        Spot(Worn worn, ModelPart at, Shape sized, int which) {
            this.worn = worn;
            this.at = at;
            this.sized = sized;
            this.which = which;
        }

        @Override
        public float get() {
            switch (which) {
                case 6: return sized.sx;
                case 7: return sized.sy;
                case 8: return sized.sz;
                case 9: return sized.shown && at.visible && !at.hide ? 1 : 0;
                case 10: return sized.boxes ? 1 : 0;
                default: return spot(at, which);
            }
        }

        @Override
        public void set(float to) {
            switch (which) {
                case 6: sized.sx = to; break;
                case 7: sized.sy = to; break;
                case 8: sized.sz = to; break;
                case 9: sized.shown = to != 0; break;
                case 10: sized.boxes = to != 0; break;
                default:
                    if (!(at instanceof Shape) && !worn.before.containsKey(at)) {
                        float[] before = new float[6];
                        for (int i = 0; i < 6; i++) {
                            before[i] = spot(at, i);
                        }
                        worn.before.put(at, before);
                    }
                    spot(at, which, to);
            }
        }
    }

    /** A value that a pack keeps with a creature, or for all of them. */
    private static final class Memory implements Sums.Place {
        final String name;
        final boolean all;

        Memory(String name, boolean all) {
            this.name = name;
            this.all = all;
        }

        private float[] value() {
            Mind mind = all || who == null ? null : minds.get(who);
            Map<String, float[]> in = mind == null ? SHARED : mind.values;
            float[] value = in.get(name);
            if (value == null) {
                in.put(name, value = new float[1]);
            }
            return value;
        }

        @Override
        public float get() {
            return value()[0];
        }

        @Override
        public void set(float to) {
            value()[0] = to;
        }
    }

    /** The shadow below a creature. Where a rope or fire is can't be moved. */
    private static final class Shade implements Sums.Place {
        final String name;

        Shade(String name) {
            this.name = name;
        }

        @Override
        public float get() {
            boolean size = name.equals("shadow_size");
            if (!(who instanceof Entity) || !size && !name.equals("shadow_opacity")) {
                return 0;
            }
            return Reach.<Float>get(MinecraftClient.getInstance().getEntityRenderManager().getRenderer((Entity) who),
                    EntityRenderer.class, size ? "c" : "d");
        }

        @Override
        public void set(float to) {
            if (name.equals("shadow_size") || name.equals("shadow_opacity")) {
                shade(name.equals("shadow_size"), Math.max(0, to));
            }
        }
    }

    /** What is known about the world and the creature. */
    private static final class Fact implements Sums.Place {
        /** Those that are always 0 here: the game has no such thing, or doesn't tell the player's side. */
        private static final String NEVER = " anger_time anger_time_start is_glowing is_in_ground is_on_head is_on_shoulder"
                + " swing_progress_left is_swinging_left_arm is_holding_item_left is_crawling is_swimming is_in_item_frame"
                + " is_first_person_hand is_in_hand ";
        private static final String KNOWN = " time day_time day_count limb_swing limb_speed age head_pitch head_yaw player_pos_x"
                + " player_pos_y player_pos_z player_rot_x player_rot_y frame_time frame_counter dimension rule_index health"
                + " hurt_time death_time max_health pos_x pos_y pos_z rot_x rot_y swing_progress swing_progress_right id"
                + " move_forward move_strafing distance height_above_ground fluid_depth fluid_depth_down fluid_depth_up"
                + " is_aggressive is_alive is_burning is_child is_hurt is_in_gui is_in_lava is_in_water is_invisible"
                + " is_on_ground is_ridden is_riding is_sitting is_sneaking is_sprinting is_tamed is_wet is_climbing"
                + " is_blocking is_jumping is_right_handed is_swinging_right_arm is_using_item is_holding_item_right"
                + " is_paused is_hovered is_player_first_person is_player_third_person is_player_third_person_reversed ";

        final String name;

        Fact(String name) {
            this.name = name;
        }

        static boolean known(String name) {
            return KNOWN.contains(" " + name + " ") || NEVER.contains(" " + name + " ");
        }

        @Override
        public void set(float to) {}

        @Override
        public float get() {
            MinecraftClient client = MinecraftClient.getInstance();
            switch (name) {
                case "limb_swing": return swing;
                case "limb_speed": return speed;
                case "age": return age;
                case "head_yaw": return yaw;
                case "head_pitch": return pitch;
                case "frame_time": return passed;
                case "frame_counter": return frame;
                case "rule_index": return rule;
                case "is_paused": return is(client.isPaused());
                case "is_right_handed": return 1;
                case "is_player_first_person": return is(client.options.perspective == 0);
                case "is_player_third_person": return is(client.options.perspective == 1);
                case "is_player_third_person_reversed": return is(client.options.perspective == 2);
                default:
            }
            if (client.world != null) {
                switch (name) {
                    case "time": return client.world.getLastUpdateTime() % 27720 + part;
                    case "day_time": return client.world.getTimeOfDay() % 24000 + part;
                    case "day_count": return client.world.getTimeOfDay() / 24000;
                    case "dimension": return client.world.dimension.getType();
                    default:
                }
            }
            if (name.startsWith("player_") && client.player != null) {
                return where(client.player, name.substring(7));
            }
            if (who instanceof BlockEntity) {
                BlockPos at = ((BlockEntity) who).getPos();
                return name.equals("pos_x") ? at.getX() : name.equals("pos_y") ? at.getY() : name.equals("pos_z") ? at.getZ()
                        : name.equals("id") ? Faces.mixed(at.hashCode(), 0) & 0xFFFF : 0;
            }
            if (!(who instanceof Entity)) {
                return 0;
            }
            Entity e = (Entity) who;
            switch (name) {
                case "id": return e.getEntityId();
                case "distance": return client.player == null ? 0 : e.distanceTo(client.player);
                case "height_above_ground": return above(e);
                case "fluid_depth": return wet(e, 1) + wet(e, -1);
                case "fluid_depth_up": return wet(e, 1);
                case "fluid_depth_down": return wet(e, -1);
                case "is_aggressive": return is(e instanceof EndermanEntity && ((EndermanEntity) e).isAngry()
                        || e instanceof WolfEntity && ((WolfEntity) e).isAngry()
                        || e instanceof GhastEntity && ((GhastEntity) e).isShooting());
                case "is_alive": return is(e.isAlive());
                case "is_burning": return is(e.isOnFire());
                case "is_in_gui": return is(client.currentScreen != null && e == client.player && client.options.perspective == 0);
                case "is_in_lava": return is(e.isTouchingLava());
                case "is_in_water": return is(e.isTouchingWater());
                case "is_invisible": return is(e.isInvisible());
                case "is_on_ground": return is(e.onGround);
                case "is_ridden": return is(e.rider != null);
                case "is_riding": return is(e.vehicle != null);
                case "is_sneaking": return is(e.isSneaking());
                case "is_sprinting": return is(e.isSprinting());
                case "is_wet": return is(e.tickFire());
                case "is_hovered": return is(client.targetedEntity == e);
                case "is_tamed": return is(e instanceof TameableEntity && ((TameableEntity) e).isTamed()
                        || e instanceof HorseBaseEntity && ((HorseBaseEntity) e).isTame());
                case "is_sitting": return is(e instanceof TameableEntity && ((TameableEntity) e).isSitting());
                default:
            }
            if (name.startsWith("pos_") || name.startsWith("rot_")) {
                return where(e, name);
            }
            if (!(e instanceof LivingEntity)) {
                return 0;
            }
            LivingEntity l = (LivingEntity) e;
            switch (name) {
                case "health": return l.getHealth();
                case "max_health": return l.getMaxHealth();
                case "hurt_time": return l.hurtTime > 0 ? l.hurtTime - part : 0;
                case "death_time": return l.deathTime > 0 ? l.deathTime + part : 0;
                case "is_hurt": return is(l.hurtTime > 0);
                case "is_child": return is(l.isBaby());
                case "is_climbing": return is(l.isClimbing());
                case "swing_progress":
                case "swing_progress_right": return l.getHandSwingProgress(part);
                case "is_swinging_right_arm": return is(l.handSwinging);
                case "is_holding_item_right": return is(l.getStackInHand() != null);
                case "is_using_item": return is(l instanceof PlayerEntity && ((PlayerEntity) l).isUsingItem());
                case "is_blocking": return is(l instanceof PlayerEntity && ((PlayerEntity) l).method_2611());
                case "is_jumping": return is(Reach.<Boolean>get(l, LivingEntity.class, "aY"));
                case "move_forward": return moving(l, false);
                case "move_strafing": return moving(l, true);
                default: return 0;
            }
        }

        private static float is(boolean yes) {
            return yes ? 1 : 0;
        }

        private static float where(Entity e, String what) {
            switch (what) {
                case "pos_x": return (float) (e.prevX + (e.x - e.prevX) * part);
                case "pos_y": return (float) (e.prevY + (e.y - e.prevY) * part);
                case "pos_z": return (float) (e.prevZ + (e.z - e.prevZ) * part);
                case "rot_x": return (float) Math.toRadians(e.prevPitch + (e.pitch - e.prevPitch) * part);
                default: {
                    if (!(e instanceof LivingEntity)) {
                        return (float) Math.toRadians(e.prevYaw + (e.yaw - e.prevYaw) * part);
                    }
                    float from = ((LivingEntity) e).prevBodyYaw;
                    return (float) Math.toRadians(from + (((LivingEntity) e).bodyYaw - from) * part);
                }
            }
        }

        /** How it goes ahead or to the right, from where it was, since only its own game knows its keys. */
        private static float moving(LivingEntity e, boolean side) {
            double x = e.x - e.prevX;
            double z = e.z - e.prevZ;
            double far = Math.sqrt(x * x + z * z);
            if (far < 0.003) {
                return 0;
            }
            double at = Math.toRadians(e.bodyYaw);
            return (float) ((side ? -Math.cos(at) * x - Math.sin(at) * z : -Math.sin(at) * x + Math.cos(at) * z) / far);
        }

        private static float above(Entity e) {
            BlockPos at = new BlockPos(e);
            for (int i = 0; i < 64 && at.getY() - i > 0; i++) {
                Block block = e.world.getBlockState(at.down(i)).getBlock();
                if (block.getMaterial().blocksMovement()) {
                    return Math.max(0, (float) (e.y - (at.getY() - i) - block.getMaxY()));
                }
            }
            return 0;
        }

        private static float wet(Entity e, int way) {
            BlockPos at = new BlockPos(e);
            int deep = 0;
            while (deep < 64 && e.world.getBlockState(at.up(deep * way)).getBlock().getMaterial().isFluid()) {
                deep++;
            }
            double in = e.y - at.getY();
            return deep == 0 ? 0 : Math.max(0, (float) (way > 0 ? deep - in : deep - 1 + in));
        }
    }
}
