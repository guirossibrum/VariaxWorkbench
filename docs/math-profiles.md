# Coefficient math profiles

Normal builds retain the `host-std-v1` coefficient profile. An explicit
`portable-math` build selects the experimental
`software-wide-v1/libm-0.2.16` profile. This is not a hardware-access switch.
Both profiles keep all USB/MIDI/audio access locked.

```sh
# Identify the profile in the current binary.
cargo run --bin variax-workbench -- math-profile

# Build the experimental profile, with no GUI or USB feature needed.
cargo build --locked --features portable-math --bin variax-workbench
target/debug/variax-workbench math-profile
```

Selection is fixed at build time, including for stateful host generation. The
same preset parameters can produce different coefficient words under different
profiles; record the profile when comparing outputs. `src/math.rs` is the single
boundary for coefficient transcendental functions and square root. A source
guard rejects direct calls that bypass it. Formats, block ordering, field types,
quantization, checksums and hardware-access policy do not change.

## Software profile contract and dependency

The profile preserves float32 arguments, evaluates the function with software
float64 algorithms, and rounds back to float32. Float64 inputs/results remain
float64. This covers the 44 recovered math call sites, including square root.
No fused operation or expression regrouping is introduced. Wider intermediates
do not guarantee correct rounding for arbitrary float32 inputs: double rounding
remains possible. Tests assume normal nearest rounding with subnormal flushing
disabled, as do the reference audits.

The software profile canonicalizes NaN results at math-function and computed
passive-combination boundaries to negative quiet NaNs (`0xffc00000` for float32,
`0xfff8000000000000` for float64), matching the reference fixtures. This removes
the observed ARM/x86 NaN-sign difference. Within this normalization, finite values, signed zeros and
infinities retain their bits. A sole active pickup is still copied verbatim,
including any supplied NaN payload; it does not undergo computed normalization.

The optional dependency is exactly `libm` 0.2.16, with default features disabled
and `force-soft-floats` enabled. The algorithms compile into the program; they
do not require Linux libm, MPFR, Python, Java, Monkey or an original Line 6
library at runtime. Cargo records the archive checksum. Research helpers verify
the archive and all 155 archived files, and independently check Cargo's resolved
source. The crate has no production transitive dependencies. License and embedded
source notices are preserved in [third_party](../third_party/README.md).

Architecture-specific and intrinsic paths are disabled by this feature even if
another dependency also enables the crate's default `arch` feature. This is the
behavior of the pinned crate's checked build configuration. Ordinary float
arithmetic and program I/O still use the target CPU and OS. Replacing/updating
the math implementation requires a new profile ID and repeated reference checks;
the rest of the coefficient engine calls only this small boundary. Complete
source vendoring/reproducible distribution remains #10/#11 work.

## Offline evidence

The original instructions and the Rust implementation share the selected math
adapter in these comparisons. This independently checks their surrounding
algorithms, not the math library against itself. Separate MPFR and embedded
Windows CRT comparisons provide additional mathematical/runtime evidence;
see [the runtime audit](math-runtime-audit.md).

- All **110 Rust tests** pass with `--all-features` (software profile), and all
  **110 pass with `--features gui,usb`** (host profile). Clippy with warnings
  denied and formatting pass. The six profile-specific expected-output files
  preserve exact comparisons; the original host-profile fixtures are unchanged.
- Both debug and release product binaries match **110 complete numeric patches**
  under their corresponding original-instruction math adapters. The host profile
  retains all existing canonical outputs. The software profile matches the
  independent original-instruction software candidate, MPFR-256 candidate and
  initialized Windows-math candidate for that corpus.
- Both profiles' debug/release binaries match **48 complete synthetic-resource
  cases**. These are existing inputs, not additional distinct samples for #33.
- The software product passes **144 complete original Java/native preset-file
  comparisons** in debug and release, including 24 special-combination cases,
  original reader/ParamMap adjustments and final metadata/checksum overlay. A
  host-profile replay also retains all 144 existing references. The two special
  response snapshots are byte-identical across the tested profiles.
- **828 component cases** pass against original instructions with the matching
  software adapter in debug and release: 600 biquads, 64 pickup tables, 80
  smoothed responses and 84 body interpolations. There are 59 changed raw cases
  versus the host-profile expectations. The initial generated software variant
  therefore failed four old-profile fixture tests (88/92 library tests passed).
  Those failures remain recorded; the new profile's independent exact reference
  values resolve the profile mismatch without adding numerical tolerances.
- Undefined-symbol checks of the software CLI binaries find no imports of the
  tested host transcendental, square-root or FMA functions. The host-profile
  control binaries retain their expected math imports. This is not a claim that
  the executable has no ordinary OS runtime dependencies.

The first cross-target run passed Linux but found a Windows debug CLI stack
overflow and ARM NaN-sign differences in two exact-value tests. The CLI now runs
its command on an explicit 8 MiB worker stack, and the software profile defines
computed NaN bits as described above. Two regression tests cover finite/NaN
normalization and verbatim sole-pickup copies. The corrected replay passes on all three platforms.

The device-free core workflow passed on all three targets with Rust 1.99.1:

| Runner | Rust target | Debug tests | Release tests | Clippy |
| --- | --- | ---: | ---: | --- |
| Ubuntu 24.04 | `x86_64-unknown-linux-gnu` | 105 | 105 | pass |
| Windows 2025 | `x86_64-pc-windows-msvc` | 105 | 105 | pass |
| macOS 15 | `aarch64-apple-darwin` | 105 | 105 | pass |

[CI run 43753969448](https://github.com/guirossibrum/VariaxWorkbench/actions/runs/43753969448)
tests the NaN/stack fix at `6da3e45`; the initial failed run
[43752773871](https://github.com/guirossibrum/VariaxWorkbench/actions/runs/43752773871)
is retained. This scope excludes GUI/USB features and proprietary resources.
It obtains no vendor artifact and contacts no device. Full GUI/platform
packaging, other targets/compilers, broader parameter domains and real audio
remain separate work.

## Reproduction and remaining limits

```sh
python scripts/check_coefficient_math.py
cargo test --all-features
cargo test --features gui,usb
cargo clippy --all-features --all-targets -- -D warnings
cargo clippy --features gui,usb --all-targets -- -D warnings
.tools/python/bin/python scripts/audit_product_math.py
.tools/python/bin/python scripts/audit_engine_math_components.py
```

The optional audits require separately supplied local original modules/resources
and the research math helpers. They never load original libraries as host
processes or provide USB/MIDI/audio services to emulated code. Private receipts,
binary copies, original-derived outputs and resources stay under ignored
`.tools/` and `analysis/` paths. `product-engine-math-v1/<source-fingerprint>/`
receipts bind compiler, source/manifest/lock hashes, binaries, profile and outputs.
The generated-engine experiment remains reproducible from the explicitly pinned
pre-profile Git revision in `build_engine_math_variant.py`; it is a control
experiment, not a copy of future production changes.

Historical Mac libSystem behavior is not authenticated. Full Windows
coefficient/JVM execution, broader model/parameter boundaries, other compiler/CPU
settings, audio/DSP behavior and hardware safety remain unverified. The software
feature is experimental and does not authorize a preset upload or update. Issue
#5 remains open while its remaining runtime/platform limits are tracked; #6
continues broader engine validation after its dependencies are satisfied.

The optional [historical Apple 88.3.9 candidate](apple-tiger-math.md) agrees with
the existing MPFR packed candidates on 110 cases. Its source-specific startup
contract and x87 emulator limitations are separate from this product profile;
it does not change the default or establish full historical-runtime parity.

## Pinned glibc corpus candidate (#424)

An explicit `pinned-math` build selects `pinned-glibc-corpus-v1`. It uses Rust
arithmetic and selects its functions at build time. Ordinary multiplication
and addition retain their original grouping and rounding points. The candidate
uses the existing software profile's computed NaN normalization. It is for
offline compatibility work. A build with just `portable-math` selects
`software-wide-v1/libm-0.2.16`, and a build with neither math feature selects
`host-std-v1`.

The candidate uses Rust ports of the scalar kernels and tables from [Arm
optimized-routines v24.01][arm] at `864fb5e16e6fea44e74fd0f05bcd334e5d38c7ed`,
using the MIT license option. It selects the Arm non-intrinsic arithmetic.
[fpmath 0.2.0][fpmath] supplies the other Rust algorithms under its MIT license
option. That crate has no runtime dependencies. The release was checked against
its Git tag at `b43435ec9f5cddf902290af8192f72fd24a5403e`. Cargo.lock records the
published crate's SHA-256. [License notices](../third_party/README.md#pinned-glibc-corpus-candidate).

| Original import | Recorded arguments | Candidate source |
| --- | ---: | --- |
| `atan2f` | 0 | [fpmath 0.2.0][fpmath] `atan2<f32>` exists. The Rust coefficient engine has no caller. |
| `cos` | 0 | [fpmath 0.2.0][fpmath] `cos<f64>`. |
| `cosf` | 96,808 | [Arm v24.01][arm], `cosf.c`, `sincosf.h`, `sincosf_data.c`. |
| `exp` | 75 | [fpmath 0.2.0][fpmath] `exp<f64>`. |
| `expf` | 1,728 | [Arm v24.01][arm], `expf.c`, `exp2f_data.c`. The Arm kernel also matches the existing raw biquad fixture beyond the trace. |
| `log` | 1,681 | [fpmath 0.2.0][fpmath] `ln<f64>`. |
| `log10f` | 3,131 | [fpmath 0.2.0][fpmath] `log10<f32>`. |
| `pow` | 407 | [fpmath 0.2.0][fpmath] `pow<f64>`. |
| `powf` | 3,898 | [Arm v24.01][arm], `powf.c`, `powf_log2_data.c`, `exp2f_data.c`. [fpmath 0.2.0][fpmath] handles zero, infinity and NaN operands. |
| `sin` | 0 | [fpmath 0.2.0][fpmath] `sin<f64>`. |
| `sinf` | 96,808 | [Arm v24.01][arm], `sinf.c`, `sincosf.h`, `sincosf_data.c`. |
| `tan` | 848 | [fpmath 0.2.0][fpmath] `tan<f64>` plus two exact input-magnitude lookups from the recorded glibc results. |
| `tanf` | 844 | [fpmath 0.2.0][fpmath] `tan<f32>`. |

The Rust math boundary additionally uses fpmath for `sqrt` and its unobserved
same-width fallbacks `ln<f32>` and `log10<f64>`.

The double-tangent lookups intentionally reproduce two one-ULP glibc errors at
the exact input magnitudes recorded in the trace, with odd symmetry verified
against the Linux host. Other arguments use fpmath. The owner chose to
investigate permissive sources after identifying the glibc 2.44 double-tangent
implementation as LGPL-2.1-or-later. This candidate uses no glibc source.
Matching the recorded corpus proves only those recorded results. A separate
Linux x86-64 grid comparison against the local glibc
`2.44+r50+g1848099f063e-1` found **544 of 262,143 unrecorded inputs differ**,
all by one ULP, over 0 through 0.8042477965354919 radians, the span of the
recorded double-tangent arguments. This grid characterizes scalar differences
only. Their effect on packed programs outside the recorded set is unverified.

Linux x86-64 replay matched **206,228 scalar tuples**, **110 whole-generator
programs** and **60 original Java/native factory programs**. The native Apple
silicon replay is pending.

### Offline replay on Linux and Apple silicon

Stage the inputs from an existing private artifact checkout into a new private
directory. The second argument is the local 3.10 factory extraction with
`slot-00.vwm` through `slot-59.vwm`. Keep this directory in private storage
when making it available on the Mac check host.

```sh
python3 scripts/stage_pinned_math_replay.py "$artifact_root" "$factory_presets" "$corpus"
```

From the candidate source checkout on each host, run the following with an
absolute path to the staged corpus and the pinned Cargo dependencies available
locally. The tests validate the recorded input hashes, compare every scalar
result bit, and compare the packed program SHA-256s with the original
references. The factory test uses the app's bundled models and normal editor
renderer. It does not run an editor action or connect to hardware.

```sh
VARIAX_PINNED_MATH_CORPUS="$corpus" cargo test --offline --locked \
  --no-default-features --features pinned-math --lib \
  math::pinned_replay::recorded_ -- --ignored --nocapture
VARIAX_PINNED_MATH_CORPUS="$corpus" cargo test --offline --locked --release \
  --no-default-features --features pinned-math --lib \
  math::pinned_replay::recorded_ -- --ignored --nocapture
```

The exploratory comparison is for Linux x86-64 with the reference host libm.

```sh
VARIAX_PINNED_MATH_CORPUS="$corpus" cargo test --offline --locked --release \
  --no-default-features --features pinned-math --lib \
  math::pinned_replay::compare_unrecorded_host_tangent -- --ignored --nocapture
```

[arm]: https://github.com/ARM-software/optimized-routines/tree/864fb5e16e6fea44e74fd0f05bcd334e5d38c7ed/math
[fpmath]: https://github.com/eduardosm/rust-fpmath/tree/b43435ec9f5cddf902290af8192f72fd24a5403e
