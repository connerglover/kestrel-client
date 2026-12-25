package kestrel;

import com.mojang.blaze3d.platform.GlStateManager;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Properties;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.ClientTickTracker;
import net.minecraft.client.texture.TextureManager;
import net.minecraft.entity.Entity;
import net.minecraft.util.Identifier;
import net.minecraft.util.math.BlockPos;
import net.minecraft.world.World;
import net.minecraft.world.biome.Biome;
import org.lwjgl.opengl.GL11;

/**
 * Skies that a resource pack brings in the files that OptiFine and MCPatcher read, for
 * the game's own sky. Written from the public description of those files.
 */
public final class Skies {
    private static final int DAY = 24000;
    private static final Identifier END = new Identifier("textures/environment/end_sky.png");
    private static final Pattern RANGE = Pattern.compile("\\(?(-?\\d+)\\)?(?:-\\(?(-?\\d+)\\)?)?");
    private static final List<String> WAYS = Arrays.asList("add", "subtract", "multiply", "dodge", "burn", "screen",
            "replace", "overlay", "alpha");
    /**
     * Where the corners of each part of the picture are, from its top left one and then
     * clockwise. The parts are down, up and south, and below them west, north and east.
     */
    private static final int[][] CORNERS = {
        {-1, -1, -1, 1, -1, -1, 1, -1, 1, -1, -1, 1},
        {-1, 1, 1, 1, 1, 1, 1, 1, -1, -1, 1, -1},
        {1, 1, 1, -1, 1, 1, -1, -1, 1, 1, -1, 1},
        {-1, 1, 1, -1, 1, -1, -1, -1, -1, -1, -1, 1},
        {-1, 1, -1, 1, 1, -1, 1, -1, -1, -1, -1, -1},
        {1, 1, -1, 1, 1, 1, 1, -1, 1, 1, -1, -1},
    };

    private static final class Layer {
        Identifier picture;
        String way;
        /** When it comes and goes, or null if it always shows. */
        int[] times;
        boolean turns;
        float speed;
        float[] axis;
        List<int[]> days;
        int loop;
        Set<String> weather;
        Set<String> biomes;
        List<int[]> heights;
        float pace;
        /** How well the place fits, which changes a little at a time. */
        float here = -1;
        long seen;
    }

    private static List<Layer> layers;
    /** The same for the End, whose skies the packs keep in a folder of their own. */
    private static List<Layer> end;
    /** What a pack wants instead of the sun and the moon, or null. */
    private static Layer sun;
    private static Layer moon;

    private Skies() {}

    /** The packs may have changed. */
    static void forget() {
        layers = null;
    }

    private static void ready(MinecraftClient client) {
        if (layers == null) {
            layers = read(client, "world0/");
            end = read(client, "world1/");
            sun = body(client, "sun");
            moon = body(client, "moon_phases");
        }
    }

    /** Instead of the sky of the End, if a pack has one. */
    public static boolean ended() {
        MinecraftClient client = MinecraftClient.getInstance();
        ready(client);
        World world = client.world;
        Entity eye = client.getCameraEntity();
        if (end.isEmpty() || world == null || eye == null) {
            return false;
        }
        GlStateManager.disableFog();
        GlStateManager.disableAlphaTest();
        GlStateManager.disableBlend();
        GlStateManager.depthMask(false);
        GlStateManager.enableTexture();
        // The pack's layers lie over Minecraft's own sky, a picture 16 times across each side.
        client.getTextureManager().bindTexture(END);
        GlStateManager.color(40 / 255f, 40 / 255f, 40 / 255f, 1);
        sides(16, 16, false);
        for (Layer each : end) {
            float seen = seen(each, world, eye, 0, 0);
            if (seen > 0.001f) {
                draw(client, each, seen, turned(world.getTimeOfDay(), 0));
            }
        }
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        GlStateManager.color(1, 1, 1, 1);
        GlStateManager.depthMask(true);
        GlStateManager.enableAlphaTest();
        return true;
    }

    /** The game is about to draw the sun, with the sky turned to where it is. */
    static void draw(MinecraftClient client) {
        ready(client);
        World world = client.world;
        Entity eye = client.getCameraEntity();
        if (layers.isEmpty() || world == null || eye == null || world.dimension.getType() != 0) {
            return;
        }
        float part = Reach.<ClientTickTracker>get(client, MinecraftClient.class, "Y").tickDelta;
        float sun = world.getSkyAngle(part);
        float rain = world.getRainGradient(part);
        GlStateManager.pushMatrix();
        GlStateManager.rotate(-sun * 360, 1, 0, 0);
        GlStateManager.rotate(90, 0, 1, 0);
        for (Layer each : layers) {
            float seen = seen(each, world, eye, rain, world.getThunderGradient(part));
            if (seen > 0.001f) {
                draw(client, each, seen, turned(world.getTimeOfDay(), sun));
            }
        }
        GlStateManager.popMatrix();
        usual(1 - rain);
    }

    /** How often the sky went around since the world began. */
    private static double turned(long time, float sun) {
        // It starts anew at noon.
        return Math.floor((time + 18000) / (double) DAY) + sun;
    }

    private static float seen(Layer l, World world, Entity eye, float rain, float thunder) {
        // Rain gets thunder's part when it storms.
        float weather = (l.weather.contains("clear") ? 1 - rain : 0) + (l.weather.contains("rain") ? rain - thunder : 0)
                + (l.weather.contains("thunder") ? thunder : 0);
        long time = world.getTimeOfDay();
        if (l.days != null && !in(l.days, (int) ((time / DAY % l.loop + l.loop) % l.loop))) {
            return 0;
        }
        float fits = 1;
        if (l.biomes != null || l.heights != null) {
            BlockPos at = new BlockPos(eye);
            Biome biome = l.biomes == null ? null : world.getBiome(at);
            fits = (biome == null || l.biomes.contains(plain(biome.name)) || l.biomes.contains("" + biome.id))
                    && (l.heights == null || in(l.heights, at.getY())) ? 1 : 0;
        }
        long now = System.nanoTime();
        float step = l.pace <= 0 ? 1 : (now - l.seen) / 1e9f / l.pace;
        l.here = l.here < 0 ? fits : l.here + Math.max(-step, Math.min(step, fits - l.here));
        l.seen = now;
        return Math.max(0, Math.min(1, weather)) * l.here * shown(l.times, (int) ((time % DAY + DAY) % DAY));
    }

    /** How much of a layer shows at a time of day. */
    static float shown(int[] times, int now) {
        if (times == null) {
            return 1;
        }
        int in = after(times[0], times[1]);
        int out = after(times[2], times[3]);
        int since = after(times[0], now);
        if (since < in) {
            return since / (float) in;
        }
        if (since <= after(times[0], times[2])) {
            return 1;
        }
        int left = after(now, times[3]);
        return left < out ? left / (float) out : 0;
    }

    private static int after(int from, int to) {
        return ((to - from) % DAY + DAY) % DAY;
    }

    private static boolean in(List<int[]> ranges, int number) {
        for (int[] each : ranges) {
            if (number >= each[0] && number <= each[1]) {
                return true;
            }
        }
        return false;
    }

    private static void draw(MinecraftClient client, Layer l, float seen, double turned) {
        blend(l.way, seen);
        client.getTextureManager().bindTexture(l.picture);
        GlStateManager.pushMatrix();
        if (l.turns) {
            double turn = turned * l.speed;
            GlStateManager.rotate((float) ((turn - Math.floor(turn)) * 360), l.axis[0], l.axis[1], l.axis[2]);
        }
        sides(1 / 3f, 1 / 2f, true);
        GlStateManager.popMatrix();
    }

    /** A box around the camera. Each side shows this much of the picture, or a part of its own. */
    private static void sides(float wide, float high, boolean parts) {
        GL11.glBegin(GL11.GL_QUADS);
        for (int part = 0; part < 6; part++) {
            int[] at = CORNERS[part];
            // The game leaves out what is seen from behind, so they go the other way around.
            for (int i = 3; i >= 0; i--) {
                float right = i == 1 || i == 2 ? 1 : 0;
                float down = i > 1 ? 1 : 0;
                GL11.glTexCoord2f(((parts ? part % 3 : 0) + right) * wide, ((parts ? part / 3 : 0) + down) * high);
                GL11.glVertex3f(at[i * 3] * 100, at[i * 3 + 1] * 100, at[i * 3 + 2] * 100);
            }
        }
        GL11.glEnd();
    }

    /** Draw a pack's sun or moon, and leave nothing of the game's to see. */
    private static void body(MinecraftClient client, Layer l, boolean day) {
        World world = client.world;
        float clear = 1 - world.getRainGradient(Reach.<ClientTickTracker>get(client, MinecraftClient.class, "Y").tickDelta);
        blend(l.way, clear);
        client.getTextureManager().bindTexture(l.picture);
        int phase = world.getMoonPhase();
        float size = day ? 30 : 20;
        float up = day ? 100 : -100;
        // The moon's picture has its eight shapes in two rows, and is seen from the other side.
        float left = day ? 0 : phase % 4 / 4f;
        float top = day ? 0 : phase / 4 % 2 / 2f;
        float wide = day ? 1 : 1 / 4f;
        float high = day ? 1 : 1 / 2f;
        GL11.glBegin(GL11.GL_QUADS);
        for (int i = 0; i < 4; i++) {
            float across = i == 1 || i == 2 ? 1 : 0;
            float down = i > 1 ? 1 : 0;
            float z = day ? down * 2 - 1 : 1 - down * 2;
            GL11.glTexCoord2f(left + (day ? across : 1 - across) * wide, top + (day ? down : 1 - down) * high);
            GL11.glVertex3f((across * 2 - 1) * size, up, z * size);
        }
        GL11.glEnd();
        usual(0);
    }

    /** What the game set before the sun, with this much of it to see. */
    private static void usual(float seen) {
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(770, 1, 1, 0);
        GlStateManager.color(1, 1, 1, seen);
    }

    private static void blend(String way, float seen) {
        GlStateManager.enableBlend();
        // Most ways don't use how clear a picture is, so its colors get weaker instead.
        float color = seen;
        if (way.equals("replace")) {
            GlStateManager.disableBlend();
            color = 1;
        } else if (way.equals("alpha")) {
            GlStateManager.blendFunc(GL11.GL_SRC_ALPHA, GL11.GL_ONE_MINUS_SRC_ALPHA);
            color = 1;
        } else if (way.equals("subtract")) {
            // Not what the name says, but what packs were made with.
            GlStateManager.blendFunc(GL11.GL_ONE_MINUS_DST_COLOR, GL11.GL_ZERO);
        } else if (way.equals("multiply")) {
            GlStateManager.blendFunc(GL11.GL_DST_COLOR, GL11.GL_ONE_MINUS_SRC_ALPHA);
        } else if (way.equals("dodge")) {
            GlStateManager.blendFunc(GL11.GL_ONE, GL11.GL_ONE);
        } else if (way.equals("burn")) {
            GlStateManager.blendFunc(GL11.GL_ZERO, GL11.GL_ONE_MINUS_SRC_COLOR);
        } else if (way.equals("screen")) {
            GlStateManager.blendFunc(GL11.GL_ONE, GL11.GL_ONE_MINUS_SRC_COLOR);
        } else if (way.equals("overlay")) {
            GlStateManager.blendFunc(GL11.GL_DST_COLOR, GL11.GL_SRC_COLOR);
        } else {
            GlStateManager.blendFunc(GL11.GL_SRC_ALPHA, GL11.GL_ONE);
            color = 1;
        }
        GlStateManager.color(color, color, color, seen);
    }

    // The files

    private static Layer body(MinecraftClient client, String name) {
        for (String folder : new String[] {"mcpatcher/sky/world0/", "optifine/sky/world0/"}) {
            InputStream from = open(client, new Identifier(folder + name + ".properties"));
            if (from == null) {
                continue;
            }
            try {
                Properties p = load(from);
                if (p.getProperty("source") == null) {
                    // Without a picture of its own, only the way it is laid over the sky changes.
                    p.setProperty("source", "textures/environment/" + name + ".png");
                }
                return layer(client, p, folder, folder + name);
            } catch (Exception problem) {
                Hooks.say("Left out " + folder + name + ". " + problem);
            }
        }
        return null;
    }

    private static Properties load(InputStream from) throws IOException {
        try {
            Properties p = new Properties();
            p.load(from);
            return p;
        } finally {
            from.close();
        }
    }

    private static List<Layer> read(MinecraftClient client, String world) {
        List<Layer> all = new ArrayList<Layer>();
        for (String folder : new String[] {"mcpatcher/sky/" + world, "optifine/sky/" + world}) {
            if (!all.isEmpty()) {
                break; // Packs for several versions have the same files in both places.
            }
            // Some packs start with 0 and some with 1.
            for (int i = 0, missing = 0; missing < 10; i++) {
                String file = folder + "sky" + i;
                InputStream from = open(client, new Identifier(file + ".properties"));
                if (from == null) {
                    missing++;
                    continue;
                }
                missing = 0;
                try {
                    all.add(layer(client, load(from), folder, file));
                } catch (Exception problem) {
                    Hooks.say("Left out " + file + ". " + problem);
                }
            }
        }
        if (!all.isEmpty()) {
            Hooks.say("Skies: " + all.size() + " layers from resource packs.");
        }
        return all;
    }

    private static InputStream open(MinecraftClient client, Identifier id) {
        try {
            return client.getResourceManager().getResource(id).getInputStream();
        } catch (IOException missing) {
            return null;
        }
    }

    private static Layer layer(MinecraftClient client, Properties p, String folder, String file) throws IOException {
        Layer l = new Layer();
        l.picture = place(p.getProperty("source", "").trim(), folder, file);
        InputStream there = open(client, l.picture);
        if (there == null) {
            throw new IOException(l.picture + " is missing");
        }
        there.close();
        l.way = word(p, "blend", "add");
        if (!WAYS.contains(l.way)) {
            throw new IOException("Unknown blend " + l.way);
        }
        l.times = times(p);
        l.turns = !word(p, "rotate", "true").equals("false");
        l.speed = Float.parseFloat(word(p, "speed", "1"));
        String[] axis = word(p, "axis", "0 0 1").split("\\s+");
        l.axis = new float[] {Float.parseFloat(axis[0]), Float.parseFloat(axis[1]), Float.parseFloat(axis[2])};
        if (l.axis[0] == 0 && l.axis[1] == 0 && l.axis[2] == 0) {
            throw new IOException("Its axis has no direction");
        }
        l.days = ranges(p, "days");
        l.loop = Math.max(1, Integer.parseInt(word(p, "daysLoop", "8")));
        l.weather = new HashSet<String>(Arrays.asList(word(p, "weather", "clear").split("[\\s|]+")));
        String biomes = word(p, "biomes", "");
        if (!biomes.isEmpty()) {
            l.biomes = new HashSet<String>();
            for (String biome : biomes.split("\\s+")) {
                l.biomes.add(plain(biome));
            }
        }
        l.heights = ranges(p, "heights");
        l.pace = Float.parseFloat(word(p, "transition", "1"));
        return l;
    }

    private static String word(Properties p, String name, String usual) {
        String text = p.getProperty(name, "").trim().toLowerCase(Locale.ROOT);
        return text.isEmpty() ? usual : text;
    }

    private static String plain(String biome) {
        String name = biome.toLowerCase(Locale.ROOT);
        return (name.startsWith("minecraft:") ? name.substring(10) : name).replaceAll("[ _]", "");
    }

    private static Identifier place(String source, String folder, String file) {
        String path = source.isEmpty() ? file : source;
        if (path.startsWith("./")) {
            path = folder + path.substring(2);
        } else if (path.startsWith("~/")) {
            path = folder.substring(0, folder.indexOf('/') + 1) + path.substring(2);
        } else if (path.startsWith("/")) {
            path = path.substring(1);
        } else if (path.startsWith("assets/minecraft/")) {
            path = path.substring(17);
        }
        return new Identifier(path.endsWith(".png") ? path : path + ".png");
    }

    /** When it starts and ends to come, and starts and ends to go, or null without times. */
    private static int[] times(Properties p) throws IOException {
        int[] all = new int[4];
        String[] names = {"startFadeIn", "endFadeIn", "startFadeOut", "endFadeOut"};
        int known = 0;
        for (int i = 0; i < 4; i++) {
            String[] text = word(p, names[i], "").split(":");
            if (text.length == 2) {
                // A day of the game starts at six.
                int minutes = Integer.parseInt(text[0]) * 60 + Integer.parseInt(text[1]);
                all[i] = after(6000, minutes * 1000 / 60);
                known |= 1 << i;
            }
        }
        if ((known & 11) != 11) {
            if ((known & 11) == 0) {
                return null;
            }
            throw new IOException("Some of its times are missing");
        }
        if ((known & 4) == 0) {
            all[2] = after(after(all[0], all[1]), all[3]);
        }
        return all;
    }

    private static List<int[]> ranges(Properties p, String name) {
        String text = word(p, name, "");
        if (text.isEmpty()) {
            return null;
        }
        List<int[]> all = new ArrayList<int[]>();
        Matcher m = RANGE.matcher(text);
        while (m.find()) {
            int from = Integer.parseInt(m.group(1));
            all.add(new int[] {from, m.group(2) == null ? from : Integer.parseInt(m.group(2))});
        }
        return all;
    }

    /** Instead of the game's own call that takes the picture of the sun or moon. */
    static void bind(Object textures, Object picture) {
        MinecraftClient client = MinecraftClient.getInstance();
        boolean day = ((Identifier) picture).getPath().endsWith("/sun.png");
        if (day || ((Identifier) picture).getPath().endsWith("/moon_phases.png")) {
            if (day) {
                draw(client);
            }
            Layer own = day ? sun : moon;
            if (own != null) {
                body(client, own, day);
            } else if (!day && sun != null) {
                usual(1 - client.world.getRainGradient(Reach.<ClientTickTracker>get(client, MinecraftClient.class, "Y").tickDelta));
            }
        }
        ((TextureManager) textures).bindTexture((Identifier) picture);
    }
}
