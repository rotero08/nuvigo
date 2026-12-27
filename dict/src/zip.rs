//! The files of a zip archive. Only the pieces that are needed are read, as archives with pictures can be larger than the
//! memory of a phone.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use anyhow::{Context, Result, bail};

/// Where an archive is: a file, or something that a page has.
pub trait Source {
    fn size(&self) -> u64;
    /// Fills all of `into` with what is there from `at` on.
    fn read(&self, at: u64, into: &mut [u8]) -> Result<()>;
}

impl Source for &[u8] {
    fn size(&self) -> u64 {
        self.len() as u64
    }

    fn read(&self, at: u64, into: &mut [u8]) -> Result<()> {
        let from = at as usize..(at as usize).saturating_add(into.len());
        into.copy_from_slice(self.get(from).context(SHORT)?);
        Ok(())
    }
}

#[cfg(any(unix, windows))]
impl Source for std::fs::File {
    fn size(&self) -> u64 {
        self.metadata().map_or(0, |m| m.len())
    }

    fn read(&self, at: u64, into: &mut [u8]) -> Result<()> {
        #[cfg(unix)]
        std::os::unix::fs::FileExt::read_exact_at(self, into, at).context(SHORT)?;
        #[cfg(windows)]
        {
            let mut done = 0;
            while done < into.len() {
                match std::os::windows::fs::FileExt::seek_read(self, &mut into[done..], at + done as u64)? {
                    0 => bail!(SHORT),
                    more => done += more,
                }
            }
        }
        Ok(())
    }
}

pub struct Archive<S> {
    source: S,
    pub files: Vec<File>,
}

#[derive(Clone, Debug)]
pub struct File {
    pub name: String,
    /// Whether it is deflated. Otherwise it is in the archive as it is.
    pub deflated: bool,
    pub size: usize,
    /// How much it takes in the archive.
    pub packed: usize,
    /// Where its head begins.
    at: u64,
}

const SHORT: &str = "the .zip file is not complete";
const DAMAGED: &str = "the .zip file is damaged";
const END: u32 = 0x0605_4b50;
const END_64: u32 = 0x0606_4b50;
const END_64_PLACE: u32 = 0x0706_4b50;
const ENTRY: u32 = 0x0201_4b50;
const HEAD: u32 = 0x0403_4b50;

fn number<const N: usize>(data: &[u8], at: usize) -> Option<u64> {
    let mut out = [0; 8];
    out[..N].copy_from_slice(data.get(at..at.checked_add(N)?)?);
    Some(u64::from_le_bytes(out))
}

fn is(data: &[u8], at: usize, mark: u32) -> bool {
    number::<4>(data, at) == Some(mark as u64)
}

impl<S: Source> Archive<S> {
    pub fn open(source: S) -> Result<Self> {
        // The end of the list is at the end, and only a comment can come after it.
        let whole = source.size();
        let mut tail = vec![0; whole.min(0xffff + 22 + 20) as usize];
        let from = whole - tail.len() as u64;
        source.read(from, &mut tail)?;
        let end = (0..=tail.len().saturating_sub(22)).rev().find(|&at| is(&tail, at, END)).context("this is not a .zip file")?;
        let (mut size, mut start) = (number::<4>(&tail, end + 12).context(DAMAGED)?, number::<4>(&tail, end + 16).context(DAMAGED)?);
        if let Some(place) = end.checked_sub(20).filter(|&p| is(&tail, p, END_64_PLACE)) {
            let mut large = [0; 56];
            source.read(number::<8>(&tail, place + 8).context(DAMAGED)?, &mut large)?;
            if is(&large, 0, END_64) {
                (size, start) = (number::<8>(&large, 40).context(DAMAGED)?, number::<8>(&large, 48).context(DAMAGED)?);
            }
        }
        if start.checked_add(size).is_none_or(|end| end > whole) {
            bail!(DAMAGED);
        }
        let mut list = vec![0; size as usize];
        source.read(start, &mut list)?;
        let (mut files, mut at) = (Vec::new(), 0);
        while is(&list, at, ENTRY) {
            let (file, next) = entry(&list, at).context(DAMAGED)?;
            files.extend(file?);
            at = next;
        }
        Ok(Self { source, files })
    }

    pub fn file(&self, name: &str) -> Option<&File> {
        self.files.iter().find(|f| f.name == name)
    }

    /// A file as it is in the archive.
    pub fn packed(&self, file: &File, out: &mut Vec<u8>) -> Result<()> {
        let mut head = [0; 30];
        self.source.read(file.at, &mut head)?;
        let (Some(name), Some(extra)) = (number::<2>(&head, 26), number::<2>(&head, 28)) else { bail!(DAMAGED) };
        if !is(&head, 0, HEAD) || file.packed as u64 > self.source.size() {
            bail!(DAMAGED);
        }
        out.resize(file.packed, 0);
        self.source.read(file.at + 30 + name + extra, out)
    }

    /// The content. Both kinds of memory can be used for the next file again.
    pub fn read(&self, file: &File, packed: &mut Vec<u8>, out: &mut Vec<u8>) -> Result<()> {
        if !file.deflated {
            return self.packed(file, out);
        }
        self.packed(file, packed)?;
        inflate(packed, file.size, out).with_context(|| format!("{} is damaged", file.name))
    }

    pub fn all_of(&self, file: &File) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.read(file, &mut Vec::new(), &mut out)?;
        Ok(out)
    }
}

/// Unpacks what is `size` long then.
pub fn inflate(packed: &[u8], size: usize, out: &mut Vec<u8>) -> Result<()> {
    // Nothing grows by more than this.
    if size > packed.len().saturating_mul(1032).saturating_add(64) {
        bail!("it cannot be that large");
    }
    if unpack(packed, size, out).is_none_or(|length| length > size) {
        bail!("it cannot be unpacked");
    }
    Ok(())
}

/// Returns how long it is.
#[cfg(not(target_family = "wasm"))]
fn unpack(packed: &[u8], size: usize, out: &mut Vec<u8>) -> Option<usize> {
    out.resize(size, 0);
    let length = miniz_oxide::inflate::decompress_slice_iter_to_slice(out, core::iter::once(packed), false, true).ok()?;
    out.truncate(length);
    Some(length)
}

/// Unpacks a block of a small dictionary, of which nobody knows how long it is.
#[cfg(target_family = "wasm")]
pub fn inflate_block(packed: &[u8]) -> Result<Vec<u8>> {
    let options = zune_inflate::DeflateOptions::default().set_limit(1 << 24).set_size_hint(packed.len() * 6);
    zune_inflate::DeflateDecoder::new_with_options(packed, options).decode_deflate().map_err(|_| anyhow::anyhow!("a block cannot be unpacked"))
}

/// This one is a third faster in WebAssembly. On a computer it is not, as it cannot use the same memory again.
#[cfg(target_family = "wasm")]
fn unpack(packed: &[u8], size: usize, out: &mut Vec<u8>) -> Option<usize> {
    // With more room than it needs it never has to look whether there is enough.
    let options = zune_inflate::DeflateOptions::default().set_limit(size).set_size_hint(size + 1024);
    *out = zune_inflate::DeflateDecoder::new_with_options(packed, options).decode_deflate().ok()?;
    Some(out.len())
}

/// A file from the list and where the next one is. Folders are left out.
#[allow(clippy::type_complexity)]
fn entry(list: &[u8], at: usize) -> Option<(Result<Option<File>>, usize)> {
    let [flags, method, name, extra, comment] = [8, 10, 28, 30, 32].map(|o| number::<2>(list, at + o));
    let (name, extra) = (name? as usize, extra? as usize);
    let next = at + 46 + name + extra + comment? as usize;
    let title = String::from_utf8_lossy(list.get(at + 46..at + 46 + name)?).into_owned();
    let (mut packed, mut size, mut head) = (number::<4>(list, at + 20)?, number::<4>(list, at + 24)?, number::<4>(list, at + 42)?);
    // Large numbers are in a field of their own, in this order, and only those that did not fit.
    let more = list.get(at + 46 + name..at + 46 + name + extra)?;
    let mut place = 0;
    while let (Some(kind), Some(length)) = (number::<2>(more, place), number::<2>(more, place + 2)) {
        if kind == 1 {
            let mut from = place + 4;
            for value in [&mut size, &mut packed, &mut head] {
                if *value == u32::MAX as u64 {
                    *value = number::<8>(more, from)?;
                    from += 8;
                }
            }
        }
        place += 4 + length as usize;
    }
    if title.ends_with('/') {
        return Some((Ok(None), next));
    }
    if flags? & 1 != 0 {
        return Some((Err(anyhow::anyhow!("the .zip file has a password")), next));
    }
    let deflated = match method? {
        0 => false,
        8 => true,
        _ => return Some((Err(anyhow::anyhow!("{title} is packed in a way that is not known here")), next)),
    };
    Some((Ok(Some(File { name: title, deflated, size: size as usize, packed: packed as usize, at: head })), next))
}
