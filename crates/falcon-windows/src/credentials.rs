//! API keys in Windows Credential Manager, encrypted for this user account.

use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
    CredWriteW,
};
use windows::core::{HSTRING, PWSTR};

fn target(name: &str) -> HSTRING {
    HSTRING::from(format!("FALCON/{name}"))
}

pub fn save(name: &str, secret: &str) -> Result<(), String> {
    let target = target(name);
    let mut blob = secret.as_bytes().to_vec();
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_ptr().cast_mut()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&credential, 0) }.map_err(|e| e.to_string())
}

pub fn load(name: &str) -> Option<String> {
    let mut found = std::ptr::null_mut();
    unsafe {
        CredReadW(&target(name), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let c = &*found;
        let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
        let secret = String::from_utf8(bytes.to_vec()).ok();
        CredFree(found.cast_const().cast());
        secret
    }
}

pub fn delete(name: &str) -> Result<(), String> {
    unsafe { CredDeleteW(&target(name), CRED_TYPE_GENERIC, None) }.map_err(|e| e.to_string())
}
