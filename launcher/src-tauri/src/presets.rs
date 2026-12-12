//! COCAINE: the `COCAINE | RTX 3070 Ti 8GB` hardware profile and its four
//! presets for 2560x1440.
//!
//! Every value is a choice of the runtime's own settings table
//! (`crates/larp-game/src/settings.rs`, checked by the tests below), so a
//! preset can never write a value the game would ignore.
//!
//! These are reasoned starting points, **not measured results**: the
//! rationale of each says what it trades. Confirm on your own machine with
//! a benchmark capture (Performance page, or `docs/cocaine/BENCHMARKING.md`).
//!
//! Why these values (from the source and upstream's own figures, see
//! `docs/cocaine/AUDIT.md`):
//! - **Series S everywhere.** The Series X preset sizes the title's pools
//!   for a 10+ GB card; upstream's crash notes and PC Setup recommend Series
//!   S below 11 GB.
//! - **Ray Reconstruction off.** It needs extra VRAM on top of Super
//!   Resolution, which an 8 GB card at 1440p cannot spare without pushing
//!   memory past the budget (the documented path to a device removal).
//! - **Frame rate 60.** The title's clock tops out at 60; a 180 Hz display
//!   is filled by frame generation and VRR, not by the title.
//! - **Frame generation** on RTX 30 runs through the third-party
//!   MFG-Unlocker, which the launcher's crash diagnosis already names as a
//!   common crash source. The Stability preset turns it off.

use serde::Serialize;

/// The profile's name, as shown in the launcher.
pub const PROFILE: &str = "COCAINE | RTX 3070 Ti 8GB";

/// The launcher options a preset sets (`config.launch`).
#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Launch {
    pub console: &'static str,
    pub resolution: &'static str,
    pub use_mfg_unlocker: bool,
    pub lazy_pipelines: bool,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub rationale: &'static str,
    /// `settings.ini` keys and values.
    pub settings: &'static [(&'static str, &'static str)],
    pub launch: Launch,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub name: &'static str,
    pub target: &'static str,
    pub note: &'static str,
    pub presets: &'static [Preset],
}

const LAUNCH: Launch = Launch {
    console: "series-s",
    resolution: "2560x1440",
    use_mfg_unlocker: true,
    lazy_pipelines: false,
};

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "quality",
        name: "Quality",
        summary: "DLSS Quality · DLSS FG 2× · full textures",
        rationale: "Sharpest of the four presets: DLSS Quality renders at 1712x960. \
                    Ray Reconstruction stays off to keep VRAM under the budget. Frame generation doubles \
                    presented frames for the 180 Hz display.",
        settings: &[
            ("display_mode", "borderless"),
            ("frame_rate", "60"),
            ("upscaler", "dlss"),
            ("upscaler_mode", "quality"),
            ("ray_reconstruction", "off"),
            ("frame_generation", "2x"),
            ("frame_generator", "dlss"),
            ("reflex", "on"),
            ("texture_detail", "full"),
            ("draw_scale", "100%"),
            ("crowd_density", "100%"),
            ("traffic_density", "100%"),
        ],
        launch: LAUNCH,
    },
    Preset {
        id: "balanced",
        name: "Balanced",
        summary: "DLSS Balanced · DLSS FG 2× · full textures",
        rationale: "The recommended default: DLSS Balanced renders at 1488x832, which frees GPU time \
                    and a little VRAM over Quality at a small cost in sharpness. Full texture detail and \
                    world density.",
        settings: &[
            ("display_mode", "borderless"),
            ("frame_rate", "60"),
            ("upscaler", "dlss"),
            ("upscaler_mode", "balanced"),
            ("ray_reconstruction", "off"),
            ("frame_generation", "2x"),
            ("frame_generator", "dlss"),
            ("reflex", "on"),
            ("texture_detail", "full"),
            ("draw_scale", "100%"),
            ("crowd_density", "100%"),
            ("traffic_density", "100%"),
        ],
        launch: LAUNCH,
    },
    Preset {
        id: "performance",
        name: "Performance",
        summary: "DLSS Performance · DLSS FG 2× · textures −1 · 80% draw distance",
        rationale: "Highest frame rate: DLSS Performance renders at 1280x720. Draw distance and density at 80% \
                    and 75% cut the CPU draw-call load that limits the open world. Textures one level down \
                    leave the most VRAM headroom.",
        settings: &[
            ("display_mode", "borderless"),
            ("frame_rate", "60"),
            ("upscaler", "dlss"),
            ("upscaler_mode", "performance"),
            ("ray_reconstruction", "off"),
            ("frame_generation", "2x"),
            ("frame_generator", "dlss"),
            ("reflex", "on"),
            ("texture_detail", "1 level down"),
            ("draw_scale", "80%"),
            ("crowd_density", "75%"),
            ("traffic_density", "75%"),
            ("motion_blur", "off"),
        ],
        launch: LAUNCH,
    },
    Preset {
        id: "stability",
        name: "Stability",
        summary: "DLSS Balanced · no frame generation · textures −1",
        rationale: "Fewest moving parts, for crash hunting or long sessions. No frame generation and no \
                    MFG-Unlocker, a common crash source on RTX 30. Textures one level down keep VRAM well \
                    under the budget. Reflex stays on for steady pacing. Use it as the known-good baseline.",
        settings: &[
            ("display_mode", "borderless"),
            ("frame_rate", "60"),
            ("upscaler", "dlss"),
            ("upscaler_mode", "balanced"),
            ("ray_reconstruction", "off"),
            ("frame_generation", "off"),
            ("reflex", "on"),
            ("texture_detail", "1 level down"),
            ("draw_scale", "100%"),
            ("crowd_density", "100%"),
            ("traffic_density", "100%"),
        ],
        launch: Launch {
            use_mfg_unlocker: false,
            ..LAUNCH
        },
    },
];

pub fn profile() -> Profile {
    Profile {
        name: PROFILE,
        target: "2560x1440 · 180 Hz · Ryzen 7 5800X · 32 GB",
        note: "Starting points reasoned from the source, not measured. Record a benchmark on your PC before \
               and after changing preset.",
        presets: PRESETS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SETTINGS;

    fn choice_exists(key: &str, value: &str) -> bool {
        SETTINGS
            .iter()
            .find(|d| d.key == key)
            .is_some_and(|d| d.choices.iter().any(|c| c.text == value))
    }

    #[test]
    fn every_preset_value_is_a_choice_the_game_reads() {
        for preset in PRESETS {
            for (key, value) in preset.settings {
                let def = SETTINGS
                    .iter()
                    .find(|d| d.key == *key)
                    .unwrap_or_else(|| panic!("{}: unknown key {key}", preset.id));
                assert!(
                    !def.at_launch() && !def.ini_only(),
                    "{}: {key} is not written through settings.ini by the launcher",
                    preset.id
                );
                assert!(
                    choice_exists(key, value),
                    "{}: {key} = {value} is not a choice",
                    preset.id
                );
            }
            assert!(
                choice_exists("resolution", preset.launch.resolution),
                "{}",
                preset.id
            );
            assert!(matches!(preset.launch.console, "series-s" | "series-x"));
        }
    }

    #[test]
    fn presets_are_distinct_and_keys_are_not_repeated() {
        let mut ids: Vec<_> = PRESETS.iter().map(|p| p.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 4);
        for preset in PRESETS {
            let mut keys: Vec<_> = preset.settings.iter().map(|(k, _)| *k).collect();
            keys.sort();
            let n = keys.len();
            keys.dedup();
            assert_eq!(keys.len(), n, "{} repeats a key", preset.id);
        }
    }

    #[test]
    fn stability_runs_without_frame_generation_or_its_unlocker() {
        let s = PRESETS.iter().find(|p| p.id == "stability").unwrap();
        assert!(s.settings.contains(&("frame_generation", "off")));
        assert!(!s.launch.use_mfg_unlocker);
    }

    #[test]
    fn frame_generation_always_names_its_generator() {
        for preset in PRESETS {
            let fg = preset
                .settings
                .iter()
                .find(|(k, _)| *k == "frame_generation")
                .unwrap()
                .1;
            if fg != "off" {
                assert!(
                    preset.settings.iter().any(|(k, _)| *k == "frame_generator"),
                    "{}",
                    preset.id
                );
            }
        }
    }
}
