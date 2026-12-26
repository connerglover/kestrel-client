package kestrel;

import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.sound.SoundInstance;
import net.minecraft.entity.Entity;

/** The game's sounds: how loud single ones are, and which ones a plugin can show as text. */
public final class Ears {
    /** What each change is about, by how the names of its sounds begin. */
    private static final String[][] KINDS = {
        {"loud_explosions", "random.explode"},
        {"loud_fuses", "game.tnt.primed", "creeper.primed"},
        {"loud_rain", "ambient.weather.rain"},
        {"loud_thunder", "ambient.weather.thunder"},
        {"loud_steps", "step."},
        {"loud_hurt", "game.player.hurt"},
        {"loud_bows", "random.bow", "random.successful_hit"},
        {"loud_orbs", "random.orb", "random.levelup"},
        {"loud_anvils", "random.anvil"},
        {"loud_doors", "random.door", "random.chest"},
        {"loud_portals", "portal.", "mob.endermen.portal"},
        {"loud_endermen", "mob.endermen."},
        {"loud_notes", "note."},
        {"loud_fireworks", "fireworks."},
        {"loud_pistons", "tile.piston"},
        {"loud_carts", "minecart."},
    };
    private static final int[] PLACES = new int[KINDS.length];
    /** As many as `Heard` in crates/sdk/src/live.rs has room for. */
    private static final int MOST = 8;
    private static final long STAY = 10000000000L;

    private static final class Heard {
        String name;
        float x, y, z;
        /** It has no place, such as a click in a menu. */
        boolean nowhere;
        long when;
    }

    /** Only the game's own thread plays sounds and draws the HUD. */
    private static final List<Heard> LAST = new ArrayList<Heard>();

    private Ears() {}

    static void places() {
        for (int i = 0; i < KINDS.length; i++) {
            PLACES[i] = Plugins.place(KINDS[i][0]);
        }
    }

    /** How loud the game wants a sound, and how loud it gets. */
    public static float loud(float usual, Object what) {
        String name = ((SoundInstance) what).getIdentifier().getPath();
        for (int i = 0; i < KINDS.length; i++) {
            for (int n = 1; n < KINDS[i].length; n++) {
                if (name.startsWith(KINDS[i][n])) {
                    return Math.min(1, usual * Plugins.get(PLACES[i], 1));
                }
            }
        }
        return usual;
    }

    /** The game plays a sound. This comes before it looks at any volume. */
    public static void hear(Object what) {
        SoundInstance sound = (SoundInstance) what;
        String name = sound.getIdentifier().getPath();
        Entity me = net.minecraft.client.MinecraftClient.getInstance().player;
        if (me == null || name.startsWith("music.") || name.startsWith("gui.")) {
            return;
        }
        boolean nowhere = sound.getAttenuationType() == SoundInstance.AttenuationType.NONE;
        // The game's own distance for a sound.
        double reach = 16 * Math.max(1, sound.getVolume());
        if (!nowhere && me.squaredDistanceTo(sound.getX(), sound.getY(), sound.getZ()) > reach * reach) {
            return;
        }
        Pad.hear(name, sound, me);
        Heard one = null;
        for (Heard each : LAST) {
            if (each.name.equals(name)) {
                one = each;
            }
        }
        if (one == null) {
            one = new Heard();
            one.name = name;
            LAST.add(one);
            if (LAST.size() > MOST) {
                LAST.remove(0);
            }
        }
        one.x = sound.getX();
        one.y = sound.getY();
        one.z = sound.getZ();
        one.nowhere = nowhere;
        one.when = System.nanoTime();
    }

    /** The last sounds, the way `Heard` has them. */
    static void tell(ByteBuffer b, Entity me) {
        long now = System.nanoTime();
        for (int i = LAST.size() - 1; i >= 0; i--) {
            if (now - LAST.get(i).when > STAY) {
                LAST.remove(i);
            }
        }
        for (int i = 0; i < MOST; i++) {
            Heard one = i < LAST.size() ? LAST.get(i) : null;
            Plugins.words(b, one == null ? "" : one.name, 40);
            boolean some = one != null && !one.nowhere;
            double turn = some ? Math.toDegrees(Math.atan2(one.z - me.z, one.x - me.x)) - 90 - me.yaw : 0;
            b.putFloat((float) (turn - 360 * Math.floor((turn + 180) / 360)));
            b.putFloat(some ? (float) Math.sqrt(me.squaredDistanceTo(one.x, one.y, one.z)) : 0);
            b.putInt(one == null ? 0 : (int) ((now - one.when) / 1000000));
        }
    }
}
