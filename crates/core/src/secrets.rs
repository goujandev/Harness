//! Secrets live in Windows Credential Manager. Values are never logged.
use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
};
use windows::core::{HSTRING, PWSTR};

fn target(name: &str) -> HSTRING {
    HSTRING::from(format!("Harness/{name}"))
}

pub fn get(name: &str) -> Option<String> {
    let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(&target(name), CRED_TYPE_GENERIC, None, &mut cred).ok()?;
        let c = &*cred;
        let bytes = if c.CredentialBlobSize == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize)
        };
        let wide: Vec<u16> = bytes.as_chunks::<2>().0.iter().copied().map(u16::from_le_bytes).collect();
        CredFree(cred as *const _);
        String::from_utf16(&wide).ok().filter(|s| !s.is_empty())
    }
}

pub fn set(name: &str, value: &str) -> Result<(), String> {
    let (target, user) = (target(name), HSTRING::from("harness"));
    let mut blob: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_ptr() as *mut _),
        UserName: PWSTR(user.as_ptr() as *mut _),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&cred, 0) }.map_err(|e| format!("Could not save to Credential Manager: {}", e.message()))
}

pub fn delete(name: &str) {
    unsafe { let _ = CredDeleteW(&target(name), CRED_TYPE_GENERIC, None); }
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip() {
        let n = format!("test-{}", std::process::id());
        super::set(&n, "sécret").unwrap();
        assert_eq!(super::get(&n).as_deref(), Some("sécret"));
        super::delete(&n);
        assert_eq!(super::get(&n), None);
    }
}
