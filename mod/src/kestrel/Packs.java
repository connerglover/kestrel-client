package kestrel;

import java.awt.image.BufferedImage;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Properties;
import java.util.TreeSet;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import javax.imageio.ImageIO;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.resource.FallbackResourceManager;
import net.minecraft.resource.AbstractFileResourcePack;
import net.minecraft.resource.ReloadableResourceManagerImpl;
import net.minecraft.util.Identifier;

/**
 * What resource packs bring beyond what Minecraft reads itself, in the folders that
 * OptiFine and MCPatcher made up, and the ways of writing that their files share.
 * Written from the public description of those files.
 */
final class Packs {
    static final String[] ROOTS = {"mcpatcher/", "optifine/"};
    private static final String ASSETS = "assets/minecraft/";
    private static final Pattern RANGE = Pattern.compile("\\(?(-?\\d+)\\)?(?:(-)(?:\\(?(-?\\d+)\\)?)?)?");

    /** The files of all packs in those folders, from `mcpatcher/` or `optifine/` on, or null before anyone asked. */
    private static TreeSet<String> all;
    /** Whether the player has any resource pack on. */
    private static boolean packs;
    private static String glows;

    private Packs() {}

    /** The packs may have changed. */
    static void forget() {
        all = null;
        packs = false;
        glows = null;
        Moving.forget();
        Faces.forget();
        Shapes.forget();
        Skins.forget();
        Windows.forget();
        Skies.forget();
        Still.forget();
    }

    private static TreeSet<String> all() {
        if (all == null) {
            TreeSet<String> found = new TreeSet<String>();
            Object from = MinecraftClient.getInstance().getResourceManager();
            Object space = from instanceof ReloadableResourceManagerImpl
                    ? Reach.<Map<?, ?>>get(from, ReloadableResourceManagerImpl.class, "c").get("minecraft") : null;
            if (space != null) {
                for (Object pack : Reach.<List<?>>get(space, FallbackResourceManager.class, "a")) {
                    if (pack instanceof AbstractFileResourcePack) {
                        packs = true;
                        look(Reach.<File>get(pack, AbstractFileResourcePack.class, "a"), found);
                    }
                }
            }
            all = found;
        }
        return all;
    }

    private static void look(File base, TreeSet<String> found) {
        if (base.isDirectory()) {
            for (String root : ROOTS) {
                walk(new File(base, ASSETS + root), root, found, 0);
            }
            return;
        }
        try {
            ZipFile zip = new ZipFile(base);
            try {
                for (Enumeration<? extends ZipEntry> e = zip.entries(); e.hasMoreElements();) {
                    String path = e.nextElement().getName();
                    if (path.startsWith(ASSETS) && !path.endsWith("/")) {
                        path = path.substring(ASSETS.length());
                        if (path.startsWith(ROOTS[0]) || path.startsWith(ROOTS[1])) {
                            found.add(path);
                        }
                    }
                }
            } finally {
                zip.close();
            }
        } catch (IOException problem) {
            Hooks.say("Could not look into " + base.getName() + ". " + problem);
        }
    }

    private static void walk(File in, String path, TreeSet<String> found, int depth) {
        File[] files = depth < 12 ? in.listFiles() : null;
        if (files == null) {
            return;
        }
        for (File one : files) {
            if (one.isDirectory()) {
                walk(one, path + one.getName() + "/", found, depth + 1);
            } else {
                found.add(path + one.getName());
            }
        }
    }

    static boolean any() {
        return !all().isEmpty() || packs;
    }

    /** What the name of a picture's glowing part ends with. */
    static String glows() {
        if (glows == null) {
            Properties p = only("emissive.properties");
            glows = p == null ? "_e" : word(p, "suffix.emissive", "_e");
        }
        return glows;
    }

    static boolean has(String path) {
        return all().contains(path);
    }

    /** The files with this ending in a folder of either kind and below it, sorted. */
    static List<String> files(String folder, String end) {
        List<String> found = new ArrayList<String>();
        for (String root : ROOTS) {
            for (String path : all().tailSet(root + folder)) {
                if (!path.startsWith(root + folder)) {
                    break;
                }
                if (path.endsWith(end)) {
                    found.add(path);
                }
            }
        }
        return found;
    }

    /** A single file that may be in either folder, or null. OptiFine's own folder comes first. */
    static Properties only(String name) {
        for (int i = ROOTS.length - 1; i >= 0; i--) {
            if (has(ROOTS[i] + name)) {
                try {
                    return read(ROOTS[i] + name);
                } catch (IOException problem) {
                    Hooks.say("Left out " + ROOTS[i] + name + ". " + problem);
                }
            }
        }
        return null;
    }

    static InputStream open(String path) throws IOException {
        return MinecraftClient.getInstance().getResourceManager().getResource(new Identifier(path)).getInputStream();
    }

    static boolean exists(String path) {
        if (path.startsWith(ROOTS[0]) || path.startsWith(ROOTS[1])) {
            return has(path);
        }
        try {
            open(path).close();
            return true;
        } catch (IOException missing) {
            return false;
        }
    }

    static Properties read(String path) throws IOException {
        InputStream in = open(path);
        try {
            Properties p = new Properties();
            p.load(in);
            return p;
        } catch (IllegalArgumentException broken) {
            throw new IOException(broken.getMessage());
        } finally {
            in.close();
        }
    }

    static BufferedImage image(String path) throws IOException {
        InputStream in = open(path);
        try {
            BufferedImage read = ImageIO.read(in);
            if (read == null) {
                throw new IOException(path + " isn't a picture");
            }
            return read;
        } finally {
            in.close();
        }
    }

    /**
     * The file that a name in the file `by` means, with this ending, or null if there is none.
     * Packs write it from their own folder, from OptiFine's or from the game's.
     */
    static String place(String name, String by, String end) {
        String path = name.trim().replace('\\', '/');
        path = path.startsWith("minecraft:") ? path.substring(10) : path;
        path = path.startsWith(ASSETS) ? path.substring(ASSETS.length()) : path;
        path = path.startsWith("/") ? path.substring(1) : path;
        path = path.endsWith(end) ? path : path + end;
        String folder = by.substring(0, by.lastIndexOf('/') + 1);
        String root = by.substring(0, by.indexOf('/') + 1);
        String[] tries = path.startsWith("./") ? new String[] {folder + path.substring(2)}
                : path.startsWith("~/") ? new String[] {root + path.substring(2)}
                : path.contains("/") ? new String[] {path, folder + path, root + path, "textures/" + path}
                : new String[] {folder + path, root + path, path};
        for (String one : tries) {
            one = straight(one);
            if (one != null && exists(one)) {
                return one;
            }
        }
        return null;
    }

    /** Without the steps back up, or null if it leaves the folder of all packs. */
    private static String straight(String path) {
        while (path.contains("/../")) {
            String shorter = path.replaceFirst("[^/]+/\\.\\./", "");
            if (shorter.equals(path)) {
                return null;
            }
            path = shorter;
        }
        return path.startsWith("../") ? null : path;
    }

    static int number(Properties p, String name, int usual) {
        String text = p.getProperty(name, "").trim();
        return text.isEmpty() ? usual : Integer.parseInt(text);
    }

    static String word(Properties p, String name, String usual) {
        String text = p.getProperty(name, "").trim();
        return text.isEmpty() ? usual : text;
    }

    /** The words of a setting, or null without it. */
    static String[] words(Properties p, String name) {
        String text = p.getProperty(name, "").trim();
        return text.isEmpty() ? null : text.split("[\\s,]+");
    }

    /** `3`, `2-5`, `7-` and `(-9)-(-5)`, several with spaces between, or null for no text. */
    static List<int[]> ranges(String text) {
        if (text == null || text.trim().isEmpty()) {
            return null;
        }
        List<int[]> found = new ArrayList<int[]>();
        for (String word : text.trim().split("[\\s,]+")) {
            word = word.startsWith("range:") ? word.substring(6) : word;
            Matcher m = RANGE.matcher(word);
            if (!m.matches()) {
                throw new IllegalArgumentException(word + " isn't a range");
            }
            int from = Integer.parseInt(m.group(1));
            int to = m.group(2) == null ? from : m.group(3) == null ? Integer.MAX_VALUE : Integer.parseInt(m.group(3));
            found.add(new int[] {Math.min(from, to), Math.max(from, to)});
        }
        return found;
    }

    static boolean in(List<int[]> ranges, int number) {
        if (ranges == null) {
            return true;
        }
        for (int[] each : ranges) {
            if (number >= each[0] && number <= each[1]) {
                return true;
            }
        }
        return false;
    }

    /** Names of biomes go without case, spaces and lines between their words. */
    static String plain(String biome) {
        String name = biome.toLowerCase(Locale.ROOT);
        return (name.startsWith("minecraft:") ? name.substring(10) : name).replaceAll("[ _]", "");
    }

    /** Whether one of the names is among the words, which an exclamation mark at the start turns around. */
    static boolean among(String[] words, String... names) {
        if (words == null) {
            return true;
        }
        boolean not = words[0].startsWith("!");
        for (int i = 0; i < words.length; i++) {
            String word = i == 0 && not ? words[0].substring(1) : words[i];
            for (String name : names) {
                if (plain(word).equals(plain(name))) {
                    return !not;
                }
            }
        }
        return not;
    }

    /** Whether a text is what a rule wants: as it is, or with `pattern:`, `ipattern:`, `regex:` or `iregex:`. */
    static boolean says(String rule, String text) {
        if (rule == null) {
            return true;
        }
        if (rule.startsWith("!")) {
            return !says(rule.substring(1), text);
        }
        if (rule.startsWith("exists:")) {
            return rule.endsWith("true") == (text != null);
        }
        if (text == null) {
            return false;
        }
        int colon = rule.indexOf(':');
        String kind = colon < 0 ? "" : rule.substring(0, colon);
        String rest = rule.substring(colon + 1);
        int loose = kind.startsWith("i") ? Pattern.CASE_INSENSITIVE | Pattern.UNICODE_CASE : 0;
        if (kind.equals("regex") || kind.equals("iregex")) {
            return Pattern.compile(rest, loose | Pattern.DOTALL).matcher(text).matches();
        }
        if (kind.equals("pattern") || kind.equals("ipattern")) {
            String wild = "\\Q" + rest.replace("*", "\\E.*\\Q").replace("?", "\\E.\\Q") + "\\E";
            return Pattern.compile(wild, loose | Pattern.DOTALL).matcher(text).matches();
        }
        return rule.equals(text);
    }
}
