//! Original internal operation fields and trusted-caller-bound FIFO dispatch.
//! Actor handle possession is not proof of authorization; host policy is external.
use crate::{
    actors::{ActorError, ActorHandle, ActorMotionReport, ActorTransferReport, Actors},
    session::WorldSession,
};
use ironleaf_model::BlockState;
use ironleaf_sim::{
    QueueError,
    inventory::InventoryError,
    movement::{MotionDelta, MotionLimits},
};
use ironleaf_wire::{WireError, primitive::Reader};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorIntent {
    Move(MotionDelta),
    Transfer {
        source: u32,
        destination: u32,
        count: u32,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntentParseError {
    Wire(WireError),
    UnknownIntent(u8),
    TrailingPayload,
}
impl From<WireError> for IntentParseError {
    fn from(error: WireError) -> Self {
        Self::Wire(error)
    }
}

/// Exact thirteen-byte payload: kind0 signed BE X/Y/Z, kind1 unsigned BE slots/count.
/// No framing, identity, actor handle, revision, session UUID or permission fields.
/// Zero counts and arbitrary slots are structural values, checked during dispatch.
pub fn parse_actor_intent(input: &[u8]) -> Result<ActorIntent, IntentParseError> {
    let mut reader = Reader::new(input);
    let kind = reader.take(1, 1)?[0];
    let intent = match kind {
        0 => ActorIntent::Move(MotionDelta {
            x: reader.i32_be()?,
            y: reader.i32_be()?,
            z: reader.i32_be()?,
        }),
        1 => ActorIntent::Transfer {
            source: reader.i32_be()? as u32,
            destination: reader.i32_be()? as u32,
            count: reader.i32_be()? as u32,
        },
        _ => return Err(IntentParseError::UnknownIntent(kind)),
    };
    if !reader.remaining().is_empty() {
        return Err(IntentParseError::TrailingPayload);
    }
    Ok(intent)
}

/// Binding is supplied after external trusted host policy, never by the parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundActorIntent {
    pub handle: ActorHandle,
    pub expected_revision: u64,
    pub intent: ActorIntent,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorIntentLimits {
    pub maximum_intents: usize,
    pub maximum_intents_per_step: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorMotionPolicy {
    pub limits: MotionLimits,
    pub solid_state: BlockState,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntentWorkCredits {
    pub operations: usize,
    pub queries: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntentDispatchError {
    TooManyIntents,
    StepOverflow,
    WorkOverflow,
    WorkLimit,
    OutcomeCapacity,
}
#[derive(Debug)]
pub enum ActorIntentOutcome {
    Moved(ActorMotionReport),
    Transferred(ActorTransferReport),
}
#[derive(Debug)]
pub struct IntentResult {
    pub step: u64,
    pub index: usize,
    pub handle: ActorHandle,
    pub result: Result<ActorIntentOutcome, ActorError>,
}

#[derive(Debug)]
pub struct ActorIntentQueue {
    commands: Vec<BoundActorIntent>,
    limits: ActorIntentLimits,
    step: u64,
}
impl ActorIntentQueue {
    pub fn new(limits: ActorIntentLimits) -> Result<Self, QueueError> {
        let mut commands = Vec::new();
        commands
            .try_reserve_exact(limits.maximum_intents)
            .map_err(|_| QueueError::AllocationCapacity)?;
        Ok(Self {
            commands,
            limits,
            step: 0,
        })
    }
    /// Pending caller intent, not facts about current actor state or permissions.
    pub fn commands(&self) -> &[BoundActorIntent] {
        &self.commands
    }
    pub fn len(&self) -> usize {
        self.commands.len()
    }
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
    pub fn step(&self) -> u64 {
        self.step
    }
    pub fn limits(&self) -> ActorIntentLimits {
        self.limits
    }
    pub fn push(
        &mut self,
        handle: ActorHandle,
        expected_revision: u64,
        intent: ActorIntent,
    ) -> Result<(), QueueError> {
        if self.commands.len() >= self.limits.maximum_intents {
            return Err(QueueError::Full {
                maximum: self.limits.maximum_intents,
            });
        }
        self.commands
            .try_reserve_exact(1)
            .map_err(|_| QueueError::AllocationCapacity)?;
        self.commands.push(BoundActorIntent {
            handle,
            expected_revision,
            intent,
        });
        Ok(())
    }
    pub fn cancel_all(&mut self) -> usize {
        let count = self.commands.len();
        self.commands.clear();
        count
    }

    /// Preflight order: batch cap, checked step, checked worst-case queries, credit,
    /// fallible result reservation. Only then charge and attempt each FIFO command.
    /// Accepted individual failures consume intent and conservative credits; prior
    /// successful operations are not rolled back. Empty accepted batches advance step.
    pub fn advance(
        &mut self,
        actors: &mut Actors,
        session: &WorldSession,
        policy: ActorMotionPolicy,
        credits: &mut IntentWorkCredits,
    ) -> Result<Vec<IntentResult>, IntentDispatchError> {
        if self.commands.len() > self.limits.maximum_intents_per_step {
            return Err(IntentDispatchError::TooManyIntents);
        }
        let step = self
            .step
            .checked_add(1)
            .ok_or(IntentDispatchError::StepOverflow)?;
        let mut queries = 0usize;
        for command in &self.commands {
            if matches!(command.intent, ActorIntent::Move(_)) {
                queries = queries
                    .checked_add(policy.limits.maximum_queries)
                    .ok_or(IntentDispatchError::WorkOverflow)?;
            }
        }
        if credits.operations < self.commands.len() || credits.queries < queries {
            return Err(IntentDispatchError::WorkLimit);
        }
        let mut results = Vec::new();
        results
            .try_reserve_exact(self.commands.len())
            .map_err(|_| IntentDispatchError::OutcomeCapacity)?;
        credits.operations -= self.commands.len();
        credits.queries -= queries;
        self.step = step;
        for (index, command) in self.commands.iter().enumerate() {
            let result = match command.intent {
                ActorIntent::Move(delta) => actors
                    .move_actor(
                        session,
                        command.handle,
                        command.expected_revision,
                        delta,
                        policy.limits,
                        |state| state == policy.solid_state,
                    )
                    .map(ActorIntentOutcome::Moved),
                ActorIntent::Transfer {
                    source,
                    destination,
                    count,
                } => match (usize::try_from(source), usize::try_from(destination)) {
                    (Ok(source), Ok(destination)) => actors
                        .transfer_actor(
                            command.handle,
                            command.expected_revision,
                            source,
                            destination,
                            count,
                        )
                        .map(ActorIntentOutcome::Transferred),
                    _ => Err(ActorError::Inventory(InventoryError::SlotOutOfBounds)),
                },
            };
            results.push(IntentResult {
                step,
                index,
                handle: command.handle,
                result,
            });
        }
        self.commands.clear();
        Ok(results)
    }
}
