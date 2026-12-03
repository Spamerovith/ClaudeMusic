//! Прокрутка с инерцией: бросок продолжает движение, повторные броски разгоняют список,
//! у краёв он мягко пружинит, а касание на лету только останавливает.
use crate::app::App;
use egui::scroll_area::{ScrollAreaOutput, ScrollBarVisibility};
use egui::{Event, Id, PointerButton, Pos2, Rect, ScrollArea, Ui, UiBuilder};

/// Постоянная затухания скорости, секунды: чем больше, тем дольше катится.
const GLIDE: f32 = 0.55;
const SPRING: f32 = 14.0;
const MAX_SPEED: f32 = 9000.0;

#[derive(Clone)]
struct Touch {
    origin: Pos2,
    last: f32,
    /// 0 направление не ясно, 1 прокрутка, 2 горизонтальный жест
    axis: u8,
    samples: Vec<(f64, f32)>,
}

#[derive(Clone, Default)]
struct Kin {
    pos: f32,
    speed: f32,
    max: f32,
    /// скорость, пойманная пальцем на лету
    carry: f32,
    touch: Option<Touch>,
}

pub struct Setup {
    /// ниже этой линии касания принадлежат панелям, а не списку
    pub limit: f32,
    /// переставить список в эту позицию
    pub set: Option<f32>,
    /// область, где работает свой жест (ползунок быстрой прокрутки)
    pub exclude: Option<Rect>,
}

pub fn list<R>(
    app: &mut App,
    ui: &mut Ui,
    salt: &str,
    setup: Setup,
    show: impl FnOnce(&mut App, &mut Ui, ScrollArea) -> ScrollAreaOutput<R>,
) -> ScrollAreaOutput<R> {
    let id: Id = ui.id().with(("kinetic", salt));
    let view = ui.available_rect_before_wrap();
    let mut k: Kin = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let (events, now, dt) = ui.input(|i| (i.events.clone(), i.time, i.stable_dt.clamp(0.001, 0.05)));
    if let Some(y) = setup.set {
        k.pos = y;
        k.speed = 0.0;
        k.touch = None;
    }
    for e in events {
        match e {
            Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. } => {
                let mine = view.contains(pos)
                    && pos.y < setup.limit
                    && !setup.exclude.is_some_and(|r| r.contains(pos))
                    && ui.ctx().layer_id_at(pos).is_none_or(|l| l == ui.layer_id());
                if mine {
                    app.caught = k.speed.abs() > 80.0;
                    k.carry = k.speed;
                    k.speed = 0.0;
                    k.touch = Some(Touch { origin: pos, last: pos.y, axis: 0, samples: vec![(now, pos.y)] });
                }
            }
            Event::PointerMoved(pos) => {
                if let Some(t) = &mut k.touch {
                    if t.axis == 0 {
                        let d = pos - t.origin;
                        if d.length() > 7.0 {
                            t.axis = if d.y.abs() >= d.x.abs() { 1 } else { 2 };
                        }
                    }
                    if t.axis == 1 {
                        let mut step = t.last - pos.y;
                        // за краем тянется с сопротивлением
                        if (k.pos < 0.0 && step < 0.0) || (k.pos > k.max && step > 0.0) {
                            step *= 0.4;
                        }
                        k.pos += step;
                        t.last = pos.y;
                        t.samples.push((now, pos.y));
                        t.samples.retain(|s| now - s.0 <= 0.1);
                    }
                }
            }
            Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, .. } => {
                if let Some(mut t) = k.touch.take() {
                    t.samples.retain(|s| now - s.0 <= 0.1);
                    if let (1, Some(first)) = (t.axis, t.samples.first()) {
                        let mut v = (first.1 - pos.y) / ((now - first.0) as f32).max(0.016);
                        // бросок вдогонку добавляет к прежней скорости
                        if v.abs() > 250.0 && v * k.carry > 0.0 {
                            v += k.carry * 0.8;
                        }
                        k.speed = v.clamp(-MAX_SPEED, MAX_SPEED);
                    }
                }
            }
            Event::PointerGone => k.touch = None,
            _ => {}
        }
    }
    if k.touch.is_none() {
        let bound = k.pos.clamp(0.0, k.max);
        let over = k.pos - bound;
        if over != 0.0 {
            let c = k.speed + SPRING * over;
            let decay = (-SPRING * dt).exp();
            let next = (over + c * dt) * decay;
            k.speed = (k.speed - SPRING * c * dt) * decay;
            k.pos = bound + next;
            if next.abs() < 0.5 && k.speed.abs() < 12.0 {
                k.pos = bound;
                k.speed = 0.0;
            }
            ui.ctx().request_repaint();
        } else if k.speed != 0.0 {
            k.pos += k.speed * dt;
            k.speed *= (-dt / GLIDE).exp();
            if k.speed.abs() < 14.0 {
                k.speed = 0.0;
            }
            ui.ctx().request_repaint();
        }
    }

    let shown = k.pos.clamp(0.0, k.max);
    let over = k.pos - shown;
    let area = ScrollArea::vertical()
        .id_salt(salt)
        .auto_shrink(false)
        .drag_to_scroll(false)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .vertical_scroll_offset(shown);
    let mut child = ui.new_child(UiBuilder::new().id_salt(("kinetic", salt)).max_rect(view.translate(egui::vec2(0.0, -over))));
    child.set_clip_rect(view.intersect(ui.clip_rect()));
    let out = show(app, &mut child, area);
    k.max = (out.content_size.y - out.inner_rect.height()).max(0.0);
    // колёсико мыши или укоротившийся список
    if k.touch.is_none() && (out.state.offset.y - shown).abs() > 1.0 {
        k.pos = out.state.offset.y;
        k.speed = 0.0;
    }
    app.scrolled = k.pos;
    ui.data_mut(|d| d.insert_temp(id, k));
    out
}
