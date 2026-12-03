//! Предпросмотр интерфейса на ПК с вымышленной фонотекой.
//! `cargo run --example preview -- <папка>` сохраняет снимки экранов и выходит.
#[cfg(target_os = "android")]
fn main() {}

#[cfg(not(target_os = "android"))]
fn main() {
    use claudemusic::app::{App, Insets, Sheet, Tab};
    use claudemusic::model::Track;

    struct Preview {
        app: App,
        out: Option<std::path::PathBuf>,
        step: usize,
        frames: u32,
        since: std::time::Instant,
    }
    const SHOTS: [&str; 8] = ["tracks", "now", "queue", "albums", "filter", "menu", "search", "settings"];

    impl eframe::App for Preview {
        fn update(&mut self, ctx: &eframe::egui::Context, _: &mut eframe::Frame) {
            claudemusic::ui::draw(&mut self.app, ctx);
            self.app.cmds.clear();
            let Some(out) = self.out.clone() else { return };
            ctx.request_repaint();
            self.frames += 1;
            let shot = ctx.input(|i| i.events.iter().find_map(|e| match e {
                eframe::egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            }));
            if let Some(img) = shot {
                let file = std::fs::File::create(out.join(format!("{}.png", SHOTS[self.step]))).unwrap();
                let mut enc = png::Encoder::new(file, img.width() as u32, img.height() as u32);
                enc.set_color(png::ColorType::Rgba);
                let data: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
                enc.write_header().unwrap().write_image_data(&data).unwrap();
                self.step += 1;
                self.frames = 0;
                self.since = std::time::Instant::now();
                if self.step == SHOTS.len() {
                    std::process::exit(0);
                }
                let a = &mut self.app;
                match SHOTS[self.step] {
                    "now" => a.now_open = true,
                    "queue" => a.queue_open = true,
                    "albums" => {
                        a.now_open = false;
                        a.queue_open = false;
                        a.tab = Tab::Albums;
                    }
                    "filter" => {
                        a.tab = Tab::Tracks;
                        a.sheet = Some(Sheet::Filter);
                    }
                    "menu" => a.sheet = Some(Sheet::Menu(2)),
                    "search" => {
                        a.sheet = None;
                        a.open_search();
                        a.search = "ноч".into();
                        a.dirty();
                    }
                    "settings" => {
                        a.close_search();
                        a.sheet = Some(Sheet::Settings);
                    }
                    _ => {}
                }
            } else if self.frames % 40 == 20 && self.since.elapsed().as_secs_f32() > 1.5 {
                // обычные снимки ждут конца анимаций
                ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Screenshot(Default::default()));
            }
        }
    }

    let names = [
        ("Ночной экспресс", "Северный ветер", "Дороги"), ("Тёплый дождь", "Анна Лис", "Окна"), ("Signal Lost", "Orbit Nine", "Static Bloom"),
        ("Маяк", "Северный ветер", "Дороги"), ("Paper Planes at Dawn and a Very Long Title", "Mira Vale", "Small Hours"), ("Ёлки", "Анна Лис", "Окна"),
        ("Город спит", "Квартал 7", "Неон"), ("Aurora", "Orbit Nine", "Static Bloom"), ("Белые ночи", "Квартал 7", "Неон"),
        ("Low Tide", "Mira Vale", "Small Hours"), ("Утро в горах", "Тихий лес", "Тропы"), ("Cassette", "The Dials", "Rewind"),
    ];
    let tracks = (0..60)
        .map(|i| {
            let n = names[i % names.len()];
            let suffix = if i < names.len() { String::new() } else { format!(" {}", i / names.len() + 1) };
            let ext = ["mp3", "flac", "m4a"][i % 3];
            Track::parse(&format!("{}\t{}{suffix}\t{}\t{}\t{}\t{}\t{}\t7340000\tMusic\t{ext}\t{i}\t2024", i + 1, n.0, n.1, n.2, i % names.len() % 6 + 1, 140_000 + i * 7_300, 1_700_000_000 + i)).unwrap()
        })
        .collect();
    let mut app = App::new(Default::default());
    app.set_library(tracks);
    app.insets = Insets { top: 28.0, bottom: 14.0, keyboard: 0.0 };
    app.store.favorites = vec![1, 5];
    app.play_list(&(0..30).collect::<Vec<_>>(), 1);
    app.event("state\t1\t63000\t147300");
    let out = std::env::args().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([392.0, 830.0]),
        ..Default::default()
    };
    eframe::run_native("ClaudeMusic", options, Box::new(|_| Ok(Box::new(Preview { app, out, step: 0, frames: 0, since: std::time::Instant::now() })))).unwrap();
}
