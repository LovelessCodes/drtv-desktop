//! Artwork, by URL.
//!
//! DR's CDN resizes server-side, so the cache asks for the pixels a tile will actually draw and then
//! keeps the decoded texture. Eviction is by insertion order: the app is a browser with one screen
//! in front at a time, and a texture that scrolled off a shelf five minutes ago is the one to drop.
//!
//! **The same photograph at two sizes is two textures.** A key is the URL *and* the pixels asked
//! for, because a URL is not a size: the hero band drew its own slide at 1920×1080 and then drew the
//! twelve cards along its bottom at 234×132 from the same address, so whichever asked first decided
//! how sharp every slide would be — and the cards, drawn after the first slide, always won. Every
//! slide but the one on screen at load came back as a thumbnail stretched across the band.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};

use crate::worker::{Cmd, Workers};

pub struct ImageCache {
    textures: HashMap<String, egui::TextureHandle>,
    /// In flight, and dead. Both live behind a cell because the tile asks for its art **while it
    /// paints** — where the borrow is shared, and where the answer is "does this rectangle need a
    /// picture at all". A shelf can hold 134 titles; eagerly requesting every row on the page was
    /// how the whole front page used to be downloaded to show six of it.
    started: RefCell<HashSet<String>>,
    /// URLs that already failed once. Retrying them every frame would be a request storm.
    dead: RefCell<HashSet<String>>,
    /// Insertion order, oldest first. The bound is generous: a screen holds about 30 posters, and
    /// ten screens of history is still less than 30 MB of texture.
    order: VecDeque<String>,
    limit: usize,
}

impl ImageCache {
    pub fn new() -> Self {
        Self {
            textures: HashMap::new(),
            started: RefCell::new(HashSet::new()),
            dead: RefCell::new(HashSet::new()),
            order: VecDeque::new(),
            limit: 300,
        }
    }

    /// The texture for `url`, if it has arrived. Cheap: a handle clone is an `Arc` bump.
    pub fn get(&self, url: &str, width: u32, height: u32) -> Option<egui::TextureHandle> {
        if url.is_empty() {
            return None;
        }
        self.textures.get(&Self::key(url, width, height)).cloned()
    }

    /// A URL is an address, not a size: the texture that fills a hero band is not the one under a
    /// card along its bottom, and both are `ResizeImage` requests to the same path.
    fn key(url: &str, width: u32, height: u32) -> String {
        format!("{url}@{width}x{height}")
    }

    /// Ask a worker for `url` at the pixels the tile will draw, unless it is already here or on its
    /// way. Called for every visible card every frame, so it must stay a hash lookup.
    pub fn want(&self, workers: &Workers, url: &str, width: u32, height: u32) {
        if url.is_empty() {
            return;
        }
        let key = Self::key(url, width, height);
        if self.textures.contains_key(&key) || self.dead.borrow().contains(&key) {
            return;
        }
        let mut started = self.started.borrow_mut();
        if started.contains(&key) {
            return;
        }
        if workers.images().send(Cmd::Image { url: url.to_string(), width, height }).is_ok() {
            started.insert(key);
        }
    }

    /// The lookup a screen hands its tiles: ask for the art, then answer with whatever is here. The
    /// asking is what makes art lazy — a tile that is scrolled out of view is never painted, so it
    /// never asks, and a row of 134 posters costs the six the window shows.
    pub fn lookup<'a>(
        &'a self,
        workers: &'a Workers,
        width: u32,
        height: u32,
    ) -> impl Fn(&str) -> Option<egui::TextureHandle> + 'a {
        move |url: &str| {
            self.want(workers, url, width, height);
            self.get(url, width, height)
        }
    }

    /// A decoded image from a worker. Uploading is the UI thread's job; that is the only place the
    /// egui context may be touched.
    pub fn insert(
        &mut self,
        ctx: &egui::Context,
        url: &str,
        width: u32,
        height: u32,
        image: egui::ColorImage,
    ) {
        let key = Self::key(url, width, height);
        self.started.borrow_mut().remove(&key);
        let name = format!("art:{key}");
        let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
        self.textures.insert(key.clone(), texture);
        self.order.push_back(key);
        while self.order.len() > self.limit {
            if let Some(evicted) = self.order.pop_front()
                && self.textures.remove(&evicted).is_some()
            {
                self.started.borrow_mut().remove(&evicted);
            }
        }
    }

    /// A URL that failed stays failed for this session: retrying a 404 on every frame is how a UI
    /// turns into a request storm. The tile draws its placeholder instead.
    pub fn failed(&mut self, url: &str, width: u32, height: u32) {
        let key = Self::key(url, width, height);
        self.started.borrow_mut().remove(&key);
        self.textures.remove(&key);
        self.dead.borrow_mut().insert(key);
        tracing::debug!("artwork unavailable: {url} at {width}x{height}");
    }
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new()
    }
}
