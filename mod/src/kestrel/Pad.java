package kestrel;

import java.nio.ByteBuffer;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.screen.ingame.HandledScreen;
import net.minecraft.client.option.GameOptions;
import net.minecraft.client.option.KeyBinding;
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
    private static final int NEXT = 1 << 6, PREVIOUS = 1 << 7, CHAT = 1 << 10, VIEW = 1 << 11,
            QUICK = 1 << 13, PAUSE = 1 << 14;
    private static final int[] CROSS = {Keyboard.KEY_UP, Keyboard.KEY_DOWN, Keyboard.KEY_LEFT, Keyboard.KEY_RIGHT};
    /** How long the cross is held before it goes on by itself, and how fast then, in seconds. */
    private static final double WAIT = 0.4, AGAIN = 0.09;

    private static int buttons, actions;
    /** The keys that are down because of the controller. */
    private static int held;
    private static long last;
    private static Screen screen;
    private static double x, y, wheel, again;
    /** Where the pointer was put, to notice when the mouse moves it. */
    private static int atX, atY;
    /** The cross was used last, so A presses what it is on. */
    private static boolean crossed;

    private Pad() {}

    /** With every frame. */
    static void frame(MinecraftClient client) {
        ByteBuffer b = Native.pad();
        long time = System.nanoTime();
        double passed = Math.min(0.1, (time - last) / 1e9);
        last = time;
        if (b == null || !Display.isActive()) {
            let(client, 0);
            // What is still held when the window comes back doesn't count as pressed.
            buttons = actions = -1;
            return;
        }
        int now = b.getInt();
        int does = b.getInt();
        float sideways = b.getFloat(), up = b.getFloat(), right = b.getFloat(), high = b.getFloat();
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
        if (screen != null) {
            let(client, 0);
            menu(client, now, pressed, released, sideways, up, high, passed);
        } else if (client.player != null) {
            if (right != 0 || high != 0) {
                Plugins.turn(client.player, (float) (right * passed / 0.15), (float) (high * passed / 0.15));
            }
            play(client, does, begun);
        }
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
                Reach.set(key, KeyBinding.class, "i", Reach.<Integer>get(key, KeyBinding.class, "i") + 1);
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
            move(client, x + sideways * passed * client.height * 1.3, y + up * passed * client.height * 1.3);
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
