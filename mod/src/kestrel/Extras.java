package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.block.Block;
import net.minecraft.block.BlockState;
import net.minecraft.block.entity.SkullBlockEntity;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.network.ClientPlayerInteractionManager;
import net.minecraft.client.render.BufferBuilder;
import net.minecraft.client.render.Tessellator;
import net.minecraft.client.render.VertexFormats;
import net.minecraft.client.render.WorldRenderer;
import net.minecraft.client.render.entity.EntityRenderDispatcher;
import net.minecraft.client.resource.language.I18n;
import net.minecraft.client.sound.PositionedSoundInstance;
import net.minecraft.client.sound.SoundCategory;
import net.minecraft.client.util.Window;
import net.minecraft.enchantment.Enchantment;
import net.minecraft.enchantment.EnchantmentHelper;
import net.minecraft.entity.Entity;
import net.minecraft.entity.EntityType;
import net.minecraft.entity.ExperienceOrbEntity;
import net.minecraft.entity.FireworkRocketEntity;
import net.minecraft.entity.ItemEntity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.attribute.EntityAttributes;
import net.minecraft.entity.decoration.ArmorStandEntity;
import net.minecraft.entity.decoration.ItemFrameEntity;
import net.minecraft.entity.decoration.painting.PaintingEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.entity.projectile.AbstractArrowEntity;
import net.minecraft.item.BowItem;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.network.packet.s2c.play.EntityVelocityUpdateS2CPacket;
import net.minecraft.client.particle.ParticleType;
import net.minecraft.util.Identifier;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.Box;
import net.minecraft.util.math.MathHelper;
import net.minecraft.util.math.Vec3d;
import net.minecraft.world.World;
import org.lwjgl.input.Mouse;
import org.lwjgl.opengl.Display;
import org.lwjgl.opengl.GL11;

/**
 * What the plugins leave out of the picture, places the player marked, and what the
 * plugins see of the block in front of the player.
 */
public final class Extras {
    static int hide, cover, farPlayers, farCreatures, farThings, early, nameBack, nameShadow, nameHud, wheel, pointer, away,
            sprintView, speedView, bowView, flyView, bob, tiltSide, edge, ring, marks, markBeam, markSize, markColor, markFar,
            boxParts, boxKinds, boxColor, boxWidth, mount, always, creature;

    private static final int STUCK = 1, ARROWS = 2, STANDS = 4, FRAMES = 8, SKULLS = 16, PAINTINGS = 32, DUST = 64, SWIRLS = 128;
    private static final int PUMPKIN = 1, PORTAL = 2, WATER = 4, VOID = 8;

    private Extras() {}

    static void places() {
        hide = Plugins.place("hide_things");
        cover = Plugins.place("hide_overlays");
        farPlayers = Plugins.place("far_players");
        farCreatures = Plugins.place("far_creatures");
        farThings = Plugins.place("far_things");
        early = Plugins.place("hide_early");
        nameBack = Plugins.place("name_back");
        nameShadow = Plugins.place("name_shadow");
        nameHud = Plugins.place("name_hud");
        wheel = Plugins.place("wheel_way");
        pointer = Plugins.place("keep_cursor");
        Colors.kind = Plugins.place("color_eyes");
        Colors.help = Plugins.place("color_help");
        away = Plugins.place("away_volume");
        sprintView = Plugins.place("fov_sprint");
        speedView = Plugins.place("fov_speed");
        bowView = Plugins.place("fov_bow");
        flyView = Plugins.place("fov_fly");
        bob = Plugins.place("bob_view");
        tiltSide = Plugins.place("tilt_side");
        edge = Plugins.place("edge_red");
        ring = Plugins.place("ring");
        marks = Plugins.place("marks");
        markBeam = Plugins.place("marks_beam");
        markSize = Plugins.place("marks_size");
        markColor = Plugins.place("marks_color");
        markFar = Plugins.place("marks_far");
        boxParts = Plugins.place("hitbox_parts");
        boxKinds = Plugins.place("hitbox_kinds");
        boxColor = Plugins.place("hitbox_color");
        boxWidth = Plugins.place("hitbox_width");
        mount = Plugins.place("mount_strength");
        always = Plugins.place("always_hits");
        creature = Plugins.place("creature_size");
        Capes.wave = Plugins.place("cape_wave");
    }

    private static MinecraftClient client() {
        return MinecraftClient.getInstance();
    }

    private static boolean has(int place, int bit) {
        return ((int) Plugins.get(place, 0) & bit) != 0;
    }

    // Things that aren't drawn

    public static boolean stuck() {
        return has(hide, STUCK);
    }

    public static boolean dust() {
        return has(hide, DUST);
    }

    public static boolean furniture(Object what, int breaking) {
        return what instanceof SkullBlockEntity && has(hide, SKULLS) || Hooks.ready && (Still.holds(what, breaking) || Sight.walled(what));
    }

    public static boolean pumpkin() {
        return has(cover, PUMPKIN);
    }

    public static boolean portal() {
        return has(cover, PORTAL);
    }

    public static boolean water() {
        return has(cover, WATER);
    }

    /** Below this height the sky gets black. */
    static double sky(Object world) {
        return has(cover, VOID) ? -1000 : ((World) world).getHorizonHeight();
    }

    /** A hit of the player's own shows its particles even when it earned none. */
    public static void struck(Object who, Object target) {
        PlayerEntity player = (PlayerEntity) who;
        if (player != client().player || !(target instanceof LivingEntity)) {
            return;
        }
        boolean critical = player.fallDistance > 0 && !player.onGround && !player.isClimbing() && !player.isTouchingWater()
                && !player.hasStatusEffect(net.minecraft.entity.effect.StatusEffect.BLINDNESS) && player.vehicle == null;
        if (!critical && has(always, 1)) {
            player.addCritParticles((Entity) target);
        }
        if (!(EnchantmentHelper.getAttackDamage(player.getStackInHand(), ((LivingEntity) target).getGroup()) > 0)
                && has(always, 2)) {
            player.addEnchantedHitParticles((Entity) target);
        }
    }

    /** Before a creature moves to its place. It stays there, larger or smaller around its feet. */
    public static void size(Object who, double x, double y, double z) {
        float to = Plugins.get(creature, 1);
        if (to != 1 && !(who instanceof PlayerEntity) && !(who instanceof ArmorStandEntity)) {
            GlStateManager.translate((float) (x * (1 - to)), (float) (y * (1 - to)), (float) (z * (1 - to)));
            GlStateManager.scale(to, to, to);
        }
    }

    /** Whether a plugin leaves this out. The place is the camera's. */
    static boolean leaves(Entity what, double x, double y, double z) {
        MinecraftClient client = client();
        if (what == client.player || what == client.player.vehicle) {
            return false;
        }
        if (has(hide, ARROWS) && what instanceof AbstractArrowEntity && what.prevX == what.x && what.prevY == what.y
                && what.prevZ == what.z
                // Servers write with stands that can't be seen themselves.
                || has(hide, STANDS) && what instanceof ArmorStandEntity && !(what.isInvisible() && what.hasCustomName())
                || has(hide, FRAMES) && what instanceof ItemFrameEntity || has(hide, PAINTINGS) && what instanceof PaintingEntity) {
            return true;
        }
        boolean shot = !(what instanceof LivingEntity) && !(what instanceof ItemEntity)
                && !(what instanceof ExperienceOrbEntity) && !(what instanceof FireworkRocketEntity);
        double dx = what.x - x;
        double dy = what.y - y;
        double dz = what.z - z;
        double far = dx * dx + dy * dy + dz * dz;
        if (shot && what.ticksAlive < 2 && far < 25 && Plugins.on(early)) {
            return true;
        }
        float most = Plugins.get(what instanceof PlayerEntity ? farPlayers
                : what instanceof LivingEntity ? farCreatures : farThings, 0);
        return most > 0 && far > most * most;
    }

    /** The swirls around someone with an effect. The player's own fill the view in first person. */
    public static void swirl(Object world, Object kind, double x, double y, double z, double r, double g, double b,
            int[] more, Object who) {
        if (who != client().player || client().options.perspective != 0 || !has(hide, SWIRLS)) {
            ((World) world).addParticle((ParticleType) kind, x, y, z, r, g, b, more);
        }
    }

    /** Whether the creature the player rides is see-through. */
    public static boolean unseen(boolean usual, Object who) {
        return usual || rides(who);
    }

    public static float faint(float usual, Object who) {
        return rides(who) ? Plugins.get(mount, 1) : usual;
    }

    private static boolean rides(Object who) {
        MinecraftClient client = client();
        return client.player != null && who == client.player.vehicle && client.options.perspective == 0
                && Plugins.get(mount, 1) < 1;
    }

    // Labels

    public static float plate(float usual) {
        return Plugins.get(nameBack, usual);
    }

    public static int label(Object font, String text, int x, int y, int color) {
        // The game first writes it faintly, for what is behind something. A shadow there would show twice.
        boolean solid = color >>> 24 == 0 || color >>> 24 > 200;
        return ((TextRenderer) font).draw(text, x, y, color, solid && Plugins.on(nameShadow));
    }

    static boolean unlabeled() {
        return Plugins.on(nameHud) && !MinecraftClient.isHudEnabled();
    }

    // The view

    /** How far the view widens, with an own amount for each cause. */
    static float widen(float usual) {
        PlayerEntity p = client().player;
        float sprint = Plugins.get(sprintView, 1);
        float speed = Plugins.get(speedView, 1);
        float bow = Plugins.get(bowView, 1);
        float fly = Plugins.get(flyView, 1);
        if (p == null || p != client().getCameraEntity() || sprint == 1 && speed == 1 && bow == 1 && fly == 1) {
            return usual;
        }
        float walk = p.abilities.getWalkSpeed();
        if (walk == 0) {
            return 1;
        }
        float all = (float) p.initializeAttribute(EntityAttributes.GENERIC_MOVEMENT_SPEED).getValue() / walk;
        float run = p.isSprinting() ? 1.3f : 1;
        float wide = (1 + (run - 1) * sprint) * (1 + (all / run - 1) * speed);
        float now = (p.abilities.flying ? 1 + 0.1f * fly : 1) * (wide + 1) / 2;
        ItemStack used = p.isUsingItem() ? p.getUsedItem() : null;
        if (used != null && used.getItem() instanceof BowItem) {
            // As the game works it out.
            float drawn = p.getRemainingUseTime() / 20f;
            drawn = drawn > 1 ? 1 : drawn * drawn;
            now *= 1 - drawn * 0.15f * bow;
        }
        return now != now || Float.isInfinite(now) ? 1 : now;
    }

    /** Something pushed the player. The game never tells from which side a hit came, so its view always tilts the same way. */
    public static void pushed(Object packet) {
        MinecraftClient client = client();
        EntityVelocityUpdateS2CPacket p = (EntityVelocityUpdateS2CPacket) packet;
        if (!client.isOnThread() || client.player == null || p.getId() != client.player.getEntityId() || !Plugins.on(tiltSide)
                || Math.abs(p.getVelocityX()) + Math.abs(p.getVelocityZ()) < 400) {
            return;
        }
        // Towards whoever hit.
        client.player.knockbackVelocity = (float) Math.toDegrees(Math.atan2(-p.getVelocityZ(), -p.getVelocityX()))
                - client.player.yaw;
    }

    private static final Identifier VIGNETTE = new Identifier("textures/misc/vignette.png");

    /** Red corners as a warning. */
    static void edges(MinecraftClient client) {
        float strength = Plugins.get(edge, 0);
        if (strength <= 0) {
            return;
        }
        Window window = new Window(client);
        double w = window.getScaledWidth();
        double h = window.getScaledHeight();
        GlStateManager.disableDepthTest();
        GlStateManager.depthMask(false);
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(0, 769, 1, 0);
        GlStateManager.color(0, strength, strength, 1);
        client.getTextureManager().bindTexture(VIGNETTE);
        GL11.glBegin(GL11.GL_QUADS);
        GL11.glTexCoord2f(0, 1);
        GL11.glVertex2d(0, h);
        GL11.glTexCoord2f(1, 1);
        GL11.glVertex2d(w, h);
        GL11.glTexCoord2f(1, 0);
        GL11.glVertex2d(w, 0);
        GL11.glTexCoord2f(0, 0);
        GL11.glVertex2d(0, 0);
        GL11.glEnd();
        GlStateManager.depthMask(true);
        GlStateManager.enableDepthTest();
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
    }

    private static final String[] SOUNDS = {"note.pling", "random.orb", "note.bass", "random.anvil_land", "random.click"};
    private static int rang;
    private static float volume = 1;

    /** Things that go on while the game runs. */
    static void tick(MinecraftClient client) {
        int now = Math.round(Plugins.get(ring, 0));
        if (now != rang && now > 0 && now <= SOUNDS.length) {
            client.getSoundManager().play(PositionedSoundInstance.master(new Identifier(SOUNDS[now - 1]), 1));
        }
        rang = now;
        float wanted = Display.isActive() ? 1 : Plugins.get(away, 1);
        if (wanted != volume) {
            volume = wanted;
            client.getSoundManager().updateSoundVolume(SoundCategory.MASTER,
                    client.options.getSoundVolume(SoundCategory.MASTER) * wanted);
        }
    }

    // The mouse

    /** How far to go through the hotbar, or 0. */
    static int scrolls(int by, int slot) {
        int way = Math.round(Plugins.get(wheel, 0));
        int step = Integer.signum(by) * (way == 1 ? -1 : 1);
        return way == 2 || way == 3 && (step > 0 ? slot == 0 : slot == 8) ? 0 : step;
    }

    private static int cursorX;
    private static int cursorY;
    private static long left;

    /** The game takes the mouse, since a screen closed. */
    public static void closes() {
        cursorX = Mouse.getX();
        cursorY = Mouse.getY();
        left = System.nanoTime();
    }

    /** A screen opens, and the game puts the pointer into the middle. */
    public static void cursor(int x, int y) {
        boolean back = Hooks.ready && Plugins.on(pointer) && System.nanoTime() - left < 1000000000L;
        Mouse.setCursorPosition(back ? cursorX : x, back ? cursorY : y);
    }

    // Boxes around creatures

    /** Draws the box the way the player set it, or leaves it to the game. */
    public static boolean box(Object what, double x, double y, double z, float part) {
        int parts = (int) Plugins.get(boxParts, -1);
        if (parts < 0) {
            return false;
        }
        Entity e = (Entity) what;
        int kind = e instanceof PlayerEntity ? 1 : e instanceof LivingEntity ? 2 : e instanceof ItemEntity ? 4 : 8;
        if (!has(boxKinds, kind)) {
            return true;
        }
        int c = (int) Plugins.get(boxColor, 0xFFFFFF);
        GlStateManager.depthMask(false);
        GlStateManager.disableTexture();
        GlStateManager.disableLighting();
        GlStateManager.disableBlend();
        GL11.glLineWidth(Plugins.get(boxWidth, 2));
        Box own = e.getBoundingBox();
        double eye = y + e.getEyeHeight();
        double half = e.width / 2;
        if ((parts & 1) != 0) {
            WorldRenderer.drawBox(own.offset(x - e.x, y - e.y, z - e.z), c >> 16 & 255, c >> 8 & 255, c & 255, 255);
        }
        if ((parts & 2) != 0 && e instanceof LivingEntity) {
            WorldRenderer.drawBox(new Box(x - half, eye - 0.01, z - half, x + half, eye + 0.01, z + half), 255, 0, 0, 255);
        }
        if ((parts & 4) != 0) {
            Vec3d to = e.getRotationVector(part);
            Tessellator t = Tessellator.getInstance();
            BufferBuilder b = t.getBuffer();
            b.begin(3, VertexFormats.POSITION_COLOR);
            b.vertex(x, eye, z).color(0, 0, 255, 255).next();
            b.vertex(x + to.x * 2, eye + to.y * 2, z + to.z * 2).color(0, 0, 255, 255).next();
            t.draw();
        }
        GL11.glLineWidth(1);
        GlStateManager.enableTexture();
        GlStateManager.enableLighting();
        GlStateManager.depthMask(true);
        return true;
    }

    // Places the player marked

    private static final List<String> names = new ArrayList<String>();
    private static final List<double[]> spots = new ArrayList<double[]>();
    private static String told = "";

    /** Kestrel's library sends one line for each: x, y, z and the name. */
    static void marked(String all) {
        if (all.equals(told)) {
            return;
        }
        told = all;
        names.clear();
        spots.clear();
        for (String line : all.split("\n")) {
            String[] p = line.split(" ", 4);
            if (p.length == 4) {
                spots.add(new double[] {Integer.parseInt(p[0]) + 0.5, Integer.parseInt(p[1]), Integer.parseInt(p[2]) + 0.5});
                names.add(p[3]);
            }
        }
    }

    static List<double[]> spots() {
        return spots;
    }

    static int markTint() {
        return (int) Plugins.get(markColor, 0xFFD27A);
    }

    /** A beam and a label for each, which stay as large on the screen however far it is. */
    static void marks(float part) {
        MinecraftClient client = client();
        Entity eye = client.getCameraEntity();
        if (!Plugins.on(marks) || eye == null || spots.isEmpty() || !MinecraftClient.isHudEnabled()) {
            return;
        }
        EntityRenderDispatcher view = client.getEntityRenderManager();
        double ex = eye.prevTickX + (eye.x - eye.prevTickX) * part;
        double ey = eye.prevTickY + (eye.y - eye.prevTickY) * part;
        double ez = eye.prevTickZ + (eye.z - eye.prevTickZ) * part;
        float most = Plugins.get(markFar, 0);
        int color = (int) Plugins.get(markColor, 0xFFD27A);
        // Farther ones are drawn at this distance, in the same direction and size.
        double end = Math.max(24, client.options.viewDistance * 12);
        TextRenderer font = client.textRenderer;
        GlStateManager.disableLighting();
        GlStateManager.disableFog();
        // Without this a beam doesn't fade.
        GlStateManager.shadeModel(GL11.GL_SMOOTH);
        GlStateManager.disableDepthTest();
        GlStateManager.depthMask(false);
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        for (int i = 0; i < spots.size(); i++) {
            double[] at = spots.get(i);
            double x = at[0] - ex;
            double y = at[1] + 1.5 - ey;
            double z = at[2] - ez;
            double far = Math.sqrt(x * x + y * y + z * z);
            if (most > 0 && far > most) {
                continue;
            }
            double near = far > end ? end / far : 1;
            GlStateManager.disableTexture();
            if (Plugins.on(markBeam)) {
                GlStateManager.disableCull();
                double flat = Math.sqrt(x * x + z * z);
                double shrink = flat > end ? end / flat : 1;
                double wide = Math.max(0.12, flat * shrink * 0.004);
                double sx = flat == 0 ? wide : -z / flat * wide;
                double sz = flat == 0 ? 0 : x / flat * wide;
                double low = (at[1] - ey) * shrink;
                double high = (256 - ey) * shrink;
                GL11.glBegin(GL11.GL_QUADS);
                GL11.glColor4f((color >> 16 & 255) / 255f, (color >> 8 & 255) / 255f, (color & 255) / 255f, 0.55f);
                GL11.glVertex3d(x * shrink - sx, low, z * shrink - sz);
                GL11.glVertex3d(x * shrink + sx, low, z * shrink + sz);
                GL11.glColor4f((color >> 16 & 255) / 255f, (color >> 8 & 255) / 255f, (color & 255) / 255f, 0);
                GL11.glVertex3d(x * shrink + sx, high, z * shrink + sz);
                GL11.glVertex3d(x * shrink - sx, high, z * shrink - sz);
                GL11.glEnd();
                GlStateManager.enableCull();
            }
            String text = names.get(i);
            String blocks = far < 1000 ? Math.round(far) + " m" : String.format(Locale.ENGLISH, "%.1f km", far / 1000);
            float size = (float) (Math.max(far * near, 4) * 0.0032) * Plugins.get(markSize, 1);
            GlStateManager.pushMatrix();
            GlStateManager.translate(x * near, y * near, z * near);
            GlStateManager.rotate(-view.yaw, 0, 1, 0);
            GlStateManager.rotate((client.options.perspective == 2 ? -1 : 1) * view.pitch, 1, 0, 0);
            GlStateManager.scale(-size, -size, size);
            int half = Math.max(font.getStringWidth(text), font.getStringWidth(blocks)) / 2 + 3;
            GL11.glBegin(GL11.GL_QUADS);
            GL11.glColor4f(0.05f, 0.07f, 0.12f, 0.6f);
            GL11.glVertex2f(-half, 11);
            GL11.glVertex2f(half, 11);
            GL11.glVertex2f(half, -12);
            GL11.glVertex2f(-half, -12);
            GL11.glColor4f((color >> 16 & 255) / 255f, (color >> 8 & 255) / 255f, (color & 255) / 255f, 1);
            GL11.glVertex2f(-half, 12);
            GL11.glVertex2f(half, 12);
            GL11.glVertex2f(half, 11);
            GL11.glVertex2f(-half, 11);
            GL11.glEnd();
            GL11.glColor4f(1, 1, 1, 1);
            GlStateManager.enableTexture();
            font.draw(text, -font.getStringWidth(text) / 2, -10, 0xFFFFFFFF);
            font.draw(blocks, -font.getStringWidth(blocks) / 2, 1, 0xFFC8D0E0);
            GlStateManager.popMatrix();
        }
        // The game keeps its own note of the color, which these calls went past.
        GlStateManager.color(0, 0, 0, 0);
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.enableTexture();
        GlStateManager.depthMask(true);
        GlStateManager.enableDepthTest();
        GlStateManager.enableFog();
        GlStateManager.shadeModel(GL11.GL_FLAT);
        GlStateManager.disableBlend();
    }

    // What plugins see

    private static String wished = "";
    private static final int[][] counted = new int[8][2];
    private static int kinds;

    /** The items to count, by their names in the player's language or in the game's commands. */
    static void wishes(String all) {
        if (all.equals(wished)) {
            return;
        }
        wished = all;
        kinds = 0;
        for (String name : all.split(",")) {
            String plain = name.trim().toLowerCase(Locale.ROOT);
            if (!plain.isEmpty() && kinds < counted.length && find(plain, counted[kinds])) {
                kinds++;
            }
        }
    }

    private static boolean find(String name, int[] into) {
        Item item = Item.getFromId(name.replace(' ', '_'));
        into[0] = item == null ? 0 : Item.getRawId(item);
        // Any kind of it, such as every color.
        into[1] = -1;
        if (item != null) {
            return true;
        }
        for (Object each : Item.REGISTRY) {
            Item one = (Item) each;
            for (int kind = 0; one != null && kind < (one.hasSubTypes() ? 16 : 1); kind++) {
                String said;
                try {
                    said = one.getDisplayName(new ItemStack(one, 1, kind));
                } catch (RuntimeException without) {
                    break;
                }
                if (said != null && said.toLowerCase(Locale.ROOT).equals(name)) {
                    into[0] = Item.getRawId(one);
                    into[1] = one.hasSubTypes() ? kind : -1;
                    return true;
                }
            }
        }
        return false;
    }

    /** The last groups of crates/sdk/src/live.rs that the game itself knows. */
    static void tell(ByteBuffer b, MinecraftClient client, PlayerEntity p) {
        block(b, client, p);
        for (int i = 0; i < counted.length; i++) {
            int count = 0;
            for (ItemStack stack : p.inventory.main) {
                if (i < kinds && stack != null && Item.getRawId(stack.getItem()) == counted[i][0]
                        && (counted[i][1] < 0 || stack.getDamage() == counted[i][1])) {
                    count += stack.count;
                }
            }
            b.putInt(i < kinds ? counted[i][0] : 0).putInt(i < kinds ? Math.max(0, counted[i][1]) : 0).putInt(count);
        }
        b.putInt(armor(p));
        around(b, client);
        b.put((byte) (client.world.dimension.hasNoSkylight() ? 0 : 1));
        got(b, p);
    }

    private static final int GOT = 16;
    private static final int[][] before = new int[36][3];
    /** What came into the inventory lately, the newest first. */
    private static final List<ItemStack> got = new ArrayList<ItemStack>();
    private static PlayerEntity owner;
    private static int total;
    private static int points;

    private static void got(ByteBuffer b, PlayerEntity p) {
        for (int i = 0; i < before.length; i++) {
            ItemStack stack = p.inventory.main[i];
            int[] was = before[i];
            int id = stack == null ? 0 : Item.getRawId(stack.getItem());
            int kind = stack == null ? 0 : stack.getDamage();
            int count = stack == null ? 0 : stack.count;
            if (id != 0 && (was[0] != id || was[1] != kind || was[2] < count)) {
                for (int at = got.size() - 1; at >= 0; at--) {
                    if (got.get(at).getItem() == stack.getItem() && got.get(at).getDamage() == kind) {
                        got.remove(at);
                    }
                }
                got.add(0, stack);
                if (got.size() > GOT) {
                    got.remove(GOT);
                }
            }
            was[0] = id;
            was[1] = kind;
            was[2] = count;
        }
        // Another world has its own points, and the server names them a moment later.
        if (owner == p && p.ticksAlive > 40 && p.totalExperience > total) {
            points += p.totalExperience - total;
        }
        owner = p;
        total = p.totalExperience;
        b.putInt(points);
        for (int i = 0; i < GOT; i++) {
            ItemStack stack = i < got.size() ? got.get(i) : null;
            b.putInt(stack == null ? 0 : Item.getRawId(stack.getItem())).putInt(stack == null ? 0 : stack.getDamage());
            int color = 0xFFFFFF;
            if (stack != null && stack.getRarity() != net.minecraft.util.Rarity.COMMON) {
                color = client().textRenderer.getColor(stack.getRarity().formatting.toString().charAt(1));
            }
            b.putInt(color);
            Plugins.words(b, stack == null ? "" : stack.getCustomName(), 32);
        }
    }

    private static final int KINDS = 8;
    private static List<Map.Entry<String, Integer>> crowd = new ArrayList<Map.Entry<String, Integer>>();
    private static long looked;

    /** How many of each kind of creature the player sees, looked at four times a second. */
    private static void around(ByteBuffer b, MinecraftClient client) {
        long now = System.nanoTime();
        if (now - looked > 250000000L) {
            looked = now;
            Map<String, Integer> all = new java.util.TreeMap<String, Integer>();
            for (Object each : client.world.getLoadedEntities()) {
                if (each instanceof LivingEntity && Sight.seen((LivingEntity) each)) {
                    String id = EntityType.getEntityName((Entity) each);
                    String name = I18n.translate("entity." + id + ".name");
                    all.put(name, all.containsKey(name) ? all.get(name) + 1 : 1);
                }
            }
            crowd = new ArrayList<Map.Entry<String, Integer>>(all.entrySet());
            java.util.Collections.sort(crowd, new java.util.Comparator<Map.Entry<String, Integer>>() {
                @Override
                public int compare(Map.Entry<String, Integer> one, Map.Entry<String, Integer> other) {
                    return other.getValue() - one.getValue();
                }
            });
        }
        for (int i = 0; i < KINDS; i++) {
            boolean some = i < crowd.size();
            b.putInt(some ? crowd.get(i).getValue() : 0);
            Plugins.words(b, some ? crowd.get(i).getKey() : "", 24);
        }
    }

    /** How much of a usual hit the armor keeps off, in percent. Enchantments count as much as they do on average. */
    private static int armor(PlayerEntity p) {
        int extra = 0;
        for (ItemStack stack : p.inventory.armor) {
            int level = stack == null ? 0 : EnchantmentHelper.getLevel(Enchantment.PROTECTION.id, stack);
            extra += level > 0 ? (6 + level * level) / 3f * 0.75f : 0;
        }
        float kept = 1 - Math.min(20, p.getArmorProtectionValue()) * 0.04f;
        return Math.round(100 * (1 - kept * (1 - Math.min(20, Math.min(25, extra) * 0.75f) * 0.04f)));
    }

    private static void block(ByteBuffer b, MinecraftClient client, PlayerEntity p) {
        BlockHitResult hit = client.result;
        BlockPos at = hit != null && hit.type == BlockHitResult.Type.BLOCK ? hit.getBlockPos() : null;
        BlockState state = at == null ? null : client.world.getBlockState(at);
        Block block = state == null ? null : state.getBlock();
        Item item = null;
        int kind = 0;
        String name = "";
        if (block != null && block.getMaterial() != net.minecraft.block.material.Material.AIR) {
            try {
                item = block.getPickItem(client.world, at);
                kind = item == null ? 0 : block.getMeta(client.world, at);
            } catch (RuntimeException without) {
                // Some blocks fail at this when the rest of them isn't loaded yet.
                item = null;
            }
            name = item == null ? block.getTranslatedName() : new ItemStack(item, 1, kind).getCustomName();
        } else {
            block = null;
        }
        float each = block == null ? 0 : block.calcBlockBreakingData(p, client.world, at);
        float broken = block == null ? 0 : Reach.<Float>get(client.interactionManager, ClientPlayerInteractionManager.class, "e");
        b.putInt(block == null ? 0 : Block.getIdByBlock(block)).putInt(item == null ? 0 : Item.getRawId(item)).putInt(kind);
        Plugins.words(b, name, 40);
        b.putFloat(Math.max(0, Math.min(1, broken)));
        b.putFloat(each > 0 ? (each >= 1 ? 0 : MathHelper.ceil(1 / each) / 20f) : -1);
        b.put((byte) (block != null && p.isUsingEffectiveTool(block) ? 1 : 0));
        b.putInt(at == null || block == null ? 0 : at.getX()).putInt(at == null || block == null ? 0 : at.getY())
                .putInt(at == null || block == null ? 0 : at.getZ());
    }
}
