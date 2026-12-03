//! Saving and loading (SAV-1).
//!
//! A save is [`sim_engine::save::SaveFile`]: the world, the command log, the tuning, the
//! narrator's text and the "AI guests" preference, compressed by [`save::encode`]. Where it
//! goes:
//!
//! * **Browser:** IndexedDB (database `simbnb`, store `saves`, key [`SLOT`]); export downloads
//!   a `.simbnb` file and import opens a file picker. The JavaScript side is `persist.js`,
//!   bundled by wasm-bindgen. Browser calls are asynchronous, so an operation is started by a
//!   button and finished by the [`poll`] system a few frames later.
//! * **Native:** files in [`native::dir`] (`SIMBNB_SAVE_DIR`, else the user data folder);
//!   export writes a file there and import reads the path typed in the menu.
//!
//! Loading replaces the engine, keeps the narrator backend (and a loaded model), restores the
//! text store and applies the saved "AI guests" switch. The game is paused after a load.

use crate::driver::{GameState, Speed};
use bevy::prelude::*;
use sim_engine::save::{self, Prefs, SaveFile};
use std::path::{Path, PathBuf};

/// The one save slot (the game has a single running save for now).
pub const SLOT: &str = "slot1";

/// File extension for saves and exports.
pub const EXT: &str = "simbnb";

/// What the player asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Write the slot.
    Save,
    /// Read the slot.
    Load,
    /// Read a file the player picked.
    Import,
}

/// Bytes read (None: nothing there, or the picker was cancelled), or an error message.
type IoResult = Result<Option<Vec<u8>>, String>;

/// An I/O operation in progress.
enum Io {
    /// Finished (native file I/O, and browser calls that fail at once).
    Ready(IoResult),
    /// A browser promise, by ticket.
    #[cfg(target_arch = "wasm32")]
    Waiting(u64),
}

/// Saving and loading state, as a Bevy resource.
#[derive(Resource)]
pub struct Persist {
    pending: Option<(Op, Io)>,
    status: Option<Result<String, String>>,
    loaded: bool,
    /// Native only: the save folder.
    dir: PathBuf,
    /// Native only: the file the Import button reads.
    pub import_path: String,
}

impl Default for Persist {
    fn default() -> Self {
        Persist::in_dir(default_dir())
    }
}

impl Persist {
    /// Saves in `dir` (native; ignored in the browser).
    pub fn in_dir(dir: PathBuf) -> Self {
        let import_path = if cfg!(target_arch = "wasm32") {
            String::new()
        } else {
            dir.join(format!("{SLOT}.{EXT}")).display().to_string()
        };
        Persist {
            pending: None,
            status: None,
            loaded: false,
            dir,
            import_path,
        }
    }
}

impl Persist {
    /// An operation is waiting for the browser.
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// The last result: `Ok(message)` or `Err(message)`.
    pub fn status(&self) -> Option<&Result<String, String>> {
        self.status.as_ref()
    }

    /// True once after a successful load or import (the UI leaves the new-game screen).
    pub fn take_loaded(&mut self) -> bool {
        std::mem::take(&mut self.loaded)
    }

    /// Save the running game to the slot.
    pub fn save(&mut self, game: &mut GameState) {
        match snapshot(game) {
            Ok(bytes) => self.start(Op::Save, backend::put(&self.dir, SLOT, &bytes)),
            Err(e) => self.status = Some(Err(e)),
        }
    }

    /// Load the slot.
    pub fn load(&mut self) {
        self.start(Op::Load, backend::get(&self.dir, SLOT));
    }

    /// Export the running game as a file.
    pub fn export(&mut self, game: &mut GameState) {
        let w = game.engine.world();
        let name = format!("simbnb-seed{}-day{}.{EXT}", w.config.seed, w.today().0);
        self.status = Some(snapshot(game).and_then(|bytes| {
            let to = backend::export(&self.dir, &name, &bytes)?;
            if cfg!(not(target_arch = "wasm32")) {
                self.import_path = to.clone();
            }
            Ok(format!("Exported {to}"))
        }));
    }

    /// Import a save file (browser: a file picker; native: [`Persist::import_path`]).
    pub fn import(&mut self) {
        self.start(Op::Import, backend::import(&self.import_path));
    }

    /// A new operation replaces one still waiting (for example a file picker the player
    /// closed in a browser that does not report the cancel).
    fn start(&mut self, op: Op, io: Io) {
        self.status = None;
        self.pending = Some((op, io));
    }

    fn finish(&mut self, op: Op, result: IoResult, game: &mut GameState) {
        self.status = Some(match (op, result) {
            (_, Err(e)) => Err(e),
            (Op::Save, Ok(_)) => Ok(format!("Saved day {}", game.engine.world().today().0)),
            (Op::Load, Ok(None)) => Err("No saved game yet".into()),
            (Op::Import, Ok(None)) => Ok("Import cancelled".into()),
            (Op::Load | Op::Import, Ok(Some(bytes))) => apply(game, &bytes).map(|()| {
                self.loaded = true;
                format!("Loaded day {}", game.engine.world().today().0)
            }),
        });
    }
}

/// Bevy system: finish browser operations and apply loads.
pub fn poll(mut persist: ResMut<Persist>, mut game: ResMut<GameState>) {
    let Some((op, io)) = persist.pending.take() else {
        return;
    };
    // On native `Io` has only `Ready`; the match is needed for the wasm `Waiting` arm.
    #[allow(clippy::infallible_destructuring_match)]
    let result = match io {
        Io::Ready(r) => r,
        #[cfg(target_arch = "wasm32")]
        Io::Waiting(ticket) => match web::take(ticket) {
            Some(r) => r,
            None => {
                persist.pending = Some((op, Io::Waiting(ticket)));
                return;
            }
        },
    };
    persist.finish(op, result, &mut game);
}

/// The running game as save bytes. Hands pending narration requests to the narrator first,
/// so their template text is in the store.
fn snapshot(game: &mut GameState) -> Result<Vec<u8>, String> {
    for req in game.engine.drain_narration() {
        game.narrator.request(req);
    }
    let prefs = Prefs {
        ai_guests: game.narrator.backend().is_enabled(),
    };
    let file = SaveFile::of(&game.engine, game.narrator.store(), &prefs);
    save::encode(&file).map_err(|e| e.to_string())
}

/// Replace the running game with a save. Nothing changes if the save does not load.
fn apply(game: &mut GameState, bytes: &[u8]) -> Result<(), String> {
    let file = save::decode(bytes).map_err(|e| e.to_string())?;
    let (engine, text, prefs) = file.into_engine();
    game.engine = engine;
    game.narrator.restore(text);
    let backend = game.narrator.backend_mut();
    if prefs.ai_guests && !backend.is_enabled() {
        backend.enable();
    } else if !prefs.ai_guests && backend.is_enabled() {
        backend.disable();
    }
    game.speed = Speed::Paused;
    game.carry = 0.0;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn default_dir() -> PathBuf {
    PathBuf::new()
}

#[cfg(not(target_arch = "wasm32"))]
fn default_dir() -> PathBuf {
    native::dir()
}

#[cfg(target_arch = "wasm32")]
use web as backend;

#[cfg(not(target_arch = "wasm32"))]
use native as backend;

/// Files on disk.
#[cfg(not(target_arch = "wasm32"))]
pub mod native {
    use super::{EXT, Io, IoResult, Path, PathBuf};

    /// Save folder: `SIMBNB_SAVE_DIR`, else `$XDG_DATA_HOME/simbnb`,
    /// `~/.local/share/simbnb`, `%APPDATA%\SimBnB`, or `./saves`.
    pub fn dir() -> PathBuf {
        let env = |k: &str| {
            std::env::var_os(k)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        env("SIMBNB_SAVE_DIR")
            .or_else(|| env("XDG_DATA_HOME").map(|d| d.join("simbnb")))
            .or_else(|| env("APPDATA").map(|d| d.join("SimBnB")))
            .or_else(|| env("HOME").map(|d| d.join(".local/share/simbnb")))
            .unwrap_or_else(|| PathBuf::from("saves"))
    }

    /// Write via a temporary file and a rename, so a crash never leaves half a save.
    fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
        let err = |e: std::io::Error| format!("{}: {e}", path.display());
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(err)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, bytes).map_err(err)?;
        std::fs::rename(&tmp, path).map_err(err)
    }

    fn read(path: &Path) -> IoResult {
        match std::fs::read(path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub(super) fn put(dir: &Path, key: &str, bytes: &[u8]) -> Io {
        Io::Ready(write(&dir.join(format!("{key}.{EXT}")), bytes).map(|()| None))
    }

    pub(super) fn get(dir: &Path, key: &str) -> Io {
        Io::Ready(read(&dir.join(format!("{key}.{EXT}"))))
    }

    pub(super) fn export(dir: &Path, name: &str, bytes: &[u8]) -> Result<String, String> {
        let path = dir.join(name);
        write(&path, bytes)?;
        Ok(path.display().to_string())
    }

    pub(super) fn import(path: &str) -> Io {
        Io::Ready(match read(Path::new(path.trim())) {
            Ok(None) => Err(format!("No file at {path}")),
            other => other,
        })
    }
}

/// IndexedDB and files in the browser, through `persist.js`.
#[cfg(target_arch = "wasm32")]
mod web {
    use super::{Io, IoResult, Path};
    use js_sys::{Promise, Uint8Array};
    use std::cell::{Cell, RefCell};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;

    #[wasm_bindgen(module = "/src/persist.js")]
    extern "C" {
        #[wasm_bindgen(catch)]
        fn idb_put(key: &str, bytes: &[u8]) -> Result<Promise, JsValue>;
        #[wasm_bindgen(catch)]
        fn idb_get(key: &str) -> Result<Promise, JsValue>;
        #[wasm_bindgen(catch)]
        fn download(name: &str, bytes: &[u8]) -> Result<(), JsValue>;
        #[wasm_bindgen(catch)]
        fn pick_file() -> Result<Promise, JsValue>;
    }

    thread_local! {
        // wasm runs Bevy on one thread, so results wait here for `poll`.
        static DONE: RefCell<Vec<(u64, IoResult)>> = const { RefCell::new(Vec::new()) };
        static NEXT: Cell<u64> = const { Cell::new(0) };
    }

    fn msg(e: &JsValue) -> String {
        e.as_string().unwrap_or_else(|| format!("{e:?}"))
    }

    fn wait(p: Result<Promise, JsValue>) -> Io {
        let p = match p {
            Ok(p) => p,
            Err(e) => return Io::Ready(Err(msg(&e))),
        };
        let ticket = NEXT.with(|n| {
            n.set(n.get() + 1);
            n.get()
        });
        wasm_bindgen_futures::spawn_local(async move {
            let r = match JsFuture::from(p).await {
                Ok(v) if v.is_null() || v.is_undefined() => Ok(None),
                Ok(v) => Ok(Some(Uint8Array::new(&v).to_vec())),
                Err(e) => Err(msg(&e)),
            };
            DONE.with_borrow_mut(|d| d.push((ticket, r)));
        });
        Io::Waiting(ticket)
    }

    /// The result for a ticket, once the promise has settled.
    pub(super) fn take(ticket: u64) -> Option<IoResult> {
        DONE.with_borrow_mut(|d| {
            let i = d.iter().position(|(t, _)| *t == ticket)?;
            Some(d.remove(i).1)
        })
    }

    pub(super) fn put(_dir: &Path, key: &str, bytes: &[u8]) -> Io {
        wait(idb_put(key, bytes))
    }

    pub(super) fn get(_dir: &Path, key: &str) -> Io {
        wait(idb_get(key))
    }

    pub(super) fn export(_dir: &Path, name: &str, bytes: &[u8]) -> Result<String, String> {
        download(name, bytes).map_err(|e| msg(&e))?;
        Ok(name.to_string())
    }

    pub(super) fn import(_path: &str) -> Io {
        wait(pick_file())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn native_save_load_export_import_roundtrip() {
        let dir = std::env::temp_dir().join(format!("simbnb-persist-{}", std::process::id()));
        let mut game = GameState::new_default();
        game.engine.run_days(3);
        let hash = game.engine.state_hash();
        let mut p = Persist::in_dir(dir.clone());

        p.load();
        poll_once(&mut p, &mut game);
        assert!(matches!(p.status(), Some(Err(_))), "nothing saved yet");

        p.save(&mut game);
        poll_once(&mut p, &mut game);
        assert!(matches!(p.status(), Some(Ok(_))), "{:?}", p.status());

        p.export(&mut game);
        assert!(p.import_path.ends_with(".simbnb"), "{}", p.import_path);

        game.engine.run_days(2);
        p.load();
        poll_once(&mut p, &mut game);
        assert!(p.take_loaded());
        assert_eq!(game.engine.state_hash(), hash);

        game.engine.run_days(2);
        p.import();
        poll_once(&mut p, &mut game);
        assert!(p.take_loaded());
        assert_eq!(game.engine.state_hash(), hash);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn poll_once(p: &mut Persist, game: &mut GameState) {
        let (op, io) = p.pending.take().expect("pending");
        let Io::Ready(r) = io;
        p.finish(op, r, game);
    }
}
