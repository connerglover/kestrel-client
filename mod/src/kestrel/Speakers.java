package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.LinkedHashSet;
import java.util.Set;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.sound.SoundManager;
import net.minecraft.client.sound.SoundSystem;
import org.lwjgl.openal.AL;
import org.lwjgl.openal.ALC10;
import org.lwjgl.openal.OpenALException;

/** Which of the computer's sound devices the game uses. It belongs to the computer, so no profile has it. */
final class Speakers {
    private static final int EVERY = 0x1013; // ALC_ALL_DEVICES_SPECIFIER
    private static final int SOME = 0x1005; // ALC_DEVICE_SPECIFIER

    private Speakers() {}

    private static File file() {
        return new File(MinecraftClient.getInstance().runDirectory, "kestrel places/sound.txt");
    }

    static String wanted() {
        try {
            return new String(Files.readAllBytes(file().toPath()), StandardCharsets.UTF_8).trim();
        } catch (IOException none) {
            return "";
        }
    }

    static void use(MinecraftClient client, String name) throws IOException {
        file().getParentFile().mkdirs();
        Files.write(file().toPath(), name.getBytes(StandardCharsets.UTF_8));
        Reach.<SoundSystem>get(client.getSoundManager(), SoundManager.class, "f").reloadSounds();
    }

    static JsonArray list() {
        String wanted = wanted();
        Set<String> names = new LinkedHashSet<String>();
        if (AL.isCreated()) {
            try {
                // An older error, perhaps of the game's sound thread, is thrown at whoever asks next.
                ALC10.alcGetError(null);
                boolean every = ALC10.alcIsExtensionPresent(null, "ALC_ENUMERATE_ALL_EXT");
                String all = ALC10.alcGetString(null, every ? EVERY : SOME);
                ALC10.alcGetError(AL.getDevice());
                for (String name : all == null ? new String[0] : all.split("\0")) {
                    if (!name.trim().isEmpty()) {
                        names.add(name);
                    }
                }
            } catch (OpenALException left) {
                // One came in between. The list is short until it is read again; that must not stop Sparrow.
            }
        }
        if (!wanted.isEmpty()) {
            names.add(wanted);
        }
        JsonArray list = new JsonArray();
        list.add(one("", "The computer's choice", wanted));
        for (String name : names) {
            list.add(one(name, name.replace("OpenAL Soft on ", ""), wanted));
        }
        return list;
    }

    private static JsonObject one(String id, String name, String wanted) {
        JsonObject one = new JsonObject();
        one.addProperty("id", id);
        one.addProperty("name", name);
        one.addProperty("on", id.equals(wanted));
        return one;
    }
}
