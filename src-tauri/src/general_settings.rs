use serde::Deserialize;

/// The default for `max_window_width`, in physical pixels
pub const DEFAULT_MAX_WINDOW_WIDTH: f64 = 1300.0;
/// The narrowest `max_window_width` that still makes a usable window, in physical pixels
pub const MIN_WINDOW_WIDTH: f64 = 400.0;

/// The settings the backend uses, from general-settings.yaml. The file has more, which only the
/// frontend uses (and validates). Those are ignored here, so a mistake in one of them can't stop
/// the backend reading these.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    /// Start with the window hidden
    pub start_minimised: bool,

    /// Keep the window above other windows
    pub always_on_top: bool,

    /// The shortcut that shows and hides the window. The platform's default if not set.
    pub global_shortcut: Option<String>,

    /// Start dynio when the user logs in
    pub run_at_startup: bool,

    /// The widest the window gets, in physical pixels. Everything else is sized from the width.
    pub max_window_width: f64,

    /// Show the window centred every time, instead of where it was last dragged to
    pub reshow_in_center: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            start_minimised: false,
            always_on_top: false,
            global_shortcut: None,
            run_at_startup: false,
            max_window_width: DEFAULT_MAX_WINDOW_WIDTH,
            reshow_in_center: false,
        }
    }
}

/// `width` made into a max window width that gives a usable window. One that isn't a number
/// falls back to the default, and one narrower than `MIN_WINDOW_WIDTH` (0 or negative too)
/// becomes that.
pub fn usable_window_width(width: f64) -> f64 {
    if width.is_finite() {
        width.max(MIN_WINDOW_WIDTH)
    } else {
        DEFAULT_MAX_WINDOW_WIDTH
    }
}
