//! Execute Tyler Variax 2.23 SysEx handlers on the DSP56300 emulator.
//!
//! The CPU is the emulator. The serial-host and flash models are the
//! peripheral behaviour those handlers poke. Claims that depend on the
//! flash byte-lane choice are marked in the JSON.

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

mod stream;

/// The emulator writes these buffers through the raw pointers in the memory
/// map. A normal load in this function is not allowed to see that write:
/// the slice reference is `noalias` and `DspState::run` does not borrow it.
fn load_word(words: &[u32], index: usize) -> u32 {
    unsafe { std::ptr::read_volatile(words.as_ptr().add(index)) }
}

fn store_word(words: &mut [u32], index: usize, value: u32) {
    unsafe { std::ptr::write_volatile(words.as_mut_ptr().add(index), value) }
}

use dsp56300_emu::core::{
    DspState, MS_BIT, MemoryMap, MemoryRegion, PowerState, RegionKind, SEN_BIT, XYS_BIT, interrupt,
    reg,
};
use dsp56300_emu::dma::{DmaRegs, service as dma_service};
use dsp56300_emu::jit::JitEngine;

const P_WORDS: usize = 0x8000;
const X_WORDS: usize = 0x4_0000;
const Y_WORDS: usize = 0x1_0000;
const REGION_MAX_BYTES: usize = 0x4_0000;
const HIGH_Y_BASE: u32 = 0x03_0000;
const LATER_CHECK_ENTRY: u32 = 0x28B5;
const LOW_STAGING_START: usize = 3;
const LOW_STAGING_WORDS: usize = 4;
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

    let editor_sequence = env::var("JTV_EDITOR_SEQUENCE").is_ok_and(|value| value == "1");
    let stream_input = env::var("JTV_STREAM_INPUT").is_ok_and(|value| value == "1");
    assert!(
        !stream_input || env::var_os("JTV_SYNTHETIC_HEX").is_none(),
        "stream and synthetic input are mutually exclusive"
    );

    let region = env::var_os("JTV_REGION_FILE").map(|path| {
        assert!(
            stream_input || env::var_os("JTV_SYNTHETIC_HEX").is_some(),
            "JTV_REGION_FILE requires a synthetic frame or stream mode"
        );
        read_region(Path::new(&path), &main_checkout().join("analysis"))
            .expect("invalid private region file")
    });
    let region_bytes = region.as_ref().map(Vec::len);
    assert!(
        !stream_input || region.is_some(),
        "JTV_STREAM_INPUT requires JTV_REGION_FILE"
    );
    let mut high_y = region.as_deref().map(pack_region_words).unwrap_or_default();
    let mut high_watch = HighWatch::new(&mut high_y);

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
    let map = memory_map(
        &mut pram,
        &mut xram,
        &mut yram,
        &mut high_y,
        stream_input.then_some(&mut high_watch),
        peri,
    );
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
        200_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "alt-tuning-43-six-zero",
        "f000010c0705430600000000000c0104000000000000000000000000000000000000000000000000000000000000000000000000000000f7",
        200_000_000,
        true,
    );
    push_hex(
        &mut plan,
        "pitch-fx-mix-43-twelve-zero",
        "f000010c0705430c0000000000000f02000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000f7",
        200_000_000,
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
        200_000_000,
        true,
    );
    plan.push(Step {
        id: "upload-43-all-zero",
        bytes: upload_43(),
        budget: 200_000_000,
        fresh: true,
        redact: false,
    });
    plan.push(Step {
        id: "store-61-after-43-slot0",
        bytes: hex_bytes("f000010c07056100f7"),
        budget: 80_000_000,
        fresh: false,
        redact: false,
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
            redact: false,
        });
    }
    // Full frames, from the 2.23 listing. The one-byte probes above stay so
    // the earlier 50 runs remain comparable. Each payload below is what that
    // handler reads; a trailing F7 the handler does not read stays in the ring.
    push_frame(
        &mut plan,
        "catalog-14-words",
        0x14,
        &frame_words(&[0, 1]),
        8_000_000,
    );
    push_frame(
        &mut plan,
        "catalog-19-selector0",
        0x19,
        &[0x00, 0x00],
        8_000_000,
    );
    let mut body_3d = vec![0x00];
    body_3d.extend(frame_words(&[0; 12]));
    push_frame(
        &mut plan,
        "catalog-3d-twelve-zero",
        0x3D,
        &body_3d,
        20_000_000,
    );
    push_frame(&mut plan, "catalog-55-zero", 0x55, &[0x00, 0xF7], 8_000_000);
    let mut body_5d = frame_words(&[0, 0]);
    body_5d.extend_from_slice(&[0x00, 0x00]);
    push_frame(&mut plan, "catalog-5d-minimum", 0x5D, &body_5d, 20_000_000);
    push_frame(
        &mut plan,
        "catalog-7b-thirty-zero",
        0x7B,
        &frame_words(&[0; 30]),
        20_000_000,
    );
    if !stream_input
        && env::var_os("JTV_SYNTHETIC_HEX").is_none()
        && let Ok(path) = env::var("JTV_HOST_PROGRAM")
    {
        if !path.is_empty() {
            let words = load_host_words(Path::new(&path));
            plan.push(Step {
                id: "host-render-43-program0",
                bytes: upload_43_words(&words),
                budget: 200_000_000,
                fresh: true,
                redact: true,
            });
        }
    }

    if let Ok(input) = env::var("JTV_SYNTHETIC_HEX") {
        let bytes = synthetic_input(&input).expect("invalid synthetic input");
        plan.clear();
        plan.push(Step {
            id: "synthetic-input",
            bytes,
            budget: 20_000_000,
            fresh: true,
            redact: true,
        });
    }

    if stream_input {
        let frames =
            stream::build(region.as_deref().expect("region")).expect("bounded type-0 stream");
        let bytes = frames.into_iter().flatten().collect();
        plan.clear();
        plan.push(Step {
            id: "region-stream",
            bytes,
            budget: 200_000_000,
            fresh: true,
            redact: true,
        });
    }

    if editor_sequence {
        assert!(
            !stream_input && env::var_os("JTV_SYNTHETIC_HEX").is_none() && only.is_empty(),
            "editor sequence cannot be combined with other input selection"
        );
        plan.clear();
        plan.push(Step {
            id: "editor-upload-43",
            bytes: upload_43(),
            budget: 200_000_000,
            fresh: true,
            redact: false,
        });
        push_hex(
            &mut plan,
            "editor-store-61",
            "f000010c07056100f7",
            80_000_000,
            false,
        );
        push_hex(
            &mut plan,
            "editor-checksum-21",
            "f000010c07052100090c0c0000000b0c0c000000f7",
            8_000_000,
            false,
        );
        for (id, hex) in EDIT_WINDOWS.iter().chain(STORED_WINDOWS) {
            push_hex(&mut plan, id, hex, 20_000_000, false);
        }
        push_hex(
            &mut plan,
            "editor-read-44",
            "f000010c0705447ff7",
            20_000_000,
            false,
        );
        // The receiver entry handles one pending MIDI byte per call. Drive it
        // twice for the two bytes left by the unsupported 0x44 dispatch.
        // Do not discard the bytes or reset the RX ring between calls.
        for id in ["editor-drain-1", "editor-drain-2"] {
            plan.push(Step {
                id,
                bytes: Vec::new(),
                budget: 2_000_000,
                fresh: false,
                redact: false,
            });
        }
        push_hex(
            &mut plan,
            "editor-alt-1b",
            "f000010c07051b01f7",
            20_000_000,
            false,
        );
    }

    let selected = plan
        .iter()
        .any(|step| only.is_empty() || step.id.contains(&only));
    if !selected {
        eprintln!("no runs");
        return;
    }
    let output = PathBuf::from(&out);
    if let Err(error) = refuse_existing_output(&output) {
        eprintln!("jtv-handler-emu: {error}");
        std::process::exit(1);
    }
    let run_dir = fresh_run_dir(&main_checkout().join("analysis/jtv-506/runs"));
    eprintln!("effects {}", run_dir.display());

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
        peri.stop_before_persistent = matches!(step.id, "synthetic-input" | "region-stream");
        eprint!("run {} ({} bytes) ... ", step.id, step.bytes.len());
        let _ = io::stderr().flush();
        let result = execute(
            &mut pram,
            &mut xram,
            &mut yram,
            &mut high_y,
            region_bytes,
            stream_input.then_some(&raw mut high_watch),
            &map,
            &mut jit,
            peri,
            step,
            &run_dir,
        );
        eprintln!(
            "{} pc={} cycles={}",
            result.stop, result.stop_pc, result.cycles
        );
        results.push(result.json(step));
        carry = result.stop == "returned";
        let expected_pending = match step.id {
            "editor-read-44" => 2,
            "editor-drain-1" => 1,
            _ => 0,
        };
        if editor_sequence
            && (!carry
                || result.rx_pending != expected_pending
                || result.rx_left != 0
                || (step.id == "editor-upload-43" && reply_class(&result.reply) != "ack-71"))
        {
            eprintln!(
                "editor sequence stopped on return or input-ring boundary; subsequent frames were not sent"
            );
            break;
        }
    }
    let body = json_document(&results);
    if let Err(error) = publish_new(&output, body.as_bytes()) {
        eprintln!("jtv-handler-emu: {error}");
        std::process::exit(1);
    }
    eprintln!("wrote {} ({} runs)", out, results.len());
    eprintln!("effects {}", run_dir.display());
}

struct Step {
    id: &'static str,
    bytes: Vec<u8>,
    budget: u64,
    fresh: bool,
    /// Drop reply bytes and memory words from the public JSON. The private
    /// effect file still has them. Used for the host-rendered program.
    redact: bool,
}

fn push_hex(plan: &mut Vec<Step>, id: &'static str, hex: &str, budget: u64, fresh: bool) {
    plan.push(Step {
        id,
        bytes: hex_bytes(hex),
        budget,
        fresh,
        redact: false,
    });
}

fn push_frame(plan: &mut Vec<Step>, id: &'static str, op: u8, payload: &[u8], budget: u64) {
    let mut bytes = vec![0xF0, 0x00, 0x01, 0x0C, 0x07, 0x05, op];
    bytes.extend_from_slice(payload);
    if payload.last() != Some(&0xF7) {
        bytes.push(0xF7);
    }
    plan.push(Step {
        id,
        bytes,
        budget,
        fresh: true,
        redact: false,
    });
}

fn frame_words(words: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(words.len() * 6);
    for word in words {
        out.extend_from_slice(&nibble_word(*word));
    }
    out
}

struct StopStack {
    sp: u32,
    sc: u32,
    lc: u32,
    la: u32,
    ssh: u32,
    /// On-chip SSH column, top slot first. SSL is not recorded.
    returns: [u32; 16],
}

struct Outcome {
    stop: &'static str,
    stop_pc: String,
    cycles: u64,
    reply: Vec<u8>,
    first_reply_cycle: Option<u64>,
    rx_left: usize,
    rx_pending: usize,
    program_sha: String,
    flash_sha: Vec<(u32, String)>,
    spi_count: u64,
    read_count: u64,
    prog_count: u64,
    hot_x: Vec<(u32, u32, u32)>,
    hot_y: Vec<(u32, u32, u32)>,
    power: String,
    notes: Vec<String>,
    effects: Vec<String>,
    effects_sha: String,
    stack: StopStack,
    ranges: Vec<String>,
    staged: Option<StagedHashes>,
}

struct StagedHashes {
    input_bytes: usize,
    low: String,
    high: String,
    high_reads: Option<u64>,
    high_writes: Option<u64>,
    high_cpu_writes: Option<u64>,
    high_dma_writes: Option<u64>,
    high_written_words: Option<usize>,
}

fn execute(
    pram: &mut [u32],
    xram: &mut [u32],
    yram: &mut [u32],
    high_y: &mut [u32],
    region_bytes: Option<usize>,
    high_watch: Option<*mut HighWatch>,
    map: &MemoryMap,
    jit: &mut JitEngine,
    peri: &mut Periph,
    step: &Step,
    effects_dir: &Path,
) -> Outcome {
    let mut cursor = 0usize;
    rx_fill(xram, &step.bytes, &mut cursor);
    let p_before = snapshot(pram);
    let x_before = snapshot(xram);
    let y_before = snapshot(yram);
    let mut dsp = DspState::new(map.clone());
    dsp.pc = STUB;
    dsp.registers[reg::R7] = STACK;
    // Boot writes OMR $200085 at P:0x15B8 (MA, MC, MS, bit 21), then
    // P:0x69 sets XYS and P:0x6A sets SEN. The stub does not boot.
    // MS, XYS, and SEN are set here so the handler sees the post-boot
    // memory view and the extended stack. EP and SZ are the immediates
    // at P:0x66 and P:0x68. MA, MC, and bit 21 stay at reset.
    dsp.registers[reg::OMR] |= MS_BIT | SEN_BIT | XYS_BIT;
    dsp.registers[reg::EP] = 0x0E24;
    dsp.registers[reg::SZ] = 0x010D;
    // The stub does not execute boot. P:0x17E9 calls the DMA setup,
    // P:0x189D writes DCR5 $4C5AC0, and P:0x1803 then sets DE.
    // P:0x1893, P:0x1887, and P:0x187A write DCO5, DDR5, and DSR5.
    // P:0x17F8–17F9 leave IPRC DMA5 at IPL 0. Static boot immediates.
    seed_post_boot_dma(&mut peri.dma);
    service_dma(&mut dsp, &mut peri.dma, high_watch);
    let trace_from = env::var("JTV_TRACE_FROM")
        .ok()
        .and_then(|text| text.parse::<u64>().ok())
        .unwrap_or(0);
    let trace_until = env::var("JTV_TRACE_UNTIL")
        .ok()
        .and_then(|text| text.parse::<u64>().ok())
        .unwrap_or(0);
    let coarse = env::var_os("JTV_TRACE_COARSE").is_some();
    let mut sen_seen = false;
    let mut prev_pc = dsp.pc;
    let mut prev_uf = false;
    let mut reply = Vec::new();
    let mut first_reply_cycle = None;
    let mut stop = "budget";
    let mut quiet = 0u32;
    let mut last_mark = progress_mark(
        xram,
        yram,
        peri,
        &reply,
        dsp.pc,
        dsp.registers[reg::LC],
        dsp.registers[reg::LA],
    );
    loop {
        if peri.persistent_blocked {
            stop = "persistent-write-blocked";
            break;
        }
        if region_bytes.is_some() && dsp.pc == LATER_CHECK_ENTRY {
            stop = "later-check-entry";
            break;
        }
        if (dsp.cycle_count as u64) >= step.budget {
            break;
        }
        rx_fill(xram, &step.bytes, &mut cursor);
        let before = dsp.cycle_count;
        dsp.cycle_budget = 0;
        let tracing = trace_until > trace_from
            && (dsp.cycle_count as u64) >= trace_from
            && (dsp.cycle_count as u64) < trace_until;
        if tracing {
            let pc_before = dsp.pc;
            let omr_before = dsp.registers[reg::OMR];
            let sp_before = dsp.registers[reg::SP];
            let ssh_before = dsp.registers[reg::SSH];
            let stack_err = dsp.interrupts.pending(interrupt::STACK_ERROR);
            let reset = dsp.interrupts.pending(interrupt::RESET);
            let sen_before = omr_before & (1 << 20) != 0;
            let uf_now = sp_before & 0x20 != 0;
            let watch = matches!(
                pc_before,
                0 | 2 | 0x5A | 0x6A | 0x6F | 0x15B8 | 0x15C0 | 0x4A3D
            ) || (uf_now && !prev_uf);
            dsp.execute_one(jit);
            if peri.persistent_blocked {
                stop = "persistent-write-blocked";
                break;
            }
            service_dma(&mut dsp, &mut peri.dma, high_watch);
            let sen_now = dsp.registers[reg::OMR] & (1 << 20) != 0;
            if watch || (sen_now && !sen_before) {
                eprintln!(
                    "trace prev=0x{prev_pc:04X} pc=0x{pc_before:04X} next=0x{:04X} cycles={} sp={} ssh=0x{:06X} omr=0x{:06X} stack_err={} reset={}",
                    dsp.pc,
                    dsp.cycle_count,
                    sp_before & 0xFF,
                    ssh_before & 0x00FF_FFFF,
                    dsp.registers[reg::OMR],
                    stack_err,
                    reset
                );
            }
            prev_pc = pc_before;
            prev_uf = uf_now;
            if sen_now {
                sen_seen = true;
            }
            if sen_seen && pc_before == 0x4A3D {
                stop = "trace";
                break;
            }
        } else if peri.stop_before_persistent {
            dsp.execute_one(jit);
            if peri.persistent_blocked {
                stop = "persistent-write-blocked";
                break;
            }
            service_dma(&mut dsp, &mut peri.dma, high_watch);
        } else {
            dsp.run(jit, SLICE);
            service_dma(&mut dsp, &mut peri.dma, high_watch);
        }
        if peri.persistent_blocked {
            stop = "persistent-write-blocked";
            break;
        }
        if trace_until > 0 && (dsp.cycle_count as u64) >= trace_until {
            stop = "trace";
            break;
        }
        let drained = tx_drain(xram, &mut reply);
        if drained > 0 && first_reply_cycle.is_none() {
            first_reply_cycle = Some(dsp.cycle_count as u64);
        }
        if coarse {
            let sen_now = dsp.registers[reg::OMR] & (1 << 20) != 0;
            if dsp.cycle_count / 1_000_000 != before / 1_000_000 {
                eprintln!(
                    "coarse pc=0x{:04X} cycles={} omr=0x{:06X} sp={}",
                    dsp.pc,
                    dsp.cycle_count,
                    dsp.registers[reg::OMR],
                    dsp.registers[reg::SP] & 0xFF
                );
            }
            if dsp.registers[reg::SP] & 0x20 != 0 {
                eprintln!(
                    "coarse uf pc=0x{:04X} cycles={} sp={} omr=0x{:06X} stack_err={} reset={}",
                    dsp.pc,
                    dsp.cycle_count,
                    dsp.registers[reg::SP] & 0xFF,
                    dsp.registers[reg::OMR],
                    dsp.interrupts.pending(interrupt::STACK_ERROR),
                    dsp.interrupts.pending(interrupt::RESET)
                );
                stop = "trace";
                break;
            }
            if sen_now && !sen_seen {
                eprintln!(
                    "coarse sen pc=0x{:04X} cycles={} sp={} omr=0x{:06X} stack_err={} reset={}",
                    dsp.pc,
                    dsp.cycle_count,
                    dsp.registers[reg::SP] & 0xFF,
                    dsp.registers[reg::OMR],
                    dsp.interrupts.pending(interrupt::STACK_ERROR),
                    dsp.interrupts.pending(interrupt::RESET)
                );
                stop = "trace";
                break;
            }
            if (dsp.cycle_count as u64) > 40_000_000 && !sen_seen {
                eprintln!(
                    "coarse cap pc=0x{:04X} cycles={} omr=0x{:06X}",
                    dsp.pc,
                    dsp.cycle_count,
                    dsp.registers[reg::OMR]
                );
                stop = "trace";
                break;
            }
        }
        if dsp.cycle_count / 2_000_000 != before / 2_000_000 {
            eprint!(" {}M", dsp.cycle_count / 1_000_000);
            let _ = io::stderr().flush();
        }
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
        let mark = progress_mark(
            xram,
            yram,
            peri,
            &reply,
            dsp.pc,
            dsp.registers[reg::LC],
            dsp.registers[reg::LA],
        );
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
    if !step.redact && load_word(yram, 0x1117) == 0x00A500 {
        notes.push("Y:1117 still holds the synthetic seed word 00A500".into());
    }
    let effects = memory_effects(&p_before, pram, &x_before, xram, &y_before, yram);
    let effects_sha = write_effects(effects_dir, step.id, &effects);
    if step.id == "region-stream"
        || env::var("JTV_EDITOR_SEQUENCE").is_ok_and(|v| v == "1")
        || env::var("JTV_PRIVATE_REPLY").is_ok_and(|v| v == "1")
    {
        publish_new(&effects_dir.join(format!("{}-reply.bin", step.id)), &reply)
            .expect("private reply");
    }
    Outcome {
        stop,
        stop_pc: format!("0x{:04X}", dsp.pc),
        cycles: dsp.cycle_count as u64,
        reply,
        first_reply_cycle,
        rx_left: step.bytes.len() - cursor,
        rx_pending: rx_pending_len(xram),
        program_sha: sha256(&words_bytes(yram, 0x1117, 0x444)),
        flash_sha: flash_hashes(peri),
        spi_count: volatile_u64(&peri.spi_count),
        read_count: volatile_u64(&peri.read_count),
        prog_count: volatile_u64(&peri.prog_count),
        hot_x: hot(&peri.x_reads, &peri.x_writes),
        hot_y: hot(&peri.y_reads, &peri.y_writes),
        power: format!("{:?}", dsp.power_state),
        notes,
        effects,
        effects_sha,
        stack: stop_stack(&dsp),
        ranges: if matches!(step.id, "synthetic-input" | "region-stream") {
            report_ranges(
                &env::var("JTV_OBSERVE_RANGES").unwrap_or_default(),
                pram,
                xram,
                yram,
                high_y,
            )
            .expect("invalid observation ranges")
        } else {
            Vec::new()
        },
        staged: region_bytes.map(|input_bytes| StagedHashes {
            input_bytes,
            low: sha256(&words_bytes(yram, LOW_STAGING_START, LOW_STAGING_WORDS)),
            high: sha256(&words_bytes(high_y, 0, high_y.len())),
            high_reads: high_watch.map(|watch| unsafe { volatile_u64(&(*watch).reads) }),
            high_writes: high_watch.map(|watch| unsafe { volatile_u64(&(*watch).writes) }),
            high_cpu_writes: high_watch.map(|watch| unsafe { volatile_u64(&(*watch).cpu_writes) }),
            high_dma_writes: high_watch.map(|watch| unsafe { volatile_u64(&(*watch).dma_writes) }),
            high_written_words: high_watch.map(|watch| unsafe {
                (*watch).written.iter().filter(|written| **written).count()
            }),
        }),
    }
}

/// SSH column only. `stack[1]` is SSL and is not copied.
fn stop_stack(dsp: &DspState) -> StopStack {
    let sp = dsp.registers[reg::SP];
    let top = (sp & 0xF) as usize;
    let mut returns = [0u32; 16];
    for depth in 0..16 {
        let idx = top.wrapping_sub(depth) & 0xF;
        returns[depth] = dsp.stack[0][idx] & 0x00FF_FFFF;
    }
    StopStack {
        sp: sp & 0x00FF_FFFF,
        sc: dsp.registers[reg::SC],
        lc: dsp.registers[reg::LC],
        la: dsp.registers[reg::LA] & 0x00FF_FFFF,
        ssh: dsp.registers[reg::SSH] & 0x00FF_FFFF,
        returns,
    }
}

fn seed_post_boot_dma(dma: &mut DmaRegs) {
    // Same writes boot makes, in order, so the DE rising edge clears
    // DTD5. The handler stub starts at P:0x30D0 and does not run them.
    dma.write(0x00FF_FFDB, 0x00FF_FFAB);
    dma.write(0x00FF_FFDA, 0x001E60);
    dma.write(0x00FF_FFD9, 0x0000_001F);
    dma.write(0x00FF_FFD8, 0x004C_5AC0);
    dma.write(0x00FF_FFD8, 0x00CC_5AC0);
    dma.write(0x00FF_FFFF, 1 << 22);
}

fn progress_mark(
    xram: &[u32],
    yram: &[u32],
    peri: &Periph,
    reply: &[u8],
    pc: u32,
    lc: u32,
    la: u32,
) -> u64 {
    let mut stamp = (reply.len() as u64)
        .wrapping_mul(0x100000001B3)
        .wrapping_add(volatile_u64(&peri.spi_count))
        .wrapping_add(volatile_u64(&peri.prog_count))
        .wrapping_add(load_word(yram, 0x155A) as u64)
        .wrapping_add(load_word(yram, 0x1117) as u64)
        .wrapping_add(load_word(xram, 0x14CB) as u64)
        .wrapping_add(load_word(xram, 0x14CD) as u64)
        .wrapping_add(pc as u64)
        .wrapping_add(lc as u64)
        .wrapping_add((la as u64) << 24);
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

fn rx_pending_len(xram: &[u32]) -> usize {
    let mut index = load_word(xram, 0x14CB) & 0x3FF;
    let prod = load_word(xram, 0x14CE) & 0x3FF;
    let mut count = 0usize;
    while index != prod {
        count += 1;
        index = (index + 1) & 0x3FF;
        if count > 0x400 {
            break;
        }
    }
    count
}

fn volatile_u64(value: &u64) -> u64 {
    unsafe { std::ptr::read_volatile(value) }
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

/// Count accesses without recording region contents. The backing buffer stays
/// allocated until the emulator has stopped.
struct HighWatch {
    base: *mut u32,
    written: Vec<bool>,
    reads: u64,
    writes: u64,
    cpu_writes: u64,
    dma_writes: u64,
    in_dma: bool,
}

impl HighWatch {
    fn new(words: &mut [u32]) -> Self {
        Self {
            base: words.as_mut_ptr(),
            written: vec![false; words.len()],
            reads: 0,
            writes: 0,
            cpu_writes: 0,
            dma_writes: 0,
            in_dma: false,
        }
    }
}

unsafe extern "C" fn read_high_y(opaque: *mut std::ffi::c_void, addr: u32) -> u32 {
    let watch = unsafe { &mut *(opaque as *mut HighWatch) };
    let index = (addr - HIGH_Y_BASE) as usize;
    watch.reads = watch.reads.saturating_add(1);
    unsafe { std::ptr::read_volatile(watch.base.add(index)) }
}

unsafe extern "C" fn write_high_y(opaque: *mut std::ffi::c_void, addr: u32, value: u32) {
    let watch = unsafe { &mut *(opaque as *mut HighWatch) };
    let index = (addr - HIGH_Y_BASE) as usize;
    watch.writes = watch.writes.saturating_add(1);
    if watch.in_dma {
        watch.dma_writes = watch.dma_writes.saturating_add(1);
    } else {
        watch.cpu_writes = watch.cpu_writes.saturating_add(1);
    }
    watch.written[index] = true;
    unsafe { std::ptr::write_volatile(watch.base.add(index), value & 0x00ff_ffff) };
}

fn service_dma(dsp: &mut DspState, dma: &mut DmaRegs, watch: Option<*mut HighWatch>) {
    if let Some(watch) = watch {
        unsafe {
            (*watch).in_dma = true;
        }
    }
    dma_service(dsp, dma);
    if let Some(watch) = watch {
        unsafe {
            (*watch).in_dma = false;
        }
    }
}

fn memory_map(
    pram: &mut [u32],
    xram: &mut [u32],
    yram: &mut [u32],
    high_y: &mut [u32],
    high_watch: Option<&mut HighWatch>,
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
    let mut y_regions = vec![ram(yram)];
    if !high_y.is_empty() {
        y_regions.push(MemoryRegion {
            start: HIGH_Y_BASE,
            end: HIGH_Y_BASE + high_y.len() as u32,
            kind: high_watch.map_or_else(
                || RegionKind::Buffer {
                    base: high_y.as_mut_ptr(),
                    offset: 0,
                },
                |watch| RegionKind::Callback {
                    opaque: watch as *mut HighWatch as *mut _,
                    read_fn: read_high_y,
                    write_fn: write_high_y,
                },
            ),
        });
    }
    y_regions.push(hook(read_y, write_y));
    MemoryMap {
        p_regions: vec![ram(pram)],
        x_regions: vec![ram(xram), hook(read_x, write_x)],
        y_regions,
        // DSP56364 SC=0 switch. The harness sets OMR.MS after reset so the
        // bank at P:$200–$4FF stays program memory, matching post-boot.
        memory_switch: true,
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

fn synthetic_input(text: &str) -> Result<Vec<u8>, &'static str> {
    if text.is_empty()
        || text.len() > 8192
        || !text.len().is_multiple_of(2)
        || !text.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("expected 1..=4096 hex-encoded bytes");
    }
    Ok(hex_bytes(text))
}

/// Accept only an existing regular file under the main checkout's private
/// analysis tree. Bound the read as well as the metadata check.
fn read_region(path: &Path, analysis: &Path) -> io::Result<Vec<u8>> {
    let root = analysis.canonicalize()?;
    let path = path.canonicalize()?;
    if !path.starts_with(&root) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "region must be under analysis/",
        ));
    }
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > REGION_MAX_BYTES as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "region size must be 1..=262144 bytes",
        ));
    }
    let mut bytes = Vec::new();
    file.take(REGION_MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() > REGION_MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "region size changed or exceeds limit",
        ));
    }
    Ok(bytes)
}

/// Deterministic synthetic byte-to-word packing; this is not a claim about
/// the original DMA transfer. The last short word is zero-padded.
fn pack_region_words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks(3)
        .map(|chunk| {
            chunk.iter().enumerate().fold(0u32, |word, (offset, byte)| {
                word | ((*byte as u32) << (8 * offset))
            })
        })
        .collect()
}

fn report_ranges(
    spec: &str,
    p: &[u32],
    x: &[u32],
    y: &[u32],
    high_y: &[u32],
) -> Result<Vec<String>, &'static str> {
    if spec.is_empty() {
        return Ok(Vec::new());
    }
    let mut reports = Vec::new();
    for entry in spec.split(',') {
        if reports.len() == 16 {
            return Err("at most 16 ranges");
        }
        let mut fields = entry.split(':');
        let space = fields.next().ok_or("missing space")?;
        let words = match space {
            "P" => p,
            "X" => x,
            "Y" => y,
            _ => return Err("unknown space"),
        };
        let start = usize::from_str_radix(fields.next().ok_or("missing start")?, 16)
            .map_err(|_| "invalid start")?;
        let count = usize::from_str_radix(fields.next().ok_or("missing count")?, 16)
            .map_err(|_| "invalid count")?;
        if fields.next().is_some() || count == 0 || count > 4096 {
            return Err("invalid range");
        }
        let high_start = start.checked_sub(HIGH_Y_BASE as usize);
        let mapped = if space == "Y"
            && high_start.is_some_and(|offset| {
                offset
                    .checked_add(count)
                    .is_some_and(|end| end <= high_y.len())
            }) {
            Some((high_y, high_start.unwrap()))
        } else if start
            .checked_add(count)
            .is_some_and(|end| end <= words.len())
        {
            Some((words, start))
        } else {
            None
        };
        let status = mapped.map_or_else(
            || "unavailable".into(),
            |(words, offset)| {
                format!(
                    "observed sha256={}",
                    sha256(&words_bytes(words, offset, count))
                )
            },
        );
        reports.push(format!("{space}:{start:X}:{count:X} {status}"));
    }
    Ok(reports)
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
    upload_43_words(&[0; 0x444])
}

fn upload_43_words(words: &[u32]) -> Vec<u8> {
    let mut msg = vec![0xF0, 0x00, 0x01, 0x0C, 0x07, 0x05, 0x43];
    msg.extend_from_slice(&nibble_word(words.len() as u32));
    msg.extend_from_slice(&nibble_word(0));
    for word in words {
        msg.extend_from_slice(&nibble_word(*word));
    }
    msg.push(0xF7);
    msg
}

fn load_host_words(path: &Path) -> Vec<u32> {
    let blob = fs::read(path).expect("host program");
    assert_eq!(
        blob.len(),
        0x444 * 4,
        "host program must be 1092 little-endian words"
    );
    let words: Vec<u32> = blob
        .chunks_exact(4)
        .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()) & 0x00FF_FFFF)
        .collect();
    assert_eq!(words.len(), 0x444);
    words
}

fn snapshot(words: &[u32]) -> Vec<u32> {
    (0..words.len())
        .map(|index| load_word(words, index))
        .collect()
}

fn memory_effects(
    p_before: &[u32],
    pram: &[u32],
    x_before: &[u32],
    xram: &[u32],
    y_before: &[u32],
    yram: &[u32],
) -> Vec<String> {
    let mut lines = Vec::new();
    push_effects(&mut lines, 'P', p_before, pram);
    push_effects(&mut lines, 'X', x_before, xram);
    push_effects(&mut lines, 'Y', y_before, yram);
    lines
}

fn push_effects(lines: &mut Vec<String>, tag: char, before: &[u32], after: &[u32]) {
    for index in 0..before.len() {
        let now = load_word(after, index);
        if now != before[index] {
            lines.push(format!("{tag} {index:06X} {:06X} {now:06X}", before[index]));
        }
    }
}

fn write_effects(dir: &Path, id: &str, lines: &[String]) -> String {
    let mut body = String::new();
    for line in lines {
        body.push_str(line);
        body.push('\n');
    }
    let path = dir.join(effect_name(id));
    publish_new(&path, body.as_bytes()).unwrap_or_else(|error| panic!("effects: {error}"));
    sha256(body.as_bytes())
}

fn effect_name(id: &str) -> String {
    assert!(
        !id.is_empty()
            && id
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    );
    format!("{id}.txt")
}

/// A new directory under `analysis/jtv-506/runs/`. `create_dir` fails if the
/// name is already there, so a later run cannot reuse this one.
fn fresh_run_dir(root: &Path) -> PathBuf {
    fs::create_dir_all(root).expect("run root");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    for extra in 0..1000 {
        let name = if extra == 0 {
            format!("{nanos}-{}", std::process::id())
        } else {
            format!("{nanos}-{}-{extra}", std::process::id())
        };
        let dir = root.join(name);
        match fs::create_dir(&dir) {
            Ok(()) => return dir,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("create {}: {error}", dir.display()),
        }
    }
    panic!("could not create a new run directory");
}

fn refuse_existing_output(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("output path is empty".into());
    }
    if fs::symlink_metadata(path).is_ok() {
        return Err(format!("{} already exists", path.display()));
    }
    if under_recorded_evidence(path) {
        return Err(format!("{} is inside recorded evidence", path.display()));
    }
    Ok(())
}

fn under_recorded_evidence(path: &Path) -> bool {
    let main = main_checkout();
    let roots = [
        main.join("analysis/jtv-506/iter2"),
        main.join("analysis/jtv-506/iter4"),
    ];
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir().expect("cwd").join(path)
    };
    let candidate = match absolute.parent() {
        Some(parent) if parent.exists() => parent
            .canonicalize()
            .unwrap_or_else(|_| parent.to_path_buf())
            .join(absolute.file_name().unwrap_or_default()),
        _ => absolute,
    };
    roots.iter().any(|root| {
        let root = root.canonicalize().unwrap_or_else(|_| root.clone());
        candidate.starts_with(&root)
    })
}

/// Write `bytes` to a new file. An existing path, including a symlink, is
/// left unchanged. The temporary file is in the destination directory, synced,
/// then hard-linked into place so a crash cannot publish a partial file.
fn publish_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("output path is empty".into());
    }
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("{} is not a file path", path.display()))?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let mut temp_name = file_name.to_os_string();
    temp_name.push(format!(".{}.{nanos}.tmp", std::process::id()));
    let temp = parent.join(temp_name);
    let mut file = match OpenOptions::new().write(true).create_new(true).open(&temp) {
        Ok(file) => file,
        Err(error) => return Err(format!("{}: {error}", temp.display())),
    };
    if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(format!("{}: {error}", temp.display()));
    }
    drop(file);
    match fs::hard_link(&temp, path) {
        Ok(()) => {
            let _ = fs::remove_file(&temp);
            if let Ok(dir) = File::open(parent) {
                let _ = dir.sync_all();
            }
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let _ = fs::remove_file(&temp);
            Err(format!("{} already exists", path.display()))
        }
        Err(error) => {
            let _ = fs::remove_file(&temp);
            Err(format!("{}: {error}", path.display()))
        }
    }
}

fn changed_count(lines: &[String], tag: char) -> u64 {
    lines
        .iter()
        .filter(|line| line.as_bytes().first() == Some(&(tag as u8)))
        .count() as u64
}

fn reply_counts(reply: &[u8]) -> [u64; 6] {
    let mut counts = [0; 6];
    for frame in reply.split_inclusive(|&byte| byte == 0xf7) {
        match frame {
            [0xf0, 0, 1, 0x0c, 7, 5, 0x71, 0xf7] => counts[0] += 1,
            [0xf0, 0, 1, 0x0c, 7, 5, 0x66, 0xf7] => counts[1] += 1,
            [0xf0, 0, 1, 0x0c, 7, 5, 0x73, 0xf7] => counts[2] += 1,
            [0xf0, 0, 1, 0x0c, 7, 5, 0x7f, 0xf7] => counts[3] += 1,
            [0xf0, 0, 1, 0x0c, 7, 5, 0x6e, 0xf7] => counts[4] += 1,
            _ => counts[5] += 1,
        }
    }
    counts
}

fn reply_class(reply: &[u8]) -> &'static str {
    match reply {
        [0xF0, 0x00, 0x01, 0x0C, 0x07, 0x05, 0x71, 0xF7] => "ack-71",
        [0xF0, 0x00, 0x01, 0x0C, 0x07, 0x05, 0x66, 0xF7] => "nack-66",
        [] => "empty",
        _ => "other",
    }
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

fn json_document(results: &[String]) -> String {
    let mut body = String::from(
        "{\n  \"label\": \"emulated on a local copy of dsp56300-emu aab3649 with DSP56364 SC=0 memory switch, stack extension, and DMA channel 5 done; post-boot MS, SEN, XYS, EP $0E24, SZ $010D, DCR5 $CC5AC0, IPRC DMA5 IPL 0; unidentified DRS period and X:$FFFF84 step $10000 per read are inferences; three-instruction switch delay and stack-extension delay cycles not modeled; DMA completion is the whole block at the service point; word timing, address generation, and bus contention are not modeled\",\n  \"archive_sha256\": \"2fef487fa9e16ff0db123d8c7a53ffc8bfdcdf0cf7e100d20f91f305f10f01cf\",\n  \"image\": \"synthetic flash and program seed, not factory presets\",\n  \"effects_policy\": \"public rows keep lengths, counts, hashes, reply class, peripheral address counts, and the on-chip SSH stop stack; reply, SPI, flash, and memory bytes stay in the private effects file; effects_sha256 is that file\",\n  \"stack_record\": \"on-chip SSH column only; SSL and the extension are omitted; SC can differ from the occupied depth by one\",\n  \"runs\": [\n",
    );
    for (index, result) in results.iter().enumerate() {
        body.push_str(result);
        if index + 1 != results.len() {
            body.push(',');
        }
        body.push('\n');
    }
    body.push_str("  ]\n}\n");
    body
}

impl Outcome {
    fn json(&self, step: &Step) -> String {
        let mut notes = self.notes.clone();
        notes.extend(self.ranges.iter().cloned());
        let request_sha = sha256(&step.bytes);
        let reply_sha = sha256(&self.reply);
        let (frame, payload_note) = describe_reply(&step.bytes, &self.reply);
        if !step.redact {
            if let Some(note) = payload_note {
                notes.push(note);
            }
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
        if env::var("JTV_EDITOR_SEQUENCE").is_ok_and(|v| v == "1")
            && let Some(cycle) = self.first_reply_cycle
        {
            num(&mut text, "first_reply_observed_cycle", cycle);
        }
        field(&mut text, "reply_sha256", &reply_sha, true);
        field(&mut text, "reply_class", reply_class(&self.reply), true);
        if step.id == "region-stream" {
            let [ack, nack, reject, code_7f, code_6e, other] = reply_counts(&self.reply);
            num(&mut text, "reply_ack_71_count", ack);
            num(&mut text, "reply_nack_66_count", nack);
            num(&mut text, "reply_reject_73_count", reject);
            num(&mut text, "reply_7f_count", code_7f);
            num(&mut text, "reply_6e_count", code_6e);
            num(&mut text, "reply_other_count", other);
        }
        num(&mut text, "rx_unconsumed", self.rx_left as u64);
        num(&mut text, "rx_pending_bytes", self.rx_pending as u64);
        field(&mut text, "program_buffer_sha256", &self.program_sha, true);
        num(&mut text, "p_changed", changed_count(&self.effects, 'P'));
        num(&mut text, "x_changed", changed_count(&self.effects, 'X'));
        num(&mut text, "y_changed", changed_count(&self.effects, 'Y'));
        field(&mut text, "effects_sha256", &self.effects_sha, true);
        if let Some(staged) = &self.staged {
            num(&mut text, "staged_region_bytes", staged.input_bytes as u64);
            field(&mut text, "low_staging_sha256", &staged.low, true);
            field(&mut text, "high_staging_sha256", &staged.high, true);
            if let (Some(reads), Some(writes), Some(words)) = (
                staged.high_reads,
                staged.high_writes,
                staged.high_written_words,
            ) {
                num(&mut text, "high_window_reads", reads);
                num(&mut text, "high_window_writes", writes);
                num(
                    &mut text,
                    "high_window_cpu_writes",
                    staged.high_cpu_writes.unwrap_or(0),
                );
                num(
                    &mut text,
                    "high_window_dma_writes",
                    staged.high_dma_writes.unwrap_or(0),
                );
                num(
                    &mut text,
                    "high_window_distinct_written_words",
                    words as u64,
                );
            }
        }
        num(&mut text, "spi_transfers", self.spi_count);
        num(&mut text, "spi_read_count", self.read_count);
        num(&mut text, "flash_program_bytes", self.prog_count);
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
        push_stop_stack(&mut text, &self.stack);
        text.push_str(&format!("      \"redacted\": {},\n", step.redact));
        if let Some(frame) = frame {
            if !step.redact {
                text.push_str(&frame);
            }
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

fn push_stop_stack(text: &mut String, stack: &StopStack) {
    text.push_str("      \"stop_stack\": {");
    text.push_str(&format!(
        "\"sp\": \"{:06X}\", \"sc\": {}, \"lc\": {}, \"la\": \"{:06X}\", \"ssh\": \"{:06X}\", \"p_returns\": [",
        stack.sp, stack.sc, stack.lc, stack.la, stack.ssh
    ));
    for (index, addr) in stack.returns.iter().enumerate() {
        if index != 0 {
            text.push_str(", ");
        }
        text.push_str(&format!("\"{addr:06X}\""));
    }
    text.push_str("]},\n");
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
        "      \"read_frame\": {{\"request_slot\": \"{slot:02X}\", \"echoed_slot\": \"{echoed_slot:02X}\", \"request_start\": \"{start:06X}\", \"request_end\": \"{end:06X}\", \"reply_start\": \"{reply_start:06X}\", \"reply_end\": \"{reply_end:06X}\", \"extent\": \"{extent:06X}\", \"packed_bytes\": {}, \"unpacked_bytes\": {}, \"payload_matches_slot_pattern\": {}}},\n",
        packed.len(),
        got.len(),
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
    stop_before_persistent: bool,
    persistent_blocked: bool,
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
    dma: DmaRegs,
    /// Inferred sample counter at X:$FFFF84. The family manual reserves
    /// $FFFF80–$FFFFD7 and does not name this address. Each read advances
    /// by $10000 so the DMA5 compare (delta >= $BF7E) can pass.
    sample_counter: u32,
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
            stop_before_persistent: false,
            persistent_blocked: false,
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
            dma: DmaRegs::reset(),
            sample_counter: 0,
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
        self.persistent_blocked = false;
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
        self.dma = DmaRegs::reset();
        self.sample_counter = 0;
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
        let addr = addr & 0xFF_FFFF;
        if let Some(value) = self.dma.read(addr) {
            return value;
        }
        match addr {
            0xFF_FF91 => self.hcsr_value(),
            0xFF_FF90 => self.hckr,
            0xFF_FF94 => {
                let value = if self.hrx_valid { self.hrx } else { 0 };
                self.hrx_valid = false;
                value
            }
            0xFF_FF98 => self.gpio98,
            0xFF_FFBD => self.bd,
            // Inference. Not named by DSP56300FM Table 11-3. The DMA5
            // ISR samples this twice and divides the delta by $182.
            0xFF_FF84 => {
                let value = self.sample_counter;
                self.sample_counter = self.sample_counter.wrapping_add(0x1_0000) & 0x00FF_FFFF;
                value
            }
            _ => 0,
        }
    }

    fn write_x(&mut self, addr: u32, value: u32) {
        let Some(index) = Self::index(addr) else {
            return;
        };
        self.x_writes[index] = self.x_writes[index].saturating_add(1);
        let value = value & 0xFF_FFFF;
        if self.dma.write(addr, value) {
            return;
        }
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
                    if self.stop_before_persistent {
                        self.persistent_blocked = true;
                        return;
                    }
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
        if self.stop_before_persistent {
            self.persistent_blocked = true;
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

#[cfg(test)]
mod tests {
    use super::{
        CmdState, HIGH_Y_BASE, LATER_CHECK_ENTRY, P_WORDS, Periph, REGION_MAX_BYTES, RX_BASE, STUB,
        Step, X_WORDS, Y_WORDS, execute, fresh_run_dir, memory_map, pack_region_words, publish_new,
        read_region, report_ranges, rx_fill, sha256, synthetic_input, words_bytes,
    };
    use dsp56300_emu::{
        core::{DspState, MemSpace},
        jit::JitEngine,
    };
    use std::fs;

    fn scratch() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "jtv-506-publish-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        fs::create_dir(&dir).expect("scratch");
        dir
    }

    #[test]
    fn synthetic_input_and_observation_are_bounded() {
        assert_eq!(synthetic_input("01aB").unwrap(), [1, 171]);
        assert!(synthetic_input("").is_err());
        assert!(synthetic_input("0").is_err());
        assert!(synthetic_input(&"00".repeat(4097)).is_err());
        assert!(synthetic_input("zz").is_err());
        let reports = report_ranges("P:0:2,X:1:2,Y:0:1", &[1, 2], &[3, 4], &[], &[]).unwrap();
        assert!(reports[0].contains("observed sha256="));
        assert!(reports[1].ends_with("unavailable"));
        assert!(reports[2].ends_with("unavailable"));
        assert!(report_ranges("P:0:0", &[], &[], &[], &[]).is_err());
        assert!(report_ranges("Z:0:1", &[], &[], &[], &[]).is_err());
    }

    #[test]
    fn private_region_is_bounded_and_cannot_escape_analysis() {
        let root = scratch();
        let analysis = root.join("analysis");
        fs::create_dir(&analysis).unwrap();
        let region = analysis.join("region.bin");
        fs::write(&region, [1, 2, 3, 4]).unwrap();
        assert_eq!(read_region(&region, &analysis).unwrap(), [1, 2, 3, 4]);
        let outside = root.join("outside.bin");
        fs::write(&outside, [1]).unwrap();
        assert!(read_region(&outside, &analysis).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, analysis.join("escape")).unwrap();
            assert!(read_region(&analysis.join("escape"), &analysis).is_err());
        }
        fs::write(&region, []).unwrap();
        assert!(read_region(&region, &analysis).is_err());
        fs::write(&region, vec![0xA5; REGION_MAX_BYTES]).unwrap();
        assert_eq!(
            read_region(&region, &analysis).unwrap().len(),
            REGION_MAX_BYTES
        );
        fs::write(&region, vec![0; REGION_MAX_BYTES + 1]).unwrap();
        assert!(read_region(&region, &analysis).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn region_maps_disjoint_words_and_stops_before_later_check() {
        let mut p = vec![0; P_WORDS];
        let mut x = vec![0; X_WORDS];
        let mut y = vec![0; Y_WORDS];
        let input = [1, 2, 3, 4];
        let mut high = pack_region_words(&input);
        assert_eq!(high, [0x030201, 0x000004]);
        p[STUB as usize] = 0x0B_F080;
        p[STUB as usize + 1] = LATER_CHECK_ENTRY;
        let mut periph = Periph::new();
        periph.stop_before_persistent = true;
        let map = memory_map(&mut p, &mut x, &mut y, &mut high, None, &mut periph);
        let cpu = DspState::new(map.clone());
        assert_eq!(cpu.read_memory(MemSpace::Y, HIGH_Y_BASE), 0x030201);
        assert_eq!(cpu.read_memory(MemSpace::Y, HIGH_Y_BASE + 1), 4);
        assert_eq!(cpu.read_memory(MemSpace::Y, HIGH_Y_BASE - 1), 0);
        let observations = report_ranges("Y:30000:2,Y:2FFFF:2", &p, &x, &y, &high).unwrap();
        assert!(observations[0].contains("observed sha256="));
        assert!(observations[1].ends_with("unavailable"));
        let root = scratch();
        let step = Step {
            id: "synthetic-input",
            bytes: vec![0],
            budget: 100_000,
            fresh: true,
            redact: true,
        };
        let mut jit = JitEngine::new(P_WORDS);
        let result = execute(
            &mut p,
            &mut x,
            &mut y,
            &mut high,
            Some(input.len()),
            None,
            &map,
            &mut jit,
            &mut periph,
            &step,
            &root,
        );
        assert_eq!(result.stop, "later-check-entry");
        assert_eq!(result.stop_pc, "0x28B5");
        assert_eq!(periph.prog_count, 0);
        assert!(periph.erase_addrs.is_empty());
        assert!(!periph.persistent_blocked);
        let hashes = result.staged.as_ref().unwrap();
        assert_eq!(hashes.input_bytes, 4);
        assert_eq!(hashes.high, sha256(&words_bytes(&high, 0, high.len())));
        assert_eq!(hashes.low, sha256(&words_bytes(&y, 3, 4)));
        let json = result.json(&step);
        assert!(json.contains("\"high_staging_sha256\""));
        assert!(json.contains("\"low_staging_sha256\""));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn high_window_watcher_counts_reads_and_distinct_written_words() {
        let mut p = vec![0; P_WORDS];
        let mut x = vec![0; X_WORDS];
        let mut y = vec![0; Y_WORDS];
        let mut high = vec![0x123456, 0xabcdef];
        let mut watch = super::HighWatch::new(&mut high);
        let mut periph = Periph::new();
        let map = memory_map(
            &mut p,
            &mut x,
            &mut y,
            &mut high,
            Some(&mut watch),
            &mut periph,
        );
        let mut cpu = DspState::new(map);
        assert_eq!(cpu.read_memory(MemSpace::Y, HIGH_Y_BASE), 0x123456);
        cpu.write_memory(MemSpace::Y, HIGH_Y_BASE, 0x123456);
        cpu.write_memory(MemSpace::Y, HIGH_Y_BASE, 0x010203);
        assert_eq!(cpu.read_memory(MemSpace::Y, HIGH_Y_BASE), 0x010203);
        assert_eq!(watch.reads, 2);
        assert_eq!(watch.writes, 2);
        assert_eq!(watch.cpu_writes, 2);
        assert_eq!(watch.dma_writes, 0);
        assert_eq!(watch.written.iter().filter(|written| **written).count(), 1);
    }

    #[test]
    fn stream_reply_summary_counts_complete_known_and_partial_frames() {
        let bytes = [
            0xf0, 0, 1, 0x0c, 7, 5, 0x71, 0xf7, 0xf0, 0, 1, 0x0c, 7, 5, 0x73, 0xf7, 0xf0, 0,
        ];
        assert_eq!(super::reply_counts(&bytes), [1, 0, 1, 0, 0, 1]);
        assert_eq!(super::reply_counts(&[]), [0; 6]);
    }

    #[test]
    fn synthetic_input_fills_and_resumes_the_bounded_receive_ring() {
        let bytes = synthetic_input(&"ab".repeat(1025)).unwrap();
        let mut memory = vec![0u32; RX_BASE + 1024];
        let mut cursor = 0;
        rx_fill(&mut memory, &bytes, &mut cursor);
        assert_eq!(cursor, 1023);
        assert_eq!(memory[RX_BASE], 0xab);
        assert_eq!(memory[RX_BASE + 1022], 0xab);
        memory[0x14CB] = 2;
        rx_fill(&mut memory, &bytes, &mut cursor);
        assert_eq!(cursor, 1025);
        assert_eq!(memory[RX_BASE + 1023], 0xab);
        assert_eq!(memory[RX_BASE], 0xab);
    }

    #[test]
    fn guard_blocks_program_and_erase_before_mutation() {
        let mut peri = Periph::new();
        peri.flash[..4096].fill(0x42);
        peri.stop_before_persistent = true;
        peri.wel = true;
        peri.cmd = CmdState::PageData { addr: 3 };
        peri.on_mosi(0x91);
        assert!(peri.persistent_blocked);
        assert_eq!(peri.flash[3], 0x42);
        assert_eq!(peri.prog_count, 0);
        peri.persistent_blocked = false;
        peri.cmd = CmdState::EraseAddr { got: 3, addr: 3 };
        peri.cs_release();
        assert!(peri.persistent_blocked);
        assert!(peri.flash[..4096].iter().all(|byte| *byte == 0x42));
        assert!(peri.erase_addrs.is_empty());
    }

    #[test]
    fn second_publish_leaves_the_first_bytes() {
        let dir = scratch();
        let path = dir.join("out.json");
        publish_new(&path, b"original").expect("first");
        let error = publish_new(&path, b"replacement").expect_err("second");
        assert!(error.contains("already exists"), "{error}");
        assert_eq!(fs::read(&path).expect("read"), b"original");
        let names: Vec<_> = fs::read_dir(&dir)
            .expect("list")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("out.json")]);
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn publish_refuses_a_file_that_was_already_there() {
        let dir = scratch();
        let path = dir.join("kept.json");
        fs::write(&path, b"kept").expect("seed");
        let error = publish_new(&path, b"new").expect_err("refuse");
        assert!(error.contains("already exists"), "{error}");
        assert_eq!(fs::read(&path).expect("read"), b"kept");
        let names: Vec<_> = fs::read_dir(&dir)
            .expect("list")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("kept.json")]);
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn back_to_back_run_directories_do_not_replace_effects() {
        let root = scratch();
        let first = fresh_run_dir(&root);
        let second = fresh_run_dir(&root);
        assert_ne!(first, second);
        let effect = first.join("identity-2a.txt");
        publish_new(&effect, b"effect-v1\n").expect("effect");
        publish_new(&second.join("identity-2a.txt"), b"effect-v2\n").expect("other");
        assert_eq!(fs::read(&effect).expect("read"), b"effect-v1\n");
        assert_eq!(
            fs::read(second.join("identity-2a.txt")).expect("read"),
            b"effect-v2\n"
        );
        fs::remove_dir_all(&root).expect("cleanup");
    }
}
