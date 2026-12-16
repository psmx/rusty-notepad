use proto_editor::*;
use unicode_segmentation::UnicodeSegmentation;
#[test]
fn all_boundaries() {
    let s = "عَمّان 👨‍👩‍👧‍👦\r\n🇯🇴\r👩🏽‍💻\ne\u{301} हिन्दी שָׁ\n";
    let doc = DocumentSnapshot::new(s.into());
    assert_eq!(doc.line_count(), 5);
    let boundaries: Vec<_> = s
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .chain([s.len()])
        .collect();
    for i in 0..=s.len() {
        let b = ByteOffset(i as u64);
        let left = boundaries.iter().rfind(|&&p| p <= i).unwrap();
        let right = boundaries.iter().find(|&&p| p >= i).unwrap();
        assert_eq!(
            doc.clamp_to_valid_caret(b, MoveBias::Backward).0,
            *left as u64
        );
        assert_eq!(
            doc.clamp_to_valid_caret(b, MoveBias::Forward).0,
            *right as u64
        );
        if !s.is_char_boundary(i) {
            assert!(doc.byte_to_line_utf16(b).is_none());
            continue;
        }
        let u = Utf16Offset(s[..i].encode_utf16().count() as u64);
        assert_eq!(doc.byte_to_utf16_doc_offset(b), Some(u));
        assert_eq!(doc.utf16_doc_offset_to_byte(u), Some(b));
        let p = doc.byte_to_line_utf16(b);
        if s[..i].ends_with('\r') && s[i..].starts_with('\n') {
            assert_eq!(p, None);
            continue;
        }
        assert_eq!(doc.line_utf16_to_byte(p.unwrap()), Some(b));
        for budget in 0..32 {
            if let Some(v) = doc.line_viewport_slice(p.unwrap().line, p.unwrap().col.0, budget) {
                let (a, z) = (v.slice_byte_start.0 as usize, v.slice_byte_end.0 as usize);
                assert_eq!(a, *left);
                assert!(boundaries.contains(&z) && z - a <= budget);
                assert_eq!(String::from_utf16(&v.utf16_text).unwrap(), s[a..z]);
                assert!(!s[a..z].contains(['\r', '\n']));
            }
        }
    }
}
#[test]
fn surrogate_and_limits() {
    let d = DocumentSnapshot::new("😀\r\nx".into());
    let p = LineUtf16Pos {
        line: LineIndex(0),
        col: LineUtf16Col(1),
    };
    assert_eq!(d.line_utf16_to_byte(p), Some(ByteOffset(0)));
    assert_eq!(
        d.line_utf16_to_byte_biased(p, MoveBias::Forward),
        Some(ByteOffset(4))
    );
    assert!(d.line_viewport_slice(LineIndex(0), 0, 3).is_none());
    assert!(d.line_viewport_slice(LineIndex(2), 0, 10).is_none());
    assert!(d.byte_to_line_utf16(ByteOffset(u64::MAX)).is_none());
    assert_eq!(DocumentSnapshot::new(String::new()).line_count(), 1);
}
#[test]
fn giant_line_checkpoints() {
    let s = "abc👩‍💻سَ".repeat(30000);
    let d = DocumentSnapshot::new(s.clone());
    for (i, _) in s.char_indices().step_by(131) {
        let b = ByteOffset(i as u64);
        let p = d.byte_to_line_utf16(b).unwrap();
        assert_eq!(d.line_utf16_to_byte(p), Some(b));
        let v = d.line_viewport_slice(p.line, p.col.0, usize::MAX).unwrap();
        assert!(v.slice_byte_end.0 - v.slice_byte_start.0 <= 16384);
        assert_eq!(
            d.byte_to_line_utf16(v.slice_byte_start).unwrap().col.0,
            v.slice_utf16_start
        );
    }
}

#[test]
fn zero_budget_rejects_empty_and_nonempty_lines() {
    let d = DocumentSnapshot::new("x\n".into());
    for line in [LineIndex(0), LineIndex(1)] {
        assert!(d.line_viewport_slice(line, 0, 0).is_none());
        assert!(d.line_viewport_slice(line, 0, 1).is_some());
    }
}
