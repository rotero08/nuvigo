use super::*;
use crate::zip::Archive;
use alloc::format;
use std::time::{Duration, Instant};

/// Everything that comes out of some banks: the letter of each line and the line, with an arrow for each tab. Whether one
/// merger does it all or two share the work, it is the same.
fn check(kind: Kind, banks: &[&str], lines: &[&str], about: &str) {
    for jobs in [&[Job::All][..], &[Job::Entries, Job::Lines]] {
        let (mut out, mut said) = (Vec::new(), String::new());
        for job in jobs {
            let mut merger = Merger::new(kind, *job);
            for bank in banks {
                let [tables, sorted, texts] = kind.part(bank.as_bytes()).unwrap();
                merger.take(match job {
                    Job::All => [tables, sorted, texts],
                    Job::Lines => [tables, sorted, Vec::new()],
                    Job::Entries => [tables, Vec::new(), texts],
                }).unwrap();
            }
            while let Some(blocks) = merger.blocks().unwrap() {
                let letter = blocks.letter as char;
                let raw = blocks.write();
                let (sizes, text) = Blocks::read(&raw).unwrap();
                assert_eq!(sizes.iter().sum::<u32>() as usize, text.len());
                let mut at = 0;
                for size in sizes {
                    let block = core::str::from_utf8(&text[at..at + size as usize]).unwrap();
                    out.extend(block.split('\n').map(|line| format!("{letter} {}", line.replace('\t', "→"))));
                    at += size as usize;
                }
            }
            if *job != Job::Entries {
                said = merger.about();
            }
        }
        assert_eq!(out, lines, "{jobs:?}");
        assert_eq!(said, about);
    }
}

/// The second sense of 猫 is in the next bank, んだ is the same as のだ, and words that say the same share an entry.
#[test]
fn japanese_words() {
    check(
        Kind::Words,
        &[r#"[
            ["食べる","たべる","1 v1 vt","v1",100,[{"type":"structured-content","content":[{"tag":"ul","content":[{"tag":"li","content":"to eat"},{"tag":"li","content":"to have a meal"}],"data":{"content":"glossary"}},{"tag":"div","content":"left out","data":{"content":"example-sentence"}}]}],1,""],
            ["食べる","たべる","2 v1 vt","v1",100,["to live on"],1,""],
            ["喰べる","たべる","1 v1 vt","v1",-10000,[{"type":"structured-content","content":[{"tag":"ul","content":[{"tag":"li","content":"to eat"},{"tag":"li","content":"to have a meal"}],"data":{"content":"glossary"}},{"tag":"div","content":"left out","data":{"content":"example-sentence"}}]}],1,""],
            ["食べる","たべる","forms","v1",100,["食べる、喰べる"],1,""],
            ["ネコ","","1 n","",5,["cat"],2,""],
            ["猫","ねこ","1 n","",2000000,["cat"],2,""]
        ]"#, r#"[
            ["猫","ねこ","2 n sl","",2000000,["somebody \"special\""],2,""],
            ["のだ","","1 exp","",0,["it is that"],3,""],
            ["は","","1 prt","",9,["marks the topic"],4,""],
            ["んだ","","1 int","",0,["that's right"],5,""],
            ["ネコ","","1 n","",7,["cat"],2,""],
            ["終","しゅう","1 n arch","",0,["the end"],6,""]
        ]"#],
        &[
            r#"d 猫/ねこ→||cat→||somebody "special""#,
            "d 食べる/たべる→transitive verb||to eat; to have a meal→||to live on",
            "d は→||marks the topic",
            "d ネコ,ネコ→||cat",
            "d のだ→||it is that",
            "d んだ→||that's right",
            "d 終/しゅう→||the end",
            "d 喰べる/たべる→transitive verb||to eat; to have a meal",
            "k しゅう→終||6||1",
            "k たべる→食べる||1|1|2→喰べる||7|1|0",
            "k ねこ→猫||0||3",
            "k のだ→||4|64|1",
            "k は→||2|64|2",
            "k んだ→||4|64|1→||4|64|3",
            "k ネコ→||3||2→||3||2",
            "k 喰べる→|たべる|7|1|0",
            "k 猫→|ねこ|0||3",
            "k 終→|しゅう|6||1",
            "k 食べる→|たべる|1|1|2",
        ],
        r#"{"kind":"words","words":8,"language":"en","tagged":true,"rules":true}"#,
    );
}

/// Forms point to their words, and a word can be both.
#[test]
fn words_of_other_languages() {
    check(
        Kind::Foreign { chinese: false },
        &[r#"[
            ["gehen","","v","v",0,[{"type":"structured-content","content":[{"tag":"ul","content":[{"tag":"li","content":"to go"},{"tag":"li","content":"to walk"}],"data":{"content":"glossary"}},{"tag":"div","content":"left out","data":{"content":"example-sentence"}}]}],0,""],
            ["ging","","non-lemma","",0,[["gehen",["preterite"]]],0,""],
            ["Haus","","n neut","n",0,["house"],0,""]
        ]"#, r#"[
            ["Häuser","","non-lemma","",0,[["Haus",["plural"]]],0,""],
            ["gehen","","n","n",0,["the walking"],0,""],
            ["ging","","n","n",0,["a toy"],0,""]
        ]"#],
        &[
            "d gehen→verb||to go→||to walk",
            "d gehen→noun||the walking",
            "d Haus→noun, neuter||house",
            "d ging→noun||a toy",
            "k Haus→||2|2|1",
            "k Häuser→=1+aus|1",
            "k gehen→||0|1|5→||1|2|1",
            "k ging→=1+ehen→||3|2|1",
        ],
        r#"{"kind":"words","words":4,"forms":2,"language":"","tagged":false,"rules":true,"hows":["preterite","plural"]}"#,
    );
}

/// Simplified words have the entries of the traditional ones.
#[test]
fn chinese_words() {
    check(
        Kind::Foreign { chinese: true },
        &[r#"[
            ["學習","xuéxí","","",0,["to learn"],0,""],
            ["学习","","non-lemma","",0,[["學習",["Simplified-Chinese"]]],0,""]
        ]"#, r#"[
            ["了","liǎo","","",0,["to finish"],0,""],
            ["了","le","","",0,["marks what is done"],0,""]
        ]"#],
        &[
            "d 了→||marks what is done",
            "d 學習→||to learn",
            "d 了→||to finish",
            "k 了→|liǎo|2|64|2→|le|0|64|8",
            "k 学习→|xuéxí|1||2",
            "k 學習→|xuéxí|1||2",
        ],
        r#"{"kind":"words","words":3,"forms":1,"language":"","tagged":false,"rules":false,"hows":["Simplified-Chinese"]}"#,
    );
}

#[test]
fn names() {
    check(
        Kind::Names,
        &[r#"[
            ["涼宮","すずみや","surname","",0,["Suzumiya"],0,""],
            ["東京","とうきょう","place","",0,["Tokyo"],0,""]
        ]"#, r#"[
            ["涼宮","りょうぐう","surname","",0,["Ryouguu"],0,""]
        ]"#],
        &[
            "n 東京→Tokyo|place",
            "n 涼宮→Suzumiya|surname→Ryouguu|surname",
        ],
        r#"{"kind":"names","words":2,"language":"names"}"#,
    );
}

/// A number with ㋕ is for the word in kana.
#[test]
fn how_often_words_are_used() {
    check(
        Kind::Frequency { highest: false },
        &[r#"[
            ["困る","freq",{"reading":"こまる","frequency":{"value":400,"displayValue":"400"}}],
            ["前","freq",{"reading":"まえ","frequency":{"value":90,"displayValue":"90"}}],
            ["前","freq",{"reading":"まえ","frequency":{"value":95,"displayValue":"95㋕"}}]
        ]"#, r#"[
            ["を","freq",3],
            ["困る","freq",{"reading":"こまる","frequency":512}],
            ["稀","freq",{"reading":"まれ","frequency":90000}]
        ]"#],
        &[
            "f を→|3",
            "f 前→まえ|90|95",
            "f 困る→こまる|400",
            "f 稀→まれ|90000",
            "c を→|3",
            "c 前→まえ|90|95",
            "c 困る→こまる|400",
        ],
        r#"{"kind":"frequency","words":4,"highest":false}"#,
    );
}

#[test]
fn accents() {
    check(
        Kind::Pitch,
        &[r#"[
            ["橋","pitch",{"reading":"はし","pitches":[{"position":2}]}],
            ["端","pitch",{"reading":"はし","pitches":[{"position":0},{"position":2}]}]
        ]"#, r#"[
            ["箸","pitch",{"reading":"はし","pitches":[{"position":1}]}]
        ]"#],
        &[
            "p 橋→はし|2",
            "p 端→はし|0 2",
            "p 箸→はし|1",
        ],
        r#"{"kind":"pitch","words":3}"#,
    );
}

/// How long each step takes for a real archive, on one processor:
/// NUVIGO_ARCHIVE=JMdict.zip NUVIGO_KIND=0 cargo test --release -p nuvigo-dict how_fast -- --ignored --nocapture
#[test]
#[ignore = "it measures, and needs an archive"]
fn how_fast() {
    let archive = Archive::open(std::fs::File::open(std::env::var("NUVIGO_ARCHIVE").unwrap()).unwrap()).unwrap();
    let kind = Kind::ALL[std::env::var("NUVIGO_KIND").map_or(0, |kind| kind.parse().unwrap())];
    let number = |name: &str| name.rsplit_once('_').and_then(|(_, rest)| rest.strip_suffix(".json")?.parse::<u32>().ok());
    let mut banks: Vec<_> = archive.files.iter().filter(|f| f.name.starts_with("term_") && !f.name.contains('/')).cloned().collect();
    banks.sort_by_key(|f| number(&f.name));
    let only = std::env::var("NUVIGO_ONLY").unwrap_or_default(); // for a profiler
    for _ in 0..3 {
        let mut times = [Duration::ZERO; 6];
        let time = |at: usize, times: &mut [Duration; 6], from: Instant| times[at] += from.elapsed();
        let (mut packed, mut bank, mut raw) = (Vec::new(), Vec::new(), Vec::new());
        let mut merger = Merger::new(kind, Job::ALL[std::env::var("NUVIGO_JOB").map_or(0, |job| job.parse().unwrap())]);
        for file in &banks {
            let from = Instant::now();
            archive.read(file, &mut packed, &mut bank).unwrap();
            time(0, &mut times, from);
            if only == "unpack" {
                continue;
            }
            let from = Instant::now();
            let part = kind.part(&bank).unwrap();
            time(1, &mut times, from);
            if only == "part" {
                continue;
            }
            let from = Instant::now();
            merger.take(part).unwrap();
            time(2, &mut times, from);
        }
        if matches!(only.as_str(), "unpack" | "part") {
            continue;
        }
        let mut from = Instant::now();
        let mut at = 3;
        while let Some(blocks) = merger.blocks().unwrap() {
            time(at, &mut times, from);
            raw.push(blocks.write());
            (from, at) = (Instant::now(), 4);
        }
        if only == "lines" {
            raw.clear();
        }
        let from = Instant::now();
        let mut packer = Packer::default();
        let out: usize = raw.iter().map(|blocks| pack(blocks, &mut packer).unwrap().len()).sum();
        time(5, &mut times, from);
        let said = ["unpack", "part", "take", "sort", "lines", "pack"].iter().zip(times).map(|(name, time)| format!("{name} {}", time.as_millis())).collect::<Vec<_>>().join(", ");
        std::println!("{said} ms, {} MB of lines become {:.1} MB", raw.iter().map(Vec::len).sum::<usize>() / 1_000_000, out as f64 / 1e6);
    }
}
