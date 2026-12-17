Third-Party Dependencies License Audit (N-03 / ADR-006 — Verified 2026-12-16)
===============================================================================
Verified directly against Cargo.lock, release/installer/Cargo.lock, and local
crate manifests (53 external entries; 0 copyleft crates linked into win64):

- aho-corasick 1.1.5, memchr 2.8.4: Unlicense OR MIT
- encoding_rs 0.8.44: (Apache-2.0 OR MIT) AND BSD-3-Clause
- unicode-ident 1.0.27: (MIT OR Apache-2.0) AND Unicode-3.0
- generic-array 0.14.7, zmij 1.0.23: MIT
- windows 0.62.2, windows-core 0.62.2, windows-collections 0.3.2,
  windows-future 0.3.2, windows-implement 0.60.2, windows-interface 0.59.3,
  windows-link 0.2.1, windows-numerics 0.3.1, windows-result 0.4.1,
  windows-strings 0.5.1, windows-sys 0.61.2, windows-threading 0.2.1:
  MIT OR Apache-2.0
- regex 1.13.2, regex-automata 0.4.19, regex-syntax 0.8.12: MIT OR Apache-2.0
- serde 1.0.230, serde_core 1.0.230, serde_derive 1.0.230, serde_json 1.0.157:
  MIT OR Apache-2.0
- sha2 0.10.9, digest 0.10.7, block-buffer 0.10.4, crypto-common 0.1.7,
  cpufeatures 0.2.17, typenum 1.20.1, core_detect 1.0.0: MIT OR Apache-2.0
- tempfile 3.27.0, fastrand 2.5.0, getrandom 0.4.4, once_cell 1.21.4:
  MIT OR Apache-2.0
- unicode-segmentation 1.13.3, simdutf8 0.1.5, multiversion_no_op 1.0.0:
  MIT OR Apache-2.0
- bitflags 2.13.2, cfg-if 1.0.5, itoa 1.0.19, scopeguard 1.2.0,
  proc-macro2 1.0.107, quote 1.0.47, syn 2.0.119/3.0.10, version_check 0.9.5,
  rustversion 1.0.23: MIT OR Apache-2.0

Non-Windows target-gated lockfile entries (NOT compiled or linked on win64):
- errno 0.3.15, libc 0.2.191 (MIT OR Apache-2.0),
  linux-raw-sys 0.12.1, rustix 1.1.6 (Apache-2.0 WITH LLVM-exception OR MIT),
  r-efi 7.2.0 (UEFI target only; unused on x86_64-pc-windows-gnu).
