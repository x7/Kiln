package kiln.agent;

import java.awt.AlphaComposite;
import java.awt.BasicStroke;
import java.awt.Color;
import java.awt.Font;
import java.awt.Graphics2D;
import java.awt.RenderingHints;
import java.awt.font.TextAttribute;
import java.awt.geom.AffineTransform;
import java.awt.geom.Arc2D;
import java.awt.geom.Ellipse2D;
import java.awt.geom.Rectangle2D;
import java.awt.geom.RoundRectangle2D;
import java.awt.image.BufferedImage;
import java.awt.image.DataBufferInt;
import java.awt.image.RescaleOp;
import java.io.ByteArrayInputStream;
import java.io.InputStream;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.Map;

import javax.imageio.ImageIO;

final class Paint {
    static final int BG = 0xFF121110;
    static final int SURFACE = 0xFF181716;
    static final int SURFACE_2 = 0xFF1F1D1C;
    static final int SURFACE_3 = 0xFF282523;
    static final int LINE = 0xFF2A2725;
    static final int LINE_2 = 0xFF363230;
    static final int TEXT = 0xFFEBE6E1;
    static final int MUTED = 0xFF9B938C;
    static final int DIM = 0xFF6D6661;
    static final int SUB = 0xFFCFC6BF;
    static final int ACCENT = 0xFFE2672E;
    static final int ACCENT_HOVER = 0xFFEC7438;
    static final int OK = 0xFF6CC489;
    static final int ERR = 0xFFE5605C;
    static final int WHITE = 0xFFFFFFFF;
    static final float R_SM = 5;
    static final float R = 7;
    static final float R_LG = 9;
    static final float LH = 1.45f;

    static final class Type {
        final float size;
        final int weight;
        final int color;
        final float spacing;
        final float lh;

        Type(float size, int weight, int color, float spacing, float lh) {
            this.size = size;
            this.weight = weight;
            this.color = color;
            this.spacing = spacing;
            this.lh = lh;
        }

        Type color(int c) {
            return new Type(size, weight, c, spacing, lh);
        }

        Type ls(float em) {
            return new Type(size, weight, color, em, lh);
        }

        Type lh(float v) {
            return new Type(size, weight, color, spacing, v);
        }

        float line() {
            return lu(size * lh);
        }
    }

    private static final Map<String, Font> faces = new HashMap<>();
    private static final Map<String, BufferedImage> art = Collections.synchronizedMap(new HashMap<>());

    private final Map<String, Font> fonts = new HashMap<>();
    private final Map<Font, Float> caps = new HashMap<>();
    private BufferedImage img;
    private int[] px;
    Graphics2D g;
    float u;

    static Type st(float size, int weight, int color) {
        return new Type(size, weight, color, 0f, LH);
    }

    static float lu(float v) {
        return Math.round(v * 2f) / 2f;
    }

    static float line(float size) {
        return lu(size * LH);
    }

    static int alpha(int c, float k) {
        int a = Math.round((c >>> 24) * Math.max(0f, Math.min(1f, k)));

        return (a << 24) | (c & 0xFFFFFF);
    }

    static int rgba(int rgb, float a) {
        return alpha(0xFF000000 | rgb, a);
    }

    static int mix(int a, int b, float t) {
        float k = Math.max(0f, Math.min(1f, t));
        int ret = 0;
        for(int shift = 0; shift < 32; shift += 8) {
            int x = a >>> shift & 255;
            int y = b >>> shift & 255;
            ret |= Math.round(x + (y - x) * k) << shift;
        }

        return ret;
    }

    int[] begin(int w, int h, float unit) {
        if(img == null || img.getWidth() != w || img.getHeight() != h) {
            img = new BufferedImage(w, h, BufferedImage.TYPE_INT_ARGB);
            px = ((DataBufferInt) img.getRaster().getDataBuffer()).getData();
        }

        Arrays.fill(px, 0);
        u = unit;
        g = img.createGraphics();
        g.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
        g.setRenderingHint(RenderingHints.KEY_TEXT_ANTIALIASING, RenderingHints.VALUE_TEXT_ANTIALIAS_ON);
        g.setRenderingHint(RenderingHints.KEY_FRACTIONALMETRICS, RenderingHints.VALUE_FRACTIONALMETRICS_ON);
        g.setRenderingHint(RenderingHints.KEY_STROKE_CONTROL, RenderingHints.VALUE_STROKE_PURE);
        g.setRenderingHint(RenderingHints.KEY_RENDERING, RenderingHints.VALUE_RENDER_QUALITY);
        g.setRenderingHint(RenderingHints.KEY_INTERPOLATION, RenderingHints.VALUE_INTERPOLATION_BILINEAR);
        g.scale(unit, unit);

        return px;
    }

    void end() {
        g.dispose();
        g = null;
    }

    private void paint(int c) {
        g.setColor(new Color(c, true));
    }

    void rect(float x0, float y0, float x1, float y1, int c) {
        paint(c);
        g.fill(new Rectangle2D.Float(x0, y0, x1 - x0, y1 - y0));
    }

    void round(float x0, float y0, float x1, float y1, float r, int fill, int border) {
        if(border != 0) {
            paint(border);
            g.fill(new RoundRectangle2D.Float(x0, y0, x1 - x0, y1 - y0, r * 2, r * 2));
            x0 += 1;
            y0 += 1;
            x1 -= 1;
            y1 -= 1;
            r = Math.max(0f, r - 1);
        }

        paint(fill);
        g.fill(new RoundRectangle2D.Float(x0, y0, x1 - x0, y1 - y0, r * 2, r * 2));
    }

    void clear(float x0, float y0, float x1, float y1, float r) {
        java.awt.Composite keep = g.getComposite();
        g.setComposite(AlphaComposite.Clear);
        g.fill(new RoundRectangle2D.Float(x0, y0, x1 - x0, y1 - y0, r * 2, r * 2));
        g.setComposite(keep);
    }

    void shadow(float x0, float y0, float x1, float y1, float r, float dy, float blur, float a) {
        int steps = 8;
        for(int i = steps; i > 0; i--) {
            float grow = blur * i / steps / 2f;
            paint(rgba(0, a / steps * 1.6f));
            g.fill(new RoundRectangle2D.Float(x0 - grow, y0 - grow + dy, x1 - x0 + grow * 2, y1 - y0 + grow * 2, (r + grow) * 2, (r + grow) * 2));
        }
    }

    void dot(float cx, float cy, float r, int c) {
        paint(c);
        g.fill(new Ellipse2D.Float(cx - r, cy - r, r * 2, r * 2));
    }

    private static String file(int weight, float size) {
        if(weight >= 700) {
            return size >= 30 ? "700-32" : (size >= 24 ? "700-26" : "700-14");
        }

        if(weight >= 650) {
            return size >= 20 ? "650-22" : (size >= 16.5f ? "650-17" : "650-14");
        }

        if(weight >= 600) {
            return size >= 15.5f ? "600-16" : "600-14";
        }

        return weight >= 550 ? "550-14" : (weight >= 500 ? "500-14" : "400-14");
    }

    private static synchronized Font face(String name) {
        Font f = faces.get(name);
        if(f != null) {
            return f;
        }

        try(InputStream in = Paint.class.getResourceAsStream("/kiln/fonts/inter-" + name + ".ttf")) {
            f = Font.createFont(Font.TRUETYPE_FONT, in);
        } catch(Exception e) {
            f = new Font(Font.SANS_SERIF, Font.PLAIN, 14);
        }

        faces.put(name, f);

        return f;
    }

    private Font font(Type t) {
        String key = t.weight + "/" + t.size + "/" + t.spacing;

        return fonts.computeIfAbsent(key, k -> {
            Map<TextAttribute, Object> attrs = new HashMap<>();
            attrs.put(TextAttribute.SIZE, t.size);
            attrs.put(TextAttribute.TRACKING, t.spacing);
            attrs.put(TextAttribute.KERNING, TextAttribute.KERNING_ON);

            return face(file(t.weight, t.size)).deriveFont(attrs);
        });
    }

    float width(String s, Type t) {
        if(s.isEmpty()) {
            return 0;
        }

        return (float) g.getFontMetrics(font(t)).getStringBounds(s, g).getWidth();
    }

    String clip(String s, Type t, float max) {
        if(width(s, t) <= max) {
            return s;
        }

        String cut = s;
        while(cut.length() > 1 && width(cut.trim() + "…", t) > max) {
            cut = cut.substring(0, cut.length() - 1);
        }

        return cut.trim() + "…";
    }

    private float draw(String s, float x, float base, Type t) {
        if(s.isEmpty()) {
            return 0;
        }

        g.setFont(font(t));
        paint(t.color);
        g.drawString(s, x, base);

        return width(s, t);
    }

    private float cap(Type t) {
        Font f = font(t);

        return caps.computeIfAbsent(f, k -> (float) -f.createGlyphVector(g.getFontRenderContext(), "H").getVisualBounds().getY());
    }

    float text(String s, float x, float top, Type t) {
        return mid(s, x, top + t.line() / 2f, t);
    }

    float mid(String s, float x, float mid, Type t) {
        return draw(s, x, mid + cap(t) / 2f, t);
    }

    float lift(String s, float x, float top, Type t) {
        Type shade = t.color(rgba(0, 0.28f * (t.color >>> 24) / 255f));
        text(s, x, top + 2, shade);
        text(s, x, top + 1, shade);

        return text(s, x, top, t);
    }

    float right(String s, float right, float top, Type t) {
        return text(s, right - width(s, t), top, t);
    }

    float clipText(String s, float x, float top, Type t, float max) {
        return text(clip(s, t, max), x, top, t);
    }

    private void blit(BufferedImage src, float x, float y, int c) {
        AffineTransform keep = g.getTransform();
        g.setTransform(new AffineTransform());
        int dx = Math.round(x * u);
        int dy = Math.round(y * u);
        if(c == 0) {
            g.drawImage(src, dx, dy, null);
        }

        if(c != 0) {
            float[] scale = { (c >> 16 & 255) / 255f, (c >> 8 & 255) / 255f, (c & 255) / 255f, (c >>> 24) / 255f };
            g.drawImage(src, new RescaleOp(scale, new float[4], null), dx, dy);
        }

        g.setTransform(keep);
    }

    int dev(float size) {
        return Math.max(1, Math.round(size * u));
    }

    void icon(Patch kiln, String name, float cx, float cy, float size, int c) {
        int n = dev(size);
        BufferedImage mask = art.computeIfAbsent("icon:" + name + ":" + n, k -> raster(kiln, "icon " + name + " " + n));
        if(mask != null) {
            blit(mask, cx - n / 2f / u, cy - n / 2f / u, c);
        }
    }

    void logo(Patch kiln, float x, float y, float size) {
        int n = dev(size);
        BufferedImage pic = art.computeIfAbsent("logo:" + n, k -> raster(kiln, "logo " + n));
        if(pic != null) {
            blit(pic, x, y, 0);
        }
    }

    void picture(BufferedImage src, float x, float y, float size, float r, boolean smooth) {
        int n = dev(size);
        String key = "pic:" + System.identityHashCode(src) + ":" + n + ":" + r;
        BufferedImage pic = art.computeIfAbsent(key, k -> rounded(src, n, r * u, smooth));
        blit(pic, x, y, 0);
    }

    void fade(float a) {
        g.setComposite(AlphaComposite.getInstance(AlphaComposite.SRC_OVER, Math.max(0f, Math.min(1f, a))));
    }

    void spinner(float cx, float cy, float size, int c) {
        float r = size / 2 - 1;
        double start = (System.nanoTime() / 1e9 / 0.8) % 1.0 * 360.0;
        g.setStroke(new BasicStroke(2f, BasicStroke.CAP_ROUND, BasicStroke.JOIN_ROUND));
        paint(rgba(0xFFFFFF, 0.25f));
        g.draw(new Ellipse2D.Float(cx - r, cy - r, r * 2, r * 2));
        paint(c);
        g.draw(new Arc2D.Double(cx - r, cy - r, r * 2, r * 2, 135 - start, -90, Arc2D.OPEN));
    }

    private static BufferedImage rounded(BufferedImage src, int n, float r, boolean smooth) {
        BufferedImage out = new BufferedImage(n, n, BufferedImage.TYPE_INT_ARGB);
        Graphics2D o = out.createGraphics();
        o.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
        o.setColor(Color.WHITE);
        o.fill(new RoundRectangle2D.Float(0, 0, n, n, r * 2, r * 2));
        o.setComposite(AlphaComposite.SrcIn);
        Object how = smooth ? RenderingHints.VALUE_INTERPOLATION_BICUBIC : RenderingHints.VALUE_INTERPOLATION_NEAREST_NEIGHBOR;
        o.setRenderingHint(RenderingHints.KEY_INTERPOLATION, how);
        o.drawImage(smooth ? shrink(src, n) : src, 0, 0, n, n, null);
        o.dispose();

        return out;
    }

    private static BufferedImage shrink(BufferedImage src, int n) {
        BufferedImage cur = src;
        while(cur.getWidth() >= n * 2) {
            int half = cur.getWidth() / 2;
            BufferedImage next = new BufferedImage(half, Math.max(1, cur.getHeight() / 2), BufferedImage.TYPE_INT_ARGB);
            Graphics2D o = next.createGraphics();
            o.setRenderingHint(RenderingHints.KEY_INTERPOLATION, RenderingHints.VALUE_INTERPOLATION_BILINEAR);
            o.drawImage(cur, 0, 0, next.getWidth(), next.getHeight(), null);
            o.dispose();
            cur = next;
        }

        return cur;
    }

    private static BufferedImage raster(Patch kiln, String req) {
        String[] p = kiln.raster(req);
        if(p == null) {
            return null;
        }

        int w = Integer.parseInt(p[1]);
        int h = Integer.parseInt(p[2]);
        boolean color = p[3].equals("4");
        byte[] raw = unhex(p[4]);
        int[] argb = new int[w * h];
        for(int i = 0; i < argb.length; i++) {
            argb[i] = color ? pixel(raw, i * 4) : (raw[i] & 255) << 24 | 0xFFFFFF;
        }

        BufferedImage out = new BufferedImage(w, h, BufferedImage.TYPE_INT_ARGB);
        out.setRGB(0, 0, w, h, argb, 0, w);

        return out;
    }

    private static int pixel(byte[] raw, int at) {
        return (raw[at + 3] & 255) << 24 | (raw[at] & 255) << 16 | (raw[at + 1] & 255) << 8 | raw[at + 2] & 255;
    }

    static byte[] unhex(String hex) {
        byte[] out = new byte[hex.length() / 2];
        for(int i = 0; i < out.length; i++) {
            out[i] = (byte) Integer.parseInt(hex.substring(i * 2, i * 2 + 2), 16);
        }

        return out;
    }

    static BufferedImage png(byte[] bytes) {
        try {
            return ImageIO.read(new ByteArrayInputStream(bytes));
        } catch(Exception e) {
            return null;
        }
    }

    static BufferedImage skin(String hex) {
        if(hex == null || hex.length() < 8 * 8 * 8) {
            return null;
        }

        BufferedImage out = new BufferedImage(8, 8, BufferedImage.TYPE_INT_ARGB);
        for(int i = 0; i < 64; i++) {
            out.setRGB(i % 8, i / 8, (int) Long.parseLong(hex.substring(i * 8, i * 8 + 8), 16));
        }

        return out;
    }
}
