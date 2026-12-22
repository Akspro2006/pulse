package app.pulse.remote;

import android.content.ComponentName;
import android.content.Context;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.service.quicksettings.TileService;
import org.json.JSONObject;

/** Quick-settings tile: shows the laptop's power mode; a tap switches to the next one. */
public class Tile extends TileService {
    private final Handler main = new Handler(Looper.getMainLooper());
    private int profile = -1;

    /** Asks the system to redraw the tile (it calls onStartListening). */
    static void refresh(Context c) {
        try { TileService.requestListeningState(c, new ComponentName(c, Tile.class)); } catch (Exception ignored) {}
    }

    @Override
    public void onStartListening() {
        show(-1, "Checking...");
        new Thread(() -> {
            JSONObject s = Laptop.paired(this) ? Laptop.state(this) : null;
            main.post(() -> {
                if (!Laptop.paired(this)) show(-2, "Not paired");
                else if (s == null) show(-2, "Not reachable");
                else show(Laptop.mode(s.optInt("profile", 1)), null);
            });
        }).start();
    }

    @Override
    public void onClick() {
        if (!Laptop.paired(this)) {
            show(-2, "Not paired");
            return;
        }
        // read the laptop's mode first: Android may have restarted this tile since it last showed it
        final int known = profile;
        if (known >= 0) show(Laptop.next(Laptop.last(this), known), null);
        new Thread(() -> {
            JSONObject s = Laptop.state(this);
            boolean ok = false;
            int next = -1;
            if (s != null) {
                next = Laptop.next(s, s.optInt("profile", 1));
                ok = Laptop.send(this, "{\"profile\":" + next + "}");
            }
            final boolean done = ok;
            final int shown = next;
            main.post(() -> { if (done) show(shown, null); else show(-2, "Not reachable"); });
        }).start();
    }

    /** p: a mode, -1 waiting, -2 unavailable (with a note). */
    private void show(int p, String note) {
        android.service.quicksettings.Tile t = getQsTile();
        if (t == null) return;
        profile = p;
        String mode = p >= 0 ? Laptop.MODES[p] : null;
        t.setState(p >= 0 ? android.service.quicksettings.Tile.STATE_ACTIVE : android.service.quicksettings.Tile.STATE_INACTIVE);
        if (Build.VERSION.SDK_INT >= 29) {
            t.setLabel("Laptop power");
            t.setSubtitle(mode != null ? mode : note);
        } else {
            t.setLabel(mode != null ? mode : "Laptop power");
        }
        t.updateTile();
    }
}
