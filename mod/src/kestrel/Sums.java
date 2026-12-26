package kestrel;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * The sums that animate the models of resource packs, as OptiFine and Entity Model Features
 * describe them. Yes is 1 and no is 0.
 */
final class Sums {
    /** Something with a name that a sum reads, and may write. */
    interface Place {
        float get();

        void set(float value);
    }

    interface Names {
        /** Null if nothing has this name. */
        Place find(String name);
    }

    private static final String[][] LEVELS = {{"||"}, {"&&"}, {"==", "!="}, {"<=", ">=", "<", ">"}, {"+", "-"}, {"*", "/", "%"}};
    private static final Pattern NUMBER = Pattern.compile("(?:\\d+\\.?\\d*|\\.\\d+)(?:[eE][-+]?\\d+)?");
    /** The functions, each with the fewest values that it takes and the most, or -1 for any number. */
    private static final Map<String, int[]> TAKES = new HashMap<String, int[]>();

    static {
        for (String one : ("sin cos asin acos tan atan torad todeg abs floor ceil exp frac log round signum sqrt "
                + "wrapdeg wraprad").split(" ")) {
            TAKES.put(one, new int[] {1, 1});
        }
        for (String two : "atan2 pow fmod degdiff raddiff".split(" ")) {
            TAKES.put(two, new int[] {2, 2});
        }
        for (String three : "clamp lerp print printb between equals".split(" ")) {
            TAKES.put(three, new int[] {3, 3});
        }
        for (String ease : "quad cubic quart quint sine expo circ back elastic bounce".split(" ")) {
            for (String way : "in out inout".split(" ")) {
                TAKES.put("ease" + way + ease, new int[] {3, 3});
            }
        }
        for (String five : "catmullrom hermite cubicbezier".split(" ")) {
            TAKES.put(five, new int[] {5, 5});
        }
        TAKES.put("quadbezier", new int[] {4, 4});
        TAKES.put("min", new int[] {1, -1});
        TAKES.put("max", new int[] {1, -1});
        TAKES.put("if", new int[] {3, -1});
        TAKES.put("ifb", new int[] {3, -1});
        TAKES.put("in", new int[] {2, -1});
        TAKES.put("random", new int[] {0, 1});
        TAKES.put("randomb", new int[] {0, 1});
        TAKES.put("catch", new int[] {2, 3});
        TAKES.put("keyframe", new int[] {2, -1});
        TAKES.put("keyframeloop", new int[] {2, -1});
    }

    private final String does;
    private final Sums[] of;
    private float number;
    private Place place;

    private Sums(String does, Sums... of) {
        this.does = does;
        this.of = of;
    }

    private static Sums number(float value) {
        Sums made = new Sums("");
        made.number = value;
        return made;
    }

    /** Fails with what is wrong if the text makes no sense. */
    static Sums read(String text, Names names) {
        Reader reader = new Reader(text, names);
        Sums read = reader.level(0);
        reader.skip();
        if (reader.at < text.length()) {
            throw new IllegalArgumentException("Didn't expect \"" + text.substring(reader.at) + "\"");
        }
        return read;
    }

    private static final class Reader {
        final String text;
        final Names names;
        int at;
        int deep;

        Reader(String text, Names names) {
            this.text = text;
            this.names = names;
        }

        void skip() {
            while (at < text.length() && Character.isWhitespace(text.charAt(at))) {
                at++;
            }
        }

        boolean eat(String what) {
            skip();
            if (text.startsWith(what, at)) {
                at += what.length();
                return true;
            }
            return false;
        }

        void need(String what) {
            if (!eat(what)) {
                throw new IllegalArgumentException("Expected " + what + " at place " + (at + 1) + " of \"" + text + "\"");
            }
        }

        Sums level(int level) {
            if (level == LEVELS.length) {
                return one();
            }
            Sums left = level(level + 1);
            while (true) {
                String found = null;
                for (String sign : LEVELS[level]) {
                    if (found == null && eat(sign)) {
                        found = sign;
                    }
                }
                if (found == null) {
                    return left;
                }
                left = new Sums(found, left, level(level + 1));
            }
        }

        Sums one() {
            if (++deep > 256) {
                throw new IllegalArgumentException("Too many brackets in each other");
            }
            try {
                if (eat("!")) {
                    return new Sums("!", one());
                }
                if (eat("-")) {
                    return new Sums("neg", one());
                }
                if (eat("+")) {
                    return one();
                }
                if (eat("(")) {
                    Sums inside = level(0);
                    need(")");
                    return inside;
                }
                Matcher m = NUMBER.matcher(text).region(at, text.length());
                if (m.lookingAt()) {
                    at = m.end();
                    return number(Float.parseFloat(m.group()));
                }
                return named();
            } finally {
                deep--;
            }
        }

        Sums named() {
            int from = at;
            while (at < text.length() && (Character.isLetterOrDigit(text.charAt(at)) || "_:.$#@".indexOf(text.charAt(at)) >= 0)) {
                at++;
            }
            String name = text.substring(from, at);
            if (name.isEmpty()) {
                throw new IllegalArgumentException("Expected a value at place " + (at + 1) + " of \"" + text + "\"");
            }
            if (eat("(")) {
                if (name.equals("nbt")) {
                    // What it asks about isn't known to the game of a player.
                    int open = 1;
                    while (at < text.length() && open > 0) {
                        char c = text.charAt(at++);
                        open += c == '(' ? 1 : c == ')' ? -1 : 0;
                    }
                    return number(0);
                }
                int[] takes = TAKES.get(name);
                if (takes == null) {
                    throw new IllegalArgumentException("There is no function " + name);
                }
                List<Sums> values = new ArrayList<Sums>();
                if (!eat(")")) {
                    do {
                        values.add(level(0));
                    } while (eat(","));
                    need(")");
                }
                if (values.size() < takes[0] || takes[1] >= 0 && values.size() > takes[1]
                        || name.startsWith("if") && values.size() % 2 == 0) {
                    throw new IllegalArgumentException(name + " doesn't take " + values.size() + " values");
                }
                return new Sums(name, values.toArray(new Sums[0]));
            }
            if (name.equals("pi")) {
                return number((float) Math.PI);
            }
            if (name.equals("e")) {
                return number((float) Math.E);
            }
            if (name.equals("true") || name.equals("false")) {
                return number(name.equals("true") ? 1 : 0);
            }
            if (name.equals("nan")) {
                return number(Float.NaN);
            }
            Sums made = new Sums("place");
            made.place = names.find(name);
            if (made.place == null) {
                throw new IllegalArgumentException("There is no " + name);
            }
            return made;
        }
    }

    private float at(int i) {
        return of[i].get();
    }

    private static float is(boolean yes) {
        return yes ? 1 : 0;
    }

    float get() {
        if (does.isEmpty()) {
            return number;
        }
        if (place != null) {
            return place.get();
        }
        switch (does) {
            case "||": return is(at(0) != 0 || at(1) != 0);
            case "&&": return is(at(0) != 0 && at(1) != 0);
            case "==": return is(at(0) == at(1));
            case "!=": return is(at(0) != at(1));
            case "<=": return is(at(0) <= at(1));
            case ">=": return is(at(0) >= at(1));
            case "<": return is(at(0) < at(1));
            case ">": return is(at(0) > at(1));
            case "+": return at(0) + at(1);
            case "-": return at(0) - at(1);
            case "*": return at(0) * at(1);
            case "/": return at(0) / at(1);
            case "%": return at(0) % at(1);
            case "!": return is(at(0) == 0);
            case "neg": return -at(0);
            case "sin": return (float) Math.sin(at(0));
            case "cos": return (float) Math.cos(at(0));
            case "tan": return (float) Math.tan(at(0));
            case "asin": return (float) Math.asin(at(0));
            case "acos": return (float) Math.acos(at(0));
            case "atan": return (float) Math.atan(at(0));
            case "atan2": return (float) Math.atan2(at(0), at(1));
            case "torad": return (float) Math.toRadians(at(0));
            case "todeg": return (float) Math.toDegrees(at(0));
            case "abs": return Math.abs(at(0));
            case "floor": return (float) Math.floor(at(0));
            case "ceil": return (float) Math.ceil(at(0));
            case "round": return Math.round(at(0));
            case "exp": return (float) Math.exp(at(0));
            case "log": return (float) Math.log(at(0));
            case "sqrt": return (float) Math.sqrt(at(0));
            case "signum": return Math.signum(at(0));
            case "pow": return (float) Math.pow(at(0), at(1));
            case "frac": {
                float x = at(0);
                return x - (float) Math.floor(x);
            }
            case "fmod": return modulo(at(0), at(1));
            case "wrapdeg": return wrap(at(0), 360);
            case "wraprad": return wrap(at(0), (float) Math.PI * 2);
            case "degdiff": return Math.abs(wrap(at(0) - at(1), 360));
            case "raddiff": return Math.abs(wrap(at(0) - at(1), (float) Math.PI * 2));
            case "min": {
                float least = at(0);
                for (int i = 1; i < of.length; i++) {
                    least = Math.min(least, at(i));
                }
                return least;
            }
            case "max": {
                float most = at(0);
                for (int i = 1; i < of.length; i++) {
                    most = Math.max(most, at(i));
                }
                return most;
            }
            case "clamp": return Math.max(at(1), Math.min(at(2), at(0)));
            case "between": {
                float x = at(0);
                return is(x >= at(1) && x <= at(2));
            }
            case "equals": return is(Math.abs(at(0) - at(1)) <= at(2));
            case "in": {
                float x = at(0);
                for (int i = 1; i < of.length; i++) {
                    if (x == at(i)) {
                        return 1;
                    }
                }
                return 0;
            }
            case "if":
            case "ifb":
                for (int i = 0; i + 1 < of.length; i += 2) {
                    if (at(i) != 0) {
                        return at(i + 1);
                    }
                }
                return at(of.length - 1);
            case "print":
            case "printb": return at(2); // It is for whoever makes the pack.
            case "random": return of.length == 0 ? (float) Math.random() : random(at(0));
            case "randomb": return is((of.length == 0 ? Math.random() : random(at(0))) >= 0.5);
            case "catch": {
                float x = at(0);
                return Float.isNaN(x) ? at(1) : x;
            }
            case "lerp": return mix(at(0), at(1), at(2));
            case "quadbezier": {
                float k = at(0);
                float over = at(3);
                return mix(k, mix(k, at(1), over), mix(k, over, at(2)));
            }
            case "cubicbezier": {
                float k = at(0);
                float first = at(3);
                float second = at(4);
                float middle = mix(k, first, second);
                return mix(k, mix(k, mix(k, at(1), first), middle), mix(k, middle, mix(k, second, at(2))));
            }
            case "hermite": return hermite(at(0), at(1), at(2), at(3), at(4));
            case "catmullrom": return through(at(0), at(3), at(1), at(2), at(4));
            case "keyframe":
            case "keyframeloop": return keys(at(0), does.equals("keyframeloop"));
            default: return mix(ease(does, at(0)), at(1), at(2));
        }
    }

    private float keys(float k, boolean loop) {
        int count = of.length - 1;
        k = loop ? modulo(k, count) : Math.max(0, Math.min(count - 1, k));
        int from = (int) k;
        float[] near = new float[4];
        for (int i = 0; i < 4; i++) {
            int key = from - 1 + i;
            near[i] = at(1 + (loop ? (key + count) % count : Math.max(0, Math.min(count - 1, key))));
        }
        return through(k - from, near[0], near[1], near[2], near[3]);
    }

    private static float mix(float k, float x, float y) {
        return x + (y - x) * k;
    }

    private static float modulo(float x, float y) {
        return x - (float) Math.floor(x / y) * y;
    }

    private static float wrap(float x, float all) {
        return modulo(x + all / 2, all) - all / 2;
    }

    private static float hermite(float k, float x, float y, float leave, float reach) {
        float two = k * k;
        float three = two * k;
        return (2 * three - 3 * two + 1) * x + (three - 2 * two + k) * leave + (3 * two - 2 * three) * y + (three - two) * reach;
    }

    /** A smooth line from `x` to `y`, coming from `before` and going to `after`. */
    private static float through(float k, float before, float x, float y, float after) {
        return hermite(k, x, y, (y - before) / 2, (after - x) / 2);
    }

    static float random(float seed) {
        return (Faces.mixed(Float.floatToIntBits(seed), 7) & 0xFFFFFF) / (float) 0x1000000;
    }

    private static float ease(String name, float k) {
        if (name.startsWith("easeinout")) {
            String kind = name.substring(9);
            return k < 0.5f ? in(kind, k * 2, true) / 2 : 1 - in(kind, 2 - k * 2, true) / 2;
        }
        return name.startsWith("easein") ? in(name.substring(6), k, false) : 1 - in(name.substring(7), 1 - k, false);
    }

    private static float in(String kind, float k, boolean both) {
        switch (kind) {
            case "quad": return k * k;
            case "cubic": return k * k * k;
            case "quart": return k * k * k * k;
            case "quint": return k * k * k * k * k;
            case "sine": return 1 - (float) Math.cos(k * Math.PI / 2);
            case "expo": return k <= 0 ? 0 : (float) Math.pow(2, 10 * k - 10);
            case "circ": return 1 - (float) Math.sqrt(Math.max(0, 1 - k * k));
            case "back": {
                float over = both ? 1.70158f * 1.525f : 1.70158f;
                return (over + 1) * k * k * k - over * k * k;
            }
            case "elastic": {
                if (k <= 0 || k >= 1) {
                    return k <= 0 ? 0 : 1;
                }
                double turn = both ? (10 * k - 11.125) / 4.5 : (10 * k - 10.75) / 3;
                return (float) (-Math.pow(2, 10 * k - 10) * Math.sin(turn * Math.PI * 2));
            }
            default: { // bounce
                float t = 1 - k;
                float n = 7.5625f;
                float back;
                if (t < 1 / 2.75f) {
                    back = n * t * t;
                } else if (t < 2 / 2.75f) {
                    t -= 1.5f / 2.75f;
                    back = n * t * t + 0.75f;
                } else if (t < 2.5f / 2.75f) {
                    t -= 2.25f / 2.75f;
                    back = n * t * t + 0.9375f;
                } else {
                    t -= 2.625f / 2.75f;
                    back = n * t * t + 0.984375f;
                }
                return 1 - back;
            }
        }
    }

    /** Run by itself: checks what the sums come to. */
    public static void main(String[] none) {
        final Map<String, float[]> values = new HashMap<String, float[]>();
        values.put("limb_swing", new float[] {4});
        values.put("leg4:Hoof.rx", new float[] {100});
        Names names = new Names() {
            @Override
            public Place find(String name) {
                final float[] value = values.get(name);
                return value == null ? null : new Place() {
                    @Override
                    public float get() {
                        return value[0];
                    }

                    @Override
                    public void set(float to) {
                        value[0] = to;
                    }
                };
            }
        };
        Object[][] checks = {
            {"1 + 2 * 3 - 4 / 2", 5f}, {"-(2 - 5) * 2", 6f}, {"-7 % 4", -3f}, {"fmod(-7, 4)", 1f}, {"2 -1", 1f},
            {"3 * sin(limb_swing / 4) - 2", (float) (3 * Math.sin(1) - 2)}, {"1.5e1", 15f}, {".5+1.", 1.5f},
            {"if(leg4:Hoof.rx > 90, leg4:Hoof.rx - 90, 0)", 10f}, {"if(false, 1, 2 > 1, 5, 3)", 5f},
            {"!true || 1 == 1 && 2 != 3", 1f}, {"in(3, 1, 2, 3) + between(2, 1, 3)", 2f}, {"clamp(9, 0, 4)", 4f},
            {"wrapdeg(270)", -90f}, {"degdiff(350, 10)", 20f}, {"lerp(0.25, 10, 20)", 12.5f}, {"frac(-0.25)", 0.75f},
            {"easeinquad(0.5, 0, 8)", 2f}, {"easeoutquad(0.5, 0, 8)", 6f}, {"easeinoutcubic(0.5, 0, 8)", 4f},
            {"easeoutbounce(1, 0, 8)", 8f}, {"easeinoutelastic(0.5, 0, 8)", 4f}, {"easeinelastic(1, 0, 8)", 8f},
            {"keyframe(1, 3, 7, 9)", 7f}, {"keyframe(9, 3, 7, 9)", 9f}, {"keyframeloop(4, 3, 7, 9)", 7f},
            {"catch(0 / 0, 6)", 6f}, {"catmullrom(1, 2, 5, 0, 9)", 5f}, {"hermite(0, 2, 5, 1, 1)", 2f},
            {"cubicbezier(1, 2, 5, 0, 9)", 5f}, {"nbt(Saddle,exists:(a)) + 1", 1f}, {"random(3) == random(3)", 1f}};
        for (Object[] each : checks) {
            float got = read((String) each[0], names).get();
            if (Math.abs(got - (Float) each[1]) > 1e-4f) {
                throw new AssertionError(each[0] + " is " + got + ", not " + each[1]);
            }
        }
        for (String wrong : new String[] {"1 +", "foo(1)", "sin()", "if(1, 2)", "unknown", "1 2", "(1"}) {
            try {
                read(wrong, names);
            } catch (IllegalArgumentException right) {
                continue;
            }
            throw new AssertionError(wrong + " was read");
        }
        System.out.println("Sums are right");
    }
}
