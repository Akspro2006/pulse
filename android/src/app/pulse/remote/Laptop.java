package app.pulse.remote;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import org.json.JSONObject;

/** Talks to Pulse on the laptop for the widget and the quick tile (same API as the page). */
final class Laptop {
    static final String[] MODES = { "Quiet", "Balanced", "Performance", "Turbo", "Eco" };
    static final int[] MODE_COL = { 0xff8b9dff, 0xff3fd0ff, 0xffff5a3c, 0xffff3d8b, 0xff4be08a };

    /** A mode number from the laptop, held inside what this app knows. */
    static int mode(int m) { return m >= 0 && m < MODES.length ? m : 1; }

    /** The mode after this one, among those the laptop says it has. */
    static int next(JSONObject s, int from) {
        org.json.JSONArray all = s != null ? s.optJSONArray("modes") : null;
        if (all == null || all.length() == 0) return (from + 1) % 3;
        for (int i = 0; i < all.length(); i++) if (all.optInt(i) == from) return mode(all.optInt((i + 1) % all.length()));
        return mode(all.optInt(0));
    }

    static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences("pulse", Context.MODE_PRIVATE);
    }

    /** http://host:47821 of the paired laptop, or null. */
    static String base(Context c) {
        String url = prefs(c).getString("url", null);
        if (url == null || prefs(c).getString("key", null) == null) return null;
        Uri u = Uri.parse(url);
        return u.getScheme() + "://" + u.getHost() + ":" + u.getPort();
    }

    static boolean paired(Context c) {
        return base(c) != null;
    }

    /** The laptop's state, or null when it can't be reached. Kept as the last known state too. */
    static JSONObject state(Context c) {
        try {
            String body = call(c, "GET", "/api/state", null);
            if (body == null) return null;
            JSONObject o = new JSONObject(body);
            prefs(c).edit().putString("state", body).putLong("state_t", System.currentTimeMillis()).apply();
            return o;
        } catch (Exception e) {
            return null;
        }
    }

    /** The last state fetched, if any. */
    static JSONObject last(Context c) {
        try {
            String s = prefs(c).getString("state", null);
            return s == null ? null : new JSONObject(s);
        } catch (Exception e) {
            return null;
        }
    }

    /** Sends a change, e.g. {"profile":2}. */
    static boolean send(Context c, String json) {
        return call(c, "POST", "/api/do", json) != null;
    }

    private static String call(Context c, String method, String path, String json) {
        String base = base(c);
        String key = prefs(c).getString("key", null);
        if (base == null || key == null) return null;
        HttpURLConnection h = null;
        try {
            h = (HttpURLConnection) new URL(base + path).openConnection();
            h.setConnectTimeout(2500);
            h.setReadTimeout(3000);
            h.setRequestMethod(method);
            h.setRequestProperty("X-Pulse-Key", key);
            if (json != null) {
                h.setDoOutput(true);
                h.setRequestProperty("Content-Type", "application/json");
                try (OutputStream o = h.getOutputStream()) {
                    o.write(json.getBytes(StandardCharsets.UTF_8));
                }
            }
            if (h.getResponseCode() != 200) return null;
            try (InputStream in = h.getInputStream()) {
                ByteArrayOutputStream b = new ByteArrayOutputStream();
                byte[] buf = new byte[8192];
                int n;
                while ((n = in.read(buf)) > 0) b.write(buf, 0, n);
                return b.toString("UTF-8");
            }
        } catch (Exception e) {
            return null;
        } finally {
            if (h != null) h.disconnect();
        }
    }

    /** Pulse's heat scale: glacier, mint, amber, ember, magma. */
    static int heat(double t) {
        double[] at = { 40, 55, 68, 80, 92 };
        int[] col = { 0x3fd0ff, 0x5ff0b8, 0xffc24b, 0xff6a3d, 0xff2d6f };
        if (t <= at[0]) return 0xff000000 | col[0];
        for (int i = 1; i < at.length; i++) {
            if (t <= at[i]) {
                double f = (t - at[i - 1]) / (at[i] - at[i - 1]);
                int a = col[i - 1], b = col[i], r = 0;
                for (int sh = 16; sh >= 0; sh -= 8) {
                    int x = (a >> sh) & 0xff, y = (b >> sh) & 0xff;
                    r |= ((int) Math.round(x + (y - x) * f)) << sh;
                }
                return 0xff000000 | r;
            }
        }
        return 0xff000000 | col[col.length - 1];
    }

    static String deg(double c, boolean f) {
        if (c <= 0) return "--";
        return Math.round(f ? c * 9 / 5 + 32 : c) + "°";
    }
}
