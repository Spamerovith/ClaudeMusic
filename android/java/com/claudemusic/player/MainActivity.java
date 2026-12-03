package com.claudemusic.player;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ContentUris;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.ContentObserver;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.Uri;
import android.opengl.GLSurfaceView;
import android.os.Build;
import android.os.Bundle;
import android.provider.MediaStore;
import android.provider.Settings;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.util.Size;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;

import java.io.InputStream;
import java.util.ArrayList;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

public class MainActivity extends Activity {
    static MainActivity current;

    private GLSurfaceView gl;
    private EditText input;
    private boolean setting;
    private boolean granted;
    private boolean asked;
    private boolean launched;
    private final ExecutorService worker = Executors.newFixedThreadPool(2);
    private final Runnable frame = () -> gl.requestRender();
    private final Runnable rescan = this::scan;
    private ContentObserver observer;

    void redraw() {
        gl.requestRender();
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        Core.start(this);
        current = this;
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(Color.TRANSPARENT);

        final float density = getResources().getDisplayMetrics().density;
        gl = new GLSurfaceView(this);
        gl.setEGLContextClientVersion(3);
        gl.setEGLConfigChooser(8, 8, 8, 8, 0, 0);
        gl.setPreserveEGLContextOnPause(true);
        gl.setRenderer(new GLSurfaceView.Renderer() {
            int w, h;
            public void onSurfaceCreated(GL10 g, EGLConfig c) {
                Core.surfaceCreated();
            }
            public void onSurfaceChanged(GL10 g, int width, int height) {
                w = width;
                h = height;
            }
            public void onDrawFrame(GL10 g) {
                long delay = Core.render(w, h, density);
                Core.pump();
                Core.main.removeCallbacks(frame);
                if (delay == 0) gl.requestRender();
                else if (delay > 0 && delay < 60000) Core.main.postDelayed(frame, delay);
            }
        });
        gl.setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);
        gl.setOnTouchListener((v, e) -> {
            int a = e.getActionMasked();
            if (a == MotionEvent.ACTION_DOWN) {
                if (input.getVisibility() == View.VISIBLE) keyboard(false);
                Core.touch(0, e.getX(), e.getY());
            } else if (a == MotionEvent.ACTION_MOVE) {
                Core.touch(1, e.getX(), e.getY());
            } else if (a == MotionEvent.ACTION_UP) {
                Core.touch(2, e.getX(), e.getY());
            } else if (a == MotionEvent.ACTION_CANCEL) {
                Core.touch(3, e.getX(), e.getY());
            }
            gl.requestRender();
            return true;
        });

        input = new EditText(this);
        input.setSingleLine(true);
        input.setTextSize(16);
        input.setPadding(0, 0, 0, 0);
        input.setGravity(Gravity.CENTER_VERTICAL);
        input.setHint("Треки, исполнители, альбомы");
        input.setImeOptions(EditorInfo.IME_ACTION_SEARCH | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        input.setVisibility(View.GONE);
        input.setOnEditorActionListener((v, id, e) -> {
            keyboard(false);
            return true;
        });
        input.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            public void onTextChanged(CharSequence s, int a, int b, int c) {}
            public void afterTextChanged(Editable s) {
                if (!setting) Core.send("text\t" + s.toString().replace('\t', ' ').replace('\n', ' '));
            }
        });

        FrameLayout root = new FrameLayout(this);
        root.addView(gl);
        root.addView(input, new FrameLayout.LayoutParams(1, 1));
        root.setOnApplyWindowInsetsListener((v, in) -> {
            int top, bottom, ime = 0;
            if (Build.VERSION.SDK_INT >= 30) {
                Insets bars = in.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                top = bars.top;
                bottom = bars.bottom;
                if (in.isVisible(WindowInsets.Type.ime())) ime = in.getInsets(WindowInsets.Type.ime()).bottom;
            } else {
                top = in.getSystemWindowInsetTop();
                bottom = in.getSystemWindowInsetBottom();
                if (bottom > 150 * density) {
                    ime = bottom;
                    bottom = 0;
                }
            }
            Core.send("insets\t" + (int) (top / density) + "\t" + (int) (bottom / density) + "\t" + (int) (ime / density));
            return in;
        });
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
        } else {
            root.setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                    | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        }
        setContentView(root);

        observer = new ContentObserver(Core.main) {
            @Override
            public void onChange(boolean self) {
                Core.main.removeCallbacks(rescan);
                Core.main.postDelayed(rescan, 3000);
            }
        };
        getContentResolver().registerContentObserver(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, true, observer);

        if (hasAccess()) {
            granted = true;
            scan();
        } else {
            ask();
        }
        launched = true;
        Core.send("opened	1");
        fullRate();
        if (Build.VERSION.SDK_INT >= 33) listenBack();
    }

    @Override
    protected void onResume() {
        super.onResume();
        current = this;
        gl.onResume();
        gl.requestRender();
        Updater.resume(this);
        // сразу после запуска проверка уже идёт
        if (launched) launched = false;
        else Core.send("opened	0");
        if (!granted && hasAccess()) {
            granted = true;
            scan();
        }
    }

    @Override
    protected void onPause() {
        Core.main.removeCallbacks(frame);
        gl.onPause();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        Core.main.removeCallbacks(rescan);
        getContentResolver().unregisterContentObserver(observer);
        worker.shutdownNow();
        if (current == this) current = null;
        super.onDestroy();
    }

    /** Просим максимальную частоту экрана: без этого многие телефоны держат приложение на 60 Гц. */
    @SuppressWarnings("deprecation")
    private void fullRate() {
        android.view.Display display = getWindowManager().getDefaultDisplay();
        android.view.Display.Mode now = display.getMode(), best = now;
        for (android.view.Display.Mode m : display.getSupportedModes()) {
            if (m.getPhysicalWidth() == now.getPhysicalWidth() && m.getPhysicalHeight() == now.getPhysicalHeight()
                    && m.getRefreshRate() > best.getRefreshRate()) best = m;
        }
        android.view.WindowManager.LayoutParams p = getWindow().getAttributes();
        p.preferredDisplayModeId = best.getModeId();
        getWindow().setAttributes(p);
        Core.send("rate\t" + Math.round(best.getRefreshRate()));
    }

    /** Android 13+: системный жест «назад», с 14 — вместе с его ходом. */
    @android.annotation.TargetApi(33)
    private void listenBack() {
        android.window.OnBackInvokedCallback callback;
        if (Build.VERSION.SDK_INT >= 34) {
            callback = new android.window.OnBackAnimationCallback() {
                @Override
                public void onBackStarted(android.window.BackEvent e) {
                    onBackProgressed(e);
                }
                @Override
                public void onBackProgressed(android.window.BackEvent e) {
                    int edge = e.getSwipeEdge() == android.window.BackEvent.EDGE_RIGHT ? 1 : 0;
                    Core.send("backmove\t" + (int) (e.getProgress() * 1000) + "\t" + edge);
                }
                @Override
                public void onBackCancelled() {
                    Core.send("backcancel");
                }
                @Override
                public void onBackInvoked() {
                    Core.send("back");
                }
            };
        } else {
            callback = () -> Core.send("back");
        }
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback);
    }

    @Override
    public void onBackPressed() {
        Core.send("back");
    }

    private String audioPermission() {
        return Build.VERSION.SDK_INT >= 33 ? "android.permission.READ_MEDIA_AUDIO" : Manifest.permission.READ_EXTERNAL_STORAGE;
    }

    private boolean hasAccess() {
        return checkSelfPermission(audioPermission()) == PackageManager.PERMISSION_GRANTED;
    }

    private void ask() {
        String[] p = Build.VERSION.SDK_INT >= 33
                ? new String[]{audioPermission(), "android.permission.POST_NOTIFICATIONS"}
                : new String[]{audioPermission()};
        requestPermissions(p, 1);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] results) {
        if (hasAccess()) {
            if (!granted) {
                granted = true;
                scan();
            }
        } else if (results.length > 0) {
            // повторный отказ без диалога: открываем настройки приложения
            if (asked && !shouldShowRequestPermissionRationale(audioPermission())) {
                startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                        Uri.fromParts("package", getPackageName(), null)));
            }
            asked = true;
            Core.send("denied");
        }
    }

    private static String clean(String s) {
        return s == null ? "" : s.replace('\t', ' ').replace('\n', ' ').replace('\r', ' ');
    }

    private void scan() {
        if (!hasAccess() || worker.isShutdown()) return;
        Core.send("scanning");
        worker.execute(() -> {
            StringBuilder out = new StringBuilder();
            String[] cols = {"_id", "title", "artist", "album", "album_id", "duration",
                    "date_added", "_size", "_data", "_display_name", "track", "year"};
            try (Cursor c = getContentResolver().query(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI,
                    cols, "is_music != 0", null, null)) {
                while (c != null && c.moveToNext()) {
                    String path = c.getString(8), name = c.getString(9), folder = "", ext = "";
                    if (path != null) {
                        int end = path.lastIndexOf('/');
                        if (end > 0) folder = path.substring(path.lastIndexOf('/', end - 1) + 1, end);
                    }
                    if (name != null && name.lastIndexOf('.') >= 0) ext = name.substring(name.lastIndexOf('.') + 1);
                    String title = c.getString(1);
                    if (title == null || title.isEmpty()) title = name;
                    out.append(c.getLong(0)).append('\t').append(clean(title)).append('\t')
                            .append(clean(c.getString(2))).append('\t').append(clean(c.getString(3))).append('\t')
                            .append(c.getLong(4)).append('\t').append(c.getLong(5)).append('\t')
                            .append(c.getLong(6)).append('\t').append(c.getLong(7)).append('\t')
                            .append(clean(folder)).append('\t').append(clean(ext)).append('\t')
                            .append(c.getInt(10) % 1000).append('\t').append(c.getInt(11)).append('\n');
                }
            } catch (Exception e) {
                android.util.Log.e("ClaudeMusic", "scan", e);
            }
            Core.library(out.toString());
            Core.pump();
            Core.main.post(this::redraw);
        });
    }

    private void loadArt(long album, long track) {
        if (worker.isShutdown()) return;
        worker.execute(() -> {
            Bitmap b = null;
            try {
                if (Build.VERSION.SDK_INT >= 29) {
                    Uri u = ContentUris.withAppendedId(MediaStore.Audio.Media.EXTERNAL_CONTENT_URI, track);
                    b = getContentResolver().loadThumbnail(u, new Size(320, 320), null);
                } else {
                    Uri u = ContentUris.withAppendedId(Uri.parse("content://media/external/audio/albumart"), album);
                    try (InputStream s = getContentResolver().openInputStream(u)) {
                        b = BitmapFactory.decodeStream(s);
                    }
                }
            } catch (Exception ignored) {
                // у трека нет обложки
            }
            int w = 0, h = 0;
            int[] px = new int[0];
            if (b != null) {
                int side = Math.min(b.getWidth(), b.getHeight());
                Bitmap square = Bitmap.createBitmap(b, (b.getWidth() - side) / 2, (b.getHeight() - side) / 2, side, side);
                if (side > 320) square = Bitmap.createScaledBitmap(square, 320, 320, true);
                if (square.getConfig() == Bitmap.Config.HARDWARE) square = square.copy(Bitmap.Config.ARGB_8888, false);
                w = square.getWidth();
                h = square.getHeight();
                px = new int[w * h];
                square.getPixels(px, 0, w, 0, 0, w, h);
            }
            final int fw = w, fh = h;
            final int[] data = px;
            gl.queueEvent(() -> {
                Core.art(album, fw, fh, data);
                gl.requestRender();
            });
        });
    }

    private void keyboard(boolean show) {
        InputMethodManager m = (InputMethodManager) getSystemService(INPUT_METHOD_SERVICE);
        if (show) {
            input.requestFocus();
            input.postDelayed(() -> m.showSoftInput(input, 0), 80);
        } else {
            m.hideSoftInputFromWindow(input.getWindowToken(), 0);
            input.clearFocus();
        }
    }

    void command(String[] f) {
        switch (f[0]) {
            case "art":
                loadArt(Long.parseLong(f[1]), Long.parseLong(f[2]));
                break;
            case "input_show": {
                boolean fresh = input.getVisibility() != View.VISIBLE;
                FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(Integer.parseInt(f[3]), Integer.parseInt(f[4]));
                p.leftMargin = Integer.parseInt(f[1]);
                p.topMargin = Integer.parseInt(f[2]);
                input.setLayoutParams(p);
                input.setBackgroundColor(Color.parseColor(f[5]));
                int text = Color.parseColor(f[6]);
                input.setTextColor(text);
                input.setHintTextColor((text & 0x00ffffff) | 0x77000000);
                String value = f.length > 7 ? f[7] : "";
                if (!input.getText().toString().equals(value)) {
                    setting = true;
                    input.setText(value);
                    input.setSelection(value.length());
                    setting = false;
                }
                input.setVisibility(View.VISIBLE);
                if (fresh && value.isEmpty()) keyboard(true);
                break;
            }
            case "input_hide":
                keyboard(false);
                input.setVisibility(View.GONE);
                break;
            case "ask": {
                EditText name = new EditText(this);
                name.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
                name.setText(f.length > 4 ? f[4] : "");
                name.setHint("Название");
                FrameLayout box = new FrameLayout(this);
                int pad = (int) (20 * getResources().getDisplayMetrics().density);
                box.setPadding(pad, 0, pad, 0);
                box.addView(name);
                AlertDialog d = new AlertDialog.Builder(this, android.R.style.Theme_Material_Dialog_Alert)
                        .setTitle(f[3]).setView(box)
                        .setPositiveButton("Сохранить", (x, y) ->
                                Core.send(f[1] + "\t" + f[2] + "\t" + clean(name.getText().toString())))
                        .setNegativeButton("Отмена", null).create();
                d.getWindow().setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE);
                d.show();
                name.requestFocus();
                break;
            }
            case "update_check":
                Updater.check();
                break;
            case "update_install":
                Updater.install(this, f[1]);
                break;
            case "vibrate":
                gl.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP);
                break;
            case "permission":
                ask();
                break;
            case "rescan":
                scan();
                break;
            case "exit":
                moveTaskToBack(true);
                break;
            default:
        }
    }

}
