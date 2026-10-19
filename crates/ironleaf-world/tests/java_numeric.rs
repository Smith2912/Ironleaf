//! Exact public-spec arithmetic vectors; no Java/game/helper output fixtures.
use ironleaf_world::java_numeric::{
    JavaRandom48, NumericError, RandomDraw, RandomError, floor_div, floor_mod,
};
const A: i64 = 25_214_903_917;
const MASK: u64 = 281_474_976_710_655;

#[test]
fn seed_xor_and_negative_mask_are_exact_48_bit_values() {
    assert_eq!(JavaRandom48::new(A).state(), 0);
    assert_eq!(JavaRandom48::new(A ^ 1).state(), 1);
    assert_eq!(JavaRandom48::new(!A).state(), MASK);
    assert_eq!(JavaRandom48::new(-1).state(), 281_449_761_806_738);
    assert_eq!(JavaRandom48::new(A + (1i64 << 48)).state(), 0);
}

#[test]
fn literal_lcg_states_and_high_bits_follow_spec_arithmetic() -> Result<(), RandomError> {
    // Initial0 ->11 ->11*A+11=277363943098; /65536=4232237 rem59066.
    let mut random = JavaRandom48::new(A);
    assert_eq!(random.next_bits(32)?, 0);
    assert_eq!(random.state(), 11);
    assert_eq!(random.next_bits(32)?, 4_232_237);
    assert_eq!(random.state(), 277_363_943_098);
    // Initial1 ->A+11=25214903928; /131072=192374 rem59000.
    let mut one = JavaRandom48::new(A ^ 1);
    assert_eq!(one.next_bits(31)?, 192_374);
    assert_eq!(one.state(), 25_214_903_928);
    // A*A+11=635791379543541942900 = 2258784*2^48+205749139540596.
    // /65536=3139482720 rem2676, not a captured Java output.
    let mut zero_seed = JavaRandom48::new(0);
    assert_eq!(zero_seed.next_bits(32)?, 3_139_482_720);
    assert_eq!(zero_seed.state(), 205_749_139_540_596);
    Ok(())
}

#[test]
fn bits_bounds_and_next_long_two_draw_composition_are_explicit() -> Result<(), RandomError> {
    let mut random = JavaRandom48::new(A);
    let before = random.state();
    for bits in [0, 33, 255] {
        assert_eq!(random.next_bits(bits), Err(RandomError::InvalidBits));
        assert_eq!(random.state(), before);
    }
    assert_eq!(random.next_bits(1)?, 0);
    assert_eq!(random.state(), 11);
    let mut long = JavaRandom48::new(A);
    assert_eq!(long.next_long(), 4_232_237);
    assert_eq!(long.state(), 277_363_943_098);
    // Hand base65536 multiplication: state1 limbs[2676,46176,47904],
    // A limbs[58989,57068,5]. Product+11 low limbs are[43887,20792,54489].
    // Thus state2=234029835660143 and high32=3571011896=-723955400 signed.
    let mut words = JavaRandom48::new(0);
    assert_eq!(words.next_bits(32)?, 3_139_482_720);
    assert_eq!(words.next_bits(32)?, 3_571_011_896);
    assert_eq!(words.state(), 234_029_835_660_143);
    let mut signed_low = JavaRandom48::new(0);
    let result = signed_low.next_long();
    assert_eq!(result, (-1_155_484_576_i64 << 32) - 723_955_400);
    // Unsigned low-word composition would be larger by exactly2^32.
    assert_eq!(
        ((-1_155_484_576_i64 << 32) + 3_571_011_896) - result,
        1_i64 << 32
    );
    assert_eq!(signed_low.state(), 234_029_835_660_143);
    Ok(())
}

#[test]
fn bounded_draws_use_power_and_remainder_domains_without_state_loss_on_error()
-> Result<(), RandomError> {
    let mut power = JavaRandom48::new(A ^ 1);
    assert_eq!(power.next_int(16, 1)?, RandomDraw { value: 0, draws: 1 });
    assert_eq!(power.state(), 25_214_903_928);
    let mut remainder = JavaRandom48::new(A ^ 1);
    assert_eq!(remainder.next_int(3, 1)?, RandomDraw { value: 2, draws: 1 });
    assert_eq!(remainder.state(), 25_214_903_928);
    let mut one = JavaRandom48::new(A);
    assert_eq!(one.next_int(1, 1)?, RandomDraw { value: 0, draws: 1 });
    for bound in [0, -1, i32::MIN] {
        let before = remainder.state();
        assert_eq!(
            remainder.next_int(bound, 10),
            Err(RandomError::InvalidBound)
        );
        assert_eq!(remainder.state(), before);
    }
    let before = remainder.state();
    assert_eq!(remainder.next_int(3, 0), Err(RandomError::DrawLimit));
    assert_eq!(remainder.state(), before);
    // InitialMASK ->2^48-A+11=281449761806750 ->next31=2147291273.
    // Bound1073741825 cutoff1073741825 rejects this last incomplete group.
    let mut rejected = JavaRandom48::new(!A);
    assert_eq!(
        rejected.next_int(1_073_741_825, 1),
        Err(RandomError::DrawLimit)
    );
    assert_eq!(rejected.state(), MASK);
    Ok(())
}

#[test]
fn floor_division_remainder_match_signed_extremes_and_zero_policy() -> Result<(), NumericError> {
    for (x, y, quotient, remainder) in [
        (5, 2, 2, 1),
        (-5, 2, -3, 1),
        (5, -2, -3, -1),
        (-5, -2, 2, -1),
        (0, -1, 0, 0),
        (i32::MIN, -1, i32::MIN, 0),
        (i32::MIN, 1, i32::MIN, 0),
        (i32::MAX, i32::MIN, -1, -1),
        (i32::MIN, i32::MAX, -2, 2_147_483_646),
    ] {
        assert_eq!(floor_div(x, y)?, quotient);
        assert_eq!(floor_mod(x, y)?, remainder);
    }
    assert_eq!(floor_div(i32::MIN, 0), Err(NumericError::DivisionByZero));
    assert_eq!(floor_mod(1, 0), Err(NumericError::DivisionByZero));
    Ok(())
}

#[test]
fn float_vectors_preserve_exact_bits_and_single_draw_state() {
    // Initial0 ->11 ->277363943098: high24 values0,16532.
    // 16532/2^24 = (1+148/16384)*2^-10 -> exponent117, fraction148<<9.
    let mut zero = JavaRandom48::new(A);
    assert_eq!(zero.next_float().to_bits(), 0x0000_0000);
    assert_eq!(zero.state(), 11);
    assert_eq!(zero.next_float().to_bits(), 0x3a81_2800);
    assert_eq!(zero.state(), 277_363_943_098);

    // Initial1 ->25214903928: high24=1502. (1502-1024)<<13 is fraction.
    let mut one = JavaRandom48::new(A ^ 1);
    assert_eq!(one.next_float().to_bits(), 0x38bb_c000);
    assert_eq!(one.state(), 25_214_903_928);

    // Existing seed0 state205749139540596 has high24=12263604 (0xbb20b4).
    // Its exact value has exponent126 and fraction12263604-2^23.
    for seed in [0, i64::MIN] {
        let mut random = JavaRandom48::new(seed);
        assert_eq!(random.next_float().to_bits(), 0x3f3b_20b4);
        assert_eq!(random.state(), 205_749_139_540_596);
    }
}

#[test]
fn double_vectors_preserve_26_then_27_draw_order_and_exact_bits() {
    // Seed xor A gives107048004364969; its product*A+11 equals
    // 9589503039*2^48. Draw states0,11 therefore supply zero bits both times.
    let mut zero = JavaRandom48::new(107_038_380_838_084);
    assert_eq!(zero.next_double().to_bits(), 0x0000_0000_0000_0000);
    assert_eq!(zero.state(), 11);

    // Initial0 first state11 supplies high26=0. Second277363943098 supplies
    // low27=132257. 132257/2^53 has exponent987, fraction1185<<35.
    let mut small = JavaRandom48::new(A);
    assert_eq!(small.next_double().to_bits(), 0x3db0_2508_0000_0000);
    assert_eq!(small.state(), 277_363_943_098);

    // Literal seed0 states from the existing integer vectors supply
    // high26=49054417, low27=111594121. Combined numerator=6583972509698697.
    // It has exponent1022 and fraction numerator-2^52. Reversing draws or
    // using 27+26 bits produces a different result even with the same states.
    for seed in [0, i64::MIN] {
        let mut random = JavaRandom48::new(seed);
        assert_eq!(random.next_double().to_bits(), 0x3fe7_6416_8ea6_ca89);
        assert_eq!(random.state(), 234_029_835_660_143);
    }
}

#[test]
fn floating_upper_boundary_remains_exclusive_and_errors_do_not_consume_draws() {
    // Chosen seed xor A gives142368275371844. Its product*A+11 equals
    // 12753540034*2^48+MASK. Thus the next state is exactlyMASK, proving
    // nextFloat's maximum numerator2^24-1 without searching output fixtures.
    const PREDECESSOR_SEED: i64 = 142_379_987_759_401;
    let mut upper_float = JavaRandom48::new(PREDECESSOR_SEED);
    let maximum_float = upper_float.next_float();
    assert_eq!(maximum_float.to_bits(), 0x3f7f_ffff);
    assert!(maximum_float < 1.0);
    assert_eq!(upper_float.state(), MASK);

    // StateMASK then advances to281449761806750; its high27=134205704.
    // With high26=2^26-1 this yields numerator9007199254728968 <2^53.
    let mut upper_double = JavaRandom48::new(PREDECESSOR_SEED);
    let near_one = upper_double.next_double();
    assert_eq!(near_one.to_bits(), 0x3fef_ffff_ffff_d108);
    assert!(near_one < 1.0);
    assert_eq!(upper_double.state(), 281_449_761_806_750);

    // Floating methods have no invalid arguments or rejection loop. A failed
    // variable-draw call between them still preserves the existing stream.
    let mut mixed = JavaRandom48::new(A);
    assert_eq!(mixed.next_float().to_bits(), 0);
    assert_eq!(mixed.next_int(3, 0), Err(RandomError::DrawLimit));
    assert_eq!(mixed.next_bits(0), Err(RandomError::InvalidBits));
    assert_eq!(mixed.state(), 11);
    assert_eq!(mixed.next_float().to_bits(), 0x3a81_2800);
    assert_eq!(mixed.state(), 277_363_943_098);
}
