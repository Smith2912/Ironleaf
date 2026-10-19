//! Pure programmatic gameplay policy; this value grants no execution or identity
//! authority. Binary arguments and environment do not select a nondefault mode.
use ironleaf_integration::fractional_survival::ResourceModeConfig;
use ironleaf_sim::player_motion::MotionProfile;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum GameplayMode {
    #[default]
    GroundOnly,
    Motion {
        profile: MotionProfile,
    },
    ResourceHand {
        profile: MotionProfile,
        resources: ResourceModeConfig,
    },
}
