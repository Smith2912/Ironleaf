#![forbid(unsafe_code)]

use ironleaf_java::chunk_semantics::{ChunkGeometry, LIGHT_ARRAY_BYTES};
use ironleaf_java::configuration::{
    ClientInformation, KnownPacks, ServerboundConfiguration,
    encode_serverbound as encode_config_serverbound,
};
use ironleaf_java::configuration_exchange::{
    ConfigurationExchange, ExchangeEvent, ExchangeLimits, ExchangePhase,
};
use ironleaf_java::gameplay::{
    GameplayError, GameplayLimits, ServerboundGameplay, UseItemOn,
    decode_serverbound as decode_gameplay_serverbound,
    encode_serverbound as encode_gameplay_serverbound,
};
use ironleaf_java::gameplay_inventory::{
    InventoryCodecError, InventoryLimits, ItemDataComponent, VANILLA_MAXIMUM_STACK_COUNT,
    VanillaItemStack, decode_vanilla_optional_stack, encode_vanilla_optional_stack,
};
use ironleaf_java::multiplayer_packets::{
    BlockHitResult, CLIENTBOUND_LIGHT_UPDATE_ID, ClientboundMultiplayer, Direction, Hand,
    MultiplayerPacketError, SERVERBOUND_USE_ITEM_ON_ID, ServerboundMultiplayer,
    decode_clientbound_with_geometry, decode_serverbound as decode_mp_serverbound,
    encode_clientbound_with_geometry, encode_serverbound as encode_mp_serverbound,
};
use ironleaf_java::section_wire::{
    BIOME_CELLS, BLOCK_CELLS, DIRECT_BIOME_BITS, DIRECT_BLOCK_BITS, FiniteBlockCatalogue,
    MAX_VANILLA_BIOME_ID, MAX_VANILLA_STATE_ID, MAXIMUM_FINITE_SECTION_BYTES,
    MAXIMUM_FINITE_STATES, MAXIMUM_VANILLA_SECTION_BYTES, SectionError, SectionInput,
    SectionLimits, decode_section_with_catalogue, decode_vanilla_section,
    encode_section_with_catalogue, encode_vanilla_section,
};
use ironleaf_wire::WireError;
use ironleaf_wire::frame::{decode_compressed, encode_compressed};
use ironleaf_wire::primitive::encode_varint;

fn dbg_err<E: core::fmt::Debug>(err: E) -> String {
    format!("{err:?}")
}

fn push_varint(out: &mut Vec<u8>, value: i32) {
    let (buf, len) = encode_varint(value);
    out.extend_from_slice(&buf[..len]);
}

#[test]
fn boundary_state_ids_zero_and_35722_pass_while_35723_and_negative_fail_closed()
-> Result<(), String> {
    assert_eq!(MAX_VANILLA_STATE_ID, 35_722);
    assert_eq!(MAX_VANILLA_BIOME_ID, 66);
    assert_eq!(MAXIMUM_VANILLA_SECTION_BYTES, 8262);

    // 1. SingleValue boundary: 0 and 35_722 roundtrip; 35_723 and -1 fail on encode and decode.
    for state in [0_i32, MAX_VANILLA_STATE_ID] {
        let blocks = [state; BLOCK_CELLS];
        let biomes = [MAX_VANILLA_BIOME_ID; BIOME_CELLS];
        let encoded = encode_vanilla_section(
            SectionInput {
                blocks: &blocks,
                biomes: &biomes,
            },
            if state == 0 { 0 } else { 4096 },
            0,
        )
        .map_err(dbg_err)?;
        let decoded = decode_vanilla_section(&encoded).map_err(dbg_err)?;
        assert_eq!(decoded.blocks, blocks);
        assert_eq!(decoded.biomes, biomes);
    }

    for bad_state in [-1_i32, MAX_VANILLA_STATE_ID + 1, i32::MAX] {
        let mut blocks = [0_i32; BLOCK_CELLS];
        blocks[4095] = bad_state;
        let expected = if bad_state < 0 {
            SectionError::NegativeId
        } else {
            SectionError::UnsupportedBlock
        };
        assert_eq!(
            encode_vanilla_section(
                SectionInput {
                    blocks: &blocks,
                    biomes: &[0; BIOME_CELLS],
                },
                1,
                0,
            ),
            Err(expected)
        );

        // Hand-craft SingleValue wire payload with bad_state and verify decode fails closed.
        let mut raw = vec![0, 0, 0, 0, 0];
        push_varint(&mut raw, bad_state);
        raw.push(0);
        push_varint(&mut raw, 0);
        assert_eq!(decode_vanilla_section(&raw), Err(expected));
    }

    // 2. Direct 16-bit wire payload containing 35_723 or 65_535 in any lane must fail closed.
    let mut direct_blocks = [0_i32; BLOCK_CELLS];
    for (idx, cell) in direct_blocks.iter_mut().enumerate() {
        *cell = if idx < 300 {
            idx as i32
        } else {
            MAX_VANILLA_STATE_ID
        };
    }
    let direct_payload = encode_vanilla_section(
        SectionInput {
            blocks: &direct_blocks,
            biomes: &[0; BIOME_CELLS],
        },
        4095,
        0,
    )
    .map_err(dbg_err)?;
    assert_eq!(direct_payload[4], DIRECT_BLOCK_BITS);

    // Corrupt lane 3 of the last u64 word in direct blocks (word offset = 4 + 1 + 1023*8) to 35_723.
    let mut bad_direct_35723 = direct_payload.clone();
    let last_word_offset = 4 + 1 + 1023 * 8;
    let mut word = u64::from_be_bytes([
        bad_direct_35723[last_word_offset],
        bad_direct_35723[last_word_offset + 1],
        bad_direct_35723[last_word_offset + 2],
        bad_direct_35723[last_word_offset + 3],
        bad_direct_35723[last_word_offset + 4],
        bad_direct_35723[last_word_offset + 5],
        bad_direct_35723[last_word_offset + 6],
        bad_direct_35723[last_word_offset + 7],
    ]);
    word = (word & !(0xffff_u64 << 48)) | (35_723_u64 << 48);
    bad_direct_35723[last_word_offset..last_word_offset + 8].copy_from_slice(&word.to_be_bytes());
    assert_eq!(
        decode_vanilla_section(&bad_direct_35723),
        Err(SectionError::UnsupportedBlock)
    );

    // Also corrupt lane 0 to 0xffff (65_535).
    let mut bad_direct_65535 = direct_payload;
    let mut word0 = u64::from_be_bytes([
        bad_direct_65535[5],
        bad_direct_65535[6],
        bad_direct_65535[7],
        bad_direct_65535[8],
        bad_direct_65535[9],
        bad_direct_65535[10],
        bad_direct_65535[11],
        bad_direct_65535[12],
    ]);
    word0 |= 0xffff_u64;
    bad_direct_65535[5..13].copy_from_slice(&word0.to_be_bytes());
    assert_eq!(
        decode_vanilla_section(&bad_direct_65535),
        Err(SectionError::UnsupportedBlock)
    );

    Ok(())
}

#[test]
fn indirect_256_to_direct_257_transition_and_biome_67_bounds() -> Result<(), String> {
    // Exactly 256 distinct block states -> 8-bit Indirect (palette length 256).
    let blocks_256: [i32; BLOCK_CELLS] = core::array::from_fn(|i| (i % 256) as i32);
    let enc_256 = encode_vanilla_section(
        SectionInput {
            blocks: &blocks_256,
            biomes: &[0; BIOME_CELLS],
        },
        4080,
        0,
    )
    .map_err(dbg_err)?;
    assert_eq!(enc_256[4], 8);
    let dec_256 = decode_vanilla_section(&enc_256).map_err(dbg_err)?;
    assert_eq!(dec_256.blocks, blocks_256);

    // Also test 256 high IDs (35_467..=35_722) to confirm 3-byte VarInt palette entries stay bounded.
    let blocks_256_high: [i32; BLOCK_CELLS] =
        core::array::from_fn(|i| MAX_VANILLA_STATE_ID - 255 + (i % 256) as i32);
    let enc_256_high = encode_vanilla_section(
        SectionInput {
            blocks: &blocks_256_high,
            biomes: &[0; BIOME_CELLS],
        },
        4096,
        0,
    )
    .map_err(dbg_err)?;
    assert_eq!(enc_256_high[4], 8);
    assert!(enc_256_high.len() <= MAXIMUM_VANILLA_SECTION_BYTES);
    let dec_256_high = decode_vanilla_section(&enc_256_high).map_err(dbg_err)?;
    assert_eq!(dec_256_high.blocks, blocks_256_high);

    // Exactly 257 distinct block states -> 16-bit Direct (0 palette bytes + 8192 data bytes).
    let blocks_257: [i32; BLOCK_CELLS] = core::array::from_fn(|i| (i % 257) as i32);
    let enc_257 = encode_vanilla_section(
        SectionInput {
            blocks: &blocks_257,
            biomes: &[0; BIOME_CELLS],
        },
        4080,
        0,
    )
    .map_err(dbg_err)?;
    assert_eq!(enc_257[4], DIRECT_BLOCK_BITS);
    // 4 header + 1 block bits + 8192 block data + 2 biome SingleValue(0) = 8199 bytes
    assert_eq!(enc_257.len(), 4 + 1 + 8192 + 2);
    let dec_257 = decode_vanilla_section(&enc_257).map_err(dbg_err)?;
    assert_eq!(dec_257.blocks, blocks_257);

    // Biomes: 8 distinct -> 3-bit Indirect; 9 distinct -> 7-bit Direct; 67 distinct (0..=66) ok; 67 rejected.
    let biomes_8: [i32; BIOME_CELLS] = core::array::from_fn(|i| (i % 8) as i32);
    let enc_b8 = encode_vanilla_section(
        SectionInput {
            blocks: &[0; BLOCK_CELLS],
            biomes: &biomes_8,
        },
        0,
        0,
    )
    .map_err(dbg_err)?;
    assert_eq!(enc_b8[6], 3);
    assert_eq!(
        decode_vanilla_section(&enc_b8).map_err(dbg_err)?.biomes,
        biomes_8
    );

    let biomes_9: [i32; BIOME_CELLS] = core::array::from_fn(|i| (i % 9) as i32);
    let enc_b9 = encode_vanilla_section(
        SectionInput {
            blocks: &[0; BLOCK_CELLS],
            biomes: &biomes_9,
        },
        0,
        0,
    )
    .map_err(dbg_err)?;
    assert_eq!(enc_b9[6], DIRECT_BIOME_BITS);
    assert_eq!(enc_b9.len(), 4 + 2 + 1 + 64);
    assert_eq!(
        decode_vanilla_section(&enc_b9).map_err(dbg_err)?.biomes,
        biomes_9
    );

    let biomes_67: [i32; BIOME_CELLS] = core::array::from_fn(|i| (i % 67) as i32);
    let enc_b67 = encode_vanilla_section(
        SectionInput {
            blocks: &[0; BLOCK_CELLS],
            biomes: &biomes_67,
        },
        0,
        0,
    )
    .map_err(dbg_err)?;
    assert_eq!(
        decode_vanilla_section(&enc_b67).map_err(dbg_err)?.biomes,
        biomes_67
    );

    // Out-of-range biome ID 67 and -1 fail on encode and decode (SingleValue + Direct).
    for bad_biome in [-1_i32, MAX_VANILLA_BIOME_ID + 1] {
        let mut bad_biomes = [0_i32; BIOME_CELLS];
        bad_biomes[63] = bad_biome;
        let expected = if bad_biome < 0 {
            SectionError::NegativeId
        } else {
            SectionError::UnsupportedBlock
        };
        assert_eq!(
            encode_vanilla_section(
                SectionInput {
                    blocks: &[0; BLOCK_CELLS],
                    biomes: &bad_biomes,
                },
                0,
                0,
            ),
            Err(expected)
        );
    }

    // Corrupt word 0 lane 0 of 7-bit Direct biomes to 67.
    let mut bad_b67_direct = enc_b67.clone();
    bad_b67_direct[14] = (bad_b67_direct[14] & !0x7f) | 67;
    assert_eq!(
        decode_vanilla_section(&bad_b67_direct),
        Err(SectionError::UnsupportedBlock)
    );

    // Corrupt padding bit 63 in word 0 of 7-bit Direct biomes (9*7 = 63 used bits, bit 63 must be 0).
    let mut bad_b67_pad_word0 = enc_b67;
    bad_b67_pad_word0[7] |= 0x80;
    assert_eq!(
        decode_vanilla_section(&bad_b67_pad_word0),
        Err(SectionError::Padding)
    );

    Ok(())
}

#[test]
fn corrupted_truncated_varints_bad_bits_and_oversized_payloads_rejected_without_panic()
-> Result<(), String> {
    // Empty and truncated headers
    for len in 0..4 {
        assert_eq!(
            decode_vanilla_section(&vec![0_u8; len]),
            Err(SectionError::Wire(WireError::Incomplete))
        );
    }

    // Invalid counts (-1, 4097)
    assert_eq!(
        decode_vanilla_section(&[0xff, 0xff, 0, 0, 0, 0, 0, 0]),
        Err(SectionError::Count)
    );
    assert_eq!(
        decode_vanilla_section(&[0x10, 0x01, 0, 0, 0, 0, 0, 0]),
        Err(SectionError::Count)
    );
    assert_eq!(
        decode_vanilla_section(&[0, 0, 0x10, 0x01, 0, 0, 0, 0]),
        Err(SectionError::Count)
    );

    // Non-canonical VarInt [0x80, 0x00] and truncated VarInt [0x80] and 6-byte VarInt
    assert_eq!(
        decode_vanilla_section(&[0, 0, 0, 0, 0, 0x80, 0x00, 0, 0]),
        Err(SectionError::NonCanonical)
    );
    assert_eq!(
        decode_vanilla_section(&[0, 0, 0, 0, 0, 0x80]),
        Err(SectionError::Wire(WireError::Incomplete))
    );
    assert_eq!(
        decode_vanilla_section(&[0, 0, 0, 0, 0, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01]),
        Err(SectionError::Wire(WireError::VarIntTooLong))
    );

    // Unsupported bit widths for blocks (1..=3, 9..=15, 17..=255)
    for bad_bits in [1_u8, 2, 3, 9, 12, 15, 17, 255] {
        assert_eq!(
            decode_vanilla_section(&[0, 0, 0, 0, bad_bits]),
            Err(SectionError::UnsupportedBits)
        );
    }

    // Unsupported bit widths for biomes (4, 5, 6, 8, 16)
    for bad_biome_bits in [4_u8, 5, 6, 8, 16] {
        assert_eq!(
            decode_vanilla_section(&[0, 0, 0, 0, 0, 0, bad_biome_bits]),
            Err(SectionError::UnsupportedBits)
        );
    }

    // Indirect palette length 0 or > 1<<bits or > 256
    assert_eq!(
        decode_vanilla_section(&[0, 0, 0, 0, 4, 0]),
        Err(SectionError::PaletteLimit)
    );
    assert_eq!(
        decode_vanilla_section(&[0, 0, 0, 0, 4, 17]),
        Err(SectionError::PaletteLimit)
    );
    assert_eq!(
        decode_vanilla_section(&[0, 0, 0, 0, 8, 0x81, 0x02]),
        Err(SectionError::PaletteLimit)
    );

    // Duplicate palette ID
    assert_eq!(
        decode_vanilla_section(&[0, 0, 0, 0, 4, 2, 5, 5]),
        Err(SectionError::DuplicateId)
    );

    // Palette index >= palette.len() in 4-bit indirect block payload
    let mut bad_idx = vec![0, 0, 0, 0, 4, 2, 0, 1];
    let mut first_word = [0_u8; 8];
    first_word[7] = 0x02; // lane 0 = palette index 2 (>= len 2)
    bad_idx.extend_from_slice(&first_word);
    bad_idx.extend(core::iter::repeat_n(0_u8, 255 * 8));
    bad_idx.extend_from_slice(&[0, 0]);
    assert_eq!(
        decode_vanilla_section(&bad_idx),
        Err(SectionError::PaletteIndex)
    );

    // Non-zero padding in 5-bit indirect blocks (64/5 = 12 lanes/word -> bits 60..64 unused)
    let blocks_17: [i32; BLOCK_CELLS] = core::array::from_fn(|i| (i % 17) as i32);
    let mut enc_5bit = encode_vanilla_section(
        SectionInput {
            blocks: &blocks_17,
            biomes: &[0; BIOME_CELLS],
        },
        4096,
        0,
    )
    .map_err(dbg_err)?;
    assert_eq!(enc_5bit[4], 5);
    // Word 0 starts at 4 + 1 (bits) + 1 (len=17) + 17 (1-byte VarInts) = 23.
    enc_5bit[23] |= 0x80; // bit 63 of word 0
    assert_eq!(
        decode_vanilla_section(&enc_5bit),
        Err(SectionError::Padding)
    );

    // Trailing payload byte after valid section
    let mut trailing = vec![0, 0, 0, 0, 0, 0, 0, 0, 0x01];
    assert_eq!(
        decode_vanilla_section(&trailing),
        Err(SectionError::TrailingPayload)
    );
    trailing.truncate(8);
    assert!(decode_vanilla_section(&trailing).is_ok());

    // Oversized payloads (MAXIMUM_VANILLA_SECTION_BYTES + 1 and 1_000_000 bytes)
    let oversized_one = vec![0_u8; MAXIMUM_VANILLA_SECTION_BYTES + 1];
    assert_eq!(
        decode_vanilla_section(&oversized_one),
        Err(SectionError::ByteLimit)
    );
    let oversized_huge = vec![0xff_u8; 1_000_000];
    assert_eq!(
        decode_vanilla_section(&oversized_huge),
        Err(SectionError::ByteLimit)
    );

    Ok(())
}

#[test]
fn legacy_finite_catalogue_remains_backward_compatible() -> Result<(), String> {
    assert_eq!(MAXIMUM_FINITE_STATES, 256);
    assert_eq!(MAXIMUM_FINITE_SECTION_BYTES, 5456);

    let ids: [i32; 256] = core::array::from_fn(|i| i as i32);
    let catalogue = FiniteBlockCatalogue::new(0, &ids).map_err(dbg_err)?;
    let blocks: [i32; BLOCK_CELLS] = core::array::from_fn(|i| (i % 256) as i32);
    let biomes: [i32; BIOME_CELLS] = core::array::from_fn(|i| (i % 8) as i32);
    let limits = SectionLimits {
        maximum_bytes: 8192,
        maximum_cells: 4160,
        maximum_comparisons: catalogue.comparison_ceiling(),
    };
    let encoded = encode_section_with_catalogue(
        SectionInput {
            blocks: &blocks,
            biomes: &biomes,
        },
        &catalogue,
        limits,
    )
    .map_err(dbg_err)?;
    let decoded = decode_section_with_catalogue(&encoded, &catalogue, limits).map_err(dbg_err)?;
    assert_eq!(decoded.blocks, blocks);
    assert_eq!(decoded.biomes, biomes);
    Ok(())
}

#[test]
fn vanilla_item_stack_nesting_depth_and_bounds_fail_closed() -> Result<(), String> {
    // Deeply nested Container stacks (> MAX_NESTED_STACK_DEPTH = 4) must fail closed on encode & decode.
    let mut stack = VanillaItemStack {
        count: 1,
        item_id: 1,
        added_components: Vec::new(),
        removed_components: Vec::new(),
    };
    for _ in 0..5 {
        stack = VanillaItemStack {
            count: 1,
            item_id: 500,
            added_components: vec![ItemDataComponent::Container(vec![Some(stack)])],
            removed_components: Vec::new(),
        };
    }
    let limits = InventoryLimits::vanilla_extended();
    assert_eq!(
        encode_vanilla_optional_stack(Some(&stack), limits),
        Err(InventoryCodecError::ComponentPatch)
    );

    // Out-of-range stack count (VANILLA_MAXIMUM_STACK_COUNT + 1 = 100) rejected on encode & decode.
    let over_count = VanillaItemStack {
        count: VANILLA_MAXIMUM_STACK_COUNT + 1,
        item_id: 1,
        added_components: Vec::new(),
        removed_components: Vec::new(),
    };
    assert_eq!(
        encode_vanilla_optional_stack(Some(&over_count), limits),
        Err(InventoryCodecError::StackCount)
    );
    // Wire bytes: count=100, item_id=1, added=0, removed=0
    assert_eq!(
        decode_vanilla_optional_stack(&[100, 1, 0, 0], limits),
        Err(InventoryCodecError::StackCount)
    );

    // Non-canonical VarInt count [0x80, 0x00] rejected without panic.
    assert_eq!(
        decode_vanilla_optional_stack(&[0x80, 0x00], limits),
        Err(InventoryCodecError::NonCanonical)
    );

    Ok(())
}

#[test]
fn light_update_geometry_overworld_26_vs_nether_end_18_roundtrip_and_mask_bounds()
-> Result<(), String> {
    let overworld_geom = ChunkGeometry::new(-64, 384).map_err(dbg_err)?;
    let nether_end_geom = ChunkGeometry::new(0, 256).map_err(dbg_err)?;

    assert_eq!(overworld_geom.sections(), 24);
    assert_eq!(nether_end_geom.sections(), 16);

    // 1. Overworld full 26-layer boundaries (bits 0..=25) and layer 20 (`1 << 20`) roundtrip cleanly.
    let overworld_layer_20 = ClientboundMultiplayer::LightUpdate {
        chunk_x: -3,
        chunk_z: 7,
        sky_y_mask: (1 << 20) | (1 << 25),
        block_y_mask: 1 << 0,
        empty_sky_y_mask: 1 << 1,
        empty_block_y_mask: 1 << 24,
        sky_updates: vec![vec![0xAB; LIGHT_ARRAY_BYTES], vec![0xFF; LIGHT_ARRAY_BYTES]],
        block_updates: vec![vec![0x12; LIGHT_ARRAY_BYTES]],
    };
    let overworld_bytes =
        encode_clientbound_with_geometry(&overworld_layer_20, overworld_geom).map_err(dbg_err)?;
    let overworld_decoded = decode_clientbound_with_geometry(
        CLIENTBOUND_LIGHT_UPDATE_ID,
        &overworld_bytes,
        overworld_geom,
    )
    .map_err(dbg_err)?;
    assert_eq!(overworld_decoded, overworld_layer_20);

    // 2. Nether/End 18-layer boundaries (bits 0..=17) roundtrip cleanly.
    let nether_end_boundary = ClientboundMultiplayer::LightUpdate {
        chunk_x: 2,
        chunk_z: -5,
        sky_y_mask: 1 << 17,
        block_y_mask: 1 << 0,
        empty_sky_y_mask: 1 << 0,
        empty_block_y_mask: 1 << 17,
        sky_updates: vec![vec![0x55; LIGHT_ARRAY_BYTES]],
        block_updates: vec![vec![0x7E; LIGHT_ARRAY_BYTES]],
    };
    let nether_end_bytes =
        encode_clientbound_with_geometry(&nether_end_boundary, nether_end_geom).map_err(dbg_err)?;
    let nether_end_decoded = decode_clientbound_with_geometry(
        CLIENTBOUND_LIGHT_UPDATE_ID,
        &nether_end_bytes,
        nether_end_geom,
    )
    .map_err(dbg_err)?;
    assert_eq!(nether_end_decoded, nether_end_boundary);

    // 3. Fail-closed bitmask bounds:
    // `1 << 20` (and `1 << 18`) must be accepted in Overworld (26 layers) and rejected in Nether/End (18 layers)
    // on BOTH encode and decode, across all four masks.
    let overworld_only_20 = ClientboundMultiplayer::LightUpdate {
        chunk_x: 0,
        chunk_z: 0,
        sky_y_mask: 1 << 20,
        block_y_mask: 0,
        empty_sky_y_mask: 0,
        empty_block_y_mask: 0,
        sky_updates: vec![vec![0x33; LIGHT_ARRAY_BYTES]],
        block_updates: Vec::new(),
    };
    assert_eq!(
        encode_clientbound_with_geometry(&overworld_only_20, nether_end_geom),
        Err(MultiplayerPacketError::InvalidScalar)
    );
    let ow_20_wire =
        encode_clientbound_with_geometry(&overworld_only_20, overworld_geom).map_err(dbg_err)?;
    assert_eq!(
        decode_clientbound_with_geometry(CLIENTBOUND_LIGHT_UPDATE_ID, &ow_20_wire, nether_end_geom),
        Err(MultiplayerPacketError::InvalidScalar)
    );
    assert_eq!(
        decode_clientbound_with_geometry(CLIENTBOUND_LIGHT_UPDATE_ID, &ow_20_wire, overworld_geom)
            .map_err(dbg_err)?,
        overworld_only_20
    );

    // Layer 18 (first out-of-range bit for 18-layer Nether/End) on empty_block_y_mask must also fail closed.
    let nether_empty_oob = ClientboundMultiplayer::LightUpdate {
        chunk_x: 1,
        chunk_z: 1,
        sky_y_mask: 0,
        block_y_mask: 0,
        empty_sky_y_mask: 0,
        empty_block_y_mask: 1 << 18,
        sky_updates: Vec::new(),
        block_updates: Vec::new(),
    };
    assert_eq!(
        encode_clientbound_with_geometry(&nether_empty_oob, nether_end_geom),
        Err(MultiplayerPacketError::InvalidScalar)
    );
    let ow_18_wire =
        encode_clientbound_with_geometry(&nether_empty_oob, overworld_geom).map_err(dbg_err)?;
    assert_eq!(
        decode_clientbound_with_geometry(CLIENTBOUND_LIGHT_UPDATE_ID, &ow_18_wire, nether_end_geom),
        Err(MultiplayerPacketError::InvalidScalar)
    );

    // Layer 26 (first out-of-range bit for 26-layer Overworld) must fail closed on Overworld encode.
    let overworld_oob_26 = ClientboundMultiplayer::LightUpdate {
        chunk_x: 0,
        chunk_z: 0,
        sky_y_mask: 1 << 26,
        block_y_mask: 0,
        empty_sky_y_mask: 0,
        empty_block_y_mask: 0,
        sky_updates: vec![vec![0x00; LIGHT_ARRAY_BYTES]],
        block_updates: Vec::new(),
    };
    assert_eq!(
        encode_clientbound_with_geometry(&overworld_oob_26, overworld_geom),
        Err(MultiplayerPacketError::InvalidScalar)
    );

    Ok(())
}

#[test]
fn configuration_exchange_receive_compressed_client_information_and_custom_payload()
-> Result<(), String> {
    let limits = ExchangeLimits::vanilla_full();
    let threshold = 16_usize;
    let mut exchange = ConfigurationExchange::new_core_profile(limits)
        .map_err(dbg_err)?
        .with_full_vanilla_runtime_additions()
        .map_err(dbg_err)?
        .with_compression_threshold(threshold)
        .map_err(dbg_err)?;
    assert_eq!(exchange.compression_threshold(), Some(threshold));
    assert_eq!(exchange.phase(), ExchangePhase::SendingOffer);

    let offer = exchange
        .peek_output()
        .ok_or_else(|| "missing compressed offer".to_owned())?
        .to_vec();
    let offer_pkt = decode_compressed(&offer, threshold, limits.frame)
        .map_err(dbg_err)?
        .ok_or_else(|| "incomplete compressed offer".to_owned())?;
    assert_eq!(offer_pkt.id, 0x0f);
    exchange.consume_written(offer.len()).map_err(dbg_err)?;
    assert_eq!(exchange.phase(), ExchangePhase::AwaitKnownPacks);

    // 1. Compressed ClientInformation (>= threshold=16 bytes) -> OwnedClientInformation via receive().
    let ci = ClientInformation {
        language: "en_us_lang_test",
        view_distance: 12,
        chat_visibility: 0,
        chat_colors: true,
        model_customization: 0x7f,
        main_hand: 1,
        text_filtering: false,
        allows_listing: true,
        particles: 0,
    };
    let ci_payload = encode_config_serverbound(
        &ServerboundConfiguration::ClientInformation(ci),
        limits.simple,
    )
    .map_err(dbg_err)?;
    assert!(
        ci_payload.len() >= threshold,
        "ClientInformation payload should reach compression threshold"
    );
    let ci_frame = encode_compressed(0, &ci_payload, threshold, limits.frame).map_err(dbg_err)?;
    let ci_step = exchange
        .receive(&ci_frame)
        .map_err(dbg_err)?
        .ok_or_else(|| "incomplete compressed ClientInformation".to_owned())?;
    assert_eq!(ci_step.consumed, ci_frame.len());
    assert!(matches!(
        ci_step.event,
        ExchangeEvent::OwnedClientInformation(_)
    ));
    assert_eq!(ci_step.event.as_client_information(), Some(ci));
    assert_eq!(exchange.phase(), ExchangePhase::AwaitKnownPacks);

    // 2. Compressed CustomPayload (>= threshold=16 bytes) -> OwnedCustomPayload via receive().
    let brand_bytes = b"ironleaf-compressed-custom-payload-exceeding-threshold-bytes-12345";
    let cp_payload = encode_config_serverbound(
        &ServerboundConfiguration::CustomPayload {
            identifier: "minecraft:brand",
            payload: brand_bytes,
        },
        limits.simple,
    )
    .map_err(dbg_err)?;
    assert!(cp_payload.len() >= threshold);
    let cp_frame = encode_compressed(2, &cp_payload, threshold, limits.frame).map_err(dbg_err)?;
    let cp_step = exchange
        .receive(&cp_frame)
        .map_err(dbg_err)?
        .ok_or_else(|| "incomplete compressed CustomPayload".to_owned())?;
    assert_eq!(cp_step.consumed, cp_frame.len());
    assert!(matches!(
        cp_step.event,
        ExchangeEvent::OwnedCustomPayload { .. }
    ));
    assert_eq!(
        cp_step.event.as_custom_payload(),
        Some(("minecraft:brand", brand_bytes.as_slice()))
    );

    // 3. Below-threshold CustomPayload while compression is enabled -> borrowed CustomPayload.
    let small_payload = encode_config_serverbound(
        &ServerboundConfiguration::CustomPayload {
            identifier: "a:b",
            payload: b"ok",
        },
        limits.simple,
    )
    .map_err(dbg_err)?;
    assert!(1 + small_payload.len() < threshold);
    let small_frame =
        encode_compressed(2, &small_payload, threshold, limits.frame).map_err(dbg_err)?;
    let small_step = exchange
        .receive(&small_frame)
        .map_err(dbg_err)?
        .ok_or_else(|| "incomplete uncompressed-with-threshold CustomPayload".to_owned())?;
    assert!(matches!(
        small_step.event,
        ExchangeEvent::CustomPayload {
            identifier: "a:b",
            payload: b"ok"
        }
    ));

    // Complete handshake using receive() for KnownPacks + FinishAcknowledged under compression.
    let kp_bytes = b"\x01\x09minecraft\x04core\x0426.3";
    let kp = KnownPacks::from_encoded(kp_bytes, 1).map_err(dbg_err)?;
    let kp_payload =
        encode_config_serverbound(&ServerboundConfiguration::KnownPacks(kp), limits.simple)
            .map_err(dbg_err)?;
    let kp_frame = encode_compressed(7, &kp_payload, threshold, limits.frame).map_err(dbg_err)?;
    let kp_step = exchange
        .receive(&kp_frame)
        .map_err(dbg_err)?
        .ok_or_else(|| "incomplete KnownPacks".to_owned())?;
    assert_eq!(kp_step.event, ExchangeEvent::KnownPacksAccepted);
    assert_eq!(exchange.phase(), ExchangePhase::SendingDataAndFinish);

    while let Some(chunk) = exchange.peek_output() {
        let len = chunk.len();
        exchange.consume_written(len).map_err(dbg_err)?;
    }
    assert_eq!(exchange.phase(), ExchangePhase::AwaitFinishAck);

    let ack_frame = encode_compressed(3, &[], threshold, limits.frame).map_err(dbg_err)?;
    let ack_step = exchange
        .receive(&ack_frame)
        .map_err(dbg_err)?
        .ok_or_else(|| "incomplete FinishAcknowledged".to_owned())?;
    assert_eq!(ack_step.event, ExchangeEvent::FinishAcknowledged);
    assert_eq!(exchange.phase(), ExchangePhase::CandidateComplete);

    Ok(())
}

#[test]
fn use_item_on_0x42_accepts_mc_bounds_outside_unit_and_rejects_out_of_range() -> Result<(), String>
{
    let gp_limits = GameplayLimits::default_bounds();

    // 1. Gameplay codec (0x42): MC 26.3 allows relative_hit in [-0.5, 1.5] (|v - 0.5| < 1.0000001).
    for valid_hit in [
        [-0.5_f32, 0.5, 1.5],
        [-0.25, 1.25, -0.0],
        [1.499_999, -0.499_999, 1.0],
    ] {
        let pkt = ServerboundGameplay::UseItemOn(UseItemOn {
            hand: 0,
            packed_position: 0,
            face: 1,
            relative_hit: valid_hit,
            inside: false,
            world_border_hit: false,
            sequence: 12,
        });
        assert_eq!(pkt.id(), 0x42);
        let enc = encode_gameplay_serverbound(&pkt, gp_limits).map_err(dbg_err)?;
        let dec = decode_gameplay_serverbound(0x42, enc.as_bytes(), gp_limits).map_err(dbg_err)?;
        assert_eq!(dec, pkt);
    }

    // Values outside [-0.5, 1.5] (or non-finite) must fail closed with HitOutsideUnit / NonFiniteHit.
    for (bad_coord, expected_err) in [
        (-0.500_001_f32, GameplayError::HitOutsideUnit),
        (1.500_001_f32, GameplayError::HitOutsideUnit),
        (-2.0_f32, GameplayError::HitOutsideUnit),
        (3.0_f32, GameplayError::HitOutsideUnit),
        (f32::NAN, GameplayError::NonFiniteHit),
        (f32::INFINITY, GameplayError::NonFiniteHit),
    ] {
        for axis in 0..3 {
            let mut hit = [0.5_f32; 3];
            hit[axis] = bad_coord;
            let bad_pkt = ServerboundGameplay::UseItemOn(UseItemOn {
                hand: 1,
                packed_position: 0,
                face: 2,
                relative_hit: hit,
                inside: false,
                world_border_hit: false,
                sequence: 1,
            });
            assert_eq!(
                encode_gameplay_serverbound(&bad_pkt, gp_limits).err(),
                Some(expected_err)
            );

            // Craft raw wire payload and verify decode_serverbound rejects it too.
            let mut raw = vec![1_u8]; // hand=1
            raw.extend_from_slice(&0_i64.to_be_bytes()); // packed_position
            raw.push(2_u8); // face=2
            for coord in hit {
                raw.extend_from_slice(&coord.to_bits().to_be_bytes());
            }
            raw.push(0); // inside
            raw.push(0); // world_border_hit
            raw.push(1); // sequence
            assert_eq!(
                decode_gameplay_serverbound(0x42, &raw, gp_limits),
                Err(expected_err)
            );
        }
    }

    // 2. Multiplayer Play codec (0x42): roundtrips outside-[0.0, 1.0] hit coordinates cleanly.
    let mp_pkt = ServerboundMultiplayer::UseItemOn {
        hand: Hand::Main,
        hit: BlockHitResult {
            block_pos: [10, 64, -5],
            direction: Direction::Up,
            location: [-0.25, 1.25, 1.5],
            inside: false,
            world_border: false,
        },
        sequence: 9,
    };
    assert_eq!(mp_pkt.id(), SERVERBOUND_USE_ITEM_ON_ID);
    assert_eq!(SERVERBOUND_USE_ITEM_ON_ID, 0x42);
    let mp_bytes = encode_mp_serverbound(&mp_pkt).map_err(dbg_err)?;
    let mp_decoded = decode_mp_serverbound(0x42, &mp_bytes).map_err(dbg_err)?;
    assert_eq!(mp_decoded, mp_pkt);

    Ok(())
}
