package kestrel;

import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Private members of the game's classes. They go by their official names, since
 * only Kestrel's own code is renamed when the add-on is built.
 */
final class Reach {
    private static final Map<String, Field> FIELDS = new ConcurrentHashMap<String, Field>();
    private static final Map<String, Method> METHODS = new ConcurrentHashMap<String, Method>();

    private Reach() {}

    private static IllegalStateException missing(Class<?> in, String name, Exception why) {
        return new IllegalStateException(in.getName() + "." + name + " looks different than expected.", why);
    }

    private static Field field(Class<?> in, String name) {
        String key = in.getName() + "." + name;
        Field found = FIELDS.get(key);
        if (found == null) {
            try {
                found = in.getDeclaredField(name);
            } catch (NoSuchFieldException problem) {
                throw missing(in, name, problem);
            }
            found.setAccessible(true);
            FIELDS.put(key, found);
        }
        return found;
    }

    @SuppressWarnings("unchecked")
    static <T> T get(Object of, Class<?> in, String name) {
        try {
            return (T) field(in, name).get(of);
        } catch (IllegalAccessException problem) {
            throw missing(in, name, problem);
        }
    }

    static void set(Object of, Class<?> in, String name, Object to) {
        try {
            field(in, name).set(of, to);
        } catch (IllegalAccessException problem) {
            throw missing(in, name, problem);
        }
    }

    /** `types` are the method's own, without boxes around numbers. */
    @SuppressWarnings("unchecked")
    static <T> T call(Object of, Class<?> in, String name, Class<?>[] types, Object... with) {
        StringBuilder key = new StringBuilder(in.getName()).append('.').append(name);
        for (Class<?> type : types) {
            key.append(' ').append(type.getName());
        }
        try {
            Method found = METHODS.get(key.toString());
            if (found == null) {
                found = in.getDeclaredMethod(name, types);
                found.setAccessible(true);
                METHODS.put(key.toString(), found);
            }
            return (T) found.invoke(of, with);
        } catch (InvocationTargetException problem) {
            Throwable cause = problem.getCause();
            throw cause instanceof RuntimeException ? (RuntimeException) cause : new IllegalStateException(cause);
        } catch (ReflectiveOperationException problem) {
            throw missing(in, name, problem);
        }
    }
}
