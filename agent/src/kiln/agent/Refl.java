package kiln.agent;

import java.lang.instrument.Instrumentation;
import java.lang.reflect.AccessibleObject;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Member;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Deque;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;

final class Refl {
    static Instrumentation inst;
    private static final Set<Object> opened = new HashSet<>();

    private Refl() {
    }

    static <T extends AccessibleObject> T open(T o) {
        try {
            o.setAccessible(true);
        } catch(RuntimeException e) {
            openModule(((Member) o).getDeclaringClass());
            o.setAccessible(true);
        }

        return o;
    }

    private static synchronized void openModule(Class<?> c) {
        try {
            Method getModule = Class.class.getMethod("getModule");
            Object mod = getModule.invoke(c);
            if(inst == null || !opened.add(mod)) {
                return;
            }

            Object me = getModule.invoke(Refl.class);
            Set<?> pkgs = (Set<?>) mod.getClass().getMethod("getPackages").invoke(mod);
            Map<String, Set<Object>> opens = new HashMap<>();
            for(Object p : pkgs) {
                opens.put((String) p, Collections.singleton(me));
            }

            Class<?> moduleType = Class.forName("java.lang.Module");
            Method redefine = Instrumentation.class.getMethod("redefineModule", moduleType, Set.class, Map.class, Map.class, Set.class, Map.class);
            redefine.invoke(inst, mod, Collections.emptySet(), Collections.emptyMap(), opens, Collections.emptySet(), Collections.emptyMap());
        } catch(ReflectiveOperationException e) {
            System.out.println("[Kiln] couldn't open " + c.getName() + ": " + e);
        }
    }

    static Object call(Method m, Object target, Object... args) {
        Class<?>[] types = m.getParameterTypes();
        Object[] real = new Object[types.length];
        for(int i = 0; i < types.length; i++) {
            real[i] = coerce(i < args.length ? args[i] : null, types[i]);
        }

        try {
            return m.invoke(Modifier.isStatic(m.getModifiers()) ? null : target, real);
        } catch(InvocationTargetException e) {
            throw rethrow(e.getCause());
        } catch(IllegalAccessException e) {
            throw new IllegalStateException(e);
        }
    }

    static RuntimeException rethrow(Throwable t) {
        if(t instanceof RuntimeException) {
            return (RuntimeException) t;
        }

        if(t instanceof Error) {
            throw (Error) t;
        }

        return new IllegalStateException(t);
    }

    static Object coerce(Object v, Class<?> t) {
        if(!(v instanceof Number) || !t.isPrimitive()) {
            return v;
        }

        Number n = (Number) v;
        if(t == int.class) {
            return n.intValue();
        }

        if(t == float.class) {
            return n.floatValue();
        }

        if(t == double.class) {
            return n.doubleValue();
        }

        if(t == long.class) {
            return n.longValue();
        }

        return v;
    }

    static Object get(Field f, Object target) {
        try {
            return f.get(target);
        } catch(IllegalAccessException e) {
            throw new IllegalStateException(e);
        }
    }

    static void set(Field f, Object target, Object value) {
        try {
            f.set(target, value);
        } catch(IllegalAccessException e) {
            throw new IllegalStateException(e);
        }
    }

    static List<Class<?>> lineage(Class<?> c) {
        List<Class<?>> out = new ArrayList<>();
        Deque<Class<?>> todo = new ArrayDeque<>();
        todo.add(c);
        while(!todo.isEmpty()) {
            Class<?> cur = todo.poll();
            if(out.contains(cur)) {
                continue;
            }

            out.add(cur);
            if(cur.getSuperclass() != null) {
                todo.add(cur.getSuperclass());
            }

            todo.addAll(Arrays.asList(cur.getInterfaces()));
        }

        return out;
    }

    static Method shaped(Class<?> c, String name, Class<?>... params) {
        for(Class<?> k : lineage(c)) {
            for(Method m : k.getDeclaredMethods()) {
                boolean named = name == null || m.getName().equals(name);
                if(named && Arrays.equals(m.getParameterTypes(), params) && !Modifier.isStatic(m.getModifiers())) {
                    return open(m);
                }
            }
        }

        return null;
    }

    static Field typed(Class<?> owner, String typeName) {
        for(Class<?> k = owner; k != null; k = k.getSuperclass()) {
            for(Field f : k.getDeclaredFields()) {
                if(f.getType().getName().equals(typeName) && !Modifier.isStatic(f.getModifiers())) {
                    return open(f);
                }
            }
        }

        return null;
    }

    static final class Filler {
        final List<Object> pool = new ArrayList<>();
        final Deque<String> strs = new ArrayDeque<>();
        final Deque<Number> nums = new ArrayDeque<>();
        final Set<Class<?>> buildable = new HashSet<>();
        final Set<String> hints = new HashSet<>();

        Filler pool(Object... o) {
            pool.addAll(Arrays.asList(o));
            return this;
        }

        Filler strs(String... s) {
            strs.addAll(Arrays.asList(s));
            return this;
        }

        Filler nums(Number... n) {
            nums.addAll(Arrays.asList(n));
            return this;
        }

        Filler hints(String... h) {
            for(String s : h) {
                hints.add(s.toUpperCase());
            }

            return this;
        }

        Filler build(Class<?>... c) {
            for(Class<?> k : c) {
                if(k != null) {
                    buildable.add(k);
                }
            }

            return this;
        }

        Object[] fill(Class<?>[] types, int depth) {
            Object[] out = new Object[types.length];
            for(int i = 0; i < types.length; i++) {
                out[i] = one(types[i], depth);
            }

            return out;
        }

        private Object fromPool(Class<?> t) {
            Class<?> boxed = box(t);
            for(Object o : pool) {
                if(o != null && boxed.isInstance(o)) {
                    return o;
                }
            }

            return null;
        }

        Object one(Class<?> t, int depth) {
            Object hit = t == String.class ? null : fromPool(t);
            if(hit != null) {
                return hit;
            }

            if(t == String.class) {
                return strs.poll();
            }

            if(t == boolean.class) {
                return false;
            }

            if(t.isPrimitive()) {
                Number n = nums.poll();
                return coerce(n == null ? 0 : n, t);
            }

            if(t.isEnum()) {
                return constant(t);
            }

            if(t == Optional.class) {
                return Optional.empty();
            }

            if(buildable.contains(t) && depth < 3) {
                return make(t, depth + 1);
            }

            return null;
        }

        private Object constant(Class<?> t) {
            Object[] all = t.getEnumConstants();
            for(Object c : all) {
                if(hints.contains(((Enum<?>) c).name().toUpperCase())) {
                    return c;
                }
            }

            return all.length == 0 ? null : all[all.length - 1];
        }

        private boolean simple(Class<?> t) {
            return t.isPrimitive() || t == String.class || t.isEnum() || t == Optional.class || buildable.contains(t) || fromPool(t) != null;
        }

        Object make(Class<?> t, int depth) {
            Constructor<?> best = null;
            for(Constructor<?> c : t.getDeclaredConstructors()) {
                boolean ok = Arrays.stream(c.getParameterTypes()).allMatch(this::simple);
                if(ok && (best == null || c.getParameterCount() > best.getParameterCount())) {
                    best = c;
                }
            }

            if(best == null) {
                return null;
            }

            try {
                return open(best).newInstance(fill(best.getParameterTypes(), depth));
            } catch(InvocationTargetException e) {
                throw rethrow(e.getCause());
            } catch(ReflectiveOperationException e) {
                throw new IllegalStateException(e);
            }
        }
    }

    static Class<?> box(Class<?> t) {
        if(!t.isPrimitive()) {
            return t;
        }

        if(t == int.class) {
            return Integer.class;
        }

        if(t == boolean.class) {
            return Boolean.class;
        }

        if(t == float.class) {
            return Float.class;
        }

        if(t == double.class) {
            return Double.class;
        }

        return t == long.class ? Long.class : Object.class;
    }
}
