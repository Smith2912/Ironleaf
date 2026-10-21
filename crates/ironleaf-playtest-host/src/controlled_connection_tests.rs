//! Private lower-driver fixtures. No service UUID, native registry qualification,
//! confirmed directory durability or real-client acceptance is manufactured.
use super::*;
use ironleaf_host::session_authority::{SessionAuthority, AuthorityError};
use std::{fs, sync::atomic::{AtomicU64, Ordering}, time::Duration};
static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
fn show(error: impl fmt::Debug)->String { format!("{error:?}") }
fn store()->Result<HostStore,String> {
    let base=std::env::temp_dir();
    for _ in 0..32 {
        let path=base.join(format!("ironleaf-controlled-{}-{}",std::process::id(),NEXT_ROOT.fetch_add(1,Ordering::Relaxed)));
        match fs::create_dir(&path) {
            Ok(())=>return HostStore::open(&path,ironleaf_storage::RecordLimits {
                maximum_bytes:1_048_576,maximum_entries:4096 }).map_err(show),
            Err(error) if error.kind()==std::io::ErrorKind::AlreadyExists=>{},
            Err(error)=>return Err(show(error)),
        }
    }
    Err("bounded fixture root allocation exhausted".into())
}
#[test]
fn resident_borrow_rejects_wrong_identity_and_freeze_without_extracting_owner()->Result<(),String> {
    let (owner,policy)=saved_stamp_tests::fixture()?;
    let profile=owner.policy();
    let mut resident=ResidentSurvivalSession::adopt_initial(store()?,owner,policy,Instant::now()+Duration::from_secs(20))
        .map_err(show)?;
    let before=SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?);
    assert!(matches!(resident.borrow_checked([0;16],profile),Err(AuthorityError::Identity)));
    {
        let authority=resident.borrow_checked([92;16],profile).map_err(show)?;
        authority.check_mutation().map_err(show)?;
        assert_eq!(SavedSourceStamp::observe(&authority.borrow_controlled_snapshot().map_err(show)?),before);
    }
    assert!(resident.parts.owner.is_some());
    assert_eq!(SavedSourceStamp::observe(&resident.shared_snapshot().map_err(show)?),before);
    resident.parts.frozen=true;
    assert!(matches!(resident.borrow_checked([92;16],profile),Err(AuthorityError::Frozen)));
    assert!(resident.parts.owner.is_some());
    Ok(())
}
