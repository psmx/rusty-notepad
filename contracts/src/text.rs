//! Strongly typed text offset units and Windows UI coordinate boundary types.
//! Mirrors `contracts/offsets_and_text.md` (v0.2.0).

use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Default hard upper bound for a single DirectWrite layout slice (16 KiB).
pub const MAX_LAYOUT_SLICE_BYTES: usize = 16_384;

macro_rules! define_u64_unit {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(
            Debug,
            Copy,
            Clone,
            Default,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            Serialize,
            Deserialize,
        )]
        pub struct $name(pub u64);
    };
}

macro_rules! define_u32_unit {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(
            Debug,
            Copy,
            Clone,
            Default,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            Serialize,
            Deserialize,
        )]
        pub struct $name(pub u32);
    };
}

define_u64_unit!(
    ByteOffset,
    "Canonical UTF-8 byte offset from start of document (`0..=byte_len`)."
);
define_u64_unit!(
    Utf16Offset,
    "Document-wide UTF-16 code-unit offset (for Windows UI Automation)."
);
define_u32_unit!(LineIndex, "0-based internal line index (`0..line_count`).");
define_u32_unit!(
    DisplayLineNumber,
    "1-based display line number (`line.0 + 1`)."
);
define_u32_unit!(
    LineUtf16Col,
    "0-based UTF-16 code-unit column relative to the START OF THE FULL LINE (never slice-relative)."
);
define_u32_unit!(DisplayColumn, "1-based display column for the status bar.");

impl LineIndex {
    #[inline]
    pub const fn to_display(self) -> DisplayLineNumber {
        DisplayLineNumber(self.0.saturating_add(1))
    }
}

impl DisplayLineNumber {
    #[inline]
    pub const fn to_index(self) -> Option<LineIndex> {
        match self.0.checked_sub(1) {
            Some(idx) => Some(LineIndex(idx)),
            None => None,
        }
    }
}

/// Primary coordinate exchanged between `notepad-core`, `notepad-ui` (DirectWrite), and `notepad-features`.
#[derive(
    Debug, Copy, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct LineUtf16Pos {
    pub line: LineIndex,
    pub col: LineUtf16Col,
}

/// Direction bias when snapping an interior UTF-16 surrogate or grapheme boundary.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MoveBias {
    Backward,
    Forward,
}

/// Per-line terminator kind.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LineEndingKind {
    None,
    Crlf,
    Lf,
    Cr,
}

impl LineEndingKind {
    #[inline]
    pub const fn as_bytes(self) -> &'static [u8] {
        match self {
            Self::None => b"",
            Self::Crlf => b"\r\n",
            Self::Lf => b"\n",
            Self::Cr => b"\r",
        }
    }

    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Crlf => "\r\n",
            Self::Lf => "\n",
            Self::Cr => "\r",
        }
    }
}

/// Single caret / selection range in canonical byte offsets.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Selection {
    pub anchor: ByteOffset,
    pub active: ByteOffset,
}

impl Selection {
    #[inline]
    pub const fn caret(pos: ByteOffset) -> Self {
        Self {
            anchor: pos,
            active: pos,
        }
    }

    #[inline]
    pub fn ordered_range(self) -> Range<ByteOffset> {
        if self.anchor <= self.active {
            self.anchor..self.active
        } else {
            self.active..self.anchor
        }
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.anchor == self.active
    }
}

/// Primary + optional secondary selections (always contains at least `primary`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionSet {
    pub primary: Selection,
}

impl Default for SelectionSet {
    fn default() -> Self {
        Self {
            primary: Selection::caret(ByteOffset(0)),
        }
    }
}

/// Bounded UTF-16 slice of a single line for DirectWrite rendering (protects against multi-MB single lines).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineViewportSlice {
    pub doc_id: crate::DocumentId,
    pub revision: crate::Revision,
    pub line: LineIndex,
    pub slice_byte_start: ByteOffset,
    pub slice_byte_end: ByteOffset,
    /// UTF-16 offset of `slice_byte_start` from the start of the full line.
    pub slice_utf16_start: u32,
    /// UTF-16 text of the slice without any line terminator.
    pub utf16_text: Vec<u16>,
    /// True if the line extends before `slice_byte_start` or after `slice_byte_end`.
    pub is_truncated_line: bool,
    pub line_ending: LineEndingKind,
}

/// The 17 Unicode bidirectional & control characters exposed in Windows Notepad's context menu.
/// Verified against `resources.pri` (`ContextMenuItemUnicodeControlISS` -> U+206A).
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnicodeControlChar {
    Lrm,  // U+200E Left-to-Right Mark
    Rlm,  // U+200F Right-to-Left Mark
    Zwj,  // U+200D Zero Width Joiner
    Zwnj, // U+200C Zero Width Non-Joiner
    Lre,  // U+202A Left-to-Right Embedding
    Rle,  // U+202B Right-to-Left Embedding
    Lro,  // U+202D Left-to-Right Override
    Rlo,  // U+202E Right-to-Left Override
    Pdf,  // U+202C Pop Directional Formatting
    Iss,  // U+206A Inhibit Symmetric Swapping
    Ass,  // U+206B Activate Symmetric Swapping
    Iafs, // U+206C Inhibit Arabic Form Shaping
    Aafs, // U+206D Activate Arabic Form Shaping
    Nads, // U+206E National Digit Shapes
    Nods, // U+206F Nominal Digit Shapes
    Rs,   // U+001E Record Separator
    Us,   // U+001F Unit Separator
}

impl UnicodeControlChar {
    #[inline]
    pub const fn as_char(self) -> char {
        match self {
            Self::Lrm => '\u{200E}',
            Self::Rlm => '\u{200F}',
            Self::Zwj => '\u{200D}',
            Self::Zwnj => '\u{200C}',
            Self::Lre => '\u{202A}',
            Self::Rle => '\u{202B}',
            Self::Lro => '\u{202D}',
            Self::Rlo => '\u{202E}',
            Self::Pdf => '\u{202C}',
            Self::Iss => '\u{206A}',
            Self::Ass => '\u{206B}',
            Self::Iafs => '\u{206C}',
            Self::Aafs => '\u{206D}',
            Self::Nads => '\u{206E}',
            Self::Nods => '\u{206F}',
            Self::Rs => '\u{001E}',
            Self::Us => '\u{001F}',
        }
    }
}
