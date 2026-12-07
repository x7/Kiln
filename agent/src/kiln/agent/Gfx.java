package kiln.agent;

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.HashSet;
import java.util.Set;

final class Gfx {
    private static final int G = 0;
    private static final int PLAIN = 1;

    private final Syms s;
    private final Set<String> broken = new HashSet<>();
    private int mode = -1;
    private Object spinFor;
    private Object spinObj;

    Object screen;
    Object ctx;
    int mx;
    int my;
    float pt;
    int w;
    int h;

    Gfx(Syms s) {
        this.s = s;
    }

    void begin(Object screen, Object[] args) {
        this.screen = screen;
        int base = args.length - 3;
        ctx = base > 0 ? args[0] : null;
        mx = ((Number) args[base]).intValue();
        my = ((Number) args[base + 1]).intValue();
        pt = ((Number) args[base + 2]).floatValue();
        w = s.num("width", screen, 320);
        h = s.num("height", screen, 240);
        if(mode < 0) {
            pick();
        }
    }

    private boolean fits(String key, Object target) {
        Method m = s.method(key);

        return m != null && target != null && m.getDeclaringClass().isInstance(target);
    }

    private void pick() {
        mode = fits("fill.g", ctx) ? G : PLAIN;
    }

    void sync() {
        if(mode == G) {
            return;
        }

        Method fill = s.method("fill.plain") != null ? s.method("fill.plain") : s.method("fill.grad");
        if(fill != null) {
            Refl.call(fill, screen, 0, 0, 1, 1, 0, 0);
            return;
        }

        Method pose = s.method("fill.pose");
        if(pose != null && ctx != null) {
            Refl.call(pose, screen, ctx, 0, 0, 1, 1, 0);
        }
    }

    void background() {
        String[] ways = { "pan", "field", "sky", "dirt" };
        for(String way : ways) {
            if(broken.contains(way)) {
                continue;
            }

            try {
                if(backdrop(way)) {
                    return;
                }
            } catch(RuntimeException e) {
                System.out.println("[Kiln] background " + way + " failed: " + e);
                broken.add(way);
            }
        }

    }

    private boolean backdrop(String way) {
        if(way.equals("pan")) {
            return mode == G && s.method("bg.pan") != null && s.call("bg.pan", screen, ctx, pt) == null;
        }

        if(way.equals("field")) {
            return spin(s.get("bg.field", screen)) || spin(spinner());
        }

        if(way.equals("sky")) {
            return s.method("bg.sky") != null && s.call("bg.sky", screen, mx, my, pt) == null;
        }

        return s.method("bg.dirt") != null && s.call("bg.dirt", screen) == null;
    }

    private Object spinner() {
        if(spinFor == screen) {
            return spinObj;
        }

        spinFor = screen;
        spinObj = scan();

        return spinObj;
    }

    private Object scan() {
        for(Field f : screen.getClass().getDeclaredFields()) {
            boolean plain = Modifier.isStatic(f.getModifiers()) || f.getType().isPrimitive() || f.getType().isArray();
            Object v = plain ? null : Refl.get(Refl.open(f), screen);
            if(v != null && spinMethod(v.getClass()) != null) {
                return v;
            }
        }

        return null;
    }

    private static Method spinMethod(Class<?> c) {
        Method two = Refl.shaped(c, null, float.class, float.class);

        return two != null ? two : Refl.shaped(c, null, float.class);
    }

    private boolean spin(Object panorama) {
        if(panorama == null || panorama.getClass().isArray()) {
            return false;
        }

        Method m = spinMethod(panorama.getClass());
        if(m == null) {
            return false;
        }

        Refl.call(m, panorama, pt, 1f);

        return true;
    }
}
