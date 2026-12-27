//! Uses the window as a person does: clicks, types, and reads what is on the screen.
//! Set ANYCREATE_SHOTS to a folder to keep pictures of the states.

use anycreate::App;
use eframe::{
    egui::{Key, Modifiers, Role, vec2},
    egui_wgpu::{RendererOptions, WgpuSetup, WgpuSetupExisting},
    wgpu,
};
use egui_kittest::{Harness, kittest::Queryable};
use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{Duration, Instant},
};

const TEMPLATE: &str = include_str!("../../../templates/film.js");

/// One GPU for every test. On Linux, the Vulkan loader can crash when tests open and close their own side by side.
static GPU: LazyLock<WgpuSetupExisting> = LazyLock::new(|| {
    let mut setup = egui_kittest::wgpu::default_wgpu_setup();
    if let WgpuSetup::CreateNew(new) = &mut setup {
        new.instance_descriptor.flags = anycreate_render::gpu_flags();
    }
    let state = egui_kittest::wgpu::create_render_state(setup, RendererOptions::default());
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor { flags: anycreate_render::gpu_flags(), ..wgpu::InstanceDescriptor::new_without_display_handle() });
    WgpuSetupExisting { instance, adapter: state.adapter, device: state.device, queue: state.queue }
});

struct Desk {
    harness: Harness<'static, App>,
    folder: tempfile::TempDir,
}

impl Desk {
    fn new(source: &str) -> Self {
        Self::sized(source, 1440.0, 900.0, 0.0)
    }
    fn sized(source: &str, w: f32, h: f32, at: f64) -> Self {
        Self::beside(tempfile::tempdir().unwrap(), source, w, h, at)
    }
    /// Opens a film in a folder that already holds its files.
    fn beside(folder: tempfile::TempDir, source: &str, w: f32, h: f32, at: f64) -> Self {
        let path = folder.path().join("film.js");
        std::fs::write(&path, source).unwrap();
        let gpu = WgpuSetup::Existing(GPU.clone());
        let harness =
            Harness::builder().with_size(vec2(w, h)).with_pixels_per_point(2.0).wgpu_setup(gpu).build_eframe(move |cc| App::new(cc, &path, at).unwrap());
        Self { harness, folder }
    }
    fn path(&self) -> PathBuf {
        self.folder.path().join("film.js")
    }
    /// Steps the window until something is true. The engine works on other threads, so this takes real time.
    #[track_caller]
    fn until(&mut self, what: &str, ready: impl Fn(&Harness<App>) -> bool) {
        let start = Instant::now();
        while !ready(&self.harness) {
            assert!(start.elapsed() < Duration::from_secs(20), "waited too long: {what}");
            self.harness.step();
            std::thread::sleep(Duration::from_millis(4));
        }
        for _ in 0..3 {
            self.harness.step();
        }
    }
    #[track_caller]
    fn settle(&mut self) {
        self.harness.run_steps(2); // a click counts first, and asks for its own picture
        self.until("the picture is there", |h| h.state().settled());
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(8));
            self.harness.step();
        }
    }
    fn shot(&mut self, name: &str) {
        if let Some(folder) = std::env::var_os("ANYCREATE_SHOTS") {
            std::fs::create_dir_all(&folder).unwrap();
            self.harness.render().unwrap().save(Path::new(&folder).join(format!("{name}.png"))).unwrap();
        }
    }
    fn write(&mut self, text: &str) {
        self.harness.get_by_role(Role::MultilineTextInput).type_text(text);
        self.harness.run_steps(3);
    }
    fn end_of_script(&mut self) {
        self.harness.get_by_role(Role::MultilineTextInput).focus();
        self.harness.step();
        self.harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        self.harness.step();
        self.harness.key_press(Key::ArrowRight);
        self.harness.step();
    }
    fn line_of_error(&self) -> Option<u32> {
        self.harness.state().error().and_then(|e| e.line)
    }
}

#[test]
fn the_first_film_opens_and_plays() {
    let mut d = Desk::sized(TEMPLATE, 1440.0, 900.0, 5.0);
    d.settle();
    assert_eq!(d.harness.state().film().unwrap().layers.len(), 10);
    d.shot("1-open");
    d.harness.get_by_label("Play").click();
    d.until("the film plays", |h| h.state().now() > 5.3);
    assert!(d.harness.state().is_playing());
    d.harness.get_by_label("Pause").click();
    d.until("the film pauses", |h| !h.state().is_playing());
    let film_frame = d.harness.state().now() * 30.0;
    assert!((film_frame - film_frame.round()).abs() < 1e-3, "the playhead rests on a whole frame");
}

#[test]
fn a_change_in_the_script_changes_the_film_and_a_mistake_names_its_line() {
    let mut d = Desk::new("film({ duration: 4 });\nsolid('#305070');\n");
    d.settle();
    d.end_of_script();
    d.write("text('Hello');\n");
    d.until("the film has the words", |h| h.state().film().is_some_and(|f| f.layers.len() == 2));
    d.end_of_script();
    d.write("solid({ colour: '#fff' });");
    d.until("the mistake shows", |h| h.state().error().is_some());
    assert_eq!(d.line_of_error(), Some(4));
    d.harness.get_by_label_contains("Did you mean 'color'?");
    assert_eq!(d.harness.state().film().unwrap().layers.len(), 2, "the last good film stays");
    d.shot("2-mistake");
}

#[test]
fn a_click_on_a_layer_goes_to_its_line() {
    let mut d = Desk::new(TEMPLATE);
    d.settle();
    d.harness.get_by_label("Layer See it at once.").click();
    d.settle();
    assert_eq!(d.harness.state().now(), 4.0, "the playhead goes to the layer");
    assert_eq!(d.harness.state().line_of_cursor(), 34);
    d.shot("3-layer");
}

#[test]
fn the_menu_adds_a_layer_after_the_statement_at_the_cursor() {
    let mut d = Desk::new("film({ duration: 4 });\nsolid({\n  color: '#305070',\n});\nmarker(1, 'End');\n");
    d.settle();
    d.harness.get_by_label("Layer Solid").click();
    d.settle();
    d.harness.get_by_label("Add").click();
    d.harness.run_steps(4);
    d.shot("4-menu");
    d.harness.get_by_role(Role::TextInput).type_text("vign");
    d.harness.run_steps(3);
    d.harness.get_by_label("Add vignette").click();
    d.until("the film has the adjustment", |h| h.state().film().is_some_and(|f| f.layers.len() == 2));
    assert_eq!(d.harness.state().text(), "film({ duration: 4 });\nsolid({\n  color: '#305070',\n});\nadjustment(vignette(0.5));\nmarker(1, 'End');\n");
}

#[test]
fn a_search_in_the_menu_and_enter_adds_the_first_match() {
    let mut d = Desk::new("film({ duration: 4 });\n");
    d.settle();
    d.harness.get_by_label("Add").click();
    d.harness.run_steps(4);
    d.harness.get_by_role(Role::TextInput).type_text("grain");
    d.harness.run_steps(2);
    d.shot("5-search");
    d.harness.key_press(Key::Enter);
    d.until("the grain is there", |h| h.state().text().contains("adjustment(grain(5));"));
}

#[test]
fn the_menu_adds_a_part_of_a_pack_with_its_import() {
    let mut d = Desk::new("// My film\nfilm({ duration: 6 });\nsolid('#203040');\n");
    d.settle();
    d.harness.get_by_label("Layer Solid").click();
    d.settle();
    d.harness.get_by_label("Add").click();
    d.harness.run_steps(4);
    d.harness.get_by_role(Role::TextInput).type_text("lower");
    d.harness.run_steps(3);
    d.shot("12-pack-menu");
    d.harness.get_by_label("Add lowerThird").click();
    d.until("the part is there", |h| h.state().film().is_some_and(|f| f.layers.len() == 2));
    d.settle();
    assert_eq!(
        d.harness.state().text(),
        "// My film\nimport { lowerThird } from 'basics';\n\nfilm({ duration: 6 });\nsolid('#203040');\nlowerThird('Ana Silva', { at: 1, role: 'Director' });\n"
    );
    assert_eq!(d.harness.state().line_of_cursor(), 6);
    d.harness.get_by_label("Layer Lower third").click();
    d.settle();
    d.shot("13-pack");
}

#[test]
fn enter_keeps_the_indent_and_tab_gives_spaces() {
    let mut d = Desk::new("group(() => {");
    d.settle_or_error();
    d.end_of_script();
    d.harness.key_press(Key::Enter);
    d.harness.run_steps(2);
    d.write("solid();");
    d.harness.key_press(Key::Enter);
    d.harness.run_steps(2);
    d.harness.key_press(Key::Tab);
    d.harness.run_steps(2);
    assert_eq!(d.harness.state().text(), "group(() => {\n  solid();\n    ");
}

#[test]
fn save_writes_the_file_and_other_programs_can_change_it() {
    let mut d = Desk::new("film({ duration: 4 });\n");
    d.settle();
    d.end_of_script();
    d.write("solid();\n");
    d.harness.get_by_label("Not saved");
    assert_eq!(std::fs::read_to_string(d.path()).unwrap(), "film({ duration: 4 });\n");
    d.harness.key_press_modifiers(Modifiers::COMMAND, Key::S);
    d.harness.run_steps(2);
    assert_eq!(std::fs::read_to_string(d.path()).unwrap(), "film({ duration: 4 });\nsolid();\n");
    assert!(d.harness.query_by_label("Not saved").is_none());

    // Without changes here, the new version loads by itself.
    std::fs::write(d.path(), "film({ duration: 2 });\n").unwrap();
    d.until("the new version loads", |h| h.state().text() == "film({ duration: 2 });\n");
    d.until("the new film runs", |h| h.state().film().is_some_and(|f| f.duration == 2.0));

    // With changes here, the person decides.
    d.end_of_script();
    d.write("text('Mine');\n");
    std::fs::write(d.path(), "film({ duration: 3 });\n").unwrap();
    d.until("the editor asks", |h| h.query_by_label("Keep mine").is_some());
    d.shot("6-conflict");
    assert!(d.harness.state().text().contains("Mine"));
    d.harness.get_by_label("Load their version").click();
    d.until("their version is here", |h| h.state().text() == "film({ duration: 3 });\n");
}

#[test]
fn a_missing_clip_shows_its_line_and_the_rest_of_the_picture() {
    let mut d =
        Desk::new("film({ size: [1920, 1080], duration: 4 });\nsolid('#305070');\nvideo('interview.mp4');\ntext('The words still show', { size: 110 });\n");
    d.until("the problem shows", |h| h.query_by_label_contains("There is no file").is_some());
    d.settle();
    d.shot("7-missing");
}

#[test]
fn an_export_ends_with_a_checked_file() {
    let mut d = Desk::new("film({ size: [320, 180], duration: 1 });\nsolid('#305070');\n");
    d.settle();
    d.harness.get_by_label("Export").click();
    d.until("the export ends", |h| h.query_by_label("The film is ready").is_some());
    d.shot("8-exported");
    assert!(d.folder.path().join("exports/film.mp4").exists());
    d.harness.get_by_label("Close").click();
    d.harness.run_steps(3);
    assert!(d.harness.query_by_label("The film is ready").is_none());
}

#[test]
fn a_long_film_with_very_short_shots_opens() {
    let mut d = Desk::sized(
        "film({ duration: 150 });\nfor (let i = 0; i < 90; i++) solid({ at: i, for: 0.1, opacity: keys([i, 0], [i + 0.05, 1], [i + 0.1, 0]) });\n",
        760.0,
        480.0,
        60.0,
    );
    d.settle();
    assert!(d.harness.state().film().is_some_and(|f| f.layers.len() == 90));
}

#[test]
fn a_small_window_keeps_every_part() {
    let mut d = Desk::sized(TEMPLATE, 800.0, 560.0, 5.0);
    d.settle();
    d.harness.get_by_label("Play");
    d.harness.get_by_label("Export");
    d.shot("9-small");
}

/// A quiet song with a drum each half second, and a voice made of short tones.
fn record(folder: &Path) {
    use anycreate_render::sound::{RATE, write_wav};
    use std::f32::consts::TAU;
    let make = |name: &str, seconds: f32, wave: &dyn Fn(f32) -> f32| {
        let samples: Vec<f32> = (0..(seconds * RATE as f32) as usize).flat_map(|i| [wave(i as f32 / RATE as f32); 2]).collect();
        write_wav(&folder.join(name), &samples).unwrap();
    };
    make("song.wav", 8.0, &|t| (t * 60.0 * TAU).sin() * (-(t % 0.5) * 12.0).exp() * 0.5 + (t * 220.0 * TAU).sin() * 0.05);
    make("voice.wav", 2.5, &|t| (t * 300.0 * TAU).sin() * (t * 7.0).sin().max(0.0) * 0.4);
}

const SOUND_FILM: &str = "film({ size: [1920, 1080], duration: 8 });
const song = audio('song.wav', { name: 'Music', duck: { under: 'Voice', by: 14 }, fadeOut: 1 });
audio('voice.wav', { name: 'Voice', at: 3, effects: [highpass(90), compress()] });
gradient({ name: 'Sky', colors: ['#17324d', '#b4552d'] });
ellipse({ name: 'Pulse', size: 420, color: '#ffe6b3', scale: (t) => 0.7 + song.level(t, 'low') * 0.5 });
adjustment({ name: 'On the drums', effects: [punch({ at: song.hits({ from: 5 }) })] });
";

#[test]
fn every_sound_has_a_row_and_a_click_goes_to_its_line() {
    let folder = tempfile::tempdir().unwrap();
    record(folder.path());
    let mut d = Desk::beside(folder, SOUND_FILM, 1440.0, 900.0, 5.02);
    d.until("the sounds are mixed", |h| h.query_by_label("Sound Voice").is_some());
    d.settle();
    d.harness.get_by_label("Sound Music").click();
    d.settle();
    assert_eq!(d.harness.state().line_of_cursor(), 2);
    d.harness.get_by_label("Sound Voice").click();
    d.settle();
    assert_eq!((d.harness.state().line_of_cursor(), d.harness.state().now()), (3, 5.0), "the playhead stays when the sound plays there");
    d.shot("10-sound");
    d.harness.set_size(vec2(1000.0, 520.0)); // the sound rows are now below the edge, and must not leak in
    d.settle();
    d.shot("11-sound-small");
    let hits = d.harness.state().film().unwrap().layers[2].effects[0].at.clone();
    assert!(hits.len() >= 5 && hits.iter().all(|t| (t * 2.0 - (t * 2.0).round()).abs() < 0.03), "the hits sit on the drums: {hits:?}");
}

#[test]
fn space_and_arrows_move_through_the_film() {
    let mut d = Desk::new("film({ duration: 4 });\nsolid();\n");
    d.settle();
    d.harness.key_press(Key::ArrowRight);
    d.harness.key_press(Key::ArrowRight);
    d.harness.run_steps(3);
    assert!((d.harness.state().now() - 2.0 / 30.0).abs() < 1e-9);
    d.harness.key_press(Key::Space);
    d.until("space plays", |h| h.state().is_playing());
    d.harness.key_press(Key::Space);
    d.until("space pauses", |h| !h.state().is_playing());
}

/// Measures playback of a real film: ANYCREATE_FILM=/path/film.js cargo test --release -- --ignored playback --nocapture
#[test]
#[ignore = "needs a film with footage"]
fn playback_keeps_up() {
    let path = PathBuf::from(std::env::var_os("ANYCREATE_FILM").expect("ANYCREATE_FILM names the film"));
    let mut harness =
        Harness::builder().with_size(vec2(1440.0, 900.0)).with_pixels_per_point(2.0).wgpu().build_eframe(move |cc| App::new(cc, &path, 0.0).unwrap());
    while !harness.state().settled() {
        harness.step();
        std::thread::sleep(Duration::from_millis(4));
    }
    let film = harness.state().film().unwrap().clone();
    harness.get_by_label("Play").click();
    harness.step();
    let (start, first) = (Instant::now(), harness.state().pictures_shown());
    while harness.state().is_playing() {
        harness.step();
        std::thread::sleep(Duration::from_millis(3));
    }
    let shown = harness.state().pictures_shown() - first;
    println!("{shown} of {} frames in {:.2} s", film.frames(), start.elapsed().as_secs_f64());
    assert!(shown as f64 >= film.frames() as f64 * 0.95);
}

impl Desk {
    fn settle_or_error(&mut self) {
        self.until("the script ran", |h| h.state().settled() || h.state().error().is_some());
    }
}
