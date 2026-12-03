//! Экран «Сейчас играет», нижние панели и всплывающие подсказки.
use super::screens::{equalizer, ROW};
use super::kinetic::{self, Setup};
use super::*;
use crate::app::{Page, Sheet};
use crate::model::{time, Filter, Sort};
use egui::scroll_area::ScrollBarVisibility;
use egui::{Order, ScrollArea};

fn layer(ctx: &egui::Context, id: &str, order: Order, add: impl FnOnce(&mut Ui, Rect)) {
    let screen = ctx.screen_rect();
    egui::Area::new(Id::new(id)).order(order).fixed_pos(screen.min).constrain(false).fade_in(false).show(ctx, |ui| {
        ui.set_clip_rect(screen);
        ui.expand_to_include_rect(screen);
        add(ui, screen);
    });
}

pub fn now_playing(app: &mut App, ctx: &egui::Context, th: &Theme) {
    if app.current().is_none() {
        app.now_open = false;
        app.queue_open = false;
    }
    let h = ctx.screen_rect().height();
    let key = Id::new("np_y");
    let drag_key = Id::new("np_drag");
    let drag: f32 = ctx.data(|d| d.get_temp(drag_key)).unwrap_or(0.0);
    let held = if app.sheet.is_none() && !app.queue_open { app.back_progress } else { 0.0 };
    let target = if app.now_open { drag.max(0.0) + held * h * 0.16 } else { h };
    let y = smooth(ctx, key, target, h, drag > 0.0);
    app.player_moving = y > 0.5;
    if y >= h - 1.0 || app.current().is_none() {
        return;
    }
    layer(ctx, "now", Order::Middle, |ui, screen| {
        let r = screen.translate(vec2(0.0, y));
        // Перехватывает касания и тянется вниз для закрытия.
        let back = ui.interact(r, Id::new("np_back"), Sense::click_and_drag());
        let mut d = drag;
        if back.dragged() {
            d += back.drag_delta().y;
        }
        if back.drag_stopped() {
            if d > 110.0 {
                app.now_open = false;
                app.queue_open = false;
            }
            d = 0.0;
            ctx.request_repaint();
        }
        ctx.data_mut(|x| x.insert_temp(drag_key, d));
        let p = ui.painter().clone();
        p.rect_filled(r, 0.0, th.bg);
        gradient(&p, r.with_max_y(r.top() + r.height() * 0.7), mix(th.bg, th.accent, 0.34), th.bg);
        let inner = Rect::from_min_max(pos2(r.left(), r.top() + app.insets.top), pos2(r.right(), r.bottom() - app.insets.bottom));
        player(app, ui, th, inner);
    });
}

fn player(app: &mut App, ui: &mut Ui, th: &Theme, r: Rect) {
    let Some(t) = app.current().cloned() else { return };
    let top = r.top() + 30.0;
    if button(ui, pos2(r.left() + 32.0, top), 46.0, Icon::Down, 28.0, th.text, "np_down").clicked() {
        app.back();
    }
    if button(ui, pos2(r.right() - 30.0, top), 46.0, Icon::More, 22.0, th.text, "np_more").clicked() {
        app.sheet = Some(Sheet::Menu(t.id));
    }
    let head = if app.queue_open { format!("Очередь · {}", app.store.queue.len()) } else { t.album.clone() };
    label(ui.painter(), pos2(r.center().x, top), Align2::CENTER_CENTER, r.width() - 130.0, &head, 14.0, th.dim);

    // Нижняя часть фиксированной высоты, обложка занимает остальное.
    let actions_y = r.bottom() - 36.0;
    let controls_y = actions_y - 78.0;
    let seek_y = controls_y - 74.0;
    let title_y = seek_y - 58.0;
    let middle = Rect::from_min_max(pos2(r.left(), top + 28.0), pos2(r.right(), title_y - 38.0));

    let held = if app.sheet.is_none() { app.back_progress * 0.5 } else { 0.0 };
    let q = smooth(ui.ctx(), Id::new("queue_t"), if app.queue_open { 1.0 - held } else { 0.0 }, 0.0, false).clamp(0.0, 1.0);
    if q > 0.005 {
        area(ui, "queue", middle, |ui| {
            ui.multiply_opacity(q);
            let moved = middle.translate(vec2(0.0, (1.0 - q) * 90.0));
            area(ui, "moved", moved, |ui| {
                ui.set_clip_rect(middle);
                queue(app, ui, th);
            });
        });
    }
    if !app.queue_open && q < 0.995 {
        let before = ui.opacity();
        ui.multiply_opacity(1.0 - q);
        let side = (r.width() - 56.0).min(middle.height() - 12.0).max(80.0);
        let sid = Id::new("np_swipe");
        let resp = ui.interact(Rect::from_center_size(middle.center(), vec2(side, side)), sid, Sense::drag());
        let mut dx: egui::Vec2 = ui.data(|x| x.get_temp(sid)).unwrap_or_default();
        if resp.dragged() {
            dx += resp.drag_delta();
        }
        let mut snap = resp.dragged();
        let mut enter = None;
        if resp.drag_stopped() {
            if dx.y > 90.0 && dx.y > dx.x.abs() {
                app.now_open = false;
            } else if dx.x < -70.0 {
                app.next(false);
                enter = Some(r.width() * 0.8);
            } else if dx.x > 70.0 {
                app.prev();
                enter = Some(-r.width() * 0.8);
            }
            dx = Default::default();
            snap = false;
        }
        ui.data_mut(|x| x.insert_temp(sid, dx));
        if let Some(e) = enter {
            jump(ui.ctx(), sid.with("x"), e);
        }
        let x = smooth(ui.ctx(), sid.with("x"), if resp.dragged() { dx.x } else { 0.0 }, 0.0, snap);
        let grow = smooth(ui.ctx(), sid.with("s"), if app.playing { 1.0 } else { 0.86 }, 0.86, false);
        let a = Rect::from_center_size(middle.center() + vec2(x, 0.0), vec2(side, side) * grow);
        for i in 1..=5 {
            ui.painter().rect_filled(a.expand(i as f32 * 3.0).translate(vec2(0.0, 8.0)), 26.0 + i as f32 * 3.0, alpha(Color32::BLACK, 0.06));
        }
        let t = app.current().cloned().unwrap_or(t.clone());
        cover(app, ui.painter(), a.shrink(q * side * 0.12), 26.0, t.album_id, t.id);
        ui.set_opacity(before);
    }

    let Some(t) = app.current().cloned() else { return };
    let w = r.width() - 104.0;
    label(ui.painter(), pos2(r.left() + 28.0, title_y - 10.0), Align2::LEFT_CENTER, w, &t.title, 23.0, th.text);
    let who = label(ui.painter(), pos2(r.left() + 28.0, title_y + 19.0), Align2::LEFT_CENTER, w, &t.artist, 16.0, th.dim);
    if ui.interact(who.expand(8.0), Id::new("np_artist"), Sense::click()).clicked() {
        goto_artist(app, t.id);
    }
    let fav = app.store.is_fav(t.id);
    let (ic, c) = if fav { (Icon::HeartFull, th.accent) } else { (Icon::Heart, th.text) };
    let beat = smooth(ui.ctx(), Id::new(("beat", t.id)), if fav { 30.0 } else { 27.0 }, if fav { 30.0 } else { 27.0 }, false);
    if button(ui, pos2(r.right() - 38.0, title_y), 52.0, ic, beat, c, "np_fav").clicked() {
        app.favorite(t.id);
    }

    // Ползунок
    let bar = Rect::from_min_max(pos2(r.left() + 28.0, seek_y - 3.0), pos2(r.right() - 28.0, seek_y + 3.0));
    let resp = ui.interact(bar.expand2(vec2(10.0, 18.0)), Id::new("seek"), Sense::click_and_drag());
    let dur = app.duration().max(1);
    if let Some(p) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.is_pointer_button_down_on() {
            app.seek_preview = Some(((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
        }
    }
    if resp.drag_stopped() || resp.clicked() {
        let at = app.seek_preview.take().or_else(|| resp.interact_pointer_pos().map(|p| ((p.x - bar.left()) / bar.width()).clamp(0.0, 1.0)));
        if let Some(v) = at {
            app.seek((v as f64 * dur as f64) as i64);
        }
    }
    let v = app.seek_preview.unwrap_or(app.position() as f32 / dur as f32).clamp(0.0, 1.0);
    let k = ui.ctx().animate_bool_with_time(Id::new("seekgrow"), app.seek_preview.is_some(), 0.12);
    let b = bar.expand2(vec2(0.0, k * 1.5));
    ui.painter().rect_filled(b, 4.0, alpha(Color32::WHITE, 0.16));
    ui.painter().rect_filled(b.with_max_x(b.left() + b.width() * v), 4.0, th.accent);
    ui.painter().circle_filled(pos2(b.left() + b.width() * v, seek_y), 7.0 + 4.0 * k, Color32::WHITE);
    label(ui.painter(), pos2(bar.left(), seek_y + 22.0), Align2::LEFT_CENTER, 80.0, &time((v as f64 * dur as f64) as i64), 12.0, th.dim);
    label(ui.painter(), pos2(bar.right(), seek_y + 22.0), Align2::RIGHT_CENTER, 80.0, &time(dur), 12.0, th.dim);

    // Управление
    let cx = r.center().x;
    let step = (r.width() - 76.0) / 4.0;
    let on = |b: bool| if b { th.accent } else { th.dim };
    if button(ui, pos2(cx - 2.0 * step, controls_y), 50.0, Icon::Shuffle, 25.0, on(app.store.shuffle), "shuf").clicked() {
        app.toggle_shuffle();
        app.say(if app.store.shuffle { "Перемешивание включено" } else { "Перемешивание выключено" });
    }
    if button(ui, pos2(cx - step, controls_y), 60.0, Icon::Prev, 36.0, th.text, "prev").clicked() {
        app.prev();
    }
    let c = pos2(cx, controls_y);
    let play = ui.interact(Rect::from_center_size(c, vec2(78.0, 78.0)), Id::new("bigplay"), Sense::click());
    let press = ui.ctx().animate_bool_with_time(play.id, play.is_pointer_button_down_on(), 0.1);
    ui.painter().circle_filled(c, 38.0 - 3.0 * press, th.accent);
    icon(ui.painter(), if app.playing { Icon::Pause } else { Icon::Play }, c, 38.0, th.bg);
    if play.clicked() {
        app.toggle_play();
    }
    if button(ui, pos2(cx + step, controls_y), 60.0, Icon::Next, 36.0, th.text, "next").clicked() {
        app.next(false);
    }
    let rp = pos2(cx + 2.0 * step, controls_y);
    if button(ui, rp, 50.0, Icon::Repeat, 25.0, on(app.store.repeat > 0), "rep").clicked() {
        app.cycle_repeat();
    }
    if app.store.repeat == 2 {
        ui.painter().circle_filled(rp + vec2(12.0, -11.0), 8.0, th.accent);
        label(ui.painter(), rp + vec2(12.0, -11.0), Align2::CENTER_CENTER, 12.0, "1", 11.0, th.bg);
    }

    // Дополнительно
    let dock = Rect::from_min_max(pos2(r.left() + 12.0, actions_y - 32.0), pos2(r.right() - 12.0, actions_y + 34.0));
    panel(ui.painter(), th, dock, 33.0, th.high, 0.38, 1.0);
    let q = r.width() / 4.0;
    let x = |i: f32| r.left() + q * (i + 0.5);
    if button(ui, pos2(x(0.0), actions_y - 7.0), 44.0, Icon::Queue, 22.0, on(app.queue_open), "q").clicked() {
        app.queue_open = !app.queue_open;
        ui.data_mut(|d| d.insert_temp(Id::new("queue_jump"), true));
    }
    if button(ui, pos2(x(1.0), actions_y - 7.0), 44.0, Icon::Plus, 22.0, th.dim, "add").clicked() {
        app.sheet = Some(Sheet::AddTo(t.id));
    }
    if button(ui, pos2(x(2.0), actions_y - 7.0), 44.0, Icon::Moon, 21.0, on(app.sleep_left > 0), "sleep").clicked() {
        app.sheet = Some(Sheet::Sleep);
    }
    let speed = format!("{}×", app.store.speed);
    let sc = pos2(x(3.0), actions_y - 7.0);
    label(ui.painter(), sc, Align2::CENTER_CENTER, 60.0, &speed, 17.0, on(app.store.speed != 1.0));
    if ui.interact(Rect::from_center_size(sc, vec2(56.0, 44.0)), Id::new("speed"), Sense::click()).clicked() {
        app.sheet = Some(Sheet::Speed);
    }
    let sleep = if app.sleep_left > 0 { time(app.sleep_left) } else { "Таймер".into() };
    for (i, n) in ["Очередь", "В плейлист", sleep.as_str(), "Скорость"].iter().enumerate() {
        label(ui.painter(), pos2(x(i as f32), actions_y + 20.0), Align2::CENTER_CENTER, q, n, 11.0, th.dim);
    }
}

fn queue(app: &mut App, ui: &mut Ui, th: &Theme) {
    let n = app.store.queue.len();
    let jump = ui.data_mut(|d| d.remove_temp::<bool>(Id::new("queue_jump"))).is_some();
    let set = jump.then(|| app.store.index.saturating_sub(1) as f32 * ROW);
    let setup = Setup { limit: f32::INFINITY, set, exclude: None };
    kinetic::list(app, ui, "queue", setup, |app, ui, scroll| scroll.show_rows(ui, ROW, n, |ui, range| {
        for i in range {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            let Some(t) = app.store.queue.get(i).and_then(|id| app.lib.get(*id)).cloned() else { continue };
            let current = i == app.store.index;
            if current || resp.is_pointer_button_down_on() {
                ui.painter().rect_filled(r.shrink2(vec2(10.0, 2.0)), 14.0, alpha(th.accent, 0.15));
            }
            let a = Rect::from_min_size(pos2(r.left() + 20.0, r.center().y - 23.0), vec2(46.0, 46.0));
            cover(app, ui.painter(), a, 9.0, t.album_id, t.id);
            let w = r.right() - a.right() - 70.0;
            label(ui.painter(), pos2(a.right() + 12.0, r.center().y - 10.0), Align2::LEFT_CENTER, w, &t.title, 15.0, if current { th.accent } else { th.text });
            label(ui.painter(), pos2(a.right() + 12.0, r.center().y + 11.0), Align2::LEFT_CENTER, w, &t.artist, 12.0, th.dim);
            let c = pos2(r.right() - 34.0, r.center().y);
            if current {
                equalizer(ui, c, app.playing, th.accent);
            } else if button(ui, c, 40.0, Icon::Close, 16.0, th.dim, ("unq", i)).clicked() {
                app.unqueue(i);
                continue;
            }
            if resp.clicked() && !app.caught {
                app.jump(i);
            }
        }
    }));
}

fn goto_artist(app: &mut App, id: i64) {
    let found = app.lib.index_of(id).and_then(|i| app.lib.artists.iter().position(|g| g.tracks.contains(&i)));
    if let Some(a) = found {
        goto(app, Page::Artist(a));
    }
}

fn goto(app: &mut App, p: Page) {
    app.sheet = None;
    app.now_open = false;
    app.queue_open = false;
    if app.search_open {
        app.close_search();
    }
    app.pages.push(p);
}

fn item(ui: &mut Ui, th: &Theme, ic: Icon, text: &str, on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r.shrink2(vec2(10.0, 2.0)), 12.0, alpha(Color32::WHITE, 0.07));
    }
    let c = if on { th.accent } else { th.text };
    icon(ui.painter(), ic, pos2(r.left() + 36.0, r.center().y), 21.0, c);
    label(ui.painter(), pos2(r.left() + 66.0, r.center().y), Align2::LEFT_CENTER, r.width() - 110.0, text, 15.5, c);
    if on {
        icon(ui.painter(), Icon::Check, pos2(r.right() - 32.0, r.center().y), 20.0, th.accent);
    }
    resp.clicked()
}

/// Кнопка во всю ширину: действие, а не раскрывающийся пункт.
fn wide_button(ui: &mut Ui, th: &Theme, text: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
    let press = ui.ctx().animate_bool_with_time(resp.id, resp.is_pointer_button_down_on(), 0.12);
    let b = r.shrink2(vec2(18.0 + 4.0 * press, 3.0 + 1.5 * press));
    ui.painter().rect_filled(b, b.height() / 2.0, mix(th.accent, Color32::WHITE, 0.18 * press));
    label(ui.painter(), b.center(), Align2::CENTER_CENTER, b.width() - 30.0, text, 15.5, th.bg);
    resp.clicked()
}

fn title(ui: &mut Ui, th: &Theme, text: &str, size: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), size + 22.0), Sense::hover());
    label(ui.painter(), pos2(r.left() + 22.0, r.center().y), Align2::LEFT_CENTER, r.width() - 40.0, text, size, if size < 15.0 { th.dim } else { th.text });
}

fn choices(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        add(ui);
    });
}

fn pad(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new().inner_margin(egui::Margin::symmetric(18, 2)).show(ui, |ui| choices(ui, add));
}

pub fn sheet(app: &mut App, ctx: &egui::Context, th: &Theme) {
    if app.sheet.is_some() && app.sheet != app.shown_sheet {
        app.shown_sheet = app.sheet.clone();
        ctx.data_mut(|d| d.remove_temp::<bool>(Id::new("confirm")));
    }
    let open = app.sheet.is_some();
    let drag_key = Id::new("sheet_drag");
    let drag: f32 = ctx.data(|d| d.get_temp(drag_key)).unwrap_or(0.0);
    let t = smooth(ctx, Id::new("sheet_t"), if open { 1.0 } else { 0.0 }, 0.0, false);
    let Some(kind) = app.shown_sheet.clone() else { return };
    if !open && t < 0.01 {
        app.shown_sheet = None;
        return;
    }
    layer(ctx, "sheet", Order::Foreground, |ui, screen| {
        if ui.interact(screen, Id::new("scrim"), Sense::click_and_drag()).clicked() {
            app.sheet = None;
        }
        ui.painter().rect_filled(screen, 0.0, alpha(Color32::BLACK, if th.glass { 0.38 } else { 0.6 } * t));
        let hid = Id::new(("sheet_h", format!("{kind:?}")));
        let max = screen.height() * 0.8;
        let content: f32 = ui.data(|d| d.get_temp(hid)).unwrap_or(320.0);
        let h = content.min(max) + 28.0 + app.insets.bottom.max(app.insets.keyboard);
        let pull = smooth(ctx, Id::new("sheet_back"), if open { app.back_progress } else { 0.0 }, 0.0, false);
        let top = screen.bottom() - h * t + drag.max(0.0) + pull * h * 0.28;
        let r = Rect::from_min_size(pos2(screen.left(), top), vec2(screen.width(), h));
        if th.glass {
            // низ уходит за край экрана, поэтому скруглены только верхние углы
            panel(ui.painter(), th, r.with_max_y(r.bottom() + 60.0), 32.0, th.card, 0.72, 1.0);
        } else {
            ui.painter().rect_filled(r, egui::CornerRadius { nw: 26, ne: 26, sw: 0, se: 0 }, th.card);
        }
        ui.interact(r, Id::new("sheet_bg"), Sense::click_and_drag());
        let grip = ui.interact(r.with_max_y(r.top() + 28.0), Id::new("grip"), Sense::drag());
        ui.painter().rect_filled(Rect::from_center_size(pos2(r.center().x, r.top() + 13.0), vec2(40.0, 4.0)), 2.0, th.dim);
        let mut d = drag;
        if grip.dragged() {
            d += grip.drag_delta().y;
        }
        if grip.drag_stopped() {
            if d > 70.0 {
                app.sheet = None;
            }
            d = 0.0;
        }
        ui.data_mut(|x| x.insert_temp(drag_key, d));
        let body = Rect::from_min_size(pos2(r.left(), r.top() + 28.0), vec2(r.width(), content.min(max)));
        area(ui, "sheet", body, |ui| {
            let out = ScrollArea::vertical().id_salt(hid).max_height(max).scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                ui.set_width(r.width());
                body_of(app, ui, th, &kind);
                ui.add_space(10.0);
            });
            if (out.content_size.y - content).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(hid, out.content_size.y));
                ui.ctx().request_repaint();
            }
        });
    });
}

fn body_of(app: &mut App, ui: &mut Ui, th: &Theme, kind: &Sheet) {
    match kind {
        Sheet::Update => {
            let Some(u) = &app.update else {
                title(ui, th, "Обновлений нет", 19.0);
                return;
            };
            let (version, notes, progress) = (u.version.clone(), u.notes.clone(), u.progress);
            title(ui, th, &format!("Доступна версия {version}"), 19.0);
            title(ui, th, &format!("Сейчас установлена {}", crate::app::VERSION), 13.0);
            if !notes.is_empty() {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(22, 4)).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(notes).size(14.0).color(th.text)).wrap());
                });
            }
            ui.add_space(14.0);
            match progress {
                Some(p) => {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                    let bar = Rect::from_min_max(pos2(r.left() + 22.0, r.top() + 4.0), pos2(r.right() - 22.0, r.top() + 12.0));
                    ui.painter().rect_filled(bar, 4.0, th.high);
                    ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * p as f32 / 100.0), 4.0, th.accent);
                    let text = if p >= 100 { "Подтвердите установку".to_string() } else { format!("Загрузка {p}%") };
                    label(ui.painter(), pos2(r.center().x, r.top() + 30.0), Align2::CENTER_CENTER, r.width(), &text, 13.0, th.dim);
                }
                None => pad(ui, |ui| {
                    if pill(ui, th, "Обновить", Some(Icon::Check), true).clicked() {
                        app.install_update();
                    }
                    if pill(ui, th, "Позже", None, false).clicked() {
                        app.sheet = None;
                    }
                }),
            }
        }
        Sheet::Sort => {
            title(ui, th, "Сортировка", 19.0);
            for s in Sort::ALL {
                if item(ui, th, Icon::Sort, s.label(), app.store.sort == s) {
                    app.store.sort = s;
                    // для дат и счётчиков естественнее по убыванию
                    app.store.desc = matches!(s, Sort::Added | Sort::Plays);
                    app.sheet = None;
                    changed(app);
                }
            }
            pad(ui, |ui| {
                for (d, n) in [(false, "По возрастанию"), (true, "По убыванию")] {
                    if pill(ui, th, n, None, app.store.desc == d).clicked() {
                        app.store.desc = d;
                        changed(app);
                    }
                }
            });
        }
        Sheet::Filter => {
            title(ui, th, "Фильтры", 19.0);
            let mut f = app.filter.clone();
            title(ui, th, "Длительность", 13.0);
            pad(ui, |ui| {
                for (v, n) in [(0u8, "Любая"), (1, "До 3 мин"), (2, "3–6 мин"), (3, "Дольше 6 мин")] {
                    if pill(ui, th, n, None, f.duration == v).clicked() {
                        f.duration = v;
                    }
                }
            });
            title(ui, th, "Добавлено", 13.0);
            pad(ui, |ui| {
                for (v, n) in [(0u32, "Когда угодно"), (7, "За неделю"), (30, "За месяц"), (365, "За год")] {
                    if pill(ui, th, n, None, f.days == v).clicked() {
                        f.days = v;
                    }
                }
            });
            if app.lib.exts.len() > 1 {
                title(ui, th, "Формат", 13.0);
                pad(ui, |ui| {
                    for e in &app.lib.exts {
                        let on = f.ext.as_ref() == Some(e);
                        if pill(ui, th, e, None, on).clicked() {
                            f.ext = (!on).then(|| e.clone());
                        }
                    }
                });
            }
            if app.lib.folders.len() > 1 {
                title(ui, th, "Папка", 13.0);
                pad(ui, |ui| {
                    for e in &app.lib.folders {
                        let on = f.folder.as_ref() == Some(e);
                        if pill(ui, th, e, None, on).clicked() {
                            f.folder = (!on).then(|| e.clone());
                        }
                    }
                });
            }
            title(ui, th, "Ещё", 13.0);
            pad(ui, |ui| {
                if pill(ui, th, "Только избранное", None, f.only_fav).clicked() {
                    f.only_fav = !f.only_fav;
                }
                if pill(ui, th, "Ни разу не слушал", None, f.never_played).clicked() {
                    f.never_played = !f.never_played;
                }
            });
            ui.add_space(16.0);
            pad(ui, |ui| {
                if pill(ui, th, "Готово", Some(Icon::Check), true).clicked() {
                    app.sheet = None;
                }
                if pill(ui, th, "Сбросить", Some(Icon::Close), false).clicked() {
                    f = Filter::default();
                }
            });
            if f != app.filter {
                app.filter = f;
                app.scroll_to_top = true;
                app.dirty();
            }
        }
        Sheet::Settings => {
            title(ui, th, "Настройки", 19.0);
            title(ui, th, "Цвет акцента", 13.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
            for (i, (cr, cg, cb)) in ACCENTS.iter().enumerate() {
                let c = pos2(r.left() + 40.0 + i as f32 * (r.width() - 80.0) / 5.0, r.center().y);
                ui.painter().circle_filled(c, 17.0, Color32::from_rgb(*cr, *cg, *cb));
                if app.store.accent == i {
                    ui.painter().circle_stroke(c, 21.0, Stroke::new(2.5_f32, th.text));
                }
                if ui.interact(Rect::from_center_size(c, vec2(44.0, 44.0)), Id::new(("accent", i)), Sense::click()).clicked() {
                    app.store.accent = i;
                    app.store.art_accent = false;
                    app.save();
                }
            }
            if item(ui, th, Icon::Disc, "Цвет по обложке", app.store.art_accent) {
                app.store.art_accent = !app.store.art_accent;
                app.save();
            }
            if item(ui, th, Icon::Disc, "Жидкое стекло", app.store.glass) {
                app.store.glass = !app.store.glass;
                app.save();
            }
            if item(ui, th, Icon::Moon, "Чёрный фон (AMOLED)", app.store.black) {
                app.store.black = !app.store.black;
                app.save();
            }
            if item(ui, th, Icon::Filter, "Скрывать записи короче 30 с", app.store.hide_short) {
                app.store.hide_short = !app.store.hide_short;
                app.rebuild();
                app.save();
            }
            if item(ui, th, Icon::Repeat, "Пересканировать музыку", false) {
                app.sheet = None;
                app.cmd("rescan");
                app.say("Обновляю фонотеку");
            }
            title(ui, th, &format!("Версия {}", crate::app::VERSION), 13.0);
            if item(ui, th, Icon::Search, "Проверять обновления автоматически", app.store.auto_update) {
                app.store.auto_update = !app.store.auto_update;
                app.save();
            }
            let found = app.update.as_ref().map(|u| format!("Обновить до {}", u.version));
            ui.add_space(8.0);
            if wide_button(ui, th, found.as_deref().unwrap_or("Проверить обновления")) {
                if found.is_some() {
                    app.sheet = Some(Sheet::Update);
                } else {
                    app.check_update(true);
                }
            }
        }
        Sheet::Menu(id) => {
            let id = *id;
            let Some(t) = app.lib.get(id).cloned() else { return };
            title(ui, th, &t.title, 18.0);
            title(ui, th, &t.artist, 13.0);
            if item(ui, th, Icon::Play, "Сыграть следующим", false) {
                app.play_next(id);
                app.sheet = None;
            }
            if item(ui, th, Icon::Queue, "Добавить в очередь", false) {
                app.add_to_queue(id);
                app.sheet = None;
            }
            let fav = app.store.is_fav(id);
            if item(ui, th, if fav { Icon::HeartFull } else { Icon::Heart }, if fav { "Убрать из избранного" } else { "В избранное" }, false) {
                app.favorite(id);
                app.sheet = None;
            }
            if item(ui, th, Icon::Plus, "Добавить в плейлист", false) {
                app.sheet = Some(Sheet::AddTo(id));
            }
            if let Some(Page::Playlist(p)) = app.pages.last().cloned() {
                if !app.now_open && item(ui, th, Icon::Close, "Убрать из плейлиста", false) {
                    if let Some(l) = app.store.playlists.get_mut(p) {
                        l.ids.retain(|x| *x != id);
                    }
                    app.sheet = None;
                    changed(app);
                }
            }
            if item(ui, th, Icon::Person, "К исполнителю", false) {
                goto_artist(app, id);
            }
            if item(ui, th, Icon::Disc, "К альбому", false) {
                let found = app.lib.index_of(id).and_then(|i| app.lib.albums.iter().position(|g| g.tracks.contains(&i)));
                if let Some(a) = found {
                    goto(app, Page::Album(a));
                }
            }
            if item(ui, th, Icon::List, "О треке", false) {
                app.sheet = Some(Sheet::Info(id));
            }
        }
        Sheet::Info(id) => {
            let Some(t) = app.lib.get(*id).cloned() else { return };
            title(ui, th, "О треке", 19.0);
            let plays = app.store.plays.get(&t.id).copied().unwrap_or(0);
            let year = if t.year > 0 { t.year.to_string() } else { "—".into() };
            let rows = [
                ("Название", t.title),
                ("Исполнитель", t.artist),
                ("Альбом", t.album),
                ("Год", year),
                ("Длительность", time(t.duration_ms)),
                ("Формат", t.ext),
                ("Размер", format!("{:.1} МБ", t.size as f64 / 1_048_576.0)),
                ("Папка", t.folder),
                ("Прослушиваний", plays.to_string()),
            ];
            for (k, v) in rows {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                label(ui.painter(), pos2(r.left() + 22.0, r.center().y), Align2::LEFT_CENTER, 130.0, k, 13.0, th.dim);
                label(ui.painter(), pos2(r.left() + 156.0, r.center().y), Align2::LEFT_CENTER, r.width() - 176.0, &v, 14.5, th.text);
            }
        }
        Sheet::AddTo(id) => {
            let id = *id;
            title(ui, th, "Добавить в плейлист", 19.0);
            if item(ui, th, Icon::Plus, "Новый плейлист", false) {
                app.cmd(format!("ask\tnewlist\t{id}\tНовый плейлист\t"));
                app.sheet = None;
            }
            for i in 0..app.store.playlists.len() {
                let p = &app.store.playlists[i];
                let has = p.ids.contains(&id);
                let name = p.name.clone();
                if item(ui, th, Icon::List, &name, has) {
                    let l = &mut app.store.playlists[i];
                    if has {
                        l.ids.retain(|x| *x != id);
                    } else {
                        l.ids.push(id);
                    }
                    app.say(if has { "Убрано из плейлиста" } else { "Добавлено в плейлист" });
                    changed(app);
                }
            }
        }
        Sheet::PlaylistMenu(i) => {
            let i = *i;
            let Some(p) = app.store.playlists.get(i) else { return };
            let (name, list) = (p.name.clone(), app.lib.indices(&p.ids));
            title(ui, th, &name, 19.0);
            if item(ui, th, Icon::Play, "Слушать", false) {
                app.play_list(&list, 0);
                app.sheet = None;
            }
            if item(ui, th, Icon::Shuffle, "Вперемешку", false) {
                app.shuffle_list(&list);
                app.sheet = None;
            }
            if item(ui, th, Icon::Settings, "Переименовать", false) {
                app.cmd(format!("ask\trename\t{i}\tПереименовать\t{}", name.replace(['\t', '\n'], " ")));
                app.sheet = None;
            }
            let key = Id::new("confirm");
            let sure: bool = ui.data(|d| d.get_temp(key)).unwrap_or(false);
            if item(ui, th, Icon::Close, if sure { "Нажмите ещё раз, чтобы удалить" } else { "Удалить плейлист" }, false) {
                if sure {
                    app.store.playlists.remove(i);
                    app.pages.retain(|p| !matches!(p, Page::Playlist(_)));
                    app.sheet = None;
                    changed(app);
                } else {
                    ui.data_mut(|d| d.insert_temp(key, true));
                }
            }
        }
        Sheet::Sleep => {
            title(ui, th, "Таймер сна", 19.0);
            if app.sleep_left > 0 {
                title(ui, th, &format!("Музыка остановится через {}", time(app.sleep_left)), 13.0);
            }
            for (m, n) in [(0, "Выключен"), (10, "10 минут"), (20, "20 минут"), (30, "30 минут"), (60, "1 час"), (90, "1,5 часа")] {
                if item(ui, th, Icon::Moon, n, m == 0 && app.sleep_left == 0) {
                    app.sleep_left = m * 60_000;
                    app.cmd(format!("sleep\t{m}"));
                    app.sheet = None;
                }
            }
        }
        Sheet::Speed => {
            title(ui, th, "Скорость воспроизведения", 19.0);
            for v in [0.5f32, 0.75, 1.0, 1.25, 1.5, 2.0] {
                if item(ui, th, Icon::Play, &format!("{v}×"), app.store.speed == v) {
                    app.set_speed(v);
                    app.sheet = None;
                }
            }
        }
    }
}

fn changed(app: &mut App) {
    app.scroll_to_top = true;
    app.dirty();
    app.save();
}

pub fn toast(app: &mut App, ctx: &egui::Context, th: &Theme) {
    let Some((text, since)) = &app.toast else { return };
    let age = since.elapsed().as_secs_f32();
    if age > 2.0 {
        app.toast = None;
        return;
    }
    let a = (age * 8.0).min((2.0 - age) * 5.0).clamp(0.0, 1.0);
    let text = text.clone();
    let bottom = app.insets.bottom + app.insets.keyboard;
    egui::Area::new(Id::new("toast")).order(Order::Tooltip).fixed_pos(ctx.screen_rect().min).interactable(false).constrain(false).fade_in(false).show(ctx, |ui| {
        let s = ui.ctx().screen_rect();
        ui.set_clip_rect(s);
        let c = pos2(s.center().x, if app.now_open { s.top() + app.insets.top + 78.0 } else { s.bottom() - bottom - 164.0 + 8.0 * (1.0 - a) });
        let g = ui.painter().layout_no_wrap(text, FontId::proportional(14.0), alpha(th.bg, a));
        let r = Rect::from_center_size(c, g.size() + vec2(36.0, 20.0));
        ui.painter().rect_filled(r, 20.0, alpha(th.text, a * 0.96));
        ui.painter().galley(r.center() - g.size() / 2.0, g, th.bg);
    });
    // пока подсказка видна, перерисовываемся
    ctx.request_repaint_after(std::time::Duration::from_millis(if (0.2..1.75).contains(&age) { 200 } else { 16 }));
}
