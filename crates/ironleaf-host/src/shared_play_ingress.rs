//! Structural shared Play ingress. This module never authenticates a session,
//! mints a resident permit, clears a loading gate, or mutates the model.
use ironleaf_integration::shared_alpha_owner::SharedPlayInput;
use ironleaf_java::{
    gameplay::{self, GameplayLimits, ServerboundGameplay},
    play_controls, play_player_input, teleport,
};

#[derive(Debug)]
pub enum SharedIngressError {
    Gameplay(gameplay::GameplayError),
    Control(play_controls::ControlError),
    PlayerInput(play_player_input::PlayerInputError),
    Teleport(teleport::TeleportError),
    Payload,
    UnknownPacket(i32),
    QueueFull,
    MotionStamp,
}
/// Decode a complete actual same-session packet. The entity comes from its
/// owner-bound peer, never a client entity declaration. Inventory/container
/// syntax is deferred to the actual B peer's current container parser.
pub fn decode_shared_play<'a>(
    id: i32,
    payload: &'a [u8],
    entity: i32,
) -> Result<SharedPlayInput<'a>, SharedIngressError> {
    match id {
        teleport::ACCEPT_ID => teleport::decode_accept(
            payload,
            teleport::TeleportLimits {
                maximum_payload_bytes: 80,
            },
        )
        .map(SharedPlayInput::Accept)
        .map_err(SharedIngressError::Teleport),
        0x0b => {
            let bytes: [u8; 4] = payload
                .try_into()
                .map_err(|_| SharedIngressError::Payload)?;
            let rate = f32::from_be_bytes(bytes);
            if !rate.is_finite() || rate <= 0.0 || rate > 64.0 {
                return Err(SharedIngressError::Payload);
            }
            Ok(SharedPlayInput::BatchReceived(rate))
        }
        0x2c if payload.is_empty() => Ok(SharedPlayInput::Loaded),
        0x2c => Err(SharedIngressError::Payload),
        0x1c => {
            let bytes: [u8; 8] = payload
                .try_into()
                .map_err(|_| SharedIngressError::Payload)?;
            Ok(SharedPlayInput::KeepAlive(i64::from_be_bytes(bytes)))
        }
        0x12 if payload.len() <= ironleaf_java::play_inventory_request::MAXIMUM_PAYLOAD_BYTES => {
            Ok(SharedPlayInput::Inventory(payload))
        }
        0x12 => Err(SharedIngressError::Payload),
        0x13 if payload.len() <= 5 => Ok(SharedPlayInput::Close(payload)),
        0x13 => Err(SharedIngressError::Payload),
        play_player_input::PACKET_ID => play_player_input::decode(payload)
            .map(SharedPlayInput::PlayerInput)
            .map_err(SharedIngressError::PlayerInput),
        0x1e..=0x21 | 0x29 | 0x42 | 0x43 | 0x36 => {
            let packet = gameplay::decode_serverbound(
                id,
                payload,
                GameplayLimits {
                    maximum_payload_bytes: 64,
                },
            )
            .map_err(SharedIngressError::Gameplay)?;
            Ok(match packet {
                ServerboundGameplay::Move(value) => SharedPlayInput::Move(value),
                ServerboundGameplay::Action(value) => SharedPlayInput::Action(value),
                ServerboundGameplay::UseItemOn(value) => SharedPlayInput::Place(value),
                ServerboundGameplay::UseItem(value) => SharedPlayInput::UseItem(value),
                ServerboundGameplay::SelectedSlot(value) => SharedPlayInput::SelectedSlot(value),
            })
        }
        0x2a | 0x28 | 0x2e | 0x2f => play_controls::decode(id, payload, entity)
            .map(SharedPlayInput::Control)
            .map_err(SharedIngressError::Control),
        _ => Err(SharedIngressError::UnknownPacket(id)),
    }
}

/// One actual group-owned monotonic origin and one owed cursor. Polling returns
/// scheduling advice only; ROOT's concrete authenticated group consumer must
/// commit the atomic B group step before its observed tick may advance.
pub struct SharedGroupClock {
    origin: std::time::Instant,
    driver: crate::tick_scheduler::SessionTickDriver,
}
impl SharedGroupClock {
    pub fn new(
        lifetime: std::time::Duration,
    ) -> Result<Self, crate::tick_scheduler::ScheduleError> {
        let deadline = u64::try_from(lifetime.as_nanos())
            .map_err(|_| crate::tick_scheduler::ScheduleError::CounterOverflow)?;
        Ok(Self {
            origin: std::time::Instant::now(),
            driver: crate::tick_scheduler::SessionTickDriver::new(0, deadline, 50_000_000)?,
        })
    }
    pub fn poll(
        &mut self,
        committed_group_tick: u64,
    ) -> Result<crate::tick_scheduler::TickDecision, crate::tick_scheduler::ScheduleError> {
        let now = u64::try_from(self.origin.elapsed().as_nanos())
            .map_err(|_| crate::tick_scheduler::ScheduleError::CounterOverflow)?;
        self.driver.poll(now, true, committed_group_tick)
    }
    pub fn counters(&self) -> crate::tick_scheduler::SessionTickCounters {
        self.driver.counters()
    }
}

/// Same-session metadata over the existing bounded four-position/eight-height
/// ingress. This is not another world, motion owner, clock, or auth capability.
pub struct SharedMotionIngress {
    ingress: crate::motion_ingress::MotionIngress,
    look: [f32; 2],
}
impl SharedMotionIngress {
    pub fn new(
        actual: ironleaf_integration::teleport_pending::MotionStamp,
        look: [f32; 2],
    ) -> Result<Self, SharedIngressError> {
        if look.iter().any(|value| !value.is_finite()) {
            return Err(SharedIngressError::Payload);
        }
        Ok(Self {
            ingress: crate::motion_ingress::MotionIngress::new(actual),
            look,
        })
    }
    /// Complete syntax and queue admission precede either metadata mutation.
    pub fn queue_movement(&mut self, value: gameplay::Movement) -> Result<(), SharedIngressError> {
        gameplay::encode_serverbound(
            &ServerboundGameplay::Move(value),
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(SharedIngressError::Gameplay)?;
        if let Some(position) = value.position {
            if !self.ingress.queue_position(position) {
                return Err(SharedIngressError::QueueFull);
            }
        }
        if let Some(look) = value.rotation {
            self.look = look;
        }
        Ok(())
    }
    pub fn pending_input(
        &self,
    ) -> ironleaf_integration::shared_alpha_owner::SharedGroupMotionInput {
        let Some(queued) = self.ingress.pending_motion() else {
            return Default::default();
        };
        let actual = self.ingress.stamp();
        let target = queued.position();
        let controls = queued.controls();
        let horizontal = [
            target[0] - actual.snapshot.position[0],
            target[2] - actual.snapshot.position[2],
        ];
        // Out-of-envelope reports cannot starve the other group resident. They
        // request zero horizontal travel and a real correction after prediction;
        // their coordinates never become an owned model position.
        let horizontal = if horizontal[0].hypot(horizontal[1]) <= controls.distance_per_tick() {
            horizontal
        } else {
            [0.0; 2]
        };
        ironleaf_integration::shared_alpha_owner::SharedGroupMotionInput {
            horizontal,
            controls: Some(controls),
        }
    }
    pub fn correction_look(
        &self,
        predicted: ironleaf_sim::player_motion::MotionChangeReport,
    ) -> Option<[f32; 2]> {
        let target = self.ingress.pending_position()?;
        ((target[0] - predicted.snapshot.position[0]).abs() > 1e-7
            || (target[2] - predicted.snapshot.position[2]).abs() > 1e-7
            || !self
                .ingress
                .accepts_vertical(target[1], predicted.snapshot.position[1]))
        .then_some(self.look)
    }
    /// Only call with the actual B committed stamp, after its model/queue commit.
    /// No report pop or new history entry occurs on preparation refusal/drop.
    pub fn remember_committed(
        &mut self,
        actual: ironleaf_integration::teleport_pending::MotionStamp,
        corrected: bool,
    ) -> Result<(), SharedIngressError> {
        if self.ingress.stamp().tick.checked_add(1) != Some(actual.tick) {
            return Err(SharedIngressError::MotionStamp);
        }
        if !self.ingress.remember(actual) {
            return Err(SharedIngressError::MotionStamp);
        }
        if corrected {
            self.ingress.clear_horizontal();
        } else {
            self.ingress.pop_position();
        }
        Ok(())
    }
    /// A real control commit updates same-tick controls without granting time.
    pub fn observe_controls(
        &mut self,
        actual: ironleaf_integration::teleport_pending::MotionStamp,
    ) -> Result<(), SharedIngressError> {
        if self.ingress.stamp().tick != actual.tick || !self.ingress.remember(actual) {
            return Err(SharedIngressError::MotionStamp);
        }
        Ok(())
    }
    pub fn look(&self) -> [f32; 2] {
        self.look
    }
}

#[cfg(test)]
#[path = "shared_play_ingress_tests.rs"]
mod tests;
