//! Pure programmatic gameplay policy; this value grants no execution or identity
//! authority. Generic constructors remain ground-only. The dedicated test worker
//! separately admits only its finite trusted operator yard-profile choice.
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
    /// Authored cobblestone yard with one stone pickaxe. Source selection only;
    /// no launcher/default activation or execution authority is implied.
    ResourceYard {
        profile: MotionProfile,
    },
    /// Explicit compatibility profile. Retains the old capacity and source,
    /// including its known eight-item merge limitation; never a migration.
    ResourceYardLegacy8 {
        profile: MotionProfile,
    },
}
