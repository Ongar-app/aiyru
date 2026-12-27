//! Записи камер и видеорегистраторов: чинит MPEG-PS перед переупаковкой в MP4.
//!
//! Регистраторы пишут MPEG-PS (часто под именем .mp4) с двумя бедами:
//! - у картинки и звука разные часы, а отдельные пакеты прыгают на часы вперёд или назад,
//!   из-за чего ffmpeg сдвигает звук относительно картинки;
//! - звук AAC подписан как G.711, и вместо речи слышен шум; часть его пакетов побита.
//! Здесь метки времени и подпись звука исправляются прямо в файле, побитые пакеты звука
//! становятся заполнителем. Длина файла не меняется.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Скачок меток больше этого (10 с при 90 кГц): сбой часов, а не пауза в записи.
const JUMP: i64 = 10 * 90_000;
/// С какой метки начинается исправленная запись.
const BASE: i64 = 90_000;
/// Тип потока AAC (ADTS) в карте потоков MPEG.
const TYPE_AAC: u8 = 0x0f;
/// Пакет-заполнитель: его пропускает любой проигрыватель.
const PADDING: u8 = 0xbe;

/// Часы одного потока.
#[derive(Default)]
struct Clock {
    off: i64,
    /// Поправка до последнего скачка: если скакнул один пакет, к ней возвращаемся.
    prev: Option<i64>,
    last: Option<i64>,
}

#[derive(Default)]
struct Clocks {
    streams: HashMap<u8, Clock>,
    /// Самая поздняя выданная метка среди всех потоков.
    now: Option<i64>,
    jumps: usize,
}

impl Clocks {
    /// Исправленная метка для пакета потока `id`.
    fn fix(&mut self, id: u8, raw: i64) -> i64 {
        let now = self.now.unwrap_or(BASE);
        let c = self.streams.entry(id).or_default();
        let near = |t: i64, last: i64| (t - last).abs() <= JUMP;
        match c.last {
            None => c.off = now - raw,
            Some(last) => {
                if let Some(p) = c.prev.filter(|p| near(raw + p, last)) {
                    c.off = p;
                    c.prev = None;
                } else if !near(raw + c.off, last) {
                    // Уже внутри сбоя прежнюю поправку не теряем.
                    c.prev = c.prev.or(Some(c.off));
                    c.off = now - raw;
                    self.jumps += 1;
                }
            }
        }
        let out = raw + c.off;
        c.last = Some(out);
        self.now = Some(self.now.map_or(out, |n| n.max(out)));
        out
    }
}

fn read_ts(b: &[u8]) -> i64 {
    ((b[0] as i64 >> 1 & 7) << 30) | ((b[1] as i64) << 22) | ((b[2] as i64 >> 1) << 15) | ((b[3] as i64) << 7) | (b[4] as i64 >> 1)
}

/// Записывает метку, сохраняя служебные биты.
fn write_ts(old: &[u8], t: i64) -> [u8; 5] {
    let t = t & 0x1_ffff_ffff;
    [
        (old[0] & 0xf0) | ((t >> 30) as u8 & 7) << 1 | 1,
        (t >> 22) as u8,
        ((t >> 15) as u8) << 1 | 1,
        (t >> 7) as u8,
        (t as u8) << 1 | 1,
    ]
}

/// Начало кадра AAC (ADTS)? У MP3 биты слоя не нулевые, поэтому он не подходит.
fn is_adts(b: &[u8]) -> bool {
    b.len() >= 2 && b[0] == 0xff && b[1] & 0xf6 == 0xf0
}

/// Вид звука из заголовка ADTS: профиль, частота, каналы. None: это не ADTS.
fn adts_kind(b: &[u8]) -> Option<[u8; 2]> {
    (b.len() >= 4 && is_adts(b)).then(|| [b[2] & 0xfd, b[3] & 0xc0])
}

/// Пакеты звука одного потока: сколько каких видов и где лежат те, что могут оказаться побитыми.
#[derive(Default)]
struct Sound {
    total: usize,
    kinds: HashMap<[u8; 2], usize>,
    /// (место номера потока, вид)
    packets: Vec<(u64, Option<[u8; 2]>)>,
}

impl Sound {
    /// Вид звука, если это AAC: он должен быть почти у всех пакетов.
    fn aac(&self) -> Option<[u8; 2]> {
        let (kind, n) = self.kinds.iter().max_by_key(|(_, n)| **n)?;
        (n * 10 >= self.total * 8).then_some(*kind)
    }
}

/// Правка: место в файле и новые байты.
type Patch = (u64, Vec<u8>);

fn scan(file: File) -> io::Result<Vec<Patch>> {
    let mut r = BufReader::with_capacity(1 << 20, file);
    let mut pos = 0u64;
    let mut clocks = Clocks::default();
    let mut times: Vec<Patch> = Vec::new();
    // Подписи звука в картах потоков: (место, номер потока, тип).
    let mut types: Vec<(u64, u8, u8)> = Vec::new();
    let mut sound: HashMap<u8, Sound> = HashMap::new();
    let mut code = 0xffff_ffffu32;
    let mut byte = [0u8; 1];
    loop {
        if r.read(&mut byte)? == 0 {
            break;
        }
        pos += 1;
        code = code << 8 | byte[0] as u32;
        if code >> 8 != 1 {
            continue;
        }
        let id = byte[0];
        if id != 0xbc && id != 0xbd && !(0xc0..=0xef).contains(&id) {
            continue;
        }
        code = 0xffff_ffff;
        let mut len = [0u8; 2];
        if r.read_exact(&mut len).is_err() {
            break;
        }
        let body = pos + 2;
        let len = u16::from_be_bytes(len) as usize;
        // Заголовок пакета не длиннее 3 + 255 байт, ещё четыре нужны для начала звука.
        let mut head = vec![0u8; if id == 0xbc { len } else { len.min(262) }];
        if r.read_exact(&mut head).is_err() {
            break;
        }
        r.seek_relative((len - head.len()) as i64)?;
        pos = body + len as u64;
        if id == 0xbc {
            types.extend(stream_types(&head).into_iter().map(|(at, id, kind)| (body + at as u64, id, kind)));
            continue;
        }
        if head.len() < 3 || head[0] & 0xc0 != 0x80 {
            continue;
        }
        let data = 3 + head[2] as usize;
        if (0xc0..=0xdf).contains(&id) && head.len() >= data {
            let s = sound.entry(id).or_default();
            let kind = adts_kind(&head[data..]);
            s.total += 1;
            if let Some(k) = kind {
                *s.kinds.entry(k).or_default() += 1;
            }
            s.packets.push((body - 3, kind));
        }
        let (has_pts, has_dts) = (head[1] & 0x80 != 0, head[1] & 0xc0 == 0xc0);
        if !has_pts || data < if has_dts { 13 } else { 8 } || head.len() < data {
            continue;
        }
        let pts = read_ts(&head[3..8]);
        let dts = if has_dts { read_ts(&head[8..13]) } else { pts };
        let fixed = clocks.fix(id, dts);
        times.push((body + 3, write_ts(&head[3..8], fixed + pts - dts).to_vec()));
        if has_dts {
            times.push((body + 8, write_ts(&head[8..13], fixed).to_vec()));
        }
    }
    let offs: Vec<i64> = clocks.streams.values().map(|c| c.off).collect();
    let apart = offs.iter().max().zip(offs.iter().min()).map_or(false, |(a, b)| a - b > JUMP);
    // Часы в порядке (обычный MPEG, DVD): метки не трогаем.
    let mut out = if clocks.jumps > 0 || apart { times } else { Vec::new() };
    // Звук подписан как AAC и так: это обычный файл, кадры в нём могут начинаться где угодно.
    let mislabeled = types.iter().filter(|(_, id, kind)| *kind != TYPE_AAC && sound.get(id).map_or(false, |s| s.aac().is_some()));
    let mut wrong: Vec<u8> = Vec::new();
    for (at, id, _) in mislabeled {
        out.push((*at, vec![TYPE_AAC]));
        if !wrong.contains(id) {
            wrong.push(*id);
        }
    }
    for s in wrong.iter().filter_map(|id| sound.get(id)) {
        let good = s.aac();
        out.extend(s.packets.iter().filter(|(_, k)| *k != good).map(|(at, _)| (*at, vec![PADDING])));
    }
    out.sort_by_key(|p| p.0);
    Ok(out)
}

/// Карта потоков (PSM): (место байта типа, номер потока, тип).
fn stream_types(b: &[u8]) -> Vec<(usize, u8, u8)> {
    let u16_at = |i: usize| b.get(i..i + 2).map(|x| u16::from_be_bytes([x[0], x[1]]) as usize);
    let mut out = Vec::new();
    let Some(info) = u16_at(2) else { return out };
    let Some(map) = u16_at(4 + info) else { return out };
    let mut i = 6 + info;
    let end = (i + map).min(b.len());
    while i + 4 <= end {
        out.push((i, b[i + 1], b[i]));
        i += 4 + u16_at(i + 2).unwrap_or(0);
    }
    out
}

/// Чинит запись на месте. Возвращает число правок (0: всё было в порядке).
pub fn repair(path: &Path) -> io::Result<usize> {
    let patches = scan(File::open(path)?)?;
    if patches.is_empty() {
        return Ok(0);
    }
    let mut f = OpenOptions::new().write(true).open(path)?;
    for (at, bytes) in &patches {
        f.seek(SeekFrom::Start(*at))?;
        f.write_all(bytes)?;
    }
    Ok(patches.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: i64 = 90_000;

    #[test]
    fn timestamps_round_trip() {
        for t in [0, 1, 90_000, 0x1_ffff_ffff, 948_327_660] {
            assert_eq!(read_ts(&write_ts(&[0x21, 0, 1, 0, 1], t)), t);
        }
    }

    #[test]
    fn clocks_ignore_spikes_and_keep_pauses() {
        let mut c = Clocks::default();
        // Часы картинки и звука разные: начинаем вместе.
        assert_eq!(c.fix(0xe0, 1000 * S), BASE);
        assert_eq!(c.fix(0xc0, 50 * S), BASE);
        // Пауза в записи остаётся.
        assert_eq!(c.fix(0xe0, 1003 * S), BASE + 3 * S);
        assert_eq!(c.fix(0xc0, 53 * S), BASE + 3 * S);
        // Один пакет улетел: следующий возвращается на своё место.
        assert_eq!(c.fix(0xe0, 9000 * S), BASE + 3 * S);
        assert_eq!(c.fix(0xe0, 1004 * S), BASE + 4 * S);
        // Часы сменились насовсем: продолжаем с того же места.
        assert_eq!(c.fix(0xe0, 7 * S), BASE + 4 * S);
        assert_eq!(c.fix(0xe0, 8 * S), BASE + 5 * S);
        assert_eq!(c.jumps, 2);
    }

    fn pes(id: u8, t: i64, data: &[u8]) -> Vec<u8> {
        let mut b = vec![0, 0, 1, id];
        b.extend(((8 + data.len()) as u16).to_be_bytes());
        b.extend([0x80, 0x80, 5]);
        b.extend(write_ts(&[0x21, 0, 0, 0, 0], t));
        b.extend(data);
        b
    }

    #[test]
    fn repairs_file_in_place() {
        // Карта потоков: H.264 и звук, подписанный как G.711.
        let mut b = vec![0, 0, 1, 0xbc, 0, 18, 0xe1, 0xff, 0, 0, 0, 8, 0x1b, 0xe0, 0, 0, 0x90, 0xc0, 0, 0, 0, 0, 0, 0];
        for i in 0..5 {
            b.extend(pes(0xe0, (500 + i) * S, &[1, 2, 3]));
            b.extend(pes(0xc0, (20 + i) * S, &[0xff, 0xf1, 0x6c, 0x40]));
        }
        // Побитый звук: частота вдруг другая.
        let broken = b.len();
        b.extend(pes(0xc0, 25 * S, &[0xff, 0xf1, 0x4c, 0x80]));
        let path = std::env::temp_dir().join(format!("aiyru-cam{}", nanoid::nanoid!(6)));
        std::fs::write(&path, &b).unwrap();
        assert!(repair(&path).unwrap() > 0);
        let fixed = std::fs::read(&path).unwrap();
        assert_eq!(fixed.len(), b.len());
        assert_eq!(fixed[16], TYPE_AAC);
        assert_eq!(fixed[broken + 3], PADDING);
        // Второй проход: чинить уже нечего.
        assert_eq!(repair(&path).unwrap(), 0);
        std::fs::remove_file(&path).unwrap();
    }
}
