//! Synthetic structural receipt tests; no authenticated or native session.
use super::*;

#[test]
fn identity_binds_each_model_epoch_and_segment() {
    let base = LoadingTransferIdentity::new(1, 2, 3, 4);
    for other in [
        LoadingTransferIdentity::new(9, 2, 3, 4),
        LoadingTransferIdentity::new(1, 9, 3, 4),
        LoadingTransferIdentity::new(1, 2, 9, 4),
        LoadingTransferIdentity::new(1, 2, 3, 9),
    ] {
        assert_ne!(base, other);
    }
    let mut receipt = LoadingModelReceipt::committed(base, vec![vec![1, 2]]);
    assert_eq!(receipt.identity(), base);
    assert_eq!(receipt.frames(), &[vec![1, 2]]);
    assert_eq!(receipt.take_frames(), vec![vec![1, 2]]);
    assert!(receipt.take_frames().is_empty());
}
