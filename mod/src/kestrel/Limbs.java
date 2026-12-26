package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import java.util.Map;
import java.util.WeakHashMap;
import net.minecraft.block.BlockState;
import net.minecraft.block.LadderBlock;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.BufferBuilder;
import net.minecraft.client.render.Tessellator;
import net.minecraft.client.render.VertexFormats;
import net.minecraft.client.render.entity.model.BiPedModel;
import net.minecraft.client.render.model.ModelPart;
import net.minecraft.entity.passive.HorseBaseEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.entity.vehicle.BoatEntity;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.item.map.MapState;
import net.minecraft.util.Identifier;
import net.minecraft.util.UseAction;
import net.minecraft.util.math.BlockPos;
import net.minecraft.util.math.MathHelper;
import org.lwjgl.opengl.GL11;

/** What players do shows on their arms and legs from outside, with no jump from one pose to the next. */
public final class Limbs {
    static int kinds, glide;

    private static final int EAT = 1, MAP = 2, CLIMB = 4, HORSE = 8, BOAT = 16, LOOK = 32, TURN = 64;
    private static final Identifier PAPER = new Identifier("textures/map/map_background.png");
    private static final Map<PlayerEntity, Pose> POSES = new WeakHashMap<PlayerEntity, Pose>();

    /** What a player's limbs showed last and how far that still is from where they belong. */
    private static final class Pose {
        int kind = -1;
        long at;
        final float[] shown = new float[12];
        final float[] rest = new float[12];
        long turned;
        float body;
    }

    private Limbs() {}

    private static boolean on(int kind) {
        return ((int) Plugins.get(kinds, 0) & kind) != 0;
    }

    private static Pose of(PlayerEntity p) {
        Pose pose = POSES.get(p);
        if (pose == null) {
            pose = new Pose();
            POSES.put(p, pose);
        }
        return pose;
    }

    private static UseAction using(PlayerEntity p) {
        ItemStack held = p.getStackInHand();
        return held != null && p.getItemUseTicks() > 0 ? held.getUseAction() : UseAction.NONE;
    }

    private static boolean climbs(PlayerEntity p) {
        return p.isClimbing() && !p.onGround && p.vehicle == null && !p.abilities.flying;
    }

    /** The game set the angles of `model` for `who`. This also runs for their armor. */
    public static void pose(Object model, Object who, float age, float up) {
        // The hand in first person has no age.
        if (!(who instanceof PlayerEntity) || age == 0 || !Plugins.on(kinds)) {
            return;
        }
        BiPedModel m = (BiPedModel) model;
        PlayerEntity p = (PlayerEntity) who;
        Pose pose = of(p);
        int kind = act(m, p, age, up / 57.29578f);
        kind = kind * 64 + m.rightArmPose * 8 + (m.aiming ? 4 : 0) + (m.sneaking ? 2 : 0) + (m.riding ? 1 : 0);
        ModelPart[] parts = {m.rightArm, m.leftArm, m.rightLeg, m.leftLeg};
        long now = System.nanoTime();
        float past = (now - pose.at) / 1e6f;
        float slow = Plugins.get(glide, 0);
        float keep = slow > 0 && past < 500 ? (float) Math.exp(-past * 3 / slow) : 0;
        boolean fresh = kind != pose.kind;
        for (int i = 0; i < 12; i++) {
            ModelPart part = parts[i / 3];
            float aim = i % 3 == 0 ? part.posX : i % 3 == 1 ? part.posY : part.posZ;
            if (fresh) {
                pose.rest[i] = MathHelper.wrapDegrees((pose.shown[i] - aim) * 57.29578f) / 57.29578f;
            }
            pose.rest[i] *= keep;
            aim += pose.rest[i];
            pose.shown[i] = aim;
            if (i % 3 == 0) {
                part.posX = aim;
            } else if (i % 3 == 1) {
                part.posY = aim;
            } else {
                part.posZ = aim;
            }
        }
        pose.kind = kind;
        pose.at = now;
    }

    private static void arms(BiPedModel m, float right, float left, float in, float side) {
        m.rightArm.posX = right;
        m.leftArm.posX = left;
        m.rightArm.posY = side - in;
        m.leftArm.posY = side + in;
        m.rightArm.posZ = m.leftArm.posZ = 0;
    }

    /** Set what this player does. Answers which it is, and 0 for what the game shows itself. */
    private static int act(BiPedModel m, PlayerEntity p, float age, float up) {
        UseAction use = using(p);
        float side = m.head.posY;
        if ((use == UseAction.EAT || use == UseAction.DRINK) && on(EAT)) {
            m.rightArm.posX = -1.75f + up * 0.6f + MathHelper.cos(age * 1.5f) * (use == UseAction.EAT ? 0.1f : 0.03f);
            m.rightArm.posY = -0.55f + side * 0.7f;
            m.rightArm.posZ = 0;
            return EAT;
        }
        if (use != UseAction.NONE || p.handSwinging) {
            return 0;
        }
        if (on(CLIMB) && climbs(p)) {
            float y = (float) (p.prevY + (p.y - p.prevY) * Plugins.part);
            float reach = MathHelper.sin(y * 3.2f);
            arms(m, -2.3f + reach * 0.5f, -2.3f - reach * 0.5f, 0, 0);
            m.rightLeg.posX = -0.45f - reach * 0.4f;
            m.leftLeg.posX = -0.45f + reach * 0.4f;
            return CLIMB;
        }
        Item held = p.getStackInHand() == null ? null : p.getStackInHand().getItem();
        if (held == Items.FILLED_MAP && on(MAP)) {
            arms(m, -0.95f, -0.95f, 0.12f, 0);
            return MAP;
        }
        if (p.vehicle instanceof HorseBaseEntity && on(HORSE)) {
            float bob = MathHelper.cos(age * 0.6f) * Math.min(1, pace(p) * 5) * 0.08f;
            arms(m, -0.8f + bob, -0.8f + bob, 0.3f, 0);
            return HORSE;
        }
        if (p.vehicle instanceof BoatEntity && on(BOAT)) {
            float strong = Math.min(1, pace(p) * 6);
            float row = MathHelper.sin(age * 0.35f) * 0.35f * strong;
            float round = MathHelper.cos(age * 0.35f) * 0.2f * strong;
            arms(m, -1 + row, -1 + row, 0.1f + round, 0);
            return BOAT;
        }
        if ((held == Items.COMPASS || held == Items.CLOCK) && on(LOOK)) {
            m.rightArm.posX = -1.15f + Math.min(0, up) * 0.5f;
            m.rightArm.posY = -0.35f + side * 0.5f;
            m.rightArm.posZ = 0;
            return LOOK;
        }
        return 0;
    }

    /** How far what they ride came in the last tick. */
    private static float pace(PlayerEntity p) {
        double x = p.vehicle.x - p.vehicle.prevX, z = p.vehicle.z - p.vehicle.prevZ;
        return (float) Math.sqrt(x * x + z * z);
    }

    /** Before a player is drawn: the body faces what they climb, block or aim at. Only this computer sees it. */
    public static void turn(Object who) {
        if (!(who instanceof PlayerEntity) || !Plugins.on(kinds)) {
            return;
        }
        PlayerEntity p = (PlayerEntity) who;
        MinecraftClient client = MinecraftClient.getInstance();
        // Screens turn the player's own picture themselves.
        if (p == client.player && client.currentScreen != null || p.vehicle != null || p.world == null) {
            return;
        }
        float to;
        UseAction use = using(p);
        if (on(TURN) && (use == UseAction.BLOCK || use == UseAction.BOW)) {
            to = p.headYaw;
        } else if (on(CLIMB) && climbs(p)) {
            BlockState at = p.world.getBlockState(
                    new BlockPos(MathHelper.floor(p.x), MathHelper.floor(p.getBoundingBox().minY), MathHelper.floor(p.z)));
            if (!(at.getBlock() instanceof LadderBlock)) {
                return;
            }
            to = at.get(LadderBlock.FACING).getOpposite().getHorizontal() * 90;
            if (Math.abs(MathHelper.wrapDegrees(p.headYaw - to)) > 75) {
                return;
            }
        } else {
            return;
        }
        Pose pose = of(p);
        long now = System.nanoTime();
        float past = (now - pose.turned) / 1e6f;
        float from = past < 200 ? pose.body : p.bodyYaw;
        float body = from + MathHelper.wrapDegrees(to - from) * (1 - (float) Math.exp(-Math.min(past, 50) / 60));
        pose.turned = now;
        pose.body = p.bodyYaw = p.prevBodyYaw = body;
    }

    /** The map in both hands, with what is on it as far as the server told. Answers whether it is drawn. */
    public static boolean map(Object feature, Object who) {
        if (!(who instanceof PlayerEntity) || !on(MAP)) {
            return false;
        }
        PlayerEntity p = (PlayerEntity) who;
        Pose pose = POSES.get(p);
        ItemStack held = p.getStackInHand();
        if (held == null || held.getItem() != Items.FILLED_MAP || pose == null || pose.kind / 64 != MAP) {
            return false;
        }
        MinecraftClient client = MinecraftClient.getInstance();
        float arm = pose.shown[0];
        GlStateManager.pushMatrix();
        if (p.isSneaking()) {
            GlStateManager.translate(0, 0.2f, 0);
        }
        GlStateManager.translate(0, 0.125f + 0.68f * MathHelper.cos(arm), 0.68f * MathHelper.sin(arm));
        GlStateManager.rotate(50, 1, 0, 0);
        GlStateManager.rotate(180, 0, 1, 0);
        GlStateManager.scale(0.0044f, 0.0044f, 0.0044f);
        GlStateManager.translate(-64, -64, 0);
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.disableCull();
        client.getTextureManager().bindTexture(PAPER);
        GL11.glNormal3f(0, 0, -1);
        Tessellator all = Tessellator.getInstance();
        BufferBuilder b = all.getBuffer();
        b.begin(7, VertexFormats.POSITION_TEXTURE);
        b.vertex(-7, 135, 0).texture(0, 1).next();
        b.vertex(135, 135, 0).texture(1, 1).next();
        b.vertex(135, -7, 0).texture(1, 0).next();
        b.vertex(-7, -7, 0).texture(0, 0).next();
        all.draw();
        GlStateManager.enableCull();
        MapState drawn = Items.FILLED_MAP.getMapState(held, p.world);
        if (drawn != null) {
            // As in the hand in first person, a little in front of the paper.
            GlStateManager.translate(0, 0, -1);
            client.gameRenderer.getMapRenderer().draw(drawn, false);
        }
        GlStateManager.popMatrix();
        return true;
    }
}
