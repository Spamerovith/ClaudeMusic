package com.claudemusic.player;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;

/** Мост к Rust. Команды из Rust выполняются на главном потоке. */
final class Core {
    static {
        System.loadLibrary("claudemusic");
    }

    static native void init(String dir);
    static native void event(String line);
    static native void library(String data);
    static native void art(long album, int w, int h, int[] pixels);
    static native void touch(int action, float x, float y);
    static native void surfaceCreated();
    static native long render(int w, int h, float density);
    static native String drain();

    static final Handler main = new Handler(Looper.getMainLooper());
    static Context app;

    static void start(Context c) {
        app = c.getApplicationContext();
        init(app.getFilesDir().getAbsolutePath());
    }

    static void send(String line) {
        event(line);
        pump();
        MainActivity a = MainActivity.current;
        if (a != null) a.redraw();
    }

    static void pump() {
        if (Looper.myLooper() != Looper.getMainLooper()) {
            main.post(Core::pump);
            return;
        }
        String all = drain();
        if (all == null || all.isEmpty()) return;
        for (String line : all.split("\n")) {
            String[] f = line.split("\t", -1);
            switch (f[0]) {
                case "play": case "pause": case "resume": case "seek":
                case "stop": case "speed": case "sleep":
                    PlayerService.command(app, f);
                    break;
                default:
                    if (MainActivity.current != null) MainActivity.current.command(f);
            }
        }
    }
}
