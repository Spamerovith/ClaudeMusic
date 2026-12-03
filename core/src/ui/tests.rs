use crate::app::{App, Page, Tab};
use crate::model::Track;
use egui::{pos2, Event, Pos2, RawInput, Rect};

fn frame(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<Event>) {
    let raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(390.0, 800.0))),
        time: Some(time),
        events,
        ..Default::default()
    };
    let _ = ctx.run(raw, |c| super::draw(app, c));
}

fn drag(app: &mut App, ctx: &egui::Context, t: &mut f64, from: Pos2, to: Pos2) {
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let mut step = |app: &mut App, e: Vec<Event>| {
        *t += 0.1;
        frame(app, ctx, *t, e);
    };
    step(app, vec![Event::PointerMoved(from), button(from, true)]);
    for i in 1..=4 {
        step(app, vec![Event::PointerMoved(from.lerp(to, i as f32 / 4.0))]);
    }
    step(app, vec![button(to, false), Event::PointerGone]);
    step(app, vec![]);
}

#[test]
fn swipes() {
    let mut app = App::new(Default::default());
    app.set_library(vec![Track::parse("1\tt\ta\tb\t1\t200000\t0\t0\tm\tmp3\t0\t0").unwrap()]);
    let ctx = egui::Context::default();
    let mut t = 0.0;
    frame(&mut app, &ctx, t, vec![]);
    drag(&mut app, &ctx, &mut t, pos2(320.0, 450.0), pos2(80.0, 460.0));
    assert_eq!(app.tab, Tab::Albums, "влево — следующий раздел");
    drag(&mut app, &ctx, &mut t, pos2(60.0, 450.0), pos2(300.0, 440.0));
    assert_eq!(app.tab, Tab::Tracks, "вправо — предыдущий");
    drag(&mut app, &ctx, &mut t, pos2(60.0, 450.0), pos2(300.0, 450.0));
    assert_eq!(app.tab, Tab::Tracks, "левее первого раздела листать некуда");
    drag(&mut app, &ctx, &mut t, pos2(200.0, 600.0), pos2(190.0, 300.0));
    assert_eq!(app.tab, Tab::Tracks, "вертикальная прокрутка не листает");
    drag(&mut app, &ctx, &mut t, pos2(320.0, 80.0), pos2(80.0, 80.0));
    assert_eq!(app.tab, Tab::Tracks, "ряд фильтров прокручивается сам");
    app.pages.push(Page::Added);
    drag(&mut app, &ctx, &mut t, pos2(60.0, 450.0), pos2(300.0, 450.0));
    assert!(app.pages.is_empty(), "вправо на странице — назад");
}

#[test]
fn back_is_animated() {
    let mut app = App::new(Default::default());
    app.set_library(vec![Track::parse("1\tt\ta\tb\t1\t200000\t0\t0\tm\tmp3\t0\t0").unwrap()]);
    let ctx = egui::Context::default();
    app.pages.push(Page::Added);
    frame(&mut app, &ctx, 0.0, vec![]);
    app.event("backmove\t600\t1");
    frame(&mut app, &ctx, 0.1, vec![]);
    app.event("back");
    frame(&mut app, &ctx, 0.2, vec![]);
    assert!(app.pages.is_empty() && app.moving, "после «назад» идёт переход");
    frame(&mut app, &ctx, 0.4, vec![]);
    assert!(app.moving);
    frame(&mut app, &ctx, 1.0, vec![]);
    assert!(!app.moving, "переход заканчивается");
}

#[test]
fn inertia() {
    let mut app = App::new(Default::default());
    app.set_library((1..=200).map(|i| Track::parse(&format!("{i}\tt{i:03}\ta\tb\t1\t200000\t0\t0\tm\tmp3\t0\t0")).unwrap()).collect());
    let ctx = egui::Context::default();
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let mut t = 0.0;
    let mut step = |app: &mut App, e: Vec<Event>| {
        t += 0.016;
        frame(app, &ctx, t, e);
    };
    step(&mut app, vec![]);
    step(&mut app, vec![]);
    step(&mut app, vec![Event::PointerMoved(pos2(200.0, 600.0)), button(pos2(200.0, 600.0), true)]);
    for i in 1..=5 {
        step(&mut app, vec![Event::PointerMoved(pos2(200.0, 600.0 - 40.0 * i as f32))]);
    }
    step(&mut app, vec![button(pos2(200.0, 400.0), false), Event::PointerGone]);
    let released = app.scrolled;
    assert!(released > 150.0, "список едет за пальцем: {released}");
    for _ in 0..20 {
        step(&mut app, vec![]);
    }
    let gliding = app.scrolled;
    assert!(gliding > released + 300.0, "после броска катится дальше: {released} -> {gliding}");
    // касание на лету останавливает и не запускает трек
    step(&mut app, vec![Event::PointerMoved(pos2(200.0, 400.0)), button(pos2(200.0, 400.0), true)]);
    step(&mut app, vec![button(pos2(200.0, 400.0), false), Event::PointerGone]);
    let stopped = app.scrolled;
    for _ in 0..10 {
        step(&mut app, vec![]);
    }
    assert!((app.scrolled - stopped).abs() < 1.0, "остановился");
    assert!(app.current_id().is_none(), "касание на лету не нажимает");
    // обычное касание после остановки запускает трек
    step(&mut app, vec![Event::PointerMoved(pos2(200.0, 400.0)), button(pos2(200.0, 400.0), true)]);
    step(&mut app, vec![button(pos2(200.0, 400.0), false), Event::PointerGone]);
    step(&mut app, vec![]);
    assert!(app.current_id().is_some());
}

#[test]
fn list_keeps_place_across_swipes() {
    let mut app = App::new(Default::default());
    app.set_library((1..=200).map(|i| Track::parse(&format!("{i}\tt{i:03}\ta\tb\t1\t200000\t0\t0\tm\tmp3\t0\t0")).unwrap()).collect());
    let ctx = egui::Context::default();
    let mut t = 0.0;
    frame(&mut app, &ctx, t, vec![]);
    frame(&mut app, &ctx, 0.01, vec![]);
    drag(&mut app, &ctx, &mut t, pos2(200.0, 600.0), pos2(200.0, 300.0));
    let rest = |app: &mut App, t: &mut f64, expect: Option<f32>| {
        for _ in 0..200 {
            *t += 0.016;
            frame(app, &ctx, *t, vec![]);
            if let Some(e) = expect {
                assert!((app.scrolled - e).abs() < 1.0, "список дёрнулся: {} вместо {e}", app.scrolled);
            }
        }
    };
    rest(&mut app, &mut t, None);
    let place = app.scrolled;
    assert!(place > 200.0);
    drag(&mut app, &ctx, &mut t, pos2(320.0, 450.0), pos2(80.0, 450.0));
    assert_eq!(app.tab, Tab::Albums);
    rest(&mut app, &mut t, None);
    drag(&mut app, &ctx, &mut t, pos2(60.0, 450.0), pos2(300.0, 450.0));
    assert_eq!(app.tab, Tab::Tracks);
    // с первого же кадра въезда и до конца позиция одна и та же
    rest(&mut app, &mut t, Some(place));
}
