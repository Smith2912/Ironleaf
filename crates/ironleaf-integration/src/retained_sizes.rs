//! Compile-time authored value-width budgets; not allocator or compiler-stack bounds.
use core::mem::size_of;

use crate::{
    actors::{ActorAdmissionError, PreparedActorDebit},
    edit_owner::StagedEditorEdit,
    generation_jobs::{GenerationFinishBlocked, GenerationSchedulerBuildError},
    item_placement::{
        ItemPlacementFailure, ItemPlacementIntent, ItemPlacementProposal, ItemPlacementReport,
    },
    item_placement_queue::{
        ItemAttemptError, MAXIMUM_QUEUED_ITEM_PLACEMENTS, QueuedItemPlacementResult,
    },
    lifecycle::FinishBlocked,
    occupied_placement::{OccupiedPlacementFailure, OccupiedPlacementProposal},
    placement::{PlacementFailure, PlacementProposal},
    resident_interactions::{InteractionBuildError, InteractionFinishBlocked, PreparedInteraction},
    session::{PreparedSessionEdit, SessionCommandResult, SessionFinishBlocked},
};

pub const MAXIMUM_RETAINED_VALUE_BYTES: usize = 1024;
pub const MAXIMUM_FIXED_OBJECT_PAYLOAD_BYTES: usize = 16 * 1024;
pub const MAXIMUM_QUEUE_RESULT_PAYLOAD_BYTES: usize = 256 * 1024;
pub const MAXIMUM_PENDING_INTENT_PAYLOAD_BYTES: usize = 32 * 1024;

macro_rules! retained_values {
    ($($name:literal => $ty:ty),+ $(,)?) => {
        pub const RETAINED_SIZE_COUNT: usize = [$($name),+].len();
        pub const RETAINED_SIZE_NAMES: [&str; RETAINED_SIZE_COUNT] = [$($name),+];
        const VALUE_SIZES: [usize; RETAINED_SIZE_COUNT] = [$(size_of::<$ty>()),+];
        // A normal immutable static permits compiler-output inspection without
        // executing a helper, adding export attributes or exposing private types.
        pub static RETAINED_SIZES: [usize; RETAINED_SIZE_COUNT] = VALUE_SIZES;
        $(const _: () = assert!(size_of::<$ty>() <= MAXIMUM_RETAINED_VALUE_BYTES);)+
    };
}

retained_values! {
    "ActorAdmissionError" => ActorAdmissionError,
    "FinishBlocked" => FinishBlocked,
    "SessionFinishBlocked" => SessionFinishBlocked,
    "GenerationSchedulerBuildError" => GenerationSchedulerBuildError,
    "GenerationFinishBlocked" => GenerationFinishBlocked,
    "InteractionBuildError" => InteractionBuildError,
    "InteractionFinishBlocked" => InteractionFinishBlocked,
    "PlacementProposal" => PlacementProposal<'static>,
    "PlacementFailure" => PlacementFailure<'static>,
    "ItemPlacementProposal" => ItemPlacementProposal<'static>,
    "ItemPlacementFailure" => ItemPlacementFailure<'static>,
    "ItemAttemptError" => ItemAttemptError<'static>,
    "QueuedItemPlacementResult" => QueuedItemPlacementResult<'static>,
    "OccupiedPlacementProposal" => OccupiedPlacementProposal<'static>,
    "OccupiedPlacementFailure" => OccupiedPlacementFailure<'static>,
    "PreparedActorDebit" => PreparedActorDebit<'static>,
    "StagedEditorEdit" => StagedEditorEdit,
    "PreparedSessionEdit" => PreparedSessionEdit<'static>,
    "PreparedInteraction" => PreparedInteraction<'static>,
    "ItemPlacementReport" => ItemPlacementReport,
    "SessionCommandResult" => SessionCommandResult,
}

// A deliberately conservative sum counts even mutually exclusive fixed values.
// Referenced/owned allocations and generated stack temporaries are not included.
pub const FIXED_OBJECT_PAYLOAD_BYTES: usize = {
    let mut total = 0usize;
    let mut index = 0;
    while index < RETAINED_SIZE_COUNT {
        total = match total.checked_add(VALUE_SIZES[index]) {
            Some(value) => value,
            None => panic!("retained fixed-object payload overflow"),
        };
        index += 1;
    }
    total
};
pub const QUEUE_RESULT_PAYLOAD_BYTES: usize = match MAXIMUM_QUEUED_ITEM_PLACEMENTS
    .checked_mul(size_of::<QueuedItemPlacementResult<'static>>())
{
    Some(value) => value,
    None => panic!("retained queue result payload overflow"),
};
pub const PENDING_INTENT_PAYLOAD_BYTES: usize =
    match MAXIMUM_QUEUED_ITEM_PLACEMENTS.checked_mul(size_of::<ItemPlacementIntent>()) {
        Some(value) => value,
        None => panic!("retained pending intent payload overflow"),
    };
const _: () = assert!(FIXED_OBJECT_PAYLOAD_BYTES <= MAXIMUM_FIXED_OBJECT_PAYLOAD_BYTES);
const _: () = assert!(QUEUE_RESULT_PAYLOAD_BYTES <= MAXIMUM_QUEUE_RESULT_PAYLOAD_BYTES);
const _: () = assert!(PENDING_INTENT_PAYLOAD_BYTES <= MAXIMUM_PENDING_INTENT_PAYLOAD_BYTES);
