use crate::app_audio::AudioApp;
use crate::config::SoundpadOutput;
use crate::engine_bridge::{EngineTelemetry, ModelLoadState};
use crate::i18n::Strings;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Home,
    Soundpad,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    Folders,
    Runtime,
    Engine,
    Microphone,
    Appearance,
}

impl SettingsSection {
    pub const ALL: [Self; 5] = [
        Self::Folders,
        Self::Runtime,
        Self::Engine,
        Self::Microphone,
        Self::Appearance,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Folders => 0,
            Self::Runtime => 1,
            Self::Engine => 2,
            Self::Microphone => 3,
            Self::Appearance => 4,
        }
    }
}

/// Pure scroll-spy resolver: returns whichever settings section currently leads
/// the upper 35% reading band of the viewport, snapping to `Folders` at the very top
/// and `Appearance` when scrolled to the bottom.
pub(super) fn detect_active_settings_section(
    viewport_top: f32,
    viewport_height: f32,
    section_tops: &[f32],
    at_top: bool,
    at_bottom: bool,
) -> SettingsSection {
    if at_top {
        return SettingsSection::Folders;
    }
    if at_bottom {
        return SettingsSection::Appearance;
    }
    let lead_band = (viewport_height * 0.35).max(96.0);
    let threshold = viewport_top + lead_band;
    let mut active = SettingsSection::Folders;
    for (idx, &top) in section_tops.iter().enumerate() {
        if let Some(&section) = SettingsSection::ALL.get(idx) {
            if top <= threshold {
                active = section;
            }
        }
    }
    active
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerAction {
    OpenSettings(SettingsSection),
    ShowEngineLogs,
}

#[derive(Debug, Clone)]
pub struct BannerNotice {
    pub message: String,
    pub is_error: bool,
    pub action: Option<BannerAction>,
}

impl BannerNotice {
    pub fn info(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            is_error: false,
            action: None,
        }
    }

    pub fn error(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            is_error: true,
            action: None,
        }
    }

    pub fn error_with_action(message: impl Into<String>, action: BannerAction) -> Self {
        Self {
            message: message.into(),
            is_error: true,
            action: Some(action),
        }
    }
}

pub(super) fn model_load_label(state: ModelLoadState, s: Strings) -> &'static str {
    match state {
        ModelLoadState::Idle => s.t("变声待机", "Voice Changer Idle"),
        ModelLoadState::Preparing => s.t("正在启动推理引擎", "Starting the Inference Engine"),
        ModelLoadState::Loading => s.t("正在加载模型", "Loading the Model"),
        ModelLoadState::WarmingUp => s.t("正在预热模型", "Warming Up the Model"),
        ModelLoadState::Ready => s.t("变声已就绪", "Voice Changer Ready"),
        ModelLoadState::Failed => s.t("模型加载失败", "Model Failed"),
    }
}

/// Truncate long filesystem paths to the trailing `keep_segments` components
/// (e.g. `...\EasyRVC\runtime`) while preserving short paths unchanged.
pub(super) fn truncate_display_path(path: &Path, keep_segments: usize) -> String {
    let full = path.display().to_string();
    if full.chars().count() <= 46 || keep_segments == 0 {
        return full;
    }
    let sep = if full.contains('\\') { '\\' } else { '/' };
    let parts: Vec<&str> = full.split(sep).filter(|s| !s.is_empty()).collect();
    if parts.len() <= keep_segments + 1 {
        return full;
    }
    let tail = parts[parts.len() - keep_segments..].join(&sep.to_string());
    format!("...{sep}{tail}")
}

#[derive(Clone)]
pub(super) enum SoundpadSource {
    File(String),
    App(AudioApp),
}

#[derive(Clone)]
pub(super) struct SoundpadPlayback {
    pub(super) source: SoundpadSource,
    pub(super) output: SoundpadOutput,
}

pub(super) struct PendingAudioStart {
    pub(super) request_id: u64,
    pub(super) cable_capture_id: Option<String>,
    pub(super) wait_for_model: bool,
    pub(super) soundpad_source: Option<SoundpadPlayback>,
}

impl PendingAudioStart {
    pub(super) fn can_route(&self, telemetry: &EngineTelemetry) -> bool {
        telemetry.request_id() == self.request_id
            && telemetry.running
            && (!self.wait_for_model || telemetry.model_load == ModelLoadState::Ready)
    }
}

pub(super) fn should_handle_sfx_finish(
    telemetry: &EngineTelemetry,
    handled_sfx_finish_id: u64,
) -> bool {
    telemetry.sfx_finished
        && telemetry.sfx_playback_id != 0
        && telemetry.sfx_playback_id != handled_sfx_finish_id
}

pub(super) fn has_unhandled_error(telemetry: &EngineTelemetry, handled_error_seq: u64) -> bool {
    telemetry.error_seq != handled_error_seq
}

pub(super) fn can_hide_vbcable_now(
    pending_stop_id: u64,
    enabled: bool,
    has_pending_start: bool,
    telemetry: &EngineTelemetry,
    child_alive: bool,
) -> bool {
    !enabled
        && !has_pending_start
        && !telemetry.running
        && (!child_alive || telemetry.stop_ack_request_id() >= pending_stop_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn route_waits_for_the_current_model_or_soundpad_stream() {
        let mut telemetry = EngineTelemetry::default();
        let mut pending = PendingAudioStart {
            request_id: telemetry.request_id(),
            cable_capture_id: Some("virtual".into()),
            wait_for_model: true,
            soundpad_source: None,
        };
        assert!(!pending.can_route(&telemetry));
        telemetry.running = true;
        telemetry.model_load = ModelLoadState::WarmingUp;
        assert!(!pending.can_route(&telemetry));
        telemetry.model_load = ModelLoadState::Ready;
        assert!(pending.can_route(&telemetry));
        pending.request_id += 1;
        assert!(!pending.can_route(&telemetry));
        pending.request_id = telemetry.request_id();
        pending.wait_for_model = false;
        telemetry.model_load = ModelLoadState::Idle;
        assert!(pending.can_route(&telemetry));
    }

    #[test]
    fn fast_sfx_failed_between_two_snapshots_is_not_dropped() {
        let mut snap1 = EngineTelemetry::default();
        snap1.running = true;
        snap1.sfx_playback_id = 4;
        snap1.sfx_finished = false;
        snap1.error_seq = 0;

        let mut handled_sfx_finish_id = 0u64;
        let mut handled_error_seq = 0u64;
        assert!(!should_handle_sfx_finish(&snap1, handled_sfx_finish_id));
        assert!(!has_unhandled_error(&snap1, handled_error_seq));

        let mut snap2 = snap1.clone();
        snap2.sfx_finished = true;
        snap2.last_error = Some("Audio file corrupt".into());
        snap2.error_seq = 1;
        let stored_telemetry = snap2.clone();

        assert!(should_handle_sfx_finish(&stored_telemetry, handled_sfx_finish_id));
        assert!(has_unhandled_error(&stored_telemetry, handled_error_seq));

        handled_sfx_finish_id = stored_telemetry.sfx_playback_id;
        handled_error_seq = stored_telemetry.error_seq;
        assert!(!should_handle_sfx_finish(&stored_telemetry, handled_sfx_finish_id));
        assert!(!has_unhandled_error(&stored_telemetry, handled_error_seq));

        let mut snap3 = stored_telemetry;
        snap3.sfx_playback_id = 5;
        snap3.sfx_finished = true;
        snap3.error_seq = 2;
        assert!(should_handle_sfx_finish(&snap3, handled_sfx_finish_id));
        assert!(has_unhandled_error(&snap3, handled_error_seq));
    }

    #[test]
    fn delayed_vbcable_hide_waits_for_matching_stop_ack_or_child_exit() {
        let mut telemetry = EngineTelemetry::default();
        telemetry.connected = false;
        telemetry.running = false;
        assert!(!can_hide_vbcable_now(3, false, false, &telemetry, true));
        telemetry.connected = true;
        assert!(!can_hide_vbcable_now(3, false, false, &telemetry, true));
        telemetry.running = true;
        assert!(!can_hide_vbcable_now(3, false, false, &telemetry, false));
        telemetry.running = false;
        assert!(can_hide_vbcable_now(3, false, false, &telemetry, false));
        assert!(!can_hide_vbcable_now(3, true, false, &telemetry, false));
        assert!(!can_hide_vbcable_now(3, false, true, &telemetry, false));
    }

    #[test]
    fn truncates_deep_paths_while_preserving_short_ones() {
        let short = PathBuf::from(r"C:\EasyRVC\models");
        assert_eq!(truncate_display_path(&short, 2), r"C:\EasyRVC\models");

        let long = PathBuf::from(
            r"C:\Users\69480\.gemini\antigravity\brain\554c8f73\scratch\live_qa\local\EasyRVC\runtime",
        );
        assert_eq!(truncate_display_path(&long, 2), r"...\EasyRVC\runtime");
    }

    #[test]
    fn scroll_spy_tracks_leading_settings_section_and_bottom() {
        // Fixed unscrolled content-space tops matching GPUI's `bounds_for_item()`
        let vp_origin_y = 60.0;
        let vp_h = 640.0; // 35% lead band = 224px
        let tops = [76.0, 380.0, 720.0, 1060.0, 1520.0];

        assert_eq!(
            detect_active_settings_section(vp_origin_y - 0.0, vp_h, &tops, true, false),
            SettingsSection::Folders
        );
        // Scrolling down 120px (scroll_y = -120): threshold = 60 + 120 + 224 = 404 >= 380 -> Runtime!
        assert_eq!(
            detect_active_settings_section(vp_origin_y - (-120.0), vp_h, &tops, false, false),
            SettingsSection::Runtime
        );
        // Scrolling down 460px (scroll_y = -460): threshold = 60 + 460 + 224 = 744 >= 720 -> Engine!
        assert_eq!(
            detect_active_settings_section(vp_origin_y - (-460.0), vp_h, &tops, false, false),
            SettingsSection::Engine
        );
        // Scrolling down 800px (scroll_y = -800): threshold = 60 + 800 + 224 = 1084 >= 1060 -> Microphone!
        assert_eq!(
            detect_active_settings_section(vp_origin_y - (-800.0), vp_h, &tops, false, false),
            SettingsSection::Microphone
        );
        // Bottom snap highlights Appearance even when Microphone top is still visible
        assert_eq!(
            detect_active_settings_section(vp_origin_y - (-800.0), vp_h, &tops, false, true),
            SettingsSection::Appearance
        );
    }
}
