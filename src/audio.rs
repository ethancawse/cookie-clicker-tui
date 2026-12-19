//! File access and MP3 setup stay off the terminal thread. Rodio pulls samples on demand.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::io::{self, Cursor};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use rodio::queue::SourcesQueueOutput;
use rodio::{source, Decoder, OutputStream, Sink, Source};

use crate::assets::AppPaths;

const VOICES: usize = 8;

enum AudioCmd {
    Effect(String, f32),
    Music(Arc<Track>, SourcesQueueOutput<f32>),
}

struct Track {
    name: &'static str,
    sink: Sink,
    looped: Arc<AtomicBool>,
    loaded: AtomicBool,
}

// Cursors must own their input. Share the compressed bytes even for --game-dir tracks.
#[derive(Clone)]
struct AudioBytes(Arc<Cow<'static, [u8]>>);

impl AsRef<[u8]> for AudioBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

fn music_stream(bytes: Cow<'static, [u8]>, looped: Arc<AtomicBool>) -> Option<impl Source<Item = i16>> {
    let data = AudioBytes(Arc::new(bytes));
    let first = Decoder::new(Cursor::new(data.clone())).ok()?;
    // Read Loop only at EOF: changing it must not restart the current pass.
    let repeats = std::iter::from_fn(move || {
        if !looped.load(Ordering::Relaxed) {
            return None;
        }
        Decoder::new(Cursor::new(data.clone())).ok()
    });
    Some(source::from_iter(std::iter::once(first).chain(repeats)))
}

fn play_effect(paths: &AppPaths, voices: &mut VecDeque<Sink>, url: &str, volume: f32) {
    let path = url.split('?').next().unwrap_or(url);
    let path = path.find("snd/").map_or(path, |i| &path[i..]);
    let Some(bytes) = paths.load_asset(path) else { return };
    let Ok(decoder) = Decoder::new(Cursor::new(bytes)) else { return };
    // Preserve long sounds when a shorter voice has already finished. Only steal
    // the oldest voice when all eight are busy, never block waiting for a drain.
    let index = voices.iter().position(Sink::empty).unwrap_or(0);
    let Some(voice) = voices.remove(index) else { return };
    if !voice.empty() {
        voice.skip_one();
    }
    voice.set_volume(volume);
    // Rodio applies sink gain in the input sample type, before its output conversion.
    voice.append(decoder.convert_samples::<f32>());
    voices.push_back(voice);
}

pub struct SoundEngine {
    tx: SyncSender<AudioCmd>,
    worker: JoinHandle<()>,
    music: Option<Arc<Track>>,
}

impl SoundEngine {
    fn spawn(run: impl FnOnce(Receiver<AudioCmd>) + Send + 'static) -> io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel(32);
        let worker = thread::Builder::new().name("cookie-audio".into()).spawn(move || run(rx))?;
        Ok(Self { tx, worker, music: None })
    }

    pub fn start(paths: AppPaths) -> io::Result<Self> {
        Self::spawn(move |rx| {
            let Ok((_stream, handle)) = OutputStream::try_default() else { return };
            Self::mix(paths, rx, |output| handle.play_raw(output).is_ok());
        })
    }

    fn mix(paths: AppPaths, rx: Receiver<AudioCmd>, mut attach: impl FnMut(SourcesQueueOutput<f32>) -> bool) {
        let mut voices = VecDeque::with_capacity(VOICES);
        for _ in 0..VOICES {
            let (sink, output) = Sink::new_idle();
            if !attach(output) { return; }
            voices.push_back(sink);
        }
        for cmd in rx {
            match cmd {
                AudioCmd::Effect(url, volume) => play_effect(&paths, &mut voices, &url, volume),
                AudioCmd::Music(track, output) => {
                    let stream = paths.load_asset(&format!("music/{}", track.name))
                        .and_then(|bytes| music_stream(bytes, Arc::clone(&track.looped)));
                    if let Some(stream) = stream {
                        track.sink.append(stream.convert_samples::<f32>());
                        if !attach(output) { return; }
                    }
                    track.loaded.store(true, Ordering::Release);
                }
            }
        }
    }

    pub fn stopped(&self) -> bool {
        self.worker.is_finished()
    }

    pub fn play_sfx(&self, url: String, volume: f64) {
        if volume > 0.0 {
            let _ = self.tx.try_send(AudioCmd::Effect(url, volume.min(1.0) as f32));
        }
    }

    /// Returns true once at natural end so the jukebox can offer Play again.
    pub fn update_music(&mut self, name: &'static str, volume: f64, looped: bool, paused: bool) -> bool {
        let volume = volume.clamp(0.0, 1.0) as f32;
        let paused = paused || volume == 0.0;
        if let Some(track) = self.music.as_ref().filter(|t| t.name == name) {
            if track.loaded.load(Ordering::Acquire) && track.sink.empty() {
                self.music = None;
                return true;
            }
            track.looped.store(looped, Ordering::Relaxed);
            if track.sink.volume() != volume {
                track.sink.set_volume(volume);
            }
            if paused != track.sink.is_paused() {
                if paused { track.sink.pause(); } else { track.sink.play(); }
            }
            return false;
        }
        self.music = None;
        if !paused {
            let (sink, output) = Sink::new_idle();
            sink.set_volume(volume);
            let track = Arc::new(Track {
                name,
                sink,
                looped: Arc::new(AtomicBool::new(looped)),
                loaded: AtomicBool::new(false),
            });
            // A saturated queue will be retried on the next music sync.
            if self.tx.try_send(AudioCmd::Music(Arc::clone(&track), output)).is_ok() {
                self.music = Some(track);
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, AppOptions};
    use crate::assets::get_embedded;
    use crate::tui::screen::HitAction;
    use crate::ui::helpers::MUSIC_TRACKS;
    use cookie_engine::data::JUKEBOX_SOUNDS;
    use cookie_engine::state::upgrade_id_by_name;
    use std::time::Duration;

    #[test]
    fn bundled_audio_yields_non_silent_pcm() {
        let mut clips = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/snd")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "mp3") {
                clips.insert(format!("snd/{}", path.file_name().unwrap().to_str().unwrap()));
            }
        }
        clips.extend(JUKEBOX_SOUNDS.iter().map(|name| format!("snd/{name}.mp3")));
        let effects = clips.len();
        clips.extend(MUSIC_TRACKS.iter().map(|(name, _)| format!("music/{name}")));
        for path in clips {
            let bytes = get_embedded(&path).unwrap_or_else(|| panic!("not packaged: {path}"));
            let mut decoder = Decoder::new(Cursor::new(bytes)).unwrap_or_else(|e| panic!("{path}: {e}"));
            assert!(decoder.any(|sample| sample != 0), "silent: {path}");
        }
        println!("Decoded {effects} effects ({} jukebox entries) and {} tracks", JUKEBOX_SOUNDS.len(), MUSIC_TRACKS.len());
    }

    #[test]
    fn switching_loop_keeps_the_current_pass_and_stops_at_eof() {
        let bytes = get_embedded("snd/tick.mp3").unwrap();
        let pass: Vec<_> = Decoder::new(Cursor::new(bytes)).unwrap().collect();
        let looping = Arc::new(AtomicBool::new(false));
        let mut stream = music_stream(Cow::Borrowed(bytes), looping.clone()).unwrap();
        let half = pass.len() / 2;
        assert!(stream.by_ref().take(half).eq(pass[..half].iter().copied()));
        looping.store(true, Ordering::Relaxed);
        assert!(stream.by_ref().take(pass.len() - half).eq(pass[half..].iter().copied()));
        assert!(stream.by_ref().take(half).eq(pass[..half].iter().copied()));
        looping.store(false, Ordering::Relaxed);
        assert!(stream.take(pass.len()).eq(pass[half..].iter().copied()));
    }

    #[test]
    fn simultaneous_quiet_effects_and_music_survive_pause_and_mute() {
        let mut app = App::new(AppOptions { fresh: true, ephemeral: true, headless: true, ..Default::default() }).unwrap();
        let (tx, rx) = mpsc::channel();
        let paths = app.paths.clone();
        app.sound = Some(SoundEngine::spawn(move |commands| {
            SoundEngine::mix(paths, commands, |output| tx.send(output).is_ok());
        }).unwrap());
        let audio = || rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let mut voices: Vec<_> = (0..VOICES).map(|_| audio()).collect();
        app.game.volume = 1.0;
        app.dispatch_action(HitAction::GardenToggleFreeze, 0, 0, false, false);
        let uid = upgrade_id_by_name("Golden cookie sound selector").unwrap();
        app.dispatch_action(HitAction::ClickUpgradeStore(uid), 0, 0, false, false);
        app.dispatch_action(HitAction::CloseChoiceSelector, 0, 0, false, false);
        for choice in 0..=4 {
            app.dispatch_action(HitAction::ChoicePick(uid, choice), 0, 0, false, false);
        }
        app.game.volume = 0.0;
        app.dispatch_action(HitAction::JukeboxSetSound(0), 0, 0, false, false);
        app.game.volume_music = 1.0;
        app.sync_music(true);
        // The music source enters the output after all preceding effects have been queued.
        let mut song = audio();
        for (voice, clip) in voices.iter_mut().zip(["toneTick", "freezeGarden", "tick", "tickOff", "chime", "fortune", "cymbalRev", "squeak1"]) {
            let bytes = get_embedded(&format!("snd/{clip}.mp3")).unwrap();
            let reference = Decoder::new(Cursor::new(bytes)).unwrap();
            let gain: f32 = if matches!(clip, "chime" | "fortune" | "cymbalRev" | "squeak1") { 0.0075 } else { 0.01 };
            let mut audible = false;
            for (actual, sample) in voice.by_ref().zip(reference).take(44100) {
                let expected = sample as f32 / 32768.0 * gain.powi(2);
                assert!((actual - expected).abs() < 1e-8, "mismatched effect: {clip}");
                audible |= actual != 0.0;
            }
            assert!(audible, "missing effect: {clip}");
        }
        assert!(song.by_ref().take(441000).any(|s| s != 0.0));
        let position = |app: &App| app.sound.as_ref().unwrap().music.as_ref().unwrap().sink.get_pos();
        song.by_ref().take(4096).for_each(drop);
        let before = position(&app);
        assert!(before > Duration::ZERO);
        app.game.prefs.bg_music = false;
        app.sync_music(true);
        assert!(song.by_ref().take(441000).any(|s| s != 0.0));
        app.set_focus(false);
        assert!(song.by_ref().skip(1024).take(4096).all(|s| s == 0.0));
        app.dispatch_action(HitAction::TogglePref("bgMusic".into()), 0, 0, false, false);
        assert!(song.by_ref().take(441000).any(|s| s != 0.0));
        app.dispatch_action(HitAction::JukeboxTogglePause, 0, 0, false, false);
        app.set_focus(true);
        assert!(song.by_ref().skip(1024).take(4096).all(|s| s == 0.0));
        let paused = position(&app);
        app.dispatch_action(HitAction::JukeboxToggleLoop, 0, 0, false, false);
        app.game.volume_music = 0.0;
        app.dispatch_action(HitAction::JukeboxTogglePause, 0, 0, false, false);
        assert!(song.by_ref().take(4096).all(|s| s == 0.0));
        assert_eq!(position(&app), paused);
        app.game.volume_music = 50.0;
        app.sync_music(true);
        assert!(song.by_ref().take(441000).any(|s| s != 0.0));
        song.by_ref().take(4096).for_each(drop);
        assert!(position(&app) > paused);
        for action in [HitAction::JukeboxTrackDelta(-1), HitAction::JukeboxToggleAuto] {
            app.dispatch_action(action, 0, 0, false, false);
            assert!(audio().take(441000).any(|s| s != 0.0));
        }
        app.stop_audio();
        assert!(song.take(4096).count() < 4096);
    }
}
