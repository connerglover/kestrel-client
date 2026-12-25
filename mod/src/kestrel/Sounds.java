package kestrel;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.HashMap;
import java.util.Map;
import java.util.Random;
import java.util.concurrent.ConcurrentHashMap;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.sound.MusicTracker;
import org.lwjgl.openal.AL;
import org.lwjgl.openal.AL10;

/**
 * What the menus sound like. Every sound is made here, so nothing of the game's is used.
 * They play next to the game's own sounds and follow its main volume.
 */
final class Sounds {
    private static final int RATE = 44100;
    /** Length of what a place sounds like, before it repeats. */
    private static final int BED = 14;
    private static final String[] ALL = {"hover0", "hover1", "hover2", "hover3", "hover4", "hover5", "press", "back",
        "toggle", "fly", "call", "glide", "dive", "rise", "arrive"};

    private static boolean on = true;
    private static float level = 0.7f;
    private static String place = "";
    private static boolean started;
    /** Made in the background, and then given to the sound card once. */
    private static final Map<String, float[]> MADE = new ConcurrentHashMap<String, float[]>();
    private static final Map<String, Integer> BUFFERS = new HashMap<String, Integer>();
    private static final int[] SHOTS = new int[8];
    private static int next;
    /** The place that plays and the one that fades out. */
    private static final int[] BEDS = new int[2];
    private static final float[] LOUD = new float[2];
    private static String playing = "";
    private static long last;

    private Sounds() {}

    static void set(boolean on, float loud) {
        Sounds.on = on;
        level = Math.max(0, Math.min(1, loud));
    }

    /** Stops Minecraft's music and keeps the next piece from starting for as long as this is on. */
    static void hush(MinecraftClient client, boolean on) {
        if (on) {
            client.getMusicTracker().stop();
            Reach.set(client.getMusicTracker(), MusicTracker.class, "d", 100);
        }
    }

    static void place(String kind) {
        place = kind;
    }

    static void play(String name) {
        if (!on || level == 0 || !ready()) {
            return;
        }
        int buffer = buffer(name);
        if (buffer == 0) {
            return;
        }
        int source = SHOTS[next++ % SHOTS.length];
        AL10.alSourceStop(source);
        AL10.alSourcei(source, AL10.AL_BUFFER, buffer);
        AL10.alSourcef(source, AL10.AL_GAIN, level);
        AL10.alSourcePlay(source);
        AL10.alGetError();
    }

    /** Fade between places. Called for every picture, also without a menu. */
    static void step() {
        long time = System.nanoTime();
        float dt = Math.min(0.1f, (time - last) / 1e9f);
        last = time;
        String want = on ? place : "";
        if (want.isEmpty() && playing.isEmpty() && LOUD[1] == 0 || !ready()) {
            return;
        }
        if (!want.equals(playing) && LOUD[1] == 0) {
            int buffer = want.isEmpty() ? 0 : buffer(want);
            if (want.isEmpty() || buffer != 0) {
                int old = BEDS[0];
                BEDS[0] = BEDS[1];
                BEDS[1] = old;
                LOUD[1] = LOUD[0];
                LOUD[0] = 0;
                playing = want;
                AL10.alSourceStop(BEDS[0]);
                AL10.alSourcei(BEDS[0], AL10.AL_BUFFER, buffer);
                AL10.alSourcei(BEDS[0], AL10.AL_LOOPING, AL10.AL_TRUE);
                if (buffer != 0) {
                    AL10.alSourcef(BEDS[0], AL10.AL_GAIN, 0);
                    AL10.alSourcePlay(BEDS[0]);
                }
            }
        }
        LOUD[0] = playing.isEmpty() ? 0 : Math.min(1, LOUD[0] + dt / 1.6f);
        LOUD[1] = Math.max(0, LOUD[1] - dt / 0.9f);
        AL10.alSourcef(BEDS[0], AL10.AL_GAIN, LOUD[0] * level);
        AL10.alSourcef(BEDS[1], AL10.AL_GAIN, LOUD[1] * level);
        if (LOUD[1] == 0) {
            AL10.alSourceStop(BEDS[1]);
        }
        AL10.alGetError();
    }

    /** The game opens the sound card in its own time, and opens it again with other resource packs. */
    private static boolean ready() {
        if (!AL.isCreated()) {
            return false;
        }
        if (SHOTS[0] == 0 || !AL10.alIsSource(SHOTS[0])) {
            AL10.alGetError();
            BUFFERS.clear();
            playing = "";
            LOUD[0] = LOUD[1] = 0;
            for (int i = 0; i < SHOTS.length + 2; i++) {
                int source = AL10.alGenSources();
                if (AL10.alGetError() != AL10.AL_NO_ERROR) {
                    // The sound card has no room. The game's own sounds are worth more.
                    SHOTS[0] = 0;
                    on = false;
                    return false;
                }
                AL10.alSourcei(source, AL10.AL_SOURCE_RELATIVE, AL10.AL_TRUE);
                if (i < SHOTS.length) {
                    SHOTS[i] = source;
                } else {
                    BEDS[i - SHOTS.length] = source;
                }
            }
        }
        if (!started) {
            started = true;
            Thread worker = new Thread("Kestrel sounds") {
                @Override
                public void run() {
                    for (String each : ALL) {
                        MADE.put(each, make(each));
                    }
                }
            };
            worker.setDaemon(true);
            worker.setPriority(Thread.MIN_PRIORITY);
            worker.start();
        }
        return true;
    }

    private static int buffer(final String name) {
        Integer known = BUFFERS.get(name);
        if (known != null) {
            return known;
        }
        float[] made = MADE.get(name);
        if (made == null) {
            if (name.equals(place) && MADE.putIfAbsent(name, new float[0]) == null) {
                Requests.away(new Runnable() {
                    @Override
                    public void run() {
                        MADE.put(name, make(name));
                    }
                });
            }
            return 0;
        }
        if (made.length == 0) {
            return 0;
        }
        ByteBuffer bytes = ByteBuffer.allocateDirect(made.length * 2).order(ByteOrder.nativeOrder());
        for (float each : made) {
            bytes.putShort((short) (Math.tanh(each) * 32000));
        }
        bytes.flip();
        int buffer = AL10.alGenBuffers();
        AL10.alBufferData(buffer, AL10.AL_FORMAT_MONO16, bytes, RATE);
        BUFFERS.put(name, buffer);
        return buffer;
    }

    // ---------- Making them ----------

    /** One sound as it is, and the part of it that echoes in a small room. */
    private static final class Tape {
        final float[] dry;
        final float[] wet;
        final Random random = new Random(7);

        Tape(double seconds) {
            dry = new float[(int) (seconds * RATE)];
            wet = new float[dry.length];
        }

        void tone(double f, double at, double time, double loud, double to, double up, boolean soft) {
            int first = (int) (at * RATE);
            int count = (int) (time * RATE);
            double turn = 0;
            for (int i = 0; i < count && first + i < dry.length; i++) {
                double t = i / (double) RATE;
                turn += f * Math.pow(to / f, t / time) / RATE;
                double wave = soft ? Math.sin(turn * 2 * Math.PI) : 4 * Math.abs(turn - Math.floor(turn + 0.5)) - 1;
                double gain = t < up ? loud * t / up : loud * Math.pow(0.0001 / loud, (t - up) / (time - up));
                dry[first + i] += wave * gain;
                wet[first + i] += wave * gain;
            }
        }

        void tone(double f, double at, double time, double loud) {
            tone(f, at, time, loud, f, 0.003, true);
        }

        /** Wind: noise through a filter that moves. */
        void air(double at, double time, double loud, double from, double to, double q, double peak) {
            int first = (int) (at * RATE);
            int count = (int) (time * RATE);
            Filter filter = new Filter();
            for (int i = 0; i < count && first + i < dry.length; i++) {
                double t = i / (double) count;
                double part = t < peak ? t / peak : (t - peak) / (1 - peak);
                if (i % 64 == 0) {
                    filter.band(t < peak ? from * Math.pow(to / from, part) : to * Math.pow(from * 0.8 / to, part), q);
                }
                double gain = 0.0001 * Math.pow(loud / 0.0001, t < peak ? part : 1 - part);
                dry[first + i] += filter.next(random.nextDouble() * 2 - 1) * gain;
            }
        }

        void wood(double f, double at, double loud) {
            tone(f, at, 0.16, loud);
            tone(f * 3.93, at, 0.05, loud * 0.4);
            air(at, 0.02, loud * 0.5, 2500, 3000, 0.8, 0.1);
        }

        /** Wind that swells and fades by itself. `speed` in whole turns keeps the end next to the start. */
        void wind(boolean low, double f, double loud, double sway, int speed) {
            Filter filter = new Filter();
            if (low) {
                filter.low(f);
            } else {
                filter.band(f, 1);
            }
            int fade = RATE;
            float[] raw = new float[dry.length + fade];
            for (int i = 0; i < raw.length; i++) {
                raw[i] = (float) filter.next(random.nextDouble() * 2 - 1);
            }
            for (int i = 0; i < dry.length; i++) {
                double one = raw[i];
                if (i < fade) {
                    double in = Math.sqrt(i / (double) fade);
                    one = one * in + raw[dry.length + i] * Math.sqrt(1 - i / (double) fade);
                }
                dry[i] += one * loud * (1 + sway * Math.sin(2 * Math.PI * speed * i / dry.length));
            }
        }

        /** Four echoes that feed themselves, softened twice. */
        float[] done(double room) {
            int[] lengths = {1557, 1617, 1491, 1422};
            float[] out = new float[wet.length];
            for (int length : lengths) {
                float[] line = new float[length];
                for (int i = 0; i < out.length; i++) {
                    float old = line[i % length];
                    line[i % length] = wet[i] + old * 0.72f;
                    out[i] += old * 0.25f;
                }
            }
            for (int length : new int[] {225, 556}) {
                float[] line = new float[length];
                for (int i = 0; i < out.length; i++) {
                    float old = line[i % length];
                    float in = out[i];
                    line[i % length] = in + old * 0.5f;
                    out[i] = old - in * 0.5f;
                }
            }
            for (int i = 0; i < out.length; i++) {
                out[i] = (float) (out[i] * room + dry[i]);
            }
            return out;
        }
    }

    private static final class Filter {
        private double b0, b1, b2, a1, a2, x1, x2, y1, y2;

        void band(double f, double q) {
            double w = 2 * Math.PI * f / RATE;
            double alpha = Math.sin(w) / (2 * q);
            set(alpha, 0, -alpha, Math.cos(w), alpha);
        }

        void low(double f) {
            double w = 2 * Math.PI * f / RATE;
            double c = Math.cos(w);
            set((1 - c) / 2, 1 - c, (1 - c) / 2, c, Math.sin(w) / 2);
        }

        private void set(double b0, double b1, double b2, double cos, double alpha) {
            double a0 = 1 + alpha;
            this.b0 = b0 / a0;
            this.b1 = b1 / a0;
            this.b2 = b2 / a0;
            a1 = -2 * cos / a0;
            a2 = (1 - alpha) / a0;
        }

        double next(double x) {
            double y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
            x2 = x1;
            x1 = x;
            y2 = y1;
            y1 = y;
            return y;
        }
    }

    static float[] make(String name) {
        Tape t;
        if (name.startsWith("hover")) {
            t = new Tape(0.6);
            t.wood(new double[] {392, 440, 523, 587, 659, 784}[name.charAt(5) - '0'], 0, 0.075);
        } else if (name.equals("press")) {
            t = new Tape(0.7);
            t.wood(294, 0, 0.2);
            t.wood(587, 0, 0.1);
        } else if (name.equals("back")) {
            t = new Tape(0.7);
            t.wood(392, 0, 0.13);
            t.tone(294, 0.06, 0.18, 0.12);
        } else if (name.equals("toggle")) {
            t = new Tape(0.6);
            t.wood(659, 0, 0.13);
        } else if (name.equals("fly")) {
            t = new Tape(2.8);
            t.air(0, 2.8, 0.5, 180, 950, 0.8, 0.45);
            t.air(0, 2.5, 0.16, 900, 3200, 1.4, 0.5);
            for (int i = 0; i < 7; i++) {
                t.air(0.05 + i * 0.1, 0.09, 0.22 - i * 0.024, 300, 620, 0.8, 0.3);
            }
        } else if (name.equals("call")) {
            t = new Tape(1.2);
            for (int i = 0; i < 5; i++) {
                t.tone(2350 + t.random.nextDouble() * 90, i * 0.115, 0.085, 0.05, 2900, 0.012, false);
            }
        } else if (name.equals("glide")) {
            t = new Tape(0.8);
            t.air(0, 0.8, 0.14, 250, 700, 0.8, 0.4);
        } else if (name.equals("dive")) {
            t = new Tape(3.8);
            t.air(0, 1.9, 0.75, 120, 1500, 0.8, 0.8);
            t.tone(70, 1.35, 0.8, 0.5, 38, 0.06, true);
            double[] chord = {196, 294, 392, 587};
            for (int i = 0; i < 4; i++) {
                t.tone(chord[i], 1.45 + i * 0.03, 1.8, 0.08, chord[i], 0.03, true);
            }
        } else if (name.equals("rise")) {
            t = new Tape(1.8);
            t.air(0, 1.6, 0.5, 1000, 1500, 0.8, 0.15);
            t.tone(46, 0, 0.7, 0.35, 84, 0.05, true);
        } else if (name.equals("arrive")) {
            t = new Tape(1.9);
            double[] chord = {392, 587, 784};
            for (int i = 0; i < 3; i++) {
                t.tone(chord[i], i * 0.07, 1.1, 0.065, chord[i], 0.01, true);
            }
        } else {
            t = new Tape(BED);
            bed(t, name);
        }
        return t.done(0.35);
    }

    private static void bed(Tape t, String kind) {
        Random random = t.random;
        if (kind.equals("snow")) {
            t.wind(false, 480, 0.07, 0.7, 1);
            t.wind(false, 1500, 0.012, 0.9, 2);
        } else if (kind.equals("dust")) {
            t.wind(false, 620, 0.09, 0.8, 2);
            t.wind(true, 200, 0.1, 0.5, 1);
        } else if (kind.equals("embers")) {
            t.wind(true, 130, 0.3, 0.4, 3);
            t.wind(true, 420, 0.03, 0.5, 5);
        } else if (kind.equals("cave")) {
            t.wind(true, 110, 0.22, 0.5, 1);
            t.wind(false, 300, 0.02, 0.8, 2);
        } else {
            // The game itself adds the rain.
            t.wind(true, 420, 0.05, 0.6, 1);
            t.wind(false, 900, 0.018, 0.8, 3);
        }
        // Animals, sparks and drops, now and then. The last ones end before the start comes again.
        for (double at = 0.8; at < BED - 1.8; at += 1.5) {
            double r = random.nextDouble();
            if (random.nextDouble() < 0.35) {
                continue;
            }
            if (kind.equals("flies") && r < 0.7) {
                for (int i = 0; i < 6; i++) {
                    t.tone(4300 + r * 500, at + i * 0.055, 0.035, 0.008, 4300 + r * 500, 0.008, true);
                }
            } else if (kind.equals("flies")) {
                t.tone(1800, at, 0.13, 0.016, 2500, 0.003, true);
                t.tone(2300, at + 0.17, 0.16, 0.014, 1900, 0.003, true);
            } else if (kind.equals("embers") && r < 0.5) {
                t.tone(900 + r * 900, at, 0.09, 0.04, 1700, 0.003, true);
            } else if (kind.equals("embers")) {
                t.tone(120 + r * 60, at, 0.16, 0.13, 60, 0.003, true);
            } else if (kind.equals("snow") && r < 0.4) {
                double[] bells = {1568, 2093, 2349};
                for (int i = 0; i < 3; i++) {
                    t.tone(bells[i], at + i * 0.16, 1.4, 0.009);
                }
            } else if (kind.equals("cave") && r < 0.6) {
                t.tone(1250 + r * 500, at, 0.12, 0.02, 1900, 0.003, true);
            }
        }
    }
}
