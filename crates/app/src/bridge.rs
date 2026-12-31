use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub mod archive;
mod config_store;
pub mod content_path;
pub mod domain;
pub mod gma;
pub mod library;
pub mod library_watch;
pub mod materials;
pub mod metadata_snapshot;
pub mod native;
pub mod prepare_publish;
pub mod publish;
pub mod snapshot;
pub mod tasks;
pub mod ui_error;
pub mod vpk;
pub mod workshop_text;

pub use self::gma::{ExtractDestination, ExtractionOverwriteMode};
pub use gmpublished_backend::{
    AppDataSnapshot as BackendAppDataSnapshot, Settings as BackendSettings, TitlebarPreference,
};

const UI_SETTINGS_SCHEMA_VERSION: u64 = 1;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum UiDensity {
    #[default]
    Comfortable,
    Compact,
}

impl UiDensity {
    pub const fn as_value(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }

    pub fn from_value(value: &str) -> Option<Self> {
        match value {
            "comfortable" => Some(Self::Comfortable),
            "compact" => Some(Self::Compact),
            _ => None,
        }
    }
}

pub const DEFAULT_TEXT_SIZE_PERCENT: u16 = 100;
pub const MIN_TEXT_SIZE_PERCENT: u16 = 90;
pub const MAX_TEXT_SIZE_PERCENT: u16 = 150;
pub const TEXT_SIZE_STEP: u16 = 5;

pub fn valid_text_size_percent(value: u16) -> bool {
    (MIN_TEXT_SIZE_PERCENT..=MAX_TEXT_SIZE_PERCENT).contains(&value)
        && value.is_multiple_of(TEXT_SIZE_STEP)
}

/// Iced-only preferences that are not part of the shared backend appdata settings.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UiSettings {
    pub(crate) play_gifs_by_default: bool,
    pub(crate) download_count_format: DownloadCountFormat,
    pub(crate) theme_preset: ThemePreset,
    pub(crate) density: UiDensity,
    pub(crate) text_size_percent: u16,
    pub(crate) reduce_motion: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            play_gifs_by_default: false,
            download_count_format: DownloadCountFormat::default(),
            theme_preset: ThemePreset::default(),
            density: UiDensity::default(),
            text_size_percent: DEFAULT_TEXT_SIZE_PERCENT,
            reduce_motion: false,
        }
    }
}

impl UiSettings {
    #[cfg(test)]
    pub(crate) fn from_settings(settings: &Settings) -> Self {
        Self {
            play_gifs_by_default: settings.ui.play_gifs_by_default,
            download_count_format: settings.ui.download_count_format,
            theme_preset: settings.ui.theme_preset,
            density: settings.ui.density,
            text_size_percent: settings.ui.text_size_percent,
            reduce_motion: settings.ui.reduce_motion,
        }
    }

    /// Parses UI settings with per-field defaults. Returns `None` for newer
    /// versions so saving cannot overwrite fields this build does not understand.
    fn from_json_value(value: &serde_json::Value) -> Option<Self> {
        let dto = serde_json::from_value::<UiSettingsDto>(value.clone()).ok()?;
        (dto.version <= UI_SETTINGS_SCHEMA_VERSION).then(|| Self::from_dto(&dto))
    }

    fn from_dto(dto: &UiSettingsDto) -> Self {
        let defaults = Self::default();
        Self {
            play_gifs_by_default: dto
                .play_gifs_by_default
                .unwrap_or(defaults.play_gifs_by_default),
            download_count_format: dto
                .download_count_format
                .as_deref()
                .and_then(DownloadCountFormat::from_value)
                .unwrap_or(defaults.download_count_format),
            theme_preset: dto
                .theme_preset
                .as_deref()
                .and_then(ThemePreset::from_value)
                .unwrap_or(defaults.theme_preset),
            density: dto
                .density
                .as_deref()
                .and_then(UiDensity::from_value)
                .unwrap_or_default(),
            text_size_percent: dto
                .text_size_percent
                .filter(|value| valid_text_size_percent(*value))
                .unwrap_or(DEFAULT_TEXT_SIZE_PERCENT),
            reduce_motion: dto.reduce_motion.unwrap_or(defaults.reduce_motion),
        }
    }

    fn to_json_value(&self) -> serde_json::Value {
        let dto = UiSettingsDto {
            version: UI_SETTINGS_SCHEMA_VERSION,
            play_gifs_by_default: Some(self.play_gifs_by_default),
            download_count_format: Some(self.download_count_format.as_value().to_owned()),
            theme_preset: Some(self.theme_preset.as_value().to_owned()),
            density: Some(self.density.as_value().to_owned()),
            text_size_percent: Some(self.text_size_percent),
            reduce_motion: Some(self.reduce_motion),
        };
        serde_json::to_value(dto).unwrap_or_default()
    }
}

/// Missing or invalid fields use their defaults without rejecting the whole settings file.
#[derive(Deserialize, Serialize)]
struct UiSettingsDto {
    #[serde(default)]
    version: u64,
    #[serde(default, deserialize_with = "lenient_field")]
    play_gifs_by_default: Option<bool>,
    #[serde(default, deserialize_with = "lenient_field")]
    download_count_format: Option<String>,
    #[serde(default, deserialize_with = "lenient_field")]
    theme_preset: Option<String>,
    #[serde(default, deserialize_with = "lenient_field")]
    density: Option<String>,
    #[serde(default, deserialize_with = "lenient_field")]
    text_size_percent: Option<u16>,
    #[serde(default, deserialize_with = "lenient_field")]
    reduce_motion: Option<bool>,
}

/// Treat a field with the wrong type as absent.
fn lenient_field<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub(crate) backend: BackendSettings,
    pub(crate) ui: UiSettings,
    persisted_ui: Option<PersistedUi>,
}

#[derive(Clone, Debug, PartialEq)]
struct PersistedUi {
    value: serde_json::Value,
    decoded: UiSettings,
}

impl Settings {
    pub(crate) fn from_backend(backend: BackendSettings) -> Self {
        let persisted_ui = backend.ui.as_ref().map(|value| {
            let decoded = UiSettings::from_json_value(value).unwrap_or_default();
            PersistedUi {
                value: value.clone(),
                decoded,
            }
        });
        let ui = persisted_ui
            .as_ref()
            .map_or_else(UiSettings::default, |source| source.decoded.clone());
        Self {
            backend,
            ui,
            persisted_ui,
        }
    }

    pub(crate) fn to_backend(&self) -> BackendSettings {
        let mut backend = self.backend.clone();
        backend.ui = Some(
            self.persisted_ui
                .as_ref()
                .filter(|source| source.decoded == self.ui)
                .map_or_else(|| self.ui.to_json_value(), |source| source.value.clone()),
        );
        backend
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppPaths {
    pub(crate) settings_file: PathBuf,
    pub(crate) default_user_data_dir: PathBuf,
    pub(crate) default_temp_dir: PathBuf,
    pub(crate) default_downloads_dir: Option<PathBuf>,
    pub(crate) temp_dir: PathBuf,
    pub(crate) user_data_dir: PathBuf,
    pub(crate) downloads_dir: Option<PathBuf>,
    pub(crate) gmod_dir: Option<PathBuf>,
}

impl AppPaths {
    pub(crate) fn from_backend(snapshot: &BackendAppDataSnapshot) -> Self {
        let paths = &snapshot.paths;
        Self {
            settings_file: paths.settings_file.clone(),
            default_user_data_dir: paths.default_user_data_dir.clone(),
            default_temp_dir: paths.default_temp_dir.clone(),
            default_downloads_dir: paths.default_downloads_dir.clone(),
            temp_dir: paths.temp_dir.clone(),
            user_data_dir: paths.user_data_dir.clone(),
            downloads_dir: paths.downloads_dir.clone(),
            gmod_dir: paths.gmod_dir.clone(),
        }
    }

    pub(crate) fn resolve_with_defaults(settings: &Settings, mut defaults: Self) -> Self {
        defaults.temp_dir = valid_dir(settings.backend.temp.as_deref())
            .unwrap_or_else(|| defaults.default_temp_dir.clone());
        defaults.user_data_dir = valid_dir(settings.backend.user_data.as_deref())
            .unwrap_or_else(|| defaults.default_user_data_dir.clone());
        defaults.downloads_dir = valid_dir(settings.backend.downloads.as_deref())
            .or_else(|| defaults.default_downloads_dir.clone());
        let default_gmod_dir = defaults.gmod_dir.take();
        defaults.gmod_dir = valid_dir(settings.backend.gmod.as_deref())
            .or_else(|| default_gmod_dir.and_then(|path| path.is_dir().then_some(path)));
        defaults
    }
}

pub fn appdata_snapshot_from_backend(snapshot: BackendAppDataSnapshot) -> (Settings, AppPaths) {
    let paths = AppPaths::from_backend(&snapshot);
    let settings = Settings::from_backend(snapshot.settings);
    (settings, paths)
}

fn valid_dir(path: Option<&Path>) -> Option<PathBuf> {
    path.filter(|path| path.is_dir()).map(Path::to_path_buf)
}

pub fn validate_gmod(path: impl AsRef<Path>) -> bool {
    gmpublished_backend::validate_gmod(path.as_ref().to_path_buf())
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ThemePreset {
    Dark,
    Light,
    ClassicSource,
    #[default]
    Auto,
}

impl ThemePreset {
    pub(crate) const fn accent_colors(self) -> (u32, u32, u32) {
        match self {
            Self::Dark => (0x0000_6DC7, 0x0030_A661, 0x00A8_0000),
            Self::Light => (0x0000_6DC7, 0x0025_8F52, 0x00B3_261E),
            Self::ClassicSource => (0x00E0_8A2E, 0x0087_9A57, 0x00B8_5E42),
            Self::Auto => Self::Dark.accent_colors(),
        }
    }

    pub(crate) const fn as_value(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Dark => "dark",
            Self::Light => "light",
            Self::ClassicSource => "classic_source",
        }
    }

    pub(crate) fn from_value(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "classic_source" => Some(Self::ClassicSource),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SystemColorScheme {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EffectiveThemePreset {
    Dark,
    Light,
    ClassicSource,
}

pub const fn effective_theme_preset(
    stored: ThemePreset,
    system: SystemColorScheme,
) -> EffectiveThemePreset {
    match stored {
        ThemePreset::Auto => match system {
            SystemColorScheme::Dark => EffectiveThemePreset::Dark,
            SystemColorScheme::Light => EffectiveThemePreset::Light,
        },
        ThemePreset::Dark => EffectiveThemePreset::Dark,
        ThemePreset::Light => EffectiveThemePreset::Light,
        ThemePreset::ClassicSource => EffectiveThemePreset::ClassicSource,
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DownloadCountFormat {
    #[default]
    Automatic,
    Comma,
    Period,
    Space,
    Plain,
}

impl DownloadCountFormat {
    pub(crate) const fn as_value(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Comma => "comma",
            Self::Period => "period",
            Self::Space => "space",
            Self::Plain => "plain",
        }
    }

    pub(crate) fn from_value(value: &str) -> Option<Self> {
        match value {
            "automatic" => Some(Self::Automatic),
            "comma" => Some(Self::Comma),
            "period" => Some(Self::Period),
            "space" => Some(Self::Space),
            "plain" => Some(Self::Plain),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn backend_settings_survive_a_round_trip_through_the_bridge() {
        let mut backend = BackendSettings {
            gmod: Some(PathBuf::from("/games/gmod")),
            ignore_globs: vec!["materials/private/*".to_owned()],
            destinations: vec![PathBuf::from("/extract/here")],
            color_neutral: 0x00AA_BBCC,
            ..BackendSettings::default()
        };
        backend.my_workshop_local_paths.insert(
            gmpublished_backend::WorkshopId::new(4321).expect("fixture ids are nonzero"),
            PathBuf::from("/addons/mine"),
        );

        let settings = Settings::from_backend(backend.clone());
        backend.ui = Some(UiSettings::default().to_json_value());

        assert_eq!(settings.to_backend(), backend);
    }

    #[test]
    fn ui_settings_defaults_missing_and_malformed_values_by_field() {
        assert_eq!(
            UiSettings::from_json_value(&serde_json::json!({
                "version": 1,
                "download_count_format": "space",
                "theme_preset": "dark",
            })),
            Some(UiSettings {
                play_gifs_by_default: false,
                download_count_format: DownloadCountFormat::Space,
                theme_preset: ThemePreset::Dark,
                ..UiSettings::default()
            })
        );

        assert_eq!(
            UiSettings::from_json_value(&serde_json::json!({
                "play_gifs_by_default": "yes",
                "download_count_format": "grouped",
                "theme_preset": "system",
            })),
            Some(UiSettings::default())
        );

        // A file from a newer build carries fields this one would drop, so
        // adopting it would rewrite the user's settings in a smaller shape.
        assert_eq!(
            UiSettings::from_json_value(&serde_json::json!({
                "version": UI_SETTINGS_SCHEMA_VERSION + 1,
                "theme_preset": "dark",
            })),
            None
        );
    }

    #[test]
    fn ui_settings_round_trip_through_combined_document() {
        let settings = UiSettings {
            play_gifs_by_default: false,
            download_count_format: DownloadCountFormat::Period,
            theme_preset: ThemePreset::ClassicSource,
            density: UiDensity::Compact,
            text_size_percent: 125,
            reduce_motion: true,
        };
        let value = settings.to_json_value();
        let backend = BackendSettings {
            ui: Some(value.clone()),
            ..BackendSettings::default()
        };

        assert_eq!(Settings::from_backend(backend).ui, settings);
        assert_eq!(value["version"], UI_SETTINGS_SCHEMA_VERSION);
        assert_eq!(value["play_gifs_by_default"], false);
        assert_eq!(value["download_count_format"], "period");
        assert_eq!(value["theme_preset"], "classic_source");
        assert_eq!(value["density"], "compact");
        assert_eq!(value["text_size_percent"], 125);
        assert_eq!(value["reduce_motion"], true);
    }

    #[test]
    fn display_fields_default_independently_of_other_valid_preferences() {
        for invalid in [
            serde_json::json!(null),
            serde_json::json!("125"),
            serde_json::json!(89),
            serde_json::json!(151),
            serde_json::json!(123),
            serde_json::json!(-1),
        ] {
            let value = serde_json::json!({
                "version": 1, "density": "unknown", "text_size_percent": invalid,
                "theme_preset": "light", "download_count_format": "space",
            });
            let decoded = UiSettings::from_json_value(&value).expect("supported schema");
            assert_eq!(decoded.density, UiDensity::Comfortable);
            assert_eq!(decoded.text_size_percent, 100);
            assert_eq!(decoded.theme_preset, ThemePreset::Light);
            assert_eq!(decoded.download_count_format, DownloadCountFormat::Space);
        }
        let decoded = UiSettings::from_json_value(&serde_json::json!({
            "density": 42, "text_size_percent": 150,
        }))
        .expect("supported schema");
        assert_eq!(decoded.density, UiDensity::Comfortable);
        assert_eq!(decoded.text_size_percent, 150);
    }

    #[test]
    fn reduced_motion_defaults_leniently_without_losing_other_fields() {
        for invalid in [
            serde_json::json!(null),
            serde_json::json!("true"),
            serde_json::json!(1),
        ] {
            let decoded = UiSettings::from_json_value(&serde_json::json!({
                "version": 1, "reduce_motion": invalid, "density": "compact", "text_size_percent": 125,
            })).expect("supported schema");
            assert!(!decoded.reduce_motion);
            assert_eq!(decoded.density, UiDensity::Compact);
            assert_eq!(decoded.text_size_percent, 125);
        }
        assert!(
            !UiSettings::from_json_value(&serde_json::json!({"version": 1}))
                .unwrap()
                .reduce_motion
        );
        assert!(
            UiSettings::from_json_value(&serde_json::json!({"reduce_motion": true}))
                .unwrap()
                .reduce_motion
        );
    }

    #[test]
    fn untouched_newer_ui_document_is_preserved_by_backend_changes() {
        let newer_ui = serde_json::json!({
            "version": UI_SETTINGS_SCHEMA_VERSION + 1,
            "future_theme_engine": { "contrast": 1.25 },
        });
        let backend = BackendSettings {
            ui: Some(newer_ui.clone()),
            ..BackendSettings::default()
        };
        let mut settings = Settings::from_backend(backend);

        settings.backend.sounds = false;

        assert_eq!(settings.to_backend().ui, Some(newer_ui));
    }

    #[test]
    fn backend_appdata_gmod_fallback_path_projects_into_app_paths() {
        let temp = tempfile::tempdir().expect("tempdir");
        let gmod_dir = temp.path().join("GarrysMod");
        let temp_dir = temp.path().join("temp");
        let user_data_dir = temp.path().join("user-data");
        fs::create_dir_all(&gmod_dir).expect("gmod dir");
        fs::create_dir_all(&temp_dir).expect("temp dir");
        fs::create_dir_all(&user_data_dir).expect("user data dir");

        let (settings, paths) = appdata_snapshot_from_backend(BackendAppDataSnapshot {
            settings: BackendSettings::default(),
            settings_revision: 0,
            version: "test",
            paths: gmpublished_backend::AppDataPathsSnapshot {
                settings_file: temp.path().join("settings.json"),
                default_user_data_dir: user_data_dir.clone(),
                default_temp_dir: temp_dir.clone(),
                default_downloads_dir: None,
                temp_dir,
                user_data_dir,
                downloads_dir: None,
                gmod_dir: Some(gmod_dir.clone()),
            },
        });

        assert!(settings.backend.gmod.is_none());
        assert_eq!(paths.gmod_dir, Some(gmod_dir));
    }

    #[test]
    fn backend_appdata_downloads_fallback_path_projects_into_app_paths() {
        let temp = tempfile::tempdir().expect("tempdir");
        let downloads_dir = temp.path().join("Downloads");
        let temp_dir = temp.path().join("temp");
        let user_data_dir = temp.path().join("user-data");
        fs::create_dir_all(&downloads_dir).expect("downloads dir");
        fs::create_dir_all(&temp_dir).expect("temp dir");
        fs::create_dir_all(&user_data_dir).expect("user data dir");

        let (settings, paths) = appdata_snapshot_from_backend(BackendAppDataSnapshot {
            settings: BackendSettings::default(),
            settings_revision: 0,
            version: "test",
            paths: gmpublished_backend::AppDataPathsSnapshot {
                settings_file: temp.path().join("settings.json"),
                default_user_data_dir: user_data_dir.clone(),
                default_temp_dir: temp_dir.clone(),
                default_downloads_dir: Some(downloads_dir.clone()),
                temp_dir,
                user_data_dir,
                downloads_dir: Some(downloads_dir.clone()),
                gmod_dir: None,
            },
        });

        assert!(settings.backend.downloads.is_none());
        assert_eq!(paths.default_downloads_dir, Some(downloads_dir.clone()));
        assert_eq!(paths.downloads_dir, Some(downloads_dir.clone()));

        let mut settings_with_invalid_override = settings;
        settings_with_invalid_override.backend.downloads =
            Some(temp.path().join("missing-downloads"));
        let resolved = AppPaths::resolve_with_defaults(&settings_with_invalid_override, paths);
        assert_eq!(resolved.downloads_dir, Some(downloads_dir));
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsPersistError {
    #[error(transparent)]
    AppData(#[from] gmpublished_backend::SettingsError),
}

impl gmpublished_backend::HasErrorKey for SettingsPersistError {
    fn error_key(&self) -> gmpublished_backend::ErrorKey {
        gmpublished_backend::error_keys::IO_ERROR
    }

    fn error_detail(&self) -> Option<String> {
        Some(self.to_string())
    }
}
