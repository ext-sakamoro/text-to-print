//! Frame capture of the real app: every tab of [`crate::App`], drawn offscreen
//! through wgpu at a fixed size and a fixed number of frames, written as PNG
//!
//! Run through `scripts/frame_capture.sh <dir>`, which runs this twice and fails
//! unless both runs give the same bytes The script header lists what is held
//! fixed and why

use std::path::{Path, PathBuf};

use eframe::egui;
use egui_kittest::Harness;

use crate::startup::Startup;
use crate::{App, Tab};

/// the shipped window size (`main.rs`)
const SIZE: [f32; 2] = [1200.0, 800.0];
/// a fixed scale instead of the screen's
const PIXELS_PER_POINT: f32 = 2.0;
/// frames run on each tab before it is drawn, at a fixed step
const STEPS_PER_TAB: usize = 8;
const STEP_DT: f32 = 0.25;
/// the signing seed and profile id the app would otherwise draw at random
const IDENTITY_SEED: [u8; 32] = [0x5a; 32];
const PROFILE_ID: &str = "00000000-0000-4000-8000-000000000000";

const TABS: [(Tab, &str); 5] = [
    (Tab::Generate, "generate"),
    (Tab::Gallery, "gallery"),
    (Tab::History, "history"),
    (Tab::Settings, "settings"),
    (Tab::About, "about"),
];

/// writes the fixed identity and profile id into an empty data directory, so the
/// app reads them instead of drawing new ones
fn seed_data_dir(data_dir: &Path) {
    assert!(
        !data_dir.exists(),
        "{} must not exist: the capture starts from an empty data directory",
        data_dir.display()
    );
    std::fs::create_dir_all(data_dir).expect("create the data directory");
    std::fs::write(data_dir.join("identity.key"), IDENTITY_SEED).expect("write identity.key");
    std::fs::write(data_dir.join("profile_id"), PROFILE_ID).expect("write profile_id");
}

#[test]
#[ignore = "frame capture: run through scripts/frame_capture.sh"]
fn capture_every_tab() {
    let out = PathBuf::from(
        std::env::var("T2P_CAPTURE_DIR").expect("T2P_CAPTURE_DIR: where to write the frames"),
    );
    assert_eq!(
        std::env::var("APP_LANG").as_deref(),
        Ok("en"),
        "APP_LANG=en: the language must not come from the machine's locale"
    );
    // one fixed path for every run and every commit: Settings can show it
    let data_dir = PathBuf::from(
        std::env::var("T2P_CAPTURE_DATA").expect("T2P_CAPTURE_DATA: the fixed data directory"),
    );
    seed_data_dir(&data_dir);
    let identity = text_to_print_network::identity::Identity::load_or_create(&data_dir)
        .expect("load the fixed identity");

    let mut harness = Harness::builder()
        .with_size(egui::Vec2::from(SIZE))
        .with_pixels_per_point(PIXELS_PER_POINT)
        .with_step_dt(STEP_DT)
        .with_theme(egui::Theme::Dark)
        .with_accessibility_check(false)
        // the shipped app draws a missing glyph as a box (egui's default), and the
        // capture must show what ships; kittest would panic instead
        .allow_missing_glyphs()
        .with_context_setup(crate::configure_fonts)
        .wgpu()
        .build_eframe(|cc| {
            crate::register_mesh_resources(cc);
            let render_state = cc.wgpu_render_state.clone();
            App::with_startup(data_dir.clone(), render_state, identity, Startup::CAPTURE)
        });

    let mut written = 0usize;
    for (i, (tab, name)) in TABS.iter().enumerate() {
        harness.state_mut().current_tab = *tab;
        harness.run_steps(STEPS_PER_TAB);
        let image = harness
            .render()
            .unwrap_or_else(|e| panic!("render the {name} tab: {e}"));
        assert!(
            image.width() > 0 && image.height() > 0,
            "the {name} tab rendered an empty image"
        );
        let path = out.join(format!("{:02}_{name}.png", i + 1));
        image
            .save(&path)
            .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
        println!("frame_capture: wrote {}", path.display());
        written += 1;
    }
    assert_eq!(written, TABS.len(), "every tab is written");
}
