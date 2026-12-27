//! What a page can call. It puts data where `input` says and reads the answer from where `output` says, both in the
//! memory that it shares with this. Every call returns how long its answer is, or FAILED, and then the answer is what
//! went wrong. convert.js is the only one that uses it.

use crate::deflate::Packer;
use crate::small::{Job, Kind, Merger, Pieces, look, pack};
use crate::zip::{inflate, inflate_block};
use alloc::string::ToString;
use alloc::vec::Vec;
use anyhow::{Context, Result};
use core::cell::RefCell;

#[global_allocator]
static MEMORY: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

const FAILED: usize = u32::MAX as usize;

#[derive(Default)]
struct State {
    input: Vec<u8>,
    output: Vec<u8>,
    /// The bank that is worked on.
    bank: Vec<u8>,
    /// Of the last part that was made, or of the next one that is taken.
    pieces: Pieces,
    merger: Option<Merger>,
    packer: Option<Packer>,
}

/// There is only one thread here: each worker has a memory of its own.
struct Alone(RefCell<Option<State>>);
unsafe impl Sync for Alone {}
static STATE: Alone = Alone(RefCell::new(None));

fn with(work: impl FnOnce(&mut State) -> Result<Vec<u8>>) -> usize {
    let mut state = STATE.0.borrow_mut();
    let state = state.get_or_insert_default();
    let (length, answer) = match work(state) {
        Ok(answer) => (answer.len(), answer),
        Err(problem) => (FAILED, problem.to_string().into_bytes()),
    };
    state.output = answer;
    length
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

/// Where the page puts the next `size` bytes. The memory can be another one after this.
#[unsafe(no_mangle)]
extern "C" fn input(size: usize) -> *mut u8 {
    let mut state = STATE.0.borrow_mut();
    let input = &mut state.get_or_insert_default().input;
    input.clear();
    input.resize(size, 0);
    input.as_mut_ptr()
}

#[unsafe(no_mangle)]
extern "C" fn output() -> *const u8 {
    STATE.0.borrow().as_ref().map_or(core::ptr::null(), |state| state.output.as_ptr())
}

/// How long the answer is, when it says what went wrong.
#[unsafe(no_mangle)]
extern "C" fn length() -> usize {
    STATE.0.borrow().as_ref().map_or(0, |state| state.output.len())
}

/// Takes a bank from the archive, `size` long when it is unpacked, or as it is when `size` is 0.
#[unsafe(no_mangle)]
extern "C" fn bank(size: usize) -> usize {
    with(|state| {
        if size == 0 {
            core::mem::swap(&mut state.input, &mut state.bank);
        } else {
            inflate(&state.input, size, &mut state.bank)?;
        }
        Ok(Vec::new())
    })
}

/// The bank as it is, for the small files.
#[unsafe(no_mangle)]
extern "C" fn whole() -> usize {
    with(|state| Ok(core::mem::take(&mut state.bank)))
}

/// What the bank says about its dictionary: LANGUAGE,LISTS
#[unsafe(no_mangle)]
extern "C" fn about() -> usize {
    with(|state| look(&state.bank).map(|look| [look.language, ",", &look.lists].concat().into_bytes()))
}

fn kind(number: usize) -> Result<Kind> {
    Kind::ALL.get(number).copied().context("there is no such kind")
}

/// Makes the bank a part of a dictionary of this kind, which has three pieces.
#[unsafe(no_mangle)]
extern "C" fn part(number: usize) -> usize {
    with(|state| {
        state.pieces = kind(number)?.part(&state.bank)?;
        Ok(Vec::new())
    })
}

/// A piece of the part.
#[unsafe(no_mangle)]
extern "C" fn piece(number: usize) -> usize {
    with(|state| Ok(core::mem::take(state.pieces.get_mut(number).context("there is no such piece")?)))
}

/// The same the other way: what was put in is a piece of the next part that is taken.
#[unsafe(no_mangle)]
extern "C" fn give(number: usize) -> usize {
    with(|state| {
        *state.pieces.get_mut(number).context("there is no such piece")? = core::mem::take(&mut state.input);
        Ok(Vec::new())
    })
}

/// Takes a part, of which all pieces are given that the job needs. `job` is one of `Job::ALL`.
#[unsafe(no_mangle)]
extern "C" fn take(number: usize, job: usize) -> usize {
    with(|state| {
        if state.merger.is_none() {
            state.merger = Some(Merger::new(kind(number)?, *Job::ALL.get(job).context("there is no such job")?));
        }
        state.merger.as_mut().context("there is no merger")?.take(core::mem::take(&mut state.pieces))?;
        Ok(Vec::new())
    })
}

/// The next blocks: their letter in the first four bytes, and then what `packed` takes. Nothing at the end.
#[unsafe(no_mangle)]
extern "C" fn next() -> usize {
    with(|state| {
        let Some(blocks) = state.merger.as_mut().context("there are no parts")?.blocks()? else { return Ok(Vec::new()) };
        let mut out = Vec::from((blocks.letter as u32).to_le_bytes());
        out.append(&mut blocks.write());
        Ok(out)
    })
}

/// The filter, when all blocks are there.
#[unsafe(no_mangle)]
extern "C" fn known() -> usize {
    with(|state| Ok(state.merger.as_ref().context("there are no parts")?.known()))
}

/// What the index says about it, as JSON. The merger is gone after this.
#[unsafe(no_mangle)]
extern "C" fn index() -> usize {
    with(|state| Ok(state.merger.take().context("there are no parts")?.about().into_bytes()))
}

/// The text of a block, for whoever looks a word up.
#[unsafe(no_mangle)]
extern "C" fn unpacked() -> usize {
    with(|state| inflate_block(&state.input))
}

#[unsafe(no_mangle)]
extern "C" fn packed() -> usize {
    with(|state| pack(&state.input, state.packer.get_or_insert_default()))
}
