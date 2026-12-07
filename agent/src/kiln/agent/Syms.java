package kiln.agent;

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.HashMap;
import java.util.Map;
import java.util.Properties;

import org.objectweb.asm.Type;

final class Syms {
    private static final Object MISS = new Object();

    private final Properties props;
    private final String prefix;
    private final ClassLoader loader;
    private final Map<String, Object> cache = new HashMap<>();

    Syms(Properties props, int ns, ClassLoader loader) {
        this.props = props;
        this.prefix = "s." + ns + ".";
        this.loader = loader;
    }

    static String raw(Properties props, int ns, String key) {
        return props.getProperty("s." + ns + "." + key, "");
    }

    String[] alts(String key) {
        String v = props.getProperty(prefix + key, "");

        return v.isEmpty() ? new String[0] : v.split("\\|");
    }

    boolean has(String key) {
        return alts(key).length > 0;
    }

    private Class<?> load(String internal) {
        try {
            return Class.forName(internal.replace('/', '.'), false, loader);
        } catch(ClassNotFoundException | LinkageError e) {
            return null;
        }
    }

    private Object cached(String kind, String key, java.util.function.Function<String[], Object> find) {
        Object hit = cache.get(kind + key);
        if(hit == null) {
            hit = find.apply(alts(key));
            cache.put(kind + key, hit == null ? MISS : hit);
        }

        return hit == MISS ? null : hit;
    }

    Class<?> cls(String key) {
        return (Class<?>) cached("c:", key, alts -> {
            for(String a : alts) {
                Class<?> c = load(a.split(" ")[0]);
                if(c != null) {
                    return c;
                }
            }

            return null;
        });
    }

    Method method(String key) {
        return (Method) cached("m:", key, alts -> {
            for(String a : alts) {
                Method m = findMethod(a.split(" "));
                if(m != null) {
                    return m;
                }
            }

            return null;
        });
    }

    Field field(String key) {
        return (Field) cached("f:", key, alts -> {
            for(String a : alts) {
                Field f = findField(a.split(" "));
                if(f != null) {
                    return f;
                }
            }

            return null;
        });
    }

    private Method findMethod(String[] p) {
        Class<?> owner = p.length == 3 ? load(p[0]) : null;
        if(owner == null) {
            return null;
        }

        for(Class<?> k : Refl.lineage(owner)) {
            for(Method m : k.getDeclaredMethods()) {
                if(m.getName().equals(p[1]) && Type.getMethodDescriptor(m).equals(p[2])) {
                    return Refl.open(m);
                }
            }
        }

        return null;
    }

    private Field findField(String[] p) {
        Class<?> owner = p.length == 3 ? load(p[0]) : null;
        for(Class<?> k = owner; k != null; k = k.getSuperclass()) {
            for(Field f : k.getDeclaredFields()) {
                if(f.getName().equals(p[1]) && Type.getDescriptor(f.getType()).equals(p[2])) {
                    return Refl.open(f);
                }
            }
        }

        return null;
    }

    Object get(String key, Object target) {
        Field f = field(key);

        return f == null ? null : Refl.get(f, target);
    }

    Object call(String key, Object target, Object... args) {
        Method m = method(key);
        if(m == null) {
            throw new IllegalStateException("missing " + key);
        }

        return Refl.call(m, target, args);
    }

    int num(String key, Object target, int fallback) {
        Object v = get(key, target);

        return v instanceof Number ? ((Number) v).intValue() : fallback;
    }
}
