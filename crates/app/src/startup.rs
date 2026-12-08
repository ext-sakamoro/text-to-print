//! What the app starts in the background when it opens
//!
//! The shipped binary has exactly one value, [`Startup::SHIPPED`]: the update
//! check and the model download both start The fields are private, so code
//! outside this module (`main.rs` included) cannot make another value; the
//! only other one, [`Startup::CAPTURE`], exists in test builds only (the frame
//! capture of `scripts/frame_capture.sh` must not reach the network or write
//! gigabytes, and both would change what the frames show)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Startup {
    update_check: bool,
    model_download: bool,
}

impl Startup {
    /// The shipped app: check for an update, download the model when missing
    pub const SHIPPED: Self = Self {
        update_check: true,
        model_download: true,
    };

    /// Frame capture: no update check, no model download (and so no sidecar)
    #[cfg(test)]
    pub const CAPTURE: Self = Self {
        update_check: false,
        model_download: false,
    };

    pub fn update_check(self) -> bool {
        self.update_check
    }

    pub fn model_download(self) -> bool {
        self.model_download
    }
}

#[cfg(test)]
mod tests {
    use super::Startup;

    /// the shipped value starts both: turning either off in SHIPPED would ship an
    /// app that never offers an update or never gets its model
    #[test]
    fn the_shipped_app_checks_for_updates_and_downloads_the_model() {
        assert!(Startup::SHIPPED.update_check());
        assert!(Startup::SHIPPED.model_download());
    }

    #[test]
    fn the_capture_starts_neither() {
        assert!(!Startup::CAPTURE.update_check());
        assert!(!Startup::CAPTURE.model_download());
        assert_ne!(Startup::CAPTURE, Startup::SHIPPED);
    }
}
