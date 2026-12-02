//! Browser glue (wasm only): the Web Worker, the page URL, storage persistence, logging.
//!
//! JavaScript handles are not `Send`, but Bevy resources must be. So the worker lives in a
//! thread-local (wasm has one thread) and [`WorkerLink`] is a plain token that reaches it.

use crate::Link;
use crate::protocol::FromWorker;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{ErrorEvent, Event, MessageEvent, Worker, WorkerOptions, WorkerType};

/// Served next to `index.html` (CI copies `web/*` into `dist/`).
const WORKER_URL: &str = "./narrator-worker.js";

struct Live {
    worker: Worker,
    inbox: Rc<RefCell<Vec<String>>>,
    _on_message: Closure<dyn FnMut(MessageEvent)>,
    _on_error: Closure<dyn FnMut(Event)>,
}

thread_local! {
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
}

/// Token for the one live worker. Dropping it terminates the worker.
pub struct WorkerLink(());

impl Link for WorkerLink {
    fn post(&mut self, msg: &str) {
        LIVE.with_borrow(|live| {
            if let Some(l) = live {
                let _ = l.worker.post_message(&JsValue::from_str(msg));
            }
        });
    }

    fn drain(&mut self) -> Vec<String> {
        LIVE.with_borrow(|live| {
            live.as_ref()
                .map(|l| std::mem::take(&mut *l.inbox.borrow_mut()))
                .unwrap_or_default()
        })
    }
}

impl Drop for WorkerLink {
    fn drop(&mut self) {
        stop();
    }
}

fn stop() {
    if let Some(l) = LIVE.with_borrow_mut(Option::take) {
        l.worker.terminate();
    }
}

/// Start the narrator worker (a module worker, so it can `import()` WebLLM).
pub fn spawn() -> Result<WorkerLink, String> {
    stop();
    let opts = WorkerOptions::new();
    opts.set_type(WorkerType::Module);
    let worker = Worker::new_with_options(WORKER_URL, &opts)
        .map_err(|e| format!("could not start the narrator worker: {e:?}"))?;
    let inbox = Rc::new(RefCell::new(Vec::new()));

    let ib = Rc::clone(&inbox);
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
        if let Some(s) = e.data().as_string() {
            ib.borrow_mut().push(s);
        }
    });
    worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));

    // A missing or broken script fires a plain `Event`; an exception inside it an `ErrorEvent`.
    let ib = Rc::clone(&inbox);
    let on_error = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
        let detail = e
            .dyn_ref::<ErrorEvent>()
            .map(|e| e.message())
            .unwrap_or_else(|| "script failed to load".into());
        let msg = FromWorker::Failed {
            reason: format!("narrator worker error: {detail}"),
        };
        if let Ok(s) = serde_json::to_string(&msg) {
            ib.borrow_mut().push(s);
        }
    });
    worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));

    LIVE.with_borrow_mut(|live| {
        *live = Some(Live {
            worker,
            inbox,
            _on_message: on_message,
            _on_error: on_error,
        });
    });
    Ok(WorkerLink(()))
}

/// `location.search` of the page.
pub fn location_search() -> Option<String> {
    web_sys::window()?.location().search().ok()
}

/// Ask the browser to keep the model cache (architecture §6). Not available inside workers,
/// so it runs here. The answer does not matter.
pub fn persist_storage() {
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().storage().persist();
    }
}

/// `console.log`.
pub fn console_log(msg: &str) {
    web_sys::console::log_1(&JsValue::from_str(msg));
}
