//! Original mathematical literals derived from the sealed finite-facts relay.
//! The separate xoroshiro-independent-vectors-20261019.json worksheet uses
//! arbitrary-precision modular arithmetic, binary-string rotation crosschecks
//! and base65536 product checks. These are not executed reference/golden outputs,
//! nor evidence of game random-stream selection, noise or terrain parity.
use ironleaf_world::{
    java_numeric::{RandomDraw, RandomError},
    xoroshiro::{Xoroshiro128PlusPlus, mix_stafford13, mixed_seed},
};

const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;
const SILVER: u64 = 0x6a09_e667_f3bc_c909;
const FIRST_AFTER: [u64; 2] = [0x0002_0000_0060_0003, 0x0000_0000_3000_0000];

#[test]
fn mixer_literals_include_zero_one_sign_bit_and_wrapping_products() {
    for (input, expected) in [
        (0, 0),
        (1, 0x5692_161d_100b_05e5),
        (u64::MAX, 0xb4d0_55fc_f2cb_bd7b),
        (1 << 63, 0x25c2_6ea5_79ce_a98a),
        (GOLDEN, 0xe220_a839_7b1d_cdaf),
        (SILVER, 0x3564_b439_cd1e_1f16),
    ] {
        assert_eq!(mix_stafford13(input), expected, "input {input:016x}");
    }
}

#[test]
fn signed_seed_upgrade_preserves_word_order_and_uses_unmixed_low_for_high() {
    struct SeedCase {
        seed: i64,
        pair: [u64; 2],
        first: u64,
        after: [u64; 2],
    }
    for case in [
        SeedCase {
            seed: 0,
            pair: [0x3564_b439_cd1e_1f16, 0x63cf_c62a_2b09_7592],
            first: 3_038_984_756_725_240_190,
            after: [3_097_309_102_244_950_200, 4_495_004_368_183_670_561],
        },
        SeedCase {
            seed: 1,
            pair: [0x492b_8d60_66c0_9227, 0x1ac0_46dd_a8e8_6e2a],
            first: 17_413_076_366_490_032_638,
            after: [8_053_876_859_613_580, 15_916_442_091_454_905_531],
        },
        SeedCase {
            seed: -1,
            pair: [0xfe76_6ab1_3afa_b784, 0x28b1_59de_fd9c_7fba],
            first: 9_770_238_195_294_209_491,
            after: [15_291_448_454_602_341_835, 18_191_847_058_689_520_438],
        },
        SeedCase {
            seed: i64::MIN,
            pair: [0xa76c_539a_9a3f_0612, 0x4b9e_7f42_d270_2803],
            first: 5_559_461_712_809_880_615,
            after: [8_925_690_143_547_464_303, 9_549_024_158_630_748_877],
        },
        SeedCase {
            seed: i64::MAX,
            pair: [0xb5d0_bf9c_10e5_479f, 0xcb46_4761_ea1c_6507],
            first: 14_108_851_428_931_029_453,
            after: [17_156_124_649_885_598_546, 16_118_262_298_453_831_567],
        },
    ] {
        assert_eq!(mixed_seed(case.seed), case.pair);
        let mut random = Xoroshiro128PlusPlus::from_seed(case.seed);
        assert_eq!(random.state(), case.pair);
        assert_eq!(random.next_u64(), case.first);
        assert_eq!(random.state(), case.after);
    }
}

#[test]
fn literal_multiword_streams_check_output_before_transition_wrap_and_rotations() {
    struct Step {
        word: u64,
        after: [u64; 2],
    }
    struct Stream {
        initial: [u64; 2],
        steps: [Step; 3],
    }
    for stream in [
        Stream {
            initial: [1, 2],
            steps: [
                Step {
                    word: 393_217,
                    after: FIRST_AFTER,
                },
                Step {
                    word: 0x0002_60c0_0066_0007,
                    after: [0x0002_0c04_3000_00c3, 0x0306_0000_3000_2000],
                },
                Step {
                    word: 0x180a_cc04_7186_06d3,
                    after: [0x8202_0c04_0068_40c3, 0x4000_020c_3030_40c0],
                },
            ],
        },
        Stream {
            initial: [u64::MAX, 0],
            steps: [
                Step {
                    word: u64::MAX - 1,
                    after: [0xffff_ffff_ffe0_0000, u64::MAX],
                },
                Step {
                    word: 0xffff_ffbf_ffdf_ffff,
                    after: [0x0001_fc00_0000_003f, 0x0001_ffff_f000_0000],
                },
                Step {
                    word: 0xf801_dc00_007e_0046,
                    after: [0x7f80_03fc_0fe0_003f, 0xff00_0003_f000_003f],
                },
            ],
        },
        Stream {
            initial: [0, u64::MAX],
            steps: [
                Step {
                    word: u64::MAX,
                    after: [0x0000_0000_001f_ffff, u64::MAX],
                },
                Step {
                    word: 0x0000_0040_001b_ffff,
                    after: [0xfffe_03ff_ffe0_003f, 0xfffe_0000_0fff_ffff],
                },
                Step {
                    word: 0x07fe_23c0_005e_0037,
                    after: [0x7f81_fffc_0fe0_0000, 0xff01_fffc_0000_003f],
                },
            ],
        },
        Stream {
            initial: [1 << 63, 1],
            steps: [
                Step {
                    word: 0x8000_0000_0003_0000,
                    after: [0x8001_0000_0020_0001, 0x0000_0000_1800_0000],
                },
                Step {
                    word: 0x8001_3040_0023_0003,
                    after: [0x8001_0402_1800_0041, 0x0182_0000_1800_1000],
                },
                Step {
                    word: 0x8805_6402_3883_0347,
                    after: [0x0140_0402_0024_2041, 0x2000_0104_1818_3040],
                },
            ],
        },
        Stream {
            initial: [u64::MAX, u64::MAX],
            steps: [
                Step {
                    word: 0xffff_ffff_fffd_fffe,
                    after: [u64::MAX, 0],
                },
                Step {
                    word: u64::MAX - 1,
                    after: [0xffff_ffff_ffe0_0000, u64::MAX],
                },
                Step {
                    word: 0xffff_ffbf_ffdf_ffff,
                    after: [0x0001_fc00_0000_003f, 0x0001_ffff_f000_0000],
                },
            ],
        },
    ] {
        let mut random = Xoroshiro128PlusPlus::from_state(stream.initial[0], stream.initial[1]);
        assert_eq!(random.state(), stream.initial);
        for step in stream.steps {
            assert_eq!(random.next_u64(), step.word);
            assert_eq!(random.state(), step.after);
        }
    }
}

#[test]
fn only_all_zero_state_normalizes_without_applying_seed_upgrade() {
    let mut zero = Xoroshiro128PlusPlus::from_state(0, 0);
    assert_eq!(zero.state(), [GOLDEN, SILVER]);
    assert_eq!(zero.next_u64(), 0x5e7a_5fc8_0986_8c97);
    assert_eq!(zero.state(), [0xf7c4_3d66_dc04_4b88, 0xe8cf_6b51_cf43_e9fd]);
    for pair in [
        [0, 1],
        [1, 0],
        [0, u64::MAX],
        [u64::MAX, 0],
        [GOLDEN, SILVER],
    ] {
        assert_eq!(
            Xoroshiro128PlusPlus::from_state(pair[0], pair[1]).state(),
            pair
        );
    }
    assert_ne!(mixed_seed(0), [GOLDEN, SILVER]);
}

#[test]
fn signed_long_and_low32_integer_draws_consume_one_word_without_using_high32() {
    let mut long = Xoroshiro128PlusPlus::from_state(u64::MAX, 0);
    assert_eq!(long.next_long(), -2);
    assert_eq!(long.state(), [0xffff_ffff_ffe0_0000, u64::MAX]);
    for (initial, expected, after) in [
        (
            [0, 1 << 14],
            i32::MIN,
            [0x0000_0008_0000_4000, 0x0000_0400_0000_0000],
        ),
        (
            [0, 1 << 15],
            0,
            [0x0000_0010_0000_8000, 0x0000_0800_0000_0000],
        ),
        ([0, u64::MAX], -1, [0x0000_0000_001f_ffff, u64::MAX]),
    ] {
        let mut random = Xoroshiro128PlusPlus::from_state(initial[0], initial[1]);
        assert_eq!(random.next_i32(), expected);
        assert_eq!(random.state(), after);
    }
}

#[test]
fn boolean_draw_uses_low_bit_without_cached_reuse_or_high_bit_substitution() {
    for (initial, expected, after) in [
        ([1, 2], true, FIRST_AFTER),
        ([u64::MAX, 0], false, [0xffff_ffff_ffe0_0000, u64::MAX]),
        (
            [0, 1],
            false,
            [0x0000_0000_0020_0001, 0x0000_0000_1000_0000],
        ),
    ] {
        let mut random = Xoroshiro128PlusPlus::from_state(initial[0], initial[1]);
        assert_eq!(random.next_boolean(), expected);
        assert_eq!(random.state(), after);
    }
    let mut mixed = Xoroshiro128PlusPlus::from_state(1, 2);
    assert!(mixed.next_boolean());
    assert_eq!(mixed.next_u64(), 0x0002_60c0_0066_0007);
    assert_eq!(
        mixed.state(),
        [0x0002_0c04_3000_00c3, 0x0306_0000_3000_2000]
    );
}

#[test]
fn float_draw_has_exact_high24_bits_half_open_range_and_single_word_state() {
    for (initial, bits, after) in [
        ([1, 2], 0x0000_0000, FIRST_AFTER),
        (
            [u64::MAX, 0],
            0x3f7f_ffff,
            [0xffff_ffff_ffe0_0000, u64::MAX],
        ),
        (
            [1, u64::MAX - 1],
            0x0000_0000,
            [0x0002_0000_001f_ffff, u64::MAX],
        ),
    ] {
        let mut random = Xoroshiro128PlusPlus::from_state(initial[0], initial[1]);
        let value = random.next_float();
        assert_eq!(value.to_bits(), bits);
        assert!((0.0..1.0).contains(&value));
        assert_eq!(random.state(), after);
    }
}

#[test]
fn double_draw_uses_high53_of_one_word_not_the_java48_two_draw_contract() {
    for (initial, bits, after) in [
        ([1, 2], 0x3d18_0000_0000_0000, FIRST_AFTER),
        (
            [u64::MAX, 0],
            0x3fef_ffff_ffff_ffff,
            [0xffff_ffff_ffe0_0000, u64::MAX],
        ),
        ([1, u64::MAX - 1], 0, [0x0002_0000_001f_ffff, u64::MAX]),
        (
            [0, 1 << 15],
            0x3df0_0000_0000_0000,
            [0x0000_0010_0000_8000, 0x0000_0800_0000_0000],
        ),
    ] {
        let mut random = Xoroshiro128PlusPlus::from_state(initial[0], initial[1]);
        let value = random.next_double();
        assert_eq!(value.to_bits(), bits);
        assert!((0.0..1.0).contains(&value));
        assert_eq!(random.state(), after);
    }
    let mut random = Xoroshiro128PlusPlus::from_state(1, 2);
    assert_eq!(random.next_double().to_bits(), 0x3d18_0000_0000_0000);
    assert_eq!(random.next_u64(), 0x0002_60c0_0066_0007);
}

#[test]
fn bounded_draws_use_unsigned_low_word_product_and_bound_one_still_consumes_one()
-> Result<(), RandomError> {
    for (initial, bound, expected, after) in [
        (
            [0, 1 << 14],
            2,
            1,
            [0x0000_0008_0000_4000, 0x0000_0400_0000_0000],
        ),
        (
            [u64::MAX, 0],
            i32::MAX,
            i32::MAX - 1,
            [0xffff_ffff_ffe0_0000, u64::MAX],
        ),
        ([1, 2], 1, 0, FIRST_AFTER),
        ([1, 2], 3, 0, FIRST_AFTER),
    ] {
        let mut random = Xoroshiro128PlusPlus::from_state(initial[0], initial[1]);
        assert_eq!(
            random.next_int(bound, 1)?,
            RandomDraw {
                value: expected,
                draws: 1
            }
        );
        assert_eq!(random.state(), after);
    }
    Ok(())
}

#[test]
fn rejection_consumes_two_words_on_success_but_exhaustion_rolls_back_the_whole_attempt()
-> Result<(), RandomError> {
    // First output2^32 has low32zero. For bound3, threshold1 rejects it.
    // The second word's low32=32768 gives product98304 and accepted value0.
    let mut random = Xoroshiro128PlusPlus::from_state(0, 1 << 15);
    let original = random;
    assert_eq!(random.next_int(3, 1), Err(RandomError::DrawLimit));
    assert_eq!(random, original);
    assert_eq!(random.next_int(3, 2)?, RandomDraw { value: 0, draws: 2 });
    assert_eq!(
        random.state(),
        [0x0200_0800_0020_8001, 0x0000_0800_0000_0081]
    );
    assert_eq!(random.next_u64(), 0x2200_0841_0124_8401);
    assert_eq!(
        random.state(),
        [0x0202_0010_0020_80c1, 0x0002_0808_0020_0000]
    );
    Ok(())
}

#[test]
fn invalid_bounds_and_zero_draw_budgets_preserve_exact_state_and_next_output() {
    let mut random = Xoroshiro128PlusPlus::from_state(1, 2);
    let before = random;
    for bound in [0, -1, i32::MIN] {
        for budget in [0, 1, usize::MAX] {
            assert_eq!(
                random.next_int(bound, budget),
                Err(RandomError::InvalidBound)
            );
            assert_eq!(random, before);
        }
    }
    for bound in [1, 2, 3, i32::MAX] {
        assert_eq!(random.next_int(bound, 0), Err(RandomError::DrawLimit));
        assert_eq!(random, before);
    }
    assert_eq!(random.next_u64(), 393_217);
    assert_eq!(random.state(), FIRST_AFTER);
}

#[test]
fn fork_uses_two_parent_words_directly_in_low_high_order_and_copies_are_independent() {
    fn require_traits<T: Copy + Clone + std::fmt::Debug + Eq>() {}
    require_traits::<Xoroshiro128PlusPlus>();
    let mut parent = Xoroshiro128PlusPlus::from_state(1, 2);
    let mut independent_parent = parent;
    let mut child = parent.fork();
    assert_eq!(child.state(), [393_217, 669_327_710_093_319]);
    assert_eq!(
        parent.state(),
        [576_162_078_130_371, 217_861_632_779_362_304]
    );
    assert_eq!(independent_parent.state(), [1, 2]);
    let mut second_child = independent_parent.fork();
    assert_eq!(independent_parent, parent);
    assert_eq!(second_child, child);
    let saved_parent = parent;
    for (word, after) in [
        (
            13_943_145_374_053_433_349,
            [1_729_501_828_810_276_874, 1_688_851_470_886_412],
        ),
        (
            17_402_241_013_959_634_966,
            [9_231_896_294_851_618_630, 435_162_926_970_595_020],
        ),
        (
            1_614_539_940_648_268_694,
            [11_248_380_606_698_533_450, 4_721_465_763_295_216_810],
        ),
    ] {
        assert_eq!(child.next_u64(), word);
        assert_eq!(child.state(), after);
        assert_eq!(second_child.next_u64(), word);
        assert_eq!(second_child, child);
        assert_eq!(parent, saved_parent);
    }
    assert_eq!(parent.next_u64(), 0x180a_cc04_7186_06d3);
    assert_eq!(
        parent.state(),
        [0x8202_0c04_0068_40c3, 0x4000_020c_3030_40c0]
    );
}
