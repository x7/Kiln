package kiln.agent;

import java.awt.image.BufferedImage;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Queue;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ConcurrentLinkedQueue;

import static kiln.agent.Paint.*;

final class Ui {
    private static final float PAD = 24;
    private static final float CARD_W = 300;
    private static final int MAX_SERVERS = 3;
    private static final float ACTIONS_H = 42;
    private static final float COL_W = 320;
    private static final float GAP = 8;
    private static final float HOVER_S = 0.12f;
    private static final long REFRESH_MS = 10000;
    private static final long IDLE_MS = 250;
    private static final long TOAST_MS = 3800;
    private static final long FADE_MS = 250;
    private static final float ROW_H = 46;
    private static final float FOOT_H = 44;
    private static final float FIELD_H = 36;
    private static final int NAME_MAX = 16;
    private static final long BLINK_MS = 530;
    private static final long WATCH_MS = 5 * 60 * 1000;
    private static final long POLL_MS = 2000;
    private static final int[] LWJGL_KEYS = { 1, 14, 28, 156 };
    private static final int[] GLFW_KEYS = { 256, 259, 257, 335 };
    private static final int[] MS_COLORS = { 0xFFF25022, 0xFF7FBA00, 0xFF00A4EF, 0xFFFFB900 };
    private static final String COPYRIGHT = "Copyright Mojang AB. Do not distribute!";
    private static final String[][] GLYPHS = {
        { "single", "play" }, { "multi", "server" }, { "realms", "cloud" }, { "mod", "layers" }, { "access", "person" },
        { "option", "sliders" }, { "setting", "sliders" }, { "lang", "globe" }, { "quit", "power" }, { "exit", "power" },
    };

    private final Patch kiln;
    private final Syms s;
    private final Gfx g;
    private final Paint p = new Paint();
    private final Ping ping = new Ping();
    private final List<Hit> hits = new ArrayList<>();
    private final Queue<Runnable> later = new ConcurrentLinkedQueue<>();
    private final Map<String, Float> hover = new HashMap<>();
    private final Map<String, BufferedImage> pics = new ConcurrentHashMap<>();
    private volatile List<String[]> servers = Collections.emptyList();
    private volatile long fetched;
    private volatile boolean fetching;
    private volatile String status = "";
    private volatile String statusIcon = "info";
    private volatile long statusAt;
    private volatile boolean busy;
    private Gl gl;
    private Object screen;
    private boolean menu;
    private long menuAt;
    private float menuFade = 1f;
    private boolean adding;
    private final StringBuilder draft = new StringBuilder();
    private volatile String formError = "";
    private volatile long watchUntil;
    private volatile long polled;
    private volatile boolean polling;
    private final List<float[]> panes = new ArrayList<>();
    private Scene scene;
    private boolean scenic;
    private float[] chip = new float[4];
    private Hit popup = new Hit(0, 0, 0, 0, () -> { });
    private long painted;
    private float step;
    private boolean animating;
    private boolean forced;
    private float u;
    private float mx;
    private float my;
    private int target = -1;
    private int fw;
    private int fh;
    private float W;
    private float H;

    private static final class Hit {
        final float x0;
        final float y0;
        final float x1;
        final float y1;
        final Runnable action;

        Hit(float x0, float y0, float x1, float y1, Runnable action) {
            this.x0 = x0;
            this.y0 = y0;
            this.x1 = x1;
            this.y1 = y1;
            this.action = action;
        }

        boolean contains(float x, float y) {
            return x >= x0 && x < x1 && y >= y0 && y < y1;
        }
    }

    private static final class Item {
        final String label;
        final Object button;
        final boolean icon;

        Item(String label, Object button, boolean icon) {
            this.label = label;
            this.button = button;
            this.icon = icon;
        }
    }

    Ui(Patch kiln, Syms s) {
        this.kiln = kiln;
        this.s = s;
        this.g = new Gfx(s);
    }

    void render(Object screen, Object[] args) throws ClassNotFoundException {
        if(screen != this.screen && scene != null) {
            scene.reset();
        }

        if(screen != this.screen) {
            hover.clear();
            menu = false;
            forced = true;
        }

        this.screen = screen;
        Runnable r;
        while((r = later.poll()) != null) {
            r.run();
        }

        g.begin(screen, args);
        if(gl == null) {
            gl = new Gl(screen.getClass().getClassLoader());
        }

        if(scene == null) {
            scene = new Scene(kiln);
        }

        refresh();
        watch();
        gl.aim(mainTarget());
        int[] vp = gl.viewport();
        scene.want(vp[0], vp[1]);
        scenic = scene.update(gl);
        if(!scenic) {
            g.background();
        }

        if(!gl.core()) {
            g.sync();
        }

        frame(vp);
    }

    private int[] mainTarget() {
        if(!gl.core() || !s.has("target.color")) {
            return null;
        }

        Object mc = s.get("mc", screen);
        Object target = s.has("target") ? s.call("target", mc) : s.call("target.gr", s.get("mc.gr", mc));
        Object tex = s.get("target.color", target);
        if(tex == null) {
            return null;
        }

        return new int[] { (int) num(s.call("gltex.id", tex)), s.num("target.w", target, 0), s.num("target.h", target, 0) };
    }

    private void frame(int[] vp) {
        float k = vp[0] / (float) Math.max(1, g.w);
        u = Math.max(0.85f, Math.min(3f, vp[1] / 900f));
        mx = g.mx * k / u;
        my = g.my * k / u;
        boolean moved = target() != target;
        boolean resized = vp[0] != fw || vp[1] != fh;
        long now = System.currentTimeMillis();
        if(moved || resized || animating || forced || now - painted > IDLE_MS) {
            paint(vp, now);
        }

        gl.begin(fw, fh);
        if(scenic) {
            gl.cover(scene.frame, fw, fh, true);
        }

        scrim();
        for(float[] r : panes) {
            glass(r);
        }

        gl.image(fw, fh);
        gl.end();
    }

    private void paint(int[] vp, long now) {
        step = painted == 0 ? 1f : Math.min(1f / 30f, (now - painted) / 1000f);
        painted = now;
        fw = vp[0];
        fh = vp[1];
        W = fw / u;
        H = fh / u;
        animating = false;
        forced = false;

        int[] px = p.begin(fw, fh, u);
        try {
            draw();
        } finally {
            p.end();
        }

        target = target();
        gl.overlay(px, fw, fh);
    }

    private int target() {
        for(int i = 0; i < hits.size(); i++) {
            if(hits.get(i).contains(mx, my)) {
                return i;
            }
        }

        return -1;
    }

    private void scrim() {
        int clear = rgba(0, 0f);
        int top = rgba(0, 0.35f);
        int bottom = rgba(0, 0.5f);
        gl.shade(0, 0, fw, fh * 0.18f, new int[] { top, clear, clear, top });
        gl.shade(0, fh * 0.6f, fw, fh, new int[] { clear, bottom, bottom, clear });
    }

    private void glass(float[] r) {
        if(!scenic) {
            return;
        }

        float[] dev = new float[5];
        for(int i = 0; i < 5; i++) {
            dev[i] = r[i] * u;
        }

        gl.glass(scene.blur, dev, fw, fh);
    }

    private void pane(float x0, float y0, float x1, float y1, float r, float t) {
        float base = scenic ? 0.5f : 0.72f;
        tinted(x0, y0, x1, y1, r, base + 0.12f * t, 0.09f + 0.08f * t);
    }

    private void tinted(float x0, float y0, float x1, float y1, float r, float fill, float edge) {
        panes.add(new float[] { x0, y0, x1, y1, r });
        p.round(x0, y0, x1, y1, r, rgba(BG & 0xFFFFFF, fill), rgba(0xFFFFFF, edge));
    }

    void click(Object screen, Object[] args) {
        this.screen = screen;
        double[] at = pointer(args);
        if((int) at[2] != left()) {
            return;
        }

        float k = fw / (float) Math.max(1, g.w) / u;
        float x = (float) at[0] * k;
        float y = (float) at[1] * k;
        forced = true;
        if(menu && !popup.contains(x, y)) {
            menu = false;
            return;
        }

        for(Hit h : new ArrayList<>(hits)) {
            if(h.contains(x, y)) {
                h.action.run();
                return;
            }
        }
    }

    private static double num(Object o) {
        return ((Number) o).doubleValue();
    }

    private double[] pointer(Object[] args) {
        if(args.length >= 3) {
            return new double[] { num(args[0]), num(args[1]), num(args[2]) };
        }

        Object ev = args[0];

        return new double[] { num(s.call("ev.x", ev)), num(s.call("ev.y", ev)), num(s.call("ev.button", ev)) };
    }

    int left() {
        Object v = s.get("left", null);

        return v instanceof Number ? ((Number) v).intValue() : 0;
    }

    private boolean over(float x0, float y0, float x1, float y1) {
        return mx >= x0 && mx < x1 && my >= y0 && my < y1;
    }

    private float hov(String key, boolean on) {
        float cur = hover.containsKey(key) ? hover.get(key) : 0f;
        float target = on ? 1f : 0f;
        float next = cur < target ? Math.min(target, cur + step / HOVER_S) : Math.max(target, cur - step / HOVER_S);
        hover.put(key, next);
        animating |= next != target;

        return next;
    }

    private void draw() {
        hits.clear();
        panes.clear();
        brand();
        account();
        center(entries());
        if(s.has("connect.start") || s.has("connect")) {
            quickJoin();
        }

        p.lift(COPYRIGHT, W - PAD - p.width(COPYRIGHT, st(11, 400, 0)), H - PAD + 6 - line(11), st(11, 400, rgba(0xFFFFFF, 0.5f)));
        accountMenu();
        toast();
    }

    private static String glyph(String label) {
        String low = label.toLowerCase();
        for(String[] pair : GLYPHS) {
            if(low.contains(pair[0])) {
                return pair[1];
            }
        }

        return "grid";
    }

    private void brand() {
        p.logo(kiln, PAD, PAD + 2, 24);
        p.lift("Kiln", PAD + 32, PAD + 14 - line(16) / 2, st(16, 650, WHITE));
    }

    private Runnable action(Item it) {
        boolean active = !Boolean.FALSE.equals(s.get("w.active", it.button));

        return active ? () -> press(it.button) : null;
    }

    private void quickJoin() {
        List<String[]> list = servers;
        float rowH = line(13) + line(11.5f) + 10;
        int count = Math.min(MAX_SERVERS, Math.max(1, list.size()));
        float head = 12 + line(11) + 4;
        float room = W / 2 - COL_W / 2 - GAP - ACTIONS_H - GAP * 2 - PAD;
        if(room < 200) {
            return;
        }

        float y1 = H - PAD;
        float y0 = y1 - head - count * (rowH + 1) - 5;
        float x1 = PAD + Math.min(CARD_W, room);
        pane(PAD, y0, x1, y1, R_LG, 0);
        p.text("QUICK JOIN", PAD + 15, y0 + 12, st(11, 600, rgba(0xFFFFFF, 0.55f)).ls(0.06f));
        float y = y0 + head;
        if(list.isEmpty()) {
            p.mid("No servers yet", PAD + 15, y + rowH / 2, st(12.5f, 400, MUTED));
            return;
        }

        for(int i = 0; i < count; i++) {
            server(list.get(i), PAD + 5, y, x1 - 5, y + rowH);
            y += rowH + 1;
        }
    }

    private BufferedImage kilnIcon(String[] d) {
        if(d.length < 3 || d[2].isEmpty()) {
            return null;
        }

        return pics.computeIfAbsent("srv:" + d[1], k -> png(unhex(d[2])));
    }

    private void server(String[] d, float x0, float y0, float x1, float y1) {
        Ping.Result r = ping.get(d[1]);
        float t = hov("srv:" + d[1], over(x0, y0, x1, y1));
        hits.add(new Hit(x0, y0, x1, y1, () -> join(d)));
        if(t > 0) {
            p.round(x0, y0, x1, y1, R, rgba(0xFFFFFF, 0.07f * t), 0);
        }

        float mid = (y0 + y1) / 2;
        BufferedImage icon = r.image != null ? r.image : kilnIcon(d);
        thumb(icon, "server", x0 + 5, mid - 16, 32);

        float state = state(r, x1 - 8, mid);
        float left = x0 + 5 + 32 + 10;
        float max = x1 - 8 - state - 10 - left;
        float top = y0 + 5;
        p.clipText(d[0], left, top, st(13, 550, TEXT), max);
        p.clipText(sub(r), left, top + line(13), st(11.5f, 400, MUTED), max);
    }

    private void thumb(BufferedImage pic, String glyph, float x, float y, float size) {
        p.round(x, y, x + size, y + size, R_SM, SURFACE_3, 0);
        if(pic == null) {
            p.icon(kiln, glyph, x + size / 2, y + size / 2, size / 2, MUTED);
            return;
        }

        p.picture(pic, x, y, size, R_SM, pic.getWidth() > 8);
    }

    private static boolean live(Ping.Result r) {
        return r.online >= 0 && !r.failed;
    }

    private static String sub(Ping.Result r) {
        if(live(r)) {
            String ms = r.ms >= 0 ? " · " + r.ms + " ms" : "";

            return String.format("%,d online", r.online) + ms;
        }

        return r.failed ? "Can't reach" : "Pinging…";
    }

    private float state(Ping.Result r, float right, float mid) {
        if(live(r)) {
            p.dot(right - 3.5f, mid, 3.5f, OK);
            return 7;
        }

        if(r.failed) {
            return 0;
        }

        animating = true;
        p.spinner(right - 6.5f, mid, 13, ACCENT);

        return 13;
    }

    private String[] me(List<String[]> list, String id) {
        for(String[] a : list) {
            if(a[0].equals(id)) {
                return a;
            }
        }

        return new String[] { id, kiln.prop("name"), "offline" };
    }

    private BufferedImage head(String[] acc) {
        if(acc.length < 4) {
            return null;
        }

        return pics.computeIfAbsent("head:" + acc[0], k -> skin(acc[3]));
    }

    private static String kind(String kind) {
        return kind.equals("microsoft") ? "Microsoft account" : "Offline account";
    }

    private void account() {
        String[] me = me(kiln.accounts(), kiln.current());
        Type name = st(13, 600, TEXT);
        Type small = st(11.5f, 400, MUTED);
        String kind = kind(me[2]);
        float w = 8 + 28 + 10 + Math.max(p.width(me[1], name), p.width(kind, small)) + 12 + 14 + 10;
        float x1 = W - PAD;
        float x0 = x1 - Math.min(w, 260);
        float y0 = PAD - 6;
        float y1 = y0 + 44;
        chip = new float[] { x0, y0, x1, y1 };
        float t = hov("account", menu || over(x0, y0, x1, y1));
        hits.add(new Hit(x0, y0, x1, y1, this::toggleMenu));
        pane(x0, y0, x1, y1, R_LG, t);

        float mid = (y0 + y1) / 2;
        thumb(head(me), "user", x0 + 8, mid - 14, 28);
        float left = x0 + 8 + 28 + 10;
        twoLines(me[1], kind, left, mid, x1 - 10 - 14 - 12 - left);
        p.icon(kiln, menu ? "up" : "down", x1 - 10 - 7, mid, 14, mix(MUTED, TEXT, t));
    }

    private void toggleMenu() {
        menu = !menu;
        menuAt = System.currentTimeMillis();
        adding = false;
        if(menu) {
            poll(false);
        }
    }

    private void twoLines(String title, String sub, float left, float mid, float max) {
        float top = mid - (line(13) + line(11.5f)) / 2;
        p.clipText(title, left, top, st(13, 600, TEXT), max);
        p.clipText(sub, left, top + line(13), st(11.5f, 400, MUTED), max);
    }

    private void accountMenu() {
        if(!menu) {
            return;
        }

        List<String[]> list = kiln.accounts();
        String id = kiln.current();
        boolean msa = kiln.prop("msa").equals("1");
        float headH = 30;
        float addH = adding ? 6 + FIELD_H + 6 + line(11.5f) + 8 : FOOT_H;
        float footH = 9 + addH + (msa ? FOOT_H : 0);
        float x1 = chip[2];
        float x0 = x1 - Math.max(chip[2] - chip[0], 270);
        float open = Math.min(1f, (System.currentTimeMillis() - menuAt) / 160f);
        float e = 1f - (1f - open) * (1f - open) * (1f - open);
        animating |= open < 1f;
        float y0 = chip[3] + 8 - 6 * (1f - e);
        float y1 = y0 + headH + list.size() * ROW_H + footH + 6;

        menuFade = e;
        p.fade(e);
        p.shadow(x0, y0, x1, y1, R_LG, 10, 30, 0.45f);
        p.clear(x0, y0, x1, y1, R_LG);
        tinted(x0, y0, x1, y1, R_LG, scenic ? 0.78f : 0.92f, 0.12f);
        popup = new Hit(x0, y0, x1, y1, () -> { });
        hits.add(0, popup);
        p.mid("SWITCH ACCOUNT", x0 + 14, y0 + headH / 2 + 2, st(11, 600, rgba(0xFFFFFF, 0.5f)).ls(0.06f));

        float y = y0 + headH;
        for(String[] a : list) {
            accountRow(a, a[0].equals(id), x0 + 6, y, x1 - 6);
            y += ROW_H;
        }

        p.rect(x0 + 12, y + 4, x1 - 12, y + 5, rgba(0xFFFFFF, 0.08f));
        y += 9;
        if(adding) {
            form(x0 + 6, y + 6, x1 - 6);
        }

        if(!adding) {
            footRow("plus", "Add offline account", "Play with just a username", x0 + 6, y, x1 - 6, this::startAdding);
        }

        if(msa) {
            footRow("microsoft", "Sign in with Microsoft", "Finish in the Kiln window", x0 + 6, y + addH, x1 - 6, this::microsoft);
        }

        p.fade(1f);
        menuFade = 1f;
    }

    private float pickRow(String key, float x0, float y0, float x1, float y1, float base, Runnable act) {
        float t = hov(key, over(x0, y0, x1, y1));
        hits.add(0, new Hit(x0, y0, x1, y1, act));
        float bg = base + 0.07f * t;
        if(bg > 0) {
            p.round(x0, y0, x1, y1, R, rgba(0xFFFFFF, bg), 0);
        }

        return t;
    }

    private void accountRow(String[] a, boolean current, float x0, float y0, float x1) {
        String target = a[0];
        float mid = y0 + ROW_H / 2;
        pickRow("pick:" + target, x0, y0, x1, y0 + ROW_H, current ? 0.06f : 0f, () -> switchTo(target, current));
        thumb(head(a), "user", x0 + 8, mid - 15, 30);
        float left = x0 + 8 + 30 + 10;
        twoLines(a[1], kind(a[2]), left, mid, x1 - 10 - 16 - 8 - left);
        if(current) {
            p.icon(kiln, "check", x1 - 10 - 8, mid, 16, ACCENT);
        }
    }

    private void footRow(String glyph, String title, String sub, float x0, float y0, float x1, Runnable act) {
        float mid = y0 + FOOT_H / 2;
        pickRow("foot:" + glyph, x0, y0, x1, y0 + FOOT_H, 0f, act);
        if(glyph.equals("microsoft")) {
            p.round(x0 + 8, mid - 15, x0 + 38, mid + 15, R_SM, SURFACE_3, 0);
            squares(x0 + 23, mid, 5.5f);
        }

        if(!glyph.equals("microsoft")) {
            thumb(null, glyph, x0 + 8, mid - 15, 30);
        }

        float left = x0 + 8 + 30 + 10;
        twoLines(title, sub, left, mid, x1 - 10 - left);
    }

    private void squares(float cx, float cy, float q) {
        float gap = 1.5f;
        for(int i = 0; i < 4; i++) {
            float x = cx - q - gap / 2 + (i % 2) * (q + gap);
            float y = cy - q - gap / 2 + (i / 2) * (q + gap);
            p.rect(x, y, x + q, y + q, MS_COLORS[i]);
        }
    }

    private void form(float x0, float y0, float x1) {
        float bw = 60;
        float fx0 = x0 + 4;
        float fx1 = x1 - 4 - bw - 6;
        float fy1 = y0 + FIELD_H;
        float mid = y0 + FIELD_H / 2;
        hits.add(0, new Hit(fx0, y0, fx1, fy1, () -> { }));
        p.round(fx0, y0, fx1, fy1, R, mix(BG, 0xFF000000, 0.35f), rgba(ACCENT & 0xFFFFFF, 0.85f));

        String text = draft.toString();
        Type type = st(13, 500, TEXT);
        if(text.isEmpty()) {
            p.mid("Username", fx0 + 12, mid, st(13, 400, DIM));
        }

        p.mid(text, fx0 + 12, mid, type);
        float end = fx0 + 12 + p.width(text, type);
        if((System.currentTimeMillis() / BLINK_MS) % 2 == 0) {
            p.rect(end + 1, mid - 8, end + 2.5f, mid + 8, ACCENT);
        }

        boolean ready = draft.length() >= 3 && !busy;
        float bx0 = fx1 + 6;
        float bx1 = x1 - 4;
        float t = hov("form:add", ready && over(bx0, y0, bx1, fy1));
        if(ready) {
            hits.add(0, new Hit(bx0, y0, bx1, fy1, this::submit));
        }

        p.fade(menuFade * (ready ? 1f : 0.45f));
        p.round(bx0, y0, bx1, fy1, R, mix(ACCENT, ACCENT_HOVER, t), 0);
        Type go = st(13, 600, WHITE);
        p.mid("Add", (bx0 + bx1 - p.width("Add", go)) / 2, mid, go);
        p.fade(menuFade);

        String err = formError;
        String hint = err.isEmpty() ? "3-16 letters, numbers or _" : err;
        p.clipText(hint, fx0 + 2, fy1 + 6, st(11.5f, 400, err.isEmpty() ? DIM : ERR), x1 - 4 - fx0);
    }

    private void startAdding() {
        adding = true;
        draft.setLength(0);
        formError = "";
    }

    boolean key(Object screen, String tag, Object[] args) {
        if(!menu || !adding || screen != this.screen) {
            return false;
        }

        forced = true;
        if(tag.equals("type")) {
            type(codepoint(args[0]));
            return true;
        }

        // legacy keyTyped(char, int) carries both
        if(args.length == 2) {
            type((Character) args[0]);
            edit(LWJGL_KEYS, ((Number) args[1]).intValue());
            return true;
        }

        int code = args.length >= 3 ? (int) num(args[0]) : (int) num(s.call("kev.key", args[0]));
        edit(GLFW_KEYS, code);

        return true;
    }

    private int codepoint(Object arg) {
        if(arg instanceof Character) {
            return (Character) arg;
        }

        return (int) num(s.call("cev.cp", arg));
    }

    private void type(int c) {
        boolean fits = c < 128 && (Character.isLetterOrDigit(c) || c == '_');
        if(!fits || draft.length() >= NAME_MAX) {
            return;
        }

        draft.append((char) c);
        formError = "";
    }

    // TODO: ctrl+v paste
    private void edit(int[] keys, int code) {
        if(code == keys[0]) {
            adding = false;
            return;
        }

        if(code == keys[1] && draft.length() > 0) {
            draft.setLength(draft.length() - 1);
            formError = "";
            return;
        }

        if(code == keys[2] || code == keys[3]) {
            submit();
        }
    }

    private void submit() {
        String name = draft.toString();
        if(busy) {
            return;
        }

        if(name.length() < 3) {
            formError = "Username must be 3-16 characters";
            return;
        }

        busy = true;
        formError = "";
        say("Adding " + name + "…", "spinner");
        background("Kiln add account", () -> add(name));
    }

    private void add(String name) {
        try {
            String[] acc = kiln.addAccount(name);
            later.add(() -> {
                adding = false;
                menu = false;
            });
            fetch(acc[0]);
        } catch(Throwable e) {
            formError = e.getMessage();
            status = "";
            busy = false;
            forced = true;
        }
    }

    private void microsoft() {
        menu = false;
        background("Kiln sign-in", () -> {
            try {
                kiln.signIn();
                watchUntil = System.currentTimeMillis() + WATCH_MS;
                say("Finish signing in on the Kiln window", "external");
            } catch(Throwable e) {
                say("Couldn't start sign-in: " + e.getMessage(), "alert");
            }
        });
    }

    private void watch() {
        long now = System.currentTimeMillis();
        if(now < watchUntil && now - polled > POLL_MS) {
            poll(true);
        }
    }

    private void poll(boolean adopt) {
        if(polling) {
            return;
        }

        polling = true;
        polled = System.currentTimeMillis();
        Set<String> before = new HashSet<>();
        for(String[] a : kiln.accounts()) {
            before.add(a[0]);
        }

        background("Kiln accounts", () -> {
            try {
                List<String[]> now = kiln.reloadAccounts();
                forced = true;
                if(adopt) {
                    adopt(before, now);
                }
            } catch(Throwable t) {
                System.out.println("[Kiln] account list failed: " + t);
            } finally {
                polling = false;
            }
        });
    }

    private void adopt(Set<String> before, List<String[]> now) {
        for(String[] a : now) {
            if(!before.contains(a[0])) {
                watchUntil = 0;
                later.add(() -> switchTo(a[0], false));
                return;
            }
        }
    }

    private static boolean closing(Item it) {
        String g = glyph(it.label);

        return g.equals("sliders") || g.equals("power");
    }

    private static List<Item[]> rows(List<Item> wide) {
        List<Item[]> out = new ArrayList<>();
        int i = 0;
        while(i < wide.size()) {
            boolean full = i < 2 || i == wide.size() - 1;
            out.add(full ? new Item[] { wide.get(i) } : new Item[] { wide.get(i), wide.get(i + 1) });
            i += full ? 1 : 2;
        }

        return out;
    }

    private void center(List<Item> all) {
        List<Item> wide = new ArrayList<>();
        List<Item> tail = new ArrayList<>();
        List<Item> icons = new ArrayList<>();
        for(Item it : all) {
            List<Item> into = it.icon ? icons : (closing(it) ? tail : wide);
            into.add(it);
        }

        List<Item[]> rows = rows(wide);
        if(!tail.isEmpty() || !icons.isEmpty()) {
            rows.add(tail.toArray(new Item[0]));
        }

        Type title = st(46, 700, WHITE).ls(-0.025f).lh(1.1f);
        Type sub = st(12.5f, 500, SUB);
        float pill = line(12.5f) + 10;
        float head = title.line() + 10 + pill + 28;
        float body = rows.size() * (ACTIONS_H + GAP) - GAP;
        float cx = W / 2;
        float y = Math.max(PAD + 44, (H - head - body) / 2);

        String name = kiln.prop("instance");
        String loader = kiln.prop("loader");
        String shown = p.clip(name.isEmpty() ? "Minecraft" : name, title, W - PAD * 4);
        p.lift(shown, cx - p.width(shown, title) / 2, y, title);
        String line = "Minecraft " + kiln.prop("version") + (loader.isEmpty() ? "" : " · " + loader);
        float pw = p.width(line, sub) + 28;
        float py = y + title.line() + 10;
        pane(cx - pw / 2, py, cx + pw / 2, py + pill, pill / 2, 0);
        p.mid(line, cx - pw / 2 + 14, py + pill / 2, sub);

        y += head;
        for(int i = 0; i < rows.size(); i++) {
            row(rows.get(i), cx - COL_W / 2, cx + COL_W / 2, y, i == 0);
            y += ACTIONS_H + GAP;
        }

        flank(icons, cx, y - ACTIONS_H - GAP);
    }

    private void row(Item[] items, float x0, float x1, float y, boolean accent) {
        float w = (x1 - x0 - GAP * (items.length - 1)) / Math.max(1, items.length);
        for(int i = 0; i < items.length; i++) {
            float left = x0 + i * (w + GAP);
            button(items[i], left, y, left + w, accent && i == 0);
        }
    }

    private void flank(List<Item> icons, float cx, float y) {
        for(int i = 0; i < icons.size(); i++) {
            float out = COL_W / 2 + GAP + (i / 2) * (ACTIONS_H + GAP);
            float x0 = i % 2 == 0 ? cx - out - ACTIONS_H : cx + out;
            button(icons.get(i), x0, y, x0 + ACTIONS_H, false);
        }
    }

    private void button(Item it, float x0, float y, float x1, boolean accent) {
        Runnable act = action(it);
        float y1 = y + ACTIONS_H;
        float t = hov("btn:" + it.label, act != null && over(x0, y, x1, y1));
        if(act != null) {
            hits.add(new Hit(x0, y, x1, y1, act));
        }

        p.fade(act == null ? 0.45f : 1f);
        if(accent) {
            p.round(x0, y, x1, y1, R, mix(ACCENT, ACCENT_HOVER, t), 0);
        }

        if(!accent) {
            pane(x0, y, x1, y1, R, t);
        }

        label(it, x0, x1, y + ACTIONS_H / 2, accent, t);
        p.fade(1f);
    }

    private void label(Item it, float x0, float x1, float mid, boolean accent, float t) {
        if(it.icon) {
            p.icon(kiln, glyph(it.label), (x0 + x1) / 2, mid, 15, mix(MUTED, TEXT, t));
            return;
        }

        Type type = accent ? st(14.5f, 600, WHITE) : st(13, 550, TEXT);
        float icon = accent ? 14 : 15;
        float gap = accent ? 9 : 7;
        String text = p.clip(it.label, type, x1 - x0 - icon - gap - 24);
        float inner = icon + gap + p.width(text, type);
        float ix = (x0 + x1 - inner) / 2;
        p.icon(kiln, glyph(it.label), ix + icon / 2, mid, icon, type.color);
        p.mid(text, ix + icon + gap, mid, type);
    }

    private void toast() {
        long age = System.currentTimeMillis() - statusAt;
        if(status.isEmpty() || age > TOAST_MS + FADE_MS) {
            return;
        }

        float a = Math.min(1f, age / (float) FADE_MS) * Math.min(1f, (TOAST_MS + FADE_MS - age) / (float) FADE_MS);
        animating |= a < 1f || statusIcon.equals("spinner");
        Type type = st(13, 400, TEXT);
        String msg = p.clip(status, type, 360);
        float w = p.width(msg, type) + 24 + 26 + 2;
        float h = type.line() + 22;
        float x1 = W - 16;
        float y1 = H - 16 - line(11) - 10;
        float x0 = x1 - w;
        float y0 = y1 - h;

        p.fade(a);
        p.shadow(x0, y0, x1, y1, R_LG, 8, 24, 0.4f);
        p.round(x0, y0, x1, y1, R_LG, SURFACE_2, LINE_2);
        float mid = y0 + 12 + type.line() / 2;
        toastIcon(x0 + 13 + 8, mid);
        p.text(msg, x0 + 13 + 26, y0 + 11, type);
        p.fade(1f);
    }

    private void toastIcon(float cx, float cy) {
        if(statusIcon.equals("spinner")) {
            p.spinner(cx, cy, 15, ACCENT);
            return;
        }

        p.icon(kiln, statusIcon, cx, cy, 16, statusIcon.equals("alert") ? ERR : OK);
    }

    private List<Item> entries() {
        Object list = s.get("buttons", screen);
        Class<?> widget = s.cls("widget");
        List<Item> out = new ArrayList<>();
        if(!(list instanceof List)) {
            return out;
        }

        List<Item> icons = new ArrayList<>();
        List<Object> blank = new ArrayList<>();
        for(Object b : new ArrayList<Object>((List<?>) list)) {
            boolean usable = b != null && (widget == null || widget.isInstance(b)) && !Boolean.FALSE.equals(s.get("w.visible", b));
            if(!usable || s.num("w.h", b, 20) < 16) {
                continue;
            }

            String label = label(b);
            boolean icon = s.num("w.w", b, 200) <= 24;
            if(label.isEmpty() && icon) {
                blank.add(b);
            }

            if(label.isEmpty()) {
                continue;
            }

            List<Item> into = icon ? icons : out;
            into.add(new Item(label, b, icon));
        }

        // TODO: old versions only have the globe icon, revisit if a mod adds another
        if(icons.isEmpty() && blank.size() == 1) {
            icons.add(new Item("Language", blank.get(0), true));
        }

        out.addAll(icons);

        return out;
    }

    private String label(Object b) {
        Object msg = s.get("w.msg", b);
        if(msg != null && !(msg instanceof String)) {
            msg = text(msg);
        }

        String raw = msg == null ? "" : (String) msg;

        return raw.replaceAll("§.", "").replaceAll("(\\.\\.\\.|…)$", "").trim();
    }

    private static String text(Object component) {
        try {
            return (String) component.getClass().getMethod("getString").invoke(component);
        } catch(ReflectiveOperationException | RuntimeException e) {
            return "";
        }
    }

    private void press(Object b) {
        int x = s.num("w.x", b, 0);
        int y = s.num("w.y", b, 0);
        int w = s.num("w.w", b, 200);
        int h = s.num("w.h", b, 20);
        menu = false;
        kiln.press(screen, x + w / 2, y + h / 2, left());
    }

    private void say(String msg, String icon) {
        status = msg;
        statusIcon = icon;
        statusAt = System.currentTimeMillis();
        forced = true;
    }

    private void refresh() {
        long now = System.currentTimeMillis();
        if(fetching || now - fetched < REFRESH_MS) {
            return;
        }

        fetching = true;
        fetched = now;
        background("Kiln servers", () -> {
            try {
                servers = kiln.servers();
            } catch(Throwable t) {
                System.out.println("[Kiln] server list failed: " + t);
            } finally {
                fetching = false;
            }
        });
    }

    private static void background(String name, Runnable r) {
        Thread t = new Thread(r, name);
        t.setDaemon(true);
        t.start();
    }

    private void join(String[] d) {
        menu = false;
        Ping.Addr addr = Ping.Addr.parse(d[1]);
        Object mc = s.get("mc", screen);

        Method start = s.method("connect.start");
        if(start != null) {
            Refl.Filler f = new Refl.Filler().pool(screen, mc).strs(addr.host, d[0], d[1].trim()).nums(addr.port).hints("OTHER");
            f.build(s.cls("build.addr"), s.cls("build.data"));
            Refl.call(start, null, f.fill(start.getParameterTypes(), 0));
            return;
        }

        Constructor<?> ctor = connectCtor();
        Object[] vals = new Refl.Filler().pool(screen, mc).strs(addr.host).nums(addr.port).fill(ctor.getParameterTypes(), 0);
        try {
            open(mc, Refl.open(ctor).newInstance(vals));
        } catch(ReflectiveOperationException e) {
            throw Refl.rethrow(e.getCause() == null ? e : e.getCause());
        }
    }

    private Constructor<?> connectCtor() {
        for(Constructor<?> c : s.cls("connect").getDeclaredConstructors()) {
            List<Class<?>> types = Arrays.asList(c.getParameterTypes());
            if(types.contains(String.class) && types.contains(int.class)) {
                return c;
            }
        }

        throw new IllegalStateException("no way to connect on this version");
    }

    private void open(Object mc, Object next) {
        if(s.method("mc.open") != null) {
            s.call("mc.open", mc, next);
            return;
        }

        s.call("gui.open", s.get("mc.gui", mc), next);
    }

    private void switchTo(String id, boolean current) {
        menu = false;
        if(busy || current) {
            return;
        }

        busy = true;
        say("Switching account…", "spinner");
        background("Kiln account switch", () -> fetch(id));
    }

    private void fetch(String id) {
        try {
            String[] r = kiln.switchAccount(id);
            later.add(() -> use(r));
        } catch(Throwable e) {
            say("Couldn't switch: " + e.getMessage(), "alert");
            busy = false;
        }
    }

    private void use(String[] r) {
        try {
            Swap.apply(s, s.get("mc", screen), r);
            say("Playing as " + r[0], "check");
        } catch(Throwable e) {
            e.printStackTrace();
            say("Couldn't switch: " + e, "alert");
        }

        busy = false;
    }
}
