//! Original host binding tokens retained until FIFO dispatch-time resolution.
use crate::{
    actor_intents::{
        ActorIntent, ActorIntentLimits, ActorIntentOutcome, ActorMotionPolicy, IntentDispatchError,
        IntentWorkCredits,
    },
    actors::{ActorError, Actors},
    bindings::{BindingError, BindingToken, Bindings},
    session::WorldSession,
};
use ironleaf_sim::{QueueError, inventory::InventoryError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundIntent {
    pub token: BindingToken,
    pub expected_revision: u64,
    pub intent: ActorIntent,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundIntentError {
    Binding(BindingError),
    Actor(ActorError),
}
#[derive(Debug)]
pub struct BoundIntentResult {
    pub step: u64,
    pub index: usize,
    pub token: BindingToken,
    pub result: Result<ActorIntentOutcome, BoundIntentError>,
}
#[derive(Debug)]
pub struct BoundActorIntentQueue {
    commands: Vec<BoundIntent>,
    limits: ActorIntentLimits,
    step: u64,
}
impl BoundActorIntentQueue {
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
    /// Pending caller fields do not prove current bindings or actor authority.
    pub fn commands(&self) -> &[BoundIntent] {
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
    /// Admission stores the token, never a resolved actor handle.
    pub fn push(
        &mut self,
        token: BindingToken,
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
        self.commands.push(BoundIntent {
            token,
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
    /// Whole-batch preflight precedes charges; accepted failures consume pending intent.
    /// Each token resolves against the supplied live owner immediately before dispatch.
    pub fn advance(
        &mut self,
        actors: &mut Actors,
        session: &WorldSession,
        bindings: &Bindings,
        policy: ActorMotionPolicy,
        credits: &mut IntentWorkCredits,
    ) -> Result<Vec<BoundIntentResult>, IntentDispatchError> {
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
            let result = match bindings.resolve(command.token, actors) {
                Err(error) => Err(BoundIntentError::Binding(error)),
                Ok(handle) => match command.intent {
                    ActorIntent::Move(delta) => actors
                        .move_actor(
                            session,
                            handle,
                            command.expected_revision,
                            delta,
                            policy.limits,
                            |state| state == policy.solid_state,
                        )
                        .map(ActorIntentOutcome::Moved)
                        .map_err(BoundIntentError::Actor),
                    ActorIntent::Transfer {
                        source,
                        destination,
                        count,
                    } => match (usize::try_from(source), usize::try_from(destination)) {
                        (Ok(source), Ok(destination)) => actors
                            .transfer_actor(
                                handle,
                                command.expected_revision,
                                source,
                                destination,
                                count,
                            )
                            .map(ActorIntentOutcome::Transferred)
                            .map_err(BoundIntentError::Actor),
                        _ => Err(BoundIntentError::Actor(ActorError::Inventory(
                            InventoryError::SlotOutOfBounds,
                        ))),
                    },
                },
            };
            results.push(BoundIntentResult {
                step,
                index,
                token: command.token,
                result,
            });
        }
        self.commands.clear();
        Ok(results)
    }
}
