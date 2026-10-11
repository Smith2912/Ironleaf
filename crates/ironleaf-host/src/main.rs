//! Finite original slice assembly check. No network, registry or disk activation.
use ironleaf_host::slice::{NetworkRefusal, SliceHost};
use ironleaf_integration::{
    flat_initialization::FlatContext,
    section_projection::{MapLimits, StateMapping, StateRegistryMap},
    survival_slice::initialize_survival_slice,
};
use ironleaf_model::{BlockState, ChunkPos};
use ironleaf_sim::inventory::ItemId;
use ironleaf_world::flat::{FlatCredits, FlatLimits, FlatSpec};
use std::process::ExitCode;

const USAGE: &str = "Ironleaf original slice assembly\nUsage: ironleaf-host --slice-check\nChecks a fictional in-memory flat slice. Authentication and network gameplay unavailable.";

fn check_slice() -> Result<(), String> {
    // These deliberately fictional original numbers are never Java registry IDs.
    let default = BlockState(2);
    let fill = BlockState(9);
    let item = ItemId(23);
    let map = StateRegistryMap::new(
        &[
            StateMapping {
                state: default,
                external_id: 17,
            },
            StateMapping {
                state: fill,
                external_id: 29,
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
    println!(
        "Original slice assembled: one chunk, starter items={count}, position={:?}",
        host.position()
    );
    println!(
        "Network gameplay refused: authentication unavailable; Java data and action layouts unresolved."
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
