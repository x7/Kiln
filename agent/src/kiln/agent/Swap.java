package kiln.agent;

import java.io.File;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.net.Proxy;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;

final class Swap {
    private static final String API = "com.mojang.authlib.minecraft.UserApiService";
    private static final String SESSIONS = "com.mojang.authlib.minecraft.MinecraftSessionService";

    private final Syms s;
    private final Object mc;
    private final String name;
    private final UUID uuid;
    private final String rawUuid;
    private final String token;
    private final boolean offline;

    private Swap(Syms s, Object mc, String[] r) {
        this.s = s;
        this.mc = mc;
        this.name = r[0];
        this.rawUuid = r[1].replace("-", "");
        this.uuid = uuid(r[1]);
        this.token = r[2];
        this.offline = !r[3].equals("microsoft");
    }

    static UUID uuid(String raw) {
        if(raw.contains("-")) {
            return UUID.fromString(raw);
        }

        String s = raw.substring(0, 8) + "-" + raw.substring(8, 12) + "-" + raw.substring(12, 16) + "-" + raw.substring(16, 20) + "-" + raw.substring(20);

        return UUID.fromString(s);
    }

    static void apply(Syms s, Object mc, String[] r) {
        new Swap(s, mc, r).run();
    }

    private void run() {
        Field userF = s.field("mc.user");
        if(userF == null) {
            throw new IllegalStateException("no session field");
        }

        Object user = user(userF.getType());
        Refl.set(userF, mc, user);

        Object api = attempt("account services", this::api);
        if(api == null) {
            return;
        }

        setTyped(API, api);
        attempt("chat keys", () -> keys(api, user));
        attempt("reporting", () -> report(api));
        attempt("properties", () -> props(api));
        attempt("profile", this::profile);
    }

    private interface Step {
        Object run() throws Exception;
    }

    private static Object attempt(String what, Step step) {
        try {
            return step.run();
        } catch(Throwable t) {
            System.out.println("[Kiln] account switch: " + what + " skipped (" + t + ")");
            return null;
        }
    }

    private Object user(Class<?> type) {
        Constructor<?> best = null;
        for(Constructor<?> c : type.getDeclaredConstructors()) {
            if(best == null || c.getParameterCount() > best.getParameterCount()) {
                best = c;
            }
        }

        if(best == null) {
            throw new IllegalStateException("no session constructor");
        }

        Class<?>[] types = best.getParameterTypes();
        long strings = java.util.Arrays.stream(types).filter(t -> t == String.class).count();
        boolean hasUuid = java.util.Arrays.asList(types).contains(UUID.class);
        Refl.Filler f = new Refl.Filler().pool(uuid).hints(offline ? "LEGACY" : "MSA");
        if(hasUuid || strings == 2) {
            f.strs(name, token);
        }

        if(!hasUuid && strings != 2) {
            f.strs(name, rawUuid, token, offline ? "legacy" : "msa");
        }

        try {
            return Refl.open(best).newInstance(f.fill(types, 0));
        } catch(ReflectiveOperationException e) {
            throw Refl.rethrow(e.getCause() == null ? e : e.getCause());
        }
    }

    private void setTyped(String typeName, Object value) {
        for(Class<?> k = mc.getClass(); k != null; k = k.getSuperclass()) {
            for(Field f : k.getDeclaredFields()) {
                if(!Modifier.isStatic(f.getModifiers()) && f.getType().getName().equals(typeName)) {
                    Refl.set(Refl.open(f), mc, value);
                }
            }
        }
    }

    private Object offlineApi() throws Exception {
        return Class.forName(API, false, mc.getClass().getClassLoader()).getField("OFFLINE").get(null);
    }

    private Object api() throws Exception {
        if(s.field("mc.keys") == null && s.field("mc.report") == null) {
            return null;
        }

        if(offline) {
            return offlineApi();
        }

        Object made = attempt("user api", this::onlineApi);

        return made != null ? made : offlineApi();
    }

    private Object onlineApi() throws Exception {
        ClassLoader cl = mc.getClass().getClassLoader();
        Field auth = Refl.typed(mc.getClass(), "com.mojang.authlib.yggdrasil.YggdrasilAuthenticationService");
        if(auth != null) {
            Object svc = Refl.get(auth, mc);
            return svc.getClass().getMethod("createUserApiService", String.class).invoke(svc, token);
        }

        Class<?> disc = Class.forName("com.mojang.authlib.services.MinecraftServicesDiscoveryService", false, cl);
        Field proxyF = Refl.typed(mc.getClass(), Proxy.class.getName());
        Proxy proxy = proxyF == null ? Proxy.NO_PROXY : (Proxy) Refl.get(proxyF, mc);
        Object svc = disc.getMethod("create", Proxy.class, boolean.class).invoke(null, proxy, true);

        return svc.getClass().getMethod("createUserApiService", String.class).invoke(svc, token);
    }

    private Object gameDir() {
        Object dir = s.get("mc.dir", mc);

        return dir instanceof File ? ((File) dir).toPath() : dir;
    }

    private Object keys(Object api, Object user) {
        Field f = s.field("mc.keys");
        if(f == null) {
            return null;
        }

        Object keys = offline ? s.get("keys.empty", null) : null;
        Method create = s.method("keys.create");
        if(keys == null && create != null) {
            keys = Refl.call(create, null, new Refl.Filler().pool(api, user, gameDir(), uuid).fill(create.getParameterTypes(), 0));
        }

        if(keys == null) {
            keys = new Refl.Filler().pool(api, user, gameDir(), uuid).make(f.getType(), 0);
        }

        Refl.set(f, mc, keys);

        return keys;
    }

    private Object report(Object api) {
        Field f = s.field("mc.report");
        if(f == null || s.method("report.create") == null) {
            return null;
        }

        Object env = s.call("report.local", null);
        Object ctx = s.call("report.create", null, env, api);
        Refl.set(f, mc, ctx);

        return ctx;
    }

    private Object props(Object api) {
        Field f = s.field("mc.props");
        if(f == null) {
            return null;
        }

        CompletableFuture<Object> fut = CompletableFuture.supplyAsync(() -> fetchProps(api));
        Refl.set(f, mc, fut);

        return fut;
    }

    private static Object fetchProps(Object api) {
        try {
            return api.getClass().getMethod("fetchProperties").invoke(api);
        } catch(Exception e) {
            return offlineProps(api);
        }
    }

    private static Object offlineProps(Object api) {
        try {
            return Class.forName(API, false, api.getClass().getClassLoader()).getField("OFFLINE_PROPERTIES").get(null);
        } catch(ReflectiveOperationException e) {
            return null;
        }
    }

    private Object profile() {
        Field f = s.field("mc.profile");
        if(f == null) {
            return null;
        }

        Object sessions = offline ? null : sessionService();
        CompletableFuture<Object> fut = CompletableFuture.completedFuture(null);
        if(sessions != null) {
            fut = CompletableFuture.supplyAsync(() -> fetchProfile(sessions));
        }

        Refl.set(f, mc, fut);

        return fut;
    }

    private Object fetchProfile(Object sessions) {
        try {
            return sessions.getClass().getMethod("fetchProfile", UUID.class, boolean.class).invoke(sessions, uuid, true);
        } catch(Exception e) {
            return null;
        }
    }

    private Object sessionService() {
        Field direct = Refl.typed(mc.getClass(), SESSIONS);
        if(direct != null) {
            return Refl.get(direct, mc);
        }

        for(Field f : mc.getClass().getDeclaredFields()) {
            Object v = Modifier.isStatic(f.getModifiers()) ? null : Refl.get(Refl.open(f), mc);
            Object hit = v == null ? null : provided(v);
            if(hit != null) {
                return hit;
            }
        }

        return null;
    }

    private static Object provided(Object holder) {
        for(Method m : holder.getClass().getMethods()) {
            if(m.getParameterCount() == 0 && m.getReturnType().getName().equals(SESSIONS)) {
                return attempt("session service", () -> m.invoke(holder));
            }
        }

        return null;
    }
}
