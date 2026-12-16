//! Start an application by its name in the Start menu's app list, which holds
//! both classic and Store apps. No paths or arguments are accepted.

use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, IEnumShellItems, IShellItem, SHCreateItemFromParsingName, SIGDN,
    SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

unsafe fn label(item: &IShellItem, kind: SIGDN) -> windows::core::Result<String> {
    unsafe {
        let raw = item.GetDisplayName(kind)?;
        let text = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0.cast_const().cast()));
        Ok(text)
    }
}

fn find(name: &str) -> windows::core::Result<Option<String>> {
    unsafe {
        let folder: IShellItem =
            SHCreateItemFromParsingName(w!("shell:AppsFolder"), None::<&IBindCtx>)?;
        let apps: IEnumShellItems = folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            apps.Next(&mut next, None)?;
            let Some(item) = next[0].take() else {
                return Ok(None);
            };
            if label(&item, SIGDN_NORMALDISPLAY)?.to_lowercase() == name {
                return Ok(Some(label(&item, SIGDN_PARENTRELATIVEPARSING)?));
            }
        }
    }
}

pub(crate) fn launch(name: &str) -> Result<(), String> {
    let id = find(&name.to_lowercase())
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("no installed app is named `{name}`"))?;
    let target = HSTRING::from(format!(r"shell:AppsFolder\{id}"));
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &target,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecute reports success as a value above 32.
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(format!("Windows could not start `{name}`"))
    }
}
