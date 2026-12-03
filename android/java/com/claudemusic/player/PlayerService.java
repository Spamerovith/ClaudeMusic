package com.claudemusic.player;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.ContentUris;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.MediaPlayer;
import android.media.PlaybackParams;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.net.Uri;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.MediaStore;
import android.util.Size;

import java.util.ArrayList;

/** Воспроизведение в фоне: плеер, уведомление, кнопки гарнитуры, фокус звука, таймер сна. */
public class PlayerService extends Service {
    private static PlayerService instance;
    private static final ArrayList<String[]> pending = new ArrayList<>();

    private MediaPlayer player;
    private MediaSession session;
    private AudioManager audio;
    private AudioFocusRequest focus;
    private BroadcastReceiver noisy;
    private boolean ready, wantPlay, resumeOnFocus;
    private float speed = 1f;
    private int startAt;
    private long sleepAt;
    private String title = "", artist = "";
    private Bitmap art;

    static void command(Context c, String[] f) {
        if (instance != null) {
            instance.handle(f);
        } else if (f[0].equals("play") || f[0].equals("sleep")) {
            pending.add(f);
            if (f[0].equals("play")) c.startService(new Intent(c, PlayerService.class));
        }
    }

    private final Runnable tick = new Runnable() {
        public void run() {
            Core.main.removeCallbacks(this);
            if (sleepAt > 0) {
                long left = sleepAt - SystemClock.elapsedRealtime();
                if (left <= 0) {
                    sleepAt = 0;
                    Core.send("sleep\t0");
                    Core.send("pause");
                } else {
                    Core.send("sleep\t" + left);
                }
            }
            if (ready && wantPlay) report();
            if (wantPlay || sleepAt > 0) Core.main.postDelayed(this, 500);
        }
    };

    @Override
    public IBinder onBind(Intent i) {
        return null;
    }

    @Override
    public void onCreate() {
        super.onCreate();
        Core.start(this);
        audio = (AudioManager) getSystemService(AUDIO_SERVICE);
        AudioAttributes attrs = new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build();
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(attrs)
                .setOnAudioFocusChangeListener(change -> {
                    if (change == AudioManager.AUDIOFOCUS_GAIN) {
                        if (resumeOnFocus) Core.send("play");
                        resumeOnFocus = false;
                    } else if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
                        boolean was = wantPlay;
                        Core.send("pause");
                        resumeOnFocus = was;
                    } else if (change == AudioManager.AUDIOFOCUS_LOSS) {
                        resumeOnFocus = false;
                        Core.send("pause");
                    }
                }, Core.main).build();

        player = new MediaPlayer();
        player.setAudioAttributes(attrs);
        player.setWakeMode(this, PowerManager.PARTIAL_WAKE_LOCK);
        player.setOnPreparedListener(p -> {
            ready = true;
            if (startAt > 0) p.seekTo(startAt);
            if (wantPlay) begin();
            publish();
            tick.run();
        });
        player.setOnCompletionListener(p -> {
            wantPlay = false;
            Core.send("completed");
        });
        player.setOnErrorListener((p, a, b) -> {
            ready = false;
            wantPlay = false;
            Core.send("error");
            publish();
            return true;
        });

        session = new MediaSession(this, "ClaudeMusic");
        session.setCallback(new MediaSession.Callback() {
            public void onPlay() { Core.send("play"); }
            public void onPause() { Core.send("pause"); }
            public void onSkipToNext() { Core.send("next"); }
            public void onSkipToPrevious() { Core.send("prev"); }
            public void onSeekTo(long pos) { Core.send("seek\t" + pos); }
            public void onStop() { close(); }
        });
        session.setActive(true);

        noisy = new BroadcastReceiver() {
            public void onReceive(Context c, Intent i) {
                Core.send("pause");
            }
        };
        IntentFilter filter = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(noisy, filter, Context.RECEIVER_NOT_EXPORTED);
        else registerReceiver(noisy, filter);

        NotificationChannel channel = new NotificationChannel("playback", "Воспроизведение", NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        getSystemService(NotificationManager.class).createNotificationChannel(channel);
    }

    @Override
    public int onStartCommand(Intent i, int flags, int id) {
        instance = this;
        String action = i == null ? null : i.getAction();
        if (action != null) {
            if (action.equals("close")) close();
            else Core.send(action);
        }
        ArrayList<String[]> queued = new ArrayList<>(pending);
        pending.clear();
        for (String[] f : queued) handle(f);
        return START_NOT_STICKY;
    }

    private void handle(String[] f) {
        switch (f[0]) {
            case "play": {
                long id = Long.parseLong(f[1]);
                startAt = Integer.parseInt(f[2]);
                wantPlay = f[3].equals("1");
                speed = Float.parseFloat(f[4]);
                title = f[6];
                artist = f[7];
                ready = false;
                Uri uri = ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, id);
                art = null;
                if (Build.VERSION.SDK_INT >= 29) {
                    try {
                        art = getContentResolver().loadThumbnail(uri, new Size(320, 320), null);
                    } catch (Exception ignored) {
                        // без обложки
                    }
                }
                publish();
                try {
                    player.reset();
                    player.setDataSource(this, uri);
                    player.prepareAsync();
                } catch (Exception e) {
                    wantPlay = false;
                    Core.main.post(() -> Core.send("error"));
                }
                break;
            }
            case "pause":
                wantPlay = false;
                resumeOnFocus = false;
                if (ready && player.isPlaying()) player.pause();
                if (ready) report();
                publish();
                break;
            case "resume":
                wantPlay = true;
                if (ready) begin();
                publish();
                tick.run();
                break;
            case "seek":
                startAt = Integer.parseInt(f[1]);
                if (ready) {
                    player.seekTo(startAt, MediaPlayer.SEEK_CLOSEST);
                    Core.main.postDelayed(() -> {
                        if (instance == this && ready) publish();
                    }, 150);
                }
                break;
            case "speed":
                speed = Float.parseFloat(f[1]);
                if (ready && wantPlay) applySpeed();
                publish();
                break;
            case "sleep": {
                int minutes = Integer.parseInt(f[1]);
                sleepAt = minutes > 0 ? SystemClock.elapsedRealtime() + minutes * 60000L : 0;
                tick.run();
                break;
            }
            case "stop":
                close();
                break;
            default:
        }
    }

    private void begin() {
        if (audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
            Core.main.post(() -> Core.send("pause"));
            return;
        }
        player.start();
        applySpeed();
    }

    private void applySpeed() {
        try {
            player.setPlaybackParams(new PlaybackParams().setSpeed(speed));
        } catch (Exception ignored) {
            // формат не поддерживает изменение скорости
        }
    }

    private void report() {
        Core.send("state\t" + (wantPlay ? 1 : 0) + "\t" + player.getCurrentPosition() + "\t" + player.getDuration());
    }

    private PendingIntent action(String name) {
        return PendingIntent.getService(this, name.hashCode(), new Intent(this, PlayerService.class).setAction(name),
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private Notification.Action button(int icon, String label, String name) {
        return new Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(this, icon), label, action(name)).build();
    }

    private void publish() {
        long position = ready ? player.getCurrentPosition() : startAt;
        MediaMetadata.Builder meta = new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, ready ? player.getDuration() : 0);
        if (art != null) meta.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, art);
        session.setMetadata(meta.build());
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE
                        | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS
                        | PlaybackState.ACTION_SEEK_TO | PlaybackState.ACTION_STOP)
                .setState(wantPlay ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, position, wantPlay ? speed : 0f)
                .build());

        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder n = new Notification.Builder(this, "playback")
                .setSmallIcon(R.drawable.ic_note)
                .setContentTitle(title)
                .setContentText(artist)
                .setContentIntent(open)
                .setDeleteIntent(action("close"))
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setOnlyAlertOnce(true)
                .addAction(button(android.R.drawable.ic_media_previous, "Назад", "prev"))
                .addAction(button(wantPlay ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play,
                        wantPlay ? "Пауза" : "Играть", "toggle"))
                .addAction(button(android.R.drawable.ic_media_next, "Дальше", "next"))
                .addAction(button(android.R.drawable.ic_menu_close_clear_cancel, "Закрыть", "close"))
                .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2));
        if (art != null) n.setLargeIcon(art);
        try {
            if (Build.VERSION.SDK_INT >= 29) startForeground(1, n.build(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
            else startForeground(1, n.build());
        } catch (Exception e) {
            android.util.Log.w("ClaudeMusic", "foreground", e);
        }
    }

    private void close() {
        stopForeground(true);
        stopSelf();
        release();
    }

    private void release() {
        if (player == null) return;
        instance = null;
        wantPlay = false;
        if (ready) report();
        ready = false;
        sleepAt = 0;
        Core.main.removeCallbacks(tick);
        player.release();
        player = null;
        session.release();
        audio.abandonAudioFocusRequest(focus);
        unregisterReceiver(noisy);
        Core.send("sleep\t0");
        Core.send("stopped");
    }

    @Override
    public void onTaskRemoved(Intent root) {
        if (!wantPlay) close();
    }

    @Override
    public void onDestroy() {
        release();
        super.onDestroy();
    }
}
