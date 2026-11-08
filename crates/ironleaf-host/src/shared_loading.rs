//! Owner-derived snapshot staging. This is not authentication, readiness,
//! a transport write, or a Minecraft reference qualification.
use crate::candidate_chunk::{
    CandidateChunkContext, CandidateChunkError, FiniteCandidateChunkLimits,
    render_shared_snapshot_chunk,
};
use ironleaf_integration::survival_projection::FiniteSurvivalBindings;
use ironleaf_integration::{
    section_projection::ProjectionCredits,
    shared_alpha_owner::{
        PreparedSharedInitialBatch, SharedAlphaOwner, SharedLoadingCapture, SharedOperationError,
        SharedResidentPermit,
    },
};
use ironleaf_java::core_profile::{CandidateCoreProfile, CoreProfileError};

pub enum SharedLoadingStageError {
    MissingCapture,
    Model(SharedOperationError),
    Profile(CoreProfileError),
    Chunk(CandidateChunkError),
}

impl std::fmt::Debug for SharedLoadingStageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingCapture => formatter.write_str("MissingCapture"),
            Self::Model(error) => formatter.debug_tuple("Model").field(error).finish(),
            Self::Profile(error) => formatter.debug_tuple("Profile").field(error).finish(),
            Self::Chunk(error) => formatter.debug_tuple("Chunk").field(error).finish(),
        }
    }
}

/// The actual move-only capture and bounded center payload share one owner.
/// No raw caller-provided packet or proof of native delivery is accepted.
#[must_use]
pub struct SharedLoadingStage {
    capture: Option<SharedLoadingCapture>,
    center: Vec<u8>,
}
impl SharedLoadingStage {
    pub fn center_bytes(&self) -> usize {
        self.center.len()
    }
    /// Internal split borrow for a future core composite. The center is only
    /// one payload, not a complete ordered bootstrap or send grant.
    pub(crate) fn prepare_parts<'a>(
        &'a mut self,
        owner: &'a mut SharedAlphaOwner,
        permit: &SharedResidentPermit,
    ) -> Result<(&'a [u8], PreparedSharedInitialBatch<'a>), SharedOperationError> {
        let Self { capture, center } = self;
        let capture = capture.as_mut().ok_or(SharedOperationError::Stale)?;
        let guard = owner.prepare_initial_loading_batch(permit, capture)?;
        Ok((center.as_slice(), guard))
    }
    /// Explicit unpublished rollback; refusal keeps the complete stage.
    pub fn rollback(
        owner: &mut SharedAlphaOwner,
        permit: &SharedResidentPermit,
        custody: &mut Option<Self>,
    ) -> Result<(), SharedOperationError> {
        let stage = custody.as_mut().ok_or(SharedOperationError::Stale)?;
        owner.rollback_loading(permit, &mut stage.capture)?;
        drop(custody.take());
        Ok(())
    }
}

/// Source provenance is structural only. Caller must still establish actual
/// pinned Minecraft bindings and session admission separately. Failure keeps
/// the original capture in `custody` and does not debit caller credits.
pub fn prepare_shared_loading_stage(
    owner: &SharedAlphaOwner,
    permit: &SharedResidentPermit,
    custody: &mut Option<SharedLoadingCapture>,
    bindings: &FiniteSurvivalBindings,
    limits: FiniteCandidateChunkLimits,
    credits: &mut ProjectionCredits,
) -> Result<SharedLoadingStage, SharedLoadingStageError> {
    let capture = custody
        .as_ref()
        .ok_or(SharedLoadingStageError::MissingCapture)?;
    owner
        .validate_loading_bindings(permit, capture, bindings)
        .map_err(SharedLoadingStageError::Model)?;
    let profile = CandidateCoreProfile::new().map_err(SharedLoadingStageError::Profile)?;
    let dimension = profile
        .id("minecraft:dimension_type", "minecraft:overworld")
        .map_err(SharedLoadingStageError::Profile)?;
    let biome = profile
        .id("minecraft:worldgen/biome", "minecraft:plains")
        .map_err(SharedLoadingStageError::Profile)?;
    let context = CandidateChunkContext {
        minimum_y: -64,
        height: 384,
        dimension,
        biome,
        fill_state: bindings.profile().states()[2],
    };
    let mut staged_credits = *credits;
    let center = render_shared_snapshot_chunk(
        capture.world(),
        context,
        bindings,
        limits,
        &mut staged_credits,
    )
    .map_err(SharedLoadingStageError::Chunk)?;
    let capture = custody
        .take()
        .ok_or(SharedLoadingStageError::MissingCapture)?;
    *credits = staged_credits;
    Ok(SharedLoadingStage {
        capture: Some(capture),
        center,
    })
}

#[cfg(all(test, unix))]
#[path = "shared_loading_tests.rs"]
pub(crate) mod tests;
