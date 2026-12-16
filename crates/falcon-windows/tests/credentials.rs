//! Writes and removes one throwaway entry in Windows Credential Manager.
use falcon_windows::credentials::{delete, load, save};

#[test]
fn a_saved_key_reads_back_and_can_be_removed() {
    let name = format!("FALCON_TEST_{}", std::process::id());
    save(&name, "not-a-real-key").unwrap();
    assert_eq!(load(&name).as_deref(), Some("not-a-real-key"));
    delete(&name).unwrap();
    assert_eq!(load(&name), None);
}
