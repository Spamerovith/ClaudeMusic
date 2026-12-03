package com.claudemusic.player;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageInstaller;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/** Обновления из релизов GitHub: проверка, загрузка и системная установка. */
final class Updater {
    private static final String REPO = "Spamerovith/ClaudeMusic";
    private static final String STATUS = "com.claudemusic.player.INSTALL_STATUS";
    private static String waiting;
    private static boolean registered;

    private static void report(String line) {
        Core.main.post(() -> Core.send(line));
    }

    private static HttpURLConnection open(String url) throws IOException {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(15000);
        c.setReadTimeout(30000);
        c.setRequestProperty("User-Agent", "ClaudeMusic");
        return c;
    }

    private static String clean(String s) {
        return s.replace('\t', ' ').replace('\r', ' ').replace('\n', ' ').trim();
    }

    static void check() {
        new Thread(() -> {
            try {
                HttpURLConnection c = open("https://api.github.com/repos/" + REPO + "/releases/latest");
                int code = c.getResponseCode();
                if (code == 404) {
                    report("release\tv0\t\t");
                    return;
                }
                if (code != 200) throw new IOException("HTTP " + code);
                ByteArrayOutputStream body = new ByteArrayOutputStream();
                try (InputStream in = c.getInputStream()) {
                    byte[] buf = new byte[8192];
                    for (int n; (n = in.read(buf)) > 0; ) body.write(buf, 0, n);
                }
                JSONObject release = new JSONObject(body.toString("UTF-8"));
                JSONArray assets = release.getJSONArray("assets");
                String url = "";
                for (int i = 0; i < assets.length(); i++) {
                    JSONObject a = assets.getJSONObject(i);
                    if (a.getString("name").endsWith(".apk")) url = a.getString("browser_download_url");
                }
                String notes = release.isNull("body") ? "" : clean(release.getString("body"));
                if (notes.length() > 600) notes = notes.substring(0, 600) + "…";
                report("release\t" + clean(release.getString("tag_name")) + "\t" + url + "\t" + notes);
            } catch (Exception e) {
                android.util.Log.w("ClaudeMusic", "update check", e);
                report("update_error\tНе удалось проверить обновления");
            }
        }).start();
    }

    static void install(Activity activity, String url) {
        if (!url.startsWith("https://github.com/" + REPO + "/releases/download/")) {
            report("update_error\tНеверный адрес обновления");
            return;
        }
        Context app = activity.getApplicationContext();
        if (!app.getPackageManager().canRequestPackageInstalls()) {
            // пользователь разрешает установку, после возврата продолжаем
            waiting = url;
            activity.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:" + app.getPackageName())));
            return;
        }
        register(app);
        new Thread(() -> download(app, url)).start();
    }

    static void resume(Activity activity) {
        if (waiting == null) return;
        String url = waiting;
        waiting = null;
        if (activity.getPackageManager().canRequestPackageInstalls()) install(activity, url);
        else report("update_error\tУстановка не разрешена");
    }

    private static void download(Context app, String url) {
        PackageInstaller installer = app.getPackageManager().getPackageInstaller();
        int id = -1;
        try {
            HttpURLConnection c = open(url);
            if (c.getResponseCode() != 200) throw new IOException("HTTP " + c.getResponseCode());
            long total = c.getContentLength();
            PackageInstaller.SessionParams params =
                    new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            params.setAppPackageName(app.getPackageName());
            id = installer.createSession(params);
            try (PackageInstaller.Session session = installer.openSession(id)) {
                try (InputStream in = c.getInputStream(); OutputStream out = session.openWrite("apk", 0, total)) {
                    byte[] buf = new byte[65536];
                    long done = 0;
                    int shown = -1;
                    for (int n; (n = in.read(buf)) > 0; ) {
                        out.write(buf, 0, n);
                        done += n;
                        int percent = total > 0 ? (int) (done * 100 / total) : 0;
                        if (percent != shown) report("update_progress\t" + (shown = percent));
                    }
                    if (total > 0 && done != total) throw new IOException("обрыв загрузки");
                    session.fsync(out);
                }
                int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
                PendingIntent status = PendingIntent.getBroadcast(app, id, new Intent(STATUS).setPackage(app.getPackageName()), flags);
                session.commit(status.getIntentSender());
            }
        } catch (Exception e) {
            android.util.Log.w("ClaudeMusic", "update download", e);
            if (id >= 0) {
                try {
                    installer.abandonSession(id);
                } catch (Exception ignored) {
                    // сессия уже закрыта
                }
            }
            report("update_error\tНе удалось скачать обновление");
        }
    }

    private static void register(Context app) {
        if (registered) return;
        registered = true;
        BroadcastReceiver receiver = new BroadcastReceiver() {
            @Override
            @SuppressWarnings("deprecation")
            public void onReceive(Context context, Intent i) {
                int status = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
                if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                    Intent confirm = i.getParcelableExtra(Intent.EXTRA_INTENT);
                    Activity a = MainActivity.current;
                    if (confirm != null && a != null) a.startActivity(confirm);
                    // кнопка снова доступна, если окно установки закроют
                    report("update_error\t");
                } else if (status != PackageInstaller.STATUS_SUCCESS) {
                    report("update_error\tОбновление не установлено");
                }
            }
        };
        if (Build.VERSION.SDK_INT >= 33) app.registerReceiver(receiver, new IntentFilter(STATUS), Context.RECEIVER_NOT_EXPORTED);
        else app.registerReceiver(receiver, new IntentFilter(STATUS));
    }
}
