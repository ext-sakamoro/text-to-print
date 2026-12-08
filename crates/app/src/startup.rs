//! What the app starts in the background when it opens
//!
//! The shipped binary has exactly one value, [`Startup::SHIPPED`]: every task
//! below starts The fields are private, so code outside this module (`main.rs`
//! included) cannot make another value; the only other one, `Startup::CAPTURE`,
//! exists in test builds only (the frame capture of `scripts/frame_capture.sh`
//! must not reach the network or write gigabytes, and both would change what the
//! frames show)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Startup {
    update_check: bool,
    model_download: bool,
    presets_sync: bool,
    gallery_fetch: bool,
    share_sweep: bool,
}

impl Startup {
    /// The shipped app: check for an update, download the model when missing,
    /// fetch the latest presets and the gallery list, send queued shares
    pub const SHIPPED: Self = Self {
        update_check: true,
        model_download: true,
        presets_sync: true,
        gallery_fetch: true,
        share_sweep: true,
    };

    /// Frame capture: no network at all and no model download (and so no sidecar)
    #[cfg(test)]
    pub const CAPTURE: Self = Self {
        update_check: false,
        model_download: false,
        presets_sync: false,
        gallery_fetch: false,
        share_sweep: false,
    };

    /// Test of the wiring only: the three network tasks of `AppState` on, the
    /// update check and the model download (gigabytes) off
    #[cfg(test)]
    pub const NETWORK: Self = Self {
        update_check: false,
        model_download: false,
        presets_sync: true,
        gallery_fetch: true,
        share_sweep: true,
    };

    pub fn update_check(self) -> bool {
        self.update_check
    }

    pub fn model_download(self) -> bool {
        self.model_download
    }

    /// the preset sync still also follows the user's setting and
    /// `TTP_PRESETS_SYNC_DISABLE`; this only adds a way to keep it off
    pub fn presets_sync(self) -> bool {
        self.presets_sync
    }

    pub fn gallery_fetch(self) -> bool {
        self.gallery_fetch
    }

    pub fn share_sweep(self) -> bool {
        self.share_sweep
    }
}

#[cfg(test)]
mod tests {
    use super::Startup;

    /// the shipped value starts every task: turning one off in SHIPPED would ship
    /// an app that never offers an update, never gets its model, never refreshes
    /// its presets or gallery, or never sends a queued share
    #[test]
    fn the_shipped_app_checks_for_updates_and_downloads_the_model() {
        let s = Startup::SHIPPED;
        assert!(s.update_check());
        assert!(s.model_download());
        assert!(s.presets_sync());
        assert!(s.gallery_fetch());
        assert!(s.share_sweep());
    }

    #[test]
    fn the_capture_starts_nothing() {
        let s = Startup::CAPTURE;
        assert!(!s.update_check());
        assert!(!s.model_download());
        assert!(!s.presets_sync());
        assert!(!s.gallery_fetch());
        assert!(!s.share_sweep());
        assert_ne!(s, Startup::SHIPPED);
    }
}
