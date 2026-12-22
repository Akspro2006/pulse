package app.pulse.remote;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.view.View;
import android.widget.RemoteViews;
import java.text.DateFormat;
import java.util.Date;
import org.json.JSONObject;

/**
 * Home-screen widget: temperatures, fans and power mode of the laptop. It refreshes every
 * 30 minutes, when you leave the app, and when you tap the readings.
 */
public class Widget extends AppWidgetProvider {
    static final String REFRESH = "app.pulse.remote.WIDGET_REFRESH";

    @Override
    public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
        refresh(c, goAsync());
    }

    @Override
    public void onReceive(Context c, Intent i) {
        if (REFRESH.equals(i.getAction())) {
            refresh(c, goAsync());
            return;
        }
        super.onReceive(c, i);
    }

    /** Asks every widget to fetch the laptop's state again. */
    static void refreshAll(Context c) {
        Intent i = new Intent(c, Widget.class).setAction(REFRESH);
        c.sendBroadcast(i);
    }

    private static void refresh(final Context c, final PendingResult done) {
        final Context app = c.getApplicationContext();
        new Thread(() -> {
            try {
                AppWidgetManager m = AppWidgetManager.getInstance(app);
                int[] ids = m.getAppWidgetIds(new ComponentName(app, Widget.class));
                if (ids.length == 0) return;
                // show "updating" first so a tap gives feedback
                for (int id : ids) m.partiallyUpdateAppWidget(id, status(app, "Updating..."));
                JSONObject s = Laptop.paired(app) ? Laptop.state(app) : null;
                RemoteViews v = views(app, s);
                for (int id : ids) m.updateAppWidget(id, v);
            } finally {
                done.finish();
            }
        }).start();
    }

    private static RemoteViews status(Context c, String text) {
        RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget);
        v.setTextViewText(R.id.w_when, text);
        return v;
    }

    private static RemoteViews views(Context c, JSONObject fresh) {
        RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget);
        // taps: the readings refresh, the title opens the app
        PendingIntent refresh = PendingIntent.getBroadcast(c, 1, new Intent(c, Widget.class).setAction(REFRESH), PendingIntent.FLAG_IMMUTABLE);
        PendingIntent open = PendingIntent.getActivity(c, 2, new Intent(c, Main.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE);
        v.setOnClickPendingIntent(R.id.w_readings, refresh);
        v.setOnClickPendingIntent(R.id.w_head, open);
        if (!Laptop.paired(c)) {
            v.setTextViewText(R.id.w_mode, "");
            v.setTextViewText(R.id.w_when, "");
            v.setViewVisibility(R.id.w_readings, View.GONE);
            v.setViewVisibility(R.id.w_note, View.VISIBLE);
            v.setTextViewText(R.id.w_note, "Open Pulse and scan the code on your laptop to pair.");
            v.setOnClickPendingIntent(R.id.w_note, open);
            return v;
        }
        JSONObject s = fresh != null ? fresh : Laptop.last(c);
        v.setViewVisibility(R.id.w_readings, s != null ? View.VISIBLE : View.GONE);
        v.setViewVisibility(R.id.w_note, s != null ? View.GONE : View.VISIBLE);
        if (s == null) {
            v.setTextViewText(R.id.w_note, "Laptop not reachable. Is Pulse running, on the same Wi-Fi?");
            v.setOnClickPendingIntent(R.id.w_note, refresh);
            v.setTextViewText(R.id.w_when, "");
            return v;
        }
        boolean f = s.optBoolean("fahrenheit");
        JSONObject cpu = s.optJSONObject("cpu"), gpu = s.optJSONObject("gpu");
        double ct = cpu != null ? cpu.optDouble("t", 0) : 0, gt = gpu != null ? gpu.optDouble("t", 0) : 0;
        int mode = Math.max(0, Math.min(2, s.optInt("running", 1)));
        v.setTextViewText(R.id.w_mode, Laptop.MODES[mode]);
        v.setTextColor(R.id.w_mode, Laptop.MODE_COL[mode]);
        v.setTextViewText(R.id.w_cpu, Laptop.deg(ct, f));
        v.setTextColor(R.id.w_cpu, Laptop.heat(ct));
        v.setTextViewText(R.id.w_gpu, Laptop.deg(gt, f));
        v.setTextColor(R.id.w_gpu, Laptop.heat(gt));
        v.setTextViewText(R.id.w_cpu_l, "CPU " + Math.round(cpu != null ? cpu.optDouble("load", 0) : 0) + "%");
        v.setTextViewText(R.id.w_gpu_l, "GPU " + Math.round(gpu != null ? gpu.optDouble("load", 0) : 0) + "%");
        v.setTextViewText(R.id.w_fans, (cpu != null ? cpu.optInt("rpm") : 0) + " / " + (gpu != null ? gpu.optInt("rpm") : 0));
        long t = Laptop.prefs(c).getLong("state_t", 0);
        String when = DateFormat.getTimeInstance(DateFormat.SHORT).format(new Date(t));
        v.setTextViewText(R.id.w_when, fresh != null ? when : "Offline, " + when);
        return v;
    }
}
