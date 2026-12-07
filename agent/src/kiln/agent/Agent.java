package kiln.agent;

import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.net.URL;
import java.net.URLClassLoader;
import java.util.Properties;
import java.util.function.BiFunction;

public final class Agent {
    private Agent() {
    }

    public static void premain(String args, Instrumentation inst) {
        try {
            start(args, inst);
        } catch(Throwable t) {
            System.err.println("[Kiln] in-game menu disabled: " + t);
        }
    }

    private static ClassLoader platform() {
        try {
            return (ClassLoader) ClassLoader.class.getMethod("getPlatformClassLoader").invoke(null);
        } catch(ReflectiveOperationException e) {
            return null;
        }
    }

    @SuppressWarnings("unchecked")
    private static void start(String args, Instrumentation inst) throws Exception {
        Properties props = new Properties();
        try(InputStream in = new FileInputStream(args)) {
            props.load(new java.io.InputStreamReader(in, "UTF-8"));
        }

        File self = new File(Agent.class.getProtectionDomain().getCodeSource().getLocation().toURI());
        URL[] urls = { self.toURI().toURL(), new File(props.getProperty("asm")).toURI().toURL() };
        ClassLoader iso = new URLClassLoader(urls, platform());
        Object patch = iso.loadClass("kiln.agent.Patch")
            .getConstructor(Properties.class, Instrumentation.class, File.class)
            .newInstance(props, inst, self);

        Hooks.title = (BiFunction<Object, Object[], Object>) patch;
        inst.addTransformer((ClassFileTransformer) patch);
    }
}
