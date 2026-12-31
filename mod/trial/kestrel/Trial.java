package kestrel;

import java.awt.image.BufferedImage;
import java.io.File;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.util.Arrays;
import javax.imageio.ImageIO;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.GameMenuScreen;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.world.level.LevelGeneratorType;
import net.minecraft.world.level.LevelInfo;
import org.lwjgl.BufferUtils;
import org.lwjgl.opengl.GL11;

/**
 * Plays by itself: makes a world, saves pictures of the HUD and menu, measures
 * frames and quits. Set -Dkestrel.trial=FOLDER on a test build.
 */
public final class Trial implements Runnable {
    private final File folder;
    private int step;
    private long since = System.nanoTime();
    private long builds;
    private int calm;
    private long last;
    private final long[] times = new long[200000];
    private int count;

    private Trial(File folder) {
        this.folder = folder;
    }

    public static void start() {
        String folder = System.getProperty("kestrel.trial");
        if (folder != null) {
            Hooks.after = new Trial(new File(folder));
        }
    }

    /** Every two seconds, write what the game's thread was doing most often. */
    private static boolean[] worlds = new boolean[2];
    private static void watch(final Thread game, final File to) {
        Thread watcher = new Thread("Trial watch") {
            @Override
            public void run() {
                try (java.io.PrintWriter out = new java.io.PrintWriter(to, "UTF-8")) {
                    for (int round = 0;; round++) {
                        java.util.Map<String, Integer> seen = new java.util.HashMap<String, Integer>();
                        for (int i = 0; i < 400; i++) {
                            Thread.sleep(5);
                            StringBuilder line = new StringBuilder();
                            StackTraceElement[] calls = game.getStackTrace();
                            for (int c = 0; c < Math.min(6, calls.length); c++) {
                                String owner = calls[c].getClassName();
                                line.append(owner.substring(owner.lastIndexOf('.') + 1)).append('.')
                                        .append(calls[c].getMethodName()).append(':')
                                        .append(calls[c].getLineNumber()).append("  ");
                            }
                            Integer had = seen.get(line.toString());
                            seen.put(line.toString(), had == null ? 1 : had + 1);
                        }
                        out.println("Round " + round + ", " + MinecraftClient.getCurrentFps() + " FPS");
                        java.util.List<java.util.Map.Entry<String, Integer>> list =
                                new java.util.ArrayList<java.util.Map.Entry<String, Integer>>(seen.entrySet());
                        java.util.Collections.sort(list, (a, b) -> b.getValue() - a.getValue());
                        for (int i = 0; i < Math.min(9, list.size()); i++) {
                            out.println("  " + list.get(i).getValue() + "  " + list.get(i).getKey());
                        }
                        out.flush();
                    }
                } catch (Exception stopped) {
                    Hooks.say("Trial watch stopped. " + stopped);
                }
            }
        };
        watcher.setDaemon(true);
        watcher.start();
    }

    private void next() {
        step++;
        count = 0;
        work = java.lang.management.ManagementFactory.getThreadMXBean().getCurrentThreadCpuTime();
        since = System.nanoTime();
    }

    private void picture(MinecraftClient client, String name) {
        int w = client.width;
        int h = client.height;
        ByteBuffer b = BufferUtils.createByteBuffer(w * h * 4);
        GL11.glReadPixels(0, 0, w, h, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, b);
        BufferedImage image = new BufferedImage(w, h, BufferedImage.TYPE_INT_RGB);
        for (int y = 0; y < h; y++) {
            for (int x = 0; x < w; x++) {
                int i = (x + (h - 1 - y) * w) * 4;
                image.setRGB(x, y, (b.get(i) & 255) << 16 | (b.get(i + 1) & 255) << 8 | b.get(i + 2) & 255);
            }
        }
        try {
            ImageIO.write(image, "png", new File(folder, name + ".png"));
        } catch (Exception e) {
            Hooks.say("No picture. " + e);
        }
        Hooks.say("Trial picture " + name + ", OpenGL error " + GL11.glGetError());
    }

    private long work;

    /** Every picture until "film" comes again, as raw colors, with the milliseconds of each. Use a small window. */
    private java.io.OutputStream film;
    private java.io.PrintWriter filmed;

    private void film(MinecraftClient client) {
        ByteBuffer b = BufferUtils.createByteBuffer(client.width * client.height * 4);
        GL11.glReadPixels(0, 0, client.width, client.height, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, b);
        byte[] all = new byte[b.remaining()];
        b.get(all);
        try {
            film.write(all);
        } catch (java.io.IOException e) {
            Hooks.say("No film. " + e);
        }
        filmed.println(System.nanoTime() / 1000000);
    }

    /** Ways to draw that take turns, so that whatever else the computer does hits all of them. */
    private int[] mix;
    private java.util.List<Integer>[][] mixed;
    private int turn;
    private long turned;

    private static double middle(java.util.List<Integer> all) {
        java.util.Collections.sort(all);
        return all.isEmpty() ? 0 : all.get(all.size() / 2) / 1e6;
    }

    private float spin;
    private long spun;

    private void measure(String name) {
        long[] all = Arrays.copyOf(times, count);
        Arrays.sort(all);
        if (count > 0) {
            long busy = java.lang.management.ManagementFactory.getThreadMXBean().getCurrentThreadCpuTime() - work;
            Hooks.say(String.format("Trial %s: %d frames, %.0f a second, middle %.3f ms, slowest 1%% %.3f ms, the game's thread %.3f ms",
                    name, count, count / (Arrays.stream(all).sum() / 1e9), all[count / 2] / 1e6, all[count * 99 / 100] / 1e6, busy / 1e6 / count));
        }
    }

    @Override
    public void run() {
        MinecraftClient client = MinecraftClient.getInstance();
        long now = System.nanoTime();
        if (count < times.length && last != 0) {
            times[count++] = now - last;
        }
        if (mix != null && last != 0) {
            // Time after a change isn't counted, because the frame may be of either kind.
            if (now - turned > 20000000L) {
                mixed[turn][Between.between ? 1 : 0].add((int) (now - last));
            }
            if (now - turned > 200000000L) {
                turn = (turn + 1) % mix.length;
                turned = now;
                Between.on = (mix[turn] & 1) == 0;
                Crowd.off = (mix[turn] & 2) != 0;
                Thread.currentThread().setPriority((mix[turn] & 4) == 0 ? Thread.MAX_PRIORITY : Thread.NORM_PRIORITY);
            }
        }
        last = now;
        double seconds = (now - since) / 1e9;
        client.options.pauseOnLostFocus = false;
        if (film != null) {
            film(client);
        }
        if (spin != 0 && client.player != null) {
            // As a player who looks around all the time.
            client.player.yaw = client.player.prevYaw = (float) (spin * (now - spun) / 1e9 % 360);
        }
        if (System.getProperty("kestrel.menus") != null) {
            menus(client, seconds);
            return;
        }
        if (Hooks.opening) {
            return; // The step that opened it isn't over yet.
        }
        switch (step) {
            case 0:
                // Out of the way of whoever is using this computer, and of their input.
                aside();
                if (seconds > 1) {
                    client.options.vsync = false;
                    org.lwjgl.opengl.Display.setVSyncEnabled(false);
                    client.options.maxFramerate = 260;
                    String name = System.getProperty("kestrel.name", "trial-" + System.currentTimeMillis());
                    client.startIntegratedServer(name, name,
                            new LevelInfo(Long.getLong("kestrel.seed", 12345), LevelInfo.GameMode.CREATIVE,
                                    System.getProperty("kestrel.layers") == null, false,
                                    LevelGeneratorType.getTypeFromName(System.getProperty("kestrel.type", "default")))
                                    .setGeneratorOptions(System.getProperty("kestrel.layers", "")).enableCommands());
                    next();
                }
                break;
            case 1:
                if (client.player != null && client.currentScreen == null) {
                    // The game leaves out whoever this says yes to.
                    if (!Free.main(client.player) || Free.main(new net.minecraft.entity.player.OtherClientPlayerEntity(
                            client.world, client.getSession().getProfile()))) {
                        throw new IllegalStateException("Other players aren't drawn");
                    }
                    next();
                }
                break;
            case 2:
                if (System.getProperty("kestrel.build") != null && !built) {
                    client.options.viewDistance = 12;
                    if (!there && seconds > 3) {
                        there = true;
                        client.player.sendChatMessage("/tp @p 0 64 0");
                    }
                    if (seconds > 18) {
                        build(client);
                    }
                    since = built ? now : since;
                    break;
                }
                if (seconds > 6 && System.getProperty("kestrel.views") != null) {
                    step = 1000;
                    since = now;
                } else if (seconds > 6 && System.getProperty("kestrel.scenes") != null) {
                    step = 20;
                    since = now;
                } else if (seconds > 6) {
                    count = 0;
                    work = java.lang.management.ManagementFactory.getThreadMXBean().getCurrentThreadCpuTime();
                    KeyBinding.setKeyPressed(client.options.leftKey.getCode(), true);
                    next();
                }
                break;
            case 3:
                if (seconds > 3) {
                    measure("HUD on");
                    picture(client, "hud");
                    KeyBinding.setKeyPressed(client.options.leftKey.getCode(), false);
                    client.options.hudHidden = System.getProperty("kestrel.hud") == null;
                    next();
                }
                break;
            case 4:
                if (seconds > 3) {
                    measure("HUD off");
                    client.options.hudHidden = false;
                    client.setScreen(new GameMenuScreen());
                    Hooks.say("Trial menu is " + client.currentScreen.getClass().getName());
                    next();
                }
                break;
            case 5:
                if (seconds > 3) {
                    measure("menu");
                    picture(client, "menu");
                    // Tab to Settings, open it and look at it before leaving.
                    for (int key : new int[] {15, 15, 28}) {
                        press(key, 0, 0);
                    }
                    next();
                }
                break;
            case 6:
                if (seconds > 1) {
                    picture(client, "settings");
                    press(1, 0, 0);
                    next();
                }
                break;
            case 7:
                if (seconds > 0.3) {
                    // Escape, the way the keyboard would send it.
                    press(1, 0, 0);
                    next();
                }
                break;
            case 8:
                if (seconds > 1) {
                    Hooks.say("Trial after Escape the screen is " + client.currentScreen);
                    client.scheduleStop();
                    next();
                }
                break;
            default:
                if (step >= 1000) {
                    views(client, seconds);
                } else if (step >= 20) {
                    scenes(client, seconds);
                }
                break;
        }
    }

    /** A hidden screen, as Linux has them, disturbs nobody. */
    private static void aside() {
        if (System.getProperty("os.name").startsWith("Windows")) {
            org.lwjgl.opengl.Display.setLocation(-4000, 100);
        }
    }

    private static void press(int code, int ctrl, int letter) {
        Hooks.key(MinecraftClient.getInstance(), code, (char) letter, false, ctrl != 0);
    }

    /** Whether the chunks that Near holds are the ones in the game's own list. */
    private static void chunks(MinecraftClient client) {
        Class<?> in = net.minecraft.world.chunk.ClientChunkProvider.class;
        Object all = client.world.getChunkProvider();
        net.minecraft.util.collection.LongObjectStorage<?> list = Reach.get(all, in, "c");
        Object[] held = Reach.get(all, in, "kestrel");
        int same = 0;
        int wrong = 0;
        int out = 0;
        int far = Terrain.distance(client.options.viewDistance);
        for (Object each : held == null ? new Object[0] : held) {
            if (each != null) {
                net.minecraft.world.chunk.Chunk chunk = (net.minecraft.world.chunk.Chunk) each;
                boolean right = list.get(net.minecraft.util.math.ChunkPos.getIdFromCoords(chunk.chunkX, chunk.chunkZ)) == each;
                same += right ? 1 : 0;
                out += Math.abs(chunk.chunkX - client.player.chunkX) > far
                        || Math.abs(chunk.chunkZ - client.player.chunkZ) > far ? 1 : 0;
                wrong += right ? 0 : 1;
            }
        }
        Hooks.say("Trial chunks: " + same + " held of " + list.getUsedEntriesCount() + ", " + wrong + " wrong, " + out + " outside, terrain to "
                + far + " of " + client.options.viewDistance + " in "
                + Terrain.storage.chunks.length + " sections, " + Terrain.count + " in view");
    }

    private final StringBuilder swings = new StringBuilder();
    private String swung;
    private java.util.List<String> steps;
    private int read;

    static void swaps(String kind) throws Exception {
        int n = 4000;
        long[] took = new long[n];
        long[] in = new long[n];
        long from = System.nanoTime();
        for (int i = 0; i < n; i++) {
            long a = System.nanoTime();
            if (kind.contains("clear")) {
                GL11.glClear(GL11.GL_COLOR_BUFFER_BIT);
            }
            if (kind.contains("flush")) {
                GL11.glFlush();
            }
            if (kind.contains("finish")) {
                GL11.glFinish();
            }
            if (kind.contains("pause")) {
                while (System.nanoTime() - a < 60000) { }
            }
            long b = System.nanoTime();
            org.lwjgl.opengl.Display.swapBuffers();
            long c = System.nanoTime();
            took[i] = c - a;
            in[i] = c - b;
        }
        double all = (System.nanoTime() - from) / 1e9;
        Arrays.sort(took);
        Arrays.sort(in);
        Hooks.say(String.format("Swaps %s: %.0f a second, middle %.3f ms, in swap %.3f ms, slowest 1%% %.3f", kind, n / all, took[n / 2] / 1e6, in[n / 2] / 1e6, took[n * 99 / 100] / 1e6));
    }

    /** Follow the steps in a file, one on each line. */
    private void menus(MinecraftClient client, double seconds) {
        try {
            if (step == 0) {
                aside();
                client.options.setSoundVolume(net.minecraft.client.sound.SoundCategory.MASTER, 0);
            }
            // Not for every frame, which is time that the measured game wouldn't take.
            if (steps == null || read != step) {
                steps = java.nio.file.Files.readAllLines(new File(System.getProperty("kestrel.menus")).toPath(),
                        java.nio.charset.StandardCharsets.UTF_8);
                read = step;
            }
            java.util.List<String> all = steps;
            if (step >= all.size()) {
                client.scheduleStop();
                return;
            }
            String line = all.get(step).trim();
            String[] words = line.split(" ");
            String rest = line.substring(Math.min(line.length(), words[0].length() + 1));
            if (Hooks.opening && !words[0].equals("opening")) {
                return;
            }
            if (words[0].equals("wait")) {
                if (seconds < Double.parseDouble(words[1])) {
                    return;
                }
            } else if (words[0].equals("watch")) {
                watch(Thread.currentThread(), new File(folder, "stacks.txt"));
            } else if (words[0].equals("start")) {
                client.startIntegratedServer(rest, rest, new LevelInfo(12345, LevelInfo.GameMode.CREATIVE, false, false,
                        LevelGeneratorType.getTypeFromName("flat"))
                        .setGeneratorOptions(System.getProperty("kestrel.layers", "")).enableCommands());
            } else if (words[0].equals("land")) {
                // Hills, trees and caves instead of a plain. "land SEED hard" gives a player one life.
                boolean hard = words.length > 2;
                client.startIntegratedServer(words[1], words[1], new LevelInfo(Long.parseLong(words[1]),
                        hard ? LevelInfo.GameMode.SURVIVAL : LevelInfo.GameMode.CREATIVE,
                        true, hard, LevelGeneratorType.DEFAULT).enableCommands());
            } else if (words[0].equals("world")) {
                // Until a world is open and shown, also to a player who was saved dead.
                if (client.player == null || client.currentScreen != null
                        && !(client.currentScreen instanceof MenuScreen
                                && ((MenuScreen) client.currentScreen).kind == MenuScreen.DEAD)) {
                    return;
                }
            } else if (words[0].equals("click")) {
                int button = words.length > 3 ? Integer.parseInt(words[3]) : 0;
                for (int down = 1; down >= 0; down--) {
                    Hooks.mouse(client, Integer.parseInt(words[1]), Integer.parseInt(words[2]), button, down == 1, 0);
                }
            } else if (words[0].equals("move")) {
                Hooks.mouse(client, Integer.parseInt(words[1]), Integer.parseInt(words[2]), -1, false, 0);
            } else if (words[0].equals("hold")) {
                Hooks.mouse(client, Views.mouseX, Views.mouseY, words.length > 2 ? Integer.parseInt(words[2]) : 0,
                        words[1].equals("1"), 0);
            } else if (words[0].equals("shift")) {
                Boxes.pretend = words[1].equals("1");
            } else if (words[0].equals("wheel")) {
                Hooks.mouse(client, Views.mouseX, Views.mouseY, -1, false,
                        Math.round(Float.parseFloat(words[1]) * 120));
            } else if (words[0].equals("key")) {
                press(Integer.parseInt(words[1]), 0, 0);
            } else if (words[0].equals("ctrl")) {
                press(Integer.parseInt(words[1]), 1, 0);
            } else if (words[0].equals("type")) {
                for (char c : rest.toCharArray()) {
                    press(0, 0, c);
                }
            } else if (words[0].equals("same")) {
                same(client, words[1]);
            } else if (words[0].equals("heard")) {
                Requests.heard(client, Integer.parseInt(words[1]));
            } else if (words[0].equals("chat")) {
                client.player.sendChatMessage(rest);
            } else if (words[0].equals("cui")) {
                Cut.say(rest);
            } else if (words[0].equals("tap")) {
                net.minecraft.client.option.KeyBinding.onKeyPressed(Integer.parseInt(words[1]));
            } else if (words[0].equals("press")) {
                Plugins.pretend = Integer.parseInt(words[1]);
            } else if (words[0].equals("turn")) {
                client.player.yaw = client.player.prevYaw = Float.parseFloat(words[1]);
                client.player.pitch = client.player.prevPitch = Float.parseFloat(words[2]);
            } else if (words[0].equals("look")) {
                Plugins.turn(client.player, Float.parseFloat(words[1]), Float.parseFloat(words[2]));
            } else if (words[0].equals("view")) {
                client.options.perspective = Integer.parseInt(words[1]);
            } else if (words[0].equals("inventory")) {
                client.setScreen(new net.minecraft.client.gui.screen.ingame.SurvivalInventoryScreen(client.player));
            } else if (words[0].equals("hand")) {
                client.player.inventory.selectedSlot = Integer.parseInt(words[1]);
            } else if (words[0].equals("credits")) {
                client.setScreen(new net.minecraft.client.gui.screen.CreditsScreen());
                if (words.length > 1) {
                    Reach.set(client.currentScreen, net.minecraft.client.gui.screen.CreditsScreen.class, "h",
                            Integer.parseInt(words[1]));
                }
            } else if (words[0].equals("opening")) {
                if (!Hooks.opening || words.length > 2 && seconds < Double.parseDouble(words[2])) {
                    return;
                }
                picture(client, words[1] + " way");
            } else if (words[0].equals("crowd")) {
                java.util.Map<java.util.UUID, Object> crowd = Reach.get(client.player.networkHandler,
                        net.minecraft.client.network.ClientPlayNetworkHandler.class, words[2]);
                String[] names = {"Alex", "Robin", "Mika", "Jo", "Sam", "Noor", "Eli", "Kit", "Ana", "Theo"};
                for (int i = 0; i < Integer.parseInt(words[1]); i++) {
                    com.mojang.authlib.GameProfile one = new com.mojang.authlib.GameProfile(
                            java.util.UUID.randomUUID(), names[i % 10] + (i < 10 ? "" : i));
                    net.minecraft.client.network.PlayerListEntry entry =
                            new net.minecraft.client.network.PlayerListEntry(one);
                    Reach.set(entry, net.minecraft.client.network.PlayerListEntry.class, "c", i * 97 % 1200);
                    crowd.put(one.getId(), entry);
                }
            } else if (words[0].equals("join")) {
                client.setScreen(new net.minecraft.client.gui.screen.ConnectScreen(
                        new net.minecraft.client.gui.screen.TitleScreen(), client,
                        new net.minecraft.client.network.ServerInfo("Test server", words[1], false)));
            } else if (words[0].equals("host")) {
                // Let another test game on this computer in, and write down where.
                client.getServer().setOnlineMode(false);
                client.getServer().setMotd("\u00a7bTest hub \u00a7fis open\n\u00a7eDouble coins until Sunday");
                String port = client.getServer().getPort(
                        net.minecraft.world.level.LevelInfo.GameMode.byName("creative"), true);
                try (java.io.FileWriter to = new java.io.FileWriter(words[1])) {
                    to.write("localhost:" + port);
                }
            } else if (words[0].equals("guest")) {
                // Keep that other game as a server.
                News.list().add(new net.minecraft.client.network.ServerInfo("Test hub",
                        new String(java.nio.file.Files.readAllBytes(java.nio.file.Paths.get(words[1])), "UTF-8"), false));
                News.list().saveFile();
                // Two players of one name would push each other out.
                for (java.lang.reflect.Field field : client.getClass().getDeclaredFields()) {
                    if (field.getType() == net.minecraft.client.util.Session.class) {
                        field.setAccessible(true);
                        field.set(client, new net.minecraft.client.util.Session("Guest1",
                                "00000000000000000000000000000001", "0", "legacy"));
                    }
                }
            } else if (words[0].equals("plugins")) {
                // What plugins.json says from now on. The game reads it again with the next menu.
                java.nio.file.Files.write(new File(client.runDirectory, "plugins.json").toPath(),
                        rest.getBytes(java.nio.charset.StandardCharsets.UTF_8));
            } else if (words[0].equals("loud")) {
                // Only where the sound goes into a file, with OpenAL's wave driver. Test games are muted.
                client.options.setSoundVolume(net.minecraft.client.sound.SoundCategory.MASTER, 1);
            } else if (words[0].equals("aim")) {
                Hooks.say("Trial aims at " + client.player.yaw + " " + client.player.pitch + " from " + client.player.x + " "
                        + client.player.z + ", slot " + client.player.inventory.selectedSlot + ", view " + client.options.perspective);
            } else if (words[0].equals("mark")) {
                new java.io.File(words[1]).createNewFile();
            } else if (words[0].equals("until")) {
                // Another test game says when.
                if (!new java.io.File(words[1]).exists()) {
                    return;
                }
            } else if (words[0].equals("riding")) {
                client.player.openRidingInventory();
            } else if (words[0].equals("slot") || words[0].equals("over")) {
                // Point at a slot, and click it with a button.
                int[] at = Views.middle(Views.SLOT, Integer.parseInt(words[1]));
                Hooks.mouse(client, at[0], at[1], -1, false, 0);
                for (int down = 1; words[0].equals("slot") && down >= 0; down--) {
                    Hooks.mouse(client, at[0], at[1], words.length > 2 ? Integer.parseInt(words[2]) : 0, down == 1, 0);
                }
            } else if (words[0].equals("say")) {
                client.setScreen(new net.minecraft.client.gui.screen.ChatScreen(rest));
            } else if (words[0].equals("swings")) {
                // How the hand moves, for some seconds. Needs the window's focus, which this window hasn't.
                client.focused = true;
                String now = client.player.handSwingTicks + (client.player.getUsedItem() != null ? "u" : "")
                        + (client.interactionManager.isBreakingBlock() ? "b" : "");
                if (!now.equals(swung)) {
                    swings.append(' ').append(now);
                    swung = now;
                }
                if (seconds < Double.parseDouble(words[1])) {
                    return;
                }
                Hooks.say("Trial swings:" + swings);
                swings.setLength(0);
            } else if (words[0].equals("use")) {
                // The block or animal in front of the player.
                net.minecraft.util.hit.BlockHitResult hit = client.result;
                if (hit != null && hit.entity != null) {
                    client.interactionManager.interactEntity(client.player, hit.entity);
                } else if (hit != null && hit.getBlockPos() != null) {
                    client.interactionManager.onRightClick(client.player, client.world,
                            client.player.inventory.getMainHandStack(), hit.getBlockPos(), hit.direction, hit.pos);
                }
            } else if (words[0].equals("item")) {
                client.interactionManager.interactItem(client.player, client.world,
                        client.player.inventory.getMainHandStack());
            } else if (words[0].equals("close")) {
                if (client.currentScreen instanceof net.minecraft.client.gui.screen.ingame.HandledScreen) {
                    // Also tells the server, so that a chest shuts.
                    client.player.closeHandledScreen();
                }
                client.setScreen(null);
            } else if (words[0].equals("down")) {
                net.minecraft.client.option.KeyBinding.setKeyPressed(Integer.parseInt(words[1]), words[2].equals("1"));
            } else if (words[0].equals("attack")) {
                for (Object one : client.world.loadedEntities) {
                    net.minecraft.entity.Entity e = (net.minecraft.entity.Entity) one;
                    if (e != client.player && e instanceof net.minecraft.entity.LivingEntity
                            && client.player.distanceTo(e) < 5) {
                        client.result = new net.minecraft.util.hit.BlockHitResult(e);
                        client.player.swingHand();
                        client.interactionManager.attackEntity(client.player, e);
                        break;
                    }
                }
            } else if (words[0].equals("kept")) {
                // As if this world were a server's.
                net.minecraft.client.network.ServerInfo server =
                        new net.minecraft.client.network.ServerInfo("Test server", words[1], false);
                java.lang.reflect.Method save = Place.class.getDeclaredMethod("save",
                        net.minecraft.client.world.ClientWorld.class, net.minecraft.client.network.ServerInfo.class);
                save.setAccessible(true);
                save.invoke(Place.here(client), client.world, server);
                News.list().add(server);
                News.list().saveFile();
            } else if (words[0].equals("rival")) {
                // Another player that only this game knows, some blocks ahead.
                net.minecraft.entity.player.OtherClientPlayerEntity rival =
                        new net.minecraft.entity.player.OtherClientPlayerEntity(client.world,
                                new com.mojang.authlib.GameProfile(java.util.UUID.randomUUID(), "Robin"));
                double way = Math.toRadians(client.player.yaw);
                double far = Double.parseDouble(words[1]);
                rival.updatePositionAndAngles(client.player.x - Math.sin(way) * far, client.player.y,
                        client.player.z + Math.cos(way) * far, client.player.yaw + 180, 0);
                client.world.addEntity(-77, rival);
                java.util.Map<java.util.UUID, Object> list = Reach.get(client.player.networkHandler,
                        net.minecraft.client.network.ClientPlayNetworkHandler.class, "i");
                list.put(rival.getUuid(), new net.minecraft.client.network.PlayerListEntry(rival.getGameProfile()));
            } else if (words[0].equals("rivals")) {
                // A match full of players: "rivals COUNT DISTANCE", and "glow" for enchanted ones.
                net.minecraft.item.Item[] wears = {net.minecraft.item.Items.DIAMOND_SWORD, net.minecraft.item.Items.IRON_BOOTS,
                    net.minecraft.item.Items.DIAMOND_LEGGINGS, net.minecraft.item.Items.IRON_CHESTPLATE,
                    net.minecraft.item.Items.DIAMOND_HELMET};
                for (int i = 0; i < Integer.parseInt(words[1]); i++) {
                    net.minecraft.entity.player.OtherClientPlayerEntity one =
                            new net.minecraft.entity.player.OtherClientPlayerEntity(client.world,
                                    new com.mojang.authlib.GameProfile(java.util.UUID.randomUUID(), "Rival" + i));
                    double way = Math.PI * 2 * i / Integer.parseInt(words[1]);
                    double far = Double.parseDouble(words[2]) * (i % 3 + 1) / 3;
                    one.updatePositionAndAngles(client.player.x - Math.sin(way) * far, client.player.y,
                            client.player.z + Math.cos(way) * far, i * 40, 0);
                    for (int slot = 0; slot < 5; slot++) {
                        net.minecraft.item.ItemStack worn = new net.minecraft.item.ItemStack(wears[slot]);
                        if (words.length > 3 && i % 2 == 0) {
                            worn.addEnchantment(net.minecraft.enchantment.Enchantment.PROTECTION, 1);
                        }
                        one.setArmorSlot(slot, worn);
                    }
                    client.world.addEntity(-100 - i, one);
                    java.util.Map<java.util.UUID, Object> list = Reach.get(client.player.networkHandler,
                            net.minecraft.client.network.ClientPlayNetworkHandler.class, "i");
                    list.put(one.getUuid(), new net.minecraft.client.network.PlayerListEntry(one.getGameProfile()));
                }
            } else if (words[0].equals("between")) {
                System.out.println("[Kestrel] " + Between.count + " frames in between");
                Between.on = words[1].equals("on");
            } else if (words[0].equals("mix")) {
                if (mix == null) {
                    mix = new int[words.length - 2];
                    mixed = new java.util.List[mix.length][2];
                    for (int i = 0; i < mix.length; i++) {
                        mix[i] = Integer.parseInt(words[i + 2]);
                        mixed[i][0] = new java.util.ArrayList<Integer>();
                        mixed[i][1] = new java.util.ArrayList<Integer>();
                    }
                    turn = 0;
                    turned = System.nanoTime();
                    Between.on = (mix[0] & 1) == 0;
                    Crowd.off = (mix[0] & 2) != 0;
                }
                if (seconds < Double.parseDouble(words[1])) {
                    return;
                }
                for (int i = 0; i < mix.length; i++) {
                    java.util.List<Integer> whole = mixed[i][0];
                    java.util.List<Integer> early = mixed[i][1];
                    double sum = 0;
                    for (int n : whole) {
                        sum += n;
                    }
                    for (int n : early) {
                        sum += n;
                    }
                    Hooks.say(String.format("Mix %5d: %5.0f a second, middle whole %.3f ms, in between %.3f ms, %d and %d",
                            mix[i], (whole.size() + early.size()) / sum * 1e9, middle(whole), middle(early), whole.size(), early.size()));
                }
                mix = null;
                Between.on = true;
                Crowd.off = false;
            } else if (words[0].equals("cover")) {
                // As in fullscreen, but on whichever screen is there: X Y WIDTH HEIGHT.
                System.setProperty("org.lwjgl.opengl.Window.undecorated", "true");
                org.lwjgl.opengl.Display.setLocation(Integer.parseInt(words[1]), Integer.parseInt(words[2]));
                special(client, new String[] {"size", words[3], words[4]});
                org.lwjgl.opengl.Display.setResizable(true);
                org.lwjgl.opengl.Display.setResizable(false);
            } else if (words[0].equals("swaps")) {
                swaps(rest);
            } else if (words[0].equals("spin")) {
                spin = Float.parseFloat(words[1]);
                spun = System.nanoTime();
            } else if (words[0].equals("hurt")) {
                // What a server says after a hit.
                client.world.getEntityById(-77).handleStatus((byte) 2);
            } else if (words[0].equals("away")) {
                client.world.removeEntity(-77);
            } else if (words[0].equals("title")) {
                client.inGameHud.setTitles(rest, null, 5, 20, 5);
            } else if (words[0].equals("visit")) {
                Book.enter(null, words[1], words[2]);
            } else if (words[0].equals("profile")) {
                // Where the drawing thread spends the next seconds.
                final Thread drawing = Thread.currentThread();
                final int millis = (int) (Double.parseDouble(words[1]) * 1000);
                new Thread("kestrel profile") {
                    @Override
                    public void run() {
                        java.util.Map<String, Integer> all = new java.util.TreeMap<String, Integer>();
                        long end = System.currentTimeMillis() + millis;
                        int whole = 0;
                        boolean full = words.length > 2 && !words[2].equals("early");
                        boolean lines = words.length > 2;
                        while (System.currentTimeMillis() < end) {
                            if (full && Between.between) {
                                continue;
                            }
                            StackTraceElement[] at = drawing.getStackTrace();
                            if (full && Between.between) {
                                continue;
                            }
                            boolean early = false;
                            for (StackTraceElement each : at) {
                                early |= each.getClassName().equals("kestrel.Between") && each.getMethodName().equals("draw");
                            }
                            if (full && early) {
                                continue;
                            }
                            whole++;
                            java.util.Set<String> seen = new java.util.HashSet<String>();
                            for (int i = 0; i < at.length; i++) {
                                String name = (i == 0 ? "* " : "  ") + at[i].getClassName() + "." + at[i].getMethodName() + (lines ? ":" + at[i].getLineNumber() : "");
                                if (seen.add(name)) {
                                    Integer n = all.get(name);
                                    all.put(name, n == null ? 1 : n + 1);
                                }
                            }
                            try {
                                sleep(lines ? 0 : 2);
                            } catch (InterruptedException over) {
                                return;
                            }
                        }
                        for (java.util.Map.Entry<String, Integer> e : all.entrySet()) {
                            if (e.getValue() * 100 >= whole * 2) {
                                Hooks.say("Profile " + e.getValue() * 100 / whole + "% " + e.getKey());
                            }
                        }
                    }
                }.start();
            } else if (words[0].equals("hide")) {
                client.options.hudHidden = !rest.equals("off");
            } else if (words[0].equals("bare")) {
                // Nothing but the blocks: no HUD, hand, creatures or outline.
                client.options.hudHidden = true;
                client.options.cloudMode = 0;
                client.options.particle = 2;
                client.player.abilities.flying = true;
            } else if (words[0].equals("original")) {
                // Leave everything to the game for a moment, to compare.
                // Without a HUD nothing else would turn the world on again.
                Hooks.ready = !words[1].equals("1");
                if (!Hooks.ready) {
                    worlds = new boolean[] {World.wanted, World.flat};
                }
                World.wanted = Hooks.ready && worlds[0];
                World.flat = Hooks.ready && worlds[1];
            } else if (words[0].equals("f3")) {
                client.options.debugEnabled = !words[1].equals("0");
                client.options.debugFpsEnabled = client.options.debugProfilerEnabled = words[1].equals("2");
            } else if (words[0].equals("snap")) {
                client.inGameHud.getChatHud().addMessage(net.minecraft.client.util.ScreenshotUtils.saveScreenshot(
                        client.runDirectory, client.width, client.height, client.getFramebuffer()));
            } else if (words[0].equals("side")) {
                // A server's scoreboard: its title and its lines, with | between and & for colors. Like large
                // servers do it, half of each line stands before and half after a name that nobody reads.
                net.minecraft.scoreboard.Scoreboard board = client.world.getScoreboard();
                for (Object old : new java.util.ArrayList<Object>(board.getObjectives())) {
                    board.removeObjective((net.minecraft.scoreboard.ScoreboardObjective) old);
                }
                String[] lines = rest.replace('&', '\u00a7').split("\\|", -1);
                net.minecraft.scoreboard.ScoreboardObjective side =
                        board.method_4884("side", net.minecraft.scoreboard.ScoreboardCriterion.DUMMY);
                side.setDisplayName(lines[0]);
                for (int i = 1; i < lines.length; i++) {
                    String name = "\ud83c\udf82\u00a7" + Integer.toHexString(i);
                    net.minecraft.scoreboard.Team team = board.getTeam("side" + i);
                    team = team == null ? board.addTeam("side" + i) : team;
                    int half = lines[i].length() / 2;
                    half -= half > 0 && lines[i].charAt(half - 1) == '\u00a7' ? 1 : 0;
                    String color = "";
                    for (int c = 0; c + 1 < half; c++) {
                        color = lines[i].charAt(c) == '\u00a7' ? lines[i].substring(c, c + 2) : color;
                    }
                    team.setPrefix(lines[i].substring(0, half));
                    team.setSuffix(color + lines[i].substring(half));
                    board.addPlayerToTeam(name, "side" + i);
                    board.getPlayerScore(name, side).setScore(lines.length - i);
                }
                board.setObjectiveSlot(1, side);
            } else if (words[0].equals("message")) {
                client.inGameHud.getChatHud().addMessage(new net.minecraft.text.LiteralText(rest));
            } else if (words[0].equals("build")) {
                // How long until every visible section of terrain is builds again.
                if (builds == 0) {
                    builds = System.nanoTime();
                    client.worldRenderer.reload();
                    return;
                }
                calm = ((java.util.Set<?>) Reach.get(client.worldRenderer, net.minecraft.client.render.WorldRenderer.class, "l"))
                        .isEmpty() && Terrain.count > 300 ? calm + 1 : 0;
                boolean over = calm > 20;
                for (int i = 0; over && i < Terrain.count; i++) {
                    net.minecraft.client.world.BuiltChunk[] made = Terrain.storage.chunks;
                    over = made[Terrain.queue[i]].method_10170() != net.minecraft.client.world.ChunkAssemblyHelper.UNSUPPORTED;
                }
                if (!over) {
                    return;
                }
                Hooks.say("Trial build " + rest + " " + (System.nanoTime() - builds) / 1000000 + " ms, "
                        + Terrain.count + " sections");
                builds = 0;
            } else if (words[0].equals("joined")) {
                Connect.on = words[1].equals("1");
            } else if (words[0].equals("draw")) {
                net.minecraft.client.option.KeyBinding.setKeyPressed(client.options.useKey.getCode(), rest.equals("on"));
                if (rest.equals("on")) {
                    net.minecraft.client.option.KeyBinding.onKeyPressed(client.options.useKey.getCode());
                }
            } else if (words[0].equals("sight")) {
                Hooks.say("Trial sight " + rest + " hidden " + Sight.hidden + ", declined " + Hooks.outside("level://a/../../x")
                        + Hooks.outside("level://C:/x") + Hooks.outside("level://World 1/resources.zip")
                        + Hooks.outside("https://a.invalid/x.zip"));
                Sight.hidden = 0;
            } else if (words[0].equals("measure")) {
                if (seconds < Double.parseDouble(words[1])) {
                    return;
                }
                measure(words[2]);
            } else if (words[0].equals("still")) {
                Still.on = words[1].equals("1");
            } else if (words[0].equals("free")) {
                // As many frames as it can.
                client.options.maxFramerate = 260;
                org.lwjgl.opengl.Display.setVSyncEnabled(false);
                // Beside the screens the pointer can't be put back to the middle, and the camera whirls around.
                client.options.sensitivity = -1 / 3f;
                client.player.pitch = client.player.prevPitch = 10;
            } else if (words[0].equals("light")) {
                if (words.length > 1) {
                    Hooks.say("Light: " + wrong(client.world, (int) client.player.x, (int) client.player.z));
                } else {
                    light(client);
                }
            } else if (words[0].equals("reload")) {
                final Thread main = Thread.currentThread();
                final java.util.Map<String, Integer> seen = new java.util.HashMap<String, Integer>();
                Thread watch = new Thread() {
                    @Override
                    public void run() {
                        try {
                            while (!isInterrupted()) {
                                StackTraceElement[] all = main.getStackTrace();
                                for (int i = 0; i < all.length; i++) {
                                    String at = all[i].getClassName() + "." + all[i].getMethodName();
                                    seen.put(at, seen.containsKey(at) ? seen.get(at) + 1 : 1);
                                }
                                sleep(10);
                            }
                        } catch (InterruptedException done) {
                            return;
                        }
                    }
                };
                watch.start();
                long begin = System.nanoTime();
                client.reloadResources();
                watch.interrupt();
                java.util.List<java.util.Map.Entry<String, Integer>> most =
                        new java.util.ArrayList<java.util.Map.Entry<String, Integer>>(seen.entrySet());
                java.util.Collections.sort(most, new java.util.Comparator<java.util.Map.Entry<String, Integer>>() {
                    @Override
                    public int compare(java.util.Map.Entry<String, Integer> a, java.util.Map.Entry<String, Integer> b) {
                        return b.getValue() - a.getValue();
                    }
                });
                Hooks.say("Reload took " + (System.nanoTime() - begin) / 1000000 + " ms, " + most.subList(0, Math.min(60, most.size())));
            } else if (words[0].equals("skins")) {
                // Two more of players who left, unless it only counts them.
                net.minecraft.client.texture.TextureManager textures = client.getTextureManager();
                for (int i = 0; words.length > 1 && i < 2; i++) {
                    textures.loadTexture(new net.minecraft.util.Identifier("skins/trial" + i),
                            new net.minecraft.client.texture.PlayerSkinTexture(null, "http://localhost:1/",
                                    net.minecraft.client.util.DefaultSkinHelper.getTexture(), null));
                }
                int count = 0;
                for (Object id : Reach.<java.util.Map<?, ?>>get(textures, net.minecraft.client.texture.TextureManager.class, "b").keySet()) {
                    count += ((net.minecraft.util.Identifier) id).getPath().startsWith("skins/") ? 1 : 0;
                }
                Hooks.say("Skins " + count);
            } else if (words[0].equals("names")) {
                for (Object one : client.world.loadedEntities) {
                    net.minecraft.entity.Entity e = (net.minecraft.entity.Entity) one;
                    if (true) {
                        Hooks.say("Named " + e.getClass() + " " + e.getCustomName() + ", shown " + e.isCustomNameVisible()
                                + ", rider " + e.rider + ", label " + e.shouldRenderName());
                    }
                }
            } else if (words[0].equals("full")) {
                Hooks.corner = -4000;
                client.toggleFullscreen();
            } else if (words[0].equals("cheat")) {
                // A command as the server, for worlds without cheats.
                final net.minecraft.server.MinecraftServer host = client.getServer();
                final String command = rest.replace("@p", client.player.getGameProfile().getName());
                host.submit(new Runnable() {
                    @Override
                    public void run() {
                        host.getCommandManager().execute(host, command);
                    }
                });
            } else if (words[0].equals("kick") || words[0].equals("pack")) {
                // To everyone but the host: a world of one's own has no kick command.
                final net.minecraft.server.MinecraftServer host = client.getServer();
                final String why = rest;
                final boolean pack = words[0].equals("pack");
                host.submit(new Runnable() {
                    @Override
                    public void run() {
                        for (net.minecraft.entity.player.ServerPlayerEntity one : new java.util.ArrayList<net.minecraft.entity.player.ServerPlayerEntity>(host.getPlayerManager().getPlayers())) {
                            if (!one.getUuid().equals(client.player.getUuid())) {
                                if (pack) {
                                    one.sendResourcePackUrl(why, "");
                                } else {
                                    one.networkHandler.disconnect(why);
                                }
                            }
                        }
                    }
                });
            } else if (words[0].equals("send")) {
                // Everyone but the host goes to another world, as many times as that says.
                final net.minecraft.server.MinecraftServer host = client.getServer();
                host.submit(new Runnable() {
                    @Override
                    public void run() {
                        for (net.minecraft.entity.player.ServerPlayerEntity one : new java.util.ArrayList<net.minecraft.entity.player.ServerPlayerEntity>(host.getPlayerManager().getPlayers())) {
                            for (int i = 1; i < words.length && !one.getUuid().equals(client.player.getUuid()); i++) {
                                host.getPlayerManager().teleportToDimension(one, Integer.parseInt(words[i]));
                            }
                        }
                    }
                });
            } else if (words[0].equals("die")) {
                final net.minecraft.server.MinecraftServer server = client.getServer();
                server.submit(new Runnable() {
                    @Override
                    public void run() {
                        server.getPlayerManager().getPlayers().get(0)
                                .damage(net.minecraft.entity.damage.DamageSource.OUT_OF_WORLD, 1000);
                    }
                });
            } else if (words[0].equals("crash")) {
                // The way the game does it when a server or a renderer fails.
                client.crash(new net.minecraft.util.crash.CrashReport("Trial", new Throwable("On purpose")));
            } else if (words[0].equals("distance")) {
                // Something only Minecraft's own options hold.
                client.options.viewDistance = Integer.parseInt(words[1]);
                client.options.save();
            } else if (words[0].equals("fresh")) {
                // What the game writes for someone who never changed anything.
                File place = new File(folder, "fresh");
                place.mkdirs();
                new net.minecraft.client.option.GameOptions(client, place).save();
            } else if (words[0].equals("match")) {
                // The place of something that is always off stands for the setting turned off.
                Terrain.match = Plugins.place(words[1].equals("1") ? "match_view" : "ring");
            } else if (words[0].equals("chunks")) {
                chunks(client);
            } else if (words[0].equals("freeze")) {
                final long time = (long) (Double.parseDouble(words[1]) * 1000);
                client.getServer().submit(new Runnable() {
                    @Override
                    public void run() {
                        try {
                            Thread.sleep(time);
                        } catch (InterruptedException stopped) {
                            Thread.currentThread().interrupt();
                        }
                    }
                });
            } else if (words[0].equals("ask")) {
                Requests.add(rest);
            } else if (words[0].equals("leave")) {
                Hooks.leave();
            } else if (words[0].equals("damage")) {
                for (String name : new String[] {"level.dat", "level.dat_old"}) {
                    java.nio.file.Files.write(new File(new File(News.saves(), rest), name).toPath(), new byte[] {1, 2, 3});
                }
            } else if (words[0].equals("pause")) {
                client.setScreen(new GameMenuScreen());
            } else if (words[0].equals("cape")) {
                // A made-up cape for the player: rows of two colors, darker at one side.
                java.awt.image.BufferedImage cloth = new java.awt.image.BufferedImage(64, 32, 2);
                for (int i = 0; i < 64 * 32; i++) {
                    cloth.setRGB(i % 64, i / 64, i / 64 / 2 % 2 == 0 ? 0xFFB03A2E : i % 64 < 12 ? 0xFFF2E6CF : 0xFF8A7F6C);
                }
                net.minecraft.client.network.PlayerListEntry entry = client.getNetworkHandler()
                        .getPlayerListEntry(client.player.getUuid());
                Reach.set(entry, net.minecraft.client.network.PlayerListEntry.class, "f", client.getTextureManager()
                        .registerDynamicTexture("cape", new net.minecraft.client.texture.NativeImageBackedTexture(cloth)));
            } else if (words[0].equals("page")) {
                News.next.addProperty("page", rest);
            } else if (words[0].equals("size")) {
                special(client, words);
            } else if (words[0].equals("film")) {
                if (film != null) {
                    film.close();
                    filmed.close();
                    film = null;
                } else {
                    film = new java.io.BufferedOutputStream(
                            new java.io.FileOutputStream(new File(folder, rest + ".rgba")), 1 << 26);
                    filmed = new java.io.PrintWriter(new File(folder, rest + ".txt"));
                }
            } else if (words[0].equals("shot") || words[0].equals("early")) {
                // An early one is of a frame in between.
                if (words[0].equals("early") && !Between.between) {
                    return;
                }
                picture(client, rest);
            } else if (words[0].equals("tell")) {
                Hooks.say("Trial screen " + client.currentScreen + ", worlds "
                        + Arrays.toString(News.saves().list()) + ", deleted " + Arrays.toString(News.trash().list())
                        + ", jump " + client.options.jumpKey.getCode() + ", gui " + client.options.guiScale
                        + ", view " + client.options.viewDistance + ", fov " + client.options.fov + ", master "
                        + client.options.getSoundVolume(net.minecraft.client.sound.SoundCategory.MASTER) + ", packs " + client.options.resourcePacks);
            }
            next();
        } catch (Exception e) {
            Hooks.say("Trial step " + step + " failed. " + e);
            next();
        }
    }

    /**
     * Take pictures without the HUD. Each view is name,x,y,z,yaw,pitch,time and
     * they are separated by semicolons. -Dkestrel.first=FILE names commands to
     * type before the second.
     */
    private boolean there;
    private boolean built;
    private boolean settled;
    private boolean struck;
    private volatile boolean busy;
    private int line;
    private java.util.List<String> lines;

    /** Let the game run a file of commands, some at a time. */
    private void build(final MinecraftClient client) {
        if (busy) {
            return;
        }
        try {
            if (lines == null) {
                lines = java.nio.file.Files.readAllLines(new File(System.getProperty("kestrel.build")).toPath(),
                        java.nio.charset.StandardCharsets.UTF_8);
            }
        } catch (java.io.IOException e) {
            Hooks.say("Trial could not build. " + e);
        }
        if (lines == null || line >= lines.size()) {
            built = true;
            Hooks.say("Trial built " + line + " lines");
            return;
        }
        final java.util.List<String> part = lines.subList(line, Math.min(lines.size(), line + 25));
        line += part.size();
        busy = true;
        client.getServer().submit(new Runnable() {
            @Override
            public void run() {
                for (String each : part) {
                    if (each.startsWith("!click ")) {
                        String[] at = each.split(" ");
                        net.minecraft.entity.player.ServerPlayerEntity player =
                                client.getServer().getPlayerManager().getPlayers().get(0);
                        boolean done = ((net.minecraft.block.entity.SignBlockEntity) player.world.getBlockEntity(
                                new net.minecraft.util.math.BlockPos(Integer.parseInt(at[1]), Integer.parseInt(at[2]),
                                        Integer.parseInt(at[3])))).onActivate(player);
                        Hooks.say("Trial clicked " + each + " " + done + ", now at " + (int) player.x + " " + (int) player.y
                                + " " + (int) player.z + ", time " + player.world.getTimeOfDay() + ", rain "
                                + player.world.getLevelProperties().isRaining());
                        continue;
                    }
                    if (client.getServer().getCommandManager().execute(client.getServer(), each) < 1) {
                        Hooks.say("Trial failed " + each);
                    }
                }
                busy = false;
            }
        });
    }

    private final java.util.List<ByteBuffer> burst = new java.util.ArrayList<ByteBuffer>();

    /** Pictures of frames right after each other, to find what flickers. */
    private boolean bursting(MinecraftClient client, String name) {
        int most = Integer.getInteger("kestrel.burst", 0);
        int w = client.width;
        int h = client.height;
        if (burst.size() < most) {
            ByteBuffer b = BufferUtils.createByteBuffer(w * h * 4);
            GL11.glReadPixels(0, 0, w, h, GL11.GL_RGBA, GL11.GL_UNSIGNED_BYTE, b);
            burst.add(b);
            return true;
        }
        try {
            java.io.FileOutputStream file = new java.io.FileOutputStream(new File(folder, name + "-" + w + "x" + h + ".raw"));
            for (ByteBuffer b : burst) {
                file.getChannel().write(b);
            }
            file.close();
        } catch (java.io.IOException e) {
            Hooks.say("No pictures. " + e);
        }
        burst.clear();
        return false;
    }

    private boolean walking;
    private int acted;
    private double began;

    /**
     * What happens in a view: lines of "view|seconds|command" in the file
     * kestrel.acts. "!run" and "!stop" move the player, "!eye 2" looks at them, "!shot NAME" saves a picture.
     */
    private boolean acting(MinecraftClient client, String view, double seconds) {
        String file = System.getProperty("kestrel.acts");
        if (file == null) {
            return false;
        }
        if (acted == 0) {
            began = seconds;
        }
        try {
            int at = 0;
            for (String line : java.nio.file.Files.readAllLines(new File(file).toPath(),
                    java.nio.charset.StandardCharsets.UTF_8)) {
                String[] part = line.split("\\|", 3);
                if (!part[0].equals(view) || at++ < acted) {
                    continue;
                }
                if (seconds - began < Double.parseDouble(part[1])) {
                    return true;
                }
                acted++;
                if (part[2].startsWith("!shot ")) {
                    picture(client, part[2].substring(6));
                } else if (part[2].startsWith("!eye ")) {
                    client.options.perspective = Integer.parseInt(part[2].substring(5));
                } else if (part[2].startsWith("!")) {
                    walking = part[2].equals("!run");
                    KeyBinding.setKeyPressed(client.options.forwardKey.getCode(), walking);
                    KeyBinding.setKeyPressed(client.options.sprintKey.getCode(), walking);
                } else {
                    client.player.sendChatMessage(part[2]);
                }
                return true;
            }
        } catch (java.io.IOException e) {
            Hooks.say("Trial could not act. " + e);
        }
        acted = 0;
        return false;
    }

    private void views(MinecraftClient client, double seconds) {
        String[] all = System.getProperty("kestrel.views").split(";");
        int at = (step - 1000) / 2;
        if (at >= all.length) {
            client.scheduleStop();
            step = 19;
            return;
        }
        String[] view = all[at].split(",");
        client.player.abilities.allowFlying = true;
        client.player.abilities.flying = !walking;
        client.player.yaw = client.player.prevYaw = Float.parseFloat(view[4]);
        client.player.pitch = client.player.prevPitch = Float.parseFloat(view[5]);
        if (step % 2 == 0) {
            if (step == 1000) {
                special(client, System.getProperty("kestrel.size", "size@1920@1080").split("@"));
                special(client, "view 12".split(" "));
                client.options.hudHidden = System.getProperty("kestrel.hud") == null;
                client.player.sendChatMessage("/gamerule doDaylightCycle false");
            }
            if (step == 1002) {
                String first = System.getProperty("kestrel.first");
                if (first != null) {
                    try {
                        for (String line : java.nio.file.Files.readAllLines(new File(first).toPath(),
                                java.nio.charset.StandardCharsets.UTF_8)) {
                            client.player.sendChatMessage(line);
                        }
                    } catch (java.io.IOException e) {
                        Hooks.say("Trial could not start. " + e);
                    }
                }
            }
            client.player.sendAbilitiesUpdate();
            client.player.sendChatMessage("/time set " + view[6]);
            client.player.sendChatMessage("/tp @p " + view[1] + " " + view[2] + " " + view[3]);
            settled = false;
            if (view[0].equals("nether") || view[0].equals("end")) {
                special(client, new String[] {"world", view[0].equals("end") ? "1" : "-1"});
            }
            if (view[0].startsWith("full")) {
                Hooks.corner = -4000;
                client.toggleFullscreen();
                Hooks.say("Trial fullscreen " + client.options.fullscreen + ", " + client.width + "x" + client.height
                        + ", window " + org.lwjgl.opengl.Display.getWidth() + "x"
                        + org.lwjgl.opengl.Display.getHeight() + " at " + org.lwjgl.opengl.Display.getX());
            }
            next();
        } else if (!settled && seconds > (at == 0 ? 8 : 5)) {
            settled = true;
            count = 0;
            work = java.lang.management.ManagementFactory.getThreadMXBean().getCurrentThreadCpuTime();
        } else if (seconds > (at == 0 ? 11 : 8)) {
            if (acting(client, view[0], seconds)) {
                return;
            }
            String now = System.getProperty("kestrel.just");
            if (now != null && !struck) {
                struck = true;
                client.player.sendChatMessage(now);
                since = System.nanoTime() - 7880000000L;
                return;
            }
            if (bursting(client, view[0])) {
                double by = Double.parseDouble(System.getProperty("kestrel.pan", "0"));
                client.player.x += by;
                client.player.prevX += by;
                client.player.prevTickX += by;
                return;
            }
            struck = false;
            measure(view[0]);
            picture(client, view[0]);
            next();
        }
    }

    /** Name, yaw, pitch, camera, then what to type first. */
    private static final Object[][] SCENES = {
        {"day", 0f, 12f, 0, "/gamerule doDaylightCycle false", "/gamerule doMobSpawning false", "/time set 2500",
            "/weather clear 100000", "/fill ~-14 110 ~-6 ~14 110 ~16 grass", "/fill ~-14 109 ~-6 ~14 109 ~16 stone",
            "/tp @p ~ 111 ~", "/setblock ~6 111 ~12 log", "/setblock ~6 112 ~12 log", "/setblock ~6 113 ~12 leaves",
            "/setblock ~5 113 ~12 leaves", "/setblock ~-3 111 ~4 tallgrass 1", "/setblock ~-2 111 ~4 red_flower", "/give @p diamond_sword"},
        {"mobs", 0f, 18f, 0, "/kill @e[type=!Player]", "/summon Sheep ~-2 ~1 ~6 {NoAI:1}",
            "/summon Creeper ~2 ~1 ~5 {NoAI:1}", "/summon Slime ~-4 ~1 ~5 {NoAI:1,Size:1}",
            "/summon Spider ~4 ~1 ~8 {NoAI:1}", "/summon ArmorStand ~ ~1 ~7", "/setblock ~5 ~1 ~5 glowstone",
            "/setblock ~-5 ~1 ~4 chest"},
        {"back", 30f, 15f, 1},
        {"front", 30f, 15f, 2},
        {"wall", 30f, 0f, 1, "/fill ~-4 ~ ~-3 ~4 ~4 ~-3 stone"},
        {"walk", 0f, 0f, 0, "/fill ~-4 ~ ~-3 ~4 ~4 ~-3 air"},
        {"self", 90f, 50f, 0, "/time set 3500"},
        {"fire", 0f, 20f, 0, "/setblock ~ ~ ~ fire"},
        {"doused", 0f, 20f, 0, "/setblock ~ ~ ~ air"},
        {"dusk", 90f, 5f, 0, "/time set 12300"},
        {"night", 0f, 15f, 0, "/time set 18000"},
        {"rain", 0f, 5f, 0, "/time set 6000", "/weather rain 1000"},
        {"water", 0f, 25f, 0, "/weather clear 1000", "/fill ~-6 ~-1 ~2 ~6 ~-1 ~12 water",
            "/setblock ~2 ~1 ~5 stained_glass 14", "/setblock ~-2 ~1 ~5 ice", "/setblock ~ ~1 ~8 lava"},
        {"under", 0f, 0f, 0, "/fill ~-5 ~ ~-5 ~5 ~3 ~9 water"},
        {"off", 0f, 20f, 0, "!off"},
        {"on", 0f, 20f, 0, "!on", "!crack"},
        {"blind", 0f, 15f, 0, "/effect @p blindness 30"},
        {"sight", 0f, 15f, 0, "/effect @p clear", "/time set 18000", "/effect @p night_vision 60"},
        {"after", 0f, 15f, 0, "/effect @p clear", "/time set 2500"},
        {"near", 0f, 5f, 0, "!view 4"},
        {"far", 0f, 5f, 0, "!view 12"},
        {"big", 0f, 5f, 0, "!size 1920 1080"},
        {"nether", 0f, 5f, 0, "!world -1"},
        {"hell", 40f, 5f, 0, "/fill ~-4 ~ ~-4 ~4 ~4 ~4 air", "/summon PigZombie ~-2 ~ ~4 {NoAI:1}"},
        {"end", 90f, 0f, 0, "!world 1", "/summon Sheep ~-4 ~ ~1 {NoAI:1}"},
        {"home", 0f, 20f, 0, "!world 0"},
        {"moved", 45f, 15f, 0, "/tp @p 60 90 60"},
    };

    /** How long the light takes to follow blocks that change, and a sum of all light around. */
    private static void light(MinecraftClient client) {
        net.minecraft.client.world.ClientWorld world = client.world;
        java.util.Random random = new java.util.Random(5);
        net.minecraft.block.BlockState glow = net.minecraft.block.Blocks.GLOWSTONE.getDefaultState();
        net.minecraft.block.BlockState air = net.minecraft.block.Blocks.AIR.getDefaultState();
        int x = (int) client.player.x;
        int z = (int) client.player.z;
        for (int round = 0; round < 4; round++) {
            java.util.List<net.minecraft.util.math.BlockPos> spots = new java.util.ArrayList<net.minecraft.util.math.BlockPos>();
            for (int i = 0; i < 200; i++) {
                int px = x + random.nextInt(64) - 32;
                int pz = z + random.nextInt(64) - 32;
                spots.add(new net.minecraft.util.math.BlockPos(px,
                        world.getChunk(px >> 4, pz >> 4).getHighestBlockY(px & 15, pz & 15) + random.nextInt(12) - 8, pz));
            }
            long begin = System.nanoTime();
            for (net.minecraft.util.math.BlockPos at : spots) {
                world.calculateLightAtPos(net.minecraft.world.LightType.SKY, at);
                world.calculateLightAtPos(net.minecraft.world.LightType.BLOCK, at);
            }
            long still = System.nanoTime() - begin;
            begin = System.nanoTime();
            for (net.minecraft.util.math.BlockPos at : spots) {
                net.minecraft.block.BlockState was = world.getBlockState(at);
                world.setBlockState(at, glow);
                world.setBlockState(at, was);
            }
            long lamps = System.nanoTime() - begin;
            begin = System.nanoTime();
            for (int i = 0; i < 10; i++) {
                net.minecraft.util.math.BlockPos middle = spots.get(i);
                for (int n = 0; n < 7 * 7 * 7; n++) {
                    world.setBlockState(middle.add(n % 7 - 3, 3 - n / 49, n / 7 % 7 - 3), air);
                }
            }
            long holes = System.nanoTime() - begin;
            Hooks.say("Light: " + still / 200000 + " us for one that stays, " + lamps / 200000
                    + " us for a lamp that comes and goes, " + holes / 10000 + " us for a hole, " + wrong(world, x, z));
        }
    }

    /** Places around the player whose light isn't what the block and its neighbors ask for. */
    private static String wrong(net.minecraft.client.world.ClientWorld world, int x, int z) {
        int[] wrong = new int[2];
        java.util.Map<String, Integer> kinds = new java.util.TreeMap<String, Integer>();
        int count = 0;
        for (net.minecraft.world.LightType type : net.minecraft.world.LightType.values()) {
            for (int n = 0; n < 48 * 48 * 100; n++) {
                net.minecraft.util.math.BlockPos at = new net.minecraft.util.math.BlockPos(x - 24 + n % 48, 1 + n / 2304,
                        z - 24 + n / 48 % 48);
                net.minecraft.block.Block block = world.getBlockState(at).getBlock();
                boolean sky = type == net.minecraft.world.LightType.SKY;
                int most = sky ? world.hasDirectSunlight(at) ? 15 : 0 : block.getLightLevel();
                int loss = Math.max(1, block.getOpacity() >= 15 && block.getLightLevel() > 0 ? 1 : block.getOpacity());
                for (net.minecraft.util.math.Direction side : net.minecraft.util.math.Direction.values()) {
                    most = Math.max(most, loss >= 15 ? 0 : world.getLightAtPos(type, at.offset(side)) - loss);
                }
                count++;
                int now = world.getLightAtPos(type, at);
                wrong[sky ? 0 : 1] += most == now ? 0 : 1;
                if (most != now) {
                    String what = "is " + now + " not " + most + " in " + block.getTranslationKey();
                    kinds.put(what, kinds.containsKey(what) ? kinds.get(what) + 1 : 1);
                }
            }
        }
        return "wrong " + wrong[0] + " of the sky and " + wrong[1] + " of lamps, of " + count / 2 + " " + kinds;
    }

    private float low = 9;
    private float high = -9;
    /** Draw as if the player had picked Original. */
    private boolean off;

    private void special(final MinecraftClient client, final String[] words) {
        final int number = words.length > 1 ? Integer.parseInt(words[1]) : 0;
        String what = words[0];
        if (what.equals("off") || what.equals("on")) {
            off = what.equals("off");
        } else if (what.equals("view")) {
            client.options.viewDistance = number;
        } else if (what.equals("crack")) {
            net.minecraft.util.math.BlockPos at = new net.minecraft.util.math.BlockPos(client.player);
            client.world.setBlockBreakingInfo(77, at.add(0, -1, 3), 6);
        } else if (what.equals("size")) {
            try {
                org.lwjgl.opengl.Display.setDisplayMode(
                        new org.lwjgl.opengl.DisplayMode(number, Integer.parseInt(words[2])));
                Method size = MinecraftClient.class.getDeclaredMethod("a", int.class, int.class);
                size.setAccessible(true);
                size.invoke(client, number, Integer.parseInt(words[2]));
            } catch (Exception e) {
                Hooks.say("Trial could not resize. " + e);
            }
        } else if (what.equals("world")) {
            client.getServer().submit(new Runnable() {
                @Override
                public void run() {
                    net.minecraft.entity.player.ServerPlayerEntity player =
                            client.getServer().getPlayerManager().getPlayers().get(0);
                    if (number != 1) {
                        player.setInNetherPortal(new net.minecraft.util.math.BlockPos(player));
                    }
                    try {
                        // Forget the portal again, or the next tick would travel too.
                        java.lang.reflect.Field inside =
                                net.minecraft.entity.Entity.class.getDeclaredField("ak");
                        inside.setAccessible(true);
                        inside.setBoolean(player, false);
                    } catch (Exception e) {
                        Hooks.say("Trial could not leave the portal. " + e);
                    }
                    player.teleportToDimension(number);
                    // Creative players would go straight back through the portal.
                    net.minecraft.util.math.BlockPos here = new net.minecraft.util.math.BlockPos(player);
                    for (int i = 0; number != 1 && i < 7 * 7 * 7; i++) {
                        net.minecraft.util.math.BlockPos at = here.add(i % 7 - 3, i / 7 % 7 - 1, i / 49 - 3);
                        if (player.world.getBlockState(at).getBlock() == net.minecraft.block.Blocks.NETHER_PORTAL) {
                            player.world.setAir(at);
                        }
                    }
                }
            });
        }
    }

    private void scenes(MinecraftClient client, double seconds) {
        if (off) {
            World.wanted = false;
        }
        int at = (step - 20) / 2;
        if (at >= SCENES.length) {
            client.options.perspective = 0;
            client.scheduleStop();
            step = 19;
            return;
        }
        Object[] scene = SCENES[at];
        String only = System.getProperty("kestrel.scenes");
        if (!only.equals("all") && !("," + only + ",").contains("," + scene[0] + ",")) {
            step += 2;
            return;
        }
        client.player.yaw = client.player.prevYaw = (Float) scene[1];
        client.player.pitch = client.player.prevPitch = (Float) scene[2];
        client.options.perspective = (Integer) scene[3];
        if (step % 2 == 0) {
            for (int i = 4; i < scene.length; i++) {
                String line = (String) scene[i];
                if (line.startsWith("!")) {
                    special(client, line.substring(1).split(" "));
                } else {
                    client.player.sendChatMessage(line);
                }
            }
            next();
        } else if (scene[0].equals("walk") && seconds < 2) {
            // How much the view rolls from side to side while walking.
            KeyBinding.setKeyPressed(client.options.forwardKey.getCode(), true);
            try {
                java.lang.reflect.Field view = World.class.getDeclaredField("VIEW");
                view.setAccessible(true);
                float now = ((java.nio.FloatBuffer) view.get(null)).get(1);
                low = Math.min(low, now);
                high = Math.max(high, now);
            } catch (Exception e) {
                Hooks.say("Trial could not look. " + e);
            }
        } else if (seconds > (",moved,rain,far,nether,hell,end,home,".contains("," + scene[0] + ",") ? 6 : 2.5)) {
            if (scene[0].equals("walk")) {
                KeyBinding.setKeyPressed(client.options.forwardKey.getCode(), false);
                Hooks.say("Trial walk rolls the view by " + (high - low));
            }
            Hooks.say("Trial " + scene[0] + " is in world " + client.world.dimension.getType());
            measure((String) scene[0]);
            picture(client, (String) scene[0]);
            next();
        }
    }

    /** Whether Kestrel finds the same terrain as the game's own search. */
    private static void same(MinecraftClient client, String name) {
        net.minecraft.entity.Entity eye = client.getCameraEntity();
        net.minecraft.client.render.BaseFrustum last =
                Reach.get(null, net.minecraft.client.render.Frustum.class, "e");
        net.minecraft.client.render.CullingCameraView view = new net.minecraft.client.render.CullingCameraView(last);
        view.setPos(eye.x, eye.y, eye.z);
        Class<?> in = net.minecraft.client.render.WorldRenderer.class;
        boolean wanted = World.wanted;
        boolean flat = World.flat;
        java.util.List<?>[] found = new java.util.List<?>[2];
        long[] took = new long[2];
        for (int i = 0; i < 2; i++) {
            World.wanted = i == 0 && wanted;
            World.flat = i == 0 && flat;
            for (int again = 0; again < 20; again++) {
                Reach.set(client.worldRenderer, in, "ac", true);
                long start = System.nanoTime();
                client.worldRenderer.setupTerrain(eye, 1, view, 1000000 + turns++, false);
                took[i] += System.nanoTime() - start;
            }
            found[i] = Reach.get(client.worldRenderer, in, "m");
        }
        World.wanted = wanted;
        World.flat = flat;
        int first = -1;
        for (int i = 0; first < 0 && i < Math.min(found[0].size(), found[1].size()); i++) {
            Object a = Reach.get(found[0].get(i), found[0].get(i).getClass(), "a");
            Object b = Reach.get(found[1].get(i), found[1].get(i).getClass(), "a");
            first = a == b ? -1 : i;
        }
        Hooks.say("Trial same " + name + ": " + found[0].size() + " and " + found[1].size()
                + " sections, first difference " + first + ", " + took[0] / 20000 + " and " + took[1] / 20000 + " us");
    }

    private static int turns;
}
