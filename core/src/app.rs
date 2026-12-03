//! Состояние приложения, очередь воспроизведения и обмен с Android.
//! Команды наружу — строки с полями через табуляцию.
use crate::model::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Tracks,
    Albums,
    Artists,
    Favorites,
    Playlists,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Page {
    Album(usize),
    Artist(usize),
    Playlist(usize),
    Added,
    Frequent,
    Recent,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Sheet {
    Update,
    Sort,
    Filter,
    Settings,
    Menu(i64),
    AddTo(i64),
    Info(i64),
    Sleep,
    Speed,
    PlaylistMenu(usize),
}

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct Update {
    pub version: String,
    pub url: String,
    pub notes: String,
    /// проценты загрузки, пока идёт установка
    pub progress: Option<u8>,
}

/// «v1.10.0» новее «1.9.3».
pub fn newer(tag: &str, current: &str) -> bool {
    let parse = |s: &str| {
        let mut v = [0u32; 3];
        for (slot, part) in v.iter_mut().zip(s.trim().trim_start_matches(['v', 'V']).split('.')) {
            *slot = part.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0);
        }
        v
    };
    parse(tag) > parse(current)
}

pub enum Art {
    Requested,
    Missing,
    Ready(egui::TextureHandle, egui::Color32),
}

#[derive(Default)]
pub struct Insets {
    pub top: f32,
    pub bottom: f32,
    pub keyboard: f32,
}

#[derive(PartialEq)]
pub enum Access {
    Unknown,
    Denied,
    Granted,
}

pub struct App {
    dir: PathBuf,
    pub store: Store,
    pub lib: Library,
    raw: Vec<Track>,
    pub access: Access,
    pub loading: bool,
    pub update: Option<Update>,
    manual_check: bool,
    /// предложение обновиться ждёт, пока освободится экран
    offer: bool,
    /// версия, которую уже предлагали после запуска
    offered: Option<String>,
    pub cmds: Vec<String>,

    pub tab: Tab,
    pub pages: Vec<Page>,
    pub sheet: Option<Sheet>,
    pub shown_sheet: Option<Sheet>,
    pub now_open: bool,
    pub queue_open: bool,
    pub search_open: bool,
    pub search: String,
    pub filter: Filter,
    pub insets: Insets,
    pub toast: Option<(String, Instant)>,
    pub input_rect: Option<[i32; 4]>,
    pub art: HashMap<i64, Art>,
    /// когда обложку показывали в последний раз
    pub art_seen: HashMap<i64, u64>,
    pub art_clock: u64,
    pub scroll_to_top: bool,
    /// растёт при любом изменении, влияющем на списки
    pub generation: u64,
    /// насколько далеко протянут системный жест «назад», 0..1
    pub back_progress: f32,
    /// куда уезжает экран при возврате: 1 вправо, -1 влево
    pub back_side: f32,
    /// идёт смена экрана
    pub moving: bool,
    /// высота нижних стеклянных панелей, под которые уходят списки
    pub under: f32,
    /// касание поймало катящийся список и не должно нажимать
    pub caught: bool,
    /// позиция последнего прокручиваемого списка
    pub scrolled: f32,
    /// скорость свайпа между разделами, точек в секунду
    pub fling: f32,
    /// частота экрана, Гц
    pub rate: f32,
    /// плеер ещё выезжает или уезжает
    pub player_moving: bool,
    pub cache: Option<(u64, String, Vec<usize>)>,

    pub playing: bool,
    /// плеер Android уже открыл текущий трек
    loaded: bool,
    position: i64,
    duration: i64,
    stamp: Instant,
    counted: bool,
    pub sleep_left: i64,
    pub seek_preview: Option<f32>,
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl App {
    pub fn new(dir: PathBuf) -> App {
        let store: Store = std::fs::read_to_string(dir.join("store.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        App {
            dir,
            store,
            lib: Library::default(),
            raw: vec![],
            access: Access::Unknown,
            loading: true,
            update: None,
            manual_check: false,
            offer: false,
            offered: None,
            cmds: vec![],
            tab: Tab::Tracks,
            pages: vec![],
            sheet: None,
            shown_sheet: None,
            now_open: false,
            queue_open: false,
            search_open: false,
            search: String::new(),
            filter: Filter::default(),
            insets: Insets::default(),
            toast: None,
            input_rect: None,
            art: HashMap::new(),
            art_seen: HashMap::new(),
            art_clock: 0,
            scroll_to_top: false,
            generation: 1,
            back_progress: 0.0,
            back_side: 1.0,
            moving: false,
            under: 0.0,
            caught: false,
            scrolled: 0.0,
            fling: 0.0,
            rate: 60.0,
            player_moving: false,
            cache: None,
            playing: false,
            loaded: false,
            position: 0,
            duration: 0,
            stamp: Instant::now(),
            counted: false,
            sleep_left: 0,
            seek_preview: None,
        }
    }

    pub fn save(&self) {
        if self.dir.as_os_str().is_empty() {
            return;
        }
        if let Ok(s) = serde_json::to_string(&self.store) {
            let tmp = self.dir.join("store.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(tmp, self.dir.join("store.json"));
            }
        }
    }

    pub fn cmd(&mut self, c: impl Into<String>) {
        self.cmds.push(c.into());
    }
    pub fn dirty(&mut self) {
        self.generation += 1;
    }
    pub fn say(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()));
    }

    pub fn set_library(&mut self, tracks: Vec<Track>) {
        self.raw = tracks;
        self.loading = false;
        self.access = Access::Granted;
        self.rebuild();
    }

    pub fn rebuild(&mut self) {
        // Страницы ссылаются на номера альбомов, после пересборки они недействительны.
        self.pages.retain(|p| matches!(p, Page::Playlist(_) | Page::Added | Page::Frequent | Page::Recent));
        self.lib = Library::new(self.raw.clone(), self.store.hide_short);
        let current = self.current_id();
        let lib = &self.lib;
        let s = &mut self.store;
        s.queue.retain(|id| lib.get(*id).is_some());
        s.original.retain(|id| lib.get(*id).is_some());
        match current.and_then(|id| s.queue.iter().position(|x| *x == id)) {
            Some(i) => s.index = i,
            None => {
                s.index = s.index.min(s.queue.len().saturating_sub(1));
                s.position = 0;
                if current.is_some() && self.loaded {
                    self.loaded = false;
                    self.playing = false;
                    self.cmd("stop");
                }
            }
        }
        if !self.loaded {
            self.position = self.store.position;
            self.duration = self.current().map_or(0, |t| t.duration_ms);
        }
        self.dirty();
    }

    /// Приложение открыли: `fresh` — запуск, иначе возврат из фона.
    pub fn opened(&mut self, fresh: bool) {
        if fresh {
            // при каждом запуске предлагаем заново, даже если в прошлый раз нажали «Позже»
            self.offered = None;
        } else if unix_now() - self.store.last_check < 600 {
            return;
        }
        if self.store.auto_update {
            self.check_update(false);
        }
    }

    /// Показывает отложенное предложение, как только экран освободился.
    pub fn offer_update(&mut self) {
        if self.offer && self.sheet.is_none() && !self.now_open && !self.search_open {
            self.offer = false;
            self.sheet = Some(Sheet::Update);
        }
    }

    pub fn check_update(&mut self, manual: bool) {
        self.manual_check = manual;
        if manual {
            self.say("Проверяю обновления…");
        }
        self.cmd("update_check");
    }

    fn release(&mut self, tag: &str, url: &str, notes: &str) {
        self.store.last_check = unix_now();
        self.save();
        let manual = std::mem::take(&mut self.manual_check);
        if self.update.as_ref().is_some_and(|u| u.progress.is_some()) {
            return;
        }
        if newer(tag, VERSION) && !url.is_empty() {
            let version = tag.trim_start_matches(['v', 'V']).to_string();
            let new = self.offered.as_deref() != Some(version.as_str());
            self.offered = Some(version.clone());
            self.update = Some(Update { version, url: url.into(), notes: notes.into(), progress: None });
            if manual {
                self.sheet = Some(Sheet::Update);
            } else if new {
                self.offer = true;
                self.offer_update();
            }
        } else {
            self.update = None;
            if manual {
                self.say("Установлена последняя версия");
            }
        }
    }

    pub fn install_update(&mut self) {
        if let Some(u) = &mut self.update {
            if u.progress.is_none() {
                u.progress = Some(0);
                let url = u.url.clone();
                self.cmd(format!("update_install\t{url}"));
            }
        }
    }

    pub fn current_id(&self) -> Option<i64> {
        self.store.queue.get(self.store.index).copied()
    }
    pub fn current(&self) -> Option<&Track> {
        self.current_id().and_then(|id| self.lib.get(id))
    }
    pub fn duration(&self) -> i64 {
        if self.duration > 0 { self.duration } else { self.current().map_or(0, |t| t.duration_ms) }
    }
    pub fn position(&self) -> i64 {
        let mut p = self.position;
        if self.playing {
            p += (self.stamp.elapsed().as_millis().min(1500) as f32 * self.store.speed) as i64;
        }
        p.clamp(0, self.duration().max(0))
    }

    fn load(&mut self, from: i64, autoplay: bool) {
        let Some(t) = self.current().cloned() else { return };
        self.position = from;
        self.duration = t.duration_ms;
        self.stamp = Instant::now();
        self.playing = autoplay;
        self.loaded = true;
        self.counted = false;
        self.store.position = from;
        self.store.remember(t.id);
        let speed = self.store.speed;
        self.cmd(format!("play\t{}\t{}\t{}\t{}\t{}\t{}\t{}", t.id, from, autoplay as u8, speed, t.album_id, clean(&t.title), clean(&t.artist)));
        self.dirty();
        self.save();
    }

    /// Запустить список с выбранной позиции.
    pub fn play_list(&mut self, list: &[usize], at: usize) {
        let ids: Vec<i64> = list.iter().map(|&i| self.lib.tracks[i].id).collect();
        if ids.is_empty() {
            return;
        }
        let at = at.min(ids.len() - 1);
        self.store.original = ids.clone();
        self.store.queue = ids;
        self.store.index = at;
        if self.store.shuffle {
            self.shuffle_queue();
        }
        self.load(0, true);
    }

    pub fn shuffle_list(&mut self, list: &[usize]) {
        if list.is_empty() {
            return;
        }
        self.store.shuffle = true;
        let at = (random(unix_now() as u64) % list.len() as u64) as usize;
        self.play_list(list, at);
    }

    /// Текущий трек становится первым, остальные перемешиваются.
    fn shuffle_queue(&mut self) {
        let s = &mut self.store;
        if s.queue.is_empty() {
            return;
        }
        s.queue.swap(0, s.index);
        s.index = 0;
        let mut seed = unix_now() as u64 ^ s.queue[0] as u64 ^ self.stamp.elapsed().as_nanos() as u64;
        for i in (2..s.queue.len()).rev() {
            seed = random(seed);
            let j = 1 + (seed % i as u64) as usize;
            s.queue.swap(i, j);
        }
    }

    pub fn toggle_shuffle(&mut self) {
        self.store.shuffle = !self.store.shuffle;
        if self.store.shuffle {
            self.store.original = self.store.queue.clone();
            self.shuffle_queue();
        } else if let Some(id) = self.current_id() {
            let s = &mut self.store;
            let mut restored: Vec<i64> = s.original.iter().copied().filter(|x| s.queue.contains(x)).collect();
            let extra: Vec<i64> = s.queue.iter().copied().filter(|x| !restored.contains(x)).collect();
            restored.extend(extra);
            s.index = restored.iter().position(|x| *x == id).unwrap_or(0);
            s.queue = restored;
        }
        self.save();
    }

    pub fn cycle_repeat(&mut self) {
        self.store.repeat = (self.store.repeat + 1) % 3;
        let m = ["Повтор выключен", "Повтор всей очереди", "Повтор одного трека"][self.store.repeat as usize];
        self.say(m);
        self.save();
    }

    pub fn toggle_play(&mut self) {
        if self.current().is_none() {
            return;
        }
        if !self.loaded {
            let p = self.position;
            self.load(p, true);
        } else if self.playing {
            self.position = self.position();
            self.playing = false;
            self.cmd("pause");
        } else {
            self.playing = true;
            self.stamp = Instant::now();
            self.cmd("resume");
        }
    }

    pub fn next(&mut self, auto: bool) {
        let n = self.store.queue.len();
        if n == 0 {
            return;
        }
        if auto && self.store.repeat == 2 {
            self.load(0, true);
        } else if self.store.index + 1 < n {
            self.store.index += 1;
            self.load(0, true);
        } else if self.store.repeat != 0 || !auto {
            self.store.index = 0;
            self.load(0, true);
        } else {
            self.store.index = 0;
            self.load(0, false);
        }
    }

    pub fn prev(&mut self) {
        let n = self.store.queue.len();
        if n == 0 {
            return;
        }
        if self.position() > 3000 || (self.store.index == 0 && self.store.repeat == 0) {
            self.seek(0);
        } else {
            self.store.index = (self.store.index + n - 1) % n;
            self.load(0, true);
        }
    }

    pub fn jump(&mut self, i: usize) {
        if i < self.store.queue.len() {
            self.store.index = i;
            self.load(0, true);
        }
    }

    pub fn seek(&mut self, ms: i64) {
        self.position = ms.clamp(0, self.duration().max(0));
        self.stamp = Instant::now();
        self.store.position = self.position;
        if self.loaded {
            let p = self.position;
            self.cmd(format!("seek\t{p}"));
        }
    }

    pub fn play_next(&mut self, id: i64) {
        self.enqueue(id, true);
        self.say("Сыграет следующим");
    }
    pub fn add_to_queue(&mut self, id: i64) {
        self.enqueue(id, false);
        self.say("Добавлено в очередь");
    }
    fn enqueue(&mut self, id: i64, next: bool) {
        if self.current_id() == Some(id) {
            return;
        }
        if self.store.queue.is_empty() {
            self.store.queue = vec![id];
            self.store.original = vec![id];
            self.store.index = 0;
            self.load(0, false);
            return;
        }
        if let Some(i) = self.store.queue.iter().position(|x| *x == id) {
            self.store.queue.remove(i);
            if i < self.store.index {
                self.store.index -= 1;
            }
        }
        let at = if next { self.store.index + 1 } else { self.store.queue.len() };
        self.store.queue.insert(at, id);
        if !self.store.original.contains(&id) {
            self.store.original.push(id);
        }
        self.save();
    }

    pub fn unqueue(&mut self, i: usize) {
        if i >= self.store.queue.len() || i == self.store.index {
            return;
        }
        let id = self.store.queue.remove(i);
        self.store.original.retain(|x| *x != id);
        if i < self.store.index {
            self.store.index -= 1;
        }
        self.save();
    }

    pub fn favorite(&mut self, id: i64) {
        let on = self.store.toggle_fav(id);
        self.say(if on { "Добавлено в избранное" } else { "Убрано из избранного" });
        self.cmd("vibrate");
        self.dirty();
        self.save();
    }

    pub fn set_speed(&mut self, v: f32) {
        self.position = self.position();
        self.stamp = Instant::now();
        self.store.speed = v;
        if self.loaded {
            self.cmd(format!("speed\t{v}"));
        }
        self.save();
    }

    /// Есть ли на основном экране, куда возвращаться.
    pub fn can_go_back(&self) -> bool {
        self.search_open || !self.pages.is_empty() || self.tab != Tab::Tracks
    }

    pub fn back(&mut self) {
        self.back_progress = 0.0;
        if self.sheet.is_some() {
            self.sheet = None;
        } else if self.queue_open {
            self.queue_open = false;
        } else if self.now_open {
            self.now_open = false;
        } else if self.search_open {
            self.close_search();
        } else if self.pages.pop().is_some() {
            self.dirty();
        } else if self.tab != Tab::Tracks {
            self.tab = Tab::Tracks;
            self.dirty();
        } else {
            self.cmd("exit");
        }
    }

    pub fn open_search(&mut self) {
        self.search_open = true;
        self.input_rect = None;
        self.dirty();
    }
    pub fn close_search(&mut self) {
        self.search_open = false;
        self.search.clear();
        self.input_rect = None;
        self.cmd("input_hide");
        self.dirty();
    }

    pub fn event(&mut self, line: &str) {
        let f: Vec<&str> = line.split('\t').collect();
        let num = |i: usize| f.get(i).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        match f[0] {
            "state" => {
                self.playing = num(1) != 0;
                self.position = num(2);
                if num(3) > 0 {
                    self.duration = num(3);
                }
                self.stamp = Instant::now();
                self.store.position = self.position;
                if !self.counted && self.playing && self.position > (self.duration() / 2).min(60_000) {
                    self.counted = true;
                    if let Some(id) = self.current_id() {
                        self.store.played(id);
                        self.save();
                        self.dirty();
                    }
                }
                if !self.playing {
                    self.save();
                }
            }
            "completed" => self.next(true),
            "next" => self.next(false),
            "prev" => self.prev(),
            "toggle" => self.toggle_play(),
            "play" if !self.playing => self.toggle_play(),
            "pause" if self.playing => self.toggle_play(),
            "seek" => self.seek(num(1)),
            "stopped" => {
                self.position = self.position();
                self.playing = false;
                self.loaded = false;
                self.store.position = self.position;
                self.save();
            }
            "error" => {
                self.playing = false;
                self.loaded = false;
                self.say("Не удалось воспроизвести этот файл");
            }
            "sleep" => self.sleep_left = num(1),
            "back" => self.back(),
            // жест «назад»: прогресс в тысячных и край (1 — справа)
            "backmove" => {
                self.back_progress = (num(1) as f32 / 1000.0).clamp(0.0, 1.0);
                self.back_side = if num(2) == 1 { -1.0 } else { 1.0 };
            }
            "backcancel" => self.back_progress = 0.0,
            "opened" => self.opened(num(1) == 1),
            "rate" => self.rate = (num(1) as f32).clamp(30.0, 240.0),
            "release" => {
                let s = |i: usize| f.get(i).copied().unwrap_or("");
                self.release(s(1), s(2), s(3));
            }
            "update_progress" => {
                if let Some(u) = &mut self.update {
                    u.progress = Some(num(1).clamp(0, 100) as u8);
                }
            }
            "update_error" => {
                if let Some(u) = &mut self.update {
                    u.progress = None;
                }
                let manual = std::mem::take(&mut self.manual_check);
                let text = f.get(1).copied().unwrap_or("");
                if !text.is_empty() && (manual || self.update.is_some()) {
                    self.say(text);
                }
            }
            "text" => {
                self.search = f.get(1).copied().unwrap_or("").to_string();
                self.scroll_to_top = true;
                self.dirty();
            }
            "newlist" => {
                let name = f.get(2).copied().unwrap_or("").trim().to_string();
                if !name.is_empty() {
                    let add = num(1);
                    let ids = if add > 0 { vec![add] } else { vec![] };
                    self.store.playlists.push(Playlist { name, ids });
                    self.say("Плейлист создан");
                    self.dirty();
                    self.save();
                }
            }
            "rename" => {
                let name = f.get(2).copied().unwrap_or("").trim().to_string();
                if let (false, Some(p)) = (name.is_empty(), self.store.playlists.get_mut(num(1) as usize)) {
                    p.name = name;
                    self.save();
                }
            }
            "insets" => {
                self.insets = Insets { top: num(1) as f32, bottom: num(2) as f32, keyboard: num(3) as f32 };
            }
            "denied" => {
                self.access = Access::Denied;
                self.loading = false;
            }
            "scanning" => self.loading = self.lib.tracks.is_empty(),
            _ => {}
        }
    }

    pub fn art_loaded(&mut self, ctx: &egui::Context, album: i64, w: usize, h: usize, argb: &[i32]) {
        if w == 0 || h == 0 || argb.len() < w * h {
            self.art.insert(album, Art::Missing);
            return;
        }
        let mut rgba = Vec::with_capacity(w * h * 4);
        for &p in &argb[..w * h] {
            let p = p as u32;
            rgba.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8, 255]);
        }
        // Память под текстуры ограничена. Выгружаем понемногу самые давние: сброс всего разом
        // заставлял заново грузить видимые обложки и давал рывок посреди прокрутки.
        let mut ready: Vec<(u64, i64)> = self.art.iter().filter(|a| matches!(a.1, Art::Ready(..))).map(|a| (self.art_seen.get(a.0).copied().unwrap_or(0), *a.0)).collect();
        if ready.len() >= 140 {
            ready.sort_unstable();
            let keep = self.current().map(|t| t.album_id);
            for (_, id) in ready.into_iter().take(20) {
                if Some(id) != keep {
                    self.art.remove(&id);
                }
            }
        }
        let accent = vivid(&rgba);
        let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
        let tex = ctx.load_texture(format!("art{album}"), img, egui::TextureOptions::LINEAR);
        self.art.insert(album, Art::Ready(tex, accent));
    }
}

/// Время кадра по сетке развёртки. Замер в начале отрисовки дрожит на несколько миллисекунд,
/// и движение с ним выглядит рваным, хотя кадры выходят ровно.
pub fn frame_time(previous: f64, real: f64, period: f64, continuous: bool) -> f64 {
    if !continuous {
        return real.max(previous);
    }
    let steps = ((real - previous) / period).round().max(1.0);
    let ideal = previous + steps * period;
    if (ideal - real).abs() > 4.0 * period {
        return real.max(previous);
    }
    // понемногу подтягиваемся к настоящим часам
    ideal + (real - ideal) * 0.04
}

pub fn random(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Акцентный цвет обложки: среднее с весом по насыщенности, поднятое по яркости.
fn vivid(rgba: &[u8]) -> egui::Color32 {
    let (mut r, mut g, mut b, mut n) = (0f32, 0f32, 0f32, 0f32);
    for p in rgba.chunks_exact(4).step_by(7) {
        let max = p[0].max(p[1]).max(p[2]) as f32;
        let min = p[0].min(p[1]).min(p[2]) as f32;
        let w = (max - min).powi(2) + 1.0;
        r += p[0] as f32 * w;
        g += p[1] as f32 * w;
        b += p[2] as f32 * w;
        n += w;
    }
    let (r, g, b) = (r / n.max(1.0), g / n.max(1.0), b / n.max(1.0));
    let k = 225.0 / r.max(g).max(b).max(1.0);
    let lift = |v: f32| (v * k * 0.85 + 255.0 * 0.15).min(255.0) as u8;
    egui::Color32::from_rgb(lift(r), lift(g), lift(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut a = App::new(PathBuf::new());
        a.set_library((1..=5).map(|i| Track::parse(&format!("{i}\tt{i}\ta\tb\t1\t200000\t0\t0\tm\tmp3\t0\t0")).unwrap()).collect());
        a
    }

    #[test]
    fn queue_flow() {
        let mut a = app();
        a.play_list(&[0, 1, 2], 1);
        assert_eq!(a.current_id(), Some(2));
        a.next(true);
        assert_eq!(a.current_id(), Some(3));
        a.next(true);
        assert!(!a.playing, "конец очереди без повтора");
        a.store.repeat = 2;
        a.next(true);
        assert_eq!(a.store.index, 0);
        a.play_next(5);
        assert_eq!(a.store.queue, vec![1, 5, 2, 3]);
        a.toggle_shuffle();
        assert_eq!(a.current_id(), Some(1));
        assert_eq!(a.store.queue.len(), 4);
        a.toggle_shuffle();
        assert_eq!(a.store.queue, vec![1, 5, 2, 3]);
        a.unqueue(2);
        assert_eq!(a.store.queue, vec![1, 5, 3]);
    }

    #[test]
    fn steady_frames() {
        let period = 1.0 / 120.0;
        let (mut t, mut worst) = (0.0, 0.0f64);
        for i in 1..600 {
            // замеры дрожат на ±3 мс
            let real = i as f64 * period + if i % 2 == 0 { 0.003 } else { -0.003 };
            let next = frame_time(t, real, period, true);
            if i > 5 {
                worst = worst.max((next - t - period).abs());
            }
            t = next;
        }
        assert!(worst < 0.0006, "шаг должен быть ровным: {worst}");
        assert_eq!(frame_time(1.0, 5.0, period, false), 5.0);
    }

    #[test]
    fn offer_on_open() {
        let mut a = app();
        let found = "release	v99.0.0	https://x/a.apk	";
        // недавняя проверка не мешает проверить при запуске
        a.store.last_check = unix_now();
        a.event("opened	1");
        assert!(a.cmds.iter().any(|c| c == "update_check"));
        a.event(found);
        assert_eq!(a.sheet, Some(Sheet::Update));
        // «Позже»: при возврате из фона не надоедаем, при новом запуске предлагаем снова
        a.sheet = None;
        a.event(found);
        assert_eq!(a.sheet, None);
        a.event("opened	1");
        a.now_open = true;
        a.event(found);
        assert_eq!(a.sheet, None, "поверх плеера не выскакивает");
        a.now_open = false;
        a.offer_update();
        assert_eq!(a.sheet, Some(Sheet::Update));
    }

    #[test]
    fn updates() {
        assert!(newer("v1.10.0", "1.9.3"));
        assert!(!newer("v1.1.0", "1.1.0"));
        let mut a = app();
        a.event("release\tv99.0.0\thttps://x/a.apk\tновое");
        assert_eq!(a.sheet, Some(Sheet::Update));
        a.install_update();
        assert!(a.cmds.iter().any(|c| c == "update_install\thttps://x/a.apk"));
        a.event("update_error\tНет сети");
        assert!(a.update.as_ref().unwrap().progress.is_none());
    }

    #[test]
    fn events() {
        let mut a = app();
        a.play_list(&[0, 1], 0);
        a.event("state\t1\t150000\t200000");
        assert_eq!(a.store.plays.get(&1), Some(&1));
        a.event("newlist\t1\tДорога");
        assert_eq!(a.store.playlists[0].ids, vec![1]);
        a.event("completed");
        assert_eq!(a.current_id(), Some(2));
        assert!(a.cmds.iter().any(|c| c.starts_with("play\t2")));
    }
}
