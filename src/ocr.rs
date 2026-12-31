//! Reads text in a picture, for subtitles that are part of the video. Japanese is read by MeikiOCR (rtr46), which was
//! made for games and videos, and the other languages by PaddleOCR (PaddlePaddle, PP-OCRv6). Both are small networks:
//! one finds the lines, and another one reads each of them. They are downloaded when they are used for the first time.
//! How the pictures go in and what comes out follows the code of their makers (Apache-2.0).

use std::path::Path;

use anyhow::{Context, Result};
use image::{RgbImage, imageops};
use rten::{Model, Value, ValueOrView};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};

use crate::dict::language::Language;

/// A file of a reader, always the same one: its address names a version, and its checksum is looked at.
pub struct File {
    pub name: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

const MEIKI: [File; 3] = [
    File {
        name: "meiki-lines.onnx",
        url: "https://huggingface.co/rtr46/meiki.text.detect.v0/resolve/a9cffa4f60cbf72ddb87edf19c6f98a01cd042e6/meiki.text.detect.v0.1.960x544.onnx",
        size: 14_503_825,
        sha256: "40b6a016667745cae7d3055929ae3b8b1e7716aac795f5904cd3c2c7c3b8404b",
    },
    File {
        name: "meiki-text.onnx",
        url: "https://huggingface.co/rtr46/meiki.txt.recognition.v0/resolve/a28cf5874dc2438ebb1c86336be26bcec51e3375/meiki.text.rec.v0.960x32.onnx",
        size: 18_593_254,
        sha256: "3e96bc772fbee9717e536a6353032bb944c3382dd2f6960ef4890decda43b000",
    },
    File {
        name: "meiki-columns.onnx",
        url: "https://huggingface.co/rtr46/meiki.txt.recognition.v0/resolve/a28cf5874dc2438ebb1c86336be26bcec51e3375/meiki.text.rec.v0.vertical.32x480.onnx",
        size: 12_872_961,
        sha256: "2c2a83a23bc3b7e6c63962175f507ecc6c5e85cc174f17bdec37d9bbd0bf895a",
    },
];

const PADDLE: [File; 3] = [
    File {
        name: "paddle-lines.onnx",
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx/resolve/28fe5895c24fd108c19eb3e8479f4ab385fbfc62/inference.onnx",
        size: 9_880_512,
        sha256: "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
    },
    File {
        name: "paddle-text.onnx",
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.onnx",
        size: 21_159_378,
        sha256: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
    },
    File {
        name: "paddle-characters.yml",
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.yml",
        size: 150_579,
        sha256: "ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1",
    },
];

/// Who reads a language, by name, and with which files.
pub fn reader(language: Language) -> (&'static str, &'static [File]) {
    if language == Language::Japanese { ("MeikiOCR", &MEIKI) } else { ("PaddleOCR", &PADDLE) }
}

/// The files that are not there yet.
pub fn missing(folder: &Path, language: Language) -> Vec<&'static File> {
    reader(language).1.iter().filter(|f| std::fs::metadata(folder.join(f.name)).map_or(true, |found| found.len() != f.size)).collect()
}

/// A line of text and where it is, in pixels.
#[derive(Debug)]
struct Line {
    text: String,
    place: [f32; 4],
}

impl Line {
    fn upright(&self) -> bool {
        is_upright(self.place)
    }
}

fn is_upright([left, top, right, bottom]: [f32; 4]) -> bool {
    bottom - top > right - left
}

/// The text in a picture, line by line. Empty if there is none.
pub fn read(picture: &RgbImage, language: Language, folder: &Path) -> Result<String> {
    let lines = if language == Language::Japanese { meiki(picture, folder)? } else { paddle(picture, folder)? };
    Ok(joined(lines, language))
}

/// In the order in which they are read: rows from the top down, and columns from the right to the left.
fn joined(mut lines: Vec<Line>, language: Language) -> String {
    lines.retain(|l| !l.text.trim().is_empty());
    let middle = |l: &Line, a: usize| (l.place[a] + l.place[a + 2]) / 2.0;
    let columns = lines.iter().filter(|l| l.upright()).count() * 2 > lines.len();
    let mut rows: Vec<Vec<Line>> = Vec::new();
    lines.sort_by(|a, b| if columns { middle(b, 0).total_cmp(&middle(a, 0)) } else { middle(a, 1).total_cmp(&middle(b, 1)) });
    for line in lines {
        // Two parts of the same row are next to each other.
        let same = rows.last_mut().filter(|row| {
            let (one, axis) = (&row[0], if columns { 0 } else { 1 });
            (middle(one, axis) - middle(&line, axis)).abs() < 0.4 * (one.place[axis + 2] - one.place[axis]).min(line.place[axis + 2] - line.place[axis])
        });
        match same {
            Some(row) => row.push(line),
            None => rows.push(vec![line]),
        }
    }
    let between = if matches!(language, Language::Japanese | Language::Chinese) { "" } else { " " };
    rows.iter_mut()
        .map(|row| {
            row.sort_by(|a, b| a.place[if columns { 1 } else { 0 }].total_cmp(&b.place[if columns { 1 } else { 0 }]));
            row.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(between)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn open(folder: &Path, name: &str) -> Result<Model> {
    Model::load_file(folder.join(name)).with_context(|| format!("{name} cannot be used"))
}

/// Part of a picture in another size.
fn part(picture: &RgbImage, [left, top, right, bottom]: [f32; 4], width: u32, height: u32) -> RgbImage {
    let (x, y) = (left.max(0.0) as u32, top.max(0.0) as u32);
    let (w, h) = ((right.ceil() as u32).min(picture.width()).saturating_sub(x).max(1), (bottom.ceil() as u32).min(picture.height()).saturating_sub(y).max(1));
    imageops::resize(&imageops::crop_imm(picture, x, y, w, h).to_image(), width.max(1), height.max(1), imageops::FilterType::Triangle)
}

/// Pictures as a network wants them: blue first, and black where there is no picture.
fn tensor(pictures: &[RgbImage], width: usize, height: usize, value: impl Fn(u8, usize) -> f32) -> NdTensor<f32, 4> {
    let mut data = vec![0.0; pictures.len() * 3 * width * height];
    for (n, picture) in pictures.iter().enumerate() {
        for (x, y, pixel) in picture.enumerate_pixels() {
            for channel in 0..3 {
                data[((n * 3 + channel) * height + y as usize) * width + x as usize] = value(pixel[2 - channel], channel);
            }
        }
    }
    NdTensor::from_data([pictures.len(), 3, height, width], data)
}

// ---- MeikiOCR ----

const FIND: (u32, u32) = (960, 544);
/// The longest row and column that is read in one go.
const ROW: (u32, u32) = (960, 32);
const COLUMN: (u32, u32) = (32, 480);
/// A longer column is read in pieces that overlap.
const PIECE: (f32, f32) = (420.0, 64.0);

/// Labels, boxes and scores, as both of its networks give them.
struct Found {
    labels: Tensor<i32>,
    boxes: Tensor<f32>,
    scores: Tensor<f32>,
}

fn detect(model: &Model, images: NdTensor<f32, 4>, size: [i32; 2]) -> Result<Found> {
    let inputs = model.input_ids();
    let size = NdTensor::from_data([1, 2], size.to_vec());
    let given: Vec<(_, ValueOrView)> = vec![(inputs[0], Value::from(images.into_dyn()).into()), (inputs[1], Value::from(size.into_dyn()).into())];
    let mut out = model.run(given, model.output_ids(), None)?.into_iter();
    let mut next = || out.next().context("the reader gave no answer");
    Ok(Found { labels: next()?.try_into()?, boxes: next()?.try_into()?, scores: next()?.try_into()? })
}

fn meiki(picture: &RgbImage, folder: &Path) -> Result<Vec<Line>> {
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let scale = (FIND.0 as f32 / w).min(FIND.1 as f32 / h).min(LARGEST / h.min(w)).min(2.0);
    let small = part(picture, [0.0, 0.0, w, h], (w * scale) as u32, (h * scale) as u32);
    let size = [(FIND.0 as f32 / scale) as i32, (FIND.1 as f32 / scale) as i32];
    let found = detect(&open(folder, "meiki-lines.onnx")?, tensor(&[small], FIND.0 as usize, FIND.1 as usize, |v, _| v as f32 / 255.0), size)?;
    let boxes = found.boxes.to_vec();
    let places: Vec<[f32; 4]> = found
        .scores
        .to_vec()
        .iter()
        .zip(boxes.chunks_exact(4))
        .filter(|(score, _)| **score > 0.5)
        .map(|(_, b)| [b[0].clamp(0.0, w), b[1].clamp(0.0, h), b[2].clamp(0.0, w), b[3].clamp(0.0, h)])
        .filter(|b| b[2] - b[0] >= 2.0 && b[3] - b[1] >= 2.0)
        .collect();
    let mut lines = Vec::new();
    for upright in [false, true] {
        let some: Vec<_> = places.iter().copied().filter(|p| is_upright(*p) == upright).collect();
        if !some.is_empty() {
            let model = open(folder, if upright { "meiki-columns.onnx" } else { "meiki-text.onnx" })?;
            for place in some {
                lines.push(Line { text: characters(picture, &model, place, upright)?, place });
            }
        }
    }
    Ok(lines)
}

/// Nothing is made larger than this for the search, where letters of the size of the picture are not found.
const LARGEST: f32 = 400.0;

/// The characters of one line. The network finds each of them like a thing in a picture, and some twice.
fn characters(picture: &RgbImage, model: &Model, place: [f32; 4], upright: bool) -> Result<String> {
    let [left, top, right, bottom] = place;
    let (across, along) = if upright { (right - left, bottom - top) } else { (bottom - top, right - left) };
    let (full, thick) = if upright { (COLUMN.1 as f32, COLUMN.0 as f32) } else { (ROW.0 as f32, ROW.1 as f32) };
    let scale = thick / across;
    let pieces: Vec<(f32, f32)> = if upright && along * scale > full {
        let (length, step) = (PIECE.0 / scale, (PIECE.0 - PIECE.1) / scale);
        let count = ((along - length) / step).ceil() as usize;
        (0..=count).map(|i| ((i as f32 * step).min(along - length), length)).collect()
    } else {
        vec![(0.0, along)]
    };
    let mut candidates: Vec<(f32, f32, f32, char)> = Vec::new();
    for (start, length) in pieces {
        // A row that is too long is made smaller as a whole.
        let used = (length * scale).round().min(full);
        let thin = if length * scale > full { (thick * full / (length * scale)).round() } else { thick };
        let (area, w, h) = if upright { ([left, top + start, right, top + start + length], thick, used) } else { (place, used, thin) };
        let (width, height) = if upright { COLUMN } else { ROW };
        let found = detect(model, tensor(&[part(picture, area, w as u32, h as u32)], width as usize, height as usize, |v, _| v as f32 / 255.0), [width as i32, height as i32])?;
        let boxes = found.boxes.to_vec();
        for ((label, score), b) in found.labels.to_vec().iter().zip(found.scores.to_vec()).zip(boxes.chunks_exact(4)) {
            let (from, to) = if upright { (b[1], b[3]) } else { (b[0], b[2]) };
            if let Some(letter) = char::from_u32(*label as u32).filter(|_| score >= 0.1 && from < used) {
                let place = |v: f32| start + v.clamp(0.0, used) / used * length;
                candidates.push((score, place(from), place(to), letter));
            }
        }
    }
    Ok(surest(candidates))
}

/// Of those in the same place, the one that is the surest. In the order of the line.
fn surest(mut candidates: Vec<(f32, f32, f32, char)>) -> String {
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut kept: Vec<(f32, f32, char)> = Vec::new();
    for (_, from, to, letter) in candidates {
        let covered = |&(a, b, _): &(f32, f32, char)| (to.min(b) - from.max(a)).max(0.0) / (to - from).min(b - a).max(1e-6) > 0.3;
        if !kept.iter().any(covered) {
            kept.push((from, to, letter));
        }
    }
    kept.sort_by(|a, b| a.0.total_cmp(&b.0));
    kept.into_iter().map(|k| k.2).collect()
}

// ---- PaddleOCR ----

fn paddle(picture: &RgbImage, folder: &Path) -> Result<Vec<Line>> {
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    // Letters are best between 20 and 60 pixels high, and the sides have to be multiples of 32.
    let scale = (1280.0 / w.max(h)).min(LARGEST / h.min(w)).min(1.5);
    let side = |length: f32| ((length * scale / 32.0).round().max(1.0) * 32.0) as u32;
    let (width, height) = (side(w), side(h));
    let (mean, spread) = ([0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
    let input = tensor(&[part(picture, [0.0, 0.0, w, h], width, height)], width as usize, height as usize, |v, c| (v as f32 / 255.0 - mean[c]) / spread[c]);
    let model = open(folder, "paddle-lines.onnx")?;
    let map: Tensor<f32> = model.run_one(Value::from(input.into_dyn()).into(), None)?.try_into()?;
    let back = [w / width as f32, h / height as f32];
    let places = areas(&map.to_vec(), width as usize, height as usize);
    if places.is_empty() {
        return Ok(Vec::new());
    }
    let (model, letters) = (open(folder, "paddle-text.onnx")?, letters(&std::fs::read_to_string(folder.join("paddle-characters.yml"))?));
    places
        .into_iter()
        .map(|p| {
            let place = [(p[0] * back[0]).max(0.0), (p[1] * back[1]).max(0.0), (p[2] * back[0]).min(w), (p[3] * back[1]).min(h)];
            let mut line = part(picture, place, (place[2] - place[0]).ceil() as u32, (place[3] - place[1]).ceil() as u32);
            if line.height() as f32 >= 1.5 * line.width() as f32 {
                line = imageops::rotate270(&line);
            }
            let width = (48.0 * line.width() as f32 / line.height() as f32).ceil().clamp(16.0, 3200.0) as u32;
            let line = imageops::resize(&line, width, 48, imageops::FilterType::Triangle);
            let input = tensor(&[line], width as usize, 48, |v, _| v as f32 / 127.5 - 1.0);
            let says: Tensor<f32> = model.run_one(Value::from(input.into_dyn()).into(), None)?.try_into()?;
            let each = says.shape()[2];
            Ok(Line { text: spelled(&says.to_vec(), each, &letters), place })
        })
        .collect()
}

/// Where the lines are, from how likely each point is to be in the middle of one.
fn areas(map: &[f32], width: usize, height: usize) -> Vec<[f32; 4]> {
    let mut seen = vec![false; map.len()];
    let mut found = Vec::new();
    for start in 0..map.len() {
        if seen[start] || map[start] <= 0.2 {
            continue;
        }
        let (mut open, mut sum, mut count) = (vec![start], 0.0, 0.0);
        let [mut left, mut top, mut right, mut bottom] = [width, height, 0, 0];
        seen[start] = true;
        while let Some(at) = open.pop() {
            let (x, y) = (at % width, at / width);
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1));
            sum += map[at];
            count += 1.0;
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let (x, y) = (x as i32 + dx, y as i32 + dy);
                if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height {
                    let next = y as usize * width + x as usize;
                    if !seen[next] && map[next] > 0.2 {
                        seen[next] = true;
                        open.push(next);
                    }
                }
            }
        }
        let (w, h) = ((right - left) as f32, (bottom - top) as f32);
        if w.min(h) >= 3.0 && sum / count >= 0.45 {
            // The middle of a line is smaller than the line.
            let more = w * h * 1.4 / (2.0 * (w + h));
            found.push([left as f32 - more, top as f32 - more, right as f32 + more, bottom as f32 + more]);
        }
    }
    found
}

/// One letter for each step. Nothing is the first one, and the same one twice in a row is one.
fn spelled(says: &[f32], each: usize, letters: &[String]) -> String {
    let mut before = 0;
    let mut text = String::new();
    for step in says.chunks_exact(each) {
        let best = (0..each).max_by(|a, b| step[*a].total_cmp(&step[*b])).unwrap_or(0);
        if best != before && best > 0 {
            text.push_str(letters.get(best - 1).map_or(" ", String::as_str));
        }
        before = best;
    }
    text
}

/// The list of letters in a settings file of PaddleOCR. A space follows after the last one.
fn letters(settings: &str) -> Vec<String> {
    let list = settings.split_once("character_dict:").map_or("", |(_, list)| list);
    let lines = list.lines().skip(1).map_while(|line| line.strip_prefix("  - "));
    lines
        .map(|letter| match letter.as_bytes() {
            [b'\'', .., b'\''] if letter.len() > 2 => letter[1..letter.len() - 1].replace("''", "'"),
            [b'"', .., b'"'] if letter.len() > 2 => letter[1..letter.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\"),
            _ => letter.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, place: [f32; 4]) -> Line {
        Line { text: text.into(), place }
    }

    #[test]
    fn rows_and_columns() {
        let rows = vec![line("two", [0.0, 50.0, 90.0, 80.0]), line("there", [120.0, 2.0, 200.0, 32.0]), line("one", [0.0, 0.0, 100.0, 30.0])];
        assert_eq!(joined(rows, Language::English), "one there\ntwo");
        let columns = vec![line("左", [0.0, 0.0, 30.0, 200.0]), line("右", [60.0, 0.0, 90.0, 200.0])];
        assert_eq!(joined(columns, Language::Japanese), "右\n左");
    }

    #[test]
    fn the_surest_of_two() {
        assert_eq!(surest(vec![(0.4, 11.0, 19.0, 'b'), (0.9, 10.0, 20.0, 'B'), (0.8, 0.0, 10.0, 'A')]), "AB");
    }

    #[test]
    fn letters_of_paddle() {
        let known = letters("PostProcess:\n  character_dict:\n  - '!'\n  - ''''\n  - '\"'\n  - \\\n  - é\n");
        assert_eq!(known, ["!", "'", "\"", "\\", "é"]);
        // Nothing, é, é, nothing, é, and the space after the last one.
        let says: Vec<f32> = [0, 5, 5, 0, 5, 6].iter().flat_map(|best| (0..7).map(move |i| (i == *best) as u8 as f32)).collect();
        assert_eq!(spelled(&says, 7, &known), "éé ");
    }

    #[test]
    fn an_area_gets_its_edge_back() {
        let map: Vec<f32> = (0..20 * 10).map(|i| if (5..15).contains(&(i % 20)) && (3..7).contains(&(i / 20)) { 0.9 } else { 0.0 }).collect();
        let found = areas(&map, 20, 10);
        assert_eq!(found.len(), 1);
        assert!(found[0][0] < 4.0 && found[0][2] > 16.0, "{found:?}");
    }

    /// With the folder "readers" of somebody who has used both: NUVIGO_READERS=FOLDER cargo test in_pictures -- --ignored
    #[test]
    #[ignore = "needs the networks"]
    fn text_in_pictures() {
        let folder = std::env::var("NUVIGO_READERS").unwrap();
        for (file, language, text) in [
            ("ja", Language::Japanese, "昨日は何も食べなかったから、\nお腹が空いて死にそうだ。"),
            ("zh", Language::Chinese, "昨天晚上我什么都没吃，\n现在快要饿死了。"),
            ("en", Language::English, "I didn't eat anything yesterday,\nso I'm starving -- really!"),
            ("fr", Language::French, "Hier, je n'ai rien mangé : ça va être\nl'été où tout a commencé..."),
            ("de", Language::German, "Gestern habe ich gar nichts gegessen,\nund draußen wächst schönes Grün."),
            ("es", Language::Spanish, "¿Qué comiste ayer? Nada, señor!\nMañana será otro día."),
        ] {
            let picture = image::open(format!("tests/ocr/{file}.png")).unwrap().into_rgb8();
            assert_eq!(read(&picture, language, Path::new(&folder)).unwrap(), text);
        }
    }
}
