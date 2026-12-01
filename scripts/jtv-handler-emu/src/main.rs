//! Execute Tyler Variax 2.23 SysEx handlers on the DSP56300 emulator.
//!
//! The CPU is the emulator. The serial-host and flash models are the
//! peripheral behaviour those handlers poke. Claims that depend on the
//! flash byte-lane choice are marked in the JSON.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The emulator writes these buffers through the raw pointers in the memory
/// map. A normal load in this function is not allowed to see that write:
/// the slice reference is `noalias` and `DspState::run` does not borrow it.
fn load_word(words: &[u32], index: usize) -> u32 {
    unsafe { std::ptr::read_volatile(words.as_ptr().add(index)) }
}

fn store_word(words: &mut [u32], index: usize, value: u32) {
    unsafe { std::ptr::write_volatile(words.as_mut_ptr().add(index), value) }
}

use dsp56300_emu::core::{DspState, MemoryMap, MemoryRegion, PowerState, RegionKind, reg};
use dsp56300_emu::jit::JitEngine;

const P_WORDS: usize = 0x8000;
const X_WORDS: usize = 0x4_0000;
const Y_WORDS: usize = 0x1_0000;
const FLASH_BYTES: usize = 0xC_1000;
const SLOT_BASE: u32 = 0x4_0000;
const STUB: u32 = 0x7F00;
const ENTRY: u32 = 0x30D0;
const STACK: u32 = 0x3000;
const SLICE: i32 = 4_000;
const RX_BASE: usize = 0x21E5;
const TX_BASE: usize = 0x25E5;

const HEAD: [u8; 16] = [
    0x00, 0x7F, 0x80, 0xFF, 0x01, 0x02, 0x40, 0x55, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x0A,
];

fn main_checkout() -> PathBuf {
    let output = Command::new("git")
        .args(["rev-parse", "--git-common-dir"])
        .output()
        .expect("git rev-parse");
    assert!(output.status.success(), "git rev-parse failed");
    let raw = String::from_utf8(output.stdout).expect("git common dir");
    let mut common = PathBuf::from(raw.trim());
    if common.is_relative() {
        common = env::current_dir().expect("cwd").join(common);
    }
    let common = common.canonicalize().expect("git common dir");
    assert_eq!(common.file_name().and_then(|n| n.to_str()), Some(".git"));
    common.parent().expect("main checkout").to_path_buf()
}

fn default_image() -> PathBuf {
    main_checkout().join("analysis/jtv-506/jtv-223-image.bin")
}

fn main() {
    let mut args = env::args().skip(1);
    let first = args.next().expect("output json path, or IMAGE OUTPUT");
    let (image, out) = match args.next() {
        Some(out) => (PathBuf::from(first), out),
        None => (default_image(), first),
    };
    let only = env::var("JTV_ONLY").unwrap_or_default();

    let (p_image, x_image, y_image) = load_image(&image);
    let mut pram = vec![0u32; P_WORDS];
    let mut xram = vec![0u32; X_WORDS];
    let mut yram = vec![0u32; Y_WORDS];
    for (addr, word) in &p_image {
        pram[*addr as usize] = *word;
    }
    for (addr, word) in &x_image {
        if (*addr as usize) < X_WORDS {
            xram[*addr as usize] = *word;
        }
    }
    for (addr, word) in &y_image {
        if (*addr as usize) < Y_WORDS {
            yram[*addr as usize] = *word;
        }
    }
    // jsr ENTRY; jmp self. The self-branch is the halt once the handler returns.
    pram[STUB as usize] = 0x0B_F080;
    pram[STUB as usize + 1] = ENTRY;
    pram[STUB as usize + 2] = 0x0A_F080;
    pram[STUB as usize + 3] = STUB + 2;

    let peri = Box::leak(Box::new(Periph::new()));
    let map = memory_map(&mut pram, &mut xram, &mut yram, peri);
    let mut jit = JitEngine::new(P_WORDS);
    let p_snap = pram.clone();
    let x_snap = xram.clone();
    let y_snap = yram.clone();

    let mut plan = Vec::new();
    push_hex(
        &mut plan,
        "identity-2a",
        "f000010c07052a01f7",
        2_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "identity-18-selector0",
        "f000010c0705180000f7",
        2_000_000,
        true,
    );
    push_hex(&mut plan, "program-change-bank0", "c00000", 2_000_000, true);
    push_hex(
        &mut plan,
        "program-change-bank2-slot3-helix",
        "cf0d00",
        2_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "legacy-44-edit",
        "f000010c0705447ff7",
        2_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "probe-45-same-shape",
        "f000010c0705457ff7",
        2_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "probe-21-slot0-seven-bytes",
        "f000010c07052100000000000000060000000000f7",
        8_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "checksum-21-slot0",
        "f000010c07052100090c0c0000000b0c0c000000f7",
        8_000_000,
        true,
    );
    for (id, hex) in EDIT_WINDOWS {
        push_hex(&mut plan, id, hex, 20_000_000, true);
    }
    for (id, hex) in STORED_WINDOWS {
        push_hex(&mut plan, id, hex, 20_000_000, true);
    }
    push_hex(
        &mut plan,
        "global-string-get-57",
        "f000010c070557f7",
        4_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "global-string-write-56",
        "f000010c070556f7",
        4_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "alt-tuning-1b",
        "f000010c07051b01f7",
        4_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "tone-37-word-80",
        "f000010c070537000800000000f7",
        4_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "tone-37-word-0001ff",
        "f000010c0705370f0f01000000f7",
        4_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "global-string-set-54-zero-db",
        "f000010c0705540f0f0f0f0f070f0f0f0f0f070f0f0f0f0f070f0f0f0f0f070f0f0f0f0f070f0f0f0f0f07f7",
        4_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "global-string-set-54-word-4026e6",
        "f000010c070554060e06020004060e06020004060e06020004060e06020004060e06020004060e06020004f7",
        4_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "preset-string-levels-7f",
        "f000010c07057f050f0f0f0f0f070f0f0f0f0f070f0f0f0f0f070f0f0f0f0f070f0f0f0f0f070f0f0f0f0f07f7",
        4_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "pitch-fx-43-six-zero",
        "f000010c070543060000000000080a02000000000000000000000000000000000000000000000000000000000000000000000000000000f7",
        20_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "alt-tuning-43-six-zero",
        "f000010c0705430600000000000c0104000000000000000000000000000000000000000000000000000000000000000000000000000000f7",
        20_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "pitch-fx-mix-43-twelve-zero",
        "f000010c0705430c0000000000000f02000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000f7",
        20_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "pitch-fx-preload-43-header",
        "f000010c0705430e04000000000e0a02000000f7",
        8_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "one-word-43",
        "f000010c070543010000000000030201000000060504030201f7",
        20_000_000,
        true,
    );
    plan.push(Step {
        id: "upload-43-all-zero",
        bytes: upload_43(),
        budget: 40_000_000,
        fresh: true,
    });
    plan.push(Step {
        id: "store-61-after-43-slot0",
        bytes: hex_bytes("f000010c07056100f7"),
        budget: 80_000_000,
        fresh: false,
    });
    push_hex(
        &mut plan,
        "store-61-slot0-on-seed",
        "f000010c07056100f7",
        80_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "checksum-21-after-store-slot0",
        "f000010c07052100090c0c0000000b0c0c000000f7",
        8_000_000,
        false,
    );
    push_hex(
        &mut plan,
        "store-61-slot0d-on-seed",
        "f000010c0705610df7",
        80_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "store-61-slot3b",
        "f000010c0705613bf7",
        8_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "store-61-slot3c",
        "f000010c0705613cf7",
        4_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "probe-2d-parameter0",
        "f000010c07052d00f7",
        2_000_000,
        true,
    );
    for op in CATALOG_PROBES {
        let bytes = vec![0xF0, 0x00, 0x01, 0x0C, 0x07, 0x05, *op, 0xF7];
        plan.push(Step {
            id: Box::leak(format!("catalog-probe-{op:02x}").into_boxed_str()),
            bytes,
            budget: 1_000_000,
            fresh: true,
        });
    }

    let mut results: Vec<String> = Vec::new();
    let mut carry = false;
    for step in &plan {
        if !only.is_empty() && !step.id.contains(&only) {
            continue;
        }
        if step.fresh || !carry {
            pram.copy_from_slice(&p_snap);
            xram.copy_from_slice(&x_snap);
            yram.copy_from_slice(&y_snap);
            seed_program(&mut yram);
            peri.reset_machine();
        } else {
            peri.reset_log();
        }
        eprint!("run {} ({} bytes) ... ", step.id, step.bytes.len());
        let _ = io::stderr().flush();
        let result = execute(&mut pram, &mut xram, &mut yram, &map, &mut jit, peri, step);
        eprintln!(
            "{} pc={} cycles={}",
            result.stop, result.stop_pc, result.cycles
        );
        results.push(result.json(step));
        carry = result.stop == "returned";
        write_json(Path::new(&out), &results);
    }
    eprintln!("wrote {} ({} runs)", out, results.len());
}

struct Step {
    id: &'static str,
    bytes: Vec<u8>,
    budget: u64,
    fresh: bool,
}

fn push_hex(plan: &mut Vec<Step>, id: &'static str, hex: &str, budget: u64, fresh: bool) {
    plan.push(Step {
        id,
        bytes: hex_bytes(hex),
        budget,
        fresh,
    });
}

struct Outcome {
    stop: &'static str,
    stop_pc: String,
    cycles: u64,
    reply: Vec<u8>,
    rx_left: usize,
    rx_pending: Vec<u8>,
    y0757: u32,
    y155a: u32,
    y123a: u32,
    program_sha: String,
    flash_sha: Vec<(u32, String)>,
    spi_raw: Vec<u32>,
    spi_wire: Vec<u8>,
    spi_count: u64,
    read_addrs: Vec<u32>,
    read_count: u64,
    read_last: u32,
    prog_count: u64,
    prog_head: Vec<(u32, u8)>,
    erase_addrs: Vec<u32>,
    hot_x: Vec<(u32, u32, u32)>,
    hot_y: Vec<(u32, u32, u32)>,
    power: String,
    notes: Vec<String>,
}

fn execute(
    _pram: &mut [u32],
    xram: &mut [u32],
    yram: &mut [u32],
    map: &MemoryMap,
    jit: &mut JitEngine,
    peri: &mut Periph,
    step: &Step,
) -> Outcome {
    let mut cursor = 0usize;
    rx_fill(xram, &step.bytes, &mut cursor);
    let mut dsp = DspState::new(map.clone());
    dsp.pc = STUB;
    dsp.registers[reg::R7] = STACK;
    let mut reply = Vec::new();
    let mut stop = "budget";
    let mut quiet = 0u32;
    let mut last_mark = progress_mark(xram, yram, peri, &reply, dsp.pc);
    while (dsp.cycle_count as u64) < step.budget {
        rx_fill(xram, &step.bytes, &mut cursor);
        let before = dsp.cycle_count;
        dsp.cycle_budget = 0;
        dsp.run(jit, SLICE);
        let drained = tx_drain(xram, &mut reply);
        if dsp.pc == STUB + 2 {
            stop = "returned";
            break;
        }
        if dsp.pc == 0x31DE {
            stop = "missing-f7";
            break;
        }
        if dsp.halt_requested {
            stop = "halt";
            break;
        }
        if dsp.power_state != PowerState::Normal && dsp.cycle_count == before {
            stop = "power";
            break;
        }
        let mark = progress_mark(xram, yram, peri, &reply, dsp.pc);
        if mark == last_mark && drained == 0 && dsp.pc != 0 {
            quiet += 1;
        } else {
            quiet = 0;
            last_mark = mark;
        }
        // A live handler moves memory, the SPI model, or the transmit ring.
        // Forty quiet slices is 160_000 cycles with none of those changing.
        if quiet >= 40 {
            stop = "stall";
            break;
        }
    }
    let mut notes = Vec::new();
    if cursor < step.bytes.len() {
        notes.push(format!(
            "rx-unconsumed {} of {} bytes",
            step.bytes.len() - cursor,
            step.bytes.len()
        ));
    }
    if load_word(yram, 0x1117) == 0x00A500 {
        notes.push("Y:1117 still holds the synthetic seed word 00A500".into());
    }
    notes.push(format!(
        "watch x14ca={:06X} y113b={:06X} x150b={:06X} y0699={:06X},{:06X},{:06X},{:06X},{:06X},{:06X} y153a={:06X} y1101={:06X} {}",
        load_word(xram, 0x14CA),
        load_word(yram, 0x113B),
        load_word(xram, 0x150B),
        load_word(yram, 0x0699),
        load_word(yram, 0x069A),
        load_word(yram, 0x069B),
        load_word(yram, 0x069C),
        load_word(yram, 0x069D),
        load_word(yram, 0x069E),
        load_word(yram, 0x153A),
        load_word(yram, 0x1101),
        program_diffs(yram)
    ));
    Outcome {
        stop,
        stop_pc: format!("0x{:04X}", dsp.pc),
        cycles: dsp.cycle_count as u64,
        reply,
        rx_left: step.bytes.len() - cursor,
        rx_pending: rx_pending(xram),
        y0757: load_word(yram, 0x0757),
        y155a: load_word(yram, 0x155A),
        y123a: load_word(yram, 0x123A),
        program_sha: sha256(&words_bytes(yram, 0x1117, 0x444)),
        flash_sha: flash_hashes(peri),
        spi_raw: volatile_vec(&peri.spi_raw),
        spi_wire: volatile_bytes(&peri.spi_wire),
        spi_count: volatile_u64(&peri.spi_count),
        read_addrs: volatile_vec(&peri.read_addrs),
        read_count: volatile_u64(&peri.read_count),
        read_last: volatile_u32(&peri.read_last),
        prog_count: volatile_u64(&peri.prog_count),
        prog_head: volatile_pairs(&peri.prog_head),
        erase_addrs: volatile_vec(&peri.erase_addrs),
        hot_x: hot(&peri.x_reads, &peri.x_writes),
        hot_y: hot(&peri.y_reads, &peri.y_writes),
        power: format!("{:?}", dsp.power_state),
        notes,
    }
}

fn progress_mark(xram: &[u32], yram: &[u32], peri: &Periph, reply: &[u8], pc: u32) -> u64 {
    let mut stamp = (reply.len() as u64)
        .wrapping_mul(0x100000001B3)
        .wrapping_add(volatile_u64(&peri.spi_count))
        .wrapping_add(volatile_u64(&peri.prog_count))
        .wrapping_add(load_word(yram, 0x155A) as u64)
        .wrapping_add(load_word(yram, 0x1117) as u64)
        .wrapping_add(load_word(xram, 0x14CB) as u64)
        .wrapping_add(load_word(xram, 0x14CD) as u64)
        .wrapping_add(pc as u64);
    let base = (SLOT_BASE as usize) + 0xCC9;
    if base + 3 <= peri.flash.len() {
        stamp = stamp.wrapping_add(load_byte(&peri.flash, base) as u64);
    }
    stamp
}

fn rx_fill(xram: &mut [u32], msg: &[u8], cursor: &mut usize) {
    let mut prod = load_word(xram, 0x14CE) & 0x3FF;
    let cons = load_word(xram, 0x14CB) & 0x3FF;
    while *cursor < msg.len() {
        let next = (prod + 1) & 0x3FF;
        if next == cons {
            break;
        }
        store_word(xram, RX_BASE + prod as usize, msg[*cursor] as u32);
        *cursor += 1;
        prod = next;
    }
    store_word(xram, 0x14CE, prod);
}

fn tx_drain(xram: &mut [u32], reply: &mut Vec<u8>) -> usize {
    let mut read = load_word(xram, 0x14C9) & 0x3F;
    let write = load_word(xram, 0x14CD) & 0x3F;
    let mut n = 0usize;
    while read != write {
        reply.push((load_word(xram, TX_BASE + read as usize) & 0xFF) as u8);
        read = (read + 1) & 0x3F;
        n += 1;
        if n > 64 {
            break;
        }
    }
    store_word(xram, 0x14C9, read);
    n
}

fn rx_pending(xram: &[u32]) -> Vec<u8> {
    let mut index = load_word(xram, 0x14CB) & 0x3FF;
    let prod = load_word(xram, 0x14CE) & 0x3FF;
    let mut out = Vec::new();
    while index != prod && out.len() < 32 {
        out.push((load_word(xram, RX_BASE + index as usize) & 0xFF) as u8);
        index = (index + 1) & 0x3FF;
    }
    out
}

fn volatile_u64(value: &u64) -> u64 {
    unsafe { std::ptr::read_volatile(value) }
}

fn volatile_u32(value: &u32) -> u32 {
    unsafe { std::ptr::read_volatile(value) }
}

fn volatile_vec(value: &Vec<u32>) -> Vec<u32> {
    // Copy the header, clone the buffer, and forget the copy. Dropping the
    // copy would free the buffer the live Vec still owns.
    let copied = unsafe { std::ptr::read_volatile(value) };
    let cloned = copied.clone();
    std::mem::forget(copied);
    cloned
}

fn volatile_bytes(value: &Vec<u8>) -> Vec<u8> {
    let copied = unsafe { std::ptr::read_volatile(value) };
    let cloned = copied.clone();
    std::mem::forget(copied);
    cloned
}

fn volatile_pairs(value: &Vec<(u32, u8)>) -> Vec<(u32, u8)> {
    let copied = unsafe { std::ptr::read_volatile(value) };
    let cloned = copied.clone();
    std::mem::forget(copied);
    cloned
}

fn program_diffs(yram: &[u32]) -> String {
    let mut sum = 0u32;
    let mut diffs = Vec::new();
    for index in 0..0x444 {
        let word = load_word(yram, 0x1117 + index);
        if index < 0x443 {
            sum = sum.wrapping_add(word) & 0x00FF_FFFF;
        }
        let seed = 0x00A500 | ((index as u32) & 0xFF);
        if word != seed && diffs.len() < 6 {
            diffs.push(format!("{index:03X}:{word:06X}"));
        }
    }
    format!("sum443={sum:06X} diffs={}", diffs.join(" "))
}

fn seed_program(yram: &mut [u32]) {
    for i in 0..0x444 {
        yram[0x1117 + i] = 0x00A500 | ((i as u32) & 0xFF);
    }
}

fn pattern(slot: u32, offset: usize) -> u8 {
    let mix = slot as u8;
    if offset < HEAD.len() {
        HEAD[offset] ^ mix
    } else {
        (offset as u8).wrapping_mul(3).wrapping_add(0x5A) ^ ((offset >> 8) as u8) ^ mix
    }
}

fn paint_flash(mem: &mut [u8]) {
    mem.fill(0xFF);
    for slot in (0u32..60).chain(std::iter::once(0x7F)) {
        let base = (SLOT_BASE + (slot << 12)) as usize;
        for off in 0..0x1000 {
            mem[base + off] = pattern(slot, off);
        }
    }
}

fn memory_map(
    pram: &mut [u32],
    xram: &mut [u32],
    yram: &mut [u32],
    peri: *mut Periph,
) -> MemoryMap {
    let ram = |buf: &mut [u32]| MemoryRegion {
        start: 0,
        end: buf.len() as u32,
        kind: RegionKind::Buffer {
            base: buf.as_mut_ptr(),
            offset: 0,
        },
    };
    let hook = |read_fn, write_fn| MemoryRegion {
        start: 0x00FF_FF80,
        end: 0x0100_0000,
        kind: RegionKind::Callback {
            opaque: peri as *mut _,
            read_fn,
            write_fn,
        },
    };
    MemoryMap {
        p_regions: vec![ram(pram)],
        x_regions: vec![ram(xram), hook(read_x, write_x)],
        y_regions: vec![ram(yram), hook(read_y, write_y)],
    }
}

fn load_image(path: &Path) -> (Vec<(u32, u32)>, Vec<(u32, u32)>, Vec<(u32, u32)>) {
    let blob = fs::read(path).expect("read image");
    assert!(blob.starts_with(b"JTV1"), "bad image magic");
    let mut off = 4 + 32;
    let mut spaces = Vec::new();
    for _ in 0..3 {
        let n = u32::from_le_bytes(blob[off..off + 4].try_into().unwrap()) as usize;
        off += 4;
        let mut words = Vec::with_capacity(n);
        for _ in 0..n {
            let addr = u32::from_le_bytes(blob[off..off + 4].try_into().unwrap());
            let word = u32::from_le_bytes(blob[off + 4..off + 8].try_into().unwrap());
            words.push((addr, word & 0xFF_FFFF));
            off += 8;
        }
        spaces.push(words);
    }
    let y = &spaces[2];
    let y1117 = y.iter().find(|(a, _)| *a == 0x1117).map(|(_, w)| *w);
    let y1109 = y.iter().find(|(a, _)| *a == 0x1109).map(|(_, w)| *w);
    assert_eq!(y1117, Some(0x4D3), "Y:1117");
    assert_eq!(y1109, Some(0x05), "Y:1109");
    (spaces.remove(0), spaces.remove(0), spaces.remove(0))
}

fn words_bytes(yram: &[u32], start: usize, count: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(count * 3);
    for index in start..start + count {
        let word = load_word(yram, index);
        out.push((word & 0xFF) as u8);
        out.push(((word >> 8) & 0xFF) as u8);
        out.push(((word >> 16) & 0xFF) as u8);
    }
    out
}

fn sha256(bytes: &[u8]) -> String {
    let mut child = Command::new("sha256sum")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("sha256sum");
    child.stdin.as_mut().unwrap().write_all(bytes).unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("none")
        .to_string()
}

fn hex_bytes(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0xF) as usize] as char);
    }
    out
}

fn nibble_word(word: u32) -> [u8; 6] {
    let mut out = [0u8; 6];
    for i in 0..6 {
        out[i] = ((word >> (4 * i)) & 0xF) as u8;
    }
    out
}

fn decode_nibbles(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 6 {
        return None;
    }
    let mut word = 0u32;
    for i in 0..6 {
        if bytes[i] > 0x0F {
            return None;
        }
        word |= (bytes[i] as u32) << (4 * i);
    }
    Some(word)
}

fn upload_43() -> Vec<u8> {
    let mut msg = vec![0xF0, 0x00, 0x01, 0x0C, 0x07, 0x05, 0x43];
    msg.extend_from_slice(&nibble_word(0x444));
    msg.extend_from_slice(&nibble_word(0));
    for _ in 0..0x444 {
        msg.extend_from_slice(&nibble_word(0));
    }
    msg.push(0xF7);
    msg
}

/// 8-bit SHI mode clocks one byte. Command immediates are in bits 7-0.
/// Address and data bytes are shifted into bits 23-16. A word whose upper
/// 16 bits are zero therefore contributes its low byte; any other word
/// contributes bits 23-16, which is what the DSP56364 manual describes.
fn wire_byte(word: u32) -> u8 {
    if word & 0x00FF_FF00 == 0 {
        (word & 0xFF) as u8
    } else {
        ((word >> 16) & 0xFF) as u8
    }
}

fn unpack_midi(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in bytes.chunks(8) {
        if chunk.len() < 8 {
            break;
        }
        let msb = chunk[7];
        for i in 0..7 {
            let bit = (msb >> (6 - i)) & 1;
            out.push(chunk[i] | (bit << 7));
        }
    }
    out
}

fn flash_hashes(peri: &Periph) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for slot in [0u32, 0x0D, 0x7F] {
        let base = (SLOT_BASE + (slot << 12)) as usize;
        let mut bytes = vec![0u8; 0x1000];
        for index in 0..0x1000 {
            bytes[index] = load_byte(&peri.flash, base + index);
        }
        out.push((slot, sha256(&bytes)));
    }
    out
}

fn hot(reads: &[u32; 128], writes: &[u32; 128]) -> Vec<(u32, u32, u32)> {
    let mut rows = Vec::new();
    for index in 0..128 {
        let read = load_word(reads, index);
        let write = load_word(writes, index);
        if read != 0 || write != 0 {
            rows.push((0x00FF_FF80 + index as u32, read, write));
        }
    }
    rows
}

fn load_byte(bytes: &[u8], index: usize) -> u8 {
    unsafe { std::ptr::read_volatile(bytes.as_ptr().add(index)) }
}

fn write_json(path: &Path, results: &[String]) {
    let mut body = String::from(
        "{\n  \"label\": \"emulated on dsp56300-emu 4e86e4b9\",\n  \"archive_sha256\": \"2fef487fa9e16ff0db123d8c7a53ffc8bfdcdf0cf7e100d20f91f305f10f01cf\",\n  \"image\": \"synthetic flash and program seed, not factory presets\",\n  \"runs\": [\n",
    );
    for (index, result) in results.iter().enumerate() {
        body.push_str(result);
        if index + 1 != results.len() {
            body.push(',');
        }
        body.push('\n');
    }
    body.push_str("  ]\n}\n");
    fs::write(path, body).expect("write json");
}

impl Outcome {
    fn json(&self, step: &Step) -> String {
        let mut notes = self.notes.clone();
        let request_sha = sha256(&step.bytes);
        let reply_sha = sha256(&self.reply);
        let (frame, payload_note) = describe_reply(&step.bytes, &self.reply);
        if let Some(note) = payload_note {
            notes.push(note);
        }
        let mut text = String::new();
        text.push_str("    {\n");
        field(&mut text, "id", step.id, true);
        field(&mut text, "stop", self.stop, true);
        field(&mut text, "stop_pc", &self.stop_pc, true);
        field(&mut text, "power", &self.power, true);
        num(&mut text, "cycles", self.cycles);
        num(&mut text, "request_bytes", step.bytes.len() as u64);
        field(&mut text, "request_sha256", &request_sha, true);
        num(&mut text, "reply_bytes", self.reply.len() as u64);
        field(&mut text, "reply_sha256", &reply_sha, true);
        field(&mut text, "reply_hex", &to_hex(&self.reply), true);
        num(&mut text, "rx_unconsumed", self.rx_left as u64);
        field(&mut text, "rx_pending_hex", &to_hex(&self.rx_pending), true);
        field(&mut text, "y0757", &format!("{:06X}", self.y0757), true);
        field(&mut text, "y155a", &format!("{:06X}", self.y155a), true);
        field(&mut text, "y123a", &format!("{:06X}", self.y123a), true);
        field(&mut text, "program_buffer_sha256", &self.program_sha, true);
        num(&mut text, "spi_transfers", self.spi_count);
        field(&mut text, "spi_raw_head", &hex_words(&self.spi_raw), true);
        field(&mut text, "spi_wire_head", &to_hex(&self.spi_wire), true);
        field(
            &mut text,
            "spi_read_addrs",
            &hex_words(&self.read_addrs),
            true,
        );
        num(&mut text, "spi_read_count", self.read_count);
        field(
            &mut text,
            "spi_read_last",
            &format!("{:06X}", self.read_last),
            true,
        );
        num(&mut text, "flash_program_bytes", self.prog_count);
        field(
            &mut text,
            "flash_program_head",
            &prog_hex(&self.prog_head),
            true,
        );
        field(
            &mut text,
            "flash_erase_addrs",
            &hex_words(&self.erase_addrs),
            true,
        );
        text.push_str("      \"flash_slot_sha256\": {");
        for (index, (slot, sha)) in self.flash_sha.iter().enumerate() {
            if index != 0 {
                text.push_str(", ");
            }
            text.push_str(&format!("\"{slot:02X}\": \"{sha}\""));
        }
        text.push_str("},\n");
        text.push_str("      \"x_periph\": [");
        for (index, (addr, reads, writes)) in self.hot_x.iter().enumerate() {
            if index != 0 {
                text.push_str(", ");
            }
            text.push_str(&format!(
                "{{\"addr\": \"{addr:06X}\", \"reads\": {reads}, \"writes\": {writes}}}"
            ));
        }
        text.push_str("],\n      \"y_periph\": [");
        for (index, (addr, reads, writes)) in self.hot_y.iter().enumerate() {
            if index != 0 {
                text.push_str(", ");
            }
            text.push_str(&format!(
                "{{\"addr\": \"{addr:06X}\", \"reads\": {reads}, \"writes\": {writes}}}"
            ));
        }
        text.push_str("],\n");
        if let Some(frame) = frame {
            text.push_str(&frame);
        }
        text.push_str("      \"notes\": [");
        for (index, note) in notes.iter().enumerate() {
            if index != 0 {
                text.push_str(", ");
            }
            text.push('"');
            text.push_str(&note.replace('\\', "\\\\").replace('"', "\\\""));
            text.push('"');
        }
        text.push_str("]\n    }");
        text
    }
}

fn field(text: &mut String, key: &str, value: &str, comma: bool) {
    text.push_str(&format!("      \"{key}\": \"{value}\""));
    if comma {
        text.push(',');
    }
    text.push('\n');
}

fn num(text: &mut String, key: &str, value: u64) {
    text.push_str(&format!("      \"{key}\": {value},\n"));
}

fn hex_words(words: &[u32]) -> String {
    words
        .iter()
        .map(|word| format!("{word:06X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn prog_hex(pairs: &[(u32, u8)]) -> String {
    pairs
        .iter()
        .map(|(addr, byte)| format!("{addr:06X}:{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn describe_reply(request: &[u8], reply: &[u8]) -> (Option<String>, Option<String>) {
    if request.len() < 8 || request[6] != 0x21 || reply.len() < 27 {
        return (None, None);
    }
    let slot = request[7] as u32;
    let start = decode_nibbles(&request[8..14]).unwrap_or(0xFFFF_FF);
    let end = decode_nibbles(&request[14..20]).unwrap_or(0xFFFF_FF);
    let mut text = String::new();
    let echoed_slot = reply.get(7).copied().unwrap_or(0xFF);
    let reply_start = decode_nibbles(&reply[8..14]).unwrap_or(0xFFFF_FF);
    let reply_end = decode_nibbles(&reply[14..20]).unwrap_or(0xFFFF_FF);
    let extent = decode_nibbles(&reply[20..26]).unwrap_or(0xFFFF_FF);
    let packed = if reply.last() == Some(&0xF7) {
        &reply[26..reply.len() - 1]
    } else {
        &reply[26..]
    };
    let data = unpack_midi(packed);
    let count = end.saturating_sub(start).saturating_add(1) as usize;
    let got = &data[..data.len().min(count)];
    let mut matches = true;
    if start > 0x1000 || count == 0 || got.len() != count {
        matches = false;
    } else {
        for (index, byte) in got.iter().enumerate() {
            if *byte != pattern(slot, start as usize + index) {
                matches = false;
                break;
            }
        }
    }
    text.push_str(&format!(
        "      \"read_frame\": {{\"request_slot\": \"{slot:02X}\", \"echoed_slot\": \"{echoed_slot:02X}\", \"request_start\": \"{start:06X}\", \"request_end\": \"{end:06X}\", \"reply_start\": \"{reply_start:06X}\", \"reply_end\": \"{reply_end:06X}\", \"extent\": \"{extent:06X}\", \"packed_bytes\": {}, \"unpacked_prefix\": \"{}\", \"payload_matches_slot_pattern\": {}}},\n",
        packed.len(),
        to_hex(got),
        if matches { "true" } else { "false" }
    ));
    let note = if matches {
        Some(format!(
            "unpacked payload matches the synthetic flash pattern for slot {slot:02X} at bytes {start:X}..={end:X}"
        ))
    } else {
        Some("unpacked payload does not match that slot's synthetic flash pattern".to_string())
    };
    (Some(text), note)
}

const EDIT_WINDOWS: &[(&str, &str)] = &[
    (
        "read-21-edit-000-332",
        "f000010c0705217f000000000000020303000000f7",
    ),
    (
        "read-21-edit-303-506",
        "f000010c0705217f030303000000050606000000f7",
    ),
    (
        "read-21-edit-606-809",
        "f000010c0705217f060606000000080909000000f7",
    ),
    (
        "read-21-edit-909-ccb",
        "f000010c0705217f0909090000000b0c0c000000f7",
    ),
];

const STORED_WINDOWS: &[(&str, &str)] = &[
    (
        "read-21-slot0-000-332",
        "f000010c07052100000000000000020303000000f7",
    ),
    (
        "read-21-slot0-303-506",
        "f000010c07052100030303000000050606000000f7",
    ),
    (
        "read-21-slot0-606-809",
        "f000010c07052100060606000000080909000000f7",
    ),
    (
        "read-21-slot0-909-ccb",
        "f000010c070521000909090000000b0c0c000000f7",
    ),
];

const CATALOG_PROBES: &[u8] = &[
    0x14, 0x19, 0x1A, 0x1F, 0x2D, 0x32, 0x3D, 0x48, 0x50, 0x52, 0x55, 0x5D, 0x7B,
];

struct Periph {
    flash: Vec<u8>,
    wel: bool,
    gpio98: u32,
    bd: u32,
    hcsr: u32,
    hckr: u32,
    hrx: u32,
    hrx_valid: bool,
    htx_empty: bool,
    cs: bool,
    cmd: CmdState,
    miso_next: u8,
    aai_next: Option<u32>,
    /// The next MOSI byte after a 0x03 address is a dummy clock, not a program.
    read_follow: bool,
    spi_raw: Vec<u32>,
    spi_wire: Vec<u8>,
    spi_count: u64,
    read_addrs: Vec<u32>,
    read_count: u64,
    read_last: u32,
    prog_count: u64,
    prog_head: Vec<(u32, u8)>,
    erase_addrs: Vec<u32>,
    x_reads: [u32; 128],
    x_writes: [u32; 128],
    y_reads: [u32; 128],
    y_writes: [u32; 128],
}

#[derive(Clone, Copy)]
enum CmdState {
    Idle,
    ReadAddr { got: u8, addr: u32 },
    EraseAddr { got: u8, addr: u32 },
    PageAddr { got: u8, addr: u32 },
    PageData { addr: u32 },
    AaiAddr { got: u8, addr: u32 },
    AaiData { addr: u32 },
    StatusClock,
}

impl Periph {
    fn new() -> Self {
        let mut peri = Self {
            flash: vec![0xFF; FLASH_BYTES],
            wel: false,
            gpio98: 0x10,
            bd: 0x80,
            hcsr: 0,
            hckr: 0,
            hrx: 0,
            hrx_valid: false,
            htx_empty: true,
            cs: false,
            cmd: CmdState::Idle,
            miso_next: 0xFF,
            aai_next: None,
            read_follow: false,
            spi_raw: Vec::new(),
            spi_wire: Vec::new(),
            spi_count: 0,
            read_addrs: Vec::new(),
            read_count: 0,
            read_last: 0,
            prog_count: 0,
            prog_head: Vec::new(),
            erase_addrs: Vec::new(),
            x_reads: [0; 128],
            x_writes: [0; 128],
            y_reads: [0; 128],
            y_writes: [0; 128],
        };
        paint_flash(&mut peri.flash);
        peri
    }

    fn reset_machine(&mut self) {
        self.flash.fill(0xFF);
        paint_flash(&mut self.flash);
        self.wel = false;
        self.aai_next = None;
        self.reset_log();
    }

    fn reset_log(&mut self) {
        self.gpio98 = 0x10;
        self.bd = 0x80;
        self.hcsr = 0;
        self.hckr = 0;
        self.hrx = 0;
        self.hrx_valid = false;
        self.htx_empty = true;
        self.cs = false;
        self.cmd = CmdState::Idle;
        self.miso_next = 0xFF;
        self.read_follow = false;
        self.spi_raw.clear();
        self.spi_wire.clear();
        self.spi_count = 0;
        self.read_addrs.clear();
        self.read_count = 0;
        self.read_last = 0;
        self.prog_count = 0;
        self.prog_head.clear();
        self.erase_addrs.clear();
        self.x_reads = [0; 128];
        self.x_writes = [0; 128];
        self.y_reads = [0; 128];
        self.y_writes = [0; 128];
    }

    fn index(addr: u32) -> Option<usize> {
        let off = addr.wrapping_sub(0x00FF_FF80);
        if off < 128 { Some(off as usize) } else { None }
    }

    fn read_x(&mut self, addr: u32) -> u32 {
        let Some(index) = Self::index(addr) else {
            return 0;
        };
        self.x_reads[index] = self.x_reads[index].saturating_add(1);
        match addr & 0xFF_FFFF {
            0xFF_FF91 => self.hcsr_value(),
            0xFF_FF90 => self.hckr,
            0xFF_FF94 => {
                let value = if self.hrx_valid { self.hrx } else { 0 };
                self.hrx_valid = false;
                value
            }
            0xFF_FF98 => self.gpio98,
            0xFF_FFBD => self.bd,
            _ => 0,
        }
    }

    fn write_x(&mut self, addr: u32, value: u32) {
        let Some(index) = Self::index(addr) else {
            return;
        };
        self.x_writes[index] = self.x_writes[index].saturating_add(1);
        let value = value & 0xFF_FFFF;
        match addr & 0xFF_FFFF {
            0xFF_FF91 => self.hcsr = value,
            0xFF_FF90 => self.hckr = value,
            0xFF_FF93 => self.shift(value),
            0xFF_FF98 => self.set_gpio(value),
            0xFF_FFBD => self.bd = value,
            _ => {}
        }
    }

    fn read_y(&mut self, addr: u32) -> u32 {
        if let Some(index) = Self::index(addr) {
            self.y_reads[index] = self.y_reads[index].saturating_add(1);
        }
        0
    }

    fn write_y(&mut self, addr: u32, _value: u32) {
        if let Some(index) = Self::index(addr) {
            self.y_writes[index] = self.y_writes[index].saturating_add(1);
        }
    }

    fn hcsr_value(&self) -> u32 {
        const STATUS: u32 =
            (1 << 14) | (1 << 15) | (1 << 17) | (1 << 19) | (1 << 20) | (1 << 21) | (1 << 22);
        let mut value = self.hcsr & !STATUS;
        if self.htx_empty {
            value |= 1 << 15;
        }
        if self.hrx_valid {
            value |= (1 << 17) | (1 << 19);
        }
        value
    }

    fn set_gpio(&mut self, value: u32) {
        let selected = value & 0x10 == 0;
        if selected && !self.cs {
            self.cmd = CmdState::Idle;
            self.miso_next = 0xFF;
        }
        if self.cs && !selected {
            self.cs_release();
        }
        self.cs = selected;
        self.gpio98 = value;
    }

    fn cs_release(&mut self) {
        if let CmdState::EraseAddr { got: 3, addr } = self.cmd {
            if self.wel {
                let sector = (addr & !0xFFF) as usize;
                if sector + 0x1000 <= self.flash.len() {
                    self.flash[sector..sector + 0x1000].fill(0xFF);
                    if self.erase_addrs.len() < 8 {
                        self.erase_addrs.push(addr);
                    }
                }
            }
        }
        self.cmd = CmdState::Idle;
        self.miso_next = 0xFF;
    }

    fn shift(&mut self, raw: u32) {
        let mosi = wire_byte(raw);
        self.spi_count += 1;
        if self.spi_raw.len() < 48 {
            self.spi_raw.push(raw);
        }
        if self.spi_wire.len() < 48 {
            self.spi_wire.push(mosi);
        }
        let miso = self.miso_next;
        self.miso_next = 0xFF;
        if self.cs {
            self.on_mosi(mosi);
        }
        self.hrx = (miso as u32) << 16;
        self.hrx_valid = true;
        self.htx_empty = true;
    }

    fn on_mosi(&mut self, mosi: u8) {
        match self.cmd {
            CmdState::Idle => self.start_cmd(mosi),
            CmdState::StatusClock => self.cmd = CmdState::Idle,
            CmdState::ReadAddr { got, addr } => {
                let addr = (addr << 8) | mosi as u32;
                if got == 2 {
                    self.read_count += 1;
                    self.read_last = addr;
                    if self.read_addrs.len() < 8 {
                        self.read_addrs.push(addr);
                    }
                    self.prepare_read(addr);
                } else {
                    self.cmd = CmdState::ReadAddr { got: got + 1, addr };
                }
            }
            CmdState::EraseAddr { got, addr } => {
                let addr = (addr << 8) | mosi as u32;
                self.cmd = CmdState::EraseAddr { got: got + 1, addr };
            }
            CmdState::PageAddr { got, addr } => {
                let addr = (addr << 8) | mosi as u32;
                if got == 2 {
                    self.cmd = CmdState::PageData { addr };
                } else {
                    self.cmd = CmdState::PageAddr { got: got + 1, addr };
                }
            }
            CmdState::PageData { addr } => {
                self.program(addr, mosi);
                self.cmd = CmdState::PageData {
                    addr: addr.wrapping_add(1),
                };
            }
            CmdState::AaiAddr { got, addr } => {
                let addr = (addr << 8) | mosi as u32;
                if got == 2 {
                    self.cmd = CmdState::AaiData { addr };
                    self.aai_next = Some(addr);
                } else {
                    self.cmd = CmdState::AaiAddr { got: got + 1, addr };
                }
            }
            CmdState::AaiData { addr } => {
                // A read continuation also lands here: the byte on MOSI is the
                // dummy clock and the previous transfer already queued MISO.
                if self.read_follow {
                    self.miso_next = self.flash_at(addr);
                    self.cmd = CmdState::AaiData {
                        addr: addr.wrapping_add(1),
                    };
                } else {
                    self.program(addr, mosi);
                    let next = addr.wrapping_add(1);
                    self.aai_next = Some(next);
                    self.cmd = CmdState::AaiData { addr: next };
                }
            }
        }
    }

    fn prepare_read(&mut self, addr: u32) {
        self.miso_next = self.flash_at(addr);
        self.read_follow = true;
        self.cmd = CmdState::AaiData {
            addr: addr.wrapping_add(1),
        };
    }

    fn start_cmd(&mut self, mosi: u8) {
        self.read_follow = false;
        match mosi {
            0x03 => self.cmd = CmdState::ReadAddr { got: 0, addr: 0 },
            0x05 => {
                self.miso_next = if self.wel { 0x02 } else { 0x00 };
                self.cmd = CmdState::StatusClock;
            }
            0x06 => self.wel = true,
            0x04 => {
                self.wel = false;
                self.aai_next = None;
            }
            0x20 => {
                self.aai_next = None;
                self.cmd = CmdState::EraseAddr { got: 0, addr: 0 };
            }
            0x02 => {
                self.aai_next = None;
                self.cmd = CmdState::PageAddr { got: 0, addr: 0 };
            }
            0xAD => {
                if let Some(addr) = self.aai_next {
                    self.cmd = CmdState::AaiData { addr };
                } else {
                    self.cmd = CmdState::AaiAddr { got: 0, addr: 0 };
                }
            }
            _ => self.aai_next = None,
        }
    }

    fn program(&mut self, addr: u32, byte: u8) {
        if !self.wel {
            return;
        }
        let index = addr as usize;
        if index >= self.flash.len() {
            return;
        }
        self.flash[index] = byte;
        self.prog_count += 1;
        if self.prog_head.len() < 24 {
            self.prog_head.push((addr, byte));
        }
    }

    fn flash_at(&self, addr: u32) -> u8 {
        self.flash.get(addr as usize).copied().unwrap_or(0xFF)
    }
}

unsafe extern "C" fn read_x(opaque: *mut std::ffi::c_void, addr: u32) -> u32 {
    unsafe { &mut *(opaque as *mut Periph) }.read_x(addr)
}
unsafe extern "C" fn write_x(opaque: *mut std::ffi::c_void, addr: u32, value: u32) {
    unsafe { &mut *(opaque as *mut Periph) }.write_x(addr, value);
}
unsafe extern "C" fn read_y(opaque: *mut std::ffi::c_void, addr: u32) -> u32 {
    unsafe { &mut *(opaque as *mut Periph) }.read_y(addr)
}
unsafe extern "C" fn write_y(opaque: *mut std::ffi::c_void, addr: u32, value: u32) {
    unsafe { &mut *(opaque as *mut Periph) }.write_y(addr, value);
}
