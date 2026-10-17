//! Finite original slice assembly check. No network, registry or disk activation.
use ironleaf_host::{
    gameplay_slice::{GameplayMapping, GameplayReport, GameplaySlice, GameplaySliceLimits},
    slice::{NetworkRefusal, SliceHost},
};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_java::{
    gameplay::{GameplayLimits, Movement, ServerboundGameplay, encode_serverbound},
    gameplay_inventory::InventoryLimits,
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_sim::inventory::ItemId;
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
use std::process::ExitCode;

const USAGE: &str = "Ironleaf original slice assembly\nUsage: ironleaf-host --slice-check\nChecks a fictional in-memory flat slice. Authentication and network gameplay unavailable.";

fn check_slice() -> Result<(), String> {
    // Internal model numbers are fictional. External air0 and stone state/item1
    // are finite source-derived candidates, not complete registry/dimension data.
    let default = BlockState(2);
    let fill = BlockState(9);
    let item = ItemId(23);
    let map = StateRegistryMap::new(
        &[
            StateMapping {
                state: default,
                external_id: 0,
            },
            StateMapping {
                state: fill,
                external_id: 1,
            },
        ],
        MapLimits { maximum_entries: 2 },
    )
    .map_err(|error| format!("original mapping: {error:?}"))?;
    let context = FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 8,
    };
    let staged = initialize_survival_slice(
        FlatSpec {
            position: ChunkPos { x: 0, z: 0 },
            base_y: 0,
            height: 1,
            default_state: default,
            fill_state: fill,
        },
        context,
        &map,
        item,
        FlatLimits {
            maximum_cells: 256,
            maximum_entries: 264,
        },
        &mut FlatCredits {
            cells: 256,
            entries: 256,
        },
    )
    .map_err(|error| format!("original initialization: {error:?}"))?;
    let host = SliceHost::new(staged, context, fill, item)
        .map_err(|error| format!("original assembly: {error:?}"))?;
    if host.network_input(&[]) != Err(NetworkRefusal::AuthenticationUnavailable) {
        return Err("network admission invariant".into());
    }
    let actor = host
        .actor()
        .map_err(|error| format!("original actor: {error:?}"))?;
    let count = actor.inventory.slots()[0].map_or(0, |stack| stack.count());
    let limits = GameplaySliceLimits {
        gameplay: GameplayLimits {
            maximum_payload_bytes: 64,
        },
        inventory: InventoryLimits {
            maximum_payload_bytes: 512,
        },
    };
    let mut gameplay = GameplaySlice::new(
        host,
        GameplayMapping {
            default_state: default,
            fill_state: fill,
            default_id: 0,
            fill_id: 1,
            item,
            item_id: 1,
        },
        limits,
    )
    .map_err(|error| format!("original payload assembly: {error:?}"))?;
    let snapshot = gameplay.pop_output().ok_or("missing initial snapshot")?;
    let selected = gameplay
        .pop_output()
        .ok_or("missing initial selected index")?;
    if snapshot.id != 0x12 || selected.id != 0x6b || gameplay.pop_output().is_some() {
        return Err("initial output plan invariant".into());
    }
    let movement = ServerboundGameplay::Move(Movement {
        position: Some([8.5, 1.0, 8.25]),
        rotation: Some([10.0, 20.0]),
        flags: 0,
    });
    let payload = encode_serverbound(&movement, limits.gameplay)
        .map_err(|error| format!("original movement encoding: {error:?}"))?;
    match gameplay
        .trusted_payload(movement.id(), payload.as_bytes())
        .map_err(|error| format!("original movement routing: {error:?}"))?
    {
        GameplayReport::Movement {
            result: Ok(Some(_)),
            ..
        } => {}
        _ => return Err("original movement model invariant".into()),
    }
    if gameplay.host().position() != [8.5, 1.0, 8.25]
        || gameplay.network_input(&[]) != Err(NetworkRefusal::AuthenticationUnavailable)
    {
        return Err("original gameplay boundary invariant".into());
    }
    println!(
        "Original slice assembled: one chunk, starter items={count}, position={:?}; trusted movement payload applied",
        gameplay.host().position()
    );
    println!(
        "Initial inventory payloads staged; network gameplay refused: authentication unavailable; Java data and coordinate actions unresolved."
    );
    Ok(())
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    if args.next().is_some() {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    }
    match first.as_deref().and_then(|value| value.to_str()) {
        None if first.is_none() => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("--help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("--slice-check") => match check_slice() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("slice assembly refused: {error}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}
