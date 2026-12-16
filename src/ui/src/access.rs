//! UIA reads immutable snapshots, never a reference into the UI thread's mutable state.
use crate::contracts::*;
use std::sync::{Arc, RwLock};
use windows::{
    Win32::{Foundation::*, System::Variant::VARIANT, UI::Accessibility::*},
    core::{
        BOOL, BSTR, Error, HRESULT, IUnknown, IUnknownImpl, Interface, PCWSTR, Result, implement,
    },
};
type Reader = Arc<dyn DocumentSnapshotReader>;
type Shared = Arc<RwLock<Option<Reader>>>;
#[implement(IRawElementProviderSimple, IValueProvider)]
struct EditorProvider {
    hwnd: isize,
    name: String,
    state: Shared,
}
impl IRawElementProviderSimple_Impl for EditorProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        if id == UIA_ValuePatternId {
            self.to_interface::<IValueProvider>().cast()
        } else {
            Err(Error::empty())
        }
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(if id == UIA_NamePropertyId {
            VARIANT::from(self.name.as_str())
        } else if id == UIA_ControlTypePropertyId {
            VARIANT::from(UIA_EditControlTypeId.0)
        } else if id == UIA_IsKeyboardFocusablePropertyId {
            VARIANT::from(true)
        } else {
            VARIANT::default()
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(HWND(self.hwnd as *mut _)) }
    }
}
impl IValueProvider_Impl for EditorProvider_Impl {
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(true.into())
    }
    fn SetValue(&self, _: &PCWSTR) -> Result<()> {
        Err(Error::from_hresult(E_ACCESSDENIED))
    }
    fn Value(&self) -> Result<BSTR> {
        let unavailable = || Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32));
        let doc = self
            .state
            .read()
            .map_err(|_| unavailable())?
            .clone()
            .ok_or_else(unavailable)?;
        if doc.byte_len() > 16 * 1024 * 1024 {
            return Err(Error::from_hresult(HRESULT(UIA_E_NOTSUPPORTED as i32)));
        }
        let mut text = String::new();
        doc.visit_utf8_chunks(ByteOffset(0)..ByteOffset(doc.byte_len()), &mut |s| {
            text.push_str(s);
            true
        })
        .map_err(|_| unavailable())?;
        Ok(BSTR::from(text.as_str()))
    }
}
pub struct Access {
    state: Shared,
    provider: IRawElementProviderSimple,
}
impl Access {
    pub fn new(h: HWND, name: String) -> Self {
        let state = Shared::default();
        let provider = EditorProvider {
            hwnd: h.0 as isize,
            name,
            state: state.clone(),
        }
        .into();
        Self { state, provider }
    }
    pub fn update(&self, s: impl DocumentSnapshotReader + 'static) {
        if let Ok(mut state) = self.state.write() {
            *state = Some(Arc::new(s));
        }
    }
    pub fn object(&self, h: HWND, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { UiaReturnRawElementProvider(h, w, l, &self.provider) }
    }
}
impl Drop for Access {
    fn drop(&mut self) {
        if let Ok(mut s) = self.state.write() {
            *s = None;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn value_from_snapshot() {
        let mut e = notepad_core::CoreEngine::new();
        let m = e.create_empty(TextEncoding::Utf8, LineEndingKind::Lf);
        let a = Access::new(HWND::default(), "Editor".into());
        let v: IValueProvider = a.provider.cast().unwrap();
        a.update(e.snapshot(m.id).unwrap());
        unsafe {
            assert!(v.Value().unwrap().is_empty());
            assert!(v.IsReadOnly().unwrap().as_bool());
        }
        drop(a);
        assert!(unsafe { v.Value() }.is_err())
    }
}
