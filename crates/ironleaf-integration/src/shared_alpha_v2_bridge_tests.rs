// Source-only fixture: an existing v1 bundle must never claim v2 provenance.
#[test]
fn v1_owner_does_not_invent_v2_provenance() -> Result<(), String> {
    let root = temp_root()?;
    let bundle = checkpoint_fixture(&root)?;
    let owner = SharedAlphaOwner::resume(bundle).map_err(|_| "resume failed".to_owned())?;
    assert!(owner.retained_v2_record().is_none());
    drop(owner);
    remove_fixture(&root)
}
