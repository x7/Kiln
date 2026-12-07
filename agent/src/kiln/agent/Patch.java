package kiln.agent;

import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.lang.reflect.Method;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.security.ProtectionDomain;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Properties;
import java.util.Set;
import java.util.function.BiFunction;

import org.objectweb.asm.ClassReader;
import org.objectweb.asm.ClassVisitor;
import org.objectweb.asm.ClassWriter;
import org.objectweb.asm.MethodVisitor;
import org.objectweb.asm.Opcodes;
import org.objectweb.asm.Type;

public final class Patch implements ClassFileTransformer, BiFunction<Object, Object[], Object> {
    private static final String[] TAGS = { "render", "click" };
    private static final String[] OPTIONAL = { "key", "type" };

    private final Properties props;
    private final Map<String, Method> origs = new HashMap<>();
    private volatile boolean disabled;
    private int ns = -1;
    private Syms syms;
    private Ui ui;
    private String current;
    private volatile List<String[]> accounts;

    public Patch(Properties props, Instrumentation inst, java.io.File jar) {
        this.props = props;
        this.current = props.getProperty("current", "");
        this.accounts = stored();
        Refl.inst = inst;
    }

    private static void log(String msg) {
        System.out.println("[Kiln] " + msg);
    }

    String prop(String key) {
        return props.getProperty(key, "");
    }

    private static final class Hook {
        final String tag;
        final String name;
        final String desc;
        final int access;

        Hook(String tag, String name, String desc, int access) {
            this.tag = tag;
            this.name = name;
            this.desc = desc;
            this.access = access;
        }

        boolean declared() {
            return access >= 0;
        }
    }

    private static final class Shape extends ClassVisitor {
        final Map<String, Integer> methods = new HashMap<>();
        String superName;

        Shape() {
            super(Opcodes.ASM9);
        }

        @Override
        public void visit(int version, int access, String name, String sig, String superName, String[] ifaces) {
            this.superName = superName;
        }

        @Override
        public MethodVisitor visitMethod(int access, String name, String desc, String sig, String[] ex) {
            methods.put(name + desc, access);
            return null;
        }
    }

    @Override
    public byte[] transform(ClassLoader loader, String name, Class<?> redefining, ProtectionDomain pd, byte[] bytes) {
        if(name == null || redefining != null) {
            return null;
        }

        int count = Integer.parseInt(prop("ns").isEmpty() ? "0" : prop("ns"));
        if(game(name, count)) {
            return uncap(bytes);
        }

        List<Integer> cands = new ArrayList<>();
        for(int i = 0; i < count; i++) {
            if(name.equals(Syms.raw(props, i, "title"))) {
                cands.add(i);
            }
        }

        if(cands.isEmpty()) {
            return null;
        }

        try {
            return inject(bytes, cands);
        } catch(Throwable t) {
            log("couldn't hook the title screen: " + t);
            return null;
        }
    }

    private boolean game(String name, int count) {
        for(int i = 0; i < count; i++) {
            for(String alt : Syms.raw(props, i, "mc.open").split("\\|")) {
                if(alt.startsWith(name + " ")) {
                    return true;
                }
            }
        }

        return false;
    }

    private byte[] uncap(byte[] bytes) {
        try {
            byte[] out = Uncap.apply(bytes);
            log(out == null ? "menu fps cap not found, leaving it" : "raised the menu fps cap to 60");

            return out;
        } catch(Throwable t) {
            log("couldn't raise the menu fps cap: " + t);
            return null;
        }
    }

    private Hook hook(String tag, int idx, Shape shape) {
        String[] alts = Syms.raw(props, idx, tag).split("\\|");
        Hook first = null;
        for(String a : alts) {
            String[] p = a.split(" ");
            if(p.length < 3) {
                continue;
            }

            Integer acc = shape.methods.get(p[1] + p[2]);
            if(acc != null) {
                return new Hook(tag, p[1], p[2], acc);
            }

            if(first == null) {
                first = new Hook(tag, p[1], p[2], -1);
            }
        }

        return first;
    }

    private int pickNs(List<Integer> cands, Shape shape) {
        int fallback = -1;
        for(int idx : cands) {
            String screen = Syms.raw(props, idx, "width").split(" ")[0];
            if(!screen.equals(shape.superName)) {
                continue;
            }

            Hook h = hook("render", idx, shape);
            if(h != null && h.declared()) {
                return idx;
            }

            fallback = fallback < 0 ? idx : fallback;
        }

        return fallback;
    }

    private byte[] inject(byte[] bytes, List<Integer> cands) {
        ClassReader reader = new ClassReader(bytes);
        Shape shape = new Shape();
        reader.accept(shape, ClassReader.SKIP_CODE);
        int idx = pickNs(cands, shape);
        if(idx < 0) {
            return null;
        }

        List<Hook> hooks = new ArrayList<>();
        for(String tag : TAGS) {
            Hook h = hook(tag, idx, shape);
            if(h == null) {
                log("no " + tag + " method known for this version");
                return null;
            }

            hooks.add(h);
        }

        for(String tag : OPTIONAL) {
            Hook h = hook(tag, idx, shape);
            if(h != null) {
                hooks.add(h);
            }
        }

        ns = idx;
        ClassWriter writer = new ClassWriter(reader, ClassWriter.COMPUTE_MAXS);
        reader.accept(new Rewriter(writer, hooks, shape.superName), 0);
        log("hooked the title screen (" + prop("ns." + idx) + ")");

        return writer.toByteArray();
    }

    private static final class Rewriter extends ClassVisitor {
        private final List<Hook> hooks;
        private final String superName;

        Rewriter(ClassVisitor next, List<Hook> hooks, String superName) {
            super(Opcodes.ASM9, next);
            this.hooks = hooks;
            this.superName = superName;
        }

        @Override
        public MethodVisitor visitMethod(int access, String name, String desc, String sig, String[] ex) {
            for(Hook h : hooks) {
                if(h.declared() && h.name.equals(name) && h.desc.equals(desc)) {
                    int open = (access & ~(Opcodes.ACC_PRIVATE | Opcodes.ACC_PROTECTED | Opcodes.ACC_FINAL)) | Opcodes.ACC_PUBLIC;
                    return super.visitMethod(open, "kiln$" + h.tag, desc, sig, ex);
                }
            }

            return super.visitMethod(access, name, desc, sig, ex);
        }

        @Override
        public void visitEnd() {
            for(Hook h : hooks) {
                if(!h.declared()) {
                    superCall(h);
                }

                hookMethod(h);
            }

            super.visitEnd();
        }

        private void superCall(Hook h) {
            MethodVisitor mv = super.visitMethod(Opcodes.ACC_PUBLIC, "kiln$" + h.tag, h.desc, null, null);
            mv.visitCode();
            mv.visitVarInsn(Opcodes.ALOAD, 0);
            int slot = 1;
            for(Type t : Type.getArgumentTypes(h.desc)) {
                mv.visitVarInsn(t.getOpcode(Opcodes.ILOAD), slot);
                slot += t.getSize();
            }

            mv.visitMethodInsn(Opcodes.INVOKESPECIAL, superName, h.name, h.desc, false);
            mv.visitInsn(Type.getReturnType(h.desc).getOpcode(Opcodes.IRETURN));
            mv.visitMaxs(0, 0);
            mv.visitEnd();
        }

        private void hookMethod(Hook h) {
            int keep = h.access & (Opcodes.ACC_PUBLIC | Opcodes.ACC_PROTECTED);
            int access = h.declared() && keep != 0 ? keep : Opcodes.ACC_PUBLIC;
            MethodVisitor mv = super.visitMethod(access, h.name, h.desc, null, null);
            mv.visitCode();
            mv.visitLdcInsn("kiln.agent.Hooks");
            mv.visitInsn(Opcodes.ICONST_1);
            mv.visitMethodInsn(Opcodes.INVOKESTATIC, "java/lang/ClassLoader", "getSystemClassLoader", "()Ljava/lang/ClassLoader;", false);
            mv.visitMethodInsn(Opcodes.INVOKESTATIC, "java/lang/Class", "forName", "(Ljava/lang/String;ZLjava/lang/ClassLoader;)Ljava/lang/Class;", false);
            mv.visitLdcInsn("title");
            mv.visitMethodInsn(Opcodes.INVOKEVIRTUAL, "java/lang/Class", "getField", "(Ljava/lang/String;)Ljava/lang/reflect/Field;", false);
            mv.visitInsn(Opcodes.ACONST_NULL);
            mv.visitMethodInsn(Opcodes.INVOKEVIRTUAL, "java/lang/reflect/Field", "get", "(Ljava/lang/Object;)Ljava/lang/Object;", false);
            mv.visitTypeInsn(Opcodes.CHECKCAST, "java/util/function/BiFunction");
            mv.visitVarInsn(Opcodes.ALOAD, 0);

            Type[] args = Type.getArgumentTypes(h.desc);
            push(mv, args.length + 1);
            mv.visitTypeInsn(Opcodes.ANEWARRAY, "java/lang/Object");
            mv.visitInsn(Opcodes.DUP);
            mv.visitInsn(Opcodes.ICONST_0);
            mv.visitLdcInsn(h.tag);
            mv.visitInsn(Opcodes.AASTORE);
            int slot = 1;
            for(int i = 0; i < args.length; i++) {
                mv.visitInsn(Opcodes.DUP);
                push(mv, i + 1);
                mv.visitVarInsn(args[i].getOpcode(Opcodes.ILOAD), slot);
                box(mv, args[i]);
                mv.visitInsn(Opcodes.AASTORE);
                slot += args[i].getSize();
            }

            mv.visitMethodInsn(Opcodes.INVOKEINTERFACE, "java/util/function/BiFunction", "apply", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;", true);
            unbox(mv, Type.getReturnType(h.desc));
            mv.visitMaxs(0, 0);
            mv.visitEnd();
        }
    }

    private static void push(MethodVisitor mv, int n) {
        if(n <= 5) {
            mv.visitInsn(Opcodes.ICONST_0 + n);
            return;
        }

        mv.visitIntInsn(Opcodes.BIPUSH, n);
    }

    private static final Map<Integer, String[]> BOXES = new HashMap<>();

    static {
        BOXES.put(Type.INT, new String[] { "java/lang/Integer", "intValue" });
        BOXES.put(Type.FLOAT, new String[] { "java/lang/Float", "floatValue" });
        BOXES.put(Type.DOUBLE, new String[] { "java/lang/Double", "doubleValue" });
        BOXES.put(Type.LONG, new String[] { "java/lang/Long", "longValue" });
        BOXES.put(Type.BOOLEAN, new String[] { "java/lang/Boolean", "booleanValue" });
        BOXES.put(Type.CHAR, new String[] { "java/lang/Character", "charValue" });
        BOXES.put(Type.SHORT, new String[] { "java/lang/Short", "shortValue" });
        BOXES.put(Type.BYTE, new String[] { "java/lang/Byte", "byteValue" });
    }

    private static void box(MethodVisitor mv, Type t) {
        String[] b = BOXES.get(t.getSort());
        if(b == null) {
            return;
        }

        mv.visitMethodInsn(Opcodes.INVOKESTATIC, b[0], "valueOf", "(" + t.getDescriptor() + ")L" + b[0] + ";", false);
    }

    private static void unbox(MethodVisitor mv, Type ret) {
        if(ret.getSort() == Type.VOID) {
            mv.visitInsn(Opcodes.POP);
            mv.visitInsn(Opcodes.RETURN);
            return;
        }

        String[] b = BOXES.get(ret.getSort());
        if(b == null) {
            mv.visitTypeInsn(Opcodes.CHECKCAST, ret.getInternalName());
            mv.visitInsn(Opcodes.ARETURN);
            return;
        }

        mv.visitTypeInsn(Opcodes.CHECKCAST, b[0]);
        mv.visitMethodInsn(Opcodes.INVOKEVIRTUAL, b[0], b[1], "()" + ret.getDescriptor(), false);
        mv.visitInsn(ret.getOpcode(Opcodes.IRETURN));
    }

    @Override
    public Object apply(Object screen, Object[] args) {
        String tag = (String) args[0];
        Object[] rest = Arrays.copyOfRange(args, 1, args.length);
        if(disabled) {
            return orig(screen, tag, rest);
        }

        try {
            Ui u = ui(screen);
            if(tag.equals("render")) {
                u.render(screen, rest);
                return null;
            }

            if(tag.equals("click")) {
                u.click(screen, rest);
                return Boolean.TRUE;
            }

            return u.key(screen, tag, rest) ? Boolean.TRUE : orig(screen, tag, rest);
        } catch(Throwable t) {
            disabled = true;
            log("in-game menu turned off: " + t);
            t.printStackTrace();
            return orig(screen, tag, rest);
        }
    }

    private synchronized Ui ui(Object screen) {
        if(ui == null) {
            syms = new Syms(props, ns, screen.getClass().getClassLoader());
            ui = new Ui(this, syms);
            log("in-game menu ready");
        }

        return ui;
    }

    private Method origMethod(Object screen, String tag) {
        Method m = origs.get(tag);
        if(m != null) {
            return m;
        }

        for(Method k : screen.getClass().getMethods()) {
            if(k.getName().equals("kiln$" + tag)) {
                origs.put(tag, k);
                return k;
            }
        }

        throw new IllegalStateException("title screen lost its " + tag + " method");
    }

    private Object orig(Object screen, String tag, Object[] args) {
        try {
            return origMethod(screen, tag).invoke(screen, args);
        } catch(java.lang.reflect.InvocationTargetException e) {
            throw Refl.rethrow(e.getCause());
        } catch(IllegalAccessException e) {
            throw new IllegalStateException(e);
        }
    }

    void press(Object screen, int x, int y, int left) {
        Method m = origMethod(screen, "click");
        Refl.Filler f = new Refl.Filler().nums(x, y, left, 0).build(syms.cls("build.event"), syms.cls("build.info"));
        Refl.call(m, screen, f.fill(m.getParameterTypes(), 0));
    }

    private List<String[]> stored() {
        List<String[]> out = new ArrayList<>();
        int count = Integer.parseInt(props.getProperty("accounts", "0"));
        for(int i = 0; i < count; i++) {
            out.add(props.getProperty("account." + i, "").split("\t", -1));
        }

        return out;
    }

    List<String[]> accounts() {
        return accounts;
    }

    List<String[]> reloadAccounts() {
        String[] parts = ok(ask("accounts"), 1);
        List<String[]> out = new ArrayList<>();
        for(int i = 1; i + 3 < parts.length; i += 4) {
            out.add(Arrays.copyOfRange(parts, i, i + 4));
        }

        accounts = out;

        return out;
    }

    String[] addAccount(String name) {
        String[] acc = Arrays.copyOfRange(ok(ask("add " + name), 5), 1, 5);
        List<String[]> next = new ArrayList<>();
        for(String[] a : accounts) {
            if(!a[0].equals(acc[0])) {
                next.add(a);
            }
        }

        next.add(acc);
        accounts = next;

        return acc;
    }

    void signIn() {
        ok(ask("signin"), 1);
    }

    private static String[] ok(String reply, int min) {
        String[] parts = reply.split("\t", -1);
        if(!parts[0].equals("ok") || parts.length < min) {
            throw new IllegalStateException(parts.length > 1 ? parts[1] : "Kiln didn't answer");
        }

        return parts;
    }

    String current() {
        return current;
    }

    String[] switchAccount(String id) {
        String[] parts = ok(ask("token " + id), 5);
        current = id;

        return new String[] { parts[1], parts[2], parts[3], parts[4] };
    }

    List<String[]> servers() {
        String[] parts = ask("servers").split("\t", -1);
        List<String[]> out = new ArrayList<>();
        Set<String> seen = new HashSet<>();
        for(int i = 1; parts[0].equals("ok") && i + 2 < parts.length; i += 3) {
            if(seen.add(parts[i + 1])) {
                out.add(new String[] { parts[i], parts[i + 1], parts[i + 2] });
            }
        }

        return out;
    }

    String scene(int w, int h) {
        String[] parts = ask("scene " + w + " " + h).split("\t", -1);

        return parts[0].equals("ok") && parts.length > 1 ? parts[1] : null;
    }

    String[] raster(String req) {
        String[] parts = ask(req).split("\t", -1);

        return parts[0].equals("ok") && parts.length >= 5 ? parts : null;
    }

    private String ask(String line) {
        int port = Integer.parseInt(props.getProperty("port"));
        try(Socket s = new Socket("127.0.0.1", port)) {
            s.setSoTimeout(30000);
            OutputStream out = s.getOutputStream();
            out.write((props.getProperty("secret") + " " + line + "\n").getBytes(StandardCharsets.UTF_8));
            out.flush();
            BufferedReader in = new BufferedReader(new InputStreamReader(s.getInputStream(), StandardCharsets.UTF_8));
            String reply = in.readLine();

            return reply == null ? "err\tKiln closed the connection" : reply;
        } catch(Exception e) {
            return "err\tCan't reach Kiln. Is it still open?";
        }
    }
}
