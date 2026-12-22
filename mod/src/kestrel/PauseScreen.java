package kestrel;

import net.minecraft.client.gui.screen.Screen;
import org.lwjgl.input.Keyboard;

/** Stands in for the game's pause menu. Kestrel draws it and reads its input. */
public final class PauseScreen extends Screen {
    @Override
    public void init() {
        Keyboard.enableRepeatEvents(true);
    }

    @Override
    public void removed() {
        Keyboard.enableRepeatEvents(false);
    }

    @Override
    public void render(int mouseX, int mouseY, float part) {}

    /** The game calls this 20 times a second, which is where it changes screens. */
    @Override
    public void handleInput() {
        Hooks.work();
    }
}
