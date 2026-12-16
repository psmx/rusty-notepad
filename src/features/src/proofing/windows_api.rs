use crate::{contracts::*, lines::*};
use windows::{
    Win32::{Foundation::RPC_E_CHANGED_MODE, Globalization::*, System::Com::*},
    core::{HSTRING, PWSTR},
};

fn native(e: windows::core::Error) -> EditorError {
    let mut error = err(ErrorKind::SpellCheckerUnavailable).with_os_error(e.code().0 as u32);
    if e.code().0 as u32 == 0x80070005 {
        error.i18n_key = "error.proofing.denied".into();
    }
    error
}

// No COM interface crosses a thread boundary. Only uninitialize an apartment
// that this scope successfully initialized, including an S_FALSE result.
struct Apartment(bool);
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
pub(super) struct Checker {
    inner: ISpellChecker,
    _apartment: Apartment,
}
impl Checker {
    pub(super) fn open(tag: &str) -> EditorResult<Self> {
        if tag.is_empty() || tag.contains('\0') {
            return Err(err(ErrorKind::SpellCheckerUnavailable));
        }
        // SAFETY: references are apartment-local, the guard outlives all interfaces.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if hr != RPC_E_CHANGED_MODE {
                hr.ok().map_err(native)?;
            }
            let guard = Apartment(hr.is_ok());
            let factory: ISpellCheckerFactory =
                CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(native)?;
            let lang = HSTRING::from(tag);
            if !factory.IsSupported(&lang).map_err(native)?.as_bool() {
                return Err(err(ErrorKind::SpellCheckerUnavailable));
            }
            let inner = factory.CreateSpellChecker(&lang).map_err(|e| {
                let mut error = native(e);
                error.detail = Some("CreateSpellChecker".into());
                error
            })?;
            Ok(Self {
                inner,
                _apartment: guard,
            })
        }
    }
    pub(super) fn suggest(&self, word: &str) -> EditorResult<Vec<String>> {
        let mut suggestions = Vec::new();
        // SAFETY: Next returns a CoTaskMem-owned, null-terminated UTF-16 string.
        unsafe {
            let words = self.inner.Suggest(&HSTRING::from(word)).map_err(native)?;
            while suggestions.len() < 32 {
                let mut out = [PWSTR::null()];
                let mut fetched = 0;
                words
                    .Next(&mut out, Some(&mut fetched))
                    .ok()
                    .map_err(native)?;
                if fetched == 0 || out[0].is_null() {
                    break;
                }
                let s = out[0].to_string();
                CoTaskMemFree(Some(out[0].0.cast()));
                if let Ok(s) = s {
                    suggestions.push(s)
                }
            }
        }
        Ok(suggestions)
    }
    pub(super) fn inspect(
        &self,
        text: &str,
        token: &CancellationToken,
    ) -> EditorResult<Vec<(u32, u32)>> {
        let mut ranges = Vec::new();
        let mut base = 0u32;
        // Embedded NUL terminates an LPCWSTR. Check the remaining runs separately.
        for run in text.split('\0') {
            poll(token)?;
            if !run.is_empty() {
                // SAFETY: the input lives through Check. Next initializes a managed
                // interface pointer on success, or returns S_FALSE at exhaustion.
                unsafe {
                    let input = HSTRING::from(run);
                    let errors = self.inner.Check(&input).map_err(native)?;
                    loop {
                        poll(token)?;
                        let mut item = None;
                        let hr = errors.Next(&mut item);
                        hr.ok().map_err(native)?;
                        let Some(item) = item else { break };
                        let start = item.StartIndex().map_err(native)?;
                        let length = item.Length().map_err(native)?;
                        if let Some(offset) = base.checked_add(start) {
                            ranges.push((offset, length))
                        }
                    }
                }
            }
            base += run.encode_utf16().count() as u32 + 1;
        }
        Ok(ranges)
    }
}
