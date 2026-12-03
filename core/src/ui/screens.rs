//! Основные экраны: шапка, списки, мини-плеер и нижняя панель.
use super::kinetic::{self, Setup};
use super::*;
use super::glass;
use crate::app::{unix_now, Access, Page, Sheet, Tab};
use crate::model::{norm, plural, time, Filter, Sort};
use egui::scroll_area::ScrollBarVisibility;
use egui::epaint::ClippedShape;
use egui::ScrollArea;
use std::sync::Arc;

const HEAD: f32 = 60.0;
const NAV: f32 = 62.0;
const MINI: f32 = 74.0;
pub const ROW: f32 = 66.0;

fn search_box(full: Rect, top: f32) -> Rect {
    Rect::from_min_max(pos2(full.left() + 56.0, full.top() + top + 9.0), pos2(full.right() - 14.0, full.top() + top + 51.0))
}

/// Нативное поле ввода Android лежит поверх нарисованной рамки поиска.
pub fn sync_input(app: &mut App, ctx: &egui::Context, th: &Theme) {
    let want = (app.search_open && app.sheet.is_none() && !app.now_open && (!app.moving || app.input_rect.is_some())).then(|| {
        let r = search_box(ctx.screen_rect(), app.insets.top);
        let s = ctx.pixels_per_point();
        [((r.left() + 16.0) * s) as i32, (r.top() * s) as i32, ((r.width() - 58.0) * s) as i32, (r.height() * s) as i32]
    });
    if want != app.input_rect {
        match want {
            Some([x, y, w, h]) => {
                let c = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
                let text = app.search.replace(['\t', '\n'], " ");
                app.cmd(format!("input_show\t{x}\t{y}\t{w}\t{h}\t{}\t{}\t{text}", c(th.high), c(th.text)));
            }
            None => app.cmd("input_hide"),
        }
        app.input_rect = want;
    }
}

pub fn root(app: &mut App, ui: &mut Ui, th: &Theme) {
    let full = ui.max_rect();
    let top = full.top() + app.insets.top;
    let keyboard = app.insets.keyboard > 0.0;
    let nav_h = if keyboard { 0.0 } else { NAV + app.insets.bottom + 8.0 };
    let mini_h = if app.current().is_some() && !keyboard { MINI } else { 0.0 };
    let bottom = full.bottom() - nav_h - app.insets.keyboard;
    let head = Rect::from_min_max(pos2(full.left(), top), pos2(full.right(), top + HEAD));
    // списки идут до самого низа и просвечивают сквозь стеклянные панели
    let body = Rect::from_min_max(pos2(full.left(), head.bottom()), pos2(full.right(), full.bottom() - app.insets.keyboard));
    app.under = body.bottom() - (bottom - mini_h);

    screen(app, ui, th, head, body);
    let mini_rect = Rect::from_min_max(pos2(full.left() + 10.0, bottom - mini_h + 4.0), pos2(full.right() - 10.0, bottom - 4.0));
    let nav_rect = Rect::from_min_max(pos2(full.left() + 10.0, bottom), pos2(full.right() - 10.0, bottom + NAV));
    // под раскрытым плеером эти панели не видны, и размывать фон незачем
    let covered = app.now_open && !app.player_moving;
    if th.glass && !covered {
        let mut panes = vec![];
        if mini_h > 0.0 {
            panes.push(glass::Pane { rect: mini_rect, radius: 24.0, tint: alpha(mix(th.card, th.accent, 0.22), 0.52) });
        }
        if nav_h > 0.0 {
            panes.push(glass::Pane { rect: nav_rect, radius: NAV / 2.0, tint: alpha(th.card, 0.50) });
        }
        glass::paint(ui.painter(), panes, 1.0);
    }
    if mini_h > 0.0 {
        mini(app, ui, th, mini_rect);
    }
    if nav_h > 0.0 {
        nav(app, ui, th, nav_rect);
    }
}

fn header(app: &mut App, ui: &mut Ui, th: &Theme, r: Rect) {
    let y = r.center().y;
    if app.search_open {
        if button(ui, pos2(r.left() + 30.0, y), 44.0, Icon::Back, 24.0, th.text, "sback").clicked() {
            app.close_search();
        }
        let b = search_box(r, 0.0);
        ui.painter().rect_filled(b, 21.0, th.high);
        if cfg!(not(target_os = "android")) {
            let (t, c) = if app.search.is_empty() { ("Треки, исполнители, альбомы", th.dim) } else { (app.search.as_str(), th.text) };
            label(ui.painter(), pos2(b.left() + 18.0, y), Align2::LEFT_CENTER, b.width() - 64.0, t, 16.0, c);
        }
        let c = pos2(b.right() - 21.0, y);
        if !app.search.is_empty() && button(ui, c, 40.0, Icon::Close, 18.0, th.dim, "sclear").clicked() {
            app.search.clear();
            app.input_rect = None;
            app.cmd("input_hide");
            app.dirty();
        } else if app.search.is_empty() {
            icon(ui.painter(), Icon::Search, c, 18.0, th.dim);
        }
        return;
    }
    let title = match app.pages.last() {
        Some(Page::Album(_)) => "Альбом".to_string(),
        Some(Page::Artist(_)) => "Исполнитель".into(),
        Some(Page::Playlist(_)) => "Плейлист".into(),
        Some(Page::Added) => "Недавно добавленные".into(),
        Some(Page::Frequent) => "Часто слушаю".into(),
        Some(Page::Recent) => "Недавно играли".into(),
        None => match app.tab {
            Tab::Tracks => "Музыка",
            Tab::Albums => "Альбомы",
            Tab::Artists => "Исполнители",
            Tab::Favorites => "Избранное",
            Tab::Playlists => "Плейлисты",
        }
        .into(),
    };
    let mut x = r.left() + 20.0;
    let mut size = 27.0;
    if !app.pages.is_empty() {
        if button(ui, pos2(r.left() + 30.0, y), 44.0, Icon::Back, 24.0, th.text, "back").clicked() {
            app.back();
        }
        x = r.left() + 60.0;
        size = 20.0;
    }
    label(ui.painter(), pos2(x, y), Align2::LEFT_CENTER, r.right() - x - 108.0, &title, size, th.text);
    if button(ui, pos2(r.right() - 78.0, y), 44.0, Icon::Search, 23.0, th.text, "search").clicked() {
        app.open_search();
    }
    if button(ui, pos2(r.right() - 30.0, y), 44.0, Icon::Settings, 23.0, th.text, "settings").clicked() {
        app.sheet = Some(Sheet::Settings);
    }
}

fn splash(app: &mut App, ui: &mut Ui, th: &Theme, r: Rect) {
    let c = r.center();
    if app.access == Access::Denied {
        icon(ui.painter(), Icon::Note, c - vec2(0.0, 90.0), 56.0, th.accent);
        label(ui.painter(), c - vec2(0.0, 30.0), Align2::CENTER_CENTER, r.width() - 40.0, "Нужен доступ к музыке", 20.0, th.text);
        label(ui.painter(), c, Align2::CENTER_CENTER, r.width() - 40.0, "Без него плеер не увидит файлы на телефоне", 14.0, th.dim);
        area(ui, "grant", Rect::from_center_size(c + vec2(0.0, 55.0), vec2(180.0, 36.0)), |ui| {
            ui.vertical_centered(|ui| {
                if pill(ui, th, "Разрешить доступ", None, true).clicked() {
                    app.cmd("permission");
                }
            });
        });
    } else {
        let t = ui.input(|i| i.time) as f32;
        for i in 0..4 {
            let h = 14.0 + 26.0 * (t * 5.0 + i as f32 * 1.1).sin().abs();
            let b = Rect::from_center_size(c + vec2((i as f32 - 1.5) * 14.0, 0.0), vec2(8.0, h));
            ui.painter().rect_filled(b, 4.0, th.accent);
        }
        label(ui.painter(), c + vec2(0.0, 48.0), Align2::CENTER_CENTER, r.width(), "Ищу музыку…", 14.0, th.dim);
        ui.ctx().request_repaint();
    }
}

fn empty(ui: &mut Ui, th: &Theme, ic: Icon, title: &str, sub: &str) {
    let r = ui.available_rect_before_wrap();
    let c = pos2(r.center().x, r.top() + r.height() * 0.38);
    ui.painter().circle_filled(c - vec2(0.0, 50.0), 38.0, th.card);
    icon(ui.painter(), ic, c - vec2(0.0, 50.0), 34.0, th.dim);
    label(ui.painter(), c + vec2(0.0, 14.0), Align2::CENTER_CENTER, r.width() - 40.0, title, 18.0, th.text);
    label(ui.painter(), c + vec2(0.0, 40.0), Align2::CENTER_CENTER, r.width() - 40.0, sub, 13.0, th.dim);
}

/// Список треков текущего экрана с учётом поиска, фильтров и сортировки.
fn listing(app: &mut App) -> Vec<usize> {
    let page = app.pages.last().cloned();
    let view = if app.search_open { "search".to_string() } else { format!("{:?}{:?}", app.tab, page) };
    if let Some((g, v, list)) = &app.cache {
        if *g == app.generation && *v == view {
            return list.clone();
        }
    }
    let lib = &app.lib;
    let s = &app.store;
    let all = || (0..lib.tracks.len()).collect::<Vec<_>>();
    let none = Filter::default();
    let now = unix_now();
    let list = if app.search_open {
        lib.query(&all(), &app.search, &app.filter, s, now, false)
    } else {
        match page {
            Some(Page::Album(i)) => lib.albums.get(i).map(|g| g.tracks.clone()).unwrap_or_default(),
            Some(Page::Artist(i)) => lib.artists.get(i).map(|g| g.tracks.clone()).unwrap_or_default(),
            Some(Page::Playlist(i)) => s.playlists.get(i).map(|p| lib.indices(&p.ids)).unwrap_or_default(),
            Some(Page::Added) => {
                let mut v = all();
                v.sort_by_key(|&i| -lib.tracks[i].added);
                v.truncate(100);
                v
            }
            Some(Page::Frequent) => {
                let mut v: Vec<(u32, i64)> = s.plays.iter().map(|(id, n)| (*n, *id)).collect();
                v.sort_by(|a, b| b.0.cmp(&a.0));
                v.truncate(100);
                lib.indices(&v.iter().map(|x| x.1).collect::<Vec<_>>())
            }
            Some(Page::Recent) => lib.indices(&s.history),
            None if app.tab == Tab::Favorites => lib.query(&lib.indices(&s.favorites), "", &none, s, now, true),
            None => lib.query(&all(), "", &app.filter, s, now, false),
        }
    };
    app.cache = Some((app.generation, view, list.clone()));
    list
}

/// Незавершённое касание в области списков.
#[derive(Clone, Copy)]
struct Touch {
    origin: Pos2,
    time: f64,
    /// 0 направление не ясно, 1 горизонтальный свайп, 2 чужой жест
    axis: u8,
}

const TABS: [Tab; 5] = [Tab::Tracks, Tab::Albums, Tab::Artists, Tab::Favorites, Tab::Playlists];

fn tab_index(tab: Tab) -> i32 {
    TABS.iter().position(|t| *t == tab).unwrap_or(0) as i32
}

/// Свайп влево/вправо листает разделы, а на вложенной странице свайп вправо возвращает назад.
/// Возвращает смещение содержимого за пальцем.
fn swipe(app: &mut App, ui: &Ui, body: Rect) -> Option<f32> {
    let key = Id::new("swipe");
    let mut touch: Option<Touch> = ui.data(|d| d.get_temp(key));
    let rows: Vec<Rect> = ui.data(|d| d.get_temp(Id::new("chips"))).unwrap_or_default();
    let blocked = app.sheet.is_some() || app.shown_sheet.is_some() || app.now_open || app.search_open;
    let (events, now) = ui.input(|i| (i.events.clone(), i.time));
    let mut drag = None;
    for e in events {
        match e {
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } => {
                // ряды чипов и ползунок прокрутки справа обрабатывают жест сами
                let foreign = blocked || !body.contains(pos) || pos.y > body.bottom() - app.under || rows.iter().any(|r| r.contains(pos)) || pos.x > body.right() - 28.0;
                touch = Some(Touch { origin: pos, time: now, axis: if foreign { 2 } else { 0 } });
            }
            egui::Event::PointerMoved(pos) => {
                if let Some(t) = &mut touch {
                    let d = pos - t.origin;
                    if t.axis == 0 && d.length() > 12.0 {
                        t.axis = if d.x.abs() > d.y.abs() * 1.5 { 1 } else { 2 };
                    }
                    if t.axis == 1 {
                        drag = Some(d.x);
                    }
                }
            }
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, .. } => {
                if let Some(t) = touch.take() {
                    let dx = pos.x - t.origin.x;
                    let speed = dx / ((now - t.time) as f32).max(0.05);
                    // куда палец «долетел бы» по инерции
                    let reach = dx + speed * 0.16;
                    if t.axis == 1 && dx.abs() > 30.0 && reach.abs() > body.width() * 0.34 {
                        if turn(app, if dx < 0.0 { 1 } else { -1 }) {
                            app.fling = speed.abs();
                        }
                    }
                    drag = None;
                }
            }
            egui::Event::PointerGone => touch = None,
            _ => {}
        }
    }
    if drag.is_none() {
        if let (Some(t), Some(p)) = (touch, ui.input(|i| i.pointer.latest_pos())) {
            if t.axis == 1 {
                drag = Some(p.x - t.origin.x);
            }
        }
    }
    ui.data_mut(|d| match touch {
        Some(t) => d.insert_temp(key, t),
        None => d.remove::<Touch>(key),
    });
    // там, куда листать некуда, содержимое тянется с сопротивлением
    drag.map(|dx| {
        let open = if app.pages.is_empty() {
            let i = tab_index(app.tab);
            (dx < 0.0 && i < 4) || (dx > 0.0 && i > 0)
        } else {
            dx > 0.0
        };
        if open { dx } else { dx * 0.2 }
    })
}

fn turn(app: &mut App, step: i32) -> bool {
    if !app.pages.is_empty() {
        if step > 0 {
            return false;
        }
        app.pages.pop();
    } else {
        let i = tab_index(app.tab) + step;
        if !(0..5).contains(&i) {
            return false;
        }
        app.tab = TABS[i as usize];
    }
    app.dirty();
    true
}

/// Длительность смены экранов, секунды.
const MOVE: f64 = 0.46;

#[derive(Clone, Default)]
struct Scene {
    key: String,
    place: i32,
    /// фигуры последнего кадра: из них получается уезжающий экран
    shot: Arc<Vec<ClippedShape>>,
    old: Arc<Vec<ClippedShape>>,
    start: f64,
    length: f64,
    /// куда уезжает старый экран: 1 вправо, -1 влево
    side: f32,
    forward: bool,
}

fn screen(app: &mut App, ui: &mut Ui, th: &Theme, head: Rect, body: Rect) {
    let ready = app.access == Access::Granted && !app.loading;
    let drag = if ready { swipe(app, ui, body) } else { None };
    let region = head.union(body);
    let width = region.width();
    let id = Id::new("scene");
    let key = format!("{ready}{}{:?}{:?}", app.search_open, app.tab, app.pages.last());
    let place = tab_index(app.tab) + 100 * app.pages.len() as i32 + if app.search_open { 1000 } else { 0 };
    let now = ui.input(|i| i.time);
    let mut s: Scene = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if s.key != key {
        if !s.key.is_empty() {
            s.old = s.shot.clone();
            s.start = now;
            // быстрый бросок — быстрый переход
            s.length = (MOVE - std::mem::take(&mut app.fling) as f64 / 11000.0).max(0.27);
            s.forward = place > s.place;
            s.side = if s.forward { -1.0 } else { app.back_side };
        }
        s.key = key.clone();
        s.place = place;
        app.back_side = 1.0;
        jump(ui.ctx(), id.with("x"), 0.0);
    }
    let p = if s.old.is_empty() { 1.0 } else { ((now - s.start) / s.length.max(0.1)).clamp(0.0, 1.0) as f32 };
    let ease = 1.0 - (1.0 - p).powi(3);
    app.moving = p < 1.0;

    // системный жест «назад» уводит экран вслед за пальцем
    let held = if app.sheet.is_none() && !app.now_open && app.can_go_back() { app.back_progress } else { 0.0 };
    let pull = smooth(ui.ctx(), id.with("back"), held * app.back_side, 0.0, false);
    let follow = smooth(ui.ctx(), id.with("x"), drag.unwrap_or(0.0), 0.0, drag.is_some());
    let shift = follow + pull * width * 0.22;
    let enter = -s.side * width * if s.forward { 0.30 } else { 0.16 } * (1.0 - ease);

    let layer = ui.layer_id();
    let first = ui.ctx().graphics(|g| g.get(layer).map_or(0, |l| l.all_entries().len()));
    let offset = vec2(shift + enter, 0.0);
    area(ui, "screen", region, |ui| {
        let fade = ((p - 0.08) / 0.7).clamp(0.0, 1.0);
        ui.multiply_opacity(fade * (1.0 - (shift.abs() / width).min(1.0) * 0.7));
        header(app, ui, th, head.translate(offset));
        if ready {
            let inner = body.translate(offset);
            area(ui, "body", inner, |ui| {
                ui.set_clip_rect(body);
                content(app, ui, th);
            });
        } else {
            splash(app, ui, th, body);
        }
    });
    s.shot = Arc::new(ui.ctx().graphics(|g| g.get(layer).map_or_else(Vec::new, |l| l.all_entries().skip(first).cloned().collect())));

    if p < 1.0 {
        let leave = s.side * width * if s.forward { 0.16 } else { 0.55 } * ease;
        let opacity = (1.0 - p / if s.forward { 0.45 } else { 0.7 }).max(0.0);
        for c in s.old.iter() {
            let mut shape = c.shape.clone();
            shape.translate(vec2(leave, 0.0));
            let mut painter = ui.painter().with_clip_rect(c.clip_rect.translate(vec2(leave, 0.0)).intersect(region));
            painter.multiply_opacity(opacity);
            painter.add(shape);
        }
        ui.ctx().request_repaint();
    } else {
        s.old = Default::default();
    }
    ui.data_mut(|d| d.insert_temp(id, s));
}

fn content(app: &mut App, ui: &mut Ui, th: &Theme) {
    let key = format!("{}{:?}{:?}", app.search_open, app.tab, app.pages.last());
    ui.data_mut(|d| d.remove::<Vec<Rect>>(Id::new("chips")));
    ui.push_id(key, |ui| {
        if app.search_open {
            search_extras(app, ui, th);
            tracks(app, ui, th, true);
        } else if app.pages.is_empty() {
            match app.tab {
                Tab::Tracks => tracks(app, ui, th, true),
                Tab::Albums => albums(app, ui, th),
                Tab::Artists => artists(app, ui, th),
                Tab::Favorites => tracks(app, ui, th, false),
                Tab::Playlists => playlists(app, ui, th),
            }
        } else {
            page_head(app, ui, th);
            tracks(app, ui, th, false);
        }
    });
}

fn chip_row(ui: &mut Ui, salt: &str, add: impl FnOnce(&mut Ui)) {
    ui.add_space(2.0);
    let row = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 40.0));
    ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<Rect>>(Id::new("chips")).push(row));
    ScrollArea::horizontal().id_salt(salt).scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            add(ui);
            ui.add_space(8.0);
        });
    });
    ui.add_space(6.0);
}

/// Совпавшие исполнители и альбомы над результатами поиска.
fn search_extras(app: &mut App, ui: &mut Ui, th: &Theme) {
    let q = norm(app.search.trim());
    if q.is_empty() {
        return;
    }
    let hit = |g: &crate::model::Group| norm(&g.name).contains(&q);
    let artists: Vec<(usize, String)> = app.lib.artists.iter().enumerate().filter(|x| hit(x.1)).take(8).map(|(i, g)| (i, g.name.clone())).collect();
    let albums: Vec<(usize, String)> = app.lib.albums.iter().enumerate().filter(|x| hit(x.1)).take(8).map(|(i, g)| (i, g.name.clone())).collect();
    if artists.is_empty() && albums.is_empty() {
        return;
    }
    let mut go = None;
    chip_row(ui, "found", |ui| {
        for (i, n) in artists {
            if pill(ui, th, &n, Some(Icon::Person), false).clicked() {
                go = Some(Page::Artist(i));
            }
        }
        for (i, n) in albums {
            if pill(ui, th, &n, Some(Icon::Disc), false).clicked() {
                go = Some(Page::Album(i));
            }
        }
    });
    if let Some(p) = go {
        app.close_search();
        app.pages.push(p);
    }
}

fn filters(app: &mut App, ui: &mut Ui, th: &Theme) {
    let before = app.filter.clone();
    chip_row(ui, "quick", |ui| {
        let n = app.filter.count();
        let t = if n == 0 { "Фильтры".to_string() } else { format!("Фильтры · {n}") };
        if pill(ui, th, &t, Some(Icon::Filter), n > 0).clicked() {
            app.sheet = Some(Sheet::Filter);
        }
        let f = &mut app.filter;
        if pill(ui, th, "Все", None, f.count() == 0).clicked() {
            *f = Filter::default();
        }
        if pill(ui, th, "Новинки", None, f.days == 30).clicked() {
            f.days = if f.days == 30 { 0 } else { 30 };
        }
        if pill(ui, th, "Любимые", None, f.only_fav).clicked() {
            f.only_fav = !f.only_fav;
        }
        if pill(ui, th, "Не слушал", None, f.never_played).clicked() {
            f.never_played = !f.never_played;
        }
        if pill(ui, th, "До 3 мин", None, f.duration == 1).clicked() {
            f.duration = if f.duration == 1 { 0 } else { 1 };
        }
        if pill(ui, th, "Длинные", None, f.duration == 3).clicked() {
            f.duration = if f.duration == 3 { 0 } else { 3 };
        }
        if let Some(e) = f.ext.clone() {
            if pill(ui, th, &e, Some(Icon::Close), true).clicked() {
                f.ext = None;
            }
        }
        if let Some(d) = f.folder.clone() {
            if pill(ui, th, &d, Some(Icon::Close), true).clicked() {
                f.folder = None;
            }
        }
    });
    if before != app.filter {
        app.scroll_to_top = true;
        app.dirty();
    }
}

fn tracks(app: &mut App, ui: &mut Ui, th: &Theme, filterable: bool) {
    if filterable {
        filters(app, ui, th);
    }
    let list = listing(app);
    if list.is_empty() {
        let (a, b) = if app.search_open || (filterable && app.filter.count() > 0) {
            ("Ничего не найдено", "Измените запрос или сбросьте фильтры")
        } else if app.tab == Tab::Favorites && app.pages.is_empty() {
            ("Пока пусто", "Нажмите на сердце у трека, и он появится здесь")
        } else if filterable {
            ("Музыки не найдено", "Скопируйте файлы на телефон и пересканируйте")
        } else {
            ("Здесь пока нет треков", "Добавьте их через меню трека")
        };
        empty(ui, th, if app.tab == Tab::Favorites { Icon::Heart } else { Icon::Note }, a, b);
        return;
    }
    // Панель действий
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    area(ui, "bar", bar.shrink2(vec2(16.0, 5.0)), |ui| {
        ui.horizontal(|ui| {
            if pill(ui, th, "Слушать", Some(Icon::Play), true).clicked() {
                app.store.shuffle = false;
                app.play_list(&list, 0);
            }
            if pill(ui, th, "Вперемешку", Some(Icon::Shuffle), false).clicked() {
                app.shuffle_list(&list);
            }
        });
    });
    let sortable = filterable;
    let mut right = bar.right() - 30.0;
    if sortable {
        let c = if app.store.sort != Sort::Title || app.store.desc { th.accent } else { th.text };
        if button(ui, pos2(right, bar.center().y), 40.0, Icon::Sort, 22.0, c, "sort").clicked() {
            app.sheet = Some(Sheet::Sort);
        }
        right -= 28.0;
    }
    if bar.width() > 370.0 {
        label(ui.painter(), pos2(right, bar.center().y), Align2::RIGHT_CENTER, 90.0, &plural(list.len(), "трек", "трека", "треков"), 12.5, th.dim);
    }
    rows(app, ui, th, &list);
}

fn rows(app: &mut App, ui: &mut Ui, th: &Theme, list: &[usize]) {
    let view = ui.available_rect_before_wrap();
    let drag_id = ui.id().with("fast");
    let mut set = ui.data_mut(|d| d.remove_temp::<f32>(drag_id));
    if set.is_none() && app.scroll_to_top {
        set = Some(0.0);
    }
    app.scroll_to_top = false;
    let n = list.len();
    let spare = (app.under / ROW).ceil() as usize;
    let setup = Setup { limit: view.bottom() - app.under, set, exclude: ui.data(|d| d.get_temp(drag_id.with("thumb"))) };
    let out = kinetic::list(app, ui, "rows", setup, |app, ui, scroll| {
        scroll.show_rows(ui, ROW, n + 1 + spare, |ui, range| {
            for i in range {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                if i < n {
                    row(app, ui, th, list, i, r, resp);
                } else if i == n {
                    label(ui.painter(), pos2(r.center().x, r.top() + 20.0), Align2::CENTER_CENTER, r.width(), &total(app, list), 12.5, th.dim);
                }
            }
        })
    });
    // Быстрая прокрутка за ползунок справа
    let max = out.content_size.y - view.height();
    if n < 40 || max <= 0.0 {
        return;
    }
    let off = out.state.offset.y.clamp(0.0, max);
    let moved = ui.data(|d| d.get_temp::<(f32, f64)>(drag_id.with("m")));
    let now = ui.input(|i| i.time);
    let last = match moved {
        Some((o, t)) if (o - off).abs() < 0.5 => t,
        _ => {
            ui.data_mut(|d| d.insert_temp(drag_id.with("m"), (off, now)));
            if moved.is_some() { now } else { -10.0 }
        }
    };
    let track = (view.height() - 56.0 - app.under).max(1.0);
    let thumb = Rect::from_min_size(pos2(view.right() - 22.0, view.top() + off / max * track), vec2(22.0, 56.0));
    let dragging = ui.ctx().is_being_dragged(drag_id);
    let show = dragging || now - last < 1.2;
    let a = ui.ctx().animate_bool_with_time(drag_id.with("a"), show, 0.2);
    ui.data_mut(|d| match show {
        true => d.insert_temp(drag_id.with("thumb"), thumb.expand2(vec2(10.0, 4.0))),
        false => d.remove::<Rect>(drag_id.with("thumb")),
    });
    if show {
        let r = ui.interact(thumb.expand2(vec2(10.0, 4.0)), drag_id, Sense::drag());
        if r.dragged() {
            let y = (off + r.drag_delta().y / track * max).clamp(0.0, max);
            ui.data_mut(|d| d.insert_temp(drag_id, y));
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
    }
    if a > 0.0 {
        let bar = Rect::from_min_max(pos2(view.right() - 8.0, thumb.top()), pos2(view.right() - 3.0, thumb.bottom()));
        ui.painter().rect_filled(bar, 2.5, alpha(th.accent, a));
        if dragging && matches!(app.store.sort, Sort::Title | Sort::Artist) {
            let i = ((off / ROW) as usize).min(n - 1);
            let t = &app.lib.tracks[list[i]];
            let s = if app.store.sort == Sort::Artist { &t.artist } else { &t.title };
            let ch: String = s.chars().take(1).flat_map(|c| c.to_uppercase()).collect();
            let c = pos2(view.right() - 62.0, thumb.center().y);
            ui.painter().circle_filled(c, 28.0, th.accent);
            label(ui.painter(), c, Align2::CENTER_CENTER, 40.0, &ch, 26.0, th.bg);
        }
    }
}

fn total(app: &App, list: &[usize]) -> String {
    let ms: i64 = list.iter().map(|&i| app.lib.tracks[i].duration_ms).sum();
    let min = ms / 60_000;
    let t = if min >= 60 { format!("{} ч {} мин", min / 60, min % 60) } else { format!("{min} мин") };
    format!("{} · {t}", plural(list.len(), "трек", "трека", "треков"))
}

/// Анимированные столбики у играющего трека.
pub fn equalizer(ui: &Ui, c: Pos2, playing: bool, color: Color32) {
    let t = ui.input(|i| i.time) as f32;
    for i in 0..3 {
        let h = if playing { 6.0 + 14.0 * (t * (5.0 + i as f32) + i as f32 * 2.0).sin().abs() } else { 6.0 };
        let b = Rect::from_min_max(pos2(c.x - 9.0 + i as f32 * 7.0, c.y + 10.0 - h), pos2(c.x - 5.0 + i as f32 * 7.0, c.y + 10.0));
        ui.painter().rect_filled(b, 2.0, color);
    }
}

fn row(app: &mut App, ui: &mut Ui, th: &Theme, list: &[usize], i: usize, r: Rect, resp: Response) {
    let t = app.lib.tracks[list[i]].clone();
    let current = app.current_id() == Some(t.id);
    let card = r.shrink2(vec2(8.0, 2.0));
    let press = ui.ctx().animate_bool_with_time(resp.id, resp.is_pointer_button_down_on(), 0.14);
    if current {
        ui.painter().rect_filled(card, 14.0, alpha(th.accent, 0.13));
    }
    if press > 0.0 {
        ui.painter().rect_filled(card, 14.0, alpha(Color32::WHITE, 0.06 * press));
    }
    let art = Rect::from_min_size(pos2(r.left() + 16.0, r.center().y - 25.0), vec2(50.0, 50.0));
    cover(app, ui.painter(), art, 10.0, t.album_id, t.id);
    if current {
        ui.painter().rect_filled(art, 10.0, alpha(Color32::BLACK, 0.55));
        equalizer(ui, art.center(), app.playing, th.accent);
    }
    let x = art.right() + 12.0;
    let fav = app.store.is_fav(t.id);
    let w = r.right() - x - if fav { 74.0 } else { 52.0 };
    label(ui.painter(), pos2(x, r.center().y - 10.0), Align2::LEFT_CENTER, w, &t.title, 15.5, if current { th.accent } else { th.text });
    label(ui.painter(), pos2(x, r.center().y + 12.0), Align2::LEFT_CENTER, w, &format!("{} · {}", time(t.duration_ms), t.artist), 12.5, th.dim);
    if fav {
        icon(ui.painter(), Icon::HeartFull, pos2(r.right() - 58.0, r.center().y), 15.0, th.accent);
    }
    let more = button(ui, pos2(r.right() - 28.0, r.center().y), 40.0, Icon::More, 19.0, th.dim, ("more", i));
    if more.clicked() || resp.long_touched() || resp.secondary_clicked() {
        app.sheet = Some(Sheet::Menu(t.id));
    } else if resp.clicked() && !app.caught {
        if current {
            app.now_open = true;
        } else {
            app.play_list(list, i);
        }
    }
}

fn page_head(app: &mut App, ui: &mut Ui, th: &Theme) {
    let (name, sub, art) = match app.pages.last() {
        Some(Page::Album(i)) => match app.lib.albums.get(*i) {
            Some(g) => (g.name.clone(), g.sub.clone(), Some(g.tracks[0])),
            None => return,
        },
        Some(Page::Artist(i)) => match app.lib.artists.get(*i) {
            Some(g) => (g.name.clone(), g.sub.clone(), Some(g.tracks[0])),
            None => return,
        },
        Some(Page::Playlist(i)) => match app.store.playlists.get(*i) {
            Some(p) => (p.name.clone(), plural(app.lib.indices(&p.ids).len(), "трек", "трека", "треков"), app.lib.indices(&p.ids).first().copied()),
            None => return,
        },
        _ => return,
    };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 112.0), Sense::hover());
    let a = Rect::from_min_size(r.min + vec2(20.0, 6.0), vec2(96.0, 96.0));
    match art {
        Some(i) => {
            let t = app.lib.tracks[i].clone();
            cover(app, ui.painter(), a, 16.0, t.album_id, t.id);
        }
        None => {
            ui.painter().rect_filled(a, 16.0, th.card);
            icon(ui.painter(), Icon::List, a.center(), 36.0, th.dim);
        }
    }
    let x = a.right() + 16.0;
    label(ui.painter(), pos2(x, r.center().y - 12.0), Align2::LEFT_CENTER, r.right() - x - 16.0, &name, 22.0, th.text);
    label(ui.painter(), pos2(x, r.center().y + 18.0), Align2::LEFT_CENTER, r.right() - x - 16.0, &sub, 14.0, th.dim);
}

fn main_list(app: &mut App, ui: &Ui) -> Setup {
    let set = std::mem::take(&mut app.scroll_to_top).then_some(0.0);
    Setup { limit: ui.available_rect_before_wrap().bottom() - app.under, set, exclude: None }
}

fn albums(app: &mut App, ui: &mut Ui, th: &Theme) {
    let n = app.lib.albums.len();
    if n == 0 {
        return empty(ui, th, Icon::Disc, "Альбомов нет", "Они появятся вместе с музыкой");
    }
    let width = ui.available_width();
    let cols = ((width / 180.0) as usize).max(2);
    let cell = (width - 16.0) / cols as f32;
    let h = cell + 46.0;
    let setup = main_list(app, ui);
    kinetic::list(app, ui, "albums", setup, |app, ui, scroll| scroll.show_rows(ui, h, n.div_ceil(cols) + 1, |ui, range| {
        for line in range {
            let (r, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
            for c in 0..cols {
                let i = line * cols + c;
                let Some(g) = app.lib.albums.get(i) else { break };
                let (name, sub, first) = (g.name.clone(), g.sub.clone(), app.lib.tracks[g.tracks[0]].clone());
                let b = Rect::from_min_size(pos2(r.left() + 8.0 + c as f32 * cell, r.top()), vec2(cell, h)).shrink2(vec2(8.0, 0.0));
                let resp = ui.interact(b, ui.id().with(("album", i)), Sense::click());
                let p = ui.ctx().animate_bool_with_time(resp.id, resp.is_pointer_button_down_on(), 0.14);
                let a = Rect::from_min_size(b.min + vec2(0.0, 4.0), vec2(b.width(), b.width())).shrink(4.0 * p);
                cover(app, ui.painter(), a, 18.0, first.album_id, first.id);
                let y = b.top() + b.width() + 8.0;
                label(ui.painter(), pos2(b.left() + 2.0, y), Align2::LEFT_TOP, b.width() - 4.0, &name, 14.5, th.text);
                label(ui.painter(), pos2(b.left() + 2.0, y + 20.0), Align2::LEFT_TOP, b.width() - 4.0, &sub, 12.0, th.dim);
                if resp.clicked() && !app.caught {
                    app.pages.push(Page::Album(i));
                }
            }
        }
    }));
}

/// Строка-ссылка: значок или буква, заголовок, подпись.
fn link(ui: &mut Ui, th: &Theme, r: Rect, resp: &Response, lead: Result<Icon, &str>, tint: Color32, title: &str, sub: &str) {
    let p = ui.ctx().animate_bool_with_time(resp.id, resp.is_pointer_button_down_on(), 0.14);
    if p > 0.0 {
        ui.painter().rect_filled(r.shrink2(vec2(8.0, 2.0)), 14.0, alpha(Color32::WHITE, 0.06 * p));
    }
    let c = pos2(r.left() + 41.0, r.center().y);
    ui.painter().circle_filled(c, 25.0, mix(th.card, tint, 0.28));
    match lead {
        Ok(k) => icon(ui.painter(), k, c, 23.0, tint),
        Err(s) => {
            label(ui.painter(), c, Align2::CENTER_CENTER, 40.0, s, 20.0, tint);
        }
    }
    label(ui.painter(), pos2(r.left() + 78.0, r.center().y - 10.0), Align2::LEFT_CENTER, r.width() - 130.0, title, 15.5, th.text);
    label(ui.painter(), pos2(r.left() + 78.0, r.center().y + 12.0), Align2::LEFT_CENTER, r.width() - 130.0, sub, 12.5, th.dim);
}

fn artists(app: &mut App, ui: &mut Ui, th: &Theme) {
    let n = app.lib.artists.len();
    if n == 0 {
        return empty(ui, th, Icon::Person, "Исполнителей нет", "Они появятся вместе с музыкой");
    }
    let setup = main_list(app, ui);
    let total = n + (app.under / ROW).ceil() as usize;
    kinetic::list(app, ui, "artists", setup, |app, ui, scroll| scroll.show_rows(ui, ROW, total, |ui, range| {
        for i in range.start..range.end.min(n) {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            let g = &app.lib.artists[i];
            let ch: String = g.name.chars().take(1).flat_map(|c| c.to_uppercase()).collect();
            let tint = mix(super::gradient_for(i as i64 + 7).0, Color32::WHITE, 0.45);
            link(ui, th, r, &resp, Err(&ch), tint, &g.name, &g.sub);
            icon(ui.painter(), Icon::Right, pos2(r.right() - 28.0, r.center().y), 18.0, th.dim);
            if resp.clicked() && !app.caught {
                app.pages.push(Page::Artist(i));
            }
        }
    }));
}

fn playlists(app: &mut App, ui: &mut Ui, th: &Theme) {
    let setup = main_list(app, ui);
    kinetic::list(app, ui, "playlists", setup, |app, ui, scroll| scroll.show(ui, |ui| {
        let w = ui.available_width();
        let smart = [
            (Page::Added, Icon::Plus, "Недавно добавленные", "Новое в фонотеке".to_string()),
            (Page::Frequent, Icon::Repeat, "Часто слушаю", plural(app.store.plays.len(), "трек", "трека", "треков")),
            (Page::Recent, Icon::Queue, "Недавно играли", plural(app.store.history.len(), "трек", "трека", "треков")),
        ];
        for (page, ic, name, sub) in smart {
            let (r, resp) = ui.allocate_exact_size(vec2(w, ROW), Sense::click());
            link(ui, th, r, &resp, Ok(ic), th.accent, name, &sub);
            if resp.clicked() && !app.caught {
                app.pages.push(page);
            }
        }
        let (r, _) = ui.allocate_exact_size(vec2(w, 54.0), Sense::hover());
        label(ui.painter(), pos2(r.left() + 20.0, r.center().y + 6.0), Align2::LEFT_CENTER, 200.0, "Мои плейлисты", 18.0, th.text);
        if button(ui, pos2(r.right() - 30.0, r.center().y + 6.0), 42.0, Icon::Plus, 24.0, th.accent, "newlist").clicked() {
            app.cmd("ask\tnewlist\t0\tНовый плейлист\t");
        }
        for i in 0..app.store.playlists.len() {
            let (r, resp) = ui.allocate_exact_size(vec2(w, ROW), Sense::click());
            let p = &app.store.playlists[i];
            let sub = plural(app.lib.indices(&p.ids).len(), "трек", "трека", "треков");
            link(ui, th, r, &resp, Ok(Icon::List), th.text, &p.name, &sub);
            if button(ui, pos2(r.right() - 28.0, r.center().y), 40.0, Icon::More, 19.0, th.dim, ("pl", i)).clicked() || resp.long_touched() {
                app.sheet = Some(Sheet::PlaylistMenu(i));
            } else if resp.clicked() && !app.caught {
                app.pages.push(Page::Playlist(i));
            }
        }
        if app.store.playlists.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(w, 50.0), Sense::hover());
            label(ui.painter(), r.center(), Align2::CENTER_CENTER, w - 30.0, "Нажмите «+», чтобы создать первый", 13.0, th.dim);
        }
        ui.add_space(app.under);
    }));
}

fn mini(app: &mut App, ui: &mut Ui, th: &Theme, r: Rect) {
    let Some(t) = app.current().cloned() else { return };
    let resp = ui.interact(r, Id::new("mini"), Sense::click_and_drag());
    let key = Id::new("minidrag");
    let mut d: egui::Vec2 = ui.data(|x| x.get_temp(key)).unwrap_or_default();
    if resp.dragged() {
        d += resp.drag_delta();
    }
    if resp.drag_stopped() {
        if d.y < -30.0 && d.y.abs() > d.x.abs() {
            app.now_open = true;
        } else if d.x < -70.0 {
            app.next(false);
        } else if d.x > 70.0 {
            app.prev();
        }
        d = Default::default();
    }
    ui.data_mut(|x| x.insert_temp(key, d));
    let shift = smooth(ui.ctx(), key.with("x"), if resp.dragged() { d.x * 0.5 } else { 0.0 }, 0.0, resp.dragged());
    if !th.glass {
        ui.painter().rect_filled(r, 24.0, mix(th.card, th.accent, 0.22));
    }
    let a = Rect::from_min_size(pos2(r.left() + 9.0 + shift, r.center().y - 24.0), vec2(48.0, 48.0));
    cover(app, ui.painter(), a, 11.0, t.album_id, t.id);
    let x = a.right() + 12.0;
    let w = r.right() - x - 104.0;
    label(ui.painter(), pos2(x, r.center().y - 10.0), Align2::LEFT_CENTER, w, &t.title, 14.5, th.text);
    label(ui.painter(), pos2(x, r.center().y + 11.0), Align2::LEFT_CENTER, w, &t.artist, 12.0, th.dim);
    let progress = app.position() as f32 / app.duration().max(1) as f32;
    let line = Rect::from_min_max(pos2(r.left() + 24.0, r.bottom() - 4.0), pos2(r.right() - 24.0, r.bottom() - 2.0));
    ui.painter().rect_filled(line, 1.0, alpha(Color32::WHITE, 0.10));
    ui.painter().rect_filled(line.with_max_x(line.left() + line.width() * progress.clamp(0.0, 1.0)), 1.0, th.accent);
    let ic = if app.playing { Icon::Pause } else { Icon::Play };
    if button(ui, pos2(r.right() - 74.0, r.center().y), 46.0, ic, 28.0, th.text, "miniplay").clicked() {
        app.toggle_play();
    } else if button(ui, pos2(r.right() - 29.0, r.center().y), 44.0, Icon::Next, 25.0, th.text, "mininext").clicked() {
        app.next(false);
    } else if resp.clicked() {
        app.now_open = true;
    }
}

fn nav(app: &mut App, ui: &mut Ui, th: &Theme, r: Rect) {
    if !th.glass {
        ui.painter().rect_filled(r, NAV / 2.0, th.card);
    }
    // нажатия мимо значков не должны попадать в список под панелью
    ui.interact(r, Id::new("navbg"), Sense::click_and_drag());
    let items = [
        (Tab::Tracks, Icon::Note, "Треки"),
        (Tab::Albums, Icon::Disc, "Альбомы"),
        (Tab::Artists, Icon::Person, "Артисты"),
        (Tab::Favorites, Icon::Heart, "Избранное"),
        (Tab::Playlists, Icon::List, "Плейлисты"),
    ];
    // крайние значки не упираются в скругления капсулы
    let r = r.shrink2(vec2(8.0, 0.0));
    let w = r.width() / 5.0;
    let sel = items.iter().position(|x| x.0 == app.tab).unwrap_or(0);
    let slide = smooth(ui.ctx(), Id::new("navpill"), sel as f32, sel as f32, false);
    let pill_c = pos2(r.left() + w * (slide + 0.5), r.top() + 20.0);
    ui.painter().rect_filled(Rect::from_center_size(pill_c, vec2(54.0, 29.0)), 15.0, alpha(th.accent, 0.22));
    for (i, (tab, ic, name)) in items.into_iter().enumerate() {
        let b = Rect::from_min_size(pos2(r.left() + w * i as f32, r.top()), vec2(w, NAV));
        let resp = ui.interact(b, Id::new(("nav", i)), Sense::click());
        let on = i == sel;
        let c = if on { th.accent } else { th.dim };
        let ic = if on && ic == Icon::Heart { Icon::HeartFull } else { ic };
        icon(ui.painter(), ic, pos2(b.center().x, b.top() + 20.0), 20.0, c);
        label(ui.painter(), pos2(b.center().x, b.top() + 47.0), Align2::CENTER_CENTER, w - 2.0, name, 11.0, if on { th.text } else { th.dim });
        if resp.clicked() {
            if app.tab == tab {
                app.scroll_to_top = true;
            }
            app.tab = tab;
            app.pages.clear();
            if app.search_open {
                app.close_search();
            }
            app.dirty();
        }
    }
}
