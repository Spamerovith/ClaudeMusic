//! Фонотека, фильтры, сортировка и сохраняемые данные.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_id: i64,
    pub duration_ms: i64,
    pub added: i64,
    pub size: i64,
    pub folder: String,
    pub ext: String,
    pub track_no: i64,
    pub year: i64,
    key: String,
    pub title_key: String,
}

/// Нормализация для поиска: регистр и «ё».
pub fn norm(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

impl Track {
    pub fn finish(mut self) -> Self {
        self.title_key = norm(&self.title);
        self.key = norm(&format!("{} {} {}", self.title, self.artist, self.album));
        self
    }

    /// Все слова запроса должны встречаться в названии, исполнителе или альбоме.
    pub fn matches(&self, words: &[String]) -> bool {
        words.iter().all(|w| self.key.contains(w.as_str()))
    }

    /// Строка от Java: поля через табуляцию.
    pub fn parse(line: &str) -> Option<Track> {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 12 {
            return None;
        }
        let n = |i: usize| f[i].parse::<i64>().unwrap_or(0);
        let known = |s: &str, d: &str| if s.is_empty() || s == "<unknown>" { d.to_string() } else { s.to_string() };
        Some(
            Track {
                id: f[0].parse().ok()?,
                title: known(f[1], "Без названия"),
                artist: known(f[2], "Неизвестный исполнитель"),
                album: known(f[3], "Без альбома"),
                album_id: n(4),
                duration_ms: n(5),
                added: n(6),
                size: n(7),
                folder: f[8].to_string(),
                ext: f[9].to_uppercase(),
                track_no: n(10),
                year: n(11),
                ..Default::default()
            }
            .finish(),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum Sort {
    #[default]
    Title,
    Artist,
    Album,
    Added,
    Duration,
    Plays,
}

impl Sort {
    pub const ALL: [Sort; 6] = [Sort::Title, Sort::Artist, Sort::Album, Sort::Added, Sort::Duration, Sort::Plays];
    pub fn label(self) -> &'static str {
        match self {
            Sort::Title => "По названию",
            Sort::Artist => "По исполнителю",
            Sort::Album => "По альбому",
            Sort::Added => "По дате добавления",
            Sort::Duration => "По длительности",
            Sort::Plays => "По числу прослушиваний",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    /// 0 любая, 1 до 3 мин, 2 от 3 до 6, 3 дольше 6
    pub duration: u8,
    /// 0 всё время, иначе добавлено за N дней
    pub days: u32,
    pub ext: Option<String>,
    pub folder: Option<String>,
    pub only_fav: bool,
    pub never_played: bool,
}

impl Filter {
    pub fn count(&self) -> usize {
        [self.duration != 0, self.days != 0, self.ext.is_some(), self.folder.is_some(), self.only_fav, self.never_played]
            .iter()
            .filter(|x| **x)
            .count()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Playlist {
    pub name: String,
    pub ids: Vec<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub favorites: Vec<i64>,
    pub playlists: Vec<Playlist>,
    pub plays: BTreeMap<i64, u32>,
    pub history: Vec<i64>,
    pub accent: usize,
    pub art_accent: bool,
    pub black: bool,
    pub hide_short: bool,
    pub sort: Sort,
    pub desc: bool,
    pub queue: Vec<i64>,
    pub original: Vec<i64>,
    pub index: usize,
    pub position: i64,
    pub shuffle: bool,
    pub repeat: u8,
    pub speed: f32,
    pub auto_update: bool,
    pub glass: bool,
    pub last_check: i64,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            favorites: vec![],
            playlists: vec![],
            plays: BTreeMap::new(),
            history: vec![],
            accent: 0,
            art_accent: true,
            black: false,
            hide_short: true,
            sort: Sort::Title,
            desc: false,
            queue: vec![],
            original: vec![],
            index: 0,
            position: 0,
            shuffle: false,
            repeat: 0,
            speed: 1.0,
            auto_update: true,
            glass: true,
            last_check: 0,
        }
    }
}

impl Store {
    pub fn is_fav(&self, id: i64) -> bool {
        self.favorites.contains(&id)
    }
    pub fn toggle_fav(&mut self, id: i64) -> bool {
        if let Some(i) = self.favorites.iter().position(|x| *x == id) {
            self.favorites.remove(i);
            false
        } else {
            self.favorites.insert(0, id);
            true
        }
    }
    pub fn played(&mut self, id: i64) {
        *self.plays.entry(id).or_insert(0) += 1;
    }
    pub fn remember(&mut self, id: i64) {
        self.history.retain(|x| *x != id);
        self.history.insert(0, id);
        self.history.truncate(100);
    }
}

pub struct Group {
    pub name: String,
    pub sub: String,
    pub tracks: Vec<usize>,
}

#[derive(Default)]
pub struct Library {
    pub tracks: Vec<Track>,
    by_id: HashMap<i64, usize>,
    pub albums: Vec<Group>,
    pub artists: Vec<Group>,
    pub exts: Vec<String>,
    pub folders: Vec<String>,
}

impl Library {
    pub fn new(mut tracks: Vec<Track>, hide_short: bool) -> Library {
        if hide_short {
            tracks.retain(|t| t.duration_ms == 0 || t.duration_ms >= 30_000);
        }
        let by_id = tracks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        let mut albums: BTreeMap<(String, i64), Vec<usize>> = BTreeMap::new();
        let mut artists: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
        let (mut exts, mut folders) = (HashSet::new(), HashSet::new());
        for (i, t) in tracks.iter().enumerate() {
            albums.entry((norm(&t.album), t.album_id)).or_default().push(i);
            artists.entry((norm(&t.artist), t.artist.clone())).or_default().push(i);
            if !t.ext.is_empty() {
                exts.insert(t.ext.clone());
            }
            if !t.folder.is_empty() {
                folders.insert(t.folder.clone());
            }
        }
        let albums = albums
            .into_values()
            .map(|mut v| {
                v.sort_by_key(|&i| (tracks[i].track_no, tracks[i].title_key.clone()));
                let first = &tracks[v[0]];
                let mixed = v.iter().any(|&i| tracks[i].artist != first.artist);
                let sub = if mixed { "Разные исполнители".into() } else { first.artist.clone() };
                Group { name: first.album.clone(), sub, tracks: v }
            })
            .collect();
        let artists = artists
            .into_iter()
            .map(|((_, name), mut v)| {
                v.sort_by_key(|&i| tracks[i].title_key.clone());
                let sub = plural(v.len(), "трек", "трека", "треков");
                Group { name, sub, tracks: v }
            })
            .collect();
        let mut exts: Vec<String> = exts.into_iter().collect();
        exts.sort();
        let mut folders: Vec<String> = folders.into_iter().collect();
        folders.sort();
        Library { tracks, by_id, albums, artists, exts, folders }
    }

    pub fn index_of(&self, id: i64) -> Option<usize> {
        self.by_id.get(&id).copied()
    }
    pub fn get(&self, id: i64) -> Option<&Track> {
        self.index_of(id).map(|i| &self.tracks[i])
    }
    pub fn indices(&self, ids: &[i64]) -> Vec<usize> {
        ids.iter().filter_map(|id| self.index_of(*id)).collect()
    }

    /// Поиск + фильтры + сортировка над набором `base`. `keep_order` сохраняет порядок набора.
    pub fn query(&self, base: &[usize], text: &str, f: &Filter, store: &Store, now: i64, keep_order: bool) -> Vec<usize> {
        let words: Vec<String> = norm(text).split_whitespace().map(String::from).collect();
        let favs: HashSet<i64> = store.favorites.iter().copied().collect();
        let mut out: Vec<usize> = base
            .iter()
            .copied()
            .filter(|&i| {
                let t = &self.tracks[i];
                let d = t.duration_ms;
                t.matches(&words)
                    && match f.duration {
                        1 => d < 180_000,
                        2 => (180_000..=360_000).contains(&d),
                        3 => d > 360_000,
                        _ => true,
                    }
                    && (f.days == 0 || now - t.added <= f.days as i64 * 86_400)
                    && f.ext.as_ref().map_or(true, |e| *e == t.ext)
                    && f.folder.as_ref().map_or(true, |e| *e == t.folder)
                    && (!f.only_fav || favs.contains(&t.id))
                    && (!f.never_played || !store.plays.contains_key(&t.id))
            })
            .collect();
        if !keep_order {
            let t = &self.tracks;
            let plays = |i: usize| store.plays.get(&t[i].id).copied().unwrap_or(0);
            out.sort_by(|&a, &b| {
                let (x, y) = (&t[a], &t[b]);
                let o = match store.sort {
                    Sort::Title => x.title_key.cmp(&y.title_key),
                    Sort::Artist => norm(&x.artist).cmp(&norm(&y.artist)),
                    Sort::Album => norm(&x.album).cmp(&norm(&y.album)).then(x.track_no.cmp(&y.track_no)),
                    Sort::Added => x.added.cmp(&y.added),
                    Sort::Duration => x.duration_ms.cmp(&y.duration_ms),
                    Sort::Plays => plays(a).cmp(&plays(b)),
                };
                let o = if store.desc { o.reverse() } else { o };
                o.then_with(|| x.title_key.cmp(&y.title_key))
            });
        }
        out
    }
}

pub fn plural(n: usize, one: &str, few: &str, many: &str) -> String {
    let w = match (n % 10, n % 100) {
        (1, h) if h != 11 => one,
        (2..=4, h) if !(12..=14).contains(&h) => few,
        _ => many,
    };
    format!("{n} {w}")
}

pub fn time(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: i64, title: &str, artist: &str, dur: i64) -> Track {
        Track::parse(&format!("{id}\t{title}\t{artist}\tA\t1\t{dur}\t{id}\t1\tMusic\tmp3\t0\t0")).unwrap()
    }

    #[test]
    fn search_filter_sort() {
        let lib = Library::new(vec![track(1, "Ёлка", "Кино", 100_000), track(2, "Арбуз", "Ария", 400_000), track(3, "x", "y", 5_000)], true);
        assert_eq!(lib.tracks.len(), 2);
        let all = [0, 1];
        let mut s = Store::default();
        assert_eq!(lib.query(&all, "елка кино", &Filter::default(), &s, 0, false), vec![0]);
        assert_eq!(lib.query(&all, "", &Filter::default(), &s, 0, false), vec![1, 0]);
        s.desc = true;
        assert_eq!(lib.query(&all, "", &Filter::default(), &s, 0, false), vec![0, 1]);
        let f = Filter { duration: 3, ..Default::default() };
        assert_eq!(lib.query(&all, "", &f, &s, 0, false), vec![1]);
        assert!(s.toggle_fav(1));
        let f = Filter { only_fav: true, ..Default::default() };
        assert_eq!(lib.query(&all, "", &f, &s, 0, false), vec![0]);
    }

    #[test]
    fn words() {
        assert_eq!(plural(21, "трек", "трека", "треков"), "21 трек");
        assert_eq!(plural(12, "трек", "трека", "треков"), "12 треков");
        assert_eq!(time(3_725_000), "1:02:05");
    }
}
