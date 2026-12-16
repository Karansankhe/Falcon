//! UI Automation. Reads names, roles and rectangles. Control values are never
//! requested, so passwords and field contents do not pass through here.

use falcon_protocol::{Element, Rect};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::{
    AutomationElementMode_None, CUIAutomation, IUIAutomation, IUIAutomationElement,
    TreeScope_Descendants, UIA_BoundingRectanglePropertyId, UIA_IsEnabledPropertyId,
    UIA_IsPasswordPropertyId, UIA_LocalizedControlTypePropertyId, UIA_NamePropertyId,
};

pub(crate) struct Uia(IUIAutomation);

impl Uia {
    pub(crate) fn new() -> windows::core::Result<Self> {
        unsafe {
            // Already initialised on this thread is fine; creation reports real failures.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            Ok(Uia(CoCreateInstance(
                &CUIAutomation,
                None,
                CLSCTX_INPROC_SERVER,
            )?))
        }
    }

    pub(crate) fn at(&self, x: i32, y: i32) -> Option<Element> {
        let element = unsafe { self.0.ElementFromPoint(POINT { x, y }) }.ok()?;
        read(&element)
    }

    /// The focused control, only if it belongs to `pid`.
    pub(crate) fn focused(&self, pid: u32) -> Option<Element> {
        let element = unsafe { self.0.GetFocusedElement() }.ok()?;
        let owner = unsafe { element.CurrentProcessId() }.ok()?;
        (owner as u32 == pid).then(|| read(&element))?
    }

    pub(crate) fn tree(&self, window: HWND, limit: usize) -> windows::core::Result<Vec<Element>> {
        unsafe {
            let root = self.0.ElementFromHandle(window)?;
            // Fetch every property with the search, in one cross-process call.
            // Reading them one by one took most of an agent turn.
            let cache = self.0.CreateCacheRequest()?;
            for property in [
                UIA_BoundingRectanglePropertyId,
                UIA_LocalizedControlTypePropertyId,
                UIA_NamePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_IsEnabledPropertyId,
            ] {
                cache.AddProperty(property)?;
            }
            cache.SetAutomationElementMode(AutomationElementMode_None)?;
            let all = root.FindAllBuildCache(
                TreeScope_Descendants,
                &self.0.CreateTrueCondition()?,
                &cache,
            )?;
            let mut out = Vec::new();
            for i in 0..all.Length()? {
                if out.len() == limit {
                    break;
                }
                if let Some(element) = cached(&all.GetElement(i)?)
                    && element.bounds.is_some()
                {
                    out.push(element);
                }
            }
            Ok(out)
        }
    }
}

/// None when any property cannot be read, so the policy treats it as unknown.
fn read(element: &IUIAutomationElement) -> Option<Element> {
    unsafe {
        let r = element.CurrentBoundingRectangle().ok()?;
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        Some(Element {
            role: element.CurrentLocalizedControlType().ok()?.to_string(),
            name: element.CurrentName().ok()?.to_string(),
            bounds: (width > 0 && height > 0).then_some(Rect {
                x: r.left,
                y: r.top,
                width,
                height,
            }),
            password: element.CurrentIsPassword().ok()?.as_bool(),
            enabled: element.CurrentIsEnabled().ok()?.as_bool(),
        })
    }
}

/// `read`, from the properties fetched with the search.
fn cached(element: &IUIAutomationElement) -> Option<Element> {
    unsafe {
        let r = element.CachedBoundingRectangle().ok()?;
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        Some(Element {
            role: element.CachedLocalizedControlType().ok()?.to_string(),
            name: element.CachedName().ok()?.to_string(),
            bounds: (width > 0 && height > 0).then_some(Rect {
                x: r.left,
                y: r.top,
                width,
                height,
            }),
            password: element.CachedIsPassword().ok()?.as_bool(),
            enabled: element.CachedIsEnabled().ok()?.as_bool(),
        })
    }
}
