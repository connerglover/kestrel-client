package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.JsonPrimitive;
import com.google.gson.JsonElement;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.FileVisitResult;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.SimpleFileVisitor;
import java.nio.file.StandardCopyOption;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.UUID;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.ServerInfo;

/** What the player's list of worlds and servers knows besides the game: favorites, time played and deleted worlds. */
final class Homes {
    /** How long a deleted world can come back. */
    static final long KEPT = 30L * 24 * 60 * 60 * 1000;
    /** In a deleted world: when that was, in milliseconds. */
    static final String MARK = "kestrel-deleted.txt";

    private static final Set<String> STARS = new LinkedHashSet<String>();
    /** Seconds on each server. Worlds of one's own have that in the game's statistics. */
    private static final Map<String, Double> PLAYED = new TreeMap<String, Double>();
    private static boolean read;
    private static String at = "";
    private static long last;
    private static double unsaved;

    private Homes() {}

    private static File file() {
        return new File(MinecraftClient.getInstance().runDirectory, "kestrel-places.json");
    }

    private static void open() {
        if (read) {
            return;
        }
        read = true;
        File file = file();
        if (!file.isFile()) {
            return;
        }
        try {
            JsonObject all = new JsonParser().parse(
                    new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8)).getAsJsonObject();
            for (JsonElement star : all.getAsJsonArray("favorites")) {
                STARS.add(star.getAsString());
            }
            for (Map.Entry<String, JsonElement> one : all.getAsJsonObject("played").entrySet()) {
                PLAYED.put(one.getKey(), one.getValue().getAsDouble());
            }
        } catch (Exception problem) {
            STARS.clear();
            PLAYED.clear();
            File aside = new File(file.getPath() + ".damaged-" + System.currentTimeMillis());
            Hooks.say("Could not read " + file.getName() + ". " + problem);
            News.say(file.renameTo(aside) ? "Your favorite worlds and servers couldn't be read. The old file is beside the new one."
                    : "Your favorite worlds and servers couldn't be read.");
        }
    }

    private static void save() {
        JsonObject all = new JsonObject();
        JsonArray stars = new JsonArray();
        for (String star : STARS) {
            stars.add(new JsonPrimitive(star));
        }
        all.add("favorites", stars);
        JsonObject played = new JsonObject();
        for (Map.Entry<String, Double> one : PLAYED.entrySet()) {
            played.addProperty(one.getKey(), Math.round(one.getValue()));
        }
        all.add("played", played);
        unsaved = 0;
        try {
            Path part = new File(file().getPath() + ".part").toPath();
            Files.write(part, all.toString().getBytes(StandardCharsets.UTF_8));
            Files.move(part, file().toPath(), StandardCopyOption.REPLACE_EXISTING);
        } catch (IOException problem) {
            Hooks.say("Could not save " + file().getName() + ". " + problem);
        }
    }

    // ---------- Favorites ----------

    /** `id` is "world:FOLDER" or "server:ADDRESS". */
    static boolean star(String id) {
        open();
        return STARS.contains(plain(id));
    }

    static void turn(String id) {
        open();
        id = plain(id);
        if (!STARS.remove(id)) {
            STARS.add(id);
        }
        save();
    }

    private static String plain(String id) {
        return id.startsWith("server:") ? id.trim().toLowerCase(java.util.Locale.ROOT) : id;
    }

    /** The favorites first. Both parts keep their order. */
    static JsonArray sorted(JsonArray all) {
        JsonArray sorted = new JsonArray();
        for (int turn = 0; turn < 2; turn++) {
            for (JsonElement one : all) {
                if (one.getAsJsonObject().get("star").getAsBoolean() == (turn == 0)) {
                    sorted.add(one);
                }
            }
        }
        return sorted;
    }

    // ---------- Time played ----------

    /** Runs with every frame. */
    static void step(MinecraftClient client, boolean plays) {
        ServerInfo server = plays && !client.isIntegratedServerRunning() ? client.getCurrentServerEntry() : null;
        String now = server == null ? "" : plain("server:" + server.address);
        long time = System.nanoTime();
        if (!now.isEmpty() && now.equals(at)) {
            open();
            // A computer that slept wasn't playing.
            double past = Math.min(5, (time - last) / 1e9);
            Double before = PLAYED.get(now);
            PLAYED.put(now, (before == null ? 0 : before) + past);
            unsaved += past;
        }
        if (unsaved > 60 || unsaved > 0 && !now.equals(at)) {
            save();
        }
        at = now;
        last = time;
    }

    static String played(String address) {
        open();
        Double seconds = PLAYED.get(plain("server:" + address));
        return time(seconds == null ? 0 : seconds);
    }

    /** What the game counted for this player in one of their worlds. */
    static String played(MinecraftClient client, File world) {
        File[] all = new File(world, "stats").listFiles();
        String name = client.getSession().getUsername();
        UUID own = client.getSession().getProfile().getId();
        UUID offline = UUID.nameUUIDFromBytes(("OfflinePlayer:" + name).getBytes(StandardCharsets.UTF_8));
        double mine = 0, most = 0;
        for (int i = 0; all != null && i < all.length; i++) {
            double ticks = 0;
            try {
                JsonElement value = new JsonParser().parse(new String(Files.readAllBytes(all[i].toPath()),
                        StandardCharsets.UTF_8)).getAsJsonObject().get("stat.playOneMinute");
                ticks = value == null ? 0 : value.isJsonObject() ? value.getAsJsonObject().get("value").getAsDouble()
                        : value.getAsDouble();
            } catch (Exception problem) {
                // Not a list of statistics. The game sets damaged ones aside itself.
            }
            if (all[i].getName().equals(own + ".json") || all[i].getName().equals(offline + ".json")) {
                mine += ticks;
            }
            most = Math.max(most, ticks);
        }
        return time((mine > 0 ? mine : most) / 20);
    }

    static String time(double seconds) {
        long minutes = (long) (seconds / 60);
        return minutes < 1 ? "" : minutes < 60 ? minutes + " min" : minutes / 60 + " h " + minutes % 60 + " min";
    }

    // ---------- Deleted worlds ----------

    static void mark(File world) throws IOException {
        Files.write(new File(world, MARK).toPath(),
                String.valueOf(System.currentTimeMillis()).getBytes(StandardCharsets.UTF_8));
    }

    /** Whole days until a deleted world is gone, and 0 if it is due. One without a date starts now. */
    static int left(File world) {
        long now = System.currentTimeMillis();
        try {
            long when = Long.parseLong(new String(Files.readAllBytes(new File(world, MARK).toPath()),
                    StandardCharsets.UTF_8).trim());
            if (when <= now) {
                long rest = when + KEPT - now;
                return rest <= 0 ? 0 : (int) ((rest + 24L * 60 * 60 * 1000 - 1) / (24L * 60 * 60 * 1000));
            }
        } catch (Exception problem) {
            // From before there was a date, or somebody changed it.
        }
        try {
            mark(world);
        } catch (IOException problem) {
            Hooks.say("Could not write when " + world.getName() + " was deleted. " + problem);
        }
        return 30;
    }

    /** Remove a folder for good. Links in it go, and what they lead to stays. */
    static void erase(File world) throws IOException {
        if (Files.isSymbolicLink(world.toPath())) {
            Files.delete(world.toPath());
            return;
        }
        Files.walkFileTree(world.toPath(), new SimpleFileVisitor<Path>() {
            @Override
            public FileVisitResult visitFile(Path file, BasicFileAttributes about) throws IOException {
                Files.delete(file);
                return FileVisitResult.CONTINUE;
            }

            @Override
            public FileVisitResult postVisitDirectory(Path folder, IOException problem) throws IOException {
                if (problem != null) {
                    throw problem;
                }
                Files.delete(folder);
                return FileVisitResult.CONTINUE;
            }
        });
    }
}
