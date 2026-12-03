//! Тема, значки и общие виджеты. Всё рисуется вручную.
pub mod glass;
mod kinetic;
mod overlays;
mod screens;
#[cfg(test)]
mod tests;

use crate::app::{App, Art};
use egui::epaint::{Mesh, PathStroke, RectShape};
use egui::{pos2, vec2, Align2, Color32, FontId, Id, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, UiBuilder};

pub const ACCENTS: [(u8, u8, u8); 6] = [(157, 134, 255), (255, 122, 107), (72, 214, 170), (88, 170, 255), (255, 190, 74), (255, 112, 173)];

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: Color32,
    pub card: Color32,
    pub high: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub glass: bool,
}

pub fn theme(app: &App) -> Theme {
    let (r, g, b) = ACCENTS[app.store.accent % ACCENTS.len()];
    let mut accent = Color32::from_rgb(r, g, b);
    if app.store.art_accent {
        if let Some(Art::Ready(_, c)) = app.current().and_then(|t| app.art.get(&t.album_id)) {
            accent = *c;
        }
    }
    let (bg, card, high) = if app.store.black {
        (Color32::BLACK, Color32::from_rgb(16, 16, 19), Color32::from_rgb(30, 30, 36))
    } else {
        (Color32::from_rgb(14, 15, 21), Color32::from_rgb(25, 27, 37), Color32::from_rgb(38, 41, 55))
    };
    Theme { bg, card, high, text: Color32::from_rgb(242, 243, 248), dim: Color32::from_rgb(145, 151, 171), accent, glass: app.store.glass }
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Пружина без колебаний: мягкий разгон и мягкая остановка, скорость сохраняется при смене цели.
pub fn smooth(ctx: &egui::Context, id: Id, target: f32, start: f32, snap: bool) -> f32 {
    const STIFF: f32 = 15.0;
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let (mut v, mut speed): (f32, f32) = ctx.data(|d| d.get_temp(id)).unwrap_or((start, 0.0));
    if snap {
        // за пальцем следуем точно, но запоминаем скорость для броска
        speed = ((target - v) / dt).clamp(-4000.0, 4000.0) * 0.5;
        v = target;
    } else {
        let d = v - target;
        let c = speed + STIFF * d;
        let e = (-STIFF * dt).exp();
        v = target + (d + c * dt) * e;
        speed = (speed - STIFF * c * dt) * e;
        let eps = 0.002 * target.abs().max(1.0);
        if (v - target).abs() < eps && speed.abs() < eps * 8.0 {
            v = target;
            speed = 0.0;
        } else {
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, (v, speed)));
    v
}

/// Поставить пружину в заданную точку.
pub fn jump(ctx: &egui::Context, id: Id, value: f32) {
    ctx.data_mut(|d| d.insert_temp(id, (value, 0.0f32)));
}

pub fn label(p: &Painter, pos: Pos2, anchor: Align2, width: f32, text: &str, size: f32, color: Color32) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(size), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(8.0));
    let g = p.layout_job(job);
    let r = anchor.anchor_size(pos, g.size());
    p.galley(r.min, g, color);
    r
}

/// Вложенная область. Имя, а не координаты, задаёт идентификатор: иначе во время анимации
/// списки считались бы новыми на каждом кадре и после неё прыгали на старую позицию.
pub fn area<R>(ui: &mut Ui, name: &str, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(name));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    add(&mut child)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play, Pause, Next, Prev, Shuffle, Repeat, Heart, HeartFull, Search, Close, Back, Down, More, Sort, Filter, Settings,
    Note, Disc, Person, List, Plus, Queue, Moon, Check, Right,
}

pub fn icon(p: &Painter, kind: Icon, c: Pos2, size: f32, color: Color32) {
    let u = size / 24.0;
    let at = |x: f32, y: f32| pos2(c.x + (x - 12.0) * u, c.y + (y - 12.0) * u);
    let w = Stroke::new(2.0 * u, color);
    let line = |pts: &[(f32, f32)]| {
        let v: Vec<Pos2> = pts.iter().map(|q| at(q.0, q.1)).collect();
        for e in [v[0], v[v.len() - 1]] {
            p.circle_filled(e, u, color);
        }
        p.add(Shape::line(v, w));
    };
    let poly = |pts: &[(f32, f32)]| {
        p.add(Shape::convex_polygon(pts.iter().map(|q| at(q.0, q.1)).collect(), color, Stroke::NONE));
    };
    let dot = |x: f32, y: f32, r: f32| {
        p.circle_filled(at(x, y), r * u, color);
    };
    let ring = |x: f32, y: f32, r: f32| {
        p.circle_stroke(at(x, y), r * u, w);
    };
    let bar = |x: f32, y: f32, bw: f32, h: f32| {
        p.rect_filled(Rect::from_min_max(at(x, y), at(x + bw, y + h)), 1.5 * u, color);
    };
    use Icon::*;
    match kind {
        Play => poly(&[(8.0, 5.0), (19.5, 12.0), (8.0, 19.0)]),
        Pause => {
            bar(6.5, 5.0, 4.0, 14.0);
            bar(13.5, 5.0, 4.0, 14.0);
        }
        Next => {
            poly(&[(5.0, 6.0), (15.0, 12.0), (5.0, 18.0)]);
            bar(16.0, 6.0, 3.0, 12.0);
        }
        Prev => {
            poly(&[(19.0, 6.0), (19.0, 18.0), (9.0, 12.0)]);
            bar(5.0, 6.0, 3.0, 12.0);
        }
        Shuffle => {
            line(&[(3.0, 7.0), (7.0, 7.0), (15.0, 17.0), (20.0, 17.0)]);
            line(&[(3.0, 17.0), (7.0, 17.0), (15.0, 7.0), (20.0, 7.0)]);
            line(&[(17.5, 4.5), (20.0, 7.0), (17.5, 9.5)]);
            line(&[(17.5, 14.5), (20.0, 17.0), (17.5, 19.5)]);
        }
        Repeat => {
            line(&[(4.0, 12.0), (4.0, 9.0), (6.0, 7.0), (19.0, 7.0)]);
            line(&[(20.0, 12.0), (20.0, 15.0), (18.0, 17.0), (5.0, 17.0)]);
            line(&[(16.5, 4.0), (19.5, 7.0), (16.5, 10.0)]);
            line(&[(7.5, 14.0), (4.5, 17.0), (7.5, 20.0)]);
        }
        Heart | HeartFull => {
            // две дуги сверху и острый низ
            let arc = |cx: f32, from: f32, to: f32| {
                (0..=12).map(move |i| {
                    let a = (from + (to - from) * i as f32 / 12.0).to_radians();
                    (cx + 4.8 * a.cos(), 9.2 + 4.8 * a.sin())
                })
            };
            let pts: Vec<Pos2> = std::iter::once((12.0, 20.2))
                .chain(arc(7.8, 135.0, 331.0))
                .chain(arc(16.2, 209.0, 405.0).skip(1))
                .map(|q| at(q.0, q.1))
                .collect();
            if kind == HeartFull {
                let n = pts.len() as u32;
                let mut m = Mesh::default();
                m.colored_vertex(at(12.0, 12.0), color);
                for q in &pts {
                    m.colored_vertex(*q, color);
                }
                for i in 0..n {
                    m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
                }
                p.add(m);
                p.add(Shape::closed_line(pts, PathStroke::new(u, color)));
            } else {
                p.add(Shape::closed_line(pts, PathStroke::new(1.8 * u, color)));
            }
        }
        Search => {
            ring(10.5, 10.5, 6.0);
            line(&[(15.0, 15.0), (20.0, 20.0)]);
        }
        Close => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Back => {
            line(&[(20.0, 12.0), (5.0, 12.0)]);
            line(&[(11.0, 6.0), (5.0, 12.0), (11.0, 18.0)]);
        }
        Down => line(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]),
        Right => line(&[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)]),
        More => {
            dot(12.0, 5.5, 1.9);
            dot(12.0, 12.0, 1.9);
            dot(12.0, 18.5, 1.9);
        }
        Sort => {
            line(&[(4.0, 7.0), (20.0, 7.0)]);
            line(&[(4.0, 12.0), (15.0, 12.0)]);
            line(&[(4.0, 17.0), (10.0, 17.0)]);
        }
        Filter => {
            line(&[(4.0, 6.0), (20.0, 6.0), (14.0, 13.0), (14.0, 19.0), (10.0, 17.0), (10.0, 13.0), (4.0, 6.0)]);
        }
        Settings => {
            for (y, x) in [(6.0, 15.0), (12.0, 8.0), (18.0, 13.0)] {
                line(&[(4.0, y), (20.0, y)]);
                dot(x, y, 2.8);
            }
        }
        Note => {
            dot(8.0, 17.5, 3.4);
            line(&[(10.5, 17.0), (10.5, 5.0), (18.5, 3.5), (18.5, 7.0), (10.5, 8.5)]);
        }
        Disc => {
            ring(12.0, 12.0, 8.5);
            dot(12.0, 12.0, 2.5);
        }
        Person => {
            ring(12.0, 8.0, 4.0);
            line(&[(4.5, 20.0), (6.5, 16.0), (10.0, 15.0), (14.0, 15.0), (17.5, 16.0), (19.5, 20.0)]);
        }
        List => {
            for y in [6.0, 12.0, 18.0] {
                dot(5.0, y, 1.5);
                line(&[(9.5, y), (20.0, y)]);
            }
        }
        Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Queue => {
            line(&[(4.0, 6.0), (20.0, 6.0)]);
            line(&[(4.0, 11.0), (20.0, 11.0)]);
            line(&[(4.0, 16.0), (11.0, 16.0)]);
            poly(&[(15.0, 14.0), (21.0, 17.5), (15.0, 21.0)]);
        }
        Moon => {
            let mut v: Vec<(f32, f32)> = (0..=18).map(|i| {
                let a = (40.0 + i as f32 * 280.0 / 18.0).to_radians();
                (12.0 + 8.0 * a.cos(), 12.0 - 8.0 * a.sin())
            }).collect();
            v.extend([(13.0, 14.5), (11.0, 10.0), (18.13, 6.86)]);
            line(&v);
        }
        Check => line(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)]),
    }
}

/// Круглая кнопка-значок с отзывом на касание.
pub fn button(ui: &mut Ui, center: Pos2, hit: f32, kind: Icon, size: f32, color: Color32, salt: impl std::hash::Hash) -> Response {
    let rect = Rect::from_center_size(center, vec2(hit, hit));
    let id = ui.id().with(salt);
    let r = ui.interact(rect, id, Sense::click());
    let t = ui.ctx().animate_bool_with_time(id, r.is_pointer_button_down_on(), 0.12);
    if t > 0.0 {
        ui.painter().circle_filled(center, hit * 0.5, alpha(Color32::WHITE, 0.10 * t));
    }
    icon(ui.painter(), kind, center, size * (1.0 - 0.14 * t), color);
    r
}

/// Скруглённая «таблетка» с текстом (и значком).
pub fn pill(ui: &mut Ui, th: &Theme, text: &str, ic: Option<Icon>, on: bool) -> Response {
    let fg = if on { th.bg } else { th.text };
    let g = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(14.0), fg);
    let extra = if ic.is_some() { 22.0 } else { 0.0 };
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 28.0 + extra, 36.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(r.id, on, 0.15);
    let mut fill = mix(th.high, th.accent, t);
    if r.is_pointer_button_down_on() {
        fill = mix(fill, Color32::WHITE, 0.12);
    }
    ui.painter().rect_filled(rect, 18.0, fill);
    if let Some(k) = ic {
        icon(ui.painter(), k, pos2(rect.left() + 21.0, rect.center().y), 17.0, fg);
    }
    ui.painter().galley(pos2(rect.left() + 14.0 + extra, rect.center().y - g.size().y / 2.0), g, fg);
    r
}

fn gradient_for(seed: i64) -> (Color32, Color32) {
    let h = (crate::app::random(seed as u64) % 360) as f32 / 360.0;
    let c = |h: f32, s: f32, v: f32| Color32::from(egui::ecolor::Hsva::new(h.fract(), s, v, 1.0));
    (c(h, 0.55, 0.55), c(h + 0.12, 0.75, 0.18))
}

/// Плавающая панель: стеклянная или, если эффект выключен, обычная.
pub fn panel(p: &Painter, th: &Theme, rect: Rect, radius: f32, base: Color32, strength: f32, opacity: f32) {
    if th.glass {
        glass::paint(p, vec![glass::Pane { rect, radius, tint: alpha(base, strength) }], opacity);
    } else {
        p.rect_filled(rect, radius, alpha(base, opacity));
    }
}

pub fn gradient(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    for (q, c) in [(r.left_top(), top), (r.right_top(), top), (r.right_bottom(), bottom), (r.left_bottom(), bottom)] {
        m.colored_vertex(q, c);
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(m);
}

/// Обложка альбома; пока её нет — цветной градиент с нотой.
pub fn cover(app: &mut App, p: &Painter, rect: Rect, radius: f32, album: i64, track: i64) {
    if !p.clip_rect().intersects(rect) {
        return;
    }
    app.art_clock += 1;
    app.art_seen.insert(album, app.art_clock);
    if !app.art.contains_key(&album) {
        app.art.insert(album, Art::Requested);
        app.cmd(format!("art\t{album}\t{track}"));
    }
    if let Some(Art::Ready(tex, _)) = app.art.get(&album) {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.add(RectShape::filled(rect, radius, Color32::WHITE).with_texture(tex.id(), uv));
    } else {
        let (a, b) = gradient_for(album);
        p.rect_filled(rect, radius, mix(a, b, 0.4));
        icon(p, Icon::Note, rect.center(), rect.width() * 0.46, alpha(Color32::WHITE, 0.75));
    }
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    ctx.style_mut(|s| {
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = vec2(8.0, 0.0);
    });
    app.offer_update();
    let th = theme(app);
    egui::CentralPanel::default().frame(egui::Frame::new().fill(th.bg)).show(ctx, |ui| screens::root(app, ui, &th));
    overlays::now_playing(app, ctx, &th);
    overlays::sheet(app, ctx, &th);
    overlays::toast(app, ctx, &th);
    screens::sync_input(app, ctx, &th);
    if app.playing {
        // индикатор в списке и ползунок
        ctx.request_repaint_after(std::time::Duration::from_millis(if app.now_open { 100 } else { 120 }));
    }
}
