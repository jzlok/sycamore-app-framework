//! Files dragged in from outside the window, such as from the desktop. A [`FileDrop`]
//! says which files it takes, asked while they're dragged over it, and what to do with
//! them once dropped. Give the whole window one with [`window_file_drop`]; parts of the
//! page can have their own, handling the drag events themselves with [`FileDrop::over`]
//! and [`FileDrop::drop`], which then stop them reaching the window's.
//!
//! ```ignore
//! // The window takes no files: the pointer says so, and nothing is dropped
//! window_file_drop(FileDrop::new(|_| {}).accepts(|_| false));
//! // A part of the page that takes text files, reading each once dropped
//! let notes = FileDrop::new(|files| {
//!     for file in files {
//!         spawn_local(async move { if let Ok(text) = file.text().await { show(&file.name, text) } });
//!     }
//! })
//! .accepts(|dragged| dragged.all(|mime| mime == "text/plain"));
//! view! { div(on:dragover=move |e| { notes.over(&e); }, on:drop=move |e| { notes.drop(&e); }) }
//! ```
//!
//! While files are only being dragged, the browser tells their types but not their
//! names, so [`FileDrop::accepts`] goes by types ([`DraggedFiles`]); the dropped files
//! ([`DroppedFile`]) have their names and contents.
//!
//! In Tauri, the window must leave file drops to the page: `"dragDropEnabled": false`
//! in the window's settings in `tauri.conf.json`. Otherwise Tauri takes them itself.

use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::DragEvent;

/// Files being dragged, before they're dropped: what the browser tells of them then.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DraggedFiles {
    types: Vec<String>,
}

impl DraggedFiles {
    /// Dragged files with these MIME types, one each ("" for unknown).
    pub fn new(types: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self { types: types.into_iter().map(Into::into).collect() }
    }

    /// Each file's MIME type, such as "text/plain": "" where the browser doesn't know
    /// it, or won't say until the drop.
    pub fn types(&self) -> &[String] {
        &self.types
    }

    /// How many files there are (0 if the browser won't say until the drop).
    pub fn len(&self) -> usize {
        self.types.len()
    }

    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    /// Whether every file's type passes `take`, unknown types ("") passing too: they're
    /// only known at the drop.
    pub fn all(&self, take: impl Fn(&str) -> bool) -> bool {
        self.types.iter().all(|mime| mime.is_empty() || take(mime))
    }

    /// Whether any file's type passes `take`, or is unknown (""), or the browser won't
    /// say what the files are until the drop: some might be wanted.
    pub fn any(&self, take: impl Fn(&str) -> bool) -> bool {
        self.types.is_empty() || self.types.iter().any(|mime| mime.is_empty() || take(mime))
    }
}

/// A file dropped on the page.
#[derive(Clone, Debug)]
pub struct DroppedFile {
    /// Its name, without the folders it was in: the page isn't told where it came from.
    pub name: String,
    /// Its MIME type, such as "text/plain", or "" if the browser doesn't know it.
    pub mime: String,
    /// Its size, in bytes.
    pub size: f64,
    file: web_sys::File,
}

impl DroppedFile {
    /// Its name's extension, in lower case, such as "txt"; `None` if it has none.
    pub fn extension(&self) -> Option<String> {
        extension_of(&self.name)
    }

    /// Its contents as text (UTF-8).
    pub async fn text(&self) -> Result<String, String> {
        let text = JsFuture::from(self.file.text()).await.map_err(|err| format!("{err:?}"))?;
        text.as_string().ok_or_else(|| "not text".to_string())
    }
}

fn extension_of(name: &str) -> Option<String> {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() => Some(extension.to_ascii_lowercase()),
        _ => None,
    }
}

/// What to do with files dragged in from outside the window: which to take, and what
/// to do with them once dropped.
#[derive(Clone)]
pub struct FileDrop {
    accepts: Option<Rc<dyn Fn(&DraggedFiles) -> bool>>,
    on_drop: Rc<dyn Fn(Vec<DroppedFile>)>,
    hint: Option<&'static str>,
    refusal: Option<&'static str>,
}

impl FileDrop {
    /// Takes any files, giving them to `on_drop` once dropped.
    pub fn new(on_drop: impl Fn(Vec<DroppedFile>) + 'static) -> Self {
        Self { accepts: None, on_drop: Rc::new(on_drop), hint: None, refusal: None }
    }

    /// Takes only files that `accepts` says it does, asked while they're dragged over:
    /// the pointer shows whether they'd be taken, and those it refuses can't be dropped.
    pub fn accepts(mut self, accepts: impl Fn(&DraggedFiles) -> bool + 'static) -> Self {
        self.accepts = Some(Rc::new(accepts));
        self
    }

    /// Text to show while files it takes are dragged over it, such as "Drop to open".
    pub fn hint(mut self, text: &'static str) -> Self {
        self.hint = Some(text);
        self
    }

    /// Text to show while files it refuses are dragged over it, saying why.
    pub fn refusal(mut self, text: &'static str) -> Self {
        self.refusal = Some(text);
        self
    }

    pub fn hint_text(&self) -> Option<&'static str> {
        self.hint
    }

    pub fn refusal_text(&self) -> Option<&'static str> {
        self.refusal
    }

    /// Whether it takes these files.
    pub fn takes(&self, dragged: &DraggedFiles) -> bool {
        self.accepts.as_ref().is_none_or(|accepts| accepts(dragged))
    }

    /// Handles a `dragenter` or `dragover` event: if files are dragged, keeps the browser
    /// from opening them itself, shows whether they'd be taken, and stops the event
    /// reaching anything further out (the window's). `None` if no files are dragged.
    pub fn over(&self, event: &DragEvent) -> Option<bool> {
        let dragged = dragged(event)?;
        event.prevent_default();
        event.stop_propagation();
        let takes = self.takes(&dragged);
        if let Some(transfer) = event.data_transfer() {
            transfer.set_drop_effect(if takes { "copy" } else { "none" });
        }
        Some(takes)
    }

    /// Handles a `drop` event: if files are dropped, keeps the browser from opening them
    /// itself, stops the event reaching anything further out, and gives them to the
    /// callback if it takes them. Whether it took them.
    pub fn drop(&self, event: &DragEvent) -> bool {
        let Some(dragged) = dragged(event) else { return false };
        event.prevent_default();
        event.stop_propagation();
        if !self.takes(&dragged) {
            return false;
        }
        (self.on_drop)(dropped(event));
        true
    }
}

/// What's known of the files being dragged, if a drag event is carrying files.
pub fn dragged(event: &DragEvent) -> Option<DraggedFiles> {
    let transfer = event.data_transfer()?;
    if !transfer.types().includes(&JsValue::from_str("Files"), 0) {
        return None;
    }
    let items = transfer.items();
    let types = (0..items.length())
        .filter_map(|i| items.get(i))
        .filter(|item| item.kind() == "file")
        .map(|item| item.type_())
        .collect::<Vec<_>>();
    Some(DraggedFiles { types })
}

/// The files a `drop` event carries.
pub fn dropped(event: &DragEvent) -> Vec<DroppedFile> {
    let Some(files) = event.data_transfer().and_then(|transfer| transfer.files()) else { return Vec::new() };
    (0..files.length())
        .filter_map(|i| files.item(i))
        .map(|file| DroppedFile { name: file.name(), mime: file.type_(), size: file.size(), file })
        .collect()
}

/// Handles files dragged over or dropped on the window, wherever nothing else does
/// ([`FileDrop::over`] stops the events reaching the window). Call it once, at startup.
pub fn window_file_drop(drop: FileDrop) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else { return };
    let over = drop.clone();
    let on_over = Closure::<dyn Fn(DragEvent)>::new(move |event: DragEvent| {
        over.over(&event);
    });
    let on_drop = Closure::<dyn Fn(DragEvent)>::new(move |event: DragEvent| {
        drop.drop(&event);
    });
    for name in ["dragenter", "dragover"] {
        let _ = document.add_event_listener_with_callback(name, on_over.as_ref().unchecked_ref());
    }
    let _ = document.add_event_listener_with_callback("drop", on_drop.as_ref().unchecked_ref());
    // For the life of the page.
    on_over.forget();
    on_drop.forget();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions() {
        assert_eq!(extension_of("notes.TXT"), Some("txt".to_string()));
        assert_eq!(extension_of("archive.tar.gz"), Some("gz".to_string()));
        assert_eq!(extension_of("README"), None);
        assert_eq!(extension_of(".profile"), None);
        assert_eq!(extension_of("odd."), None);
    }

    #[test]
    fn dragged_types() {
        let dragged = DraggedFiles::new(["text/plain", ""]);
        assert_eq!(dragged.len(), 2);
        // Unknown types pass, to be judged by name at the drop
        assert!(dragged.all(|mime| mime == "text/plain"));
        assert!(!DraggedFiles::new(["text/plain", "image/png"]).all(|mime| mime == "text/plain"));
        assert!(DraggedFiles::new(["text/plain", "image/png"]).any(|mime| mime == "text/plain"));
        assert!(!DraggedFiles::new(["image/png"]).any(|mime| mime == "text/plain"));
    }
}
