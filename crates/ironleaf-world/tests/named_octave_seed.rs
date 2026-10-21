//! Synthetic Python standard-library MD5 expectations, generated once without
//! product imports or Java. Oracle3590B SHA256
//! 6e79804d53c4f6965125a00b557a56863f03a44ca502cf071db3ca8612e687a6.
//! These are finite algorithm expectations, not observed vanilla seed vectors.
use ironleaf_world::{
    named_octave_seed::{OctaveIndex, OctaveIndexError},
    positional_random::PositionalXoroshiro,
};

const EXPECTED: [(i32, [u64; 2]); 64] = [
    (-32, [0x67fa7efed99c5a05, 0x7421fa9fb413e084]),
    (-31, [0x311cc00b7270e6fb, 0x7fd755ed323aa38c]),
    (-30, [0x1bc7005d7d188ca8, 0xd078040c0dd1597e]),
    (-29, [0xeea9474328869bbd, 0x7841bf3205207e48]),
    (-28, [0x4bee064e3d61ef1a, 0xdd3eb54ff22471a8]),
    (-27, [0x8fd00bc68c90d769, 0xfcd016a1b2774578]),
    (-26, [0x48f5e1e4629e5889, 0xb5ae77915df6a3d5]),
    (-25, [0x98fea86da67c3daf, 0xcc1644e5ae086ed6]),
    (-24, [0x8aec27f37823cd7c, 0xdf7e158f5413ce4c]),
    (-23, [0xe6920ed1af2127fc, 0x5ebd5045b3157a59]),
    (-22, [0xabcd62c19b4c1270, 0x11e9c9e44210ef55]),
    (-21, [0x15fa5eb7ece63054, 0x5281621473c56e72]),
    (-20, [0x6ef2c7e110994115, 0xb19be3c8110893f9]),
    (-19, [0xccc4415319871b28, 0xa9183de7e72a0ccf]),
    (-18, [0x73b18f8cfbc40502, 0x7f898ecdfc014648]),
    (-17, [0x3b4a3ea34ece94fd, 0x20ba5c8ed4d86099]),
    (-16, [0xc613bf766619f992, 0x954753f86691b86a]),
    (-15, [0x7eee475a921c6cf5, 0xf2bd39426f8da413]),
    (-14, [0xfc0027cef9683114, 0xb758d3954dcbfdd3]),
    (-13, [0xd1fc8a05be565eca, 0xdc2a3915cbdda25b]),
    (-12, [0xb198de63a8012672, 0x7b84cad43ef7b5a8]),
    (-11, [0x0fd787bfbc403ec3, 0x74a4a31ca21b48b8]),
    (-10, [0x36d326eed40efeb2, 0x5be9ce18223c636a]),
    (-9, [0x082fe255f8be6631, 0x4e96119e22dedc81]),
    (-8, [0x0ef68ec68504005e, 0x48b6bf93a2789640]),
    (-7, [0xf11268128982754f, 0x257a1d670430b0aa]),
    (-6, [0xe51c98ce7d1de664, 0x5f9478a733040c45]),
    (-5, [0x6d7b49e7e429850a, 0x2e3063c622a24777]),
    (-4, [0xbd90d5377ba1b762, 0xc07317d419a7548d]),
    (-3, [0x53d39c6752dac858, 0xbcd1c5a80ab65b3e]),
    (-2, [0xb4a24d7a84e7677b, 0x023ff9668e89b5c4]),
    (-1, [0xdffa22b534c5f608, 0xb9b67517d3665ca9]),
    (0, [0xd50708086cef4d7c, 0x6e1651ecc7f43309]),
    (1, [0x0398cb4009cd6fdb, 0x01dc5b7dc977a2ec]),
    (2, [0x0a9d53a6dff6fad5, 0xacffe3b50ba7676e]),
    (3, [0x4f7305ddeaf5364b, 0xddce12977a72babb]),
    (4, [0x55ab9109608877e5, 0xf96b1f3f51795268]),
    (5, [0x09a8491128fb6fca, 0xd2b7d18d2cf41226]),
    (6, [0x2e728615cbcb4292, 0xe5e433266567779f]),
    (7, [0xea279ed1db35a1ed, 0x17b632163cfe389b]),
    (8, [0xb0c556f2a6381d94, 0x4b400a73462ea545]),
    (9, [0x1666fcefd0024e25, 0x778cb0b8fa410248]),
    (10, [0xb467a4341ca732aa, 0xedb640f6992fb203]),
    (11, [0x61590a42142dda4d, 0x7570910c38bb2966]),
    (12, [0x3c250cd3343318c7, 0x25affc35ffa42c86]),
    (13, [0xf830d75197c1c9be, 0x190b4e4b3754a9b0]),
    (14, [0x4c4c277173eb3dae, 0xed15ae6f9692476f]),
    (15, [0x39d6221084fc9ce5, 0xcffaf3d675f17475]),
    (16, [0xc8428c1069ece598, 0xa8f8804e96668d3e]),
    (17, [0x578e8d19c2289f65, 0x5d8b15967f4bc816]),
    (18, [0xe00308cfdcf712da, 0xa156140feba49d69]),
    (19, [0x4dd47f1b51f4d63a, 0x0337bddbd555f86c]),
    (20, [0x638d9a616c84d212, 0x38d79b58df27c75f]),
    (21, [0x91f675eb8a1db4e6, 0xbc2de01af76ab1a3]),
    (22, [0x85855c4298f061b5, 0x8247a1ab30bc1891]),
    (23, [0x53b280f636af6df0, 0xa59a36d33aa4197b]),
    (24, [0xf144814a3431755f, 0x8fb1da9a5416e2f2]),
    (25, [0x97bc791224a98f2f, 0x73076aae959be73c]),
    (26, [0x5120766ff24935ee, 0x6e0e008ffe136caf]),
    (27, [0x27882aa134392417, 0x41b026c1b19c6067]),
    (28, [0x8428c3cd864594f7, 0x957390025d0e39e5]),
    (29, [0xdfe5b20c18e9095b, 0x349bbb1ef1071642]),
    (30, [0x9c31908e880ecfbe, 0x71f67f7c0ba8b988]),
    (31, [0x9e55813dba1cb244, 0x56e74a8542b8e69f]),
];

fn index(value: i32) -> Result<OctaveIndex, String> {
    OctaveIndex::new(value).map_err(|error| format!("{error:?}"))
}

fn expected(value: i32) -> Result<[u64; 2], String> {
    EXPECTED
        .iter()
        .find(|entry| entry.0 == value)
        .map(|entry| entry.1)
        .ok_or_else(|| format!("missing independent vector {value}"))
}

#[test]
fn every_supported_label_matches_independently_generated_digest_halves() -> Result<(), String> {
    for (value, words) in EXPECTED {
        let admitted = index(value)?;
        assert_eq!(admitted.value(), value);
        assert_eq!(admitted.seed_words(), words, "octave index {value}");
    }
    Ok(())
}

#[test]
fn adjacent_and_extreme_unsupported_indices_are_refused() {
    for value in [i32::MIN, -33, 32, i32::MAX] {
        assert_eq!(
            OctaveIndex::new(value),
            Err(OctaveIndexError { index: value })
        );
    }
}

#[test]
fn corresponding_factory_words_are_xored_without_seed_upgrade() -> Result<(), String> {
    let factory = PositionalXoroshiro::from_state(0x8000_0000_0000_0001, 0x0123_4567_89ab_cdef);
    let before = factory;
    let [low, high] = expected(-1)?;
    let child = index(-1)?.child(&factory);
    assert_eq!(
        child.state(),
        [low ^ 0x8000_0000_0000_0001, high ^ 0x0123_4567_89ab_cdef]
    );
    assert_eq!(factory, before);
    Ok(())
}

#[test]
fn matching_factory_hash_normalizes_only_the_resulting_zero_child() -> Result<(), String> {
    let [low, high] = expected(0)?;
    let factory = PositionalXoroshiro::from_state(low, high);
    let child = index(0)?.child(&factory);
    assert_eq!(
        child.state(),
        [0x9e37_79b9_7f4a_7c15, 0x6a09_e667_f3bc_c909]
    );
    assert_eq!(factory.state(), [low, high]);
    Ok(())
}

#[test]
fn zero_factory_is_raw_and_repeated_named_requests_are_pure() -> Result<(), String> {
    let factory = PositionalXoroshiro::from_state(0, 0);
    for value in [-32, -1, 0, 31] {
        let first = index(value)?.child(&factory);
        assert_eq!(first.state(), expected(value)?);
        assert_eq!(index(value)?.child(&factory).state(), first.state());
        assert_eq!(factory.state(), [0, 0]);
    }
    Ok(())
}
