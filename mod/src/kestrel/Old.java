package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import net.minecraft.block.Block;
import net.minecraft.block.CarpetBlock;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.ClientPlayerInteractionManager;
import net.minecraft.client.render.model.BakedModel;
import net.minecraft.client.render.model.json.ModelTransformation;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.item.BowItem;
import net.minecraft.item.FoodItem;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.PotionItem;
import net.minecraft.util.UseAction;
import net.minecraft.util.hit.BlockHitResult;

/** Hands and what they hold, the way 1.7 showed them. The plugin says which parts and which items. */
public final class Old {
    static int swing, pose, third, items;

    private static LivingEntity holder;

    private Old() {}

    private static boolean wants(int part, ItemStack stack) {
        return stack != null && Plugins.on(part) && ((int) Plugins.get(items, 0) & kind(stack.getItem())) != 0;
    }

    /** The places of the plugin's switches. */
    private static int kind(Item item) {
        return item.shouldRotate() ? 4 : item instanceof BowItem ? 2 : item.isHandheld() ? 1
                : item instanceof FoodItem ? 8 : item instanceof PotionItem ? 16
                : Block.getBlockFromItem(item) instanceof CarpetBlock ? 32 : 64;
    }

    /** In 1.7 the hand also swung while it blocked, ate or drew a bow. */
    public static float swing(float usual) {
        PlayerEntity p = MinecraftClient.getInstance().player;
        return usual == 0 && p != null && wants(swing, p.getStackInHand()) ? p.getHandSwingProgress(Plugins.part) : usual;
    }

    /** 20 times a second. Only a picture: nothing tells the server that the hand moved. */
    public static void tick(boolean attack) {
        MinecraftClient client = MinecraftClient.getInstance();
        PlayerEntity p = client.player;
        if (!attack || p == null || p.getUsedItem() == null || client.result == null
                || client.result.type != BlockHitResult.Type.BLOCK || !wants(swing, p.getUsedItem())) {
            return;
        }
        // Like the game's own swing, which starts again once it is halfway.
        int ticks = p.hasStatusEffect(StatusEffect.HASTE)
                ? 5 - p.getEffectInstance(StatusEffect.HASTE).getAmplifier()
                : p.hasStatusEffect(StatusEffect.MINING_FATIGUE)
                ? 8 + p.getEffectInstance(StatusEffect.MINING_FATIGUE).getAmplifier() * 2 : 6;
        if (!p.handSwinging || p.handSwingTicks >= ticks / 2 || p.handSwingTicks < 0) {
            p.handSwinging = true;
            p.handSwingTicks = -1;
        }
    }

    /**
     * 1.8 ignores the use button for as long as a block is being broken. 1.7
     * blocked, ate or drew at once, which ends the breaking as letting go does.
     */
    public static boolean digging(Object manager) {
        ClientPlayerInteractionManager hands = (ClientPlayerInteractionManager) manager;
        PlayerEntity p = MinecraftClient.getInstance().player;
        if (hands.isBreakingBlock() && p != null && wants(swing, p.getStackInHand())
                && p.getStackInHand().getUseAction() != UseAction.NONE) {
            hands.cancelBlockBreaking();
        }
        return hands.isBreakingBlock();
    }

    /** Whose item the game draws next. */
    public static void holder(Object who) {
        holder = (LivingEntity) who;
    }

    /** 1.8 also turns the arm of someone who blocks. */
    public static float arm(float usual) {
        return Plugins.on(third) && ((int) Plugins.get(items, 0) & 1) != 0 ? 0 : usual;
    }

    /** Move the item to where it is held, instead of how its model says. */
    public static void pose(Object usual, Object mode, Object what, Object looks) {
        ItemStack stack = (ItemStack) what;
        BakedModel model = (BakedModel) looks;
        boolean first = mode == ModelTransformation.Mode.FIRST_PERSON;
        boolean other = mode == ModelTransformation.Mode.THIRD_PERSON && holder instanceof PlayerEntity;
        if (!first && !other || !wants(first ? pose : third, stack) || model.isBuiltin()) {
            ((ModelTransformation) usual).apply((ModelTransformation.Mode) mode);
            return;
        }
        int kind = kind(stack.getItem());
        if (model.hasDepth()) {
            if (kind == 32 && other) {
                // Where every other block is held.
                GlStateManager.translate(0, 1.5f / 16, -2.75f / 16);
                GlStateManager.rotate(-45, 0, 1, 0);
                GlStateManager.rotate(10, 1, 0, 0);
                GlStateManager.rotate(170, 0, 0, 1);
                GlStateManager.scale(0.375f, 0.375f, 0.375f);
            } else if (kind != 32) {
                ((ModelTransformation) usual).apply((ModelTransformation.Mode) mode);
            }
            return;
        }
        // The game made flat items twice as large before this, and halves them after it.
        GlStateManager.scale(0.5f, 0.5f, 0.5f);
        if (first) {
            if (kind == 4) {
                GlStateManager.rotate(180, 0, 1, 0);
            }
        } else {
            held(kind, holder);
        }
        GlStateManager.translate(0, -0.3f, 0);
        GlStateManager.scale(1.5f, 1.5f, 1.5f);
        GlStateManager.rotate(50, 0, 1, 0);
        GlStateManager.rotate(335, 0, 0, 1);
        GlStateManager.translate(-0.9375f, -0.0625f, 0);
        // 1.7 drew items from their other side, with the corner instead of the middle at 0.
        GlStateManager.translate(1, 0, 0.5f - 0.03125f);
        GlStateManager.rotate(180, 0, 1, 0);
        GlStateManager.translate(0.5f, 0.5f, 0.5f);
        GlStateManager.scale(2, 2, 2);
    }

    private static void held(int kind, LivingEntity who) {
        if (kind == 2) {
            GlStateManager.translate(0, 0.125f, 0.3125f);
            GlStateManager.rotate(-20, 0, 1, 0);
        } else if (kind == 1 || kind == 4) {
            if (kind == 4) {
                GlStateManager.rotate(180, 0, 0, 1);
                GlStateManager.translate(0, -0.125f, 0);
            }
            if (((PlayerEntity) who).getUsedItem() != null
                    && ((PlayerEntity) who).getUsedItem().getUseAction() == UseAction.BLOCK) {
                GlStateManager.translate(0.05f, 0, -0.1f);
                GlStateManager.rotate(-50, 0, 1, 0);
                GlStateManager.rotate(-10, 1, 0, 0);
                GlStateManager.rotate(-60, 0, 0, 1);
            }
            GlStateManager.translate(0, 0.1875f, 0);
        } else {
            GlStateManager.translate(0.25f, 0.1875f, -0.1875f);
            GlStateManager.scale(0.375f, 0.375f, 0.375f);
            GlStateManager.rotate(60, 0, 0, 1);
            GlStateManager.rotate(-90, 1, 0, 0);
            GlStateManager.rotate(20, 0, 0, 1);
            return;
        }
        GlStateManager.scale(0.625f, -0.625f, 0.625f);
        GlStateManager.rotate(-100, 1, 0, 0);
        GlStateManager.rotate(45, 0, 1, 0);
    }
}
