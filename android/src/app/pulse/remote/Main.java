package app.pulse.remote;

import android.Manifest;
import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.PermissionRequest;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

/**
 * Pulse for Android: the phone page the laptop serves, in its own app.
 * It remembers the laptop's address, opens pairing links from the laptop's code,
 * and gives the page real notifications and a keep-screen-on switch.
 */
public class Main extends Activity {
    static final int PORT = 47821;
    static final String CHANNEL = "alerts";
    /** The connect screen is given this made-up secure address so it may use the camera. */
    static final String SETUP_ORIGIN = "https://pulse.setup";
    WebView web;
    SharedPreferences prefs;
    String failedUrl;
    int nextId = 1;
    PermissionRequest pendingCamera;
    boolean loadFailed;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        prefs = getSharedPreferences("pulse", MODE_PRIVATE);
        web = new WebView(this);
        web.setBackgroundColor(0xff0c1322);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setCacheMode(WebSettings.LOAD_NO_CACHE);
        web.addJavascriptInterface(new Bridge(), "PulseApp");
        web.setWebChromeClient(new WebChromeClient() {
            // the scanner on the connect screen asks for the camera
            @Override
            public void onPermissionRequest(final PermissionRequest r) {
                runOnUiThread(() -> {
                    boolean wantsCamera = false;
                    for (String res : r.getResources()) if (PermissionRequest.RESOURCE_VIDEO_CAPTURE.equals(res)) wantsCamera = true;
                    if (!wantsCamera || !SETUP_ORIGIN.equals(r.getOrigin().toString().replaceAll("/$", ""))) { r.deny(); return; }
                    if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                        r.grant(new String[] { PermissionRequest.RESOURCE_VIDEO_CAPTURE });
                    } else {
                        pendingCamera = r;
                        requestPermissions(new String[] { Manifest.permission.CAMERA }, 2);
                    }
                });
            }
        });
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                Uri u = r.getUrl();
                if ("http".equals(u.getScheme()) && u.getPort() == PORT) return false;
                try { startActivity(new Intent(Intent.ACTION_VIEW, u)); } catch (Exception e) { }
                return true;
            }

            @Override
            public void onPageStarted(WebView v, String url, android.graphics.Bitmap icon) {
                loadFailed = false;
            }

            @Override
            public void onPageFinished(WebView v, String url) {
                // remember the laptop only once its page has actually loaded
                Uri u = Uri.parse(url);
                if (!loadFailed && "http".equals(u.getScheme()) && u.getPort() == PORT) {
                    prefs.edit().putString("url", url).apply();
                }
            }

            @Override
            public void onReceivedError(WebView v, WebResourceRequest r, WebResourceError e) {
                if (r.isForMainFrame() && "http".equals(r.getUrl().getScheme())) {
                    loadFailed = true;
                    failedUrl = r.getUrl().toString();
                    showSetup(r.getUrl().getHost());
                }
            }
        });
        setContentView(web);
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationManager nm = getSystemService(NotificationManager.class);
            NotificationChannel ch = new NotificationChannel(CHANNEL, "Laptop alerts", NotificationManager.IMPORTANCE_HIGH);
            ch.setDescription("Heat warnings and other alerts from Pulse on your laptop");
            nm.createNotificationChannel(ch);
        }
        if (!open(getIntent())) {
            String url = prefs.getString("url", null);
            if (url != null) web.loadUrl(url);
            else showSetup(null);
        }
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        setIntent(i);
        open(i);
    }

    /** A pairing link from the laptop's code: remember it and open it. */
    boolean open(Intent i) {
        Uri u = i == null ? null : i.getData();
        if (u == null || !"http".equals(u.getScheme()) || u.getPort() != PORT) return false;
        load(u.toString());
        return true;
    }

    /** Loads a page; a link that only differs in its #k= pairing part still reloads, so the page reads the new key. */
    void load(String url) {
        String cur = web.getUrl();
        if (cur != null && cur.split("#")[0].equals(url.split("#")[0])) {
            web.loadUrl(url);
            web.reload();
        } else {
            web.loadUrl(url);
        }
    }

    void connect(String typed) {
        String t = typed == null ? "" : typed.trim();
        if (t.isEmpty()) return;
        if (!t.startsWith("http://")) t = "http://" + t;
        Uri u = Uri.parse(t);
        if (u.getHost() == null) return;
        String url = "http://" + u.getHost() + ":" + (u.getPort() > 0 ? u.getPort() : PORT) + "/"
                + (u.getFragment() != null ? "#" + u.getFragment() : "");
        load(url);
    }

    void showSetup(String unreachableHost) {
        String last = prefs.getString("url", "");
        String host = last.isEmpty() ? "" : Uri.parse(last).getHost();
        String problem = unreachableHost == null ? "" :
            "<div class=err><b>Can't reach Pulse at " + esc(unreachableHost) + "</b>"
            + "Check that the laptop is awake, Pulse is running with Phone remote on, and both are on the same Wi-Fi."
            + "<button onclick=\"PulseApp.retry()\">Try again</button></div>";
        String html = "<!doctype html><html><head><meta name=viewport content='width=device-width,initial-scale=1'>"
            + "<style>"
            + "body{margin:0;background:#0c1322;color:#e4ebf8;font:16px/1.5 system-ui,sans-serif;padding:40px 24px}"
            + "h1{font-weight:500;font-size:26px;margin:0 0 6px}p{color:#8391ae;margin:0 0 22px}p b{color:#e4ebf8;font-weight:500}"
            + "label{display:block;color:#8391ae;font-size:14px;margin:26px 0 8px}"
            + "input{box-sizing:border-box;width:100%;background:#121b2e;border:1px solid #2a3a5c;border-radius:10px;color:#e4ebf8;font:inherit;padding:13px 14px;outline:none}"
            + "input:focus{border-color:#3fd0ff}"
            + "button{margin-top:14px;width:100%;background:#3fd0ff;color:#0c1322;border:0;border-radius:24px;font:inherit;font-weight:600;padding:13px}"
            + "button.ghost{background:none;border:1px solid #2a3a5c;color:#e4ebf8}"
            + "#cam{position:relative;border-radius:16px;overflow:hidden;background:#121b2e;aspect-ratio:1;margin-top:6px}"
            + "#cam video{width:100%;height:100%;object-fit:cover;display:block}"
            + "#cam i{position:absolute;inset:18%;border:2px solid #3fd0ff;border-radius:14px;box-shadow:0 0 0 999px #0c132299}"
            + "#cam[hidden]{display:none}#msg{min-height:22px;font-size:14px;margin-top:12px}"
            + ".err{background:#2a1420;border:1px solid #ff6a3d55;border-radius:12px;padding:14px 16px;margin-bottom:28px;color:#e4ebf8;font-size:14.5px}"
            + ".err b{display:block;color:#ff6a3d;font-weight:500;margin-bottom:4px}.err button{background:#ff6a3d}"
            + "</style></head><body>"
            + problem
            + "<h1>Connect to your laptop</h1>"
            + "<p>On the laptop, open <b>Pulse</b>, go to <b>Settings</b> and switch on <b>Phone remote</b>. A code appears there. Scan it here.</p>"
            + "<div id=cam hidden><video id=v playsinline muted></video><i></i></div>"
            + "<button id=scan onclick='scan()'>Scan code</button>"
            + "<p id=msg></p>"
            + "<label for=a>Or type the address shown under the code</label>"
            + "<input id=a inputmode=url autocapitalize=off autocorrect=off placeholder='192.168.1.20:47821' value='" + esc(host == null ? "" : host) + "'>"
            + "<button class=ghost onclick=\"PulseApp.connect(document.getElementById('a').value)\">Connect</button>"
            + "<script>"
            + "const $=id=>document.getElementById(id);let stream=null,busy=false;"
            + "function say(t,bad){$('msg').textContent=t;$('msg').style.color=bad?'#ff6a3d':'#8391ae';}"
            + "function stop(){if(stream){stream.getTracks().forEach(t=>t.stop());stream=null;}$('cam').hidden=true;$('scan').textContent='Scan code';}"
            + "function notPulse(){busy=false;say('That code isn\\'t from Pulse. Scan the code in Pulse\\'s Phone remote setting.',true);}"
            + "async function scan(){"
            + " if(stream){stop();say('');return;}"
            + " if(!('BarcodeDetector' in window)){say('This phone can\\'t read codes inside the app. Type the address below instead.',true);return;}"
            + " try{stream=await navigator.mediaDevices.getUserMedia({video:{facingMode:'environment'}});}"
            + " catch(e){say('Pulse needs the camera to scan. Allow it in the phone\\'s settings, or type the address below.',true);return;}"
            + " $('v').srcObject=stream;await $('v').play();$('cam').hidden=false;$('scan').textContent='Stop scanning';say('Point the phone at the code on the laptop.');"
            + " const d=new BarcodeDetector({formats:['qr_code']});"
            + " const tick=async()=>{if(!stream)return;"
            + "  if(!busy){try{const r=await d.detect($('v'));if(r.length){busy=true;const t=r[0].rawValue;stop();say('Connecting…');PulseApp.open(t);return;}}catch(e){}}"
            + "  setTimeout(tick,200);};"
            + " tick();}"
            + "if(!('BarcodeDetector' in window)){$('scan').textContent='Open camera';$('scan').onclick=()=>{say('Point the camera at the code, tap the link it shows, and choose Pulse.');PulseApp.camera();};}"
            + "</script>"
            + "</body></html>";
        web.loadDataWithBaseURL(SETUP_ORIGIN + "/", html, "text/html", "utf-8", null);
    }

    static String esc(String s) {
        return s.replace("&", "&amp;").replace("<", "&lt;").replace("'", "&#39;").replace("\"", "&quot;");
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] perms, int[] results) {
        if (code == 2 && pendingCamera != null) {
            if (results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED) {
                pendingCamera.grant(new String[] { PermissionRequest.RESOURCE_VIDEO_CAPTURE });
            } else {
                pendingCamera.deny();
            }
            pendingCamera = null;
        }
    }

    /** A link read from the laptop's code. Only Pulse links (port 47821) are opened. */
    void openScanned(String text) {
        Uri u = Uri.parse(text == null ? "" : text.trim());
        if (!"http".equals(u.getScheme()) || u.getPort() != PORT || u.getHost() == null) {
            web.evaluateJavascript("notPulse()", null);
            return;
        }
        load(u.toString());
    }

    @Override
    public void onBackPressed() {
        if (web.canGoBack()) web.goBack();
        else moveTaskToBack(true); // keep the page running so alerts still arrive
    }

    @Override
    protected void onPause() {
        super.onPause();
        // leaving the app: bring the home-screen widget up to date
        Widget.refreshAll(this);
    }

    @Override
    protected void onDestroy() {
        web.destroy();
        super.onDestroy();
    }

    /** What the page can ask of the app (window.PulseApp). */
    class Bridge {
        @JavascriptInterface
        public void connect(final String address) {
            runOnUiThread(() -> Main.this.connect(address));
        }

        @JavascriptInterface
        public void open(final String scanned) {
            runOnUiThread(() -> openScanned(scanned));
        }

        @JavascriptInterface
        public void camera() {
            runOnUiThread(() -> {
                try { startActivity(new Intent(android.provider.MediaStore.INTENT_ACTION_STILL_IMAGE_CAMERA)); }
                catch (Exception e) { web.evaluateJavascript("say('No camera app found. Type the address below.',true)", null); }
            });
        }

        @JavascriptInterface
        public void retry() {
            runOnUiThread(() -> {
                String url = failedUrl != null ? failedUrl : prefs.getString("url", null);
                if (url != null) web.loadUrl(url);
            });
        }

        /** The page knows the pairing key: keep a copy for the widget and the quick tile. */
        @JavascriptInterface
        public void paired(String key) {
            if (key == null || !key.matches("[0-9a-f]{32}") || key.equals(prefs.getString("key", null))) return;
            prefs.edit().putString("key", key).apply();
            Widget.refreshAll(Main.this);
            Tile.refresh(Main.this);
        }

        @JavascriptInterface
        public void forget() {
            runOnUiThread(() -> {
                prefs.edit().remove("url").remove("key").remove("state").apply();
                Widget.refreshAll(Main.this);
                web.clearHistory();
                showSetup(null);
            });
        }

        @JavascriptInterface
        public void keepAwake(final boolean on) {
            runOnUiThread(() -> {
                if (on) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            });
        }

        @JavascriptInterface
        public boolean canNotify() {
            if (Build.VERSION.SDK_INT < 33) return getSystemService(NotificationManager.class).areNotificationsEnabled();
            return checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED;
        }

        @JavascriptInterface
        public void askNotify() {
            if (Build.VERSION.SDK_INT >= 33) {
                runOnUiThread(() -> requestPermissions(new String[] { Manifest.permission.POST_NOTIFICATIONS }, 1));
            }
        }

        @JavascriptInterface
        public void notify(String title, String body, String kind) {
            if (!canNotify()) return;
            Intent back = new Intent(Main.this, Main.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
            PendingIntent pi = PendingIntent.getActivity(Main.this, 0, back, PendingIntent.FLAG_IMMUTABLE);
            Notification n = new Notification.Builder(Main.this, CHANNEL)
                .setSmallIcon(R.drawable.ic_notify)
                .setColor("hot".equals(kind) ? 0xffff6a3d : 0xff3fd0ff)
                .setContentTitle(title)
                .setContentText(body)
                .setStyle(new Notification.BigTextStyle().bigText(body))
                .setContentIntent(pi)
                .setAutoCancel(true)
                .build();
            getSystemService(NotificationManager.class).notify(nextId++, n);
        }
    }
}
