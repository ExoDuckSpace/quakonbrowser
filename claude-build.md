# Quakon — Source Recovery Report

**Date:** 2026-12-03
**Project:** Quakon (Rust desktop browser, crate `quakon` v0.2.0, built on eframe/egui + boa_engine)
**Original build machine:** `C:\Users\LegalesBrot\Desktop\quakon` (Windows, `stable-x86_64-pc-windows-msvc`)
**Subject directory:** `~/Downloads/dead_quackon_source(1)/quakon`

---

## 1. Summary (TL;DR)

**The source code is unrecoverable. The compiled artifacts are fully intact and carry enough information to rebuild the project.**

| Item | Outcome |
|---|---|
| 16 × `.rs` source files | **Lost** — all 0 bytes on disk |
| `Cargo.toml`, `Cargo.lock`, `README.md` | **Lost** — all 0 bytes on disk |
| `.git` history | **Lost** — 0 objects, no HEAD |
| Test fixtures (`js-test.html`, `mdn-smoke-test/*`) | **Lost** — 0 bytes on disk *and* inside the corrupted archive region |
| `quakon-inspect.zip` | **Lost** — 0 bytes |
| `target/debug/quakon.exe` (83 MB) | **Intact** |
| `target/debug/quakon.pdb` (412 MB) | **Intact** |
| 256 crate object files (`incremental/`) | **Intact**, all with CodeView debug info |
| Full API surface (593 symbols) | **Recovered** |
| Dependency list + versions | **Recovered** |

The architecture, module boundaries, public API, and embedded assets are known. Function *bodies* must be re-derived — a rebuild will be functionally faithful but not byte-identical to the original.

---

## 2. What happened to the source

Every source file in the working tree is a **0-byte placeholder**:

```
Cargo.toml           0
README.md            0
.gitignore           0
quakon-crash.log     0
quakon-inspect.zip   0
src/*.rs            0  (16 of 16)
quakon-tests/**     0  (3 files)
js-test.html        0
```

The `.git` directory contains **zero objects** and no valid `HEAD`, so no history is recoverable locally.

This is not a delete-then-partial-restore; it is a consistent "structure only, all content zeroed" state.

---

## 3. The three archives

Three candidate archives exist in `~/Downloads`:

| File | Size | Contents | Verdict |
|---|---|---|---|
| `dead_quackon_source.zip` | 1,048,084,950 B | **Full original source**, but archive corrupted | Corrupt — see §4 |
| `dead_quackon_source(1).zip` | 935,991,589 B | Post-deletion snapshot; source entries are 0 bytes | No source |
| `quakon.zip` | 22,253,519 B | Single file: `quakon.exe` (75 MB, older build) | No source |

`quakon.zip` is only an older build of the executable — no source under any name.

---

## 4. Why the good archive cannot be repaired

`dead_quackon_source.zip` has an **intact central directory** (all 7,301 entries enumerate with correct sizes/offsets/CRCs), but its **local file data is destroyed** for the first portion of the file.

Measured damage:

- Corruption covers bytes `0 … 753,713` (≈736 KB).
- First intact local header begins at offset **753,714**.
- **2,595 entries** fall below that boundary.
- **All 16 `.rs` files fall below it** (they sit at offsets 195,840 – 259,072).
- The damage is periodic, in 16 KB cycles: 4 KB of sparse data followed by 12 KB of solid zeros.

That 16 KB cycle is the signature of **ext4 block allocation** — 4 × 4 KB blocks per
cluster group, with only the first block of each group written. This points to a
store/restore sequence that lost most cluster contents (unclean unmount, interrupted
copy, or restore to a filesystem with different block layout) rather than to any
encoding of the data.

Tests run to determine whether the damage was an invertible transform (recoverable) versus destruction (not recoverable):

| Hypothesis | Method | Result |
|---|---|---|
| Repeating XOR keystream | Known-plaintext attack using 13 byte-identical `git hook .sample` templates present in the archive (~25 KB plaintext) | **Failed** — XOR deltas show no period |
| Bit-rotation stream | Brute-forced all 7 left + 7 right rotations, scanned for `PK\x03\x04` / `quakon/src` | **Failed** — 0 hits |
| Bit-clearing (AND) mask | Checked every plaintext byte for bits that could not be set | **Failed** — 33.2% violations |
| Byte shift / offset drift | Cross-correlation at ±4 byte shifts | **Failed** — ≈0.5% match (chance level) |

**Conclusion:** the region is genuinely overwritten, not encoded. No transform will restore it. Any recovery effort against this archive is a dead end.

---

## 5. What *is* recoverable

The `target/` directory survived the deletion intact and is the real asset.

### 5.1 Binary and debug data

| Artifact | Size | Notes |
|---|---|---|
| `target/debug/quakon.exe` | 83,253,760 B | PE x86-64, **not stripped** |
| `target/debug/quakon.pdb` | 412,602,368 B | Full Rust debug symbols |
| `target/debug/incremental/quakon-*/**/*.o` | 256 files | Every one carries `.debug$S` + `.debug$T` (CodeView) |
| `target/flycheck0/stdout` | 403 KB | Cargo JSON build plan (peeked, not mined) |

### 5.2 Recovered API surface — 593 symbols

```
quakon::engine   264 symbols
quakon::views    240
quakon::theme    108
quakon::state     93
quakon::backend   83
quakon::chrome    59
quakon::forms     17
quakon::engine_adapter 8
quakon::main       3
quakon::discord    2
```

Full symbol list is reproducible with the command in §8; it includes every function name and most type names, including generics and trait impls.

### 5.3 Reconstructed module map

```
quakon::main              entry point, QuakonApp (impl eframe::epi::App)

quakon::app               QuakonApp — top-level app state

quakon::state             resolve_input, display_host, security_of, internal_page,
                          internal_title, percent_encode, timestamp_label,
                          spawn_backend_worker
                          types: DownloadEvent, BackendRequest,
                                 NavigationOutcome, ImageData

quakon::backend           trait NavigationBackend
                          (async worker protocol: BackendRequest →
                           Result<NavigationOutcome, String>)

quakon::engine_adapter    EngineAdapter : NavigationBackend
                          { navigate, submit }

quakon::engine            load_images, decode_image, decode_data_image, decode_svg,
                          fetch_image, internal_page, resolve_address,
                          resolve_link_target(s), resolve_form_targets,
                          script_source_is_safe
  engine::css             split_rules, split_rules_at_depth, strip_comments,
                          parse_declarations, parse_color, parse_length,
                          parse_box_shorthand, selector_matches,
                          selector_specificity, style_for_element
  engine::document        collect_body_text
  engine::render          build_page
  engine::javascript      boa_engine host + injected __quakon* DOM shim

quakon::views             home, web_page, history, downloads, settings, bookmarks,
                          draw_page, paint_scanner_background, empty_state,
                          card, tile, list_row, heading, format_bytes

quakon::chrome            browser chrome (tabs, toolbar, address bar)
quakon::forms             form handling
quakon::theme             visual theming (108 symbols)
quakon::discord           start, run (Discord Rich Presence integration)
```

### 5.4 Dependencies and versions (from build artifacts)

`boa_engine 0.22` (JS engine), `egui` / `eframe` (UI), `tokio`, `reqwest`,
`image`, `tiny-skia` (raster), `winit`, `regress` (CSS selector matching),
`html5ever` (HTML parsing), `scraper`, `url`, `serde`.

### 5.5 Embedded assets recoverable verbatim from the binary

These are string literals compiled into `quakon.exe` and can be extracted byte-for-byte:

- **Injected JS DOM shim** (~5.3 KB): the `__quakon*` globals — `__quakonMakeNode`,
  `__quakonSerialize`, `__quakonMark`, `__quakonMatches`, `__quakonEscape`,
  `__quakonListeners`, plus the mutation/batch machinery.
- **Internal page HTML**: `<!doctype html><html><head><title>ExoDuck</title>…`,
  `duck-internal://` and `duck://exoduck.duck` seed pages.
- **Search engine table**: DuckDuckGo, Google (`gbv=1`), Brave, Startpage URL templates.
- **Internal routes**: `quakon://history`, `quakon://downloads`,
  `quakon://settings`, `quakon://bookmarks`.
- **App strings / version**: `Quakon 0.5`, `Strg+T Tab`, German locale strings
  (`Stylesheet konnte nicht geladen werden`, `Zurücksetzend`).

> **Note:** the version string in the binary reads `Quakon 0.5`, while `flycheck`
> logs the crate as `v0.2.0`. Worth resolving when rebuilding `Cargo.toml`.

### 5.6 Test fixtures — **not** recoverable

The workspace's test files exist only as 0-byte placeholders, and all four live
**below** the archive's 753,714-byte corruption boundary, so extraction yields
0 bytes. Sizes are known from the central directory, which is useful if
re-authoring them, but the content is gone:

| File | Archive offset | Size (known, data lost) |
|---|---|---|
| `js-test.html` | 118,862 | 926 B |
| `quakon-tests/mdn-smoke-test/index.html` | 193,499 | 1,710 B |
| `quakon-tests/mdn-smoke-test/smoke.css` | 194,405 | 654 B |
| `quakon-tests/mdn-smoke-test/smoke.js` | 194,811 | 734 B |

`quakon-crash.log` (1,928 B) and `quakon-inspect.zip` (73,385 B) are likewise
listed with known sizes but their data sits inside the destroyed region.

These fixtures must be re-authored from scratch when rebuilding. The
`mdn-smoke-test` name indicates the intent — exercise MDN-style HTML/CSS/JS —
so they are cheap to rewrite, and §6 sequences that work.

---

## 6. Options

### Option A — Rebuild from the recovered blueprint *(recommended)*

Reconstruct each module from symbol signatures, the embedded strings, the recovered
dependency set, and the test fixtures. Module boundaries and public API stay faithful;
bodies are re-derived. Result: a working browser, not a byte-identical restoration.

Estimated shape of work, ordered by dependency:

1. `Cargo.toml` (`v0.5`, recovered deps) + `main.rs` skeleton.
2. `state` + `backend` — the typed worker protocol is already fully known.
3. `engine` core: `javascript` (shim extractable verbatim), `css`, `document`, `render`.
4. `views` + `chrome` + `theme` (largest surface: 240 + 59 + 108 symbols).
5. `forms`, `discord`, `engine_adapter` glue.

### Option B — Find a remote copy first *(cheapest if it exists)*

Check GitHub/GitLab, another machine, or cloud backup (OneDrive/Dropbox).
A 2-minute check beats days of reconstruction. **Do this before Option A.**

### Option C — Mine the PDB harder *(incremental)*

The 412 MB PDB and 256 `.o` files contain more than symbol names — type layouts,
enum discriminants, and line tables. With `llvm-pdbutil` / `llvm-dwarfdump` /
`cbindgen`-style extraction, additional struct field names and line-number
correlations could be recovered to strengthen Option A.

---

## 7. Recommended next step

1. **Verify no remote copy exists** (Option B). If one does, use it and stop.
2. If not, **rebuild via Option A**, starting with `Cargo.toml` + `state`/`backend`
   (their API is fully recovered and they unblock everything else).
3. Optionally run **Option C** extraction first to enrich the blueprint for `views`
   and `theme`, which are the least documented by symbols alone.

---

## 8. Appendix — reproduction commands

Corruption boundary / entry map of the good archive:

```bash
python3 - <<'PY'
import struct, os
fn = os.path.expanduser('~/Downloads/dead_quackon_source.zip')
size = os.path.getsize(fn); f = open(fn, 'rb')
f.seek(size - 1000); tail = f.read()
i = tail.rfind(b'PK\x05\x06')
_, _, _, _, n, cdsize, cdoff, _ = struct.unpack('<IHHHHIIH', tail[i:i+22])
f.seek(cdoff); cd = f.read(cdsize); p = 0
while p + 46 <= len(cd) and cd[p:p+4] == b'PK\x01\x02':
    v = struct.unpack('<IHHHHHHIIIHHHHHII', cd[p:p+46])
    nl, el, cl = v[10], v[11], v[12]
    name = cd[p+46:p+46+nl].decode('utf-8', 'replace')
    if name.startswith('quakon/src/') and name.endswith('.rs'):
        print(v[16], v[9], name)
    p += 46 + nl + el + cl
PY
```

Extract full API surface:

```bash
cd "$(dirname "$0")"
for f in target/debug/incremental/quakon-*/*/*.o; do
  nm -C --defined-only "$f" 2>/dev/null | grep -E ' quakon::'
done | sed 's/^[0-9a-f]* [A-Za-z] //' | sort -u
```

Extract embedded JS shim / HTML / routes:

```bash
strings -n 6 target/debug/quakon.exe \
  | grep -E '__quakon|duck-internal|quakon://|duck://|<title>' 
```

---

## 9. Status

- [x] Inventory of working tree, archives, and `target/`
- [x] Determined source loss is total (disk + git + archives)
- [x] Proved the corrupted archive is unrepairable (4 transform hypotheses ruled out)
- [x] Recovered module map, API surface, dependencies, embedded assets
- [ ] Confirm no remote copy exists *(owner action)*
- [ ] Rebuild `Cargo.toml` + `state`/`backend`
- [ ] Rebuild `engine` (javascript → css → document → render)
- [ ] Rebuild `views` / `chrome` / `theme`
- [ ] Restore test fixtures and get `mdn-smoke-test` passing

**Blocked on:** owner confirmation of whether a remote/backup copy exists.
