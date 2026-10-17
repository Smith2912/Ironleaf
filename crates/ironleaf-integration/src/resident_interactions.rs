//! Original bounded change notices and read-only support proposals.
use crate::session::{PreparedSessionEdit, SessionCommandResult, SessionError, WorldSession};
use ironleaf_model::{BlockPos, BlockState, WorldError};
use ironleaf_sim::{BlockCommand, BlockEvent, BlockOutcome};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InteractionLimits {
    pub maximum_commands_per_advance: usize,
    pub maximum_pending_notices: usize,
    pub maximum_notices_per_drain: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InteractionWorkCredits {
    pub notices: usize,
    pub queries: usize,
    pub proposals: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockChange {
    pub position: BlockPos,
    pub previous: BlockState,
    pub current: BlockState,
    pub step: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeighborNotice {
    pub cause: BlockChange,
    pub position: BlockPos,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportPolicy {
    pub dependent_state: BlockState,
    pub required_support_state: BlockState,
    pub replacement_state: BlockState,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupportEvaluation {
    NotDependent {
        actual: BlockState,
    },
    Supported {
        state: BlockState,
        support: BlockState,
    },
    Proposal(BlockCommand),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupportError {
    World {
        position: BlockPos,
        error: WorldError,
    },
    Boundary,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoticeResult {
    pub notice: NeighborNotice,
    pub result: Result<SupportEvaluation, SupportError>,
}
#[derive(Debug)]
pub struct InteractionDrainReport {
    pub outcomes: Vec<NoticeResult>,
    pub charged: InteractionWorkCredits,
    pub queries: usize,
    pub proposals: usize,
}
#[derive(Debug)]
pub enum InteractionError {
    TooManyCommands,
    NoticeCapacity,
    Boundary,
    SizeOverflow,
    AllocationCapacity,
    TooManyNotices,
    WorkLimit,
    Session(SessionError),
}
#[must_use = "recover the consumed session on construction failure"]
#[derive(Debug)]
pub struct InteractionBuildError {
    pub session: WorldSession,
    pub error: InteractionError,
}
#[must_use = "recover pending notices and the complete session from this blocked owner"]
#[derive(Debug)]
pub struct InteractionFinishBlocked {
    pub interactions: ResidentInteractions,
}
#[derive(Debug)]
pub struct InteractionSessionAccess<'a> {
    pub cancelled_notices: usize,
    pub session: &'a mut WorldSession,
}
#[must_use = "finish or explicitly cancel pending notices and retain dirty session custody"]
#[derive(Debug)]
pub struct ResidentInteractions {
    session: WorldSession,
    notices: VecDeque<NeighborNotice>,
    limits: InteractionLimits,
}

/// Nonforgeable exclusive preparation; drop cancels private staging only.
#[must_use = "commit this changed edit or drop it without live effects"]
#[derive(Debug)]
pub struct PreparedInteraction<'a> {
    session: PreparedSessionEdit<'a>,
    notices: &'a mut VecDeque<NeighborNotice>,
    positions: [BlockPos; 7],
    cause: BlockChange,
}
impl PreparedInteraction<'_> {
    pub fn event(&self) -> BlockEvent {
        self.session.event()
    }
    pub fn step(&self) -> u64 {
        self.session.step()
    }
    /// No returned error, query, callback, indexing or allocation after first effect.
    pub fn commit(self) -> SessionCommandResult {
        let result = self.session.commit();
        for position in self.positions {
            self.notices.push_back(NeighborNotice {
                cause: self.cause,
                position,
            });
        }
        result
    }
}

impl ResidentInteractions {
    // Inline owner recovery avoids a second fallible allocation on a failure path.
    #[allow(clippy::result_large_err)]
    pub fn new(
        session: WorldSession,
        limits: InteractionLimits,
    ) -> Result<Self, InteractionBuildError> {
        let mut notices = VecDeque::new();
        if notices
            .try_reserve_exact(limits.maximum_pending_notices)
            .is_err()
        {
            return Err(InteractionBuildError {
                session,
                error: InteractionError::AllocationCapacity,
            });
        }
        Ok(Self {
            session,
            notices,
            limits,
        })
    }
    pub fn session(&self) -> &WorldSession {
        &self.session
    }
    pub fn limits(&self) -> InteractionLimits {
        self.limits
    }
    pub fn pending_count(&self) -> usize {
        self.notices.len()
    }
    pub fn pending(&self) -> impl Iterator<Item = &NeighborNotice> {
        self.notices.iter()
    }

    /// Prepare one changed edit privately. Dropping the guard preserves live state.
    pub fn prepare_changed(
        &mut self,
        command: BlockCommand,
        maximum_staged_entries: usize,
    ) -> Result<PreparedInteraction<'_>, InteractionError> {
        self.preflight_advance(&[command])?;
        let positions = neighborhood(command.position)?;
        let required = self
            .notices
            .len()
            .checked_add(7)
            .ok_or(InteractionError::SizeOverflow)?;
        if self.notices.capacity() < required {
            return Err(InteractionError::Session(SessionError::Invariant));
        }
        let session = self
            .session
            .prepare_changed(command, maximum_staged_entries)
            .map_err(InteractionError::Session)?;
        let event = session.event();
        let cause = match event.outcome {
            BlockOutcome::Applied { previous, current } if previous != current => BlockChange {
                position: event.position,
                previous,
                current,
                step: session.step(),
            },
            _ => return Err(InteractionError::Session(SessionError::Invariant)),
        };
        Ok(PreparedInteraction {
            session,
            notices: &mut self.notices,
            positions,
            cause,
        })
    }

    /// Whole fanout/coordinate preflight precedes the one session step.
    /// Capacity is conservative even if a command would conflict or be a no-op.
    pub(crate) fn preflight_advance(
        &self,
        commands: &[BlockCommand],
    ) -> Result<(), InteractionError> {
        if commands.len() > self.limits.maximum_commands_per_advance {
            return Err(InteractionError::TooManyCommands);
        }
        let fanout = commands
            .len()
            .checked_mul(7)
            .ok_or(InteractionError::SizeOverflow)?;
        let required = self
            .notices
            .len()
            .checked_add(fanout)
            .ok_or(InteractionError::SizeOverflow)?;
        if required > self.limits.maximum_pending_notices {
            return Err(InteractionError::NoticeCapacity);
        }
        // Check every coordinate before allocating staging or accepting world writes.
        for command in commands {
            neighborhood(command.position)?;
        }
        Ok(())
    }

    pub fn advance(
        &mut self,
        commands: &[BlockCommand],
    ) -> Result<Vec<SessionCommandResult>, InteractionError> {
        self.preflight_advance(commands)?;
        let mut positions = Vec::new();
        positions
            .try_reserve_exact(commands.len())
            .map_err(|_| InteractionError::AllocationCapacity)?;
        for command in commands {
            positions.push(neighborhood(command.position)?);
        }
        let results = self
            .session
            .apply_step(commands)
            .map_err(InteractionError::Session)?;
        // Only events produced by this exact private step can publish notices.
        for (result, positions) in results.iter().zip(&positions) {
            if let Ok(event) = &result.result {
                if let BlockOutcome::Applied { previous, current } = event.outcome {
                    if previous != current {
                        let cause = BlockChange {
                            position: event.position,
                            previous,
                            current,
                            step: result.step,
                        };
                        for &position in positions {
                            self.notices.push_back(NeighborNotice { cause, position });
                        }
                    }
                }
            }
        }
        Ok(results)
    }

    /// Charge conservative work for the entire selected FIFO prefix before queries.
    /// Proposals are returned only; this operation never edits, loads or saves.
    pub fn drain(
        &mut self,
        maximum_notices: usize,
        policy: SupportPolicy,
        credits: &mut InteractionWorkCredits,
    ) -> Result<InteractionDrainReport, InteractionError> {
        if maximum_notices > self.limits.maximum_notices_per_drain {
            return Err(InteractionError::TooManyNotices);
        }
        let n = maximum_notices.min(self.notices.len());
        let queries = n.checked_mul(2).ok_or(InteractionError::SizeOverflow)?;
        let charged = InteractionWorkCredits {
            notices: n,
            queries,
            proposals: n,
        };
        if credits.notices < n || credits.queries < queries || credits.proposals < n {
            return Err(InteractionError::WorkLimit);
        }
        let mut outcomes = Vec::new();
        outcomes
            .try_reserve_exact(n)
            .map_err(|_| InteractionError::AllocationCapacity)?;
        credits.notices -= n;
        credits.queries -= queries;
        credits.proposals -= n;
        let mut actual_queries = 0;
        let mut proposals = 0;
        for notice in self.notices.drain(..n) {
            let (result, queries) = evaluate(&self.session, notice.position, policy);
            actual_queries += queries;
            if matches!(result, Ok(SupportEvaluation::Proposal(_))) {
                proposals += 1;
            }
            outcomes.push(NoticeResult { notice, result });
        }
        Ok(InteractionDrainReport {
            outcomes,
            charged,
            queries: actual_queries,
            proposals,
        })
    }

    /// Invalidate all pending notices BEFORE exposing any mutable session access.
    pub fn cancel_all_and_session(&mut self) -> InteractionSessionAccess<'_> {
        let cancelled_notices = self.notices.len();
        self.notices.clear();
        InteractionSessionAccess {
            cancelled_notices,
            session: &mut self.session,
        }
    }

    // Preserve all custody inline; no allocation is needed while finishing.
    #[allow(clippy::result_large_err)]
    pub fn finish(self) -> Result<WorldSession, InteractionFinishBlocked> {
        if !self.notices.is_empty() {
            return Err(InteractionFinishBlocked { interactions: self });
        }
        // Dirty residents stay owned by the returned session and its own finish gate.
        Ok(self.session)
    }
}

fn neighborhood(position: BlockPos) -> Result<[BlockPos; 7], InteractionError> {
    Ok([
        position,
        BlockPos {
            x: position
                .x
                .checked_sub(1)
                .ok_or(InteractionError::Boundary)?,
            ..position
        },
        BlockPos {
            x: position
                .x
                .checked_add(1)
                .ok_or(InteractionError::Boundary)?,
            ..position
        },
        BlockPos {
            y: position
                .y
                .checked_sub(1)
                .ok_or(InteractionError::Boundary)?,
            ..position
        },
        BlockPos {
            y: position
                .y
                .checked_add(1)
                .ok_or(InteractionError::Boundary)?,
            ..position
        },
        BlockPos {
            z: position
                .z
                .checked_sub(1)
                .ok_or(InteractionError::Boundary)?,
            ..position
        },
        BlockPos {
            z: position
                .z
                .checked_add(1)
                .ok_or(InteractionError::Boundary)?,
            ..position
        },
    ])
}
fn evaluate(
    session: &WorldSession,
    position: BlockPos,
    policy: SupportPolicy,
) -> (Result<SupportEvaluation, SupportError>, usize) {
    let state = match session.block(position) {
        Ok(state) => state,
        Err(error) => return (Err(SupportError::World { position, error }), 1),
    };
    if state != policy.dependent_state {
        return (Ok(SupportEvaluation::NotDependent { actual: state }), 1);
    }
    let Some(y) = position.y.checked_sub(1) else {
        return (Err(SupportError::Boundary), 1);
    };
    let below = BlockPos { y, ..position };
    let support = match session.block(below) {
        Ok(support) => support,
        Err(error) => {
            return (
                Err(SupportError::World {
                    position: below,
                    error,
                }),
                2,
            );
        }
    };
    if support == policy.required_support_state {
        (Ok(SupportEvaluation::Supported { state, support }), 2)
    } else {
        (
            Ok(SupportEvaluation::Proposal(BlockCommand {
                position,
                expected: state,
                replacement: policy.replacement_state,
            })),
            2,
        )
    }
}
