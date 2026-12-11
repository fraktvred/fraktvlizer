//! The meshes every engine on one GPU shares (`Pipelines::meshes`, so a store's engines share them and
//! `Engine::new`'s stay apart): a model file, text, SVG or sculpture is built once on a "model" thread
//! and its buffers made once, however many engines draw it (the output, the pictures, the 3D tab's view).
//! Until 2026-12-11 each engine read and kept its own: a scanned OBJ of 1.3M triangles held about 1 GB
//! an engine, 4.2 GB in all. The store keeps a mesh only while an engine does (`Weak`), so a sweep of
//! every engine's meshes frees it. Shapes made inline and the depth camera's cloud stay each engine's.

use super::*;
use std::sync::{Arc, Weak};

type Built = Result<(mesh::Mesh, Option<crate::model::Model>), String>;

enum Entry {
    /// Built on the "model" thread.
    Reading(std::sync::mpsc::Receiver<Built>),
    /// Built, its buffers being made by the engine that found it so, outside the lock: the render thread
    /// never waits on another thread's upload (283 MB take a while).
    Uploading,
    /// On the GPU while an engine keeps it; one no engine keeps any more is built again.
    Ready(Weak<Uploaded>),
    /// Built, but too big for this GPU (`Engine::uploaded`): drawn as nothing, never tried again.
    Refused,
    /// Would not build, and when: tried again after `RETRY`.
    Failed(std::time::Instant),
}

/// One store's meshes by key (`mesh_key`).
#[derive(Default)]
pub(crate) struct Meshes(std::sync::Mutex<HashMap<String, Entry>>);

/// What `Meshes::ask` found.
pub(super) enum Asked {
    /// Not there yet (being built or uploaded, or failed lately): the clip draws nothing meanwhile.
    Waiting,
    /// Built, for the asking engine to upload and hand to `Pending::made`.
    Built(Box<(mesh::Mesh, Option<crate::model::Model>)>, Pending),
    /// On the GPU, or None: it cannot be drawn on this GPU.
    Made(Option<Arc<Uploaded>>),
}

/// A built mesh one engine is uploading. Dropped without `made` (the upload panicked) it reads as failed,
/// so no engine waits on it for good.
pub(super) struct Pending {
    meshes: Arc<Meshes>,
    key: String,
    done: bool,
}

impl Pending {
    /// The upload's outcome, kept for every engine of the store.
    pub(super) fn made(mut self, uploaded: Option<Uploaded>) -> Option<Arc<Uploaded>> {
        let made = uploaded.map(Arc::new);
        let entry = made.as_ref().map_or(Entry::Refused, |made| Entry::Ready(Arc::downgrade(made)));
        crate::lock(&self.meshes.0).insert(std::mem::take(&mut self.key), entry);
        self.done = true;
        made
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        if !self.done {
            crate::lock(&self.meshes.0).insert(std::mem::take(&mut self.key), Entry::Failed(std::time::Instant::now()));
        }
    }
}

impl Meshes {
    /// Whether `key` is being built or uploaded: the object's last mesh plays on meanwhile.
    pub(super) fn building(&self, key: &str) -> bool {
        matches!(crate::lock(&self.0).get(key), Some(Entry::Reading(_) | Entry::Uploading))
    }

    /// `key`'s mesh (of `body`), starting its build on a "model" thread the first time any engine of the
    /// store asks, and again when no engine kept it or `RETRY` after a failure. Never waits.
    pub(super) fn ask(self: &Arc<Self>, key: &str, body: &Body, subdivision: f32) -> Asked {
        let mut entries = crate::lock(&self.0);
        match entries.get_mut(key) {
            Some(Entry::Ready(kept)) => {
                if let Some(kept) = kept.upgrade() {
                    return Asked::Made(Some(kept));
                }
            }
            Some(Entry::Refused) => return Asked::Made(None),
            Some(Entry::Uploading) => return Asked::Waiting,
            Some(Entry::Failed(when)) => {
                // a file still gone waits on without a read or a note: one a show pointed at in
                // Downloads was read and noted every 5 s on two threads all night (2026-11-22)
                let gone = || body.path().is_some_and(|path| !std::path::Path::new(path).exists());
                if when.elapsed() >= RETRY && gone() {
                    *when = std::time::Instant::now();
                }
                if when.elapsed() < RETRY {
                    return Asked::Waiting;
                }
            }
            Some(Entry::Reading(receive)) => {
                let (entry, asked) = match receive.try_recv() {
                    Err(std::sync::mpsc::TryRecvError::Empty) => return Asked::Waiting,
                    Ok(Ok(built)) => {
                        let pending = Pending { meshes: self.clone(), key: key.to_string(), done: false };
                        (Entry::Uploading, Asked::Built(Box::new(built), pending))
                    }
                    Ok(Err(error)) => {
                        crate::trail::note(format!("a 3D file would not load: {error}"));
                        (Entry::Failed(std::time::Instant::now()), Asked::Waiting)
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => (Entry::Failed(std::time::Instant::now()), Asked::Waiting),
                };
                entries.insert(key.to_string(), entry);
                return asked;
            }
            None => {}
        }
        // builds nobody asks for any more (a Shape stepped on, a word typed on) are let go, and keys no engine
        // keeps forgotten. shortcut: other builds in flight go too and start again when asked; keep the wanted
        // ones if that shows
        if entries.values().filter(|entry| matches!(entry, Entry::Reading(_))).count() >= 32 {
            entries.retain(|_, entry| !matches!(entry, Entry::Reading(_)));
        }
        if entries.len() >= 256 {
            entries.retain(|_, entry| !matches!(entry, Entry::Ready(kept) if kept.strong_count() == 0));
        }
        let (send, receive) = std::sync::mpsc::channel();
        let body = body.clone();
        let started = std::thread::Builder::new().name("model".into()).spawn(move || {
            let _ = send.send(build(&body, subdivision).map(|(mesh, model)| (mesh.flattened(), model)));
        });
        let entry = if started.is_ok() { Entry::Reading(receive) } else { Entry::Failed(std::time::Instant::now()) };
        entries.insert(key.to_string(), entry);
        Asked::Waiting
    }
}
