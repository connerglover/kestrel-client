package kestrel;

import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.block.*;
import net.minecraft.block.material.Material;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.screen.ingame.HandledScreen;
import net.minecraft.client.option.GameOptions;
import net.minecraft.client.network.ClientPlayerInteractionManager;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.client.sound.SoundInstance;
import net.minecraft.entity.Entity;
import net.minecraft.entity.passive.HorseBaseEntity;
import net.minecraft.entity.passive.VillagerEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.entity.vehicle.AbstractMinecartEntity;
import net.minecraft.entity.vehicle.BoatEntity;
import net.minecraft.inventory.slot.Slot;
import net.minecraft.item.*;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.math.BlockPos;
import org.lwjgl.input.Keyboard;
import org.lwjgl.input.Mouse;
import org.lwjgl.opengl.Display;

/**
 * Plays with a controller. In a world its buttons press the game's own keys, so a server sees nothing that a keyboard
 * can't do. In menus the left stick moves the pointer and the cross moves between the controls.
 */
final class Pad {
    /** Bits of the buttons and of what they do, as in pad.rs. */
    private static final int A = 1, B = 2, X = 4, Y = 8, UP = 16, DOWN = 32, LEFT = 64, RIGHT = 128, START = 256;
    private static final int LB = 1 << 10, RB = 1 << 11, RT = 1 << 13;
    private static final int NEXT = 1 << 6, PREVIOUS = 1 << 7, CHAT = 1 << 10, VIEW = 1 << 11,
            QUICK = 1 << 13, PAUSE = 1 << 14;
    private static final int[] CROSS = {Keyboard.KEY_UP, Keyboard.KEY_DOWN, Keyboard.KEY_LEFT, Keyboard.KEY_RIGHT};
    /** How long the cross is held before it goes on by itself, and how fast then, in seconds. */
    private static final double WAIT = 0.4, AGAIN = 0.09;

    private static int buttons, actions;
    /** The keys of the game that a button was given, by their names. */
    private static List<String> names = new ArrayList<String>();
    private static final List<Object[]> HINTS = new ArrayList<Object[]>();
    /** The player last used the controller, and not the keyboard or mouse. */
    private static boolean using;
    private static long keyed, moused;
    /** The stick moves the pointer. */
    private static boolean moving, snaps, types;
    /** The keys that are down because of the controller. */
    private static int held;
    private static long last;
    private static Screen screen;
    private static double x, y, wheel, again;
    /** Where the pointer was put, to notice when the mouse moves it. */
    private static int atX, atY;
    /** The cross was used last, so A presses what it is on. */
    private static boolean crossed;

    /** What can be felt, in the order that pad.rs has, and how strongly it was since the last frame. */
    private static final int HURT = 0, DIG = 1, BROKEN = 2, BOOM = 3, THUNDER = 4, DRAW = 5, SHOT = 6, SNAP = 7, MOVED = 8;
    private static final float[] FELT = new float[9];
    private static int hurt, tick;
    private static float dug;
    private static BlockPos digs;
    private static boolean drew;

    private Pad() {}

    private static void feel(int what, double strong) {
        FELT[what] = Math.max(FELT[what], (float) Math.min(1, strong));
    }

    /** The game plays a sound near the player. */
    static void hear(String name, SoundInstance sound, Entity me) {
        if (name.equals("random.explode")) {
            feel(BOOM, 1 - Math.sqrt(me.squaredDistanceTo(sound.getX(), sound.getY(), sound.getZ())) / 40);
        } else if (name.equals("ambient.weather.thunder")) {
            feel(THUNDER, 1);
        } else if (name.equals("random.break") && me.squaredDistanceTo(sound.getX(), sound.getY(), sound.getZ()) < 4) {
            feel(SNAP, 1);
        }
    }

    /** Twenty times a second, what happens to the player and in their hand. */
    private static void sense(MinecraftClient client) {
        PlayerEntity me = client.player;
        if (me == null || me.ticksAlive == tick) {
            return;
        }
        tick = me.ticksAlive;
        if (me.hurtTime > hurt) {
            feel(HURT, 1);
        }
        hurt = me.hurtTime;
        float now = Reach.<Float>get(client.interactionManager, ClientPlayerInteractionManager.class, "e");
        if (now > 0) {
            if (tick % 4 == 0) {
                feel(DIG, 1);
            }
            digs = Reach.get(client.interactionManager, ClientPlayerInteractionManager.class, "c");
        } else if (dug > 0 && digs != null && client.world.isAir(digs)) {
            feel(BROKEN, 1);
        }
        dug = now;
        boolean draws = aiming(me);
        if (draws) {
            if (tick % 2 == 0) {
                feel(DRAW, Math.min(1, (me.getMainHandStack().getMaxUseTime() - me.getItemUseTicks()) / 20.0));
            }
        } else if (drew && me.getMainHandStack() != null && me.getMainHandStack().getItem() instanceof BowItem) {
            feel(SHOT, 1);
        }
        drew = draws;
    }

    private static boolean aiming(PlayerEntity me) {
        return me != null && me.isUsingItem() && me.getMainHandStack() != null && me.getMainHandStack().getItem() instanceof BowItem;
    }

    /** With every frame. */
    static void frame(MinecraftClient client) {
        sense(client);
        others(client);
        HINTS.clear();
        if (using && client.currentScreen == null && client.player != null) {
            world(client, client.player);
        } else if (using && client.currentScreen instanceof HandledScreen) {
            box(client, (HandledScreen) client.currentScreen);
        }
        int flags = (client.currentScreen == null && aiming(client.player) ? 1 : 0) | (client.currentScreen != null ? 2 : 0)
                | (using ? 4 : 0) | (crossed ? 8 : 0);
        ByteBuffer b = Native.pad(flags, FELT, HINTS);
        long time = System.nanoTime();
        double passed = Math.min(0.1, (time - last) / 1e9);
        last = time;
        if (b == null || !Display.isActive()) {
            let(client, 0);
            types = false;
            // What is still held when the window comes back doesn't count as pressed.
            buttons = actions = -1;
            return;
        }
        int state = b.getInt();
        types = (state & 1) != 0;
        int now = b.getInt();
        int does = b.getInt();
        float sideways = b.getFloat(), up = b.getFloat(), right = b.getFloat(), high = b.getFloat(),
                turned = b.getFloat(), raised = b.getFloat();
        List<String> before = names;
        names = new ArrayList<String>();
        for (int i = b.getInt(); i > 0; i--) {
            byte[] name = new byte[b.getInt()];
            b.get(name);
            names.add(new String(name, StandardCharsets.UTF_8));
        }
        using |= now != 0 || does != 0 || sideways != 0 || up != 0 || right != 0 || high != 0;
        int pressed = now & ~buttons, released = buttons & ~now, begun = does & ~actions;
        boolean first = buttons == -1;
        buttons = now;
        actions = does;
        if (first) {
            return;
        }
        if (client.currentScreen != screen) {
            screen = client.currentScreen;
            crossed = false;
            if (screen != null) {
                // The button that opened it doesn't press anything in it.
                pressed = 0;
            }
            Boxes.pretend = false;
        }
        for (String name : before) {
            KeyBinding key = screen == null && names.contains(name) ? null : named(client, name);
            if (key != null) {
                Reach.set(key, KeyBinding.class, "h", false);
            }
        }
        if (screen != null) {
            let(client, 0);
            if (types) {
                // It types on the keyboard on the screen instead.
                return;
            }
            snaps = (state & 2) != 0;
            menu(client, now, pressed, released, sideways, up, high, passed);
        } else if (client.player != null) {
            if (right != 0 || high != 0 || turned != 0 || raised != 0) {
                Plugins.turn(client.player, (float) ((right * passed + turned) / 0.15), (float) ((high * passed + raised) / 0.15));
            }
            play(client, does, begun);
            for (String name : names) {
                if (!before.contains(name)) {
                    tap(client, name);
                }
            }
        }
    }

    private static KeyBinding named(MinecraftClient client, String name) {
        for (KeyBinding key : client.options.allKeys) {
            if (key.getTranslationKey().equals(name)) {
                return key;
            }
        }
        return null;
    }

    private static void tap(MinecraftClient client, String name) {
        KeyBinding key = named(client, name);
        if (key == null) {
            return;
        }
        // The game notices these two only when they are typed.
        if (key == client.options.screenshotKey) {
            client.inGameHud.getChatHud().addMessage(net.minecraft.client.util.ScreenshotUtils.saveScreenshot(
                    client.runDirectory, client.width, client.height, client.getFramebuffer()));
        } else if (key == client.options.fullscreenKey) {
            client.toggleFullscreen();
        } else {
            press(key);
        }
    }

    private static void press(KeyBinding key) {
        Reach.set(key, KeyBinding.class, "h", true);
        Reach.set(key, KeyBinding.class, "i", Reach.<Integer>get(key, KeyBinding.class, "i") + 1);
    }

    /** Notice the keyboard and the mouse, but not the pointer that the controller moves. */
    private static void others(MinecraftClient client) {
        long key = Keyboard.getEventNanoseconds(), mouse = Mouse.getEventNanoseconds();
        boolean far = client.currentScreen == null || Math.abs(Mouse.getX() - atX) + Math.abs(Mouse.getY() - atY) > 2;
        if (key != keyed || mouse != moused && (far || Mouse.getEventButton() >= 0 || Mouse.getEventDWheel() != 0)) {
            using = false;
        }
        keyed = key;
        moused = mouse;
    }

    /** Whether something of the controller's is above the open screen. */
    static boolean shows() {
        return types || !HINTS.isEmpty();
    }

    private static void hint(int what, String does) {
        HINTS.add(new Object[] {what, does});
    }

    /** What the buttons do in the world right now. The numbers are those of pads.rs. */
    private static void world(MinecraftClient client, PlayerEntity me) {
        boolean flies = me.abilities.flying;
        ItemStack hand = me.getMainHandStack();
        BlockHitResult at = client.result;
        boolean ghost = me.isSpectator();
        if (at != null && at.type != BlockHitResult.Type.MISS && !ghost) {
            hint(2, at.type == BlockHitResult.Type.ENTITY ? "Attack" : "Break");
        }
        String use = ghost ? null : use(client, me, hand, at);
        if (use != null) {
            hint(3, use);
        }
        if (!ghost) {
            hint(7, "Previous item");
            hint(6, "Next item");
            hint(4, "Inventory");
            if (hand != null) {
                hint(5, "Drop item");
            }
        }
        hint(0, flies ? "Up" : me.isTouchingWater() ? "Swim up" : "Jump");
        hint(1, me.vehicle != null ? "Get off" : flies ? "Down" : "Sneak");
    }

    private static String use(MinecraftClient client, PlayerEntity me, ItemStack hand, BlockHitResult at) {
        if (at != null && at.type == BlockHitResult.Type.ENTITY) {
            if (at.entity instanceof VillagerEntity) {
                return "Trade";
            }
            if (at.entity instanceof HorseBaseEntity || at.entity instanceof BoatEntity
                    || at.entity instanceof AbstractMinecartEntity) {
                return "Ride";
            }
        }
        boolean block = at != null && at.type == BlockHitResult.Type.BLOCK;
        if (block && (!me.isSneaking() || hand == null)) {
            Block is = client.world.getBlockState(at.getBlockPos()).getBlock();
            if (is instanceof ChestBlock || is instanceof EnderChestBlock || is instanceof FurnaceBlock
                    || is instanceof CraftingTableBlock || is instanceof AnvilBlock || is instanceof EnchantingTableBlock
                    || is instanceof BrewingStandBlock || is instanceof DispenserBlock || is instanceof HopperBlock
                    || is instanceof BeaconBlock || is instanceof FenceGateBlock
                    || (is instanceof DoorBlock || is instanceof TrapdoorBlock) && is.getMaterial() != Material.IRON) {
                return "Open";
            }
            if (is instanceof AbstractButtonBlock || is instanceof LeverBlock) {
                return "Press";
            }
            if (is instanceof BedBlock) {
                return "Sleep";
            }
        }
        if (hand == null) {
            return null;
        }
        Item item = hand.getItem();
        if (item instanceof BlockItem) {
            return block ? "Place" : null;
        }
        if (item instanceof FoodItem) {
            return me.canConsume(Reach.<Boolean>get(item, FoodItem.class, "k")) ? "Eat" : null;
        }
        if (item instanceof PotionItem) {
            return PotionItem.isThrowable(hand.getData()) ? "Throw" : "Drink";
        }
        return item instanceof BowItem ? "Draw" : item instanceof SwordItem ? "Block hits"
                : item instanceof FishingRodItem ? "Cast" : item instanceof ToolItem || item.getClass() == Item.class ? null : "Use";
    }

    /** What the buttons do with the slot at the pointer. */
    private static void box(MinecraftClient client, HandledScreen screen) {
        Slot slot = Reach.get(screen, HandledScreen.class, "u");
        boolean carries = client.player.inventory.getCursorStack() != null, full = slot != null && slot.hasStack();
        if (carries && slot != null) {
            hint(100, "Put down");
            hint(102, "Put one");
        } else if (full) {
            hint(100, "Take");
            hint(102, "Half");
        }
        if (full && !carries) {
            hint(103, "Move over");
            hint(113, "Drop");
        }
        if (Boxes.sorts(client, screen)) {
            hint(110, "Sort");
            hint(111, "Take all");
        }
        hint(101, "Close");
    }

    private static KeyBinding key(GameOptions o, int action) {
        KeyBinding[] all = {o.jumpKey, o.sneakKey, o.attackKey, o.useKey, o.inventoryKey, o.dropKey, null, null, o.sprintKey,
            o.playerListKey, null, null, o.pickItemKey, null, null, null, o.forwardKey, o.leftKey, o.backKey, o.rightKey};
        return action < all.length ? all[action] : null;
    }

    /** Hold these keys, and let go of the ones that only the controller held. */
    private static void let(MinecraftClient client, int keys) {
        for (int i = 0, all = held | keys; all >>> i != 0; i++) {
            KeyBinding key = (all >>> i & 1) == 0 ? null : key(client.options, i);
            if (key != null) {
                Reach.set(key, KeyBinding.class, "h", (keys >>> i & 1) != 0);
            }
        }
        held = keys;
    }

    private static void play(MinecraftClient client, int does, int begun) {
        let(client, does);
        for (int i = 0; begun >>> i != 0; i++) {
            KeyBinding key = (begun >>> i & 1) == 0 ? null : key(client.options, i);
            if (key != null) {
                press(key);
            }
        }
        if ((begun & (NEXT | PREVIOUS)) != 0) {
            int way = (begun & NEXT) != 0 ? 1 : 8;
            client.player.inventory.selectedSlot = (client.player.inventory.selectedSlot + way) % 9;
        }
        if ((begun & VIEW) != 0) {
            client.options.perspective = (client.options.perspective + 1) % 3;
        }
        if ((begun & CHAT) != 0) {
            client.setScreen(new net.minecraft.client.gui.screen.ChatScreen());
        } else if ((begun & QUICK) != 0) {
            client.setScreen(new MenuScreen(MenuScreen.QUICK));
        } else if ((begun & PAUSE) != 0) {
            client.openGameMenuScreen();
        }
    }

    private static void menu(MinecraftClient client, int now, int pressed, int released, float sideways, float up,
            float scroll, double passed) {
        if (Mouse.getX() != atX || Mouse.getY() != atY) {
            crossed &= Math.abs(Mouse.getX() - atX) + Math.abs(Mouse.getY() - atY) < 3;
            x = atX = Mouse.getX();
            y = atY = Mouse.getY();
        }
        if (sideways != 0 || up != 0) {
            crossed = false;
            moving = true;
            move(client, x + sideways * passed * client.height * 1.3, y + up * passed * client.height * 1.3);
        } else if (moving) {
            moving = false;
            int[] slot = snaps && screen instanceof HandledScreen ? Views.near(atX, client.height - 1 - atY) : null;
            if (slot != null) {
                move(client, slot[0], client.height - 1 - slot[1]);
            }
        }
        wheel += scroll * passed / 12;
        if (Math.abs(wheel) >= 1) {
            int steps = (int) wheel;
            wheel -= steps;
            if (Views.owns(screen) || screen instanceof MenuScreen) {
                Hooks.mouse(client, atX, client.height - 1 - atY, -1, false, steps * 120);
            }
        }
        cross(client, now, pressed, passed);
        if (screen instanceof HandledScreen && Views.owns(screen)) {
            HandledScreen box = (HandledScreen) screen;
            if ((pressed & (LB | RB)) != 0 && Boxes.sorts(client, box)) {
                Boxes.press(client, box, (pressed & LB) != 0 ? "sort" : "all", 0);
            } else if ((pressed & RT) != 0 && client.player.inventory.getCursorStack() == null) {
                Boxes.key(client, box, client.options.dropKey.getCode());
            }
        }
        int down = pressed & (A | X | Y);
        if ((down & A) != 0 && crossed && !(screen instanceof HandledScreen)) {
            type(client, Keyboard.KEY_RETURN, '\r');
        } else if (down != 0) {
            // Y moves a whole stack to the other side, like Shift and a click.
            Boxes.pretend = (down & Y) != 0;
            click(client, (down & X) != 0 ? 1 : 0, true);
        }
        if ((released & (A | X | Y)) != 0) {
            click(client, (released & X) != 0 ? 1 : 0, false);
            Boxes.pretend = false;
        }
        if ((pressed & (B | START)) != 0) {
            type(client, Keyboard.KEY_ESCAPE, (char) 27);
        }
    }

    private static void cross(MinecraftClient client, int now, int pressed, double passed) {
        if ((now & (UP | DOWN | LEFT | RIGHT)) == 0) {
            return;
        }
        again -= passed;
        boolean fresh = (pressed & (UP | DOWN | LEFT | RIGHT)) != 0;
        if (!fresh && again > 0) {
            return;
        }
        again = fresh ? WAIT : AGAIN;
        for (int i = 0; i < 4; i++) {
            if ((now & UP << i) == 0) {
                continue;
            }
            crossed = true;
            feel(MOVED, 1);
            if (!(screen instanceof HandledScreen)) {
                type(client, CROSS[i], (char) 0);
                continue;
            }
            int[] slot = Views.next(atX, client.height - 1 - atY, i == 2 ? -1 : i == 3 ? 1 : 0, i == 0 ? -1 : i == 1 ? 1 : 0);
            if (slot != null) {
                move(client, slot[0], client.height - 1 - slot[1]);
            }
        }
    }

    private static void move(MinecraftClient client, double toX, double toY) {
        x = Math.max(0, Math.min(client.width - 1, toX));
        y = Math.max(0, Math.min(client.height - 1, toY));
        atX = (int) x;
        atY = (int) y;
        Mouse.setCursorPosition(atX, atY);
        if (Views.owns(screen) || screen instanceof MenuScreen) {
            Hooks.mouse(client, atX, client.height - 1 - atY, -1, false, 0);
        }
    }

    private static void click(MinecraftClient client, int button, boolean down) {
        if (Views.owns(screen) || screen instanceof MenuScreen) {
            Hooks.mouse(client, atX, client.height - 1 - atY, button, down, 0);
            return;
        }
        // One of the game's own screens, which count in their own pixels.
        Class<?>[] three = {int.class, int.class, int.class};
        int left = atX * screen.width / client.width;
        int top = screen.height - atY * screen.height / client.height - 1;
        Reach.call(screen, Screen.class, down ? "a" : "b", three, left, top, button);
    }

    private static void type(MinecraftClient client, int code, char letter) {
        if (Views.owns(screen) || screen instanceof MenuScreen) {
            Hooks.key(client, code, letter, false, false);
        } else {
            Reach.call(screen, Screen.class, "a", new Class<?>[] {char.class, int.class}, letter, code);
        }
    }
}
