//! Independent finite integer fixtures, never observed Java/Minecraft outputs.
//! The sealed outer positional-random-independent-vectors-20261019.json records
//! two coordinate representations, inverse transition checks and exact bounds.
//! Its worksheet did not read this product's positional implementation.

use ironleaf_world::positional_random::{PositionalXoroshiro, coordinate_seed};
use ironleaf_world::xoroshiro::Xoroshiro128PlusPlus;

struct Child {
    initial: [u64; 2],
    words: [u64; 3],
    after: [[u64; 2]; 3],
}

struct At {
    factory: [u64; 2],
    point: [i32; 3],
    child: Child,
}

struct Seed {
    factory: [u64; 2],
    seed: i64,
    wrong_mixed_upgrade: [u64; 2],
    child: Child,
}

struct Fork {
    requested_parent: [u64; 2],
    actual_parent_initial: [u64; 2],
    factory: [u64; 2],
    parent_after_two: [u64; 2],
    next_parent_word: u64,
    parent_after_three: [u64; 2],
}

const COORDINATES: &[([i32; 3], i64)] = &[
    ([0, 0, 0], 0),
    ([1, 0, 0], 133076631897947),
    ([-1, 0, 0], 133076631896896),
    ([0, 1, 0], 645),
    ([0, -1, 0], 645),
    ([0, 0, 1], -20769809646864),
    ([0, 0, -1], -20769809685848),
    ([1, 1, 1], 60311958971344),
    ([-1, -1, -1], 60311958933234),
    ([1, -2, 3], -33674130395733),
    ([-4, 5, -6], -82529270238379),
    ([17, -64, 23], -66865515292753),
    ([-17, 64, -23], -93921940707363),
    ([i32::MIN, 0, 0], 70368743817216),
    ([i32::MAX, 0, 0], 121888977830720),
    ([0, i32::MIN, 0], 70368743817216),
    ([0, i32::MAX, 0], 67595401200261),
    ([0, 0, i32::MIN], 28509996875776),
    ([0, 0, i32::MAX], -30364929776984),
    ([i32::MIN, i32::MAX, i32::MIN], -33307851324795),
    ([i32::MAX, i32::MIN, i32::MAX], 71483002586549),
    ([i32::MIN, i32::MIN, i32::MIN], 28509996875776),
    ([i32::MAX, i32::MAX, i32::MAX], 9811763908338),
    ([-688, 0, 0], 108596980742859),
    ([-687, 0, 0], -31399195787570),
    ([-686, 0, 0], -36903955002003),
    ([-685, 0, 0], -89181377861975),
    ([685, 0, 0], -89181377142262),
    ([686, 0, 0], -36903954281238),
    ([687, 0, 0], -31399196507547),
    ([688, 0, 0], 108596980023933),
    ([15, -64, 15], -10301395773199),
    ([16, -64, 15], 114695642633335),
    ([15, -64, 16], -110017434326024),
    ([16, -64, 16], -78794275250318),
    ([-17, -64, -17], -3808798937673),
    ([-16, -64, -17], 52558274788239),
    ([-17, -64, -16], -103206227382464),
    ([-16, -64, -16], -78794275250318),
    ([30000000, -64, -30000000], -36386240128100),
    ([-30000000, 319, 30000000], -52266819324747),
];

const AT: &[At] = &[
    At {
        factory: [0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
        point: [0, 0, 0],
        child: Child {
            initial: [0x9e37_79b9_7f4a_7c15, 0x6a09_e667_f3bc_c909],
            words: [
                0x5e7a_5fc8_0986_8c97,
                0x4935_93f7_4710_0caf,
                0xe5dd_c380_c6eb_9ad7,
            ],
            after: [
                [0xf7c4_3d66_dc04_4b88, 0xe8cf_6b51_cf43_e9fd],
                [0x4ef8_d14b_272a_1a7d, 0x7134_7a27_51f0_b563],
                [0x66b8_edc8_378c_e14a, 0xc76d_aaf1_e3fc_cab6],
            ],
        },
    },
    At {
        factory: [0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
        point: [1, 0, 0],
        child: Child {
            initial: [0x0000_7908_515f_475b, 0x0000_0000_0000_0000],
            words: [
                0xf211_1bc6_e015_475b,
                0x3e68_4340_231a_4f89,
                0x284e_c805_2c76_98eb,
            ],
            after: [
                [0xafbc_52e0_482f_e5e5, 0x8515_f475_b000_0790],
                [0x33dd_fc11_134f_722a, 0x5f82_fe27_52aa_9a69],
                [0xcec3_5930_b1a7_cedd, 0x641e_5e84_36c5_f023],
            ],
        },
    },
    At {
        factory: [0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
        point: [-1, -1, -1],
        child: Child {
            initial: [0x0000_36da_78e3_4ef2, 0x0000_0000_0000_0000],
            words: [
                0x6db5_28a1_16c7_4ef2,
                0x05f1_00e3_505b_9ba6,
                0x3056_98c2_2e06_717a,
            ],
            after: [
                [0x46ab_2ab3_cb17_bf34, 0xa78e_34ef_2000_036d],
                [0x54d0_f1fd_3550_2a76, 0xceb1_7bc5_9e12_51e5],
                [0x8998_4bd6_3ad8_1133, 0x8ab4_27b9_39a6_18a3],
            ],
        },
    },
    At {
        factory: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
        point: [0, 0, 0],
        child: Child {
            initial: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
            words: [
                0x0123_4567_89ab_cdee,
                0xa06b_17e8_6420_2464,
                0xcc97_92ef_68e5_4a58,
            ],
            after: [
                [0x9bde_0246_8ad0_eca8, 0xffff_ffff_ffff_ffff],
                [0x0a5e_6fe7_1b42_06f6, 0x9752_f135_7642_1fdb],
                [0x4aad_2a6d_976e_2fa9, 0x26d0_0192_d9d0_c9ed],
            ],
        },
    },
    At {
        factory: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
        point: [17, -64, 23],
        child: Child {
            initial: [0xfedc_8648_211d_5a40, 0xfedc_ba98_7654_3210],
            words: [
                0x809d_b52b_39bf_55b2,
                0xac1d_cbf6_ae47_9269,
                0x7e1b_29d5_41b5_0253,
            ],
            after: [
                [0x2e8b_2844_51d9_2a6a, 0x0574_9685_0000_03cd],
                [0xa701_d8f2_35b1_8a15, 0x151d_929a_72bf_fbec],
                [0xeb3f_e5a5_c9ca_1a9a, 0x8470_e71f_9b21_c4a6],
            ],
        },
    },
    At {
        factory: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
        point: [-17, 64, -23],
        child: Child {
            initial: [0xfedc_eff3_91bd_aa32, 0xfedc_ba98_7654_3210],
            words: [
                0x53f5_0017_4a43_a5a5,
                0xd7e0_0e7e_bdae_2a88,
                0x0486_8d4c_fd1e_a58b,
            ],
            after: [
                [0xf919_55e1_3c4e_bb59, 0xbe7e_9982_2000_0556],
                [0xbdb7_b786_766c_c692, 0x31c4_ebe0_f476_7cc6],
                [0x8d86_645e_a796_568d, 0x6821_aba5_48c7_35c6],
            ],
        },
    },
    At {
        factory: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
        point: [i32::MIN, i32::MAX, i32::MIN],
        child: Child {
            initial: [0xfedc_a4d3_60f1_4f6a, 0xfedc_ba98_7654_3210],
            words: [
                0xbdb4_535e_63e7_4adc,
                0x7622_57e5_6d3b_cedb,
                0x957e_875f_f97e_c553,
            ],
            after: [
                [0x57b7_375d_f043_bc98, 0xb16a_57d7_a000_01e4],
                [0x8ea7_c793_9178_5dfb, 0xa504_3bd7_ce6d_d608],
                [0x18df_03ba_ae52_a903, 0x45f1_58bf_32ba_3fc4],
            ],
        },
    },
    At {
        factory: [0xffff_ffff_ffff_ffff, 0x0000_0000_0000_0000],
        point: [-1, 0, 0],
        child: Child {
            initial: [0xffff_86f7_aea0_bcbf, 0x0000_0000_0000_0000],
            words: [
                0x0dee_e439_2820_bcbe,
                0xca4c_167e_e98b_88bd,
                0x37a5_e72d_79c5_822c,
            ],
            after: [
                [0x5875_ad1f_34af_e1fe, 0x7aea_0bcb_ffff_f86f],
                [0x3bfa_7c3c_a34e_70ce, 0x4cb5_0199_1229_fa6d],
                [0x2265_26a0_1d7e_cc3f, 0x5b16_78aa_3774_f7da],
            ],
        },
    },
    At {
        factory: [0x9e37_79b9_7f4a_7c15, 0x6a09_e667_f3bc_c909],
        point: [i32::MAX, i32::MIN, i32::MAX],
        child: Child {
            initial: [0x9e37_38ba_11b0_79a0, 0x6a09_e667_f3bc_c909],
            words: [
                0xdc7b_4394_9702_8a22,
                0xb923_ee5e_89c6_0991,
                0x75e7_aac4_edfe_96e0,
            ],
            after: [
                [0xdcc3_a325_8658_93c9, 0xde20_cb0a_9f43_eded],
                [0x2093_f2c7_9bd0_7295, 0xf191_b7e2_402e_3682],
                [0x9093_7bca_bc91_73b7, 0x5dbf_e441_7d10_2452],
            ],
        },
    },
    At {
        factory: [0x0000_7908_515f_475b, 0x0000_0000_0000_0000],
        point: [1, 0, 0],
        child: Child {
            initial: [0x9e37_79b9_7f4a_7c15, 0x6a09_e667_f3bc_c909],
            words: [
                0x5e7a_5fc8_0986_8c97,
                0x4935_93f7_4710_0caf,
                0xe5dd_c380_c6eb_9ad7,
            ],
            after: [
                [0xf7c4_3d66_dc04_4b88, 0xe8cf_6b51_cf43_e9fd],
                [0x4ef8_d14b_272a_1a7d, 0x7134_7a27_51f0_b563],
                [0x66b8_edc8_378c_e14a, 0xc76d_aaf1_e3fc_cab6],
            ],
        },
    },
];

const SEEDS: &[Seed] = &[
    Seed {
        factory: [0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
        seed: 0,
        wrong_mixed_upgrade: [0x3564_b439_cd1e_1f16, 0x63cf_c62a_2b09_7592],
        child: Child {
            initial: [0x9e37_79b9_7f4a_7c15, 0x6a09_e667_f3bc_c909],
            words: [
                0x5e7a_5fc8_0986_8c97,
                0x4935_93f7_4710_0caf,
                0xe5dd_c380_c6eb_9ad7,
            ],
            after: [
                [0xf7c4_3d66_dc04_4b88, 0xe8cf_6b51_cf43_e9fd],
                [0x4ef8_d14b_272a_1a7d, 0x7134_7a27_51f0_b563],
                [0x66b8_edc8_378c_e14a, 0xc76d_aaf1_e3fc_cab6],
            ],
        },
    },
    Seed {
        factory: [0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
        seed: 1,
        wrong_mixed_upgrade: [0x492b_8d60_66c0_9227, 0x1ac0_46dd_a8e8_6e2a],
        child: Child {
            initial: [0x0000_0000_0000_0001, 0x0000_0000_0000_0001],
            words: [
                0x0000_0000_0004_0001,
                0x0002_0000_0000_0004,
                0x000a_0004_4000_0004,
            ],
            after: [
                [0x0002_0000_0000_0000, 0x0000_0000_0000_0000],
                [0x0002_0004_0000_0000, 0x0000_0000_0000_2000],
                [0x0082_0004_0008_2000, 0x4000_0200_0000_2000],
            ],
        },
    },
    Seed {
        factory: [0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
        seed: -1,
        wrong_mixed_upgrade: [0xfe76_6ab1_3afa_b784, 0x28b1_59de_fd9c_7fba],
        child: Child {
            initial: [0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff],
            words: [
                0xffff_ffff_fffd_fffe,
                0xffff_ffff_ffff_fffe,
                0xffff_ffbf_ffdf_ffff,
            ],
            after: [
                [0xffff_ffff_ffff_ffff, 0x0000_0000_0000_0000],
                [0xffff_ffff_ffe0_0000, 0xffff_ffff_ffff_ffff],
                [0x0001_fc00_0000_003f, 0x0001_ffff_f000_0000],
            ],
        },
    },
    Seed {
        factory: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
        seed: 0,
        wrong_mixed_upgrade: [0x3564_b439_cd1e_1f16, 0x63cf_c62a_2b09_7592],
        child: Child {
            initial: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
            words: [
                0x0123_4567_89ab_cdee,
                0xa06b_17e8_6420_2464,
                0xcc97_92ef_68e5_4a58,
            ],
            after: [
                [0x9bde_0246_8ad0_eca8, 0xffff_ffff_ffff_ffff],
                [0x0a5e_6fe7_1b42_06f6, 0x9752_f135_7642_1fdb],
                [0x4aad_2a6d_976e_2fa9, 0x26d0_0192_d9d0_c9ed],
            ],
        },
    },
    Seed {
        factory: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
        seed: 1,
        wrong_mixed_upgrade: [0x492b_8d60_66c0_9227, 0x1ac0_46dd_a8e8_6e2a],
        child: Child {
            initial: [0x0123_4567_89ab_cdee, 0xfedc_ba98_7654_3211],
            words: [
                0x0123_4567_89ab_cded,
                0xa069_17e8_6420_2460,
                0xcc8d_92eb_a8e5_4a54,
            ],
            after: [
                [0x9bdc_0246_8ad0_eca8, 0xffff_ffff_ffff_ffff],
                [0x0a5c_6fe3_1b42_06f6, 0x9752_f135_7642_3fdb],
                [0x4a2f_2a69_9766_0fa9, 0x66d0_0392_d9d0_e9ed],
            ],
        },
    },
    Seed {
        factory: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
        seed: -1,
        wrong_mixed_upgrade: [0xfe76_6ab1_3afa_b784, 0x28b1_59de_fd9c_7fba],
        child: Child {
            initial: [0xfedc_ba98_7654_3210, 0x0123_4567_89ab_cdef],
            words: [
                0xfedc_ba98_7654_320f,
                0x5f94_e817_9bdb_db9a,
                0x3368_6cd8_b2d6_c393,
            ],
            after: [
                [0x6421_fdb9_752f_1357, 0xffff_ffff_ffff_ffff],
                [0xf5a1_9018_e4a2_06f6, 0x68ad_0eca_89bd_e024],
                [0x4aac_d66d_976e_2f96, 0x26d1_fe6d_29d0_c9ed],
            ],
        },
    },
    Seed {
        factory: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
        seed: i64::MIN,
        wrong_mixed_upgrade: [0xa76c_539a_9a3f_0612, 0x4b9e_7f42_d270_2803],
        child: Child {
            initial: [0x8123_4567_89ab_cdef, 0x7edc_ba98_7654_3210],
            words: [
                0x8123_4567_89ab_cdee,
                0xa06c_17e8_6420_2466,
                0xcc94_92ed_48e5_4a5a,
            ],
            after: [
                [0x9bdf_0246_8ad0_eca8, 0xffff_ffff_ffff_ffff],
                [0x0a5f_6fe5_1b42_06f6, 0x9752_f135_7642_0fdb],
                [0x4aec_2a6f_976a_3fa9, 0x06d0_0092_d9d0_d9ed],
            ],
        },
    },
    Seed {
        factory: [0x0123_4567_89ab_cdef, 0xfedc_ba98_7654_3210],
        seed: i64::MAX,
        wrong_mixed_upgrade: [0xb5d0_bf9c_10e5_479f, 0xcb46_4761_ea1c_6507],
        child: Child {
            initial: [0x7edc_ba98_7654_3210, 0x8123_4567_89ab_cdef],
            words: [
                0x7edc_ba98_7654_320f,
                0x5f93_e817_9bdb_db98,
                0x336b_6cda_d2d6_c391,
            ],
            after: [
                [0x6420_fdb9_752f_1357, 0xffff_ffff_ffff_ffff],
                [0xf5a0_901a_e4a2_06f6, 0x68ad_0eca_89bd_f024],
                [0x4aed_d66f_976a_3f96, 0x06d1_ff6d_29d0_d9ed],
            ],
        },
    },
    Seed {
        factory: [0x0123_4567_89ab_cdef, 0x0123_4567_89ab_cdef],
        seed: 81985529216486895,
        wrong_mixed_upgrade: [0x9da8_b336_348f_5b28, 0xb40c_94db_fe5b_af90],
        child: Child {
            initial: [0x9e37_79b9_7f4a_7c15, 0x6a09_e667_f3bc_c909],
            words: [
                0x5e7a_5fc8_0986_8c97,
                0x4935_93f7_4710_0caf,
                0xe5dd_c380_c6eb_9ad7,
            ],
            after: [
                [0xf7c4_3d66_dc04_4b88, 0xe8cf_6b51_cf43_e9fd],
                [0x4ef8_d14b_272a_1a7d, 0x7134_7a27_51f0_b563],
                [0x66b8_edc8_378c_e14a, 0xc76d_aaf1_e3fc_cab6],
            ],
        },
    },
    Seed {
        factory: [0x0000_7908_515f_475b, 0x0000_0000_0000_0000],
        seed: 133076631897947,
        wrong_mixed_upgrade: [0xf764_fd1e_4a35_f484, 0x1d59_c4db_18f9_f7b2],
        child: Child {
            initial: [0x0000_0000_0000_0000, 0x0000_7908_515f_475b],
            words: [
                0xf210_a2be_8eb6_0000,
                0xafb7_275f_5816_939b,
                0x26f5_852a_14da_c60e,
            ],
            after: [
                [0x210a_52e0_ba3f_475b, 0x8515_f475_b000_0790],
                [0xf808_a369_b69e_34b5, 0x50a3_f40c_ba41_fa69],
                [0x2d61_3c8d_918c_a3e0, 0x50cd_fced_ca8a_b576],
            ],
        },
    },
];

const FORKS: &[Fork] = &[
    Fork {
        requested_parent: [0x0000_0000_0000_0001, 0x0000_0000_0000_0002],
        actual_parent_initial: [0x0000_0000_0000_0001, 0x0000_0000_0000_0002],
        factory: [0x0000_0000_0006_0001, 0x0002_60c0_0066_0007],
        parent_after_two: [0x0002_0c04_3000_00c3, 0x0306_0000_3000_2000],
        next_parent_word: 0x180a_cc04_7186_06d3,
        parent_after_three: [0x8202_0c04_0068_40c3, 0x4000_020c_3030_40c0],
    },
    Fork {
        requested_parent: [0x0000_0000_0000_0000, 0x0000_0000_0000_8000],
        actual_parent_initial: [0x0000_0000_0000_0000, 0x0000_0000_0000_8000],
        factory: [0x0000_0001_0000_0000, 0x1020_0011_0000_8000],
        parent_after_two: [0x0200_0800_0020_8001, 0x0000_0800_0000_0081],
        next_parent_word: 0x2200_0841_0124_8401,
        parent_after_three: [0x0202_0010_0020_80c1, 0x0002_0808_0020_0000],
    },
    Fork {
        requested_parent: [0xffff_ffff_ffff_ffff, 0x0123_4567_89ab_cdef],
        actual_parent_initial: [0xffff_ffff_ffff_ffff, 0x0123_4567_89ab_cdef],
        factory: [0x8acf_1357_9bdc_0245, 0xf833_4714_fedd_8114],
        parent_after_two: [0xd68e_e05b_1345_9111, 0x0c44_6064_6d54_8ccc],
        next_parent_word: 0x580d_e18f_4f01_56b7,
        parent_after_three: [0xff06_ef01_0507_3b56, 0xf7e1_11dd_ddac_a803],
    },
    Fork {
        requested_parent: [0x3564_b439_cd1e_1f16, 0x63cf_c62a_2b09_7592],
        actual_parent_initial: [0x3564_b439_cd1e_1f16, 0x63cf_c62a_2b09_7592],
        factory: [0x2a2c_a488_f66f_517e, 0xccbc_22d7_2e97_c372],
        parent_after_two: [0x6619_88a0_dcc1_fa50, 0xf9b8_e479_9149_aac9],
        next_parent_word: 0x404e_64b8_26f4_b9f4,
        parent_after_three: [0xf028_11e0_4fe9_e91a, 0x94d8_8509_99fa_16cd],
    },
    Fork {
        requested_parent: [0x0000_0000_0000_0000, 0x0000_0000_0000_0000],
        actual_parent_initial: [0x9e37_79b9_7f4a_7c15, 0x6a09_e667_f3bc_c909],
        factory: [0x5e7a_5fc8_0986_8c97, 0x4935_93f7_4710_0caf],
        parent_after_two: [0x4ef8_d14b_272a_1a7d, 0x7134_7a27_51f0_b563],
        next_parent_word: 0xe5dd_c380_c6eb_9ad7,
        parent_after_three: [0x66b8_edc8_378c_e14a, 0xc76d_aaf1_e3fc_cab6],
    },
];

fn assert_child(mut child: Xoroshiro128PlusPlus, expected: &Child) {
    assert_eq!(child.state(), expected.initial);
    for index in 0..expected.words.len() {
        assert_eq!(
            child.next_u64(),
            expected.words[index],
            "child word {index}"
        );
        assert_eq!(
            child.state(),
            expected.after[index],
            "state after word {index}"
        );
    }
}

#[test]
fn coordinate_literals_preserve_signed_widths_extremes_and_neighbor_boundaries() {
    assert_eq!(COORDINATES.len(), 41);
    for &(point, expected) in COORDINATES {
        let [x, y, z] = point;
        let actual = coordinate_seed(x, y, z);
        assert_eq!(actual, expected, "coordinate {point:?}");
        assert!((-(1_i64 << 47)..=(1_i64 << 47) - 1).contains(&actual));
    }
    // Signed-32 X multiplication crosses its positive and negative boundary
    // between686 and687. These are literal oracles, not an alternate mixer.
    assert_eq!(coordinate_seed(686, 0, 0), -36_903_954_281_238);
    assert_eq!(coordinate_seed(687, 0, 0), -31_399_196_507_547);
    assert_eq!(coordinate_seed(-686, 0, 0), -36_903_955_002_003);
    assert_eq!(coordinate_seed(-687, 0, 0), -31_399_195_787_570);
}

#[test]
fn literal_counterexamples_distinguish_three_wrong_numeric_policies() {
    let premature_widening = coordinate_seed(i32::MIN, 0, 0);
    assert_eq!(premature_widening, 70_368_743_817_216);
    assert_ne!(premature_widening, 69_240_588_435_456);
    let zero_extension = coordinate_seed(-1, 0, 0);
    assert_eq!(zero_extension, 133_076_631_896_896);
    assert_ne!(zero_extension, -30_036_164_590_784);
    let logical_shift = coordinate_seed(0, 0, 1);
    assert_eq!(logical_shift, -20_769_809_646_864);
    assert_ne!(logical_shift, 260_705_167_063_792);
}

#[test]
fn coordinate_children_keep_literal_high_word_and_three_step_stream() {
    assert_eq!(AT.len(), 10);
    for fixture in AT {
        let factory = PositionalXoroshiro::from_state(fixture.factory[0], fixture.factory[1]);
        let before = factory;
        assert_eq!(factory.state(), fixture.factory);
        let [x, y, z] = fixture.point;
        assert_child(factory.at(x, y, z), &fixture.child);
        assert_eq!(factory, before);
        assert_child(factory.at(x, y, z), &fixture.child);
        assert_eq!(factory.state(), fixture.factory);
    }
}

#[test]
fn supplied_seed_children_xor_both_words_and_use_direct_construction() {
    assert_eq!(SEEDS.len(), 10);
    for fixture in SEEDS {
        let factory = PositionalXoroshiro::from_state(fixture.factory[0], fixture.factory[1]);
        let before = factory;
        let child = factory.for_seed(fixture.seed);
        assert_ne!(child.state(), fixture.wrong_mixed_upgrade);
        assert_child(child, &fixture.child);
        assert_eq!(factory, before);
        assert_child(factory.for_seed(fixture.seed), &fixture.child);
        assert_eq!(factory.state(), fixture.factory);
    }
}

#[test]
fn raw_zero_factory_is_distinct_from_canonicalized_child() {
    let factory = PositionalXoroshiro::from_state(0, 0);
    assert_eq!(factory.state(), [0, 0]);
    let canonical = [0x9e37_79b9_7f4a_7c15, 0x6a09_e667_f3bc_c909];
    assert_eq!(factory.at(0, 0, 0).state(), canonical);
    assert_eq!(factory.for_seed(0).state(), canonical);
    assert_eq!(factory.for_seed(1).state(), [1, 1]);
    assert_eq!(factory.at(1, 0, 0).state(), [0x0000_7908_515f_475b, 0]);
    assert_eq!(factory.state(), [0, 0]);
    assert_child(factory.at(0, 0, 0), &AT[0].child);
}

#[test]
fn cancellation_is_child_only_and_coordinate_xor_changes_only_low() {
    let coordinate_bits = 0x0000_7908_515f_475b;
    let factory = PositionalXoroshiro::from_state(coordinate_bits, 0);
    let canonical = [0x9e37_79b9_7f4a_7c15, 0x6a09_e667_f3bc_c909];
    assert_eq!(factory.at(1, 0, 0).state(), canonical);
    // Same supplied scalar seed also changes high: this is not coordinate-at.
    assert_eq!(
        factory.for_seed(133_076_631_897_947).state(),
        [0, coordinate_bits]
    );
    assert_eq!(factory.state(), [coordinate_bits, 0]);
    assert_child(factory.at(1, 0, 0), &AT[9].child);
}

#[test]
fn equal_raw_words_can_cancel_on_supplied_seed_without_mutating_factory() {
    let word = 0x0123_4567_89ab_cdef;
    let factory = PositionalXoroshiro::from_state(word, word);
    let child = factory.for_seed(81_985_529_216_486_895);
    assert_eq!(factory.state(), [word, word]);
    assert_child(child, &SEEDS[8].child);
    assert_eq!(factory.state(), [word, word]);
}

#[test]
fn positional_fork_stores_exact_two_outputs_and_advances_parent_twice() {
    assert_eq!(FORKS.len(), 5);
    for fixture in FORKS {
        let mut parent = Xoroshiro128PlusPlus::from_state(
            fixture.requested_parent[0],
            fixture.requested_parent[1],
        );
        assert_eq!(parent.state(), fixture.actual_parent_initial);
        let factory = PositionalXoroshiro::fork_from(&mut parent);
        assert_eq!(factory.state(), fixture.factory);
        assert_eq!(parent.state(), fixture.parent_after_two);
        // A child derived from the forked factory must not borrow/advance parent.
        let before = parent;
        let mut child = factory.at(0, 0, 0);
        assert_eq!(child.state(), fixture.factory);
        let _ = child.next_u64();
        assert_eq!(parent, before);
        assert_eq!(factory.state(), fixture.factory);
        assert_eq!(parent.next_u64(), fixture.next_parent_word);
        assert_eq!(parent.state(), fixture.parent_after_three);
    }
}

#[test]
fn mixed_call_order_and_factory_copies_preserve_independent_children() {
    let fixture = &AT[4];
    let factory = PositionalXoroshiro::from_state(fixture.factory[0], fixture.factory[1]);
    let copy = factory;
    assert_child(factory.at(17, -64, 23), &fixture.child);
    assert_child(copy.for_seed(-1), &SEEDS[5].child);
    assert_child(factory.at(-17, 64, -23), &AT[5].child);
    assert_child(copy.for_seed(1), &SEEDS[4].child);
    assert_child(factory.at(17, -64, 23), &fixture.child);
    assert_eq!(factory, copy);
    assert_eq!(factory.state(), fixture.factory);
}
