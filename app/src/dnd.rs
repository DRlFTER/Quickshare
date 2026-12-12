//! Files dragged in from Explorer. winit's own handler doesn't say where on the
//! window they landed, and that decides which device they go to.

use std::rc::Rc;

use windows::core::{implement, Ref};
use windows::Win32::Foundation::{HWND, POINT, POINTL};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{
    IDataObject, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop, CF_HDROP,
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

/// What happens as files are dragged over the window
pub struct Handlers {
    pub scale: Box<dyn Fn() -> f32>,
    /// Window coordinates, in logical pixels
    pub over: Box<dyn Fn(f32, f32)>,
    pub leave: Box<dyn Fn()>,
    pub drop: Box<dyn Fn(Vec<String>)>,
}

#[implement(IDropTarget)]
struct Target {
    hwnd: HWND,
    handlers: Rc<Handlers>,
}

impl Target {
    fn locate(&self, pt: &POINTL) {
        let mut at = POINT { x: pt.x, y: pt.y };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut at);
        }
        let scale = (self.handlers.scale)().max(0.5);
        (self.handlers.over)(at.x as f32 / scale, at.y as f32 / scale);
    }
}

fn format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn has_files(data: &IDataObject) -> bool {
    // S_OK only: S_FALSE also counts as success but means "not available"
    unsafe { data.QueryGetData(&format()).0 == 0 }
}

fn files(data: &IDataObject) -> Vec<String> {
    unsafe {
        let mut medium = match data.GetData(&format()) {
            Ok(medium) => medium,
            Err(e) => {
                log::warn!("Couldn't read the dropped files: {e}");
                return Vec::new();
            }
        };
        let paths = paths_from_hdrop(HDROP(medium.u.hGlobal.0));
        ReleaseStgMedium(&mut medium as *mut STGMEDIUM);
        paths
    }
}

fn paths_from_hdrop(drop: HDROP) -> Vec<String> {
    let mut paths = Vec::new();
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, None);
        for i in 0..count {
            let length = DragQueryFileW(drop, i, None) as usize;
            let mut buffer = vec![0u16; length + 1];
            let written = DragQueryFileW(drop, i, Some(&mut buffer)) as usize;
            paths.push(String::from_utf16_lossy(&buffer[..written]));
        }
    }
    paths
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        pdataobj: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let wanted = pdataobj.as_ref().is_some_and(has_files);
        unsafe {
            *pdweffect = if wanted { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
        if wanted {
            self.locate(pt);
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        unsafe {
            *pdweffect = DROPEFFECT_COPY;
        }
        self.locate(pt);
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        (self.handlers.leave)();
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        unsafe {
            *pdweffect = DROPEFFECT_COPY;
        }
        self.locate(pt);
        let paths = pdataobj.as_ref().map(files).unwrap_or_default();
        (self.handlers.drop)(paths);
        Ok(())
    }
}

/// Accepting files on a window, for as long as this lives.
pub struct Registration {
    hwnd: HWND,
}

impl Registration {
    pub fn new(hwnd: HWND, handlers: Handlers) -> windows::core::Result<Self> {
        let target: IDropTarget = Target {
            hwnd,
            handlers: Rc::new(handlers),
        }
        .into();
        unsafe { RegisterDragDrop(hwnd, &target)? };
        Ok(Self { hwnd })
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
        }
    }
}
