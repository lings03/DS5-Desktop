//! Settings whose current value deserves a warning.

use crate::model::config::{Config, ControllerMode, LockVolume};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    /// Every program sees a model that may not be the real one.
    ControllerMode,
    /// Some games then cannot use the speaker.
    LockVolume,
    /// A small buffer stutters with two frames per packet.
    AudioBuffer,
}

impl Warning {
    pub const ALL: [Self; 3] = [Self::ControllerMode, Self::LockVolume, Self::AudioBuffer];

    pub fn setting(self) -> &'static str {
        match self {
            Self::ControllerMode => "controller-mode",
            Self::LockVolume => "lock-volume",
            Self::AudioBuffer => "audio-buffer",
        }
    }

    /// The condition worth a warning. A dismissal covers only this one.
    pub fn reason(self, config: &Config) -> Option<&'static str> {
        match self {
            Self::ControllerMode => match config.controller_mode {
                ControllerMode::Auto => None,
                ControllerMode::DualSense => Some("dualsense"),
                ControllerMode::DualSenseEdge => Some("dualsense-edge"),
            },
            Self::LockVolume => (config.lock_volume == LockVolume::Game).then_some("game"),
            Self::AudioBuffer => config.suggests_single_packet().then_some("low-double"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::config::PacketMode;
    use crate::ui::pages::shared::Dismissed;

    fn shown(config: &Config, dismissed: &mut Dismissed) -> Vec<Warning> {
        let visible = |warning: &Warning| {
            let reason = warning.reason(config);
            dismissed.follow(warning.setting(), reason);
            reason.is_some_and(|reason| !dismissed.contains(warning.setting(), reason))
        };
        Warning::ALL.into_iter().filter(visible).collect()
    }

    #[test]
    fn only_ignoring_the_volume_of_games_warns() {
        for (lock_volume, warns) in [(LockVolume::Off, false), (LockVolume::Game, true), (LockVolume::System, false)] {
            let config = Config { lock_volume, ..Config::default() };
            assert_eq!(Warning::LockVolume.reason(&config).is_some(), warns);
        }
    }

    #[test]
    fn a_forced_model_and_a_small_double_packet_buffer_warn() {
        let config =
            Config { controller_mode: ControllerMode::DualSense, audio_buffer_length: 31, ..Config::default() };
        assert_eq!(shown(&config, &mut Dismissed::default()), [Warning::ControllerMode, Warning::AudioBuffer]);
        let single = Config { packet_mode: PacketMode::Single, ..config };
        assert_eq!(shown(&single, &mut Dismissed::default()), [Warning::ControllerMode]);
        assert_eq!(shown(&Config::default(), &mut Dismissed::default()), []);
    }

    #[test]
    fn dismissals_survive_a_restart_until_each_condition_changes() {
        let dir = tempfile::tempdir().unwrap();
        let load = || Dismissed::load(Some(dir.path()));
        let config = Config { lock_volume: LockVolume::Game, audio_buffer_length: 24, ..Config::default() };
        let mut dismissed = load();
        dismissed.insert("lock-volume", "game");
        assert_eq!(shown(&config, &mut dismissed), [Warning::AudioBuffer]);
        dismissed.insert("audio-buffer", "low-double");
        assert_eq!(shown(&config, &mut dismissed), []);

        // Another setting changes nothing.
        let mut dismissed = load();
        let config = Config { speaker_scale: Some(65), ..config };
        assert_eq!(shown(&config, &mut dismissed), []);

        shown(&Config { lock_volume: LockVolume::System, ..config }, &mut dismissed);
        assert_eq!(shown(&config, &mut dismissed), [Warning::LockVolume]);
        assert_eq!(shown(&config, &mut load()), [Warning::LockVolume]);
        shown(&Config { packet_mode: PacketMode::Single, ..config }, &mut dismissed);
        assert_eq!(shown(&config, &mut dismissed), [Warning::LockVolume, Warning::AudioBuffer]);
    }

    #[test]
    fn a_dismissal_for_one_model_does_not_cover_the_other() {
        let mut dismissed = Dismissed::default();
        let forced = |controller_mode| Config { controller_mode, ..Config::default() };
        dismissed.insert("controller-mode", "dualsense");
        assert_eq!(shown(&forced(ControllerMode::DualSense), &mut dismissed), []);
        assert_eq!(shown(&forced(ControllerMode::DualSenseEdge), &mut dismissed), [Warning::ControllerMode]);
    }
}
