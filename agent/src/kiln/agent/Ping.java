package kiln.agent;

import java.awt.image.BufferedImage;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.Hashtable;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import javax.naming.directory.Attribute;
import javax.naming.directory.InitialDirContext;

final class Ping {
    private static final long EVERY_MS = 30000;
    private static final int TIMEOUT = 4000;
    private static final Pattern ONLINE = Pattern.compile("\"online\"\\s*:\\s*(\\d+)");
    private static final Pattern MAX = Pattern.compile("\"max\"\\s*:\\s*(\\d+)");
    private static final Pattern ICON = Pattern.compile("\"favicon\"\\s*:\\s*\"data:image/png;base64,([^\"]+)\"");

    static final class Addr {
        final String host;
        final int port;
        final boolean explicit;

        Addr(String host, int port, boolean explicit) {
            this.host = host;
            this.port = port;
            this.explicit = explicit;
        }

        static Addr parse(String ip) {
            String raw = ip.trim();
            int colon = raw.lastIndexOf(':');
            boolean port = colon > 0 && raw.indexOf(':') == colon && raw.substring(colon + 1).matches("\\d+");
            if(!port) {
                return new Addr(raw, 25565, false);
            }

            return new Addr(raw.substring(0, colon), Integer.parseInt(raw.substring(colon + 1)), true);
        }
    }

    static final class Result {
        volatile int online = -1;
        volatile int max;
        volatile long ms = -1;
        volatile boolean failed;
        volatile BufferedImage image;
        volatile long at;
        volatile boolean busy;
    }

    private final Map<String, Result> results = new ConcurrentHashMap<>();

    Result get(String ip) {
        Result r = results.computeIfAbsent(ip, k -> new Result());
        long now = System.currentTimeMillis();
        if(r.busy || now - r.at < EVERY_MS) {
            return r;
        }

        r.busy = true;
        r.at = now;
        Thread t = new Thread(() -> run(ip, r), "Kiln ping");
        t.setDaemon(true);
        t.start();

        return r;
    }

    private static void run(String ip, Result r) {
        try {
            query(resolve(Addr.parse(ip)), r);
            r.failed = false;
        } catch(Throwable e) {
            r.failed = true;
        } finally {
            r.busy = false;
        }
    }

    private static Addr resolve(Addr a) {
        Addr srv = a.explicit ? null : srv(a.host);

        return srv != null ? srv : a;
    }

    private static Addr srv(String host) {
        try {
            Hashtable<String, String> env = new Hashtable<>();
            env.put("java.naming.factory.initial", "com.sun.jndi.dns.DnsContextFactory");
            Attribute rec = new InitialDirContext(env).getAttributes("_minecraft._tcp." + host, new String[] { "SRV" }).get("srv");
            String[] parts = rec == null ? new String[0] : rec.get().toString().split(" ");

            return parts.length == 4 ? new Addr(parts[3].replaceAll("\\.$", ""), Integer.parseInt(parts[2]), true) : null;
        } catch(Throwable e) {
            return null;
        }
    }

    private static void query(Addr a, Result r) throws IOException {
        try(Socket s = new Socket()) {
            s.connect(new InetSocketAddress(a.host, a.port), TIMEOUT);
            s.setSoTimeout(TIMEOUT);
            DataOutputStream out = new DataOutputStream(s.getOutputStream());
            DataInputStream in = new DataInputStream(s.getInputStream());

            ByteArrayOutputStream hs = new ByteArrayOutputStream();
            varint(hs, 0);
            varint(hs, 47);
            string(hs, a.host);
            hs.write(a.port >> 8);
            hs.write(a.port & 0xFF);
            varint(hs, 1);
            packet(out, hs.toByteArray());
            packet(out, new byte[] { 0 });

            readVar(in);
            readVar(in);
            byte[] body = new byte[readVar(in)];
            in.readFully(body);
            read(new String(body, StandardCharsets.UTF_8), r);

            long start = System.nanoTime();
            ByteArrayOutputStream ping = new ByteArrayOutputStream();
            varint(ping, 1);
            new DataOutputStream(ping).writeLong(start);
            packet(out, ping.toByteArray());
            readVar(in);
            readVar(in);
            in.readLong();
            r.ms = (System.nanoTime() - start) / 1000000;
        }
    }

    private static void read(String json, Result r) {
        Matcher on = ONLINE.matcher(json);
        Matcher max = MAX.matcher(json);
        r.online = on.find() ? Integer.parseInt(on.group(1)) : 0;
        r.max = max.find() ? Integer.parseInt(max.group(1)) : 0;

        Matcher icon = ICON.matcher(json);
        if(icon.find() && r.image == null) {
            r.image = Paint.png(Base64.getDecoder().decode(icon.group(1).replace("\\n", "").replace("\\u003d", "=")));
        }
    }

    private static void varint(ByteArrayOutputStream out, int v) {
        int rest = v;
        while((rest & ~0x7F) != 0) {
            out.write((rest & 0x7F) | 0x80);
            rest >>>= 7;
        }

        out.write(rest);
    }

    private static void string(ByteArrayOutputStream out, String str) throws IOException {
        byte[] b = str.getBytes(StandardCharsets.UTF_8);
        varint(out, b.length);
        out.write(b);
    }

    private static void packet(DataOutputStream out, byte[] body) throws IOException {
        ByteArrayOutputStream buf = new ByteArrayOutputStream();
        varint(buf, body.length);
        buf.write(body);
        out.write(buf.toByteArray());
        out.flush();
    }

    private static int readVar(DataInputStream in) throws IOException {
        int ret = 0;
        for(int i = 0; i < 5; i++) {
            int b = in.readUnsignedByte();
            ret |= (b & 0x7F) << (7 * i);
            if((b & 0x80) == 0) {
                return ret;
            }
        }

        throw new IOException("varint too long");
    }
}
