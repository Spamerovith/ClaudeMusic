//! JNI-мост: Java передаёт события и касания, забирает команды и просит кадр.
use crate::app::App;
use crate::model::Track;
use egui_glow::glow;
use jni::objects::{JClass, JIntArray, JString};
use jni::sys::{jfloat, jint, jlong, jstring};
use jni::JNIEnv;
use std::cell::RefCell;
use std::ffi::{c_char, c_void, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex};
use std::time::Instant;

struct Core {
    app: App,
    ctx: egui::Context,
    input: Vec<egui::Event>,
    start: Instant,
    down: bool,
    /// время прошлого кадра и ждали ли мы следующий сразу за ним
    time: f64,
    continuous: bool,
}

static CORE: Mutex<Option<Core>> = Mutex::new(None);

thread_local! {
    static PAINTER: RefCell<Option<egui_glow::Painter>> = const { RefCell::new(None) };
}

#[link(name = "EGL")]
extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> *const c_void;
}
#[link(name = "dl")]
extern "C" {
    fn dlopen(file: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *const c_void;
}

/// Паника не должна пересекать границу JNI.
fn with<R: Default>(f: impl FnOnce(&mut Core) -> R) -> R {
    let mut guard = CORE.lock().unwrap_or_else(|e| e.into_inner());
    match guard.as_mut() {
        Some(core) => catch_unwind(AssertUnwindSafe(|| f(core))).unwrap_or_default(),
        None => R::default(),
    }
}

fn string(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(|s| s.into()).unwrap_or_default()
}

#[no_mangle]
pub extern "system" fn Java_com_claudemusic_player_Core_init(mut env: JNIEnv, _: JClass, dir: JString) {
    let dir = string(&mut env, &dir);
    let mut guard = CORE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(Core { app: App::new(dir.into()), ctx: egui::Context::default(), input: vec![], start: Instant::now(), down: false, time: 0.0, continuous: false });
    }
}

#[no_mangle]
pub extern "system" fn Java_com_claudemusic_player_Core_event(mut env: JNIEnv, _: JClass, line: JString) {
    let line = string(&mut env, &line);
    with(|c| {
        c.app.event(&line);
        c.ctx.request_repaint();
    });
}

#[no_mangle]
pub extern "system" fn Java_com_claudemusic_player_Core_library(mut env: JNIEnv, _: JClass, data: JString) {
    let data = string(&mut env, &data);
    let tracks: Vec<Track> = data.lines().filter_map(Track::parse).collect();
    with(|c| c.app.set_library(tracks));
}

#[no_mangle]
pub extern "system" fn Java_com_claudemusic_player_Core_art(env: JNIEnv, _: JClass, album: jlong, w: jint, h: jint, pixels: JIntArray) {
    let len = env.get_array_length(&pixels).unwrap_or(0).max(0) as usize;
    let mut data = vec![0i32; len];
    if env.get_int_array_region(&pixels, 0, &mut data).is_err() {
        data.clear();
    }
    with(|c| {
        let ctx = c.ctx.clone();
        c.app.art_loaded(&ctx, album, w.max(0) as usize, h.max(0) as usize, &data);
    });
}

/// action: 0 нажатие, 1 движение, 2 отпускание, 3 отмена. Координаты в пикселях.
#[no_mangle]
pub extern "system" fn Java_com_claudemusic_player_Core_touch(_: JNIEnv, _: JClass, action: jint, x: jfloat, y: jfloat) {
    with(|c| {
        let k = c.ctx.pixels_per_point();
        let pos = egui::pos2(x / k, y / k);
        let phase = match action {
            0 => egui::TouchPhase::Start,
            1 => egui::TouchPhase::Move,
            2 => egui::TouchPhase::End,
            _ => egui::TouchPhase::Cancel,
        };
        c.input.push(egui::Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase, pos, force: None });
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        match action {
            0 => {
                c.down = true;
                c.input.push(egui::Event::PointerMoved(pos));
                c.input.push(button(true));
            }
            1 => c.input.push(egui::Event::PointerMoved(pos)),
            2 => {
                c.down = false;
                c.input.push(button(false));
                c.input.push(egui::Event::PointerGone);
            }
            _ => {
                c.down = false;
                c.input.push(egui::Event::PointerGone);
            }
        }
    });
}

#[no_mangle]
pub extern "system" fn Java_com_claudemusic_player_Core_surfaceCreated(_: JNIEnv, _: JClass) {
    let gl = unsafe {
        let lib = dlopen(c"libGLESv3.so".as_ptr(), 2);
        glow::Context::from_loader_function(|name| {
            let name = CString::new(name).unwrap_or_default();
            let mut p = if lib.is_null() { std::ptr::null() } else { dlsym(lib, name.as_ptr()) };
            if p.is_null() {
                p = eglGetProcAddress(name.as_ptr());
            }
            p
        })
    };
    let painter = egui_glow::Painter::new(Arc::new(gl), "", None, false).ok();
    PAINTER.with(|p| *p.borrow_mut() = painter);
    crate::ui::glass::reset();
    // Новому GL-контексту нужен новый egui, чтобы заново загрузить шрифты и обложки.
    with(|c| {
        c.app.art.clear();
        c.app.input_rect = None;
        c.ctx = egui::Context::default();
    });
}

/// Рисует кадр и возвращает, через сколько миллисекунд нужен следующий.
#[no_mangle]
pub extern "system" fn Java_com_claudemusic_player_Core_render(_: JNIEnv, _: JClass, w: jint, h: jint, density: jfloat) -> jlong {
    PAINTER.with(|painter| {
        let mut painter = painter.borrow_mut();
        let Some(painter) = painter.as_mut() else { return -1 };
        let side = painter.max_texture_side();
        let frame = with(|c| {
            let real = c.start.elapsed().as_secs_f64();
            c.time = crate::app::frame_time(c.time, real, 1.0 / c.app.rate as f64, c.continuous);
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32) / density)),
                time: Some(c.time),
                events: std::mem::take(&mut c.input),
                max_texture_side: Some(side),
                focused: true,
                ..Default::default()
            };
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(density);
            let ctx = c.ctx.clone();
            let out = ctx.run(raw, |ctx| crate::ui::draw(&mut c.app, ctx));
            let mut delay = out.viewport_output.get(&egui::ViewportId::ROOT).map_or(u128::MAX, |v| v.repaint_delay.as_millis());
            if c.down {
                delay = 0; // удержание пальца: ждём долгое нажатие
            }
            c.continuous = delay == 0;
            let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
            let bg = crate::ui::theme(&c.app).bg;
            Some((prims, out.textures_delta, out.pixels_per_point, bg, delay.min(100_000) as i64))
        });
        let Some((prims, textures, ppp, bg, delay)) = frame else { return -1 };
        let size = [w as u32, h as u32];
        painter.clear(size, egui::Rgba::from(bg).to_array());
        painter.paint_and_update_textures(size, ppp, &prims, &textures);
        delay
    })
}

#[no_mangle]
pub extern "system" fn Java_com_claudemusic_player_Core_drain(env: JNIEnv, _: JClass) -> jstring {
    let all = with(|c| std::mem::take(&mut c.app.cmds).join("\n"));
    env.new_string(all).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}
