//! The music: played by Own Radio itself, inside the game's process, from a folder of your
//! own files (MP3, M4A/AAC, FLAC, WAV, WMA), with Windows' own media player engine
//! (Windows.Media.Playback.MediaPlayer). No other app is opened. On a thread of its own so the
//! game's frame never waits on it.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::core::{IInspectable, Interface, HSTRING};
use windows::Foundation::TypedEventHandler;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{IMediaPlaybackSource, MediaPlayer};
use windows::Storage::{IStorageFile, StorageFile};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

const EXTENSIONS: [&str; 7] = ["mp3", "m4a", "aac", "flac", "wav", "wma", "mp4"];

static NOW_PLAYING: OnceLock<Mutex<(String, String)>> = OnceLock::new();

fn now_slot() -> &'static Mutex<(String, String)> {
    NOW_PLAYING.get_or_init(|| Mutex::new((String::new(), String::new())))
}

/// Artist and title of the currently loaded track.
pub fn now_playing() -> (String, String) {
    now_slot().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn split_stem(path: &Path) -> (String, String) {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    stem.split_once(" - ")
        .map(|(title, artist)| (artist.trim().to_owned(), title.trim().to_owned()))
        .unwrap_or_else(|| (String::new(), stem))
}

#[derive(Clone, Copy, Debug)]
pub enum Command {
    /// Into a car: the music on.
    Play,
    /// Out of the car: the music off.
    Pause,
    Next,
    Previous,
    /// The song ended (from the player's own event).
    Ended,
    /// Our volume up or down by 5 (of 100), saved to own_radio.ini.
    VolumeUp,
    VolumeDown,
}

const VOLUME_STEP: f64 = 0.05;

pub struct Library {
    pub folder: PathBuf,
    pub shuffle: bool,
    /// 0.0 to 1.0.
    pub volume: f64,
}

pub struct Player {
    tx: Sender<Command>,
}

impl Player {
    pub fn start(library: Library, say: impl Fn(String) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let ended = tx.clone();
        std::thread::spawn(move || run(library, rx, ended, say));
        Self { tx }
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }
}

/// The scan stops after this many tracks or this long (a huge folder, a slow network drive or a
/// junction loop): only the music thread waits on it, never the game.
const SCAN_MAX_FILES: usize = 100_000;
const SCAN_MAX_TIME: Duration = Duration::from_secs(60);

/// Every music file under `folder`, sorted by path.
fn scan(folder: &Path, say: &dyn Fn(String)) -> Vec<PathBuf> {
    let started = std::time::Instant::now();
    let mut found: Vec<PathBuf> = Vec::new();
    let mut dirs = vec![folder.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        if found.len() >= SCAN_MAX_FILES || started.elapsed() >= SCAN_MAX_TIME {
            say(format!("audio: folder scan stopped at {} tracks after {} ms (limit {SCAN_MAX_FILES} tracks / {} s)", found.len(), started.elapsed().as_millis(), SCAN_MAX_TIME.as_secs()));
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Fisher-Yates with a xorshift seeded from the clock (no need for a better random here).
fn shuffle(list: &mut [PathBuf]) {
    let mut x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0x9E37_79B9, |d| d.as_nanos() as u64) | 1;
    for i in (1..list.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        list.swap(i, (x % (i as u64 + 1)) as usize);
    }
}

fn track_details(path: &Path, artist: &str, title: &str) -> (String, String) {
    let (fallback_artist, fallback_title) = split_stem(path);
    let artist = artist.trim();
    let title = title.trim();
    // Windows may return the file stem as a display title for an untagged file.
    let title_is_stem = artist.is_empty() && path.file_stem().is_some_and(|stem| stem == title);
    (
        crate::display_text(if artist.is_empty() { &fallback_artist } else { artist }),
        crate::display_text(if title.is_empty() || title_is_stem { &fallback_title } else { title }),
    )
}

fn load(player: &MediaPlayer, path: &Path) -> windows::core::Result<(String, String)> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.get()?;
    let source = MediaSource::CreateFromStorageFile(&file.cast::<IStorageFile>()?)?;
    // Opened here, on the music thread: a file Windows cannot open (0xC00D36C4, e.g. a FLAC with
    // a large embedded cover) is reported and skipped instead of playing silence.
    source.OpenAsync()?.get()?;
    player.SetSource(&source.cast::<IMediaPlaybackSource>()?)?;
    let (artist, title) = file.Properties()
        .and_then(|props| props.GetMusicPropertiesAsync())
        .and_then(|op| op.get())
        .map(|props| (
            props.Artist().map(|value| value.to_string()).unwrap_or_default(),
            props.Title().map(|value| value.to_string()).unwrap_or_default(),
        ))
        .unwrap_or_default();
    Ok(track_details(path, &artist, &title))
}

fn run(library: Library, rx: Receiver<Command>, ended: Sender<Command>, say: impl Fn(String)) {
    let thread_started = std::time::Instant::now();
    let mut first_cue_logged = false;
    // SAFETY: this thread's own apartment, for the WinRT calls below.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let player = match MediaPlayer::new() {
        Ok(p) => p,
        Err(e) => {
            say(format!("Windows' media player is not there ({e}): no music"));
            return;
        }
    };
    // Not shown in Windows' media overlay: it is the game's radio, not an app.
    if let Ok(manager) = player.CommandManager() {
        let _ = manager.SetIsEnabled(false);
    }
    let mut volume = library.volume;
    if let Err(error) = player.SetVolume(volume) {
        say(format!("audio: could not set volume ({error})"));
    }
    let _ = player.MediaEnded(&TypedEventHandler::<MediaPlayer, IInspectable>::new(move |_, _| {
        let _ = ended.send(Command::Ended);
        Ok(())
    }));

    let mut songs = Vec::new();
    let mut at = 0usize;
    let mut loaded = false;
    let mut playing = false;
    loop {
        let command = match rx.recv_timeout(Duration::from_secs(3600)) {
            Ok(c) => c,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if let Command::VolumeUp | Command::VolumeDown = command {
            let step = if matches!(command, Command::VolumeUp) { VOLUME_STEP } else { -VOLUME_STEP };
            volume = ((volume + step) * 20.0).round().clamp(0.0, 20.0) / 20.0;
            match player.SetVolume(volume) {
                Ok(()) => say(format!("audio: volume {:.0}", volume * 100.0)),
                Err(error) => say(format!("audio: could not set volume ({error})")),
            }
            crate::save_volume(volume);
            continue;
        }
        // The folder is read again each time music starts with none loaded (files may be added).
        if songs.is_empty() || (!loaded && matches!(command, Command::Play)) {
            let scan_started = std::time::Instant::now();
            songs = scan(&library.folder, &say);
            if library.shuffle {
                shuffle(&mut songs);
            }
            at = 0;
            if songs.is_empty() {
                say(format!("audio: no supported tracks in {}", library.folder.display()));
            } else if !loaded {
                say(format!("audio: {} local tracks found in {} ms", songs.len(), scan_started.elapsed().as_millis()));
            }
        }
        if songs.is_empty() {
            continue;
        }
        let step = match command {
            Command::Next | Command::Ended => Some(1isize),
            Command::Previous => Some(-1),
            // N13: Pause with none loaded cues the first song, paused (its artist and title known early).
            Command::Play | Command::Pause if !loaded => Some(0),
            _ => None,
        };
        if let Some(step) = step {
            at = (at as isize + step).rem_euclid(songs.len() as isize) as usize;
            // A file that will not play (DRM, damaged) is skipped, up to the whole list once.
            let mut tries = 0;
            loop {
                match load(&player, &songs[at]) {
                    Ok(details) => {
                        loaded = true;
                        *now_slot().lock().unwrap_or_else(|e| e.into_inner()) = details;
                        if !first_cue_logged {
                            first_cue_logged = true;
                            say(format!("audio: first track cued {} ms after the music thread started", thread_started.elapsed().as_millis()));
                        }
                        break;
                    }
                    Err(e) => {
                        say(format!("{} does not play ({e}): skipped", songs[at].display()));
                        tries += 1;
                        if tries >= songs.len() {
                            loaded = false;
                            break;
                        }
                        at = (at + if step < 0 { songs.len() - 1 } else { 1 }) % songs.len();
                    }
                }
            }
            if !loaded {
                continue;
            }
        }
        let play = match command {
            Command::Pause => false,
            // Next, Previous or the end of a song while paused stay paused.
            Command::Next | Command::Previous | Command::Ended => playing,
            Command::Play => true,
            // Handled above, before the folder scan.
            Command::VolumeUp | Command::VolumeDown => playing,
        };
        let done = if play { player.Play() } else { player.Pause() };
        if let Err(e) = done {
            say(format!("{command:?}: {e}"));
        }
        playing = play;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_tags_and_preserves_apostrophes() {
        let path = Path::new("FFFF - Caballero ft O\u{2019}Neil.mp3");
        assert_eq!(track_details(path, "", ""), ("Caballero ft O'Neil".into(), "FFFF".into()));
        assert_eq!(track_details(path, "Tagged artist", "L\u{2019}histoire"), ("Tagged artist".into(), "L'histoire".into()));
        assert_eq!(track_details(path, "", "FFFF - Caballero ft O\u{2019}Neil"), ("Caballero ft O'Neil".into(), "FFFF".into()));
        assert_eq!(track_details(path, "", "Tagged title"), ("Caballero ft O'Neil".into(), "Tagged title".into()));
    }

    #[test]
    fn scan_finds_music_in_subfolders_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("own_radio_scan_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for name in ["a.mp3", "b.FLAC", "c.wav", "notes.txt", "cover.png", "sub/d.Mp3"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let found = scan(&dir, &|_| {});
        let names: Vec<String> = found.iter().map(|p| p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/")).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names, ["a.mp3", "b.FLAC", "c.wav", "sub/d.Mp3"]);
    }

    fn wait_for(what: &str, ok: impl Fn(&(String, String)) -> bool) -> (String, String) {
        for _ in 0..100 {
            let now = now_playing();
            if ok(&now) {
                return now;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("{what}: nothing after 10 s");
    }

    /// Real files through Windows' media engine, as in the game. Set OWN_RADIO_TEST_MUSIC to a
    /// folder holding at least one .mp3, one .flac and one .wav, then run
    /// `cargo test --release -- --ignored --nocapture`. It plays a few seconds of sound.
    #[test]
    #[ignore]
    fn opens_mp3_flac_wav_and_steps_through_them() {
        let folder = PathBuf::from(std::env::var_os("OWN_RADIO_TEST_MUSIC").expect("set OWN_RADIO_TEST_MUSIC to a folder of test tracks"));
        let files = scan(&folder, &|line| println!("{line}"));
        assert!(!files.is_empty(), "no supported tracks in {}", folder.display());
        // SAFETY: this test thread's own apartment.
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        let player = MediaPlayer::new().expect("Windows' media player");
        for ext in ["mp3", "flac", "wav"] {
            let path = files
                .iter()
                .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)))
                .unwrap_or_else(|| panic!("no .{ext} file in {}", folder.display()));
            let (artist, title) = load(&player, path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let session = player.PlaybackSession().expect("playback session");
            let mut ticks = 0i64;
            for _ in 0..100 {
                ticks = session.NaturalDuration().map(|d| d.Duration).unwrap_or(0);
                if ticks > 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            println!(".{ext}: {} -> artist {artist:?}, title {title:?}, {} s", path.display(), ticks / 10_000_000);
            assert!(ticks > 0, "{}: Windows could not open it", path.display());
        }
        drop(player);

        // The station's own player: cue (paused), play, next, previous, pause; volume 20 %.
        let player = Player::start(Library { folder: folder.clone(), shuffle: true, volume: 0.2 }, |line| println!("{line}"));
        player.send(Command::Pause);
        let first = wait_for("first track cued", |t: &(String, String)| !t.0.is_empty() || !t.1.is_empty());
        player.send(Command::Play);
        std::thread::sleep(Duration::from_secs(2));
        player.send(Command::Next);
        std::thread::sleep(Duration::from_secs(2));
        let second = now_playing();
        player.send(Command::Previous);
        let back = wait_for("back to the first track", |t: &(String, String)| *t == first);
        player.send(Command::Pause);
        println!("first {first:?}; after Next {second:?}; after Previous {back:?}");
        if files.len() > 1 && second == first {
            println!("note: Next showed the same artist/title (two files with the same tags?)");
        }
    }
}
