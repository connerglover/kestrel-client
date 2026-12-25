package kestrel;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.authlib.properties.PropertyMap;
import java.awt.FileDialog;
import java.awt.Frame;
import java.awt.Graphics2D;
import java.awt.image.BufferedImage;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import javax.imageio.ImageIO;
import javax.net.ssl.SSLException;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.DownloadedSkinParser;
import net.minecraft.client.texture.NativeImageBackedTexture;
import net.minecraft.client.util.DefaultSkinHelper;
import net.minecraft.client.util.Session;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.util.Identifier;
import org.apache.commons.codec.binary.Base64;
import org.apache.commons.io.FileUtils;
import org.apache.commons.io.IOUtils;

/** The skin that the player in the main menu wears, and others to try on. All of them come from Mojang. */
final class Skin {
    private static final String[] KNOWN = {"Technoblade", "Dream", "Grian", "MumboJumbo", "Etho", "Xisuma",
        "CaptainSparklez", "Skeppy", "TommyInnit", "Sapnap", "GeorgeNotFound", "Notch"};
    private static final long WEEK = 7L * 24 * 3600 * 1000;
    private static final int MOST = 1 << 20;
    private static final String HINT = "Type a name to try on that player's skin.";

    private static final class One {
        final String name;
        final byte[] file;
        final BufferedImage image;
        final boolean slim;
        String picture = "";
        BufferedImage cape;
        /** Known once the game has it as a texture. */
        Identifier id;
        Identifier capeId;

        One(String name, byte[] file, Boolean slim) throws IOException {
            BufferedImage read = ImageIO.read(new ByteArrayInputStream(file));
            if (read == null || read.getWidth() != 64 || read.getHeight() != 64 && read.getHeight() != 32) {
                throw new IOException("not a skin");
            }
            this.name = name;
            this.file = file;
            // Slim arms leave a part empty that wide arms use.
            this.slim = slim != null ? slim : read.getHeight() == 64 && read.getRGB(54, 20) >>> 24 == 0;
            // The game brings skins from before 1.8 up to date itself.
            image = new DownloadedSkinParser().parseSkin(read);
        }
    }

    /** The player's own skin is the first. Only the game's thread changes any of this. */
    private static final List<One> ALL = new ArrayList<One>();
    /** Those of whoever plays now. Another account has others. */
    private static final List<One> OWN = new ArrayList<One>();
    private static One worn;
    private static One tried;
    /** What the player in the menu has on. It changes while they turn around. */
    private static One seen;
    private static String face = "";
    private static String told = HINT;
    private static boolean busy;
    /** How many threads still look up well-known players. */
    private static int looking;
    private static boolean started;
    private static volatile boolean opened;
    private static int made;

    private Skin() {}

    static Identifier shown() {
        return seen == null ? null : seen.id;
    }

    static boolean slim() {
        return seen.slim;
    }

    static Identifier cape() {
        return ALL.isEmpty() ? null : ALL.get(0).capeId;
    }

    private static File folder() {
        return new File(MinecraftClient.getInstance().runDirectory, "kestrel places/skins");
    }

    private static boolean signedIn(MinecraftClient client) {
        // Without an account the launcher passes a short stand-in.
        return client.getSession().getAccessToken().length() > 32;
    }

    // ---------- What the menu asks for ----------

    /** Somebody else plays from now on. The token goes nowhere but into the game's session. */
    static void become(MinecraftClient client, String name, String id, String token) {
        Reach.set(client, MinecraftClient.class, "ae", new Session(name, id, token, "mojang"));
        // Properties of the player before. The game asks for new ones by itself.
        Reach.<PropertyMap>get(client, MinecraftClient.class, "P").clear();
        tried = null;
        told = "";
        started = false;
        start(client);
    }

    /** Find out what the player wears. */
    static void start(final MinecraftClient client) {
        if (started) {
            return;
        }
        started = true;
        final boolean real = signedIn(client);
        final String id = client.getSession().getUuid();
        final Identifier usual = DefaultSkinHelper.getTexture(
                PlayerEntity.getUuidFromProfile(client.getSession().getProfile()));
        Requests.away(new Runnable() {
            @Override
            public void run() {
                One own = null;
                One other = null;
                try {
                    if (real) {
                        own = profile("Yours", id);
                    }
                } catch (Exception problem) {
                    Hooks.say("Your skin couldn't be loaded. " + problem);
                }
                try {
                    if (own == null) {
                        InputStream in = client.getResourceManager().getResource(usual).getInputStream();
                        own = new One("Yours", IOUtils.toByteArray(in), usual.getPath().contains("alex"));
                        in.close();
                    }
                    other = real ? null : saved("worn");
                    draw(own);
                } catch (Exception problem) {
                    Hooks.say("Your skin couldn't be read. " + problem);
                }
                final One first = own;
                final One second = other;
                client.submit(new Runnable() {
                    @Override
                    public void run() {
                        if (!id.equals(client.getSession().getUuid())) {
                            // Somebody else plays already.
                            return;
                        }
                        if (first != null) {
                            boolean before = worn != null;
                            ALL.removeAll(OWN);
                            OWN.clear();
                            OWN.add(first);
                            add(client, first, 0);
                            worn = first;
                            if (second != null) {
                                OWN.add(second);
                                add(client, second, 1);
                                worn = second;
                            }
                            tried = null;
                            face();
                            if (before) {
                                Stage.turn();
                                Stage.wave();
                            } else {
                                change();
                            }
                        }
                        tell();
                    }
                });
            }
        });
    }

    static void ask(MinecraftClient client, String name, String first) {
        if (name.equals("skin_page")) {
            told = HINT;
            open(client);
        } else if (name.equals("skin_find")) {
            find(client, first.trim());
        } else if (name.equals("skin_file")) {
            file(client);
        } else if (name.equals("skin_try")) {
            int at = (int) Double.parseDouble(first);
            if (at >= 0 && at < ALL.size()) {
                told = "";
                wear(ALL.get(at));
            }
        } else if (name.equals("skin_undo")) {
            undo();
        } else if (name.equals("skin_wear") && tried != null && !busy) {
            keep(client, tried);
        }
        tell();
    }

    /** Back to what the player wears. */
    static void undo() {
        if (tried != null) {
            tried = null;
            told = "";
            Stage.turn();
            tell();
        }
    }

    private static void wear(One one) {
        One before = tried != null ? tried : worn;
        tried = one == worn ? null : one;
        if (one != before) {
            Stage.turn();
            Sounds.play("arrive");
        }
    }

    /** The player has their back to the camera. */
    static void change() {
        seen = tried != null ? tried : worn;
    }

    /** The well-known players are only looked up once somebody wants to see them. */
    private static void open(final MinecraftClient client) {
        if (opened || looking > 0) {
            return;
        }
        opened = true;
        // Three at a time, since each one takes a while.
        looking = 3;
        for (int i = 0; i < 3; i++) {
            final int first = i;
            Thread thread = new Thread("Kestrel skins") {
                @Override
                public void run() {
                    known(client, first);
                    client.submit(new Runnable() {
                        @Override
                        public void run() {
                            looking--;
                            tell();
                        }
                    });
                }
            };
            thread.setDaemon(true);
            thread.start();
        }
    }

    private static void known(MinecraftClient client, int first) {
        for (int i = first; i < KNOWN.length; i += 3) {
            String name = KNOWN[i];
            try {
                One one = saved(name);
                if (one == null) {
                    one = player(name);
                }
                if (one != null) {
                    draw(one);
                    show(client, one, -1, null);
                }
            } catch (Exception problem) {
                // The page works without them.
                Hooks.say("The skin of " + name + " couldn't be loaded. " + problem);
                opened = false;
                return;
            }
        }
    }

    private static void find(final MinecraftClient client, final String name) {
        if (!name.matches("\\w{2,16}")) {
            told = "Names have 2 to 16 letters, numbers or underscores.";
            return;
        }
        if (busy) {
            return;
        }
        busy = true;
        told = "Looking for " + name + ".";
        Requests.away(new Runnable() {
            @Override
            public void run() {
                String said;
                try {
                    One one = player(name);
                    if (one != null) {
                        draw(one);
                        show(client, one, 1, "This is " + one.name + "'s skin.");
                        return;
                    }
                    said = "There is no player called " + name + ", or they never chose a skin.";
                } catch (IOException problem) {
                    Hooks.say("The skin couldn't be loaded. " + problem);
                    said = "The skin couldn't be loaded. Check your connection and try again.";
                }
                say(client, said);
            }
        });
    }

    private static void file(final MinecraftClient client) {
        if (busy) {
            return;
        }
        busy = true;
        Thread asking = new Thread("Kestrel skin file") {
            @Override
            public void run() {
                String said = "";
                try {
                    FileDialog dialog = new FileDialog((Frame) null, "Choose a skin", FileDialog.LOAD);
                    dialog.setFile("*.png");
                    dialog.setAlwaysOnTop(true);
                    dialog.setVisible(true);
                    File[] chosen = dialog.getFiles();
                    dialog.dispose();
                    if (chosen.length > 0) {
                        InputStream in = new FileInputStream(chosen[0]);
                        try {
                            String name = chosen[0].getName().replaceAll("(?i)\\.png$", "");
                            One one = new One(name.substring(0, Math.min(16, name.length())), read(in), null);
                            draw(one);
                            show(client, one, 1, "");
                            return;
                        } finally {
                            in.close();
                        }
                    }
                } catch (Exception problem) {
                    said = "That file isn't a skin. Skins are 64 by 64 pixels.";
                }
                say(client, said);
            }
        };
        asking.setDaemon(true);
        asking.start();
    }

    /** Make it the player's skin, for everybody if there is an account. */
    private static void keep(final MinecraftClient client, final One one) {
        final boolean real = signedIn(client);
        final String token = client.getSession().getAccessToken();
        busy = true;
        told = real ? "Sending it to Mojang." : "";
        Requests.away(new Runnable() {
            @Override
            public void run() {
                String said;
                boolean done = false;
                try {
                    if (real) {
                        int answer = send(token, one);
                        done = answer / 100 == 2;
                        said = done ? "You wear this skin now. Others may see it only after they or you join again."
                                : answer == 401 ? "Your sign-in has run out. Add your account again to renew it."
                                : answer == 429 ? "Mojang wants a break between new skins. Try again in a minute."
                                : "Mojang didn't take this skin. Try again later.";
                    } else {
                        save("worn", one);
                        done = true;
                        said = "Only you see it here, since you aren't signed in.";
                    }
                } catch (IOException problem) {
                    Hooks.say("The skin wasn't changed. " + problem);
                    said = real ? "Mojang couldn't be reached. Check your connection and try again."
                            : "The skin couldn't be saved.";
                }
                final boolean fine = done;
                final String text = said;
                client.submit(new Runnable() {
                    @Override
                    public void run() {
                        busy = false;
                        told = text;
                        if (fine) {
                            worn = one;
                            tried = null;
                            face();
                            Stage.wave();
                        }
                        tell();
                    }
                });
            }
        });
    }

    // ---------- On the game's thread ----------

    private static void say(MinecraftClient client, final String text) {
        client.submit(new Runnable() {
            @Override
            public void run() {
                busy = false;
                told = text;
                if (!text.isEmpty()) {
                    Sounds.play("back");
                }
                tell();
            }
        });
    }

    /** Put a skin on the page. With a text, somebody asked for it and tries it on. */
    private static void show(final MinecraftClient client, final One one, final int at, final String text) {
        client.submit(new Runnable() {
            @Override
            public void run() {
                if (text == null) {
                    for (One each : ALL) {
                        if (each.name.equalsIgnoreCase(one.name)) {
                            return;
                        }
                    }
                } else {
                    for (int i = ALL.size() - 1; i > 0; i--) {
                        if (ALL.get(i).name.equalsIgnoreCase(one.name) && ALL.get(i) != worn) {
                            ALL.remove(i);
                        }
                    }
                }
                add(client, one, at < 0 ? ALL.size() : Math.min(at, ALL.size()));
                if (text != null) {
                    busy = false;
                    told = text;
                    wear(one);
                }
                tell();
            }
        });
    }

    private static void add(MinecraftClient client, One one, int at) {
        one.id = texture(client, one.image);
        one.capeId = one.cape == null ? null : texture(client, one.cape);
        ALL.add(at, one);
    }

    private static Identifier texture(MinecraftClient client, BufferedImage image) {
        Identifier id = new Identifier("kestrel", "skin/" + made++);
        client.getTextureManager().loadTexture(id, new NativeImageBackedTexture(image));
        return id;
    }

    static void tell() {
        JsonObject skins = new JsonObject();
        JsonArray all = new JsonArray();
        for (One each : ALL) {
            JsonObject one = new JsonObject();
            one.addProperty("name", each.name);
            one.addProperty("picture", each.picture);
            all.add(one);
        }
        skins.add("all", all);
        skins.addProperty("face", face);
        skins.addProperty("worn", ALL.indexOf(worn));
        skins.addProperty("tried", ALL.indexOf(tried != null ? tried : worn));
        skins.addProperty("told", told);
        skins.addProperty("busy", busy);
        skins.addProperty("looking", looking > 0);
        News.next.add("skins", skins);
    }

    // ---------- Pictures and files ----------

    /** The front of somebody, as parts of a skin and where they go. */
    private static BufferedImage front(One one) {
        int a = one.slim ? 3 : 4;
        int[][] parts = {{8, 8, 8, 8, 4, 0}, {20, 20, 8, 12, 4, 8}, {44, 20, a, 12, 4 - a, 8}, {36, 52, a, 12, 12, 8},
            {4, 20, 4, 12, 4, 20}, {20, 52, 4, 12, 8, 20}, {40, 8, 8, 8, 4, 0}, {20, 36, 8, 12, 4, 8},
            {44, 36, a, 12, 4 - a, 8}, {52, 52, a, 12, 12, 8}, {4, 36, 4, 12, 4, 20}, {4, 52, 4, 12, 8, 20}};
        return parts(one, parts, 16, 32, 8);
    }

    private static BufferedImage parts(One one, int[][] parts, int width, int height, int size) {
        BufferedImage out = new BufferedImage(width * size, height * size, BufferedImage.TYPE_INT_ARGB);
        Graphics2D g = out.createGraphics();
        for (int[] p : parts) {
            g.drawImage(one.image, p[4] * size, p[5] * size, (p[4] + p[2]) * size, (p[5] + p[3]) * size,
                    p[0], p[1], p[0] + p[2], p[1] + p[3], null);
        }
        g.dispose();
        return out;
    }

    static String store(BufferedImage image, String name) {
        File file = new File(folder(), name + ".png");
        try {
            FileUtils.forceMkdir(folder());
            ImageIO.write(image, "png", file);
            return file.getPath() + "|" + System.nanoTime();
        } catch (IOException problem) {
            Hooks.say("A picture of a skin couldn't be saved. " + problem);
            return "";
        }
    }

    private static void draw(One one) {
        one.picture = store(front(one), "front-" + Integer.toHexString(java.util.Arrays.hashCode(one.file)));
    }

    private static void face() {
        face = store(parts(worn, new int[][] {{8, 8, 8, 8, 0, 0}, {40, 8, 8, 8, 0, 0}}, 8, 8, 8), "face");
    }

    private static File place(String name, boolean slim) {
        return new File(folder(), "skin-" + name + (slim ? ".slim.png" : ".png"));
    }

    private static void save(String name, One one) throws IOException {
        FileUtils.writeByteArrayToFile(place(name, one.slim), one.file);
        // Only one of the two shapes is right.
        place(name, !one.slim).delete();
    }

    private static One saved(String name) throws IOException {
        for (boolean slim : new boolean[] {true, false}) {
            File file = place(name, slim);
            boolean mine = name.equals("worn");
            if (file.isFile() && (mine || System.currentTimeMillis() - file.lastModified() < WEEK)) {
                One one = new One(mine ? "Chosen" : name, FileUtils.readFileToByteArray(file), slim);
                if (mine) {
                    draw(one);
                }
                return one;
            }
        }
        return null;
    }

    // ---------- Mojang ----------

    private static byte[] read(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] part = new byte[8192];
        for (int n = in.read(part); n >= 0; n = in.read(part)) {
            out.write(part, 0, n);
            if (out.size() > MOST) {
                throw new IOException("too large");
            }
        }
        return out.toByteArray();
    }

    private static HttpURLConnection connect(String address) throws IOException {
        HttpURLConnection to = (HttpURLConnection) new URL(address).openConnection();
        to.setConnectTimeout(8000);
        to.setReadTimeout(12000);
        return to;
    }

    /** What an address answers, or null when there is nothing. */
    private static byte[] fetch(String address) throws IOException {
        for (int more = 3;; more--) {
            try {
                return once(address);
            } catch (SSLException problem) {
                // The game's old Java often doesn't get along with Mojang the first time.
                if (more == 0) {
                    throw problem;
                }
            }
        }
    }

    private static byte[] once(String address) throws IOException {
        HttpURLConnection from = connect(address);
        try {
            int code = from.getResponseCode();
            if (code == 404 || code == 204) {
                return null;
            }
            if (code != 200) {
                throw new IOException("Answer " + code);
            }
            InputStream in = from.getInputStream();
            try {
                return read(in);
            } finally {
                in.close();
            }
        } finally {
            from.disconnect();
        }
    }

    private static JsonObject json(byte[] text) throws IOException {
        try {
            return new JsonParser().parse(new String(text, "UTF-8")).getAsJsonObject();
        } catch (RuntimeException problem) {
            throw new IOException("Not what was expected");
        }
    }

    private static One player(String name) throws IOException {
        byte[] found = fetch("https://api.mojang.com/users/profiles/minecraft/" + name);
        if (found == null) {
            return null;
        }
        JsonObject who = json(found);
        One one = profile(who.get("name").getAsString(), who.get("id").getAsString());
        if (one != null) {
            save(name, one);
        }
        return one;
    }

    /** Somebody's skin by their id. Null when they never chose one. */
    private static One profile(String name, String id) throws IOException {
        byte[] found = fetch("https://sessionserver.mojang.com/session/minecraft/profile/" + id.replace("-", ""));
        if (found == null) {
            return null;
        }
        try {
            for (com.google.gson.JsonElement each : json(found).getAsJsonArray("properties")) {
                JsonObject one = each.getAsJsonObject();
                if (!one.get("name").getAsString().equals("textures")) {
                    continue;
                }
                JsonObject all = json(Base64.decodeBase64(one.get("value").getAsString())).getAsJsonObject("textures");
                JsonObject skin = all.getAsJsonObject("SKIN");
                if (skin == null) {
                    return null;
                }
                boolean slim = skin.has("metadata")
                        && skin.getAsJsonObject("metadata").get("model").getAsString().equals("slim");
                One out = new One(name, fetch(picture(skin)), slim);
                if (name.equals("Yours") && all.has("CAPE")) {
                    out.cape = ImageIO.read(new ByteArrayInputStream(fetch(picture(all.getAsJsonObject("CAPE")))));
                }
                return out;
            }
            return null;
        } catch (RuntimeException problem) {
            throw new IOException("Not what was expected");
        }
    }

    private static String picture(JsonObject of) throws IOException {
        Matcher url = Pattern.compile("https?://textures\\.minecraft\\.net/texture/([0-9a-f]{1,128})")
                .matcher(of.get("url").getAsString());
        if (!url.matches()) {
            throw new IOException("Not a picture of Mojang's");
        }
        return "https://textures.minecraft.net/texture/" + url.group(1);
    }

    private static int send(String token, One one) throws IOException {
        HttpURLConnection to = connect("https://api.minecraftservices.com/minecraft/profile/skins");
        try {
            String line = "kestrel" + Long.toHexString(System.nanoTime());
            to.setRequestMethod("POST");
            to.setDoOutput(true);
            to.setInstanceFollowRedirects(false);
            to.setRequestProperty("Authorization", "Bearer " + token);
            to.setRequestProperty("Content-Type", "multipart/form-data; boundary=" + line);
            OutputStream out = to.getOutputStream();
            out.write(("--" + line + "\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n"
                    + (one.slim ? "slim" : "classic") + "\r\n--" + line
                    + "\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\n"
                    + "Content-Type: image/png\r\n\r\n").getBytes("UTF-8"));
            out.write(one.file);
            out.write(("\r\n--" + line + "--\r\n").getBytes("UTF-8"));
            out.close();
            return to.getResponseCode();
        } finally {
            to.disconnect();
        }
    }
}
