package kiln.agent;

import java.lang.reflect.Method;
import java.nio.Buffer;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.FloatBuffer;
import java.nio.IntBuffer;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

final class Gl {
    private static final int TEXTURE_2D = 0x0DE1;
    private static final int BLEND = 0x0BE2;
    private static final int DEPTH = 0x0B71;
    private static final int CULL = 0x0B44;
    private static final int SCISSOR = 0x0C11;
    private static final int LIGHTING = 0x0B50;
    private static final int ALPHA_TEST = 0x0BC0;
    private static final int ONE = 1;
    private static final int SRC_ALPHA = 0x0302;
    private static final int ONE_MINUS_SRC_ALPHA = 0x0303;
    private static final int ALL_ATTRIBS = 0x000FFFFF;
    private static final int ALL_CLIENT = 0xFFFFFFFF;
    private static final int PROJECTION = 0x1701;
    private static final int MODELVIEW = 0x1700;
    private static final int TRIANGLES = 0x0004;
    private static final int SMOOTH = 0x1D01;
    private static final int VIEWPORT = 0x0BA2;
    private static final int VERSION = 0x1F02;
    private static final int PROFILE_MASK = 0x9126;
    private static final int NEAREST = 0x2600;
    private static final int MIN_FILTER = 0x2801;
    private static final int MAG_FILTER = 0x2800;
    private static final int RGBA8 = 0x8058;
    private static final int BGRA = 0x80E1;
    private static final int INT_REV = 0x8367;
    private static final int UNPACK_ROW_LENGTH = 0x0CF2;
    private static final int UNPACK_SKIP_ROWS = 0x0CF3;
    private static final int UNPACK_SKIP_PIXELS = 0x0CF4;
    private static final int UNPACK_ALIGNMENT = 0x0CF5;
    private static final int RGBA = 0x1908;
    private static final int UNSIGNED_BYTE = 0x1401;
    private static final int FLOAT = 0x1406;
    private static final int LINEAR = 0x2601;
    private static final int WRAP_S = 0x2802;
    private static final int WRAP_T = 0x2803;
    private static final int CLAMP = 0x812F;
    private static final int TEXTURE0 = 0x84C0;
    private static final int ACTIVE_TEXTURE = 0x84E0;
    private static final int TEXTURE_BINDING = 0x8069;
    private static final int SAMPLER_BINDING = 0x8919;
    private static final int PROGRAM = 0x8B8D;
    private static final int VAO = 0x85B5;
    private static final int ARRAY_BUFFER = 0x8892;
    private static final int ARRAY_BINDING = 0x8894;
    private static final int UNPACK_BUFFER = 0x88EC;
    private static final int UNPACK_BINDING = 0x88EF;
    private static final int STREAM_DRAW = 0x88E0;
    private static final int VERTEX_SHADER = 0x8B31;
    private static final int FRAGMENT_SHADER = 0x8B30;
    private static final int COMPILE_STATUS = 0x8B81;
    private static final int LINK_STATUS = 0x8B82;
    private static final int DRAW_FRAMEBUFFER = 0x8CA9;
    private static final int DRAW_BINDING = 0x8CA6;
    private static final int COLOR0 = 0x8CE0;
    private static final int[] BLEND_PARTS = { 0x80C9, 0x80C8, 0x80CB, 0x80CA };
    private static final int[] SWITCHES = { BLEND, DEPTH, CULL, SCISSOR };
    private static final int WHITE = 0xFFFFFFFF;
    private static final int STRIDE = 8;
    private static final int ARC = 8;
    private static final String[] CLASSES = { "GL33", "GL30", "GL20", "GL15", "GL14", "GL13", "GL11" };

    private static final String VS = "#version 150\n"
        + "in vec2 pos;\nin vec2 uv;\nin vec4 col;\nuniform vec2 size;\nout vec2 vuv;\nout vec4 vcol;\n"
        + "void main() {\n    vuv = uv;\n    vcol = col;\n"
        + "    gl_Position = vec4(pos.x / size.x * 2.0 - 1.0, 1.0 - pos.y / size.y * 2.0, 0.0, 1.0);\n}\n";
    private static final String FS = "#version 150\n"
        + "in vec2 vuv;\nin vec4 vcol;\nuniform sampler2D tex;\nuniform float textured;\nout vec4 frag;\n"
        + "void main() {\n    frag = textured > 0.5 ? vcol * texture(tex, vuv) : vcol;\n}\n";

    static final class Tex {
        int id = -1;
        int w;
        int h;
    }

    private final Class<?>[] gl;
    private final String getter;
    private final boolean core;
    private final boolean samplers;
    private final Map<String, Method> methods = new HashMap<>();
    private final IntBuffer query = ByteBuffer.allocateDirect(64).order(ByteOrder.nativeOrder()).asIntBuffer();
    private final Tex ui = new Tex();
    private float[] verts = new float[STRIDE * 256];
    private int count;
    private FloatBuffer staged;
    private IntBuffer pixels;
    private int program = -1;
    private int vao;
    private int vbo;
    private int sizeAt;
    private int texturedAt;
    private int[] saved;
    private boolean[] enabled;
    private int[] aim;
    private int[] attached;
    private int[] kept;
    private int fbo = -1;

    Gl(ClassLoader loader) {
        current(loader);
        gl = classes(loader);
        getter = has("glGetIntegerv") ? "glGetIntegerv" : "glGetInteger";
        float version = version((String) call("glGetString", VERSION));
        core = version >= 3.2f && (integer(PROFILE_MASK) & 1) != 0;
        samplers = core && version >= 3.3f;
    }

    boolean core() {
        return core;
    }

    private static void current(ClassLoader loader) {
        Class<?> caps;
        try {
            caps = Class.forName("org.lwjgl.opengl.GL", true, loader);
        } catch(ClassNotFoundException e) {
            return;
        }

        try {
            caps.getMethod("getCapabilities").invoke(null);
        } catch(ReflectiveOperationException e) {
            throw new IllegalStateException("no OpenGL context on the render thread, the game is probably using Vulkan");
        }
    }

    private static Class<?>[] classes(ClassLoader loader) {
        List<Class<?>> out = new ArrayList<>();
        for(String name : CLASSES) {
            try {
                out.add(Class.forName("org.lwjgl.opengl." + name, true, loader));
            } catch(ClassNotFoundException | LinkageError e) {
                continue;
            }
        }

        return out.toArray(new Class<?>[0]);
    }

    private static float version(String s) {
        if(s == null) {
            return 0;
        }

        Matcher m = Pattern.compile("^(\\d+)\\.(\\d+)").matcher(s.trim());

        return m.find() ? Integer.parseInt(m.group(1)) + Integer.parseInt(m.group(2)) / 10f : 0;
    }

    private boolean has(String name) {
        for(Class<?> c : gl) {
            if(Arrays.stream(c.getMethods()).anyMatch(m -> m.getName().equals(name))) {
                return true;
            }
        }

        return false;
    }

    private Method find(String name, Object[] args) {
        for(Class<?> c : gl) {
            for(Method m : c.getMethods()) {
                if(m.getName().equals(name) && accepts(m.getParameterTypes(), args)) {
                    return m;
                }
            }
        }

        throw new IllegalStateException("no GL method " + name);
    }

    private static boolean accepts(Class<?>[] types, Object[] args) {
        if(types.length != args.length) {
            return false;
        }

        for(int i = 0; i < types.length; i++) {
            if(!Refl.box(types[i]).isInstance(args[i])) {
                return false;
            }
        }

        return true;
    }

    private Object call(String name, Object... args) {
        StringBuilder key = new StringBuilder(name);
        for(Object a : args) {
            key.append(',').append(a.getClass().getSimpleName());
        }

        Method m = methods.computeIfAbsent(key.toString(), k -> find(name, args));

        return Refl.call(m, null, args);
    }

    private int integer(int what) {
        query.clear();
        call(getter, what, query);

        return query.get(0);
    }

    void aim(int[] target) {
        aim = target;
    }

    int[] viewport() {
        if(aim != null) {
            return new int[] { aim[1], aim[2] };
        }

        query.clear();
        call(getter, VIEWPORT, query);

        return new int[] { query.get(2), query.get(3) };
    }

    void overlay(int[] argb, int w, int h) {
        if(pixels == null || pixels.capacity() < argb.length) {
            pixels = ByteBuffer.allocateDirect(argb.length * 4).order(ByteOrder.nativeOrder()).asIntBuffer();
        }

        pixels.clear();
        pixels.put(argb, 0, w * h).flip();
        upload(ui, pixels, w, h, false);
    }

    void upload(Tex t, Buffer data, int w, int h, boolean bytes) {
        int[] keep = keepTexture();
        unpack();
        if(t.id < 0) {
            t.id = (Integer) call("glGenTextures");
        }

        int format = bytes ? RGBA : BGRA;
        int type = bytes ? UNSIGNED_BYTE : INT_REV;
        call("glBindTexture", TEXTURE_2D, t.id);
        if(w != t.w || h != t.h) {
            int filter = bytes ? LINEAR : NEAREST;
            call("glTexParameteri", TEXTURE_2D, MIN_FILTER, filter);
            call("glTexParameteri", TEXTURE_2D, MAG_FILTER, filter);
            call("glTexParameteri", TEXTURE_2D, WRAP_S, CLAMP);
            call("glTexParameteri", TEXTURE_2D, WRAP_T, CLAMP);
            call("glTexImage2D", TEXTURE_2D, 0, RGBA8, w, h, 0, format, type, data);
            t.w = w;
            t.h = h;
        }

        call("glTexSubImage2D", TEXTURE_2D, 0, 0, 0, w, h, format, type, data);
        restoreTexture(keep);
    }

    private int[] keepTexture() {
        if(!core) {
            call("glPushAttrib", ALL_ATTRIBS);
            call("glPushClientAttrib", ALL_CLIENT);
            return null;
        }

        int active = integer(ACTIVE_TEXTURE);
        call("glActiveTexture", TEXTURE0);
        int[] keep = { active, integer(TEXTURE_BINDING), integer(UNPACK_BINDING) };
        call("glBindBuffer", UNPACK_BUFFER, 0);

        return keep;
    }

    private void restoreTexture(int[] keep) {
        if(!core) {
            call("glPopClientAttrib");
            call("glPopAttrib");
            return;
        }

        call("glBindTexture", TEXTURE_2D, keep[1]);
        call("glBindBuffer", UNPACK_BUFFER, keep[2]);
        call("glActiveTexture", keep[0]);
    }

    private void unpack() {
        call("glPixelStorei", UNPACK_ROW_LENGTH, 0);
        call("glPixelStorei", UNPACK_SKIP_ROWS, 0);
        call("glPixelStorei", UNPACK_SKIP_PIXELS, 0);
        call("glPixelStorei", UNPACK_ALIGNMENT, 4);
    }

    void begin(int w, int h) {
        if(core) {
            beginCore(w, h);
            return;
        }

        call("glPushAttrib", ALL_ATTRIBS);
        call("glMatrixMode", PROJECTION);
        call("glPushMatrix");
        call("glLoadIdentity");
        call("glOrtho", 0.0, (double) w, (double) h, 0.0, -1.0, 1.0);
        call("glMatrixMode", MODELVIEW);
        call("glPushMatrix");
        call("glLoadIdentity");
        call("glDisable", DEPTH);
        call("glDisable", CULL);
        call("glDisable", LIGHTING);
        call("glDisable", ALPHA_TEST);
        call("glEnable", BLEND);
        call("glBlendFunc", SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
        call("glShadeModel", SMOOTH);
    }

    void end() {
        if(core) {
            endCore();
            return;
        }

        call("glMatrixMode", MODELVIEW);
        call("glPopMatrix");
        call("glMatrixMode", PROJECTION);
        call("glPopMatrix");
        call("glPopAttrib");
    }

    private void beginCore(int w, int h) {
        if(program < 0) {
            setup();
        }

        int active = integer(ACTIVE_TEXTURE);
        call("glActiveTexture", TEXTURE0);
        saved = new int[] { integer(PROGRAM), integer(VAO), integer(ARRAY_BINDING), active, integer(TEXTURE_BINDING), samplers ? integer(SAMPLER_BINDING) : 0, 0, 0, 0, 0 };
        for(int i = 0; i < BLEND_PARTS.length; i++) {
            saved[6 + i] = integer(BLEND_PARTS[i]);
        }

        enabled = new boolean[SWITCHES.length];
        for(int i = 0; i < SWITCHES.length; i++) {
            enabled[i] = (Boolean) call("glIsEnabled", SWITCHES[i]);
            toggle(SWITCHES[i], SWITCHES[i] == BLEND);
        }

        if(samplers) {
            call("glBindSampler", 0, 0);
        }

        if(aim != null) {
            bindTarget();
        }

        call("glBlendFuncSeparate", SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
        call("glUseProgram", program);
        call("glBindVertexArray", vao);
        call("glBindBuffer", ARRAY_BUFFER, vbo);
        call("glUniform2f", sizeAt, (float) w, (float) h);
    }

    private void endCore() {
        if(kept != null) {
            call("glBindFramebuffer", DRAW_FRAMEBUFFER, kept[0]);
            call("glViewport", kept[1], kept[2], kept[3], kept[4]);
            kept = null;
        }

        for(int i = 0; i < SWITCHES.length; i++) {
            toggle(SWITCHES[i], enabled[i]);
        }

        call("glBlendFuncSeparate", saved[6], saved[7], saved[8], saved[9]);
        if(samplers) {
            call("glBindSampler", 0, saved[5]);
        }

        call("glBindTexture", TEXTURE_2D, saved[4]);
        call("glActiveTexture", saved[3]);
        call("glBindBuffer", ARRAY_BUFFER, saved[2]);
        call("glBindVertexArray", saved[1]);
        call("glUseProgram", saved[0]);
    }

    private void bindTarget() {
        query.clear();
        call(getter, VIEWPORT, query);
        int[] view = { query.get(0), query.get(1), query.get(2), query.get(3) };
        kept = new int[] { integer(DRAW_BINDING), view[0], view[1], view[2], view[3] };
        if(fbo < 0) {
            fbo = (Integer) call("glGenFramebuffers");
        }

        call("glBindFramebuffer", DRAW_FRAMEBUFFER, fbo);
        if(!Arrays.equals(attached, aim)) {
            call("glFramebufferTexture2D", DRAW_FRAMEBUFFER, COLOR0, TEXTURE_2D, aim[0], 0);
            attached = aim.clone();
        }

        call("glViewport", 0, 0, aim[1], aim[2]);
    }

    private void toggle(int cap, boolean on) {
        call(on ? "glEnable" : "glDisable", cap);
    }

    private void setup() {
        int prog = (Integer) call("glCreateProgram");
        call("glAttachShader", prog, shader(VERTEX_SHADER, VS));
        call("glAttachShader", prog, shader(FRAGMENT_SHADER, FS));
        String[] attrs = { "pos", "uv", "col" };
        for(int i = 0; i < attrs.length; i++) {
            call("glBindAttribLocation", prog, i, attrs[i]);
        }

        call("glLinkProgram", prog);
        if((Integer) call("glGetProgrami", prog, LINK_STATUS) == 0) {
            throw new IllegalStateException("overlay shader didn't link: " + call("glGetProgramInfoLog", prog));
        }

        int[] keep = { integer(PROGRAM), integer(VAO), integer(ARRAY_BINDING) };
        call("glUseProgram", prog);
        call("glUniform1i", (Integer) call("glGetUniformLocation", prog, "tex"), 0);
        sizeAt = (Integer) call("glGetUniformLocation", prog, "size");
        texturedAt = (Integer) call("glGetUniformLocation", prog, "textured");
        vao = (Integer) call("glGenVertexArrays");
        vbo = (Integer) call("glGenBuffers");
        call("glBindVertexArray", vao);
        call("glBindBuffer", ARRAY_BUFFER, vbo);
        int[] sizes = { 2, 2, 4 };
        int off = 0;
        for(int i = 0; i < sizes.length; i++) {
            call("glEnableVertexAttribArray", i);
            call("glVertexAttribPointer", i, sizes[i], FLOAT, false, STRIDE * 4, (long) off * 4);
            off += sizes[i];
        }

        call("glBindBuffer", ARRAY_BUFFER, keep[2]);
        call("glBindVertexArray", keep[1]);
        call("glUseProgram", keep[0]);
        program = prog;
    }

    private int shader(int kind, String src) {
        int id = (Integer) call("glCreateShader", kind);
        call("glShaderSource", id, src);
        call("glCompileShader", id);
        if((Integer) call("glGetShaderi", id, COMPILE_STATUS) == 0) {
            throw new IllegalStateException("overlay shader didn't compile: " + call("glGetShaderInfoLog", id));
        }

        return id;
    }

    private void put(float x, float y, float u, float v, int c) {
        if((count + 1) * STRIDE > verts.length) {
            verts = Arrays.copyOf(verts, verts.length * 2);
        }

        float[] row = { x, y, u, v, (c >> 16 & 255) / 255f, (c >> 8 & 255) / 255f, (c & 255) / 255f, (c >>> 24) / 255f };
        System.arraycopy(row, 0, verts, count * STRIDE, STRIDE);
        count++;
    }

    private void flush(Tex t) {
        if(core) {
            flushCore(t);
        }

        if(!core) {
            flushLegacy(t);
        }

        count = 0;
    }

    private void flushCore(Tex t) {
        int len = count * STRIDE;
        if(staged == null || staged.capacity() < len) {
            staged = ByteBuffer.allocateDirect(verts.length * 4).order(ByteOrder.nativeOrder()).asFloatBuffer();
        }

        staged.clear();
        staged.put(verts, 0, len).flip();
        call("glBufferData", ARRAY_BUFFER, staged, STREAM_DRAW);
        call("glUniform1f", texturedAt, t == null ? 0f : 1f);
        if(t != null) {
            call("glBindTexture", TEXTURE_2D, t.id);
        }

        call("glDrawArrays", TRIANGLES, 0, count);
    }

    private void flushLegacy(Tex t) {
        toggle(TEXTURE_2D, t != null);
        if(t != null) {
            call("glBindTexture", TEXTURE_2D, t.id);
        }

        call("glBegin", TRIANGLES);
        for(int i = 0; i < count; i++) {
            int at = i * STRIDE;
            call("glColor4f", verts[at + 4], verts[at + 5], verts[at + 6], verts[at + 7]);
            call("glTexCoord2f", verts[at + 2], verts[at + 3]);
            call("glVertex2f", verts[at], verts[at + 1]);
        }

        call("glEnd");
    }

    private void quad(float[][] at, int[] colors, float w, float h, boolean flip) {
        int[] order = { 0, 1, 2, 0, 2, 3 };
        for(int i : order) {
            float x = at[i][0];
            float y = at[i][1];
            put(x, y, x / w, flip ? 1f - y / h : y / h, colors[i]);
        }
    }

    void shade(float x0, float y0, float x1, float y1, int[] corners) {
        float[][] at = { { x0, y0 }, { x0, y1 }, { x1, y1 }, { x1, y0 } };
        quad(at, corners, 1, 1, false);
        flush(null);
    }

    void image(float w, float h) {
        cover(ui, w, h, false);
    }

    void cover(Tex t, float w, float h, boolean flip) {
        float[][] at = { { 0, 0 }, { 0, h }, { w, h }, { w, 0 } };
        quad(at, new int[] { WHITE, WHITE, WHITE, WHITE }, w, h, flip);
        flush(t);
    }

    void glass(Tex t, float[] r, float w, float h) {
        float[][] corners = { { r[2] - r[4], r[1] + r[4] }, { r[2] - r[4], r[3] - r[4] }, { r[0] + r[4], r[3] - r[4] }, { r[0] + r[4], r[1] + r[4] } };
        float[] ring = new float[(4 * (ARC + 1) + 1) * 2];
        int n = 0;
        for(int c = 0; c <= 4; c++) {
            n = arc(ring, n, corners[c % 4], r[4], c, c == 4 ? 0 : ARC);
        }

        float cx = (r[0] + r[2]) / 2;
        float cy = (r[1] + r[3]) / 2;
        for(int i = 0; i + 1 < n; i++) {
            spoke(cx, cy, w, h);
            spoke(ring[i * 2], ring[i * 2 + 1], w, h);
            spoke(ring[i * 2 + 2], ring[i * 2 + 3], w, h);
        }

        flush(t);
    }

    private void spoke(float x, float y, float w, float h) {
        put(x, y, x / w, 1f - y / h, WHITE);
    }

    private static int arc(float[] ring, int n, float[] at, float rad, int corner, int steps) {
        int idx = n;
        for(int i = 0; i <= steps; i++) {
            double a = Math.toRadians(-90 + corner * 90 + 90.0 * i / ARC);
            ring[idx * 2] = at[0] + (float) Math.cos(a) * rad;
            ring[idx * 2 + 1] = at[1] + (float) Math.sin(a) * rad;
            idx++;
        }

        return idx;
    }
}
