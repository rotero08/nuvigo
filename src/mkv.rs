//! Reads just enough of a Matroska file to know when its last sound packet starts.
//!
//! mpv's dump-cache shifts timestamps so that the earliest packet is at zero, and does not say by
//! how much. The last audio packet always starts right before the end that was asked for, which
//! gives the shift back to within half a packet.

use anyhow::{Context, Result};

pub struct LastAudio {
    /// Seconds, in the file's own time.
    pub start: f64,
    /// Seconds between the last two packets.
    pub length: f64,
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn number(&mut self, keep_marker: bool) -> Option<u64> {
        let first = *self.data.get(self.at)?;
        let length = first.leading_zeros() as usize + 1;
        if length > 8 || self.at + length > self.data.len() {
            return None;
        }
        let mut value = if keep_marker { first as u64 } else { first as u64 & ((1u64 << (8 - length)) - 1) };
        let mut unknown = !keep_marker && value == (1u64 << (8 - length)) - 1;
        for &b in &self.data[self.at + 1..self.at + length] {
            value = value << 8 | b as u64;
            unknown &= b == 0xff;
        }
        self.at += length;
        Some(if unknown { u64::MAX } else { value })
    }

    /// The next element: its id and where its content starts and ends.
    fn element(&mut self) -> Option<(u64, usize, usize)> {
        let id = self.number(true)?;
        let size = self.number(false)?;
        let end = if size == u64::MAX {
            self.data.len()
        } else {
            (self.at as u64).saturating_add(size).min(self.data.len() as u64) as usize
        };
        Some((id, self.at, end))
    }
}

fn unsigned(data: &[u8]) -> u64 {
    data.iter().take(8).fold(0, |v, &b| v << 8 | b as u64)
}

pub fn last_audio(data: &[u8]) -> Result<LastAudio> {
    let mut scale = 1_000_000u64;
    let mut audio = None;
    let mut track = (0u64, 0u64);
    let mut cluster = 0i64;
    let mut times: Vec<i64> = Vec::new();
    let mut r = Reader { data, at: 0 };
    while let Some((id, start, end)) = r.element() {
        let content = &data[start..end];
        match id {
            // Containers are entered: Segment, Info, Tracks, Cluster, BlockGroup.
            0x18538067 | 0x1549A966 | 0x1654AE6B | 0x1F43B675 | 0xA0 => continue,
            0xAE => {
                track = (0, 0);
                continue;
            }
            0x2AD7B1 => scale = unsigned(content),
            0xD7 => track.0 = unsigned(content),
            0x83 => track.1 = unsigned(content),
            0xE7 => cluster = unsigned(content) as i64,
            0xA3 | 0xA1 => {
                let mut block = Reader { data: content, at: 0 };
                if let Some(number) = block.number(false)
                    && Some(number) == audio
                    && let Some(offset) = content.get(block.at..block.at + 2)
                {
                    times.push(cluster + i16::from_be_bytes([offset[0], offset[1]]) as i64);
                }
            }
            _ => {}
        }
        if track.1 == 2 && track.0 != 0 && audio.is_none() {
            audio = Some(track.0);
        }
        r.at = end;
    }
    times.sort_unstable();
    let last = *times.last().context("no sound in the cached clip")?;
    let previous = times.iter().rev().find(|t| **t < last).copied().unwrap_or(last);
    let seconds = |t: i64| t as f64 * scale as f64 / 1e9;
    Ok(LastAudio { start: seconds(last), length: seconds(last - previous) })
}
