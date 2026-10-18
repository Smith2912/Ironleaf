use ironleaf_java::play_player_input::{PlayerInputError, discard_notification};

#[test]
fn all_seven_flag_combinations_are_bounded_advisory_notifications() {
    for flags in 0_u8..=127 {
        assert_eq!(discard_notification(&[flags]), Ok(()));
    }
}

#[test]
fn missing_extra_and_reserved_flag_bytes_are_refused() {
    assert_eq!(
        discard_notification(&[]),
        Err(PlayerInputError::PayloadLength)
    );
    for flags in 128_u8..=255 {
        assert_eq!(
            discard_notification(&[flags]),
            Err(PlayerInputError::ReservedBit)
        );
    }
    for size in [2, 3, 4095, 4096] {
        assert_eq!(
            discard_notification(&vec![0; size]),
            Err(PlayerInputError::PayloadLength)
        );
    }
}
