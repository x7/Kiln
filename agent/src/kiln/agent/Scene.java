package kiln.agent;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.MappedByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.file.Paths;
import java.nio.file.StandardOpenOption;

final class Scene {
    private static final int HEAD = 32;
    private static final int MAGIC = 0x4E4C494B;
    private static final long ASK_MS = 1000;
    private static final long STALE_MS = 1500;
    private static final long GRACE_MS = 3000;

    private final Patch kiln;
    final Gl.Tex frame = new Gl.Tex();
    final Gl.Tex blur = new Gl.Tex();
    private volatile String path;
    private volatile boolean asking;
    private long asked;
    private String mapped;
    private MappedByteBuffer map;
    private int seen = -1;
    private long fresh;
    private long since;
    private long opened;

    Scene(Patch kiln) {
        this.kiln = kiln;
    }

    void reset() {
        asked = 0;
        since = System.currentTimeMillis();
        mapped = null;
    }

    void want(int w, int h) {
        long now = System.currentTimeMillis();
        if(asking || now - asked < ASK_MS) {
            return;
        }

        asking = true;
        asked = now;
        Thread t = new Thread(() -> {
            try {
                path = kiln.scene(w, h);
            } finally {
                asking = false;
            }
        }, "Kiln scene");
        t.setDaemon(true);
        t.start();
    }

    boolean update(Gl gl) {
        String at = path;
        if(at != null && !at.equals(mapped)) {
            map = open(at);
            mapped = map == null ? null : at;
            opened = System.currentTimeMillis();
        }

        if(map != null && map.getInt(0) == MAGIC) {
            pull(gl);
        }

        long now = System.currentTimeMillis();
        if(now - fresh > STALE_MS && now - opened > ASK_MS) {
            mapped = null;
        }

        return frame.id >= 0 && (now - fresh < STALE_MS || now - since < GRACE_MS);
    }

    private static MappedByteBuffer open(String at) {
        try(FileChannel ch = FileChannel.open(Paths.get(at), StandardOpenOption.READ)) {
            MappedByteBuffer m = ch.map(FileChannel.MapMode.READ_ONLY, 0, ch.size());
            m.order(ByteOrder.LITTLE_ENDIAN);

            return m;
        } catch(Exception e) {
            return null;
        }
    }

    private void pull(Gl gl) {
        int seq = map.getInt(4);
        if((seq & 1) != 0 || seq == seen) {
            return;
        }

        int w = map.getInt(8);
        int h = map.getInt(12);
        int bw = map.getInt(16);
        int bh = map.getInt(20);
        int body = HEAD + w * h * 4;
        if(body + bw * bh * 4 > map.capacity()) {
            return;
        }

        gl.upload(frame, slice(HEAD, w * h * 4), w, h, true);
        gl.upload(blur, slice(body, bw * bh * 4), bw, bh, true);
        seen = seq;
        fresh = System.currentTimeMillis();
    }

    private ByteBuffer slice(int from, int len) {
        ByteBuffer dup = map.duplicate();
        dup.position(from);
        dup.limit(from + len);

        return dup.slice();
    }
}
