package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import java.lang.reflect.Field;
import java.nio.ByteBuffer;
import java.nio.FloatBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Calendar;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.MouseInput;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.DrawableHelper;
import net.minecraft.client.gui.hud.ChatHud;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.client.option.GameOptions;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.client.particle.ParticleManager;
import net.minecraft.client.render.DiffuseLighting;
import net.minecraft.client.resource.ResourcePackLoader;
import net.minecraft.client.resource.language.I18n;
import net.minecraft.client.util.Window;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.effect.StatusEffectInstance;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.client.particle.ParticleType;
import net.minecraft.scoreboard.ScoreboardObjective;
import net.minecraft.text.LiteralText;
import net.minecraft.text.Text;
import net.minecraft.util.Identifier;
import net.minecraft.util.math.BlockPos;
import net.minecraft.world.World;
import org.lwjgl.input.Keyboard;
import org.lwjgl.input.Mouse;
import org.lwjgl.opengl.GL11;
import org.lwjgl.opengl.GL12;

/**
 * Shows the game to the plugins and carries out the changes they ask for.
 * Plugins run in Kestrel's library. Nothing here moves, aims or attacks.
 */
public final class Plugins {
    private static final Identifier INVENTORY = new Identifier("textures/gui/container/inventory.png");
    private static final float NONE = Float.NaN;
    private static final long START = System.nanoTime();

    /** Where each change sits in `values`. Kestrel's library sends the names once. */
    private static final Map<String, Integer> PLACES = new HashMap<String, Integer>();
    private static float[] values = {};

    // Looked up once, since they are asked for all the time.
    private static int quiet, zoom, zoomSlow, zoomGlide, zoomWheel, bright, time, rain, around, sprint, sneak, shake, hurtColor, hurtPlayers, hurtStrength,
            fire, blur, lineColor, lineStrength, lineWidth, cross, crossColor, crossSize, crossGap, crossWidth, particles,
            boxes, ownName, nameSize, pings, boardHidden, boardNumbers, chatTimes, chatClear, chatLong,
            handX, handY, handSize, handSwords, crossTint, crossGrow, crossSpread, crossMark, crossDot, crossOutline, crossStrength,
            crossBlend, crossContrast, crossThird;

    private static int upDown;
    private static int[] watched = {};
    private static long sampled;
    private static int attacks;
    private static int uses;
    private static int hits;
    private static int hurts;
    private static float reach;
    private static LivingEntity target;
    private static float aimed;
    private static long struck;
    private static long swung;
    private static int targetHurt;
    // Only against other players, for the player's own stats.
    private static int won;
    private static int swings;
    private static int landed;
    private static float reaches;
    private static int ownHurt;

    private Plugins() {}

    static void names(String all) {
        PLACES.clear();
        for (String name : all.split(",")) {
            PLACES.put(name, PLACES.size());
        }
        values = new float[PLACES.size()];
        Arrays.fill(values, NONE);
        zoom = place("zoom");
        zoomSlow = place("zoom_slow");
        zoomGlide = place("zoom_glide");
        zoomWheel = place("zoom_wheel");
        bright = place("bright");
        time = place("time");
        rain = place("rain");
        around = place("look_around");
        Free.places();
        Bar.places();
        sprint = place("sprint");
        sneak = place("sneak");
        Old.swing = place("old_swing");
        Old.pose = place("old_pose");
        Old.third = place("old_third");
        Old.items = place("old_items");
        Limbs.kinds = place("limbs");
        Limbs.glide = place("limbs_glide");
        shake = place("hurt_shake");
        hurtColor = place("hurt_color");
        hurtPlayers = place("hurt_players");
        hurtStrength = place("hurt_strength");
        fire = place("fire_height");
        blur = place("blur");
        lineColor = place("outline_color");
        lineStrength = place("outline_strength");
        lineWidth = place("outline_width");
        cross = place("crosshair");
        crossColor = place("crosshair_color");
        crossSize = place("crosshair_size");
        crossGap = place("crosshair_gap");
        crossWidth = place("crosshair_width");
        particles = place("particles");
        boxes = place("hitboxes");
        ownName = place("own_name");
        nameSize = place("name_size");
        pings = place("ping_numbers");
        boardHidden = place("board_hidden");
        boardNumbers = place("board_numbers");
        chatTimes = place("chat_times");
        chatClear = place("chat_clear");
        chatLong = place("chat_long");
        handX = place("hand_x");
        handY = place("hand_y");
        handSize = place("hand_size");
        handSwords = place("hand_swords");
        crossTint = place("crosshair_tint");
        crossGrow = place("crosshair_grow");
        crossSpread = place("crosshair_spread");
        crossMark = place("crosshair_mark");
        crossDot = place("crosshair_dot");
        crossOutline = place("crosshair_outline");
        crossStrength = place("crosshair_strength");
        crossBlend = place("crosshair_blend");
        crossContrast = place("crosshair_contrast");
        crossThird = place("crosshair_third");
        Marks.dropStyle = place("drop_style");
        Marks.dropSize = place("drop_size");
        Marks.fuse = place("tnt_timer");
        Marks.shine = place("shine_color");
        Marks.fill = place("outline_fill");
        Marks.fillFace = place("outline_face");
        Marks.chunks = place("chunk_lines");
        Cut.color = place("selection");
        Marks.kill = place("kill_sound");
        Names.hide = place("hide_names");
        Names.skins = place("hide_skins");
        Parts.details = place("item_details");
        Ears.places();
        quiet = place("quiet");
        Boxes.quick = place("quick_items");
        Records.shown = place("stats_shown");
        Terrain.match = place("match_view");
        Facts.open = place("debug_open");
        Facts.graphs = place("debug_graphs");
        Facts.plain = place("debug_plain");
        upDown = place("up_down");
        Extras.places();
    }

    static int place(String name) {
        Integer at = PLACES.get(name);
        if (at == null) {
            throw new IllegalStateException("The add-on and its library don't match (" + name + ").");
        }
        return at;
    }

    /** What the plugins want for this, or `usual`. */
    static float get(int place, float usual) {
        return place < values.length && values[place] == values[place] ? values[place] : usual;
    }

    static boolean on(int place) {
        return get(place, 0) > 0;
    }

    private static MinecraftClient client() {
        return MinecraftClient.getInstance();
    }

    /** Kestrel stopped, so everything goes back to how the game does it. */
    static void stop() {
        Arrays.fill(values, NONE);
        apply(client());
    }

    // The HUD

    static boolean ran;

    /** The game drew its own HUD. Kestrel's comes on top, below any open screen. */
    static void hud(MinecraftClient client, float scale) {
        run(client, scale, !client.options.debugEnabled || Parts.on);
    }

    /** The frame is over. Without a HUD, such as with F1, keys and changes still count. */
    static void unseen(MinecraftClient client, float scale) {
        if (!ran && client.world != null && client.player != null && !Replay.on()) {
            run(client, scale, false);
        }
        ran = false;
    }

    /** The HUD is edited in the main menu, so it shows with examples. */
    static void edited(MinecraftClient client, float scale) {
        Parts.send(client);
        run(client, scale, true);
        // Nobody asks for it here, and the next world starts afresh.
        ran = false;
    }

    private static void run(MinecraftClient client, float scale, boolean seen) {
        ran = true;
        boolean plays = client.world != null && client.player != null;
        Terrain.server(client, plays);
        Facts.step(client, plays);
        Homes.step(client, plays);
        if (seen && plays) {
            Extras.edges(client);
            Players.tell();
            Parts.tell(client);
        }
        ByteBuffer b = Native.begin();
        // Kestrel draws nothing into a window without a size.
        b.putInt(seen ? client.width : 0).putInt(seen ? client.height : 0).putFloat(scale);
        long now = System.nanoTime();
        ChatHud chat = client.inGameHud.getChatHud();
        boolean board = now - boardSeen < 1000000000L && boardRows > 0;
        b.putFloat(new Window(client).getScaleFactor());
        b.putFloat(chat.getWidth() + 6).putFloat(chat.getHeight());
        Talk.look(b, client.options);
        b.putFloat(board ? boardWide + 4 : 0).putFloat(board ? boardRows : 0);
        boolean due = plays && now - sampled >= 7000000;
        Native.on(due);
        if (due) {
            sampled = now;
            held(b, client);
            look(b, client, now);
        }
        Between.stop();
        int draws = Native.hud();
        Between.items((draws & 32) != 0);
        Players.on = (draws & 1) != 0;
        Parts.on = (draws & 2) != 0;
        Parts.classic = (draws & 4) != 0;
        opens = (draws & 8) != 0;
        Parts.covers = (draws & 16) != 0;
        b = Native.block();
        for (int i = 0; i < how.length; i++) {
            how[i] = b.getInt();
            for (int n = 0; n < 3; n++) {
                places[i][n] = b.getFloat();
            }
        }
        watched = new int[Math.max(0, Math.min(b.getInt(), 512))];
        for (int i = 0; i < watched.length; i++) {
            watched[i] = b.getInt();
        }
        Arrays.fill(values, NONE);
        for (int left = b.getInt(); left > 0; left--) {
            int at = b.getInt();
            float value = b.getFloat();
            if (at >= 0 && at < values.length) {
                values[at] = value;
            }
        }
        Parts.want(Native.read());
        String say = Native.read();
        Extras.wishes(Native.read());
        Reticle.code = Native.read();
        Extras.marked(Native.read());
        String moments = Native.read();
        if (!say.isEmpty() && client.player != null) {
            client.player.sendChatMessage(say);
        }
        if (seen) {
            pictures(client, b, false);
        }
        if (!moments.isEmpty()) {
            // This uses the block again, so it comes after everything in it.
            Tape.mark(moments);
        }
        if (plays) {
            apply(client);
        }
    }

    /** The key for a plugin's own screen went down. */
    static boolean opens;

    /** A key that the self-running test holds. */
    static int pretend;

    private static boolean down(int code) {
        if (code == pretend && code != 0) {
            return true;
        }
        try {
            return code < 0 ? Mouse.isButtonDown(code + 100) : code > 0 && code < 256 && Keyboard.isKeyDown(code);
        } catch (RuntimeException unknown) {
            return false;
        }
    }

    private static boolean down(KeyBinding key) {
        return key.getCode() != 0 && down(key.getCode());
    }

    /** Which of the plugins' own keys are down. */
    private static void held(ByteBuffer b, MinecraftClient client) {
        int[] down = new int[watched.length];
        int count = 0;
        for (int code : watched) {
            if (client.currentScreen == null && down(code)) {
                down[count++] = code;
            }
        }
        b.putInt(count);
        for (int i = 0; i < count; i++) {
            b.putInt(down[i]);
        }
    }

    private static void flag(ByteBuffer b, boolean on) {
        b.put((byte) (on ? 1 : 0));
    }

    static void words(ByteBuffer b, String text, int room) {
        byte[] bytes = (text == null ? "" : text.replaceAll("§.", "")).getBytes(StandardCharsets.UTF_8);
        int length = Math.min(bytes.length, room);
        // Don't cut a character in half.
        while (length < bytes.length && length > 0 && (bytes[length] & 0xC0) == 0x80) {
            length--;
        }
        b.put(bytes, 0, length);
        for (int i = length; i < room; i++) {
            b.put((byte) 0);
        }
    }

    /** The groups of crates/sdk/src/live.rs, in the same order. */
    private static void look(ByteBuffer b, MinecraftClient client, long nano) {
        PlayerEntity p = client.player;
        GameOptions o = client.options;
        World world = client.world;
        boolean free = client.currentScreen == null;

        Calendar c = Calendar.getInstance();
        Runtime machine = Runtime.getRuntime();
        b.putInt((int) ((nano - START) / 1000000)).putInt(MinecraftClient.getCurrentFps());
        b.putInt(c.get(Calendar.YEAR)).putInt(c.get(Calendar.MONTH) + 1).putInt(c.get(Calendar.DAY_OF_MONTH));
        b.putInt(c.get(Calendar.DAY_OF_WEEK) - 1);
        b.putInt(c.get(Calendar.HOUR_OF_DAY)).putInt(c.get(Calendar.MINUTE)).putInt(c.get(Calendar.SECOND));
        b.putInt((int) (machine.totalMemory() - machine.freeMemory() >> 20)).putInt((int) (machine.maxMemory() >> 20));

        // The real keys, since a plugin may be holding sprint or sneak itself.
        for (KeyBinding key : new KeyBinding[] {o.forwardKey, o.leftKey, o.backKey, o.rightKey, o.jumpKey, o.sneakKey,
                o.sprintKey, o.attackKey, o.useKey}) {
            flag(b, free && (key.isPressed() && key != o.sprintKey && key != o.sneakKey || down(key)));
        }
        b.putInt(attacks).putInt(uses);

        b.putDouble(p.x).putDouble(p.y).putDouble(p.z).putFloat(p.yaw).putFloat(p.pitch);
        b.putFloat(p.getHealth()).putFloat(p.getMaxHealth()).putFloat(p.getAbsorption());
        b.putInt(p.getHungerManager().getFoodLevel()).putFloat(p.getHungerManager().getSaturationLevel());
        b.putInt(p.getAir()).putInt(p.getArmorProtectionValue()).putInt(p.experienceLevel).putFloat(p.experienceProgress);
        flag(b, p.onGround);
        flag(b, p.isSprinting());
        flag(b, p.isSneaking());
        flag(b, p.abilities.flying);
        flag(b, p.vehicle != null);
        flag(b, p.isTouchingWater());
        b.putInt(world.dimension.getType());

        item(b, p.getMainHandStack());
        for (int i = 3; i >= 0; i--) {
            item(b, p.inventory.armor[i]);
        }
        for (ItemStack stack : p.inventory.main) {
            boolean some = stack != null && stack.getItem() != null;
            b.putInt(some ? Item.getRawId(stack.getItem()) : 0).putInt(some ? stack.getDamage() : 0)
                    .putInt(some ? stack.count : 0);
        }
        b.putInt(p.inventory.selectedSlot);
        int effects = 0;
        for (Object each : p.getStatusEffectInstances()) {
            StatusEffectInstance e = (StatusEffectInstance) each;
            if (effects == 16) {
                break;
            }
            effects++;
            b.putInt(e.getEffectId()).putInt(e.getAmplifier() + 1);
            b.putInt(e.isPermanent() ? Integer.MAX_VALUE : e.getDuration() / 20);
            words(b, I18n.translate(e.getTranslationKey()), 28);
        }
        for (; effects < 16; effects++) {
            b.putInt(0).putInt(0).putInt(0);
            words(b, "", 28);
        }

        BlockPos here = new BlockPos(p.x, p.y, p.z);
        // The world's own time, whatever a plugin shows in this frame.
        long day = changed == null ? world.getLevelProperties().getTimeOfDay() : realTime;
        b.putInt((int) day).putInt((int) Math.floorMod(day, 24000L));
        flag(b, changed == null ? world.isRaining() : realRain[1] > 0.2);
        b.putInt(world.getLightLevel(here)).putInt(world.getLoadedEntities().size()).putInt(chunks(client, nano));
        words(b, world.getBiome(here).name, 32);
        List<?> packs = client.getResourcePackLoader().getSelectedResourcePacks();
        words(b, packs.isEmpty() ? "Default"
                : ((ResourcePackLoader.Entry) packs.get(0)).getName().replaceAll("\\.zip$", ""), 48);

        boolean away = !client.isInSingleplayer() && client.getCurrentServerEntry() != null;
        PlayerListEntry entry = away ? client.player.networkHandler.getPlayerListEntry(p.getUuid()) : null;
        flag(b, away);
        b.putInt(entry == null ? 0 : Math.max(0, entry.getLatency()));
        b.putInt(client.player.networkHandler.getPlayerList().size());
        words(b, away ? client.getCurrentServerEntry().address : "", 64);

        fight(p);
        b.putInt(hits).putInt(hurts).putFloat(reach);
        flag(b, aims(client));
        flag(b, false);
        // Kestrel counts these itself. Plugins never see them.
        b.putInt(won).putInt(swings).putInt(landed).putFloat(reaches);
        b.putInt(wheel);
        b.putInt(mined);
        Entity aimed = client.result != null && client.result.type == net.minecraft.util.hit.BlockHitResult.Type.ENTITY
                ? client.result.entity : null;
        flag(b, aimed instanceof LivingEntity && !(aimed instanceof PlayerEntity) && !aimed.isInvisible()
                && !(aimed instanceof net.minecraft.entity.decoration.ArmorStandEntity));
        ItemStack used = p.isUsingItem() ? p.getUsedItem() : null;
        float drawn = used != null && used.getItem() instanceof net.minecraft.item.BowItem ? p.getRemainingUseTime() / 20f : 0;
        // As the bow works it out for the arrow.
        b.putFloat(drawn > 0 ? Math.min(1, Math.max(0.01f, (drawn * drawn + drawn * 2) / 3)) : 0);
        Ears.tell(b, p);
        Extras.tell(b, client, p);
    }

    private static int chunks;
    private static long counted;

    /** How many parts of the world the game draws, a few times a second. */
    private static int chunks(MinecraftClient client, long now) {
        if (now - counted > 250000000L) {
            counted = now;
            String all = client.worldRenderer.getChunksDebugString();
            int end = all.indexOf('/');
            chunks = end < 3 ? 0 : Integer.parseInt(all.substring(3, end).trim());
        }
        return chunks;
    }

    private static int mined;

    /** The player broke a block, or tried to in creative mode. */
    public static void mine() {
        mined++;
    }

    private static int wheel;

    /** The mouse wheel turned while playing. */
    public static void wheel(Object inventory, int by) {
        wheel += Integer.signum(by);
        if (!on(zoomWheel)) {
            net.minecraft.entity.player.PlayerInventory own = (net.minecraft.entity.player.PlayerInventory) inventory;
            int step = Extras.scrolls(by, own.selectedSlot);
            if (step != 0) {
                own.scrollInHotbar(step);
            }
        }
    }

    /** Another player that the server lists, and not one of its own figures. */
    private static boolean rival(MinecraftClient client, Object who) {
        return who instanceof PlayerEntity && who != client.player && client.player != null
                && client.player.networkHandler.getPlayerListEntry(((PlayerEntity) who).getUuid()) != null;
    }

    /** Whether the crosshair is on a player who can be seen and reached. Nothing else about them. */
    private static boolean aims(MinecraftClient client) {
        return client.result != null && client.result.type == net.minecraft.util.hit.BlockHitResult.Type.ENTITY
                && rival(client, client.result.entity) && !client.result.entity.isInvisible();
    }

    private static void item(ByteBuffer b, ItemStack stack) {
        boolean some = stack != null && stack.getItem() != null;
        b.putInt(some ? Item.getRawId(stack.getItem()) : 0).putInt(some ? stack.getDamage() : 0)
                .putInt(some ? stack.count : 0);
        boolean wears = some && stack.isDamageable();
        b.putInt(wears ? stack.getMaxDamage() - stack.getDamage() : 0).putInt(wears ? stack.getMaxDamage() : 0);
        words(b, some ? stack.getCustomName() : "", 40);
    }

    /** A hit counts once the other side shows that it was hurt. */
    private static void fight(PlayerEntity p) {
        if (target != null) {
            if (System.nanoTime() - swung < 5000000000L) {
                Marks.struck(target);
            }
            if (target.hurtTime > targetHurt && System.nanoTime() - struck < 1000000000L) {
                hits++;
                reach = aimed;
                if (rival(client(), target)) {
                    won++;
                    reaches += aimed;
                }
                struck = 0;
            }
            targetHurt = target.hurtTime;
        }
        if (p.hurtTime > ownHurt) {
            hurts++;
        }
        ownHurt = p.hurtTime;
    }

    /** The player attacked something by themselves. */
    public static void hit(Object what) {
        MinecraftClient client = client();
        if (!(what instanceof LivingEntity)) {
            return;
        }
        if (what != target) {
            target = (LivingEntity) what;
            targetHurt = target.hurtTime;
        }
        struck = swung = System.nanoTime();
        landed += rival(client, what) ? 1 : 0;
        if (client.result != null && client.result.pos != null && client.player != null) {
            PlayerEntity p = client.player;
            double x = client.result.pos.x - p.x;
            double y = client.result.pos.y - p.y - p.getEyeHeight();
            double z = client.result.pos.z - p.z;
            aimed = (float) Math.sqrt(x * x + y * y + z * z);
        }
    }

    /** A key or button went down while playing. */
    public static void click(int code) {
        GameOptions options = client().options;
        if (options == null) {
            return;
        }
        attacks += code == options.attackKey.getCode() ? 1 : 0;
        if (code == options.attackKey.getCode() && client().world != null && client().currentScreen == null) {
            for (Object each : client().world.playerEntities) {
                if (rival(client(), each) && client().player.distanceTo((Entity) each) < 8) {
                    swings++;
                    break;
                }
            }
        }
        uses += code == options.useKey.getCode() ? 1 : 0;
    }

    private static final int MOB = 11;

    /** Draw what the theme left room for, in the window's own pixels. */
    static void pictures(MinecraftClient client, ByteBuffer b, boolean menu) {
        int count = b.getInt();
        if (count <= 0 && !menu) {
            return;
        }
        double unit = new Window(client).getScaleFactor();
        GlStateManager.pushMatrix();
        // Before the scale, which would turn the light too.
        DiffuseLighting.enable();
        // From the window's pixels to the game's own units.
        GlStateManager.scale(1 / unit, 1 / unit, 1);
        GlStateManager.enableRescaleNormal();
        float[] at = new float[4];
        float[] clip = new float[4];
        for (; count > 0; count--) {
            int what = b.getInt();
            int id = b.getInt();
            if (id >= Views.PAGE && (what == Views.SLOT || what == Views.PRESS)) {
                id -= Views.PAGE;
            }
            int kind = b.getInt();
            float left = b.getFloat();
            for (int i = 0; i < 8; i++) {
                (i < 4 ? at : clip)[i % 4] = b.getFloat();
            }
            float turn = b.getFloat();
            boolean cut = at[0] < clip[0] || at[1] < clip[1] || at[0] + at[2] > clip[0] + clip[2]
                    || at[1] + at[3] > clip[1] + clip[3];
            if (cut) {
                GL11.glEnable(GL11.GL_SCISSOR_TEST);
                GL11.glScissor(Math.round(clip[0]), client.height - Math.round(clip[1] + clip[3]),
                        Math.max(0, Math.round(clip[2])), Math.max(0, Math.round(clip[3])));
            }
            GlStateManager.pushMatrix();
            GlStateManager.translate(Math.round(at[0]), Math.round(at[1]), 0);
            if (turn != 0) {
                GlStateManager.translate(at[2] / 2, at[3] / 2, 0);
                GlStateManager.rotate(turn, 0, 0, 1);
                GlStateManager.translate(-at[2] / 2, -at[3] / 2, 0);
            }
            if (what == 0 && Item.byRawId(id) != null) {
                GlStateManager.scale(at[2] / 16, at[2] / 16, 1);
                ItemStack stack = new ItemStack(Item.byRawId(id), 1, kind);
                if (stack.isDamageable()) {
                    stack.setDamage(Math.round(stack.getMaxDamage() * (1 - left)));
                }
                GlStateManager.enableDepthTest();
                client.getItemRenderer().renderInGuiWithOverrides(stack, 0, 0);
                client.getItemRenderer().renderGuiItemOverlay(client.textRenderer, stack, 0, 0, "");
            } else if (what == 1 && id > 0 && id < StatusEffect.STATUS_EFFECTS.length
                    && StatusEffect.STATUS_EFFECTS[id] != null && StatusEffect.STATUS_EFFECTS[id].hasIcon()) {
                int icon = StatusEffect.STATUS_EFFECTS[id].getIconLevel();
                GlStateManager.scale(at[2] / 18, at[2] / 18, 1);
                GlStateManager.disableLighting();
                GlStateManager.enableBlend();
                GlStateManager.color(1, 1, 1, 1);
                client.getTextureManager().bindTexture(INVENTORY);
                client.inGameHud.drawTexture(0, 0, icon % 8 * 18, 198 + icon / 8 * 18, 18, 18);
                GlStateManager.enableLighting();
            } else if (what == 8 && Item.byRawId(id) != null) {
                GlStateManager.scale(at[2] / 16, at[2] / 16, 1);
                ItemStack stack = new ItemStack(Item.byRawId(id), Math.round(left), kind);
                GlStateManager.enableDepthTest();
                client.getItemRenderer().renderInGuiWithOverrides(stack, 0, 0);
                client.getItemRenderer().renderGuiItemOverlay(client.textRenderer, stack, 0, 0, null);
            } else if (what == 9 && Parts.watching != null) {
                GlStateManager.scale(at[2] / 16, at[2] / 16, 1);
                Parts.watch(client, id);
            } else if (what == 9 && id >= 0 && id < 9 && Free.body(client) instanceof PlayerEntity) {
                hotbar(client, (PlayerEntity) Free.body(client), id, at[2] / 16);
            } else if (what == 10) {
                Chart.draw(client, Math.max(16, Math.min(80, id)), kind == 1, at[2], at[3]);
            } else if (what == MOB) {
                Records.mob(client, id, at[2], at[3]);
            } else if (what == Talk.LINE) {
                Talk.over(id, kind);
            } else if (what == Views.PRESS) {
                Views.place(what, id, at, clip);
            } else if (what > 1 && what < 8) {
                if (menu) {
                    Views.place(what, id, at, clip);
                }
                Views.draw(client, what, id, at, clip);
            }
            GlStateManager.popMatrix();
            if (cut) {
                GL11.glDisable(GL11.GL_SCISSOR_TEST);
            }
        }
        if (menu) {
            Views.finish(client);
        }
        DiffuseLighting.disable();
        GlStateManager.disableRescaleNormal();
        GlStateManager.disableDepthTest();
        GlStateManager.popMatrix();
        GlStateManager.color(1, 1, 1, 1);
    }

    /** An item of the hotbar the way the game draws it, which jumps when it is picked up. */
    private static void hotbar(MinecraftClient client, PlayerEntity p, int slot, float size) {
        ItemStack stack = p.inventory.main[slot];
        if (stack == null) {
            Bar.empty(slot);
            return;
        }
        GlStateManager.scale(size, size, 1);
        GlStateManager.enableDepthTest();
        float left = Bar.on() ? 0 : stack.pickupTick - part;
        GlStateManager.pushMatrix();
        Bar.move(p, slot);
        if (left > 0) {
            float tall = 1 + left / 5;
            GlStateManager.translate(8, 12, 0);
            GlStateManager.scale(1 / tall, (tall + 1) / 2, 1);
            GlStateManager.translate(-8, -12, 0);
        }
        client.getItemRenderer().renderInGuiWithOverrides(stack, 0, 0);
        GlStateManager.popMatrix();
        client.getItemRenderer().renderGuiItemOverlay(client.textRenderer, stack, 0, 0);
    }

    // Changes that last

    private static boolean sprinting;
    private static boolean sneaking;
    private static boolean boxed;

    private static boolean gliding;
    /** Whether the player had turned on the game's own smooth camera. */
    private static boolean usual;

    private static void apply(MinecraftClient client) {
        GameOptions o = client.options;
        Sounds.hush(client, on(quiet));
        Extras.tick(client);
        Cut.tick(client);
        sprinting = hold(client, o.sprintKey, on(sprint), sprinting);
        sneaking = hold(client, o.sneakKey, on(sneak), sneaking);
        if (on(zoomGlide) != gliding) {
            gliding = !gliding;
            usual = gliding ? o.smoothCameraEnabled : usual;
            o.smoothCameraEnabled = gliding || usual;
        }
        if (on(boxes) != boxed) {
            boxed = !boxed;
            client.getEntityRenderManager().setRenderHitboxes(boxed);
        }
    }

    private static boolean hold(MinecraftClient client, KeyBinding key, boolean want, boolean before) {
        if (client.currentScreen == null && (want || before)) {
            KeyBinding.setKeyPressed(key.getCode(), want || down(key));
        }
        return want;
    }

    // Changes while the game draws one frame

    private static World changed;
    private static long realTime;
    /** rainGradientPrev, rainGradient, thunderGradientPrev and thunderGradient. */
    private static Field[] sky;
    private static final float[] realRain = new float[4];

    /** The game starts drawing a frame. Only this frame sees another sky. */
    public static void start() {
        World world = client().world;
        float hour = get(time, NONE);
        float weather = get(rain, 1);
        if (world == null || hour != hour && weather == 1) {
            return;
        }
        try {
            if (sky == null) {
                Field[] found = new Field[4];
                for (int i = 0; i < 4; i++) {
                    found[i] = World.class.getDeclaredField(new String[] {"o", "p", "q", "r"}[i]);
                    found[i].setAccessible(true);
                }
                sky = found;
            }
            changed = world;
            realTime = world.getLevelProperties().getTimeOfDay();
            for (int i = 0; i < 4; i++) {
                realRain[i] = sky[i].getFloat(world);
                if (weather != 1) {
                    sky[i].setFloat(world, weather >= (i < 2 ? 2 : 3) ? 1 : 0);
                }
            }
            if (hour == hour) {
                world.getLevelProperties().setDayTime((long) hour);
            }
        } catch (ReflectiveOperationException problem) {
            throw new IllegalStateException(problem);
        }
    }

    static void end() {
        World world = changed;
        changed = null;
        if (world == null) {
            return;
        }
        world.getLevelProperties().setDayTime(realTime);
        try {
            for (int i = 0; i < 4; i++) {
                sky[i].setFloat(world, realRain[i]);
            }
        } catch (IllegalAccessException problem) {
            throw new IllegalStateException(problem);
        }
    }

    static float zoom() {
        return client().currentScreen == null ? Math.max(1, get(zoom, 1)) : 1;
    }

    /** How much speed and bows widen the view. */
    public static float steady(float usual) {
        return Extras.widen(usual);
    }

    public static float gamma(float usual) {
        float more = Free.bright() ? 1 : get(bright, 0);
        return more > 0 ? Math.max(usual, 1 + more * 14) : usual;
    }

    static float seeing(float usual) {
        return Free.bright() ? 1 : Math.max(usual, get(bright, 0));
    }

    // Looking around without turning

    /** The way a player looks. The game takes the one of the last tick for the own player as well. */
    public static float eyes(float usual, Object who, boolean before) {
        PlayerEntity own = client().player;
        return who != own || own == null ? usual : before ? own.prevYaw : own.yaw;
    }

    private static boolean looking;
    private static int perspective;
    private static float yaw;
    private static float pitch;
    private static final float[] own = new float[4];
    private static boolean swapped;

    /** The game read how far the mouse moved. The mouse itself may say something more exact. */
    public static void mouse(Object read) {
        long moved = Hooks.ready ? Native.nudge() : Long.MIN_VALUE;
        if (moved != Long.MIN_VALUE) {
            ((MouseInput) read).x = (int) (moved >> 32);
            ((MouseInput) read).y = -(int) moved;
        }
    }

    /** The game takes the mouse. What it did in a menu doesn't count. */
    public static void grabbed() {
        if (Hooks.ready) {
            Native.nudge();
        }
    }

    /** The mouse moved. The game passes how far to turn. */
    public static void turn(Object who, float x, float y) {
        Entity player = (Entity) who;
        float slower = 1 + (zoom() - 1) * get(zoomSlow, 1);
        x /= slower;
        y = y / slower * get(upDown, 1);
        if (Free.turns(x, y)) {
            return;
        }
        MinecraftClient client = client();
        boolean want = on(around) && client.currentScreen == null;
        if (want != looking) {
            looking = want;
            if (want) {
                perspective = client.options.perspective;
                // From behind, from the front, or through the player's own eyes.
                client.options.perspective = Math.round(get(around, 1)) % 3;
                yaw = player.yaw;
                pitch = player.pitch;
            } else {
                client.options.perspective = perspective;
            }
        }
        if (looking) {
            // The same steps the game takes for the player itself.
            yaw += x * 0.15f;
            pitch = Math.max(-90, Math.min(90, pitch - y * 0.15f));
        } else {
            player.increaseTransforms(x, y);
        }
    }

    /** The camera takes its angles from the player, so they change while it is placed. */
    public static void camera(boolean before) {
        Entity eye = client().getCameraEntity();
        if (before && looking && eye == client().player && eye != null) {
            own[0] = eye.yaw;
            own[1] = eye.prevYaw;
            own[2] = eye.pitch;
            own[3] = eye.prevPitch;
            eye.yaw = eye.prevYaw = yaw;
            eye.pitch = eye.prevPitch = pitch;
            swapped = true;
        } else if (!before && swapped && eye != null) {
            eye.yaw = own[0];
            eye.prevYaw = own[1];
            eye.pitch = own[2];
            eye.prevPitch = own[3];
            swapped = false;
        }
    }

    // Hands, hits and flames

    static float part;

    public static void arm(float now) {
        part = now;
        PlayerEntity p = client().player;
        float size = get(handSize, 1);
        float x = get(handX, 0) / 100;
        float y = get(handY, 0) / 100;
        if (p == null || size == 1 && x == 0 && y == 0) {
            return;
        }
        ItemStack held = p.getMainHandStack();
        if (on(handSwords) && (held == null || !(held.getItem() instanceof net.minecraft.item.SwordItem))) {
            return;
        }
        // Around where the hand rests. The game forgets this again once the hand is drawn.
        GlStateManager.translate(0.56f + x, -0.52f + y, -0.72f);
        GlStateManager.scale(size, size, size);
        GlStateManager.translate(-0.56f, 0.52f, 0.72f);
    }

    public static float tilt(float usual) {
        return usual * get(shake, 1);
    }

    /** The color over something that was just hit. Other colors stay. */
    public static FloatBuffer hurt(FloatBuffer color, Object who) {
        float wanted = get(hurtColor, NONE);
        if (who instanceof PlayerEntity) {
            wanted = get(hurtPlayers, wanted);
        }
        if (wanted == wanted && color.get(0) == 1 && color.get(1) == 0 && color.get(2) == 0) {
            int c = (int) wanted;
            color.put(0, (c >> 16 & 255) / 255f).put(1, (c >> 8 & 255) / 255f).put(2, (c & 255) / 255f);
            color.put(3, get(hurtStrength, 0.3f));
        }
        return color;
    }

    /** How high the flames in front of burning eyes are. 1 is usual. */
    static float flames() {
        return Math.max(0, get(fire, 1));
    }

    public static void fire(boolean before) {
        float down = 1 - get(fire, 1);
        if (before) {
            GlStateManager.pushMatrix();
            GlStateManager.translate(0, -0.6f * down, 0);
        } else {
            GlStateManager.popMatrix();
        }
    }

    private static boolean more;

    /** Sparks around something that was hit. */
    public static boolean sparks(Object manager, Object around, Object kind) {
        float times = get(particles, 1);
        if (more || times == 1) {
            return false;
        }
        more = true;
        try {
            for (int i = Math.round(times); i > 0; i--) {
                ((ParticleManager) manager).addEmitter((Entity) around, (ParticleType) kind);
            }
        } finally {
            more = false;
        }
        return true;
    }

    // Lines, names and lists

    public static void outline(float r, float g, float b, float a) {
        float wanted = get(lineColor, NONE);
        if (wanted == wanted) {
            int c = (int) wanted;
            GlStateManager.color((c >> 16 & 255) / 255f, (c >> 8 & 255) / 255f, (c & 255) / 255f, get(lineStrength, a));
        } else {
            GlStateManager.color(r, g, b, a);
        }
    }

    /** The color of the outline with another strength. */
    static void tint(float strength) {
        int c = (int) get(lineColor, 0);
        GlStateManager.color((c >> 16 & 255) / 255f, (c >> 8 & 255) / 255f, (c & 255) / 255f, strength);
    }

    public static void lines(float part) {
        if (Hooks.ready) {
            // Lines have no light of their own and would keep that of whatever was drawn before.
            com.mojang.blaze3d.platform.GLX.gl13MultiTexCoord2f(com.mojang.blaze3d.platform.GLX.lightmapTextureUnit, 240, 240);
            Marks.lines(part);
            Extras.marks(part);
            Cut.draw(part);
        }
    }

    public static void line(float usual) {
        GL11.glLineWidth(get(lineWidth, usual));
    }

    public static boolean named(boolean usual, Object who) {
        MinecraftClient client = client();
        if (Extras.unlabeled()) {
            return false;
        }
        return usual || on(ownName) && who == client.player && client.options.perspective != 0
                && MinecraftClient.isHudEnabled() && client.currentScreen == null;
    }

    /** Rain that isn't drawn makes no splashes or sound either. */
    public static boolean dry() {
        return get(rain, 1) < 1 || !kestrel.World.weather;
    }

    public static float name(float usual) {
        return usual * get(nameSize, 1);
    }

    public static boolean ping(int width, int x, int y, Object entry) {
        if (!on(pings)) {
            return false;
        }
        int ping = ((PlayerListEntry) entry).getLatency();
        String text = ping < 0 ? "?" : String.valueOf(ping);
        TextRenderer font = client().textRenderer;
        int color = ping < 0 ? 0xAAAAAA : ping < 80 ? 0x55FF55 : ping < 160 ? 0xFFFF55 : ping < 300 ? 0xFFAA00 : 0xFF5555;
        // Four digits have to fit where the bars were.
        float size = Math.min(1, 12f / font.getStringWidth(text));
        GlStateManager.pushMatrix();
        GlStateManager.translate(x + width - 1 - font.getStringWidth(text) * size, y + (1 - size) * 4, 0);
        GlStateManager.scale(size, size, 1);
        font.drawWithShadow(text, 0, 0, color);
        GlStateManager.popMatrix();
        return true;
    }

    public static boolean board(Object objective) {
        if (Parts.on && Hooks.ready || on(boardHidden)) {
            return true;
        }
        boardWide = MinecraftClient.getInstance().textRenderer
                .getStringWidth(((ScoreboardObjective) objective).getDisplayName());
        boardRows = 0;
        boardSeen = System.nanoTime();
        return piece(3);
    }

    private static int boardWide;
    private static int boardRows;
    private static long boardSeen;

    // Where the theme puts the game's own parts of the HUD: how, and then x, y and scale.
    private static final int[] how = new int[5];
    private static final float[][] places = new float[5][3];
    private static boolean moved;

    /** The game is about to draw a part of its HUD. Answers whether to leave it out. */
    public static boolean piece(int which) {
        moved = false;
        MinecraftClient client = MinecraftClient.getInstance();
        if (!Hooks.ready) {
            return false;
        }
        if (which == 2 && Parts.chats(client)) {
            return false;
        }
        if (Parts.on && which != 2) {
            if (which == 4) {
                Parts.drawn();
            }
            return true;
        }
        if (how[which] == 1) {
            float[] to = places[which];
            // The game has already moved down to the first line of the chat.
            float down = which == 2 ? (to[2] - 1) * (new Window(client).getHeight() - 48) : 0;
            GlStateManager.pushMatrix();
            GlStateManager.translate(to[0], to[1] + down, 0);
            GlStateManager.scale(to[2], to[2], 1);
            moved = true;
        }
        return how[which] == 2;
    }

    /** The game is about to show what F3 does. */
    public static boolean debug(Object hud) {
        return Parts.debug(hud);
    }

    /** The game is about to draw the menu of spectators. */
    public static boolean watching() {
        return Parts.on && Hooks.ready;
    }

    /** The game is about to draw where its time goes. */
    public static boolean timed() {
        return watching() && !Parts.classic;
    }

    public static void placed() {
        if (moved) {
            GlStateManager.popMatrix();
            moved = false;
        }
    }

    /** The scoreboard measures and draws its red numbers as part of these texts. */
    public static String points(String text) {
        String shown = get(boardNumbers, 1) > 0 ? text : text.replaceAll("(: )?§c-?\\d+$", "");
        // The game puts each line together once with its number and then only the number.
        if (!text.startsWith("§c")) {
            int wide = MinecraftClient.getInstance().textRenderer.getStringWidth(shown);
            boardWide = Math.max(boardWide, wide);
            boardRows++;
        }
        return shown;
    }

    // Chat

    /** Answers with the text to show, or nothing. Lists of suggestions have an id. */
    public static Object message(Object text, int id) {
        MinecraftClient client = client();
        if (Hooks.ready && id == 0 && text != null && client.isOnThread()) {
            try {
                if (Book.chat(client, (Text) text)) {
                    return null;
                }
            } catch (Throwable problem) {
                Hooks.stop(problem);
            }
        }
        if (!on(chatTimes) || text == null) {
            return text;
        }
        Calendar c = Calendar.getInstance();
        Text before = new LiteralText(String.format("§7%d:%02d§r ", c.get(Calendar.HOUR_OF_DAY), c.get(Calendar.MINUTE)));
        return before.append((Text) text);
    }

    /** The game emptied its chat, such as with F3 and D. */
    public static void cleared() {
        if (Hooks.ready) {
            Talk.clear();
        }
    }

    public static int history(int usual) {
        return on(chatLong) ? 5000 : usual;
    }

    public static void behind(int left, int top, int right, int bottom, int color) {
        if (!on(chatClear)) {
            DrawableHelper.fill(left, top, right, bottom, color);
        }
    }

    // The crosshair

    /** Kestrel draws its crosshair now. */
    static boolean crosses;

    public static boolean crosshair(boolean usual) {
        Between.cross();
        crosses = true;
        boolean games = cross(usual);
        crosses = false;
        // The game goes on with the same blending as before, whether it draws its own or not.
        return games;
    }

    /** The game is about to draw the crosshair. */
    static void behind() {
        if (on(crossContrast)) {
            Reticle.copy(client());
        }
    }

    private static boolean cross(boolean usual) {
        // It is only gone for the axes that F3 shows.
        usual |= client().options.debugEnabled && !client().interactionManager.isSpectator() && Facts.keeps();
        if (get(cross, NONE) != get(cross, NONE)) {
            return usual;
        }
        int shape = Math.round(get(cross, 0));
        float tint = get(crossTint, NONE);
        float grow = get(crossGrow, 1);
        float spread = get(crossSpread, 0);
        float mark = get(crossMark, 0);
        float outline = get(crossOutline, 0);
        float strength = get(crossStrength, 1);
        // Minecraft's own shape keeps Minecraft's own look until something changes it.
        boolean plain = shape == 0 && !on(crossContrast) && tint != tint && grow == 1 && spread == 0 && !on(crossDot) && outline == 0
                && strength == 1 && get(crossSize, 5) == 5 && get(crossColor, 0xFFFFFF) == 0xFFFFFF && client().options.perspective == 0;
        if (!usual || plain && mark <= 0) {
            return usual;
        }
        MinecraftClient client = client();
        if (shape == 6 || client.options.perspective != 0 && !on(crossThird)) {
            return false;
        }
        Window window = new Window(client);
        float unit = window.getScaleFactor();
        // A color for a player or creature comes before black or white.
        boolean contrast = on(crossContrast) && tint != tint;
        int color = contrast ? 0xFFFFFF : (int) (tint == tint ? tint : get(crossColor, 0xFFFFFF));
        // At the usual size of 5, Minecraft's shape is as large as Minecraft's.
        float size = get(crossSize, 5) * (shape == 0 ? 0.9f : 1) * grow;
        float gap = (shape == 0 ? 0 : get(crossGap, 2)) + spread;
        float wide = shape == 0 ? 1 : get(crossWidth, 1);
        GlStateManager.pushMatrix();
        // Whole pixels around the exact middle of the window.
        GlStateManager.scale(1 / unit, 1 / unit, 1);
        GlStateManager.translate(client.width / 2, client.height / 2, 0);
        float zoom = shape == 0 ? unit : Math.max(1, unit / 2);
        boolean round = shape == 2 || shape == 3 || shape == 5 || shape == 7 && Reticle.lines();
        if (shape == 7 && round) {
            size = size / 5;
        } else if (shape == 7) {
            size = size / 5 * wide;
        }
        GlStateManager.disableTexture();
        // The game leaves out whatever is fainter than a tenth.
        GlStateManager.disableAlphaTest();
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        if (contrast && Reticle.contrast(client)) {
            GlStateManager.blendFuncSeparate(1, 771, 1, 0);
            Reticle.flat(!round);
            if (outline > 0) {
                GlStateManager.color(1, 0, 0, strength * 0.8f);
                one(round, shape, size, gap, wide, outline, zoom);
            }
            GlStateManager.color(0, 0, 0, strength);
            one(round, shape, size, gap, wide, 0, zoom);
            if (mark > 0) {
                Reticle.flat(true);
                GlStateManager.color(0, 0, 0, Math.min(1, mark));
                mark(spread, Math.max(1, unit / 2));
            }
            Reticle.plain();
            GlStateManager.blendFuncSeparate(770, 771, 1, 0);
            return done(false);
        }
        if (!plain && outline > 0) {
            // Smooth ones are as strong as they cover a pixel already. Black stays black either way.
            GlStateManager.color(0, 0, 0, strength * 0.8f);
            GlStateManager.blendFuncSeparate(round ? 1 : 770, 771, 1, 0);
            one(round, shape, size, gap, wide, outline, zoom);
            GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        }
        // Inverting takes a color's brightness for its strength.
        boolean invert = !plain && !contrast && (on(crossBlend) || shape == 0 && tint != tint);
        float by = invert || round ? strength : 1;
        if (round) {
            GlStateManager.blendFuncSeparate(1, 771, 1, 0);
        }
        if (invert) {
            GlStateManager.blendFuncSeparate(775, 769, 1, 0);
        }
        GlStateManager.color((color >> 16 & 255) / 255f * by, (color >> 8 & 255) / 255f * by, (color & 255) / 255f * by,
                invert ? 1 : strength);
        if (!plain) {
            one(round, shape, size, gap, wide, 0, zoom);
        }
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        if (mark > 0) {
            GlStateManager.color(1, 1, 1, Math.min(1, mark));
            mark(spread, Math.max(1, unit / 2));
        }
        return done(plain);
    }

    private static boolean done(boolean usual) {
        GlStateManager.enableAlphaTest();
        GlStateManager.enableTexture();
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.popMatrix();
        return usual;
    }

    /** The short mark after a hit. */
    private static void mark(float spread, float zoom) {
        GlStateManager.scale(zoom, zoom, 1);
        for (int i = 0; i < 4; i++) {
            GlStateManager.pushMatrix();
            GlStateManager.rotate(45 + i * 90, 0, 0, 1);
            bar(6 + spread, -0.5f, 10 + spread, 0.5f);
            GlStateManager.popMatrix();
        }
    }

    private static void one(boolean round, int shape, float size, float gap, float wide, float more, float zoom) {
        // Whole pixels, or an outline would be wider on one side than on the other.
        int edge = more > 0 ? Math.max(1, Math.round(more * zoom)) : 0;
        if (round) {
            float spread = shape == 7 ? get(crossSpread, 0) * zoom : 0;
            Reticle.draw(shape, size * zoom, wide * zoom, spread, edge, on(crossDot));
        } else {
            shape(shape, size * zoom, Math.round(gap * zoom), Math.max(1, Math.round(wide * zoom)), edge, zoom);
        }
    }

    /** One of the shapes in whole pixels, each side of it moved outwards by `more`. */
    private static void shape(int shape, float size, int gap, int wide, int more, float zoom) {
        // An odd width has a pixel in its middle, so everything right of it and below starts one later.
        int odd = wide % 2;
        int from = -(wide / 2);
        int to = from + wide;
        int far = Math.round(size);
        if (shape == 0) {
            far = Math.round(size - odd / 2f);
            // Without the middle twice, which would invert it back.
            edge(-far, from, far + odd, to, more);
            edge(from, -far, to, from, more);
            edge(from, to, to, far + odd, more);
        } else if (shape == 1) {
            edge(from, -gap - far, to, -gap, more);
            edge(from, gap + odd, to, gap + far + odd, more);
            edge(-gap - far, from, -gap, to, more);
            edge(gap + odd, from, gap + far + odd, to, more);
        } else if (shape == 4) {
            int out = far + odd;
            edge(-far - wide, -far - wide, out + wide, -far, more);
            edge(-far - wide, out, out + wide, out + wide, more);
            edge(-far - wide, -far, -far, out, more);
            edge(out, -far, out + wide, out, more);
        } else {
            drawing(Math.max(1, far), Math.round(get(crossSpread, 0) * zoom), more);
        }
        if (on(crossDot) && shape != 0 && shape != 7) {
            edge(from, from, to, to, more);
        }
    }

    /** A drawing of points. The place in the middle is the one that aims. */
    private static void drawing(int unit, int spread, int more) {
        int half = unit / 2;
        for (int y = -7; y <= 7; y++) {
            for (int x = -7; x <= 7; x++) {
                if (!Reticle.point(x + 7, y + 7)) {
                    continue;
                }
                int from = x;
                // Places beside each other are one bar, unless they move apart.
                while (spread == 0 && x < 7 && Reticle.point(x + 8, y + 7)) {
                    x++;
                }
                int right = Math.abs(x) >= Math.abs(y) ? Integer.signum(x) * spread : 0;
                int down = Math.abs(y) >= Math.abs(x) ? Integer.signum(y) * spread : 0;
                edge(from * unit - half + right, y * unit - half + down, (x + 1) * unit - half + right,
                        (y + 1) * unit - half + down, more);
            }
        }
    }

    private static void edge(int left, int top, int right, int bottom, int more) {
        bar(left - more, top - more, right + more, bottom + more);
    }

    /** Both faces, since the game hides faces that point away. */
    private static void bar(float left, float top, float right, float bottom) {
        GL11.glBegin(GL11.GL_QUADS);
        GL11.glVertex2f(left, bottom);
        GL11.glVertex2f(right, bottom);
        GL11.glVertex2f(right, top);
        GL11.glVertex2f(left, top);
        GL11.glEnd();
    }

    // Motion blur

    private static int before;
    private static int wide;
    private static int high;
    private static long blurred;

    static boolean blurs() {
        return get(blur, 0) > 0;
    }

    /** Lay the last frame over this one, then keep the result for the next. */
    public static void blur() {
        MinecraftClient client = client();
        Parts.begin(client);
        float amount = get(blur, 0);
        if (amount <= 0 || client.currentScreen != null) {
            blurred = 0;
            return;
        }
        if (before == 0) {
            before = GL11.glGenTextures();
        }
        client.gameRenderer.setupHudMatrixMode();
        long now = System.nanoTime();
        GlStateManager.enableTexture();
        GlStateManager.bindTexture(before);
        boolean fits = wide == client.width && high == client.height;
        if (!fits) {
            wide = client.width;
            high = client.height;
            GL11.glTexImage2D(GL11.GL_TEXTURE_2D, 0, GL11.GL_RGB8, wide, high, 0, GL11.GL_RGB, GL11.GL_UNSIGNED_BYTE,
                    (ByteBuffer) null);
            for (int edge : new int[] {GL11.GL_TEXTURE_WRAP_S, GL11.GL_TEXTURE_WRAP_T}) {
                GL11.glTexParameteri(GL11.GL_TEXTURE_2D, edge, GL12.GL_CLAMP_TO_EDGE);
            }
            GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MIN_FILTER, GL11.GL_NEAREST);
            GL11.glTexParameteri(GL11.GL_TEXTURE_2D, GL11.GL_TEXTURE_MAG_FILTER, GL11.GL_NEAREST);
        }
        if (fits && blurred != 0) {
            // As long a trail at any frame rate. The amount is for 60 frames a second.
            float kept = (float) Math.pow(amount, Math.min(0.2, (now - blurred) / 1e9) * 60);
            Window window = new Window(client);
            double w = window.getScaledWidth();
            double h = window.getScaledHeight();
            GlStateManager.disableDepthTest();
            GlStateManager.disableAlphaTest();
            GlStateManager.enableBlend();
            GlStateManager.blendFuncSeparate(770, 771, 0, 1);
            GlStateManager.color(1, 1, 1, Math.min(0.96f, kept));
            GL11.glBegin(GL11.GL_QUADS);
            GL11.glTexCoord2f(0, 0);
            GL11.glVertex2d(0, h);
            GL11.glTexCoord2f(1, 0);
            GL11.glVertex2d(w, h);
            GL11.glTexCoord2f(1, 1);
            GL11.glVertex2d(w, 0);
            GL11.glTexCoord2f(0, 1);
            GL11.glVertex2d(0, 0);
            GL11.glEnd();
            GlStateManager.color(1, 1, 1, 1);
            GlStateManager.enableAlphaTest();
        }
        GL11.glCopyTexSubImage2D(GL11.GL_TEXTURE_2D, 0, 0, 0, 0, 0, wide, high);
        GlStateManager.bindTexture(0);
        blurred = now;
    }
}
