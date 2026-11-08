//! Original recovery construction from the actual resumed V2 resident custody.
//! This stages a peer only; association/output/authentication remain with ROOT.
use super::*;
use ironleaf_java::{gameplay::GameplayLimits, gameplay_inventory::InventoryLimits};

pub(super) struct V2RecoveryPeerRequest {
    pub(super) player: HostPlayerKey,
    pub(super) generation: u64,
    pub(super) entity_id: i32,
    pub(super) projection: SharedPeerProfile,
    pub(super) wire: Option<crate::peer_publication::MenuWireDeclaration>,
    pub(super) limits: InventoryLimits,
    pub(super) gameplay: GameplayLimits,
}

impl SharedAlphaOwner {
    /// Resolve the actual resident, cursor and table before selecting the real
    /// peer constructor. No caller-supplied recovery flag or copied inventory.
    pub(super) fn prepare_v2_recovery_peer(
        &self,
        request: V2RecoveryPeerRequest,
    ) -> Result<SharedPeerProtocol, SharedOperationError> {
        if !matches!(&self.bundle, SharedOwnerBundle::V2(_)) {
            return Err(SharedOperationError::Frozen);
        }
        self.committed_epoch()
            .map_err(SharedOperationError::Snapshot)?;
        let resident = self
            .players
            .iter()
            .find(|resident| resident.identity == request.player)
            .ok_or(SharedOperationError::UnknownResident)?;
        let actor = self
            .actors
            .view(resident.actor)
            .map_err(SharedOperationError::Actor)?;
        let expected = self
            .association_generation
            .checked_add(1)
            .ok_or(SharedOperationError::CounterOverflow)?;
        if request.generation != expected || !request.projection.matches_profile(&self.profile) {
            return Err(SharedOperationError::Stale);
        }
        let peer = if self.table_owner == Some(request.player.0) {
            let wire = request.wire.ok_or(SharedOperationError::Mapping)?;
            let mut table = [None; 9];
            for (destination, stored) in table.iter_mut().zip(self.table.iter().copied()) {
                *destination = stored
                    .map(restore_stack)
                    .transpose()
                    .map_err(SharedOperationError::RecoveryInventory)?;
            }
            SharedPeerProtocol::new_recovery_declared(RecoveryPeerInputs {
                profile: request.projection,
                stored_profile: &self.profile,
                player: request.player.0,
                table_owner: self.table_owner,
                generation: request.generation,
                entity_id: request.entity_id,
                inventory: actor.inventory,
                cursor: resident.cursor.cursor(),
                table: &table,
                wire,
                limits: request.limits,
                gameplay: request.gameplay,
            })
        } else {
            if request.wire.is_some() {
                return Err(SharedOperationError::Mapping);
            }
            SharedPeerProtocol::new_declared(
                request.projection,
                request.generation,
                request.entity_id,
                actor.inventory,
                resident.cursor.cursor(),
                request.limits,
                request.gameplay,
            )
        };
        peer.map_err(|error| match error {
            SharedPeerError::Busy => SharedOperationError::Busy,
            SharedPeerError::StaleGeneration => SharedOperationError::Stale,
            SharedPeerError::Mapping => SharedOperationError::Mapping,
            SharedPeerError::CounterOverflow => SharedOperationError::CounterOverflow,
            SharedPeerError::Publication(error) => SharedOperationError::Publication(error),
            _ => SharedOperationError::Model,
        })
    }
}
