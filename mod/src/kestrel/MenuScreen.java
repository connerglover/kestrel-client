package kestrel;

import net.minecraft.client.gui.screen.Screen;
import org.lwjgl.input.Keyboard;

/** Stands in for the game's own menus. Kestrel draws it and reads its input. */
public final class MenuScreen extends Screen {
    static final int HOME = 1;
    static final int PAUSED = 2;
    static final int DEAD = 3;
    /** One of the game's screens that Kestrel only draws. See `Views`. */
    static final int VIEW = 4;

    final int kind;
    private final long since = System.nanoTime();

    MenuScreen(int kind) {
        this.kind = kind;
    }

    /** The game makes players wait a moment before they respawn, so nobody does it by accident. */
    boolean settled() {
        return System.nanoTime() - since > 1000000000L;
    }

    @Override
    public void init() {
        Keyboard.enableRepeatEvents(true);
    }

    @Override
    public void removed() {
        Keyboard.enableRepeatEvents(false);
        Requests.closed();
    }

    @Override
    public boolean shouldPauseGame() {
        return kind != DEAD;
    }

    @Override
    public void render(int mouseX, int mouseY, float part) {}

    /** The game calls this 20 times a second, which is where it changes screens. */
    @Override
    public void handleInput() {
        Hooks.work();
    }
}
