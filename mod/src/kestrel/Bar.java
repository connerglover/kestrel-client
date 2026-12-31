package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.item.ItemStack;

/** How items in the hotbar move when they arrive, are used or are chosen. Each hangs on two springs. */
final class Bar {
    static int moves, much, chosen, tilts;

    /** For each place: how much larger it is, how fast that changes, and the same for its tilt in degrees. */
    private static final double[][] springs = new double[9][4];
    private static final ItemStack[] stacks = new ItemStack[9];
    private static final int[] counts = new int[9];
    private static final int[] worn = new int[9];
    private static final long[] seen = new long[9];
    private static PlayerEntity whose;
    private static int before = -1;

    private Bar() {}

    static void places() {
        moves = Plugins.place("hotbar_moves");
        much = Plugins.place("hotbar_much");
        chosen = Plugins.place("hotbar_chosen");
        tilts = Plugins.place("hotbar_tilt");
    }

    /** Whether the items move Sparrow's way, and not Minecraft's. */
    static boolean on() {
        return Plugins.get(moves, 0) > 0;
    }

    static void empty(int slot) {
        stacks[slot] = null;
        seen[slot] = System.nanoTime();
    }

    /** Before the item in this place is drawn, from 0 to 16 each way. */
    static void move(PlayerEntity p, int slot) {
        double large = Plugins.get(chosen, 1) - 1;
        int now = p.inventory.selectedSlot;
        double to = slot == now ? large : 0;
        if (!on()) {
            turn(to, 0);
            return;
        }
        double strong = Plugins.get(much, 1);
        if (whose != p) {
            whose = p;
            before = now;
            java.util.Arrays.fill(seen, 0);
        }
        if (now != before) {
            if (Plugins.get(tilts, 1) > 0) {
                // From the last place to the first is one step on, as with the wheel.
                int way = now - before;
                way = Math.abs(way) > 4 ? -way : way;
                springs[now][3] += Math.signum(way) * 260 * strong;
            }
            springs[now][1] += 3.5 * strong;
            before = now;
        }
        double[] at = springs[slot];
        ItemStack stack = p.inventory.main[slot];
        long time = System.nanoTime();
        double passed = (time - seen[slot]) / 1e9;
        ItemStack last = stacks[slot];
        if (passed > 1) {
            // It wasn't on the screen, so there is nothing to follow.
            at[0] = to;
            at[1] = at[2] = at[3] = 0;
            passed = 0;
        } else if (last == null || last.getItem() != stack.getItem()) {
            at[1] += 7 * strong;
        } else if (counts[slot] != stack.count) {
            at[1] += (stack.count > counts[slot] ? 6 : -5) * strong;
        } else if (worn[slot] < stack.getDamage() && stack.isDamageable()) {
            at[1] -= 3 * strong;
        }
        seen[slot] = time;
        stacks[slot] = stack;
        counts[slot] = stack.count;
        worn[slot] = stack.getDamage();
        // Bouncy ones swing past their place a few times, and smooth ones don't.
        double stiff = 420, brake = Plugins.get(moves, 0) > 1 ? 13 : 41;
        for (double left = passed; left > 0; left -= 0.004) {
            double step = Math.min(left, 0.004);
            at[1] += (-stiff * (at[0] - to) - brake * at[1]) * step;
            at[0] += at[1] * step;
            at[3] += (-stiff * at[2] - brake * at[3]) * step;
            at[2] += at[3] * step;
        }
        at[0] = Math.max(-0.6, Math.min(1, at[0]));
        at[2] = Math.max(-45, Math.min(45, at[2]));
        turn(at[0], at[2]);
    }

    private static void turn(double larger, double tilt) {
        if (larger == 0 && tilt == 0) {
            return;
        }
        // It grows upwards, as if it stood on the bar.
        GlStateManager.translate(8, 12, 0);
        GlStateManager.rotate((float) tilt, 0, 0, 1);
        GlStateManager.scale(1 + larger, 1 + larger, 1);
        GlStateManager.translate(-8, -12, 0);
    }
}
