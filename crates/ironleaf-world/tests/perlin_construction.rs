//! Synthetic, independently derived mathematical vectors, not observed vanilla outputs.
//! The outer seeded-perlin-independent-vectors-20261019.json records exact inputs,
//! inverse-state derivation and two independent permutation representations. No
//! product constructor/sampler implementation was used to derive these literals.

use ironleaf_world::java_numeric::RandomError;
use ironleaf_world::perlin_construction::{
    PerlinConstruction, PerlinConstructionError, from_xoroshiro,
};
use ironleaf_world::xoroshiro::Xoroshiro128PlusPlus;

struct Fixture {
    initial: [u64; 2],
    permutation: [u8; 256],
    offset_bits: [u64; 3],
    draws: usize,
    final_state: [u64; 2],
    next_word: u64,
    after_next: [u64; 2],
    first_word: u64,
}
const RAW_1_2: Fixture = Fixture {
    initial: [0x0000000000000001, 0x0000000000000002],
    permutation: [
        3, 108, 193, 214, 33, 164, 156, 10, 88, 38, 19, 93, 53, 224, 130, 240, 43, 210, 203, 69,
        176, 249, 71, 217, 175, 149, 77, 51, 16, 132, 83, 212, 52, 199, 183, 5, 133, 95, 140, 160,
        251, 30, 190, 123, 174, 204, 238, 62, 248, 76, 55, 139, 200, 64, 117, 114, 98, 120, 180,
        28, 60, 202, 153, 68, 61, 56, 137, 8, 39, 13, 81, 141, 152, 220, 107, 92, 79, 222, 172,
        198, 197, 127, 89, 235, 72, 36, 231, 22, 54, 215, 126, 233, 34, 167, 145, 178, 37, 29, 96,
        162, 144, 158, 169, 58, 87, 196, 15, 32, 104, 90, 17, 191, 170, 115, 136, 121, 225, 116, 0,
        118, 179, 21, 230, 105, 232, 112, 49, 226, 211, 113, 146, 142, 75, 27, 234, 41, 85, 101,
        14, 7, 252, 148, 131, 151, 103, 247, 91, 31, 245, 159, 124, 250, 18, 166, 255, 143, 208,
        50, 194, 1, 157, 171, 218, 155, 46, 147, 6, 209, 237, 23, 47, 184, 73, 165, 244, 122, 119,
        45, 163, 109, 254, 253, 246, 207, 12, 63, 128, 189, 177, 2, 74, 84, 227, 99, 181, 42, 125,
        192, 100, 106, 134, 110, 24, 239, 35, 236, 188, 205, 154, 20, 150, 186, 111, 216, 94, 173,
        195, 57, 65, 80, 59, 161, 70, 26, 97, 67, 48, 40, 25, 243, 221, 206, 182, 242, 229, 228,
        219, 82, 241, 86, 135, 4, 66, 129, 185, 213, 11, 102, 44, 78, 187, 223, 168, 138, 9, 201,
    ],
    offset_bits: [0x3d98000000000000, 0x3f83060003300000, 0x40380acc04718600],
    draws: 259,
    final_state: [0x17528ed8e1597e33, 0xd4e9921eee2abd06],
    next_word: 0x59422de157cd56ab,
    after_next: [0xa71cdc1b74620187, 0x60f73c335c3bb1cc],
    first_word: 0x0000000000060001,
};

const SEED_0: Fixture = Fixture {
    initial: [0x3564b439cd1e1f16, 0x63cfc62a2b097592],
    permutation: [
        79, 225, 253, 23, 87, 169, 96, 152, 14, 208, 117, 229, 207, 53, 171, 218, 81, 35, 111, 251,
        64, 27, 52, 128, 107, 127, 151, 234, 75, 200, 108, 105, 153, 113, 40, 223, 131, 246, 233,
        73, 162, 158, 186, 103, 102, 202, 147, 101, 11, 57, 205, 62, 210, 126, 55, 221, 135, 204,
        118, 222, 236, 242, 195, 245, 220, 209, 84, 203, 49, 180, 212, 112, 44, 77, 194, 82, 110,
        36, 56, 161, 165, 136, 72, 250, 104, 19, 244, 29, 34, 179, 8, 183, 6, 74, 9, 206, 88, 190,
        216, 191, 174, 232, 193, 124, 177, 109, 247, 89, 98, 32, 80, 42, 13, 93, 46, 144, 148, 239,
        201, 130, 66, 176, 235, 228, 97, 10, 146, 138, 91, 94, 95, 248, 39, 61, 160, 132, 217, 226,
        86, 252, 38, 184, 0, 85, 26, 21, 65, 134, 4, 129, 178, 175, 182, 92, 143, 48, 185, 249,
        192, 2, 213, 237, 154, 188, 159, 170, 54, 142, 141, 76, 7, 41, 133, 45, 22, 18, 168, 15,
        60, 58, 43, 167, 30, 255, 240, 50, 139, 100, 157, 119, 196, 156, 63, 172, 187, 145, 25, 67,
        12, 115, 219, 116, 197, 51, 163, 78, 70, 173, 31, 24, 20, 199, 3, 28, 121, 114, 33, 1, 254,
        215, 214, 17, 140, 37, 47, 137, 241, 166, 68, 189, 120, 198, 125, 83, 231, 181, 69, 227,
        59, 106, 243, 99, 224, 16, 211, 71, 122, 150, 238, 123, 149, 90, 5, 155, 164, 230,
    ],
    offset_bits: [0x40451652447b37a8, 0x406997845ae5d2f8, 0x405013992e09bd2e],
    draws: 259,
    final_state: [0x43597a5aa3724cbd, 0x7ab7b680c0009652],
    next_word: 0xa51041406991c8df,
    after_next: [0x3bd82433ca279c0b, 0xa6372daef39eeccd],
    first_word: 0x2a2ca488f66f517e,
};

const SEED_MINUS_1: Fixture = Fixture {
    initial: [0xfe766ab13afab784, 0x28b159defd9c7fba],
    permutation: [
        252, 56, 234, 185, 218, 82, 223, 85, 170, 70, 118, 54, 136, 172, 140, 49, 24, 29, 173, 155,
        231, 144, 183, 138, 255, 41, 164, 134, 23, 116, 161, 83, 78, 217, 241, 148, 28, 166, 50,
        196, 43, 58, 5, 237, 214, 184, 227, 181, 71, 124, 38, 195, 94, 163, 52, 97, 171, 141, 64,
        30, 210, 77, 200, 151, 93, 188, 202, 246, 153, 139, 108, 121, 112, 131, 176, 254, 4, 147,
        26, 19, 177, 240, 168, 212, 162, 242, 208, 230, 250, 15, 233, 180, 113, 37, 220, 226, 253,
        135, 109, 79, 129, 91, 2, 239, 75, 186, 192, 175, 36, 249, 27, 154, 189, 201, 55, 203, 92,
        225, 18, 128, 59, 142, 158, 22, 35, 86, 95, 8, 25, 194, 99, 20, 74, 103, 73, 235, 110, 114,
        89, 11, 127, 40, 117, 107, 63, 199, 213, 61, 101, 32, 21, 10, 125, 216, 111, 145, 247, 44,
        84, 104, 0, 81, 206, 76, 1, 80, 119, 122, 120, 42, 160, 219, 159, 167, 12, 150, 152, 238,
        60, 67, 13, 178, 193, 198, 88, 137, 45, 207, 16, 149, 174, 31, 3, 87, 7, 205, 65, 9, 102,
        46, 224, 62, 146, 204, 14, 209, 47, 57, 132, 66, 228, 90, 191, 105, 229, 156, 17, 215, 39,
        165, 143, 130, 6, 34, 190, 106, 98, 51, 72, 244, 197, 123, 243, 68, 211, 248, 100, 133,
        232, 251, 96, 69, 221, 53, 33, 245, 182, 187, 157, 236, 169, 179, 126, 48, 222, 115,
    ],
    offset_bits: [0x4060f2db7bf52ee0, 0x406e7e45378ef90b, 0x4065042b65c6d3ee],
    draws: 259,
    final_state: [0xd837a521d9a1047e, 0x616e15945d546bf2],
    next_word: 0x4da4130cba8177c9,
    after_next: [0xa7149e773f36dcce, 0x584f56f8cb959b0b],
    first_word: 0x8796dbdfa97705d3,
};

const FORCED_BOUND_255_REJECTION: Fixture = Fixture {
    initial: [0x20c1c08008080818, 0x20c1c00088081800],
    permutation: [
        0, 1, 3, 4, 29, 178, 135, 123, 150, 43, 198, 205, 54, 163, 167, 129, 22, 243, 133, 41, 125,
        99, 61, 122, 245, 175, 141, 203, 48, 173, 148, 191, 105, 13, 32, 176, 68, 89, 31, 190, 8,
        119, 35, 44, 204, 241, 212, 222, 223, 199, 179, 112, 218, 81, 66, 239, 153, 57, 250, 100,
        78, 174, 152, 221, 51, 90, 168, 225, 201, 75, 166, 114, 169, 226, 253, 113, 93, 188, 184,
        33, 137, 161, 59, 230, 86, 156, 251, 240, 25, 231, 26, 111, 252, 5, 139, 224, 145, 136, 55,
        183, 62, 15, 219, 11, 142, 215, 189, 52, 23, 238, 234, 47, 208, 117, 128, 107, 73, 246,
        237, 194, 232, 87, 115, 200, 162, 132, 38, 121, 126, 247, 76, 63, 177, 36, 10, 164, 2, 146,
        49, 50, 106, 72, 217, 60, 103, 187, 101, 130, 58, 229, 24, 134, 28, 195, 17, 216, 235, 82,
        42, 102, 197, 37, 96, 242, 182, 92, 95, 255, 144, 138, 207, 45, 210, 70, 149, 186, 7, 91,
        181, 71, 185, 39, 80, 74, 228, 79, 97, 206, 131, 34, 147, 6, 236, 248, 165, 77, 12, 27,
        209, 118, 30, 140, 196, 18, 143, 155, 83, 172, 192, 124, 254, 21, 109, 64, 16, 158, 151,
        40, 116, 170, 65, 110, 88, 98, 154, 84, 67, 159, 94, 46, 193, 56, 127, 244, 211, 104, 213,
        180, 249, 202, 214, 14, 85, 19, 220, 171, 157, 160, 9, 108, 53, 69, 233, 120, 20, 227,
    ],
    offset_bits: [0x4040e17050241c44, 0x406084a8a0204402, 0x4021400290200440],
    draws: 260,
    final_state: [0x14111bc1e4534d52, 0x52a97089e01cec44],
    next_word: 0x2ca8a4a257801ac7,
    after_next: [0xb51cca9e110c69b0, 0x8044fa11646b86b4],
    first_word: 0x21c2e0a048388b1f,
};

const RAW_1_2_SECOND_CONSTRUCTION: Fixture = Fixture {
    initial: [0x17528ed8e1597e33, 0xd4e9921eee2abd06],
    permutation: [
        239, 122, 28, 54, 109, 168, 50, 19, 145, 128, 85, 210, 157, 95, 204, 134, 21, 185, 195,
        101, 108, 115, 34, 153, 87, 143, 26, 211, 74, 36, 232, 75, 254, 207, 48, 233, 100, 61, 231,
        151, 55, 45, 52, 98, 225, 220, 223, 164, 144, 203, 130, 43, 148, 33, 158, 194, 226, 206,
        113, 29, 247, 72, 201, 238, 80, 147, 38, 4, 99, 82, 46, 39, 219, 58, 245, 23, 107, 30, 8,
        224, 193, 125, 17, 16, 123, 103, 59, 202, 255, 79, 234, 205, 251, 176, 222, 94, 121, 66,
        208, 192, 218, 221, 135, 119, 217, 81, 155, 190, 9, 146, 246, 240, 20, 40, 104, 53, 248, 7,
        71, 189, 163, 32, 156, 167, 105, 31, 15, 228, 139, 174, 102, 111, 118, 181, 244, 91, 37,
        77, 6, 166, 173, 97, 2, 199, 242, 84, 161, 41, 96, 88, 182, 250, 236, 165, 73, 57, 162,
        116, 149, 13, 129, 114, 51, 227, 188, 27, 117, 35, 18, 47, 253, 235, 12, 198, 169, 172, 3,
        62, 137, 124, 178, 183, 5, 106, 191, 132, 49, 252, 179, 180, 25, 140, 112, 200, 69, 56, 24,
        120, 60, 159, 209, 160, 152, 133, 214, 138, 184, 237, 14, 216, 187, 65, 1, 249, 131, 170,
        22, 92, 86, 212, 215, 126, 68, 229, 0, 70, 241, 142, 230, 141, 63, 10, 175, 76, 78, 127,
        42, 136, 154, 93, 83, 197, 67, 11, 89, 243, 150, 171, 110, 213, 186, 64, 177, 44, 90, 196,
    ],
    offset_bits: [0x4056508b7855f354, 0x406af74faadb6102, 0x40508e9410f18c78],
    draws: 259,
    final_state: [0x1a4c1778944f1e2c, 0x26d288fafec5d005],
    next_word: 0x5b333da270b1a069,
    after_next: [0xf08bfa43815be6b7, 0x26a8ace293c9e9f8],
    first_word: 0x59422de157cd56ab,
};

fn assert_fixture(
    result: &PerlinConstruction,
    random: &mut Xoroshiro128PlusPlus,
    fixture: &Fixture,
) {
    let (permutation, offsets) = result.noise.parts();
    assert_eq!(permutation, fixture.permutation);
    assert_eq!(offsets.map(f64::to_bits), fixture.offset_bits);
    assert_eq!(result.draws, fixture.draws);
    assert_eq!(random.state(), fixture.final_state);
    let mut seen = [false; 256];
    for value in permutation {
        assert!(
            !seen[usize::from(value)],
            "duplicate permutation byte {value}"
        );
        seen[usize::from(value)] = true;
    }
    assert!(seen.into_iter().all(|present| present));
    assert_eq!(random.next_u64(), fixture.next_word);
    assert_eq!(random.state(), fixture.after_next);
}

fn assert_draw_refusal(fixture: &Fixture, credits: usize) -> Result<(), String> {
    let mut random = Xoroshiro128PlusPlus::from_state(fixture.initial[0], fixture.initial[1]);
    let before = random;
    let error = from_xoroshiro(&mut random, credits)
        .err()
        .ok_or_else(|| format!("construction unexpectedly accepted {credits} credits"))?;
    assert_eq!(
        error,
        PerlinConstructionError::Random(RandomError::DrawLimit)
    );
    assert_eq!(random, before, "refusal changed the complete RNG owner");
    assert_eq!(random.state(), fixture.initial);
    assert_eq!(random.next_u64(), fixture.first_word);
    Ok(())
}

#[test]
fn raw_state_full_permutation_offsets_and_exact_next_word() -> Result<(), String> {
    let mut random = Xoroshiro128PlusPlus::from_state(1, 2);
    let result = from_xoroshiro(&mut random, 1024).map_err(|error| format!("{error:?}"))?;
    assert_fixture(&result, &mut random, &RAW_1_2);
    Ok(())
}

#[test]
fn signed_seed_zero_and_negative_one_have_literal_construction_vectors() -> Result<(), String> {
    for (seed, fixture) in [(0, &SEED_0), (-1, &SEED_MINUS_1)] {
        let mut random = Xoroshiro128PlusPlus::from_seed(seed);
        assert_eq!(random.state(), fixture.initial);
        let result = from_xoroshiro(&mut random, fixture.draws)
            .map_err(|error| format!("seed {seed}: {error:?}"))?;
        assert_fixture(&result, &mut random, fixture);
    }
    Ok(())
}

#[test]
fn zero_partial_and_late_budget_refusals_restore_both_words() -> Result<(), String> {
    // This includes failures inside the XYZ draw group, during shuffle, and
    // immediately before its final mandatory bound-one draw.
    for credits in [0, 1, 2, 3, 4, 128, 257, 258] {
        assert_draw_refusal(&RAW_1_2, credits)?;
    }
    Ok(())
}

#[test]
fn exact_259_credit_boundary_includes_last_bound_one_call() -> Result<(), String> {
    assert_draw_refusal(&RAW_1_2, 258)?;
    let mut random = Xoroshiro128PlusPlus::from_state(1, 2);
    let result = from_xoroshiro(&mut random, 259).map_err(|error| format!("{error:?}"))?;
    assert_fixture(&result, &mut random, &RAW_1_2);
    Ok(())
}

#[test]
fn inverse_derived_rejection_consumes_credit_and_rolls_back_whole_construction()
-> Result<(), String> {
    // Inverting four qualified core transitions gives this literal initial state.
    // After three offset words and bound256, the state is [0, 32768]. Its next
    // word is 2^32: unsigned low32 is zero and bound255's rejection threshold is1.
    // The independent worksheet proves exactly one rejection in all256 calls.
    for credits in [0, 3, 4, 5, 6, 258, 259] {
        assert_draw_refusal(&FORCED_BOUND_255_REJECTION, credits)?;
    }
    let fixture = &FORCED_BOUND_255_REJECTION;
    let mut random = Xoroshiro128PlusPlus::from_state(fixture.initial[0], fixture.initial[1]);
    let result = from_xoroshiro(&mut random, 260).map_err(|error| format!("{error:?}"))?;
    assert_fixture(&result, &mut random, fixture);
    Ok(())
}

#[test]
fn consecutive_constructions_continue_owned_state_and_failed_second_can_retry() -> Result<(), String>
{
    let mut random = Xoroshiro128PlusPlus::from_state(1, 2);
    let first = from_xoroshiro(&mut random, 259).map_err(|error| format!("{error:?}"))?;
    assert_eq!(first.noise.parts().0, RAW_1_2.permutation);
    assert_eq!(random.state(), RAW_1_2.final_state);
    let advanced = random;
    let error = from_xoroshiro(&mut random, 258)
        .err()
        .ok_or_else(|| "second construction unexpectedly accepted258 credits".to_owned())?;
    assert_eq!(
        error,
        PerlinConstructionError::Random(RandomError::DrawLimit)
    );
    assert_eq!(random, advanced);
    let second = from_xoroshiro(&mut random, 259).map_err(|error| format!("{error:?}"))?;
    assert_ne!(first.noise.parts(), second.noise.parts());
    assert_eq!(RAW_1_2.final_state, RAW_1_2_SECOND_CONSTRUCTION.initial);
    assert_fixture(&second, &mut random, &RAW_1_2_SECOND_CONSTRUCTION);
    Ok(())
}

#[test]
fn copied_provider_owners_produce_equal_parts_without_shared_state() -> Result<(), String> {
    let mut left = Xoroshiro128PlusPlus::from_seed(-1);
    let mut right = left;
    let left_result = from_xoroshiro(&mut left, 259).map_err(|error| format!("{error:?}"))?;
    let right_result = from_xoroshiro(&mut right, 1024).map_err(|error| format!("{error:?}"))?;
    assert_eq!(left_result.noise.parts(), right_result.noise.parts());
    assert_eq!(left_result.draws, right_result.draws);
    assert_eq!(left, right);
    assert_fixture(&left_result, &mut left, &SEED_MINUS_1);
    assert_eq!(right.state(), SEED_MINUS_1.final_state);
    Ok(())
}

#[test]
fn readonly_parts_are_independent_copies() -> Result<(), String> {
    let mut random = Xoroshiro128PlusPlus::from_state(1, 2);
    let result = from_xoroshiro(&mut random, 259).map_err(|error| format!("{error:?}"))?;
    let state = random;
    let mut copied = result.noise.parts();
    copied.0.swap(0, 1);
    copied.1[0] = -1.0;
    assert_ne!(copied.0, result.noise.parts().0);
    assert_ne!(copied.1[0].to_bits(), result.noise.parts().1[0].to_bits());
    assert_eq!(random, state);
    assert_fixture(&result, &mut random, &RAW_1_2);
    Ok(())
}
