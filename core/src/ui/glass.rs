//! «Жидкое стекло»: фон под панелью копируется из кадра, размывается по mip-уровням,
//! у кромки преломляется с лёгкой дисперсией и получает блик.
use egui::{Color32, Painter, Rect};
use egui_glow::glow::{self, HasContext};
use std::cell::RefCell;
use std::sync::Arc;

#[derive(Clone)]
struct Gpu {
    program: glow::Program,
    vao: glow::VertexArray,
    /// текстуры под снимки кадра, по одной на каждый размер, чтобы не выделять память заново
    textures: Vec<((i32, i32), glow::Texture)>,
}

pub struct Pane {
    pub rect: Rect,
    pub radius: f32,
    pub tint: Color32,
}

thread_local! {
    /// None — ещё не пробовали, Some(None) — шейдер не собрался.
    static GPU: RefCell<Option<Option<Gpu>>> = const { RefCell::new(None) };
}

/// Объекты принадлежат GL-контексту: после его пересоздания их надо собрать заново.
pub fn reset() {
    GPU.with(|g| *g.borrow_mut() = None);
}

#[cfg(target_os = "android")]
const HEADER: &str = "#version 300 es\nprecision highp float;\n";
#[cfg(not(target_os = "android"))]
const HEADER: &str = "#version 330\n";

const VERTEX: &str = "
void main() {
    vec2 p = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1));
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}";

const FRAGMENT: &str = "
uniform sampler2D back;
uniform vec4 grab;   // область копии: x, y, ширина, высота
uniform vec4 shape;  // центр и половины сторон
uniform vec4 tint;
uniform vec3 look;   // радиус, пикселей в точке, непрозрачность
out vec4 color;

vec3 blurred(vec2 at, float lod) {
    float r = exp2(lod) * 0.9;
    vec3 sum = textureLod(back, (at - grab.xy) / grab.zw, lod).rgb * 2.0;
    for (int i = 0; i < 8; i++) {
        float a = float(i) * 0.785398 + 0.4;
        vec2 o = vec2(cos(a), sin(a)) * r * ((i & 1) == 0 ? 1.0 : 1.8);
        sum += textureLod(back, (at + o - grab.xy) / grab.zw, lod).rgb;
    }
    return sum / 10.0;
}

float box(vec2 p) {
    vec2 q = abs(p) - shape.zw + look.x;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - look.x;
}

void main() {
    float k = look.y;
    vec2 p = gl_FragCoord.xy - shape.xy;
    float d = box(p);
    float cover = clamp(0.5 - d, 0.0, 1.0);
    if (cover <= 0.0) discard;
    vec2 n = normalize(vec2(box(p + vec2(1.0, 0.0)) - box(p - vec2(1.0, 0.0)),
                            box(p + vec2(0.0, 1.0)) - box(p - vec2(0.0, 1.0))) + 1e-5);
    float edge = clamp(1.0 + d / (18.0 * k), 0.0, 1.0);
    // линза: у кромки картинка стягивается изнутри
    vec2 bend = -n * edge * edge * edge * 22.0 * k;
    float lod = mix(log2(7.0 * k), log2(2.0 * k), edge * edge);
    vec3 c = vec3(blurred(gl_FragCoord.xy + bend * 1.18, lod).r,
                  blurred(gl_FragCoord.xy + bend, lod).g,
                  blurred(gl_FragCoord.xy + bend * 0.82, lod).b);
    float grey = dot(c, vec3(0.299, 0.587, 0.114));
    c = mix(vec3(grey), c, 1.45) * 1.06;
    c = mix(c, tint.rgb, tint.a);
    float light = abs(dot(n, normalize(vec2(-0.45, 0.9))));
    float rim = smoothstep(-1.8 * k, 0.0, d);
    c += rim * (0.07 + 0.42 * light * light);
    c += edge * edge * 0.05;
    c += 0.035 * smoothstep(-0.2, 1.0, p.y / shape.w);
    float a = cover * look.z;
    color = vec4(c * a, a);
}";

unsafe fn build(gl: &glow::Context) -> Option<Gpu> {
    let program = gl.create_program().ok()?;
    for (kind, body) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, FRAGMENT)] {
        let s = gl.create_shader(kind).ok()?;
        gl.shader_source(s, &format!("{HEADER}{body}"));
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            eprintln!("glass shader: {}", gl.get_shader_info_log(s));
            return None;
        }
        gl.attach_shader(program, s);
        gl.delete_shader(s);
    }
    gl.link_program(program);
    if !gl.get_program_link_status(program) {
        return None;
    }
    let vao = gl.create_vertex_array().ok()?;
    Some(Gpu { program, vao, textures: Vec::new() })
}

/// Привязывает текстуру нужного размера.
unsafe fn bind(gl: &glow::Context, g: &mut Gpu, size: (i32, i32)) -> Option<()> {
    if let Some((_, t)) = g.textures.iter().find(|t| t.0 == size) {
        gl.bind_texture(glow::TEXTURE_2D, Some(*t));
        return Some(());
    }
    if g.textures.len() >= 6 {
        gl.delete_texture(g.textures.remove(0).1);
    }
    let texture = gl.create_texture().ok()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(texture));
    for (name, value) in [
        (glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR),
        (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
        (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
        (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        // глубже пятого уровня размытие не заглядывает
        (glow::TEXTURE_MAX_LEVEL, 5),
    ] {
        gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
    }
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGB8 as i32, size.0, size.1, 0, glow::RGB, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
    g.textures.push((size, texture));
    Some(())
}

/// Стеклянные панели поверх всего, что уже нарисовано. Фон для них снимается один раз:
/// на мобильных GPU каждый такой снимок посреди кадра дорог.
pub fn paint(painter: &Painter, panes: Vec<Pane>, opacity: f32) {
    let Some(all) = panes.iter().map(|p| p.rect).reduce(|a, b| a.union(b)) else { return };
    if !painter.clip_rect().intersects(all) || opacity <= 0.0 {
        return;
    }
    let callback = egui_glow::CallbackFn::new(move |info, egui_painter| {
        let gl = egui_painter.gl();
        let view = info.viewport_in_pixels();
        let [sw, sh] = [info.screen_size_px[0] as i32, info.screen_size_px[1] as i32];
        let k = info.pixels_per_point;
        let margin = (30.0 * k) as i32;
        let x0 = (view.left_px - margin).max(0);
        let y0 = (view.from_bottom_px - margin).max(0);
        let x1 = (view.left_px + view.width_px + margin).min(sw);
        let y1 = (view.from_bottom_px + view.height_px + margin).min(sh);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        unsafe {
            GPU.with(|cell| {
                let mut cell = cell.borrow_mut();
                let Some(g) = cell.get_or_insert_with(|| build(gl)) else { return };
                gl.active_texture(glow::TEXTURE0);
                if bind(gl, g, (x1 - x0, y1 - y0)).is_none() {
                    return;
                }
                gl.copy_tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, x0, y0, x1 - x0, y1 - y0);
                gl.generate_mipmap(glow::TEXTURE_2D);
                gl.use_program(Some(g.program));
                gl.bind_vertex_array(Some(g.vao));
                let at = |n: &str| gl.get_uniform_location(g.program, n);
                gl.uniform_1_i32(at("back").as_ref(), 0);
                gl.uniform_4_f32(at("grab").as_ref(), x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32);
                let (shape, tint, look) = (at("shape"), at("tint"), at("look"));
                for p in &panes {
                    let left = (p.rect.left() * k).round() as i32;
                    let bottom = sh - (p.rect.bottom() * k).round() as i32;
                    let w = (p.rect.width() * k).round() as i32;
                    let h = (p.rect.height() * k).round() as i32;
                    gl.viewport(left, bottom, w, h);
                    let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
                    gl.uniform_4_f32(shape.as_ref(), left as f32 + hw, bottom as f32 + hh, hw, hh);
                    let [r, gr, b, a] = p.tint.to_srgba_unmultiplied().map(|v| v as f32 / 255.0);
                    gl.uniform_4_f32(tint.as_ref(), r, gr, b, a);
                    gl.uniform_3_f32(look.as_ref(), (p.radius * k).min(hw).min(hh), k, opacity);
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                }
                gl.bind_vertex_array(None);
            });
        }
    });
    painter.add(egui::PaintCallback { rect: all, callback: Arc::new(callback) });
}
