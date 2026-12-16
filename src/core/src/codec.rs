use crate::{
    check,
    contracts::*,
    disk::{self, Fingerprint, io_error},
    err,
    rope::Rope,
};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek},
    path::Path,
    sync::Arc,
};

#[derive(Clone)]
pub(crate) struct Format {
    pub enc: TextEncoding,
    pub bom: bool,
    pub confidence: EncodingConfidence,
    // A malformed source is lossless only for its original state. Keep raw bytes for that case.
    pub malformed: Option<(ContentStateId, Arc<Vec<u8>>)>,
}
fn codec(enc: TextEncoding) -> EditorResult<&'static Encoding> {
    match enc {
        TextEncoding::Utf8 | TextEncoding::Utf8Bom => Ok(UTF_8),
        TextEncoding::Utf16Le => Ok(UTF_16LE),
        TextEncoding::Utf16Be => Ok(UTF_16BE),
        TextEncoding::CodePage(n @ (1250..=1258 | 874)) => {
            Encoding::for_label(format!("windows-{n}").as_bytes())
                .ok_or_else(|| err(ErrorKind::UnsupportedFeature))
        }
        _ => Err(err(ErrorKind::UnsupportedFeature)),
    }
}
fn signature(enc: TextEncoding) -> &'static [u8] {
    match enc {
        TextEncoding::Utf8Bom => b"\xef\xbb\xbf",
        TextEncoding::Utf16Le => b"\xff\xfe",
        TextEncoding::Utf16Be => b"\xfe\xff",
        _ => b"",
    }
}
impl Format {
    pub fn new(enc: TextEncoding) -> Self {
        Self {
            enc,
            bom: !signature(enc).is_empty(),
            confidence: EncodingConfidence::ManualOverride,
            malformed: None,
        }
    }
    fn detect(b: &[u8], manual: Option<TextEncoding>) -> (Self, usize) {
        use TextEncoding::*;
        let marked = [Utf8Bom, Utf16Le, Utf16Be]
            .into_iter()
            .find(|&enc| b.starts_with(signature(enc)));
        let guessed = if b.len() >= 4 && b.len().is_multiple_of(2) {
            let mut zero = [0usize; 2];
            for (i, &c) in b.iter().enumerate() {
                if c == 0 {
                    zero[i % 2] += 1
                }
            }
            if zero[1] > b.len() / 4 && zero[0] == 0 {
                Some(Utf16Le)
            } else if zero[0] > b.len() / 4 && zero[1] == 0 {
                Some(Utf16Be)
            } else {
                None
            }
        } else {
            None
        };
        let enc = manual.or(marked).or(guessed).unwrap_or(Utf8);
        let confidence = if manual.is_some() {
            EncodingConfidence::ManualOverride
        } else if marked.is_some() {
            EncodingConfidence::ExactBom
        } else if guessed.is_some() {
            EncodingConfidence::Detected
        } else {
            EncodingConfidence::ValidUtf8
        };
        let skip = if marked == Some(enc) || (marked == Some(Utf8Bom) && enc == Utf8) {
            signature(marked.unwrap_or(enc)).len()
        } else {
            0
        };
        let enc = if skip > 0 && enc == Utf8 {
            Utf8Bom
        } else {
            enc
        };
        (
            Self {
                enc,
                bom: skip > 0,
                confidence,
                malformed: None,
            },
            skip,
        )
    }
}
pub(crate) struct Loaded {
    pub root: Rope,
    pub format: Format,
    pub stamp: Fingerprint,
    pub readonly: bool,
}
pub(crate) type Report<'a> = dyn FnMut(u64, u64, Option<Rope>) + 'a;

pub(crate) fn load(
    path: &Path,
    manual: Option<TextEncoding>,
    state: ContentStateId,
    cancel: &CancellationToken,
    progress: &mut Report<'_>,
) -> EditorResult<Loaded> {
    check(cancel)?;
    let mut file = File::open(path).map_err(io_error)?;
    let meta = file.metadata().map_err(io_error)?;
    let mut buf = vec![0; 65536];
    let mut fallback = false;
    let mut reported = 0;
    let mut preview = false;
    'decode: loop {
        if fallback {
            file.rewind().map_err(io_error)?;
        }
        let mut n = file.read(&mut buf).map_err(io_error)?;
        // A network read can split even the signature.
        while n < 3 && n < meta.len() as usize {
            let extra = file.read(&mut buf[n..]).map_err(io_error)?;
            if extra == 0 {
                break;
            }
            n += extra;
        }
        let (mut format, mut skip) = Format::detect(&buf[..n], manual);
        if fallback {
            format = Format::new(TextEncoding::CodePage(1256));
            format.confidence = EncodingConfidence::Ambiguous;
            skip = 0;
        }
        let mut decoder = codec(format.enc)?.new_decoder_without_bom_handling();
        let mut root = Rope::default();
        let mut hash = Sha256::new();
        let mut done = 0;
        let mut bad = false;
        let mut text = String::with_capacity(3 * buf.len() + 32);
        loop {
            check(cancel)?;
            hash.update(&buf[..n]);
            done += n as u64;
            text.clear();
            let (result, read, invalid) =
                decoder.decode_to_string(&buf[skip..n], &mut text, n == 0);
            if result != encoding_rs::CoderResult::InputEmpty || read != n - skip {
                return Err(err(ErrorKind::EncodingAmbiguous));
            }
            if invalid && manual.is_none() && format.confidence == EncodingConfidence::ValidUtf8 {
                fallback = true;
                continue 'decode;
            }
            bad |= invalid;
            root = root.join(Rope::from_str(&text));
            let first = !preview && (root.len() > 0 || n == 0);
            if first || done > reported {
                reported = reported.max(done);
                progress(reported, meta.len(), first.then(|| root.clone()));
            }
            preview |= first;
            if n == 0 {
                break;
            }
            skip = 0;
            n = file.read(&mut buf).map_err(io_error)?;
        }
        check(cancel)?;
        let stamp = Fingerprint::from(&meta, hash);
        if bad {
            let mut raw = Vec::new();
            file.rewind().map_err(io_error)?;
            let mut h = Sha256::new();
            loop {
                check(cancel)?;
                let n = file.read(&mut buf).map_err(io_error)?;
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                h.update(&buf[..n]);
            }
            if Fingerprint::from(&meta, h) != stamp {
                return Err(err(ErrorKind::ExternalConflict));
            }
            format.malformed = Some((state, Arc::new(raw)));
            format.confidence = EncodingConfidence::Ambiguous;
        }
        let after = file.metadata().map_err(io_error)?;
        if done != meta.len()
            || after.len() != done
            || after.modified().ok() != meta.modified().ok()
        {
            return Err(err(ErrorKind::ExternalConflict));
        }
        if root.stats().breaks() >= u32::MAX as usize {
            return Err(err(ErrorKind::UnsupportedFeature));
        }
        return Ok(Loaded {
            root,
            stamp,
            format,
            readonly: meta.permissions().readonly(),
        });
    }
}

fn encode(enc: TextEncoding, s: &str, buf: &mut Vec<u8>) -> EditorResult<()> {
    buf.clear();
    match enc {
        TextEncoding::Utf8 | TextEncoding::Utf8Bom => buf.extend_from_slice(s.as_bytes()),
        TextEncoding::Utf16Le | TextEncoding::Utf16Be => {
            for u in s.encode_utf16() {
                buf.extend_from_slice(&if enc == TextEncoding::Utf16Le {
                    u.to_le_bytes()
                } else {
                    u.to_be_bytes()
                })
            }
        }
        TextEncoding::CodePage(_) => {
            let (bytes, _, bad) = codec(enc)?.encode(s);
            if bad {
                return Err(err(ErrorKind::LossyEncodingBlocked));
            }
            buf.extend_from_slice(&bytes)
        }
    }
    Ok(())
}

pub(crate) struct Prepared {
    pub root: Rope,
    pub format: Format,
    pub changed: bool,
    pub loss: LossyEncodingReport,
}
pub(crate) fn prepare(
    root: &Rope,
    state: ContentStateId,
    source: &Format,
    opts: &SaveOptions,
    cancel: &CancellationToken,
) -> EditorResult<Prepared> {
    check(cancel)?;
    let enc = opts.target_encoding.unwrap_or(source.enc);
    let page = codec(enc)?;
    let eol = opts
        .target_line_ending
        .filter(|e| *e != LineEndingKind::None);
    let mut format = if enc == source.enc {
        source.clone()
    } else {
        Format::new(enc)
    };
    let mut loss = LossyEncodingReport {
        target_encoding: enc,
        unrepresentable_count: 0,
        first_samples: vec![],
    };
    if let Some((original, _)) = &source.malformed {
        if *original == state && enc == source.enc && eol.is_none() {
            return Ok(Prepared {
                root: root.clone(),
                format,
                changed: false,
                loss,
            });
        }
        loss.unrepresentable_count = 1;
        loss.first_samples.push('\u{fffd}');
        format.malformed = None;
    }
    if eol.is_none() && !matches!(enc, TextEncoding::CodePage(_)) {
        return Ok(Prepared {
            root: root.clone(),
            format,
            changed: false,
            loss,
        });
    }
    let mut out = Rope::default();
    let mut changed = false;
    let mut cr = false;
    let mut text = String::new();
    root.visit(0..root.len(), &mut |s| {
        if cancel.is_cancelled() {
            return false;
        }
        text.clear();
        let narrow = matches!(enc, TextEncoding::CodePage(_)) && page.encode(s).2;
        if !narrow && eol.is_none() {
            return true;
        }
        for c in s.chars() {
            if let Some(kind) = eol {
                let prev = cr;
                cr = c == '\r';
                if c == '\n' && prev {
                    continue;
                }
                if matches!(c, '\r' | '\n') {
                    text.push_str(kind.as_str());
                    continue;
                }
            }
            if narrow && page.encode(c.encode_utf8(&mut [0; 4])).2 {
                loss.unrepresentable_count += 1;
                if loss.first_samples.len() < 8 {
                    loss.first_samples.push(c)
                }
                text.push('?')
            } else {
                text.push(c)
            }
        }
        changed |= text != s;
        if eol.is_some() {
            out = std::mem::take(&mut out).join(Rope::from_str(&text))
        }
        true
    });
    check(cancel)?;
    if eol.is_none() && changed {
        // Materialize a converted root only on actual conversion loss.
        root.visit(0..root.len(), &mut |s| {
            if cancel.is_cancelled() {
                return false;
            }
            text.clear();
            for c in s.chars() {
                text.push(if page.encode(c.encode_utf8(&mut [0; 4])).2 {
                    '?'
                } else {
                    c
                })
            }
            out = std::mem::take(&mut out).join(Rope::from_str(&text));
            true
        });
        check(cancel)?;
    }
    Ok(Prepared {
        root: if changed { out } else { root.clone() },
        format,
        changed,
        loss,
    })
}
impl Prepared {
    pub fn write(
        &self,
        out: &mut disk::Writer,
        cancel: &CancellationToken,
        progress: &mut Report<'_>,
    ) -> EditorResult<()> {
        if let Some((_, raw)) = &self.format.malformed {
            for part in raw.chunks(65536) {
                check(cancel)?;
                out.put(part)?;
                progress(out.count, raw.len() as u64, None);
            }
            return Ok(());
        }
        if self.format.bom {
            out.put(signature(self.format.enc))?
        }
        let mut buf = Vec::new();
        let mut result = Ok(());
        let mut done = 0;
        let mut last = 0;
        self.root.visit(0..self.root.len(), &mut |s| {
            result = check(cancel)
                .and_then(|_| encode(self.format.enc, s, &mut buf))
                .and_then(|_| out.put(&buf));
            done += s.len();
            if done - last >= 65536 || done == self.root.len() {
                progress(done as u64, self.root.len() as u64, None);
                last = done;
            }
            result.is_ok()
        });
        result
    }
}
