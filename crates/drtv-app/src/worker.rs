//! The threads that talk to DR, and the messages they send back.
//!
//! Two pools, because the two kinds of work have different shapes: a handful of API calls that must
//! not queue behind anything, and a burst of a hundred image downloads that must not block them.
//! Everything is blocking `std` threads — the work is I/O and the counts are small.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use drtv_api::auth;
use drtv_api::{api, card, date, web};

/// A request from the UI thread.
#[derive(Debug)]
pub enum Cmd {
    Home {
        generation: u64,
    },
    Detail {
        id: String,
        generation: u64,
    },
    /// The rest of an episode's season, so an episode page can show what else is in it.
    Siblings {
        id: String,
        generation: u64,
    },
    /// The years each season's episodes span, for the season tiles on a show's page.
    SeasonYears {
        ids: Vec<String>,
        generation: u64,
    },
    Search {
        term: String,
        generation: u64,
    },
    Stream {
        id: String,
        generation: u64,
    },
    Image {
        url: String,
        width: u32,
        height: u32,
    },
    SignIn {
        generation: u64,
    },
    PollSignIn {
        code: auth::DeviceCode,
        generation: u64,
    },
    Profiles,
    Seat {
        id: String,
        segments: Vec<String>,
        generation: u64,
    },
    SignOut,
    /// Write playback progress, in SECONDS. A position at or past the item's length is what makes
    /// DR mark it watched; there is no separate "mark watched" call.
    Progress {
        item_id: String,
        position: i64,
    },
}

/// What a thread sends back.
#[derive(Debug)]
pub enum Msg {
    Home {
        generation: u64,
        result: Result<Vec<card::Shelf>, String>,
    },
    Detail {
        generation: u64,
        result: Result<card::Detail, String>,
    },
    Siblings {
        generation: u64,
        result: Result<card::Detail, String>,
    },
    /// One entry per id asked about — the empty string where DR states no dates, so the app does not
    /// ask twice.
    SeasonYears {
        generation: u64,
        years: std::collections::BTreeMap<String, String>,
    },
    Search {
        generation: u64,
        result: Result<Vec<card::Shelf>, String>,
    },
    Stream {
        generation: u64,
        result: Result<Stream, String>,
    },
    Image {
        url: String,
        /// Echoed back so the cache can store it under the size it asked for: one URL is several
        /// textures, and the reply has to say which.
        width: u32,
        height: u32,
        result: Result<egui::ColorImage, String>,
    },
    SignIn {
        generation: u64,
        result: Result<auth::DeviceCode, String>,
    },
    SignInPoll {
        generation: u64,
        state: PollState,
    },
    Profiles(Result<Vec<auth::Profile>, String>),
    Seated {
        generation: u64,
        result: Result<auth::Stored, String>,
    },
    SignedOut,
    Progress(Result<(), i32>),
}

#[derive(Debug, Clone)]
pub enum PollState {
    Pending,
    Approved,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Stream {
    pub url: String,
    /// Skip-intro and end-credit windows, as `(is_credits, start_s, end_s)`.
    pub markers: Vec<(bool, i64, i64)>,
    /// The item's own length, when DR stated one; the player prefers this to nothing.
    pub duration_s: i64,
}

pub struct Workers {
    api: Sender<Cmd>,
    images: Sender<Cmd>,
    pub rx: Receiver<Msg>,
    threads: Vec<JoinHandle<()>>,
}

impl Workers {
    pub fn new(ctx: &egui::Context) -> Self {
        let (api_tx, api_rx) = channel::<Cmd>();
        let (image_tx, image_rx) = channel::<Cmd>();
        let (msg_tx, msg_rx) = channel::<Msg>();
        let api_rx = std::sync::Arc::new(std::sync::Mutex::new(api_rx));
        let image_rx = std::sync::Arc::new(std::sync::Mutex::new(image_rx));

        let mut threads = Vec::new();
        // Two API threads: a screen change should not wait behind the previous screen's read.
        for n in 0..2 {
            let rx = std::sync::Arc::clone(&api_rx);
            let tx = msg_tx.clone();
            let ctx = ctx.clone();
            threads.push(
                std::thread::Builder::new()
                    .name(format!("drtv-api-{n}"))
                    .spawn(move || {
                        loop {
                            let Ok(cmd) = rx.lock().expect("api queue").recv() else {
                                return;
                            };
                            let Some(msg) = api_command(cmd) else {
                                continue;
                            };
                            wake(&tx, &ctx, msg);
                        }
                    })
                    .expect("spawn api thread"),
            );
        }
        // Three image threads: a poster is ~40 KB and a shelf is 24 of them.
        for n in 0..3 {
            let rx = std::sync::Arc::clone(&image_rx);
            let tx = msg_tx.clone();
            let ctx = ctx.clone();
            threads.push(
                std::thread::Builder::new()
                    .name(format!("drtv-image-{n}"))
                    .spawn(move || {
                        loop {
                            let Ok(cmd) = rx.lock().expect("image queue").recv() else {
                                return;
                            };
                            if let Some(msg) = image_command(cmd) {
                                wake(&tx, &ctx, msg);
                            }
                        }
                    })
                    .expect("spawn image thread"),
            );
        }

        Self { api: api_tx, images: image_tx, rx: msg_rx, threads }
    }

    pub fn api(&self) -> &Sender<Cmd> {
        &self.api
    }

    pub fn images(&self) -> &Sender<Cmd> {
        &self.images
    }

    /// Everything that arrived since last frame.
    pub fn drain(&self) -> Vec<Msg> {
        self.rx.try_iter().collect()
    }

    /// Ask every thread to finish once its current request is done, then join. Called on exit so a
    /// request in flight cannot outlive the window it was made for.
    pub fn shutdown(self) {
        drop(self.api);
        drop(self.images);
        drop(self.rx);
        for thread in self.threads {
            let _ = thread.join();
        }
    }
}

fn wake(tx: &Sender<Msg>, ctx: &egui::Context, msg: Msg) {
    if tx.send(msg).is_ok() {
        ctx.request_repaint();
    }
}

/// A usable session, refreshed if it is close to expiring. `None` means "act signed out": either
/// nobody is signed in, or the refresh token is dead and only a new code will help.
fn session() -> Option<auth::Stored> {
    auth::load()?;
    match auth::ensure_fresh() {
        auth::Freshness::Ok(stored) | auth::Freshness::Refreshed(stored) => Some(stored),
        auth::Freshness::NeedsSignIn(why) => {
            tracing::info!("session needs a new sign-in: {why}");
            None
        }
    }
}

fn token(stored: &Option<auth::Stored>) -> String {
    stored.as_ref().map(|s| s.profile.clone()).unwrap_or_default()
}

fn api_command(cmd: Cmd) -> Option<Msg> {
    match cmd {
        Cmd::Home { generation } => {
            let stored = session();
            let universe = auth::universe();
            let watches = api::watched(&token(&stored));
            // **The front page is the site's, not the television box's.** DR composes both editions
            // from one catalogue with one CMS, and they genuinely differ: thirty-nine rows on
            // dr.dk/drtv against nineteen on the television service, with the same names over
            // different lists. This app is a window on a desktop, so it shows the page a desktop
            // shows — and falls back to the television composition only if the site's markup has
            // moved, which is stated in the log rather than hidden.
            let (page, web) = match web::page() {
                Some(page) => (page, true),
                None => {
                    tracing::info!(
                        "dr.dk's page could not be read; falling back to the television one"
                    );
                    let Some(page) = api::home(&universe) else {
                        return Some(Msg::Home {
                            generation,
                            result: Err("DR svarede ikke på forsiden".to_string()),
                        });
                    };
                    (page, false)
                }
            };
            let mut shelves = card::shelves(&page, &watches);
            // `Se videre` and `Min liste` are the profile's own, and live behind a different
            // endpoint from the CMS lists: an empty token answers nothing without a request.
            let profile = token(&stored);
            let owned: std::collections::BTreeMap<String, Vec<api::Item>> =
                card::pending_user_lists(&shelves)
                    .into_iter()
                    .filter_map(|id| {
                        let path = card::user_list_path(&id)?;
                        Some((id, api::user_list(&profile, path)))
                    })
                    .collect();
            card::fill_user_lists(&mut shelves, &owned, &watches);
            // **Not every edition names the viewer's own row.** DR's web front page is composed as
            // an experiment and `ContinueWatching` comes and goes with it; a signed-in viewer's
            // half-watched programmes belong on their page either way, so the row is asked for and
            // inserted under the band when today's composition left it out.
            if !profile.is_empty() && !card::names_continue_watching(&shelves) {
                let rows = api::user_list(&profile, "continue-watching");
                if card::insert_continue_watching(&mut shelves, &rows, &watches) {
                    tracing::info!(
                        "today's edition left out \"Se videre\"; added it from the profile"
                    );
                }
            }
            // `Mest sete lige nu` and the rest of DR's own rows are not lists at all: the page only
            // names them, and `/recommendations/{id}` — with the profile's token — is what fills
            // them. Without a seat this asks nothing and the row is dropped with the other empties.
            let personal: Vec<api::List> = card::pending_recommendations(&shelves)
                .into_iter()
                .filter_map(|id| api::recommendations(&id, &profile, &universe))
                .collect();
            if !personal.is_empty() {
                card::fill_lists(&mut shelves, &personal, &watches);
            }
            let pending = card::pending_list_ids(&shelves);
            if !pending.is_empty() {
                // Each edition numbers its lists its own way — `559086` against a UUID — so the
                // rows have to be asked for on the service that named them.
                let lists =
                    if web { web::lists(&pending) } else { api::lists(&pending, &universe) };
                card::fill_lists(&mut shelves, &lists, &watches);
            }
            // **A row that came back empty has been asked and has nothing to show.** The site's
            // algorithmic rows can only be opened with a web sign-in, which this app does not have,
            // so each one is filled from the television edition's row of the same name — same
            // catalogue, DR's own editorial row. What has no namesake is left out instead of being
            // drawn as a heading with nothing under it.
            let empty = shelves.iter().any(|s| s.items.is_empty() && !s.title.is_empty());
            if empty && let Some(television) = api::home(&universe) {
                for namesake in card::empty_namesakes(&shelves, &television) {
                    let list = if namesake.recommendation {
                        api::recommendations(&namesake.id, &profile, &universe)
                    } else {
                        api::lists(std::slice::from_ref(&namesake.id), &universe).into_iter().next()
                    };
                    let Some(list) = list else {
                        continue;
                    };
                    card::fill_namesake(&mut shelves, &namesake.shelf, &list, &watches);
                    tracing::info!(
                        "\"{}\" is the television edition's row {}",
                        namesake.shelf,
                        namesake.id
                    );
                }
            }
            // **A request that failed is not a row that is empty.** `Se videre` is fetched from the
            // account endpoint on every load; one timeout must not take a viewer's half-watched
            // programmes off their front page, so a row that is still *pending* stays in the model
            // (and is skipped by the page, which draws no heading without tiles) until the next
            // load answers it. What was asked and came back empty — including every row of the web
            // edition that no namesake could fill — is what goes.
            let before = shelves.len();
            card::drop_empty(&mut shelves);
            if shelves.len() < before {
                tracing::info!(
                    "{} row(s) had nothing to show and were left out",
                    before - shelves.len()
                );
            }
            Some(Msg::Home { generation, result: Ok(shelves) })
        }

        Cmd::Detail { id, generation } => {
            let stored = session();
            let watches = api::watched(&token(&stored));
            let Some(item) = api::expanded(&id) else {
                return Some(Msg::Detail {
                    generation,
                    result: Err("Titlen kunne ikke hentes".to_string()),
                });
            };
            Some(Msg::Detail { generation, result: Ok(card::detail(&item, &watches)) })
        }

        Cmd::Siblings { id, generation } => {
            let stored = session();
            let watches = api::watched(&token(&stored));
            let Some(item) = api::expanded(&id) else {
                return Some(Msg::Siblings { generation, result: Err(String::new()) });
            };
            Some(Msg::Siblings { generation, result: Ok(card::detail(&item, &watches)) })
        }

        Cmd::SeasonYears { ids, generation } => Some(Msg::SeasonYears {
            generation,
            years: ids.iter().map(|id| (id.clone(), season_years(id))).collect(),
        }),

        Cmd::Search { term, generation } => {
            let stored = session();
            let universe = auth::universe();
            let watches = api::watched(&token(&stored));
            let Some(reply) = api::search(&term, &token(&stored), &universe) else {
                return Some(Msg::Search {
                    generation,
                    result: Err("Søgningen kunne ikke gennemføres".to_string()),
                });
            };
            // DR answers in named groups; keep the ones that carry items, in its own order, and
            // rename the two that read oddly in a desktop layout.
            let groups = [
                (&reply.playable, "Titler"),
                (&reply.series, "Serier"),
                (&reply.movies, "Film"),
                (&reply.tv, "TV"),
            ];
            let mut shelves = Vec::new();
            for (group, fallback) in groups {
                if group.items.is_empty() {
                    continue;
                }
                // DR sends `"playable"`, `"series"` … — the group's machine key, not a heading. A
                // key is all lower-case ASCII; a real label ("Populært lige nu") never is.
                let keyish = group.title.is_empty()
                    || group.title.chars().all(|c| !c.is_alphabetic() || c.is_lowercase());
                let title = if keyish { fallback.to_string() } else { group.title.clone() };
                shelves.push(card::Shelf {
                    hero: false,
                    id: format!("search-{title}"),
                    title,
                    items: group.items.iter().map(|i| card::card(i, watches.get(&i.id))).collect(),
                    pending: false,
                    recommendation: false,
                });
            }
            Some(Msg::Search { generation, result: Ok(shelves) })
        }

        Cmd::Stream { id, generation } => {
            let Some(files) = api::videos(&id, api::Resolution::Best) else {
                return Some(Msg::Stream {
                    generation,
                    result: Err("DR havde ingen afspilning til denne titel".to_string()),
                });
            };
            let Some(file) = api::stream_file(&files) else {
                return Some(Msg::Stream {
                    generation,
                    result: Err("Ingen afspilningsbar fil i svaret".to_string()),
                });
            };
            Some(Msg::Stream {
                generation,
                result: Ok(Stream {
                    url: file.url.clone(),
                    markers: api::markers(file),
                    duration_s: api::item(&id).map(|i| i.duration).unwrap_or(0),
                }),
            })
        }

        Cmd::SignIn { generation } => Some(Msg::SignIn {
            generation,
            result: auth::start().ok_or_else(|| "DR svarede ikke på login".to_string()),
        }),

        Cmd::PollSignIn { code, generation } => {
            let state = match auth::poll(&code) {
                auth::Poll::Pending => PollState::Pending,
                auth::Poll::SlowDown => PollState::Pending,
                auth::Poll::Failed(why) => PollState::Failed(why),
                auth::Poll::Approved { access, id, refresh } => {
                    match auth::exchange(&access, &id, &refresh) {
                        Some(stored) => {
                            if auth::save(&stored) {
                                PollState::Approved
                            } else {
                                PollState::Failed("sessionen kunne ikke gemmes".to_string())
                            }
                        }
                        None => PollState::Failed("DR afviste login".to_string()),
                    }
                }
            };
            tracing::debug!("sign-in poll: {state:?}");
            Some(Msg::SignInPoll { generation, state })
        }

        Cmd::Profiles => Some(Msg::Profiles(
            auth::profiles().ok_or_else(|| "Profil-listen kunne ikke hentes".to_string()),
        )),

        Cmd::Seat { id, segments, generation } => {
            let result = match auth::select_profile(&id, &segments) {
                Ok(stored) => Ok(stored),
                Err(refusal) => Err(refusal.why()),
            };
            Some(Msg::Seated { generation, result })
        }

        Cmd::SignOut => {
            auth::sign_out();
            Some(Msg::SignedOut)
        }

        Cmd::Progress { item_id, position } => {
            let stored = session()?;
            Some(Msg::Progress(api::set_watched(&stored.profile, &item_id, position.max(0))))
        }

        // Image work is only ever sent on the image queue.
        Cmd::Image { .. } => None,
    }
}

/// The years a season's episodes span — `"2025"`, or `"2025-2026"` for one that ran over New Year.
///
/// **A season card cannot answer this by itself.** DR sends a season with one `releaseYear` and no
/// dates at all (`AvailableFrom` is absent on season items, present on episodes), so a season is
/// dated by reading its episodes. The empty string means "asked, and DR states nothing": the card
/// then falls back to its own year rather than waiting for an answer that is not coming.
fn season_years(id: &str) -> String {
    let Some(item) = api::expanded(id) else {
        return String::new();
    };
    date::span(item.episodes.items.iter().filter_map(|episode| {
        episode.custom_str("AvailableFrom").and_then(date::year).or(episode.release_year)
    }))
}

fn image_command(cmd: Cmd) -> Option<Msg> {
    let Cmd::Image { url, width, height } = cmd else {
        return None;
    };
    Some(Msg::Image { result: fetch_image(&url, width, height), url, width, height })
}

fn fetch_image(url: &str, width: u32, height: u32) -> Result<egui::ColorImage, String> {
    let url = drtv_api::card::sized(url, width, height);
    let headers = vec!["Accept: image/avif,image/webp,image/jpeg".to_string()];
    let resp = drtv_net::get(&url, &headers).map_err(|e| e.to_string())?;
    if !resp.ok() {
        return Err(format!("HTTP {}", resp.status));
    }
    let image = image::load_from_memory(&resp.body).map_err(|e| e.to_string())?;
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}
