package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.JsonPrimitive;
import java.awt.Graphics2D;
import java.awt.RenderingHints;
import java.awt.image.BufferedImage;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.io.Reader;
import java.nio.ByteBuffer;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Random;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.ThreadFactory;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;
import javax.imageio.ImageIO;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.ConnectScreen;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.screen.TitleScreen;
import net.minecraft.client.network.ServerInfo;
import net.minecraft.client.option.ServerList;
import net.minecraft.client.option.GameOptions;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.client.resource.ResourcePackLoader;
import net.minecraft.client.resource.language.LanguageDefinition;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.server.integrated.IntegratedServer;
import net.minecraft.world.Difficulty;
import net.minecraft.world.level.LevelGeneratorType;
import net.minecraft.world.level.LevelInfo;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.Display;
import org.lwjgl.opengl.GL11;

/** Carries out what the menu asks for, on the game's thread and with the game's own calls. */
final class Requests {
    static final String PICTURE = "kestrel.jpg";
    private static final ExecutorService AWAY = Executors.newFixedThreadPool(4, new ThreadFactory() {
        @Override
        public Thread newThread(Runnable work) {
            Thread thread = new Thread(work, "Kestrel files");
            thread.setDaemon(true);
            return thread;
        }
    });

    private static final List<JsonArray> WAITING = new ArrayList<JsonArray>();
    /** The key binding that takes the next key. */
    static KeyBinding listening;
    /** When to load pictures and texts again after a change that needs it. */
    private static long reload;
    private static boolean unsaved;
    /** Game rules for a new world, once it exists. */
    private static String rules = "";
    /** The name of the world that is opening. */
    static String loading = "";
    private static Runnable start;
    private static long checked;
    /** The world the player just left. The game saves it on another thread. */
    private static Thread closing;
    private static long since;

    private Requests() {}

    static void away(Runnable work) {
        AWAY.execute(work);
    }

    static void leaving(IntegratedServer server) {
        // The server says it has stopped before its last save, so only the end of its thread counts.
        closing = server == null ? null : Reach.<Thread>get(server, net.minecraft.server.MinecraftServer.class, "aa");
        since = System.currentTimeMillis();
    }

    /** Whether the last world is still being saved. Gives up after a while, in case it never ends. */
    static boolean saving() {
        if (closing != null && (!closing.isAlive() || System.currentTimeMillis() - since > 20000)) {
            closing = null;
        }
        return closing != null;
    }

    static void add(String text) {
        for (JsonElement one : new JsonParser().parse(text).getAsJsonArray()) {
            JsonArray ask = one.getAsJsonArray();
            if (ask.get(0).getAsString().equals("home_sound")) {
                // Sounds can't wait for the next of the game's steps.
                Sounds.play(ask.get(1).getAsString());
            } else {
                WAITING.add(ask);
            }
        }
    }

    /** The launcher may have picked a world to open first. */
    static void first() {
        String launch = System.getenv("KESTREL_LAUNCH");
        if (launch == null) {
            return;
        }
        try (Reader details = new InputStreamReader(new FileInputStream(launch), "UTF-8")) {
            JsonElement world = new JsonParser().parse(details).getAsJsonObject().get("world");
            if (world != null && world.isJsonPrimitive()) {
                open(world.getAsString());
            }
        } catch (Exception problem) {
            Hooks.say("Could not read which world to open. " + problem);
        }
    }

    /** Runs 20 times a second while a menu is open. */
    static void work(MinecraftClient client) {
        List<JsonArray> all = new ArrayList<JsonArray>(WAITING);
        WAITING.clear();
        for (JsonArray one : all) {
            String name = one.get(0).getAsString();
            boolean waits = name.startsWith("world_") || name.equals("account") || name.equals("replay_watch")
                    || name.equals("replay_moment") || name.equals("practice_start");
            if (waits && (client.world != null || saving())) {
                WAITING.add(one);
                continue;
            }
            try {
                run(client, name, one);
            } catch (Exception problem) {
                Hooks.say("Could not do " + name + ". " + problem);
                News.say("That didn't work. The game's log says why.");
            }
        }
        if (start != null) {
            Runnable now = start;
            start = null;
            now.run();
            return;
        }
        if (client.world == null) {
            News.PINGER.tick();
        } else {
            Records.tick(client);
        }
        long now = System.currentTimeMillis();
        if (now - checked > 1000 || News.stale) {
            checked = now;
            if (News.stale && !saving()) {
                News.stale = false;
                if (client.world == null) {
                    News.worlds(client);
                }
            }
            if (client.world == null) {
                News.servers();
            }
        }
        if (reload != 0 && now > reload) {
            reload(client);
        }
    }

    private static void reload(MinecraftClient client) {
        reload = 0;
        client.reloadResources();
        unicode(client);
    }

    private static void unicode(MinecraftClient client) {
        boolean unicode = client.getLanguageManager().forcesUnicodeFont() || client.options.forcesUnicodeFont;
        client.textRenderer.setUnicode(unicode);
        News.keys(client);
        News.languages(client);
        client.options.save();
    }

    /** The menu went away. Finish what was put off. */
    static void closed() {
        listening = null;
        MinecraftClient client = MinecraftClient.getInstance();
        if (unsaved) {
            unsaved = false;
            client.options.save();
        }
        if (reload != 0) {
            reload(client);
        }
    }

    private static void later() {
        reload = System.currentTimeMillis() + 1200;
    }

    private static void run(MinecraftClient client, String name, JsonArray args) throws Exception {
        String first = args.size() > 1 ? args.get(1).getAsString() : "";
        if (name.equals("option")) {
            option(client, first, args.get(2));
            unsaved = true;
        } else if (name.equals("exit")) {
            client.scheduleStop();
        } else if (name.equals("copy")) {
            Screen.setClipboard(first);
            if (!args.get(2).getAsString().isEmpty()) {
                News.say(args.get(2).getAsString());
            }
        } else if (name.equals("paste")) {
            Native.begin().putInt(4);
            Native.text(Screen.getClipboard());
            Native.input();
        } else if (name.equals("art")) {
            Parts.want(first);
            Parts.sendWanted(client);
        } else if (name.equals("place_star")) {
            Homes.turn(first);
            if (first.startsWith("server:")) {
                News.servers();
            } else {
                News.worlds(client);
            }
        } else if (name.startsWith("world_") || name.startsWith("trash_")) {
            world(client, name, first, args);
        } else if (name.startsWith("server")) {
            server(client, name, first, args);
        } else if (name.startsWith("key")) {
            key(client, name, first, args);
        } else if (name.startsWith("pack")) {
            pack(client, name, first, args);
        } else if (name.equals("sound_use")) {
            Speakers.use(client, first);
            News.languages(client);
        } else if (name.equals("language_use")) {
            for (LanguageDefinition language : client.getLanguageManager().getAllLanguages()) {
                if (language.getCode().equals(first)) {
                    client.getLanguageManager().setLanguage(language);
                    client.options.language = first;
                    News.languages(client);
                    // The game loaded every picture and sound again for this.
                    client.getLanguageManager().reload(client.getResourceManager());
                    unicode(client);
                }
            }
        } else if (name.equals("dropped")) {
            // Someone dropped a file on the window, and Kestrel put it where it belongs.
            if (first.equals("packs")) {
                News.packs(client);
            } else {
                News.stale = true;
            }
        } else if (name.equals("replays")) {
            // From the plugin: own worlds, servers and how many to keep.
            Tape.worlds = args.get(1).getAsBoolean();
            Tape.servers = args.get(2).getAsBoolean();
            Tape.keep = args.get(3).getAsInt();
        } else if (name.startsWith("replay_")) {
            Replay.run(client, name, args);
        } else if (name.equals("replays_folder")) {
            Tape.folder().mkdirs();
            open(Tape.folder());
        } else if (name.equals("shots_folder")) {
            open(new File(client.runDirectory, "screenshots"));
        } else if (name.equals("chat_picture")) {
            List<String> lines = new ArrayList<String>();
            for (int i = 1; i < args.size(); i++) {
                lines.add(args.get(i).getAsString());
            }
            Talk.picture(client, lines);
        } else if (name.equals("shot_copy")) {
            copyPicture(client, new File(first));
        } else if (name.startsWith("profile_")) {
            profile(client, name, args);
        } else if (name.startsWith("view_")) {
            Views.run(client, name, args);
        } else if (name.startsWith("maker_")) {
            Maker.run(name, args);
        } else if (name.equals("home_play")) {
            JsonArray to = new JsonArray();
            to.add(new com.google.gson.JsonPrimitive(first.startsWith("world:") ? "world_play" : "server_join"));
            to.add(new com.google.gson.JsonPrimitive(first.substring(first.indexOf(':') + 1)));
            WAITING.add(to);
        } else if (name.equals("account")) {
            Skin.become(client, first, args.get(2).getAsString(), args.get(3).getAsString());
        } else if (name.startsWith("skin_")) {
            Skin.ask(client, name, first);
        } else if (name.startsWith("home_")) {
            Stage.ask(client, name, args);
        } else if (name.startsWith("practice_")) {
            Practice.ask(client, name, args);
        } else if (name.equals("progress_check")) {
            Records.check(client);
        } else if (name.equals("here_delete")) {
            // It moves to the deleted worlds once it is saved, or goes for good.
            if (client.isIntegratedServerRunning() && client.getServer().getLevelName() != null) {
                JsonArray then = new JsonArray();
                then.add(new com.google.gson.JsonPrimitive(first.equals("true") ? "world_erase" : "world_delete"));
                then.add(new com.google.gson.JsonPrimitive(client.getServer().getLevelName()));
                WAITING.add(then);
                Hooks.leave();
            }
        } else if (name.startsWith("here_")) {
            here(client, name, first, args);
        }
    }

    /** Put a picture where other programs can paste it from. */
    private static void copyPicture(final MinecraftClient client, final File file) {
        copyPicture(client, file, null);
    }

    /** One of a file or one that is ready. */
    static void copyPicture(final MinecraftClient client, final File file, final BufferedImage ready) {
        away(new Runnable() {
            @Override
            public void run() {
                String said;
                try {
                    BufferedImage from = ready != null ? ready : ImageIO.read(file);
                    // Without transparency, which some programs show as black.
                    final BufferedImage to = new BufferedImage(from.getWidth(), from.getHeight(), BufferedImage.TYPE_INT_RGB);
                    Graphics2D g = to.createGraphics();
                    g.drawImage(from, 0, 0, null);
                    g.dispose();
                    clipboard(to);
                    said = "The picture is copied.";
                } catch (Exception problem) {
                    Hooks.say("Could not copy a picture. " + problem);
                    said = "The picture couldn't be copied. Try again.";
                }
                final String done = said;
                client.submit(new Runnable() {
                    @Override
                    public void run() {
                        News.say(done);
                    }
                });
            }
        });
    }

    private static void clipboard(final BufferedImage picture) {
        java.awt.Toolkit.getDefaultToolkit().getSystemClipboard().setContents(new java.awt.datatransfer.Transferable() {
            @Override
            public java.awt.datatransfer.DataFlavor[] getTransferDataFlavors() {
                return new java.awt.datatransfer.DataFlavor[] {java.awt.datatransfer.DataFlavor.imageFlavor};
            }

            @Override
            public boolean isDataFlavorSupported(java.awt.datatransfer.DataFlavor kind) {
                return java.awt.datatransfer.DataFlavor.imageFlavor.equals(kind);
            }

            @Override
            public Object getTransferData(java.awt.datatransfer.DataFlavor kind) {
                return picture;
            }
        }, null);
    }

    // ---------- Profiles ----------

    /** Change to a profile while no menu is open to finish what takes longer. */
    static void use(MinecraftClient client, double id) {
        JsonArray args = new JsonArray();
        args.add(new com.google.gson.JsonPrimitive("profile_use"));
        args.add(new com.google.gson.JsonPrimitive(id));
        profile(client, "profile_use", args);
        if (reload != 0) {
            reload(client);
        }
    }

    /** Kestrel exchanges the options file in between, so the game has to read it again. */
    private static void profile(MinecraftClient client, String name, JsonArray args) {
        GameOptions o = client.options;
        o.save();
        unsaved = false;
        com.google.gson.JsonObject ask = new com.google.gson.JsonObject();
        ask.add("profile_do", args);
        boolean full = o.fullscreen;
        boolean anaglyph = o.anaglyph3d;
        int mip = o.mipmapLevels;
        List<String> packs = new ArrayList<String>(o.resourcePacks);
        if (Native.tell(ask.toString()) == 0) {
            return;
        }
        listening = null;
        o.load();
        // The rest is what the game does as someone changes these by hand.
        if (o.fullscreen != full) {
            client.toggleFullscreen();
        }
        Display.setVSyncEnabled(o.vsync);
        for (net.minecraft.client.sound.SoundCategory sound : News.SOUNDS.values()) {
            o.setSoundVolume(sound, o.getSoundVolume(sound));
        }
        // Setting any of these arranges the chat again.
        o.setValue(GameOptions.Option.CHAT_WIDTH, o.chatWidth);
        client.textRenderer.setUnicode(o.forcesUnicodeFont || client.getLanguageManager().forcesUnicodeFont());
        client.worldRenderer.reload();
        o.onPlayerModelPartChange();
        KeyBinding.updateKeysByCode();
        if (!packs.equals(o.resourcePacks)) {
            use(client);
        }
        if (o.mipmapLevels != mip) {
            client.getSpriteAtlasTexture().setMaxTextureSize(o.mipmapLevels);
        }
        if (!packs.equals(o.resourcePacks) || o.mipmapLevels != mip || o.anaglyph3d != anaglyph) {
            reload = 1;
        }
        o.save();
        News.options(client);
        News.keys(client);
        News.packs(client);
    }

    /** Select the packs that the options name, like the game does as it starts. */
    private static void use(MinecraftClient client) {
        ResourcePackLoader loader = client.getResourcePackLoader();
        loader.initResourcePacks();
        List<ResourcePackLoader.Entry> used = new ArrayList<ResourcePackLoader.Entry>();
        for (String name : client.options.resourcePacks) {
            for (ResourcePackLoader.Entry entry : loader.getAvailableResourcePacks()) {
                if (entry.getName().equals(name) && (entry.getFormat() == 1
                        || client.options.incompatibleResourcePacks.contains(name))) {
                    used.add(entry);
                }
            }
        }
        loader.setSelectedResourcePacks(used);
    }

    // ---------- Options ----------

    private static int place(String word, String... all) {
        for (int i = 0; i < all.length; i++) {
            if (all[i].equals(word)) {
                return i;
            }
        }
        return 0;
    }

    private static void option(MinecraftClient client, String id, JsonElement to) {
        GameOptions o = client.options;
        boolean on = to.getAsString().equals("true");
        float number = to.getAsJsonPrimitive().isNumber() ? to.getAsFloat() : 0;
        String word = to.getAsString();
        if (News.SOUNDS.containsKey(id)) {
            o.setSoundVolume(News.SOUNDS.get(id), number / 100);
        } else if (News.SKIN.containsKey(id)) {
            o.setPlayerModelPart(News.SKIN.get(id), on);
        } else if (id.equals("fullscreen")) {
            if (o.fullscreen != on) {
                client.toggleFullscreen();
            }
        } else if (id.equals("vsync")) {
            o.vsync = on;
            Display.setVSyncEnabled(on);
        } else if (id.equals("invert")) {
            o.invertYMouse = on;
        } else if (id.equals("sensitivity")) {
            o.sensitivity = number / 2;
        } else if (id.equals("fov")) {
            o.fov = number;
        } else if (id.equals("max_fps")) {
            o.setValue(GameOptions.Option.MAX_FPS, number);
        } else if (id.equals("view")) {
            o.setValue(GameOptions.Option.RENDER_DISTANCE, number);
        } else if (id.equals("gui")) {
            o.guiScale = place(word, "Auto", "Small", "Normal", "Large");
        } else if (id.equals("mc_particles")) {
            o.particle = place(word, "All", "Fewer", "Minimal");
        } else if (id.equals("mip")) {
            if (o.mipmapLevels == Math.round(number)) {
                return;
            }
            // The game loads its pictures again for this, so wait for the last value.
            o.mipmapLevels = Math.round(number);
            client.getSpriteAtlasTexture().setMaxTextureSize(o.mipmapLevels);
            later();
        } else if (id.equals("alt_blocks")) {
            if (o.alternativeBlocks != on) {
                o.setValue(GameOptions.Option.BLOCK_ALTERNATIVES, on ? 1 : 0);
            }
        } else if (id.equals("graphics")) {
            if (o.fancyGraphics != word.equals("Fancy")) {
                o.fancyGraphics = !o.fancyGraphics;
                client.worldRenderer.reload();
            }
        } else if (id.equals("smooth")) {
            int smooth = place(word, "Off", "Some", "Full");
            if (o.ao != smooth) {
                o.ao = smooth;
                client.worldRenderer.reload();
            }
        } else if (id.equals("bright")) {
            o.gamma = number / 100;
        } else if (id.equals("old_clouds")) {
            o.cloudMode = place(word, "Off", "Fast", "Fancy");
        } else if (id.equals("entity_shadows")) {
            o.entityShadows = on;
        } else if (id.equals("mc_fog")) {
            World.fog = on;
        } else if (id.equals("mc_clear_water")) {
            World.clearWater = on;
        } else if (id.equals("mc_sky")) {
            World.sky = on;
        } else if (id.equals("mc_weather")) {
            World.weather = on;
        } else if (id.equals("mc_vignette")) {
            World.vignette = on;
        } else if (id.equals("mc_moves")) {
            World.moving = on;
        } else if (id.equals("mc_layers")) {
            Layers.on = on;
        } else if (id.equals("mc_connected")) {
            if (Connect.on != on) {
                Connect.on = on;
                client.worldRenderer.reload();
            }
        } else if (id.equals("mc_leaves")) {
            if (Fixes.leaves != on) {
                Fixes.leaves = on;
                client.worldRenderer.reload();
            }
        } else if (id.equals("chat_show")) {
            o.chatVisibilityType = PlayerEntity.ChatVisibilityType.getById(place(word, "All", "Commands only", "Hidden"));
            o.onPlayerModelPartChange();
        } else if (id.equals("chat_scale")) {
            o.setValue(GameOptions.Option.CHAT_SCALE, number / 100);
        } else if (id.equals("chat_opacity")) {
            o.setValue(GameOptions.Option.CHAT_OPACITY, (number - 10) / 90);
        } else if (id.equals("chat_width")) {
            o.setValue(GameOptions.Option.CHAT_WIDTH, (number - 40) / 280);
        } else if (id.equals("chat_closed")) {
            o.setValue(GameOptions.Option.CHAT_HEIGHT_UNFOCUSED, (number - 20) / 160);
        } else if (id.equals("chat_open")) {
            o.setValue(GameOptions.Option.CHAT_HEIGHT_FOCUSED, (number - 20) / 160);
        } else if (id.equals("chat_colors")) {
            o.chatColor = on;
            o.onPlayerModelPartChange();
        } else if (id.equals("chat_links")) {
            o.chatLink = on;
        } else if (id.equals("chat_ask")) {
            o.chatLinkPrompt = on;
        } else if (id.equals("debug_less")) {
            o.reducedDebugInfo = on;
        } else if (id.equals("unicode")) {
            o.forcesUnicodeFont = on;
            client.textRenderer.setUnicode(on || client.getLanguageManager().forcesUnicodeFont());
        } else if (id.equals("touch")) {
            o.touchscreen = on;
        }
    }

    private static void key(MinecraftClient client, String name, String id, JsonArray args) {
        GameOptions options = client.options;
        for (KeyBinding key : options.allKeys) {
            if (!News.shown(key)) {
                continue;
            }
            if (name.equals("keys_reset") || (name.equals("key_reset") && key.getTranslationKey().equals(id))) {
                options.setKeyBindingCode(key, key.getDefaultCode());
            } else if (name.equals("key_put") && key.getTranslationKey().equals(id)) {
                options.setKeyBindingCode(key, (int) Double.parseDouble(args.get(2).getAsString()));
            } else if (name.equals("key_listen") && key.getTranslationKey().equals(id)) {
                listening = key;
                News.next.addProperty("listening", id);
            }
        }
        KeyBinding.updateKeysByCode();
        News.keys(client);
        if (name.equals("keys_reset")) {
            News.say("The keys are back to how they came.");
        }
    }

    /** The key or mouse button that a binding was waiting for. Mouse buttons count up from -100. */
    static void heard(MinecraftClient client, int code) {
        KeyBinding key = listening;
        listening = null;
        News.next.addProperty("listening", "");
        if (code != org.lwjgl.input.Keyboard.KEY_ESCAPE) {
            client.options.setKeyBindingCode(key, code == org.lwjgl.input.Keyboard.KEY_DELETE ? 0 : code);
            KeyBinding.updateKeysByCode();
        }
        News.keys(client);
    }

    // ---------- Worlds ----------

    /** Open a world, as if the player had chosen it in the menu. */
    static void open(String world) {
        JsonArray ask = new JsonArray();
        ask.add(new JsonPrimitive("world_play"));
        ask.add(new JsonPrimitive(world));
        WAITING.add(ask);
    }

    /** Delete what Kestrel itself has unpacked. */
    static void clear(File part) {
        File[] all = part.listFiles();
        for (int i = 0; all != null && i < all.length; i++) {
            clear(all[i]);
        }
        part.delete();
    }

    static void open(File folder) throws IOException {
        folder.mkdirs();
        java.awt.Desktop.getDesktop().open(folder);
    }

    /** A folder name that no world uses yet. */
    static String free(File in, String name) {
        String clean = name.trim().replaceAll("[^\\p{L}\\p{N} ()_-]", "_").trim();
        if (clean.isEmpty() || clean.matches("(?i)con|prn|aux|nul|com[0-9]|lpt[0-9]")) {
            clean = "World" + clean;
        }
        String free = clean;
        for (int i = 2; new File(in, free).exists(); i++) {
            free = clean + " (" + i + ")";
        }
        return free;
    }

    /** Only ever a world directly inside `in`. */
    private static File inside(File in, String id) throws IOException {
        File file = new File(in, id);
        if (id.isEmpty() || !file.getCanonicalFile().getParentFile().equals(in.getCanonicalFile())
                || !file.isDirectory()) {
            throw new IOException("There is no world called " + id);
        }
        return file;
    }

    private static void copy(File from, File to) throws IOException {
        if (from.isDirectory()) {
            to.mkdirs();
            for (File each : from.listFiles()) {
                copy(each, new File(to, each.getName()));
            }
        } else if (!from.getName().equals("session.lock")) {
            java.nio.file.Files.copy(from.toPath(), to.toPath());
        }
    }

    private static void pack(File from, String name, ZipOutputStream to) throws IOException {
        if (from.isDirectory()) {
            for (File each : from.listFiles()) {
                pack(each, name + "/" + each.getName(), to);
            }
            return;
        }
        to.putNextEntry(new ZipEntry(name));
        InputStream in = new FileInputStream(from);
        try {
            byte[] some = new byte[1 << 16];
            for (int n = in.read(some); n > 0; n = in.read(some)) {
                to.write(some, 0, n);
            }
        } finally {
            in.close();
        }
        to.closeEntry();
    }

    /** Files take a while, so work on them elsewhere and report back. */
    private static void files(final MinecraftClient client, final java.util.concurrent.Callable<String> work) {
        away(new Runnable() {
            @Override
            public void run() {
                String said;
                try {
                    said = work.call();
                } catch (Exception problem) {
                    Hooks.say("Could not finish with a world's files. " + problem);
                    said = "That didn't work. Check that the disk has space.";
                }
                final String done = said;
                client.submit(new Runnable() {
                    @Override
                    public void run() {
                        if (!done.isEmpty()) {
                            News.say(done);
                        }
                        News.stale = true;
                    }
                });
            }
        });
    }

    private static final java.util.Set<String> GOING =
            java.util.Collections.synchronizedSet(new java.util.HashSet<String>());

    /** Remove a deleted world for good. `title` is for saying so, and null says nothing. */
    static void erase(final File world, final String title) {
        if (!GOING.add(world.getPath())) {
            return;
        }
        files(MinecraftClient.getInstance(), new java.util.concurrent.Callable<String>() {
            @Override
            public String call() throws Exception {
                try {
                    Homes.erase(world);
                } finally {
                    GOING.remove(world.getPath());
                }
                return title == null ? "" : title + " is gone for good.";
            }
        });
    }

    private static long seed(String text) {
        if (text.trim().isEmpty()) {
            return new Random().nextLong();
        }
        try {
            long number = Long.parseLong(text.trim());
            return number == 0 ? new Random().nextLong() : number;
        } catch (NumberFormatException words) {
            return text.trim().hashCode();
        }
    }

    private static void play(final MinecraftClient client, final String folder, final String name, final LevelInfo info) {
        News.PINGER.cancel();
        Stage.play("world:" + folder, new Runnable() {
            @Override
            public void run() {
                loading = name;
                News.say("");
                News.next.addProperty("loading", name);
                // While the game puts the world together, its own picture shows.
                News.next.addProperty("backdrop", News.picture(folder));
                Way.begin(info == null ? Way.OPEN : Way.MAKE, name, info == null ? News.about("world:" + folder) : "");
                // This draws pictures of its own, so not in the middle of one.
                start = new Runnable() {
                    @Override
                    public void run() {
                        client.startIntegratedServer(folder, name, info);
                    }
                };
            }
        });
    }

    /** Open the world for aim practice, and make it the first time. */
    static void practice(MinecraftClient client) {
        LevelInfo info = null;
        if (client.getCurrentSave().getLevelProperties(Practice.WORLD) == null) {
            info = new LevelInfo(1, LevelInfo.GameMode.SURVIVAL, false, false, LevelGeneratorType.getTypeFromName("flat"));
            info.setGeneratorOptions(Practice.LAND);
        }
        play(client, Practice.WORLD, "Practice", info);
    }

    private static void world(final MinecraftClient client, String name, String first, JsonArray args)
            throws Exception {
        if (name.equals("trash_folder")) {
            open(News.trash());
            return;
        }
        if (client.world != null) {
            return;
        }
        if (name.equals("world_create")) {
            String mode = args.get(2).getAsString();
            boolean hard = mode.equals("Hardcore");
            LevelInfo info = new LevelInfo(seed(args.get(6).getAsString()),
                    mode.equals("Creative") ? LevelInfo.GameMode.CREATIVE : LevelInfo.GameMode.SURVIVAL,
                    args.get(7).getAsBoolean(), hard, LevelGeneratorType.getTypeFromName(args.get(4).getAsString()));
            info.setGeneratorOptions(args.get(5).getAsString());
            if (args.get(8).getAsBoolean() && !hard) {
                info.setBonusChest();
            }
            if (args.get(9).getAsBoolean() && !hard) {
                info.enableCommands();
            }
            client.options.difficulty = hard ? Difficulty.HARD
                    : Difficulty.byOrdinal(place(args.get(3).getAsString(), News.LEVELS));
            client.options.save();
            rules = args.get(10).getAsString().trim();
            play(client, free(News.saves(), first), first.trim(), info);
            return;
        }
        if (name.equals("world_restore")) {
            File from = inside(News.trash(), first);
            String to = free(News.saves(), first);
            java.nio.file.Files.move(from.toPath(), new File(News.saves(), to).toPath());
            new File(new File(News.saves(), to), Homes.MARK).delete();
            News.say(News.name(new File(News.saves(), first)) + " is back.");
            News.worlds(client);
            return;
        }
        if (name.equals("trash_erase")) {
            File gone = inside(News.trash(), first);
            erase(gone, News.name(gone));
            return;
        }
        final File world = inside(News.saves(), first);
        final String title = News.name(world);
        if (name.equals("world_play") && client.getCurrentSave().getLevelProperties(first) == null) {
            Lost.damaged(client, first);
        } else if (name.equals("world_play")) {
            play(client, first, title, null);
        } else if (name.equals("world_rename")) {
            String to = args.get(2).getAsString().trim();
            if (!to.isEmpty() && !to.equals(title)) {
                client.getCurrentSave().renameLevel(first, to);
                News.worlds(client);
            }
        } else if (name.equals("world_delete")) {
            client.getCurrentSave().clearAll();
            News.trash().mkdirs();
            String to = free(News.trash(), first);
            java.nio.file.Files.move(world.toPath(), new File(News.trash(), to).toPath());
            Homes.mark(new File(News.trash(), to));
            News.say(title + " was deleted.");
            News.next.addProperty("undo", to);
            News.worlds(client);
        } else if (name.equals("world_erase")) {
            client.getCurrentSave().clearAll();
            News.trash().mkdirs();
            // Out of the list first, so that nobody opens it while its files go.
            File gone = new File(News.trash(), free(News.trash(), first));
            java.nio.file.Files.move(world.toPath(), gone.toPath());
            Homes.mark(gone);
            erase(gone, title);
            News.worlds(client);
        } else if (name.equals("world_folder")) {
            open(world);
        } else if (name.equals("world_copy")) {
            final String to = free(News.saves(), title + " copy");
            News.say("Copying " + title + ".");
            files(client, new java.util.concurrent.Callable<String>() {
                @Override
                public String call() throws Exception {
                    copy(world, new File(News.saves(), to));
                    client.getCurrentSave().renameLevel(to, title + " copy");
                    return "Made " + title + " copy.";
                }
            });
        } else if (name.equals("world_backup")) {
            News.say("Backing up " + title + ".");
            files(client, new java.util.concurrent.Callable<String>() {
                @Override
                public String call() throws Exception {
                    File folder = new File(client.runDirectory, "backups");
                    folder.mkdirs();
                    String day = new SimpleDateFormat("yyyy-MM-dd HH-mm-ss").format(new Date());
                    File part = new File(folder, world.getName() + " " + day + ".part");
                    ZipOutputStream to = new ZipOutputStream(new FileOutputStream(part));
                    try {
                        pack(world, world.getName(), to);
                    } finally {
                        to.close();
                    }
                    java.nio.file.Files.move(part.toPath(), new File(folder, world.getName() + " " + day + ".zip").toPath());
                    return "Backed up " + title + " to the backups folder.";
                }
            });
        }
    }

    /** Runs with every frame of a world. Gives a new world the rules it was made with. */
    static void entered(final MinecraftClient client) {
        if (!loading.isEmpty()) {
            loading = "";
            News.next.addProperty("loading", "");
        }
        Place.watch(client);
        final IntegratedServer server = client.getServer();
        if (rules.isEmpty() || server == null) {
            return;
        }
        final String all = rules;
        rules = "";
        server.submit(new Runnable() {
            @Override
            public void run() {
                for (String rule : all.split(" ")) {
                    String[] pair = rule.split("=");
                    server.getWorld().getGameRules().setGameRule(pair[0], pair[1]);
                }
            }
        });
    }

    /** Keep a picture of the world for the menu. The game has just drawn it. */
    static void picture(MinecraftClient client) {
        final boolean own = client.isIntegratedServerRunning();
        if (!own && client.getCurrentServerEntry() == null) {
            return;
        }
        File file = own ? new File(new File(News.saves(), client.getServer().getLevelName()), PICTURE)
                : new File(Place.file(client.getCurrentServerEntry().address).getPath().replaceAll("dat$", "jpg"));
        if (!own) {
            file.getParentFile().mkdirs();
        }
        // Leave out the bottom, where the hotbar is.
        picture(client, file, 84);
    }

    /** Keep the upper part of what the game drew. */
    static void picture(MinecraftClient client, final File file, int part) {
        final int w = client.width;
        final int h = client.height;
        final int tall = h * part / 100;
        final ByteBuffer pixels = BufferUtils.createByteBuffer(w * h * 4);
        GL11.glReadPixels(0, 0, w, h, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, pixels);
        away(new Runnable() {
            @Override
            public void run() {
                BufferedImage full = new BufferedImage(w, tall, BufferedImage.TYPE_INT_RGB);
                for (int y = 0; y < tall; y++) {
                    for (int x = 0; x < w; x++) {
                        int i = (x + (h - 1 - y) * w) * 4;
                        full.setRGB(x, y, (pixels.get(i) & 255) << 16 | (pixels.get(i + 1) & 255) << 8
                                | pixels.get(i + 2) & 255);
                    }
                }
                double scale = Math.min(1, 1600.0 / w);
                BufferedImage small = new BufferedImage(Math.max(1, (int) (w * scale)),
                        Math.max(1, (int) (tall * scale)), BufferedImage.TYPE_INT_RGB);
                Graphics2D g = small.createGraphics();
                g.setRenderingHint(RenderingHints.KEY_INTERPOLATION, RenderingHints.VALUE_INTERPOLATION_BICUBIC);
                g.drawImage(full, 0, 0, small.getWidth(), small.getHeight(), null);
                g.dispose();
                try {
                    if (file.getParentFile().isDirectory()) {
                        OutputStream to = new FileOutputStream(file);
                        try {
                            ImageIO.write(small, "jpg", to);
                        } finally {
                            to.close();
                        }
                        News.stale = true;
                    }
                } catch (IOException problem) {
                    Hooks.say("No picture of the world. " + problem);
                }
            }
        });
    }

    // ---------- Servers ----------

    /** The server that was removed last, and where it was. */
    private static ServerInfo gone;
    private static int from;

    private static void server(MinecraftClient client, String name, String first, JsonArray args) {
        if (name.equals("servers_check")) {
            News.check();
            return;
        }
        if (name.equals("server_join")) {
            if (client.world != null) {
                return;
            }
            String address = first.trim();
            ServerInfo to = new ServerInfo(address, address, false);
            for (int i = 0; i < News.list().size(); i++) {
                if (News.list().get(i).address.equals(address)) {
                    to = News.list().get(i);
                }
            }
            News.PINGER.cancel();
            final ServerInfo server = to;
            Stage.play("server:" + address, new Runnable() {
                @Override
                public void run() {
                    client.setScreen(new ConnectScreen(new TitleScreen(), client, server));
                }
            });
            return;
        }
        if (name.equals("server_restore")) {
            if (gone == null) {
                return;
            }
            News.list().add(gone);
            for (int i = News.list().size() - 1; i > from; i--) {
                News.list().swapEntries(i, i - 1);
            }
            gone = null;
        } else if (name.equals("server_add")) {
            News.list().add(new ServerInfo(first.trim(), first.trim(), false));
            News.say("Saved " + first.trim() + ".");
        } else {
            int at = (int) args.get(1).getAsDouble();
            if (at < 0 || at >= News.list().size()) {
                return;
            }
            ServerInfo server = News.list().get(at);
            if (name.equals("server_remove")) {
                News.list().remove(at);
                News.say("Removed " + server.name + ".");
                gone = server;
                from = at;
                News.next.addProperty("undo", "server");
            } else if (name.equals("server_edit")) {
                if (!args.get(2).getAsString().trim().isEmpty()) {
                    server.name = args.get(2).getAsString().trim();
                }
                if (!args.get(3).getAsString().trim().isEmpty()) {
                    server.address = args.get(3).getAsString().trim();
                }
            } else if (name.equals("server_packs")) {
                server.setResourcePackState(packs(args.get(2).getAsString()));
            } else if (name.equals("server_move")) {
                int to = at + (int) args.get(2).getAsDouble();
                if (to >= 0 && to < News.list().size()) {
                    News.list().swapEntries(at, to);
                }
            }
        }
        News.list().saveFile();
        News.servers();
    }

    private static ServerInfo.ResourcePackState packs(String word) {
        return word.equals("Always") ? ServerInfo.ResourcePackState.ENABLED
                : word.equals("Never") ? ServerInfo.ResourcePackState.DISABLED : ServerInfo.ResourcePackState.PROMPT;
    }

    // ---------- Packs and the open world ----------

    private static void pack(MinecraftClient client, String name, String id, JsonArray args) throws Exception {
        ResourcePackLoader loader = client.getResourcePackLoader();
        if (name.equals("packs_folder")) {
            open(loader.getResourcePackDir());
            return;
        }
        List<ResourcePackLoader.Entry> used =
                new ArrayList<ResourcePackLoader.Entry>(loader.getSelectedResourcePacks());
        for (ResourcePackLoader.Entry entry : new ArrayList<ResourcePackLoader.Entry>(
                loader.getAvailableResourcePacks())) {
            if (!entry.getName().equals(id)) {
                continue;
            }
            int at = used.indexOf(entry);
            if (name.equals("pack_use")) {
                used.remove(entry);
                if (args.get(2).getAsBoolean()) {
                    used.add(entry);
                }
            } else if (at >= 0) {
                int to = at + (int) args.get(2).getAsDouble();
                if (to >= 0 && to < used.size()) {
                    used.remove(at);
                    used.add(to, entry);
                }
            }
        }
        loader.setSelectedResourcePacks(used);
        client.options.resourcePacks.clear();
        client.options.incompatibleResourcePacks.clear();
        for (ResourcePackLoader.Entry entry : used) {
            client.options.resourcePacks.add(entry.getName());
            if (entry.getFormat() != 1) {
                client.options.incompatibleResourcePacks.add(entry.getName());
            }
        }
        News.packs(client);
        later();
    }

    private static void here(MinecraftClient client, String name, final String first, JsonArray args) {
        final IntegratedServer server = client.getServer();
        if (name.equals("here_packs") && client.getCurrentServerEntry() != null) {
            ServerInfo now = client.getCurrentServerEntry();
            now.setResourcePackState(packs(first));
            ServerList.updateServerListEntry(now);
            News.here(client);
            return;
        }
        if (server == null || !client.isIntegratedServerRunning()) {
            return;
        }
        if (name.equals("here_level")) {
            Difficulty to = Difficulty.byOrdinal(place(first, News.LEVELS));
            client.world.getLevelProperties().setDifficulty(to);
            client.options.difficulty = to;
            unsaved = true;
        } else if (name.equals("here_rule") && server.getWorld().getLevelProperties().areCheatsEnabled()) {
            // The server is paused with the menu open, so nothing else reads this now.
            server.getWorld().getGameRules().setGameRule(first, args.get(2).getAsString());
        } else if (name.equals("here_open") && News.port.isEmpty()) {
            String port = server.getPort(LevelInfo.GameMode.byName("survival"), false);
            News.port = port == null ? "" : port;
            News.say(port == null ? "This world couldn't be opened to your network."
                    : "Open to your network on port " + port + ".");
        }
        News.here(client);
    }
}
