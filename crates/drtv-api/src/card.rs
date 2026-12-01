//! DR's wire items → the cards the UI draws.
//!
//! This is the one place a DR field name is read for presentation. Screens ask a [`Card`] for its
//! title, its picture and its progress, and never learn that DR spells a film `program` or hides the
//! episode number in a play-button label.

use std::collections::BTreeMap;

use crate::api::{self, Item, Watch};
use crate::date;

/// What a card *is*, in the app's vocabulary rather than DR's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// DR's `program` — a feature film or a one-off.
    Movie,
    Show,
    Season,
    Episode,
    Other,
}

impl Kind {
    fn parse(kind: &str) -> Self {
        match kind {
            // **DR spells a feature `program`** — it never sends `movie`.
            "program" => Kind::Movie,
            "show" => Kind::Show,
            "season" => Kind::Season,
            "episode" => Kind::Episode,
            _ => Kind::Other,
        }
    }

    /// Whether opening this card means playing it, rather than opening a page about it.
    pub fn playable(self) -> bool {
        matches!(self, Kind::Movie | Kind::Episode)
    }

    /// Whether the page needs a season bar and an episode list.
    pub fn container(self) -> bool {
        matches!(self, Kind::Show | Kind::Season)
    }
}

/// One tile.
#[derive(Debug, Clone, Default)]
pub struct Card {
    pub id: String,
    pub kind: String,
    pub title: String,
    /// The episode's own name (`episodeName`) when it has one; empty for films and shows.
    pub episode_name: String,
    pub description: String,
    /// 2:3 art for the portrait tile. For an episode this is the SHOW's key art, because DR fills
    /// an episode's `poster` with it.
    pub poster: String,
    /// 16:9 art the item owns: an episode's own still, a show's wallpaper. Landscape tiles and the
    /// detail backdrop use this, and it must never be the show's poster.
    pub still: String,
    pub year: Option<i64>,
    /// Seconds. Zero when DR does not say.
    pub duration_s: i64,
    /// Milliseconds already watched, or 0. DR stores seconds.
    pub resume_ms: i64,
    pub watched: bool,
    pub season: i64,
    pub episode: i64,
    pub show_id: String,
    pub season_id: String,
    pub genres: Vec<String>,
    /// `"MRAM-11"`, `"Tilgængelig til 21. dec"`, … — DR's own age and availability copy.
    pub rating: Option<String>,
    /// `"S5:E31 <name>"` as DR prints it under its own play button.
    pub label: Option<String>,
    /// How many episodes a season holds, when DR says. Used for "12 afsnit" copy.
    pub episode_count: i64,
    /// The complete date this item came out, as DR prints it: `"12. okt. 2015"`. Empty when DR
    /// states none.
    pub released: Option<String>,
    /// The year `released` names, or DR's `releaseYear` where there is no date. Seasons are dated by
    /// the span of these across their episodes.
    pub released_year: Option<i64>,
    /// The years a season covers — `"2015"`, or `"2025-2026"` for a season that ran over New Year.
    /// Empty until the worker has read the season's episodes; `years()` falls back to `year`.
    pub season_years: String,
}

impl Card {
    pub fn kind(&self) -> Kind {
        Kind::parse(&self.kind)
    }

    /// 0.0–1.0, or 0.0 when nothing is known.
    pub fn progress(&self) -> f32 {
        if self.duration_s <= 0 || self.resume_ms <= 0 {
            return 0.0;
        }
        (self.resume_ms as f32 / (self.duration_s as f32 * 1000.0)).clamp(0.0, 1.0)
    }

    pub fn resume_seconds(&self) -> i64 {
        if self.resume_ms <= 0 { 0 } else { self.resume_ms / 1000 }
    }

    /// The heading a tile draws above its kicker.
    ///
    /// **For most seasons this is the show's name, because DR gives such a season no name of its
    /// own**: the season item carries the show's `title` unchanged, so a row of them reads *Indefra
    /// med Anders Agger* eight times over. Where DR *does* name the season it qualifies the same
    /// title — *Hammerslag: 2015*, one season per year — and that is worth the space. Two shows also
    /// repeat themselves after the colon (*Braceface: Braceface*), which is worth nothing at all.
    /// The number that does distinguish them is `seasonNumber`, and it is [`Self::subtitle`].
    pub fn tile_title(&self) -> String {
        if self.kind() != Kind::Season {
            return self.title.clone();
        }
        match self.title.split_once(": ") {
            Some((show, rest)) if show.trim() == rest.trim() => show.trim().to_owned(),
            _ => self.title.clone(),
        }
    }

    /// The line between a tile's heading and its kicker, for the cards where the heading cannot say
    /// everything.
    ///
    /// **A season needs one, because its heading is a number.** "Sæson 3" says which one; the show's
    /// name — which is the season's `title`, see `tile_title` — says of what. Nothing else has a
    /// second line to add, so everything else returns nothing and keeps the taller title block.
    /// The dim line under a heading, empty when a card has nothing to add. A season's is its
    /// number: [`Self::tile_title`] carries the name, and this is the only line that tells eight
    /// seasons of one show apart — unless the name already says it, which is what DR does to the
    /// one-season-per-year shows (*Hammerslag: 2015*, then "Sæson 2015" a line below it).
    pub fn subtitle(&self) -> String {
        if self.kind() != Kind::Season || self.season <= 0 || self.names_its_number() {
            return String::new();
        }
        format!("Sæson {}", self.season)
    }

    /// Whether the heading already spells the season's number out — *Hammerslag: 2015* names both
    /// the show and the season, and the tile does not need to say "Sæson 2015" underneath it.
    fn names_its_number(&self) -> bool {
        self.season > 0
            && self
                .tile_title()
                .split(|c: char| !c.is_ascii_digit())
                .any(|digits| digits.parse::<i64>() == Ok(self.season))
    }

    /// The years a card covers: a season's own span once the worker has measured it, else DR's
    /// `releaseYear`.
    pub fn years(&self) -> String {
        if !self.season_years.is_empty() {
            return self.season_years.clone();
        }
        self.year.map(|y| y.to_string()).unwrap_or_default()
    }

    /// The line under the title on a tile: `"S5:E31 · 12. okt. 2015"` for an episode, the years for
    /// a season, the year for a film.
    pub fn kicker(&self) -> String {
        let numbered = self.season > 0 && self.episode > 0;
        match self.kind() {
            // **The numbers, not DR's label.** `PlayButtonExtraDetails` reads "S2026:E17 Klar! Læg an!
            // Skyd!" — the label repeats the episode's own title, and a kicker that repeats the line
            // above it is noise. The numbers are the part a viewer scans for.
            Kind::Episode => {
                let number = if numbered {
                    format!("S{}:E{}", self.season, self.episode)
                } else {
                    short_label(self.label.as_deref())
                };
                join(&number, self.released.as_deref().unwrap_or_default())
            }
            // The heading is the show's name and the subtitle the season's number, so the kicker
            // carries what a viewer chooses between: when it ran, and how long it is. The year goes
            // when its own name already said it — "2015", "Hammerslag: 2015" and "19 afsnit" is one
            // number too many.
            Kind::Season => {
                let length = match self.episode_count {
                    0 => String::new(),
                    n => format!("{n} afsnit"),
                };
                let years = self.years();
                let years = if self.names_its_number() && years == self.season.to_string() {
                    String::new()
                } else {
                    years
                };
                join(&years, &length)
            }
            _ => self.year.map(|y| y.to_string()).unwrap_or_default(),
        }
    }
}

/// `"a · b"`, or just the one that is not empty.
fn join(left: &str, right: &str) -> String {
    match (left.is_empty(), right.is_empty()) {
        (true, _) => right.to_string(),
        (_, true) => left.to_string(),
        _ => format!("{left} · {right}"),
    }
}

/// The leading "S5:E31" of DR's label, when the numbering fields did not arrive.
fn short_label(label: Option<&str>) -> String {
    let Some(label) = label else {
        return String::new();
    };
    let mut out = String::new();
    for (i, c) in label.char_indices() {
        if i == 0 && c != 'S' {
            break;
        }
        if i > 0 && !(c.is_ascii_digit() || matches!(c, 'S' | 'E' | ':')) {
            break;
        }
        out.push(c);
    }
    if out.contains(":E") { out } else { String::new() }
}

/// Map one DR item. `watch` is the signed-in profile's history for that item, when there is one.
pub fn card(item: &Item, watch: Option<&Watch>) -> Card {
    let kind = Kind::parse(&item.kind);
    // A portrait tile wants 2:3 art. An episode's own art is 16:9, so its tile uses the show's
    // poster; a search result or an episode row draws `still` instead.
    let poster = if kind == Kind::Episode || !item.images.poster.is_empty() {
        sized(&item.images.poster, 480, 720)
    } else if !item.images.tile.is_empty() {
        sized(&item.images.tile, 480, 720)
    } else {
        sized(&item.images.wallpaper, 480, 720)
    };
    // The item's OWN landscape art, in preference order: an episode's still, a show's wallpaper, a
    // film's tile.
    let still = if !item.images.tile.is_empty() {
        sized(&item.images.tile, 960, 540)
    } else if !item.images.wallpaper.is_empty() {
        sized(&item.images.wallpaper, 960, 540)
    } else {
        sized(&item.images.poster, 960, 540)
    };
    let description = if item.description.trim().is_empty() {
        item.short_description.trim().to_string()
    } else {
        item.description.trim().to_string()
    };
    let (episode, season) = numbering(item);
    let resume_ms = match watch {
        Some(w) if !w.fully && w.position > 0 => w.position * 1000,
        _ => 0,
    };
    Card {
        id: item.id.clone(),
        kind: item.kind.clone(),
        title: if item.title.is_empty() { item.episode_name.clone() } else { item.title.clone() },
        episode_name: item.episode_name.clone(),
        description,
        poster,
        still,
        year: item.release_year.filter(|y| *y > 0),
        duration_s: item.duration,
        resume_ms,
        watched: matches!(watch, Some(w) if w.fully),
        season,
        episode,
        show_id: item.show_id.clone(),
        season_id: item.season_id.clone(),
        genres: item.genres.iter().map(|g| g.title().to_string()).collect(),
        rating: item.custom_str("ClassificationRating").map(str::to_string),
        label: item.custom_str("PlayButtonExtraDetails").map(str::to_string),
        episode_count: if item.episode_count > 0 {
            item.episode_count
        } else {
            item.available_episode_count
        },
        // DR's own copy first: it is the date DR prints, in Copenhagen's calendar. The ISO stamp is
        // the same fact in UTC, and only used when the copy carries no date (see `date`).
        released: item
            .custom_str("ContextualTitleExtraDetails")
            .and_then(date::from_copy)
            .or_else(|| item.custom_str("AvailableFrom").and_then(date::from_iso)),
        released_year: item.custom_str("AvailableFrom").and_then(date::year).or(item.release_year),
        season_years: String::new(),
    }
}

/// One shelf on the front page.
#[derive(Debug, Clone, Default)]
pub struct Shelf {
    pub id: String,
    pub title: String,
    pub items: Vec<Card>,
    /// The entry named a list instead of carrying items, and that list has not been fetched yet.
    /// Distinct from "carried items that were all filtered out", which must not be re-requested.
    pub pending: bool,
    /// The row is DR's own, computed for this viewer rather than filled by an editor, and must be
    /// asked for at `/recommendations/{id}` — `/lists` answers such an id with nothing at all.
    pub recommendation: bool,
    /// **This entry is the page's hero, not one of its rows.** Drawn as a band at the top, one
    /// title at a time; see [`is_hero`].
    pub hero: bool,
}

/// The whole front page, in DR's own order.
pub fn shelves(page: &api::Page, watches: &BTreeMap<String, Watch>) -> Vec<Shelf> {
    let mut shelves: Vec<Shelf> = Vec::with_capacity(page.entries.len());
    for entry in &page.entries {
        // A DR page entry either carries its items inline (a hand-picked shelf) or names a list to
        // fetch. `items` is filled in later for the second kind.
        let source = entry.list.as_ref();
        let items: Vec<Card> = source
            .map(|list| {
                list.items
                    .iter()
                    .filter(|item| wants_tile(item))
                    .map(|i| card(i, watches.get(&i.id)))
                    .collect()
            })
            .unwrap_or_default();
        // **The entry's own title, never the list's.** A list's title is CMS copy — "DRTV Hero Monday
        // 06.00", "Top text links + Jul (2)" — and a shelf with no title is a hand-picked row that DR
        // itself draws without a heading.
        let title = entry.title.clone();
        let id = source.map(|l| l.id.clone()).unwrap_or_else(|| entry.title.clone());
        // A list is fetched separately unless the reply already carried all of it. "Has no items"
        // was the original test, and it left any list DR inlined *partly* — twenty-four of
        // forty-two — as a shelf that simply stopped at twenty-four.
        let pending = source.is_some_and(|list| {
            list.items.is_empty() || (list.size > 0 && (list.items.len() as i64) < list.size)
        });
        if title.is_empty() && items.is_empty() && !pending {
            continue;
        }
        let recommendation = is_recommendation(entry);
        let hero = is_hero(entry);
        shelves.push(Shelf { id, title, items, pending, recommendation, hero });
    }
    shelves
}

/// Whether a front-page entry is one of DR's **personal** rows.
///
/// DR ships two spellings of the same thing, and both are answered by `/recommendations/{id}` rather
/// than `/lists`: the entry type `RecommendationEntry`, and an ordinary `ListEntry` whose list carries
/// `customFields.UsecaseId`. *Mest sete lige nu* arrives as the first on the television page and as the
/// second on the web page — and `/lists` returns neither, so the row was dropped as empty.
fn is_recommendation(entry: &api::Entry) -> bool {
    entry.kind == "RecommendationEntry" || entry.list.as_ref().is_some_and(api::List::personal)
}

/// Whether a front-page entry is DR's **hero**, which its own client draws as a band and never as a
/// row of posters.
///
/// Drawing that entry as a shelf invents a row DR does not have — twelve posters where DR has one
/// title at a time — and pushes *Nye programmer*, the page's first real shelf, below it. The site
/// even ships the slot's CMS name as its title (`header : DRH6 : entry-0`), which is a heading no
/// viewer should ever read.
///
/// **DR does not state the role the same way twice**, so the test reads every place it has been
/// found, and none of them is the title:
///
/// - the list's `customFields.PathIdSegment` — `drtv-hero-monday-0600_148046` on the television
///   edition and on the site while it set that field;
/// - the list's `path` — `/liste/hero-tirsdag-xns2t`, which is what the site switched to on
///   2026-12-01, the day it stopped setting `PathIdSegment` on the hero altogether;
/// - the entry's own `customFields.autoCycle` — the seconds DR wants each slide held, which is a
///   property of a band and of nothing else on the page.
///
/// A `hero` inside a longer word is not a hero, so the two names are split into their parts: the
/// neighbouring strip (`top-text-links--jul-_2__628181`) carries no such part, and a row about
/// *heroiske kvinder* would not be one either.
fn is_hero(entry: &api::Entry) -> bool {
    let Some(list) = entry.list.as_ref() else {
        return false;
    };
    let slot =
        |text: &str| text.split(['/', '-', '_']).any(|part| part.eq_ignore_ascii_case("hero"));
    let declared = list
        .custom_fields
        .get("PathIdSegment")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    slot(declared) || slot(&list.path) || entry.custom_fields.contains_key("autoCycle")
}

/// Whether an item belongs on a poster shelf. DR mixes editorial entries into a list — `link` rows
/// are 16:9 category buttons with a marketing image and no runtime — and a link cropped into a 2:3
/// tile is a white smear. An item that simply lacks art still gets a tile: the placeholder draws its
/// initial, which is better than silently losing a title DR chose to show.
fn wants_tile(item: &api::Item) -> bool {
    matches!(item.kind.as_str(), "movie" | "program" | "show" | "series" | "season" | "episode")
}

/// The ids of the shelves that name a list must be fetched with `/lists?ids=…`.
/// The ids of the shelves that name a list must be fetched with `/lists?ids=…`.
///
/// Not the profile's own lists (a different endpoint answers those) and not a personal row (which
/// only `/recommendations/{id}` fills). **An id is not a number any more**: the television service
/// numbers its lists `559086`, the site's are UUIDs, and both are published by the same CMS.
pub fn pending_list_ids(shelves: &[Shelf]) -> Vec<String> {
    shelves
        .iter()
        .filter(|s| s.pending && !s.recommendation && user_list_path(&s.id).is_none())
        .map(|s| s.id.clone())
        .collect()
}

/// The ids of the shelves that must be fetched with `/recommendations/{id}` instead.
pub fn pending_recommendations(shelves: &[Shelf]) -> Vec<String> {
    shelves.iter().filter(|s| s.pending && s.recommendation).map(|s| s.id.clone()).collect()
}

/// The shelves that name one of the **profile's own** lists.
///
/// `Se videre` and `Min liste` head the front page for a viewer those lists could have content for,
/// and DR answers them from `/account/profile/<path>/list`, not from `/lists`: the entry carries an
/// id (`ContinueWatching`, `Bookmarks`) that `/lists` answers 404 for. Asking the CMS for them was
/// why the two rows a viewer most expects were the two rows they never saw.
pub fn pending_user_lists(shelves: &[Shelf]) -> Vec<String> {
    shelves
        .iter()
        .filter(|s| s.pending && user_list_path(&s.id).is_some())
        .map(|s| s.id.clone())
        .collect()
}

/// The `path` segment DR's account endpoint uses for a front-page entry id, or `None` when the id
/// is not one of the profile's own lists.
pub fn user_list_path(id: &str) -> Option<&'static str> {
    match id.to_ascii_lowercase().as_str() {
        "continuewatching" => Some("continue-watching"),
        "bookmarks" => Some("bookmarks"),
        _ => None,
    }
}

/// Fill the profile's own lists, keyed by front-page entry id, and stop calling them pending.
pub fn fill_user_lists(
    shelves: &mut [Shelf],
    items: &BTreeMap<String, Vec<api::Item>>,
    watches: &BTreeMap<String, Watch>,
) {
    for shelf in shelves.iter_mut().filter(|s| user_list_path(&s.id).is_some()) {
        let Some(rows) = items.get(&shelf.id) else {
            continue;
        };
        shelf.items =
            rows.iter().filter(|i| wants_tile(i)).map(|i| card(i, watches.get(&i.id))).collect();
        shelf.pending = false;
    }
}

/// Drop every shelf with nothing on it. A heading with no tiles under it is a promise the page
/// cannot keep — but **an unasked row is not an empty row**: a shelf still waiting for its items
/// stays, and the shelf that comes back empty from its own request is dropped because answering it
/// clears [`Shelf::pending`]. Filling one row must not delete the rows beside it.
pub fn drop_empty(shelves: &mut Vec<Shelf>) {
    shelves.retain(|s| !s.items.is_empty() || s.pending);
}

/// Whether the page already carries the profile's half-watched row.
pub fn names_continue_watching(shelves: &[Shelf]) -> bool {
    shelves.iter().any(|s| user_list_path(&s.id) == Some("continue-watching"))
}

/// **A viewer's half-watched programmes are theirs, not the page's.** DR composes the web edition
/// as an experiment: on 2026-11-30 the morning composition named a `ContinueWatching` entry and the
/// page four hours later named none — a viewer with eight unfinished programmes opened their front
/// page and found them gone. The row is not the CMS's to schedule, it is the answer to a question
/// about the person reading, so a signed-in viewer gets it whether or not today's edition names it,
/// right under the band where DR's own clients put it.
///
/// Returns whether the row was added: a viewer with nothing half-watched is not given an empty one.
pub fn insert_continue_watching(
    shelves: &mut Vec<Shelf>,
    rows: &[api::Item],
    watches: &BTreeMap<String, Watch>,
) -> bool {
    if names_continue_watching(shelves) {
        return false;
    }
    let items: Vec<Card> =
        rows.iter().filter(|i| wants_tile(i)).map(|i| card(i, watches.get(&i.id))).collect();
    if items.is_empty() {
        return false;
    }
    let after = shelves.iter().position(|s| s.hero).map_or(0, |at| at + 1);
    shelves.insert(
        after,
        Shelf {
            id: "ContinueWatching".to_string(),
            title: "Se videre".to_string(),
            items,
            pending: false,
            recommendation: false,
            hero: false,
        },
    );
    true
}

/// Fill shelf items from a `/lists` reply, matching on list id.
pub fn fill_lists(
    shelves: &mut Vec<Shelf>,
    lists: &[api::List],
    watches: &BTreeMap<String, Watch>,
) {
    for list in lists {
        let items: Vec<Card> = list
            .items
            .iter()
            .filter(|item| wants_tile(item))
            .map(|i| card(i, watches.get(&i.id)))
            .collect();
        for shelf in shelves.iter_mut().filter(|s| s.id == list.id) {
            shelf.items = items.clone();
            shelf.pending = false;
        }
    }
    drop_empty(shelves);
}

/// One row the page names and this app cannot open, paired with the television edition's row of the
/// same name.
///
/// **The web edition's algorithmic rows are answered by a service this app cannot ask.** Their ids
/// are UUIDs that only `/recommendations/{id}` on `api.drtv-platform.dr.dk` knows, and that endpoint
/// wants a **web** access token: anonymously it answers `401 Access Token Required`, and carrying
/// this app's television sign-in it answers `401 Signature validation failed` — two key sets in
/// front of one catalogue. `/lists` answers the same ids with an empty list rather than an error,
/// which is why those rows used to arrive as headings with nothing under them.
///
/// What the editions do share is DR's own vocabulary: the row the site calls *Nye programmer* is a
/// row the television page also calls *Nye programmer*, over the same catalogue. So a row that came
/// back empty is filled from its namesake — and a row with none is dropped rather than drawn empty.
pub struct Namesake {
    /// The web shelf's id, which the filled row keeps: it is the row the page made room for.
    pub shelf: String,
    /// The list to ask the television service for.
    pub id: String,
    /// That list is one of DR's computed rows, answered by `/recommendations/{id}`.
    pub recommendation: bool,
}

/// The namesake of every row that came back empty, in page order.
pub fn empty_namesakes(shelves: &[Shelf], television: &api::Page) -> Vec<Namesake> {
    let mut out: Vec<Namesake> = Vec::new();
    for shelf in shelves.iter().filter(|s| s.items.is_empty() && !s.title.is_empty()) {
        let found = television.entries.iter().find_map(|entry| {
            let list = entry.list.as_ref()?;
            let same =
                !is_hero(entry) && !list.id.is_empty() && entry.title.trim() == shelf.title.trim();
            same.then(|| Namesake {
                shelf: shelf.id.clone(),
                id: list.id.clone(),
                recommendation: is_recommendation(entry),
            })
        });
        out.extend(found);
    }
    out
}

/// Fill one shelf from a list DR serves under a different id on the other edition.
pub fn fill_namesake(
    shelves: &mut [Shelf],
    shelf_id: &str,
    list: &api::List,
    watches: &BTreeMap<String, Watch>,
) {
    let items: Vec<Card> = list
        .items
        .iter()
        .filter(|item| wants_tile(item))
        .map(|i| card(i, watches.get(&i.id)))
        .collect();
    for shelf in shelves.iter_mut().filter(|s| s.id == shelf_id) {
        shelf.items = items.clone();
        shelf.pending = false;
    }
}

/// Everything a detail page needs, from one expanded item read.
#[derive(Debug, Clone, Default)]
pub struct Detail {
    pub card: Card,
    pub seasons: Vec<Card>,
    pub episodes: Vec<Card>,
    /// The season currently selected in the season bar (its own card, when it has one).
    pub selected_season: i64,
}

pub fn detail(item: &Item, watches: &BTreeMap<String, Watch>) -> Detail {
    let mut seasons: Vec<Card> =
        item.seasons.items.iter().map(|i| card(i, watches.get(&i.id))).collect();
    seasons.sort_by_key(|c| c.season);
    let mut episodes: Vec<Card> =
        item.episodes.items.iter().map(|i| card(i, watches.get(&i.id))).collect();
    episodes.sort_by_key(|c| c.episode);
    let card = card(item, watches.get(&item.id));
    Detail { selected_season: card.season, card, seasons, episodes }
}

/// DR's own episode label carries the two numbers a tile and the detail page walk by: `"S5:E31 …"`,
/// and for a daily show `"S2026:E162 …"`. `episodeNumber` wins over the label when DR sends it — the
/// field is the item's, the label is copy DR prints for its own play button.
pub fn numbering(item: &Item) -> (i64, i64) {
    let labelled = item
        .custom_str("PlayButtonExtraDetails")
        .and_then(|l| l.strip_prefix('S'))
        .and_then(|rest| rest.split_once(":E"))
        .and_then(|(season, tail)| {
            let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
            Some((season.parse::<i64>().ok()?, digits.parse::<i64>().ok()?))
        });
    match Kind::parse(&item.kind) {
        Kind::Episode => {
            let (labelled_season, labelled_episode) = labelled.unwrap_or((0, 0));
            // The fields win over the label: they are the item's own, the label is copy DR prints
            // for its play button. A daily show's `seasonNumber` is the year (2026), which the label
            // also spells, so the two agree where both exist.
            let episode =
                if item.episode_number > 0 { item.episode_number } else { labelled_episode };
            let season = if item.season_number > 0 { item.season_number } else { labelled_season };
            (episode, season)
        }
        // **`(season, 0)`, in the season slot.** The number was being returned as the EPISODE,
        // which left `card.season` at 0 — so `kicker()` never answered "Sæson N" and a season page
        // had no season to name. The two fields are in the order the whole file assumes.
        Kind::Season => (0, item.season_number),
        _ => (0, 0),
    }
}

/// Rewrite DR's resize-CDN query so we fetch the pixels we will actually draw. The CDN resizes
/// server-side (`Width=`/`Height=`), which is cheaper than decoding a 4K JPEG for a 250-point tile.
pub fn sized(url: &str, w: u32, h: u32) -> String {
    fn replace(url: &str, key: &str, value: u32) -> String {
        match url.find(key) {
            None => url.to_string(),
            Some(pos) => {
                let digits_at = pos + key.len();
                let rest = &url[digits_at..];
                let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
                format!("{}{}{}", &url[..digits_at], value, &rest[end..])
            }
        }
    }
    if url.is_empty() {
        return String::new();
    }
    let out = replace(url, "Width=", w);
    replace(&out, "Height=", h)
}

/// The size DR declares for a piece of art, read out of its own resize query: `Width=960&Height=540`.
///
/// The pair is what the picture *is*, before any box asks for it — a still is 16:9, a poster 2:3 —
/// and every other size in this file is that pair scaled to something.
pub fn declared_size(url: &str) -> Option<(u32, u32)> {
    fn read(url: &str, key: &str) -> Option<u32> {
        let at = url.find(key)? + key.len();
        let rest = &url[at..];
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        rest[..end].parse().ok()
    }
    Some((read(url, "Width=")?, read(url, "Height=")?))
}

/// The pixels to ask DR for when a box has to *cover* its art rather than show it whole.
///
/// DR's image service resizes to **fit**, not to crop: asked for a 2880×800 canvas it answers a
/// 2880×800 file whose 16:9 photograph is letterboxed inside it, dark bars and all, so a band drawn
/// from that request had bars where the picture should reach his corners. Ask instead for the
/// picture's own aspect at the box's width — 960×540 becomes 2880×1620 — and let
/// [`drtv_ui::widgets::cover_uv`] crop the surplus where it is drawn.
///
/// A URL that declares no size falls back to 16:9, which is what every still and `tile` is.
pub fn cover_pixels(url: &str, width: u32) -> (u32, u32) {
    let (w, h) = declared_size(url).unwrap_or((16, 9));
    if w == 0 || h == 0 || width == 0 {
        return (width.max(1), width.max(1) * 9 / 16);
    }
    (width, (width as u64 * h as u64 / w as u64) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(json: &str) -> Item {
        serde_json::from_str(json).expect("fixture")
    }

    /// DR resizes to *fit* and pads the rest, so the aspect has to be the picture's own. Asking a
    /// 960×540 still for a 2880×800 band returned a 16:9 photograph with dark bars down each side,
    /// which is a backdrop that stops two thirds of the way across the window.
    #[test]
    fn artwork_is_asked_for_at_its_own_aspect_so_the_cdn_resizes_instead_of_padding() {
        let still = "https://prod95-static.dr-massive.com/api/shain/v1/dataservice/ResizeImage/$value?Format='png'&Quality=85&EntityType='Item'&EntityId='631637'&Width=960&Height=540&ImageId='82950564'";
        assert_eq!(declared_size(still), Some((960, 540)));
        assert_eq!(cover_pixels(still, 2880), (2880, 1620));

        // A poster is 2:3, and a poster behind the band is still asked for as a poster.
        let poster = "https://example/ResizeImage?Width=640&Height=960";
        assert_eq!(cover_pixels(poster, 1920), (1920, 2880));

        // No declared size: 16:9, which is what a still and a `tile` are.
        assert_eq!(cover_pixels("https://example/plain.png", 1600), (1600, 900));
        assert_eq!(declared_size("https://example/plain.png"), None);
    }

    #[test]
    fn dr_spells_a_feature_program_and_that_is_a_movie_here() {
        let i = item(r#"{"id":"1","type":"program","title":"Borgen","duration":3300}"#);
        assert_eq!(card(&i, None).kind(), Kind::Movie);
        assert!(card(&i, None).kind().playable());
    }

    #[test]
    fn an_episode_tile_uses_the_shows_poster_and_its_own_still() {
        let i = item(
            r#"{"id":"2","type":"episode","title":"Del 1","showId":"s1","seasonNumber":2,
                "episodeNumber":3,"episodeName":"Del 1",
                "images":{"poster":"https://x/p.jpg?Width=800&Height=1200",
                          "tile":"https://x/t.jpg?Width=1920&Height=1080"}}"#,
        );
        let c = card(&i, None);
        assert_eq!(c.poster, "https://x/p.jpg?Width=480&Height=720");
        assert_eq!(c.still, "https://x/t.jpg?Width=960&Height=540");
        assert_eq!((c.season, c.episode), (2, 3));
        assert_eq!(c.kicker(), "S2:E3");
        assert_eq!(c.show_id, "s1");
    }

    #[test]
    fn a_daily_shows_four_digit_season_label_parses() {
        let i = item(
            r#"{"id":"3","type":"episode","title":"Aften","seasonNumber":2026,"episodeNumber":162}"#,
        );
        assert_eq!((card(&i, None).season, card(&i, None).episode), (2026, 162));
    }

    /// A season of *Indefra med Anders Agger*, field for field: DR sends the show's title on every
    /// season and the number only in `seasonNumber`, so the row read the same name eight times and
    /// never said which was which.
    #[test]
    fn a_season_is_headed_by_the_show_because_dr_gives_it_no_name_of_its_own() {
        let s = item(
            r#"{"id":"17914","type":"season","title":"Indefra med Anders Agger",
                "seasonNumber":3,"episodeCount":10,"contextualTitle":"Season 3"}"#,
        );
        let c = card(&s, None);
        assert_eq!((c.season, c.episode), (3, 0), "the number belongs in the season slot");
        assert_eq!(c.tile_title(), "Indefra med Anders Agger");
        assert_eq!(c.subtitle(), "Sæson 3", "the number is the one line that differs");
        assert_eq!(c.kicker(), "10 afsnit");
        assert_eq!(c.title, "Indefra med Anders Agger", "the page title is still the show's");
    }

    /// **Some seasons do have a name, and DR spells it after the show's own**: *Hammerslag* is
    /// one season per year, titled *Hammerslag: 2015*. Two others repeat the show after the colon
    /// (*Braceface: Braceface*), which would read as a stutter on the tile.
    #[test]
    fn a_season_that_dr_did_name_keeps_the_name_and_drops_the_repetition() {
        let named =
            item(r#"{"id":"7482","type":"season","title":"Hammerslag: 2015","seasonNumber":2015}"#);
        let c = card(&named, None);
        assert_eq!(c.tile_title(), "Hammerslag: 2015");
        assert_eq!(c.subtitle(), "", "the name already says 2015");

        let repeated = item(
            r#"{"id":"618740","type":"season","title":"Braceface: Braceface","seasonNumber":1}"#,
        );
        assert_eq!(card(&repeated, None).tile_title(), "Braceface");

        // A show whose own name contains a colon is not a repetition, and is left alone.
        let colon = item(
            r#"{"id":"1","type":"season","title":"Sixty nine: Kronologien","seasonNumber":2}"#,
        );
        assert_eq!(card(&colon, None).tile_title(), "Sixty nine: Kronologien");
    }

    /// *Hammerslag* seasons 2017 and 2018, as DR sends them: the name states the year, and the
    /// measured span either repeats it or adds a fact the name cannot hold.
    #[test]
    fn a_year_named_season_is_not_dated_twice() {
        let one = item(
            r#"{"id":"7482","type":"season","title":"Hammerslag: 2015","seasonNumber":2015,
                "episodeCount":19,"releaseYear":2015}"#,
        );
        let c = Card { season_years: "2015".to_string(), ..card(&one, None) };
        assert_eq!((c.tile_title(), c.subtitle()), ("Hammerslag: 2015".to_string(), String::new()));
        assert_eq!(c.kicker(), "19 afsnit", "the name said 2015 already");

        let over = Card { season_years: "2017-2018".to_string(), ..c.clone() };
        assert_eq!(over.kicker(), "2017-2018 · 19 afsnit", "a span is a fact the name cannot hold");
    }

    /// A show with no season number on the wire is the one case where nothing tells two seasons
    /// apart — better a stale name and no number than an invented "Sæson 0".
    #[test]
    fn a_season_without_a_number_falls_back_to_the_title_it_was_given() {
        let s = item(r#"{"id":"9","type":"season","title":"Noget"}"#);
        let c = card(&s, None);
        assert_eq!((c.season, c.episode), (0, 0));
        assert_eq!(c.tile_title(), "Noget");
        assert_eq!(c.subtitle(), "");
        assert_eq!(c.kicker(), "");
    }

    /// The season tile's three lines, from *Indefra med Anders Agger* sæson 3 as DR sends it: the
    /// show's name, the season's number, then the year and the length.
    #[test]
    fn a_season_says_what_it_is_a_season_of_and_when_it_ran() {
        let s = item(
            r#"{"id":"17941","type":"season","title":"Indefra med Anders Agger",
                "seasonNumber":3,"episodeCount":10,"releaseYear":2015}"#,
        );
        let c = card(&s, None);
        assert_eq!(c.tile_title(), "Indefra med Anders Agger");
        assert_eq!(c.subtitle(), "Sæson 3");
        assert_eq!(c.kicker(), "2015 · 10 afsnit");
        // A season that ran over New Year says so, once the worker has measured its episodes.
        let spanned = Card { season_years: "2025-2026".to_string(), ..c.clone() };
        assert_eq!(spanned.kicker(), "2025-2026 · 10 afsnit");
    }

    /// An episode carries a complete date, and DR states it twice: as display copy in Copenhagen's
    /// calendar and as a UTC timestamp. The copy wins — the timestamp would name the day before for
    /// anything that goes out after midnight local.
    #[test]
    fn an_episode_says_when_it_came_out() {
        let e = item(
            r#"{"id":"54194","type":"episode","title":"Indefra med Anders Agger: Cancer",
                "seasonNumber":3,"episodeNumber":1,"releaseYear":2015,
                "customFields":{"ContextualTitleExtraDetails":"12. OKT 2015 | 43M",
                                "AvailableFrom":"2015-10-12T18:45:42.9600000Z"}}"#,
        );
        let c = card(&e, None);
        assert_eq!(c.released.as_deref(), Some("12. okt. 2015"));
        assert_eq!(c.kicker(), "S3:E1 · 12. okt. 2015");
        assert_eq!(c.subtitle(), "", "an episode's heading is already its own name");

        // With no display copy, the timestamp is still a date.
        let iso = item(
            r#"{"id":"2","type":"episode","seasonNumber":1,"episodeNumber":2,
                "customFields":{"AvailableFrom":"2026-11-16T05:00:00.0000000Z"}}"#,
        );
        assert_eq!(card(&iso, None).kicker(), "S1:E2 · 16. nov. 2026");
    }

    #[test]
    fn the_play_button_label_is_the_fallback_for_a_missing_episode_number() {
        let i = item(
            r#"{"id":"4","type":"episode","title":"Del 7","customFields":{"PlayButtonExtraDetails":"S5:E31 En aften"}}"#,
        );
        let c = card(&i, None);
        assert_eq!((c.season, c.episode), (5, 31));
    }

    #[test]
    fn progress_comes_from_seconds_on_the_wire_and_ms_in_the_card() {
        let i = item(r#"{"id":"5","type":"program","title":"X","duration":1000}"#);
        let w: Watch = serde_json::from_str(r#"{"position":250}"#).expect("watch");
        let c = card(&i, Some(&w));
        assert_eq!(c.resume_ms, 250_000);
        assert!((c.progress() - 0.25).abs() < f32::EPSILON);
        // A fully watched item reports no resume point; DR leaves `position` behind.
        let done: Watch =
            serde_json::from_str(r#"{"position":900,"isFullyWatched":true}"#).expect("watch");
        let c = card(&i, Some(&done));
        assert_eq!(c.resume_ms, 0);
        assert!(c.watched);
        assert!(c.progress() < f32::EPSILON);
    }

    #[test]
    fn a_short_description_is_the_fallback_blurb() {
        let i = item(r#"{"id":"6","type":"program","shortDescription":"Kort"}"#);
        assert_eq!(card(&i, None).description, "Kort");
    }

    #[test]
    fn a_show_shelf_entry_naming_a_list_is_fetched_later_and_filled_by_id() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"list","title":"Fortsæt","list":{"id":"111"}},
                 {"type":"list","title":"Populært","list":{"id":"222","items":[{"id":"9","type":"program","title":"Y"}]}}
               ]}"#,
        )
        .expect("page");
        let mut shelves = shelves(&page, &BTreeMap::new());
        assert_eq!(pending_list_ids(&shelves), vec!["111".to_string()]);
        let lists: Vec<api::List> = serde_json::from_str(
            r#"[{"id":"111","items":[{"id":"7","type":"program","title":"Z"}]}]"#,
        )
        .expect("lists");
        fill_lists(&mut shelves, &lists, &BTreeMap::new());
        let fetched = shelves.iter().find(|s| s.id == "111").expect("shelf");
        assert_eq!(fetched.items.len(), 1);
        assert_eq!(fetched.items[0].title, "Z");
        assert!(pending_list_ids(&shelves).is_empty());
    }

    /// **A shelf DR inlined halfway is still a shelf to fetch.** `Populære dokumentarer` holds 134
    /// titles and arrives with the first twenty-four; the row scrolls sideways, so the other 110
    /// were simply never reachable. The list's declared `size` is what tells "twelve items" from
    /// "the first twelve of a hundred and thirty-four".
    #[test]
    fn a_list_the_page_only_gave_part_of_is_asked_for_whole() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"list","title":"Populære dokumentarer",
                  "list":{"id":"273805","size":134,"items":[{"id":"1","type":"program","title":"A"}]}},
                 {"type":"list","title":"Hand-picked",
                  "list":{"id":"222","size":1,"items":[{"id":"9","type":"program","title":"Y"}]}}
               ]}"#,
        )
        .expect("page");
        let shelves = shelves(&page, &BTreeMap::new());
        assert_eq!(
            pending_list_ids(&shelves),
            vec!["273805".to_string()],
            "only the list that came up short is fetched again"
        );
        assert!(!shelves[1].pending, "a complete inline list is already whole");
    }

    #[test]
    fn the_profiles_own_lists_are_asked_for_by_their_own_names() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"user","title":"Se videre","list":{"id":"ContinueWatching"}},
                 {"type":"user","title":"Min liste","list":{"id":"Bookmarks"}},
                 {"type":"list","title":"Nye programmer","list":{"id":"559086"}}
               ]}"#,
        )
        .expect("page");
        let shelves = shelves(&page, &BTreeMap::new());
        // A `user` entry is not a CMS list: `/lists?ids=ContinueWatching` answers 404.
        assert_eq!(pending_list_ids(&shelves), vec!["559086".to_string()]);
        assert_eq!(
            pending_user_lists(&shelves),
            vec!["ContinueWatching".to_string(), "Bookmarks".to_string()]
        );
        assert_eq!(user_list_path("ContinueWatching"), Some("continue-watching"));
        assert_eq!(user_list_path("bookmarks"), Some("bookmarks"));
        assert_eq!(user_list_path("559086"), None);
    }

    /// **The one front-page row `/lists` could never fill.** *Mest sete lige nu* is a
    /// `RecommendationEntry` on the television page and a `ListEntry` carrying a `UsecaseId` on the
    /// web page; `/lists` answers both with `size: 0` and no items, which is how the row came to be
    /// dropped as empty. `/recommendations/{id}` is the address that has it.
    #[test]
    fn a_personal_row_is_asked_for_recommendations_and_never_for_a_list() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"RecommendationEntry","title":"Mest sete lige nu",
                  "list":{"id":"486316","size":12,"items":[]}},
                 {"type":"list","title":"Jul",
                  "list":{"id":"0ade9d81","size":9,
                          "customFields":{"UsecaseId":"DRTV/production/FL_7/Forside/Mest_sete"}}},
                 {"type":"list","title":"Fortsæt","list":{"id":"559086"}}
               ]}"#,
        )
        .expect("page");
        let mut shelves = shelves(&page, &BTreeMap::new());
        assert_eq!(
            pending_recommendations(&shelves),
            vec!["486316".to_string(), "0ade9d81".to_string()],
            "both spellings of a personal row go to the same endpoint"
        );
        assert_eq!(
            pending_list_ids(&shelves),
            vec!["559086".to_string()],
            "an editorial list is still a list"
        );

        let answered: Vec<api::List> = serde_json::from_str(
            r#"[{"id":"486316","size":2,"items":[
                  {"id":"7132","type":"show","title":"Kontant"},
                  {"id":"631342","type":"program","title":"Far til fire i byen"}]}]"#,
        )
        .expect("recommendations");
        fill_lists(&mut shelves, &answered, &BTreeMap::new());
        let row = shelves.iter().find(|s| s.id == "486316").expect("Mest sete lige nu");
        assert_eq!(row.items.len(), 2);
        assert_eq!(row.items[0].title, "Kontant");
        assert!(!row.pending, "answered once, never asked again");
        assert_eq!(pending_recommendations(&shelves), vec!["0ade9d81".to_string()]);
    }

    #[test]
    fn a_filled_se_videre_keeps_its_place_and_an_empty_min_liste_disappears() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"user","title":"Se videre","list":{"id":"ContinueWatching"}},
                 {"type":"user","title":"Min liste","list":{"id":"Bookmarks"}},
                 {"type":"list","title":"Nye programmer","list":{"id":"559086","items":[{"id":"1","type":"program","title":"A"}]}}
               ]}"#,
        )
        .expect("page");
        let mut shelves = shelves(&page, &BTreeMap::new());
        let watched: Vec<api::Item> = serde_json::from_str(
            r#"[{"id":"42","type":"episode","title":"Slægten skal føres videre"}]"#,
        )
        .expect("items");
        let owned = BTreeMap::from([
            ("ContinueWatching".to_string(), watched),
            ("Bookmarks".to_string(), Vec::new()),
        ]);
        fill_user_lists(&mut shelves, &owned, &BTreeMap::new());
        drop_empty(&mut shelves);
        let titles: Vec<&str> = shelves.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, vec!["Se videre", "Nye programmer"], "DR's order, minus the empty list");
        assert_eq!(shelves[0].items[0].title, "Slægten skal føres videre");
        assert!(pending_user_lists(&shelves).is_empty(), "asked once, never again");
    }

    #[test]
    fn an_empty_list_is_dropped_rather_than_drawn_as_a_heading() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[{"type":"list","title":"Tom","list":{"id":"333"}}]}"#,
        )
        .expect("page");
        let mut shelves = shelves(&page, &BTreeMap::new());
        // Asked, and answered with nothing — `Min liste` before the first bookmark.
        let answered: Vec<api::List> =
            serde_json::from_str(r#"[{"id":"333","size":0,"items":[]}]"#).expect("lists");
        fill_lists(&mut shelves, &answered, &BTreeMap::new());
        assert!(shelves.is_empty(), "an answered, empty row is not a heading");
    }

    /// **Filling one row must not delete the rows beside it.** `fill_lists` ends by dropping empties,
    /// and a row that has not been asked yet is empty in exactly the same way as one that answered
    /// nothing — so the whole page used to collapse to whichever single row was fetched first.
    #[test]
    fn a_row_waiting_for_its_items_survives_its_neighbours_being_filled() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"list","title":"A","list":{"id":"111"}},
                 {"type":"list","title":"B","list":{"id":"222"}}
               ]}"#,
        )
        .expect("page");
        let mut shelves = shelves(&page, &BTreeMap::new());
        let first: Vec<api::List> = serde_json::from_str(
            r#"[{"id":"111","size":1,"items":[{"id":"7","type":"program","title":"Z"}]}]"#,
        )
        .expect("lists");
        fill_lists(&mut shelves, &first, &BTreeMap::new());
        let titles: Vec<&str> = shelves.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, vec!["A", "B"], "B was not asked, so B is not empty");
    }

    /// DR's first entry is the band at the top of its page, not a row of posters. Read as a row it
    /// invented a shelf DR does not have and pushed *Nye programmer* down by one.
    #[test]
    fn the_untitled_hero_is_the_one_entry_that_is_not_a_shelf() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"ListEntry","title":"",
                  "list":{"id":"148046","size":2,"customFields":
                          {"PathIdSegment":"drtv-hero-monday-0600_148046"},
                          "items":[{"id":"623436","type":"season","title":"SoMe-krigerne"},
                                   {"id":"627912","type":"season","title":"Med på legen"}]}},
                 {"type":"ListEntry","title":"",
                  "list":{"id":"628181","size":1,"customFields":
                          {"PathIdSegment":"top-text-links--jul-_2__628181"},
                          "items":[{"id":"463050","type":"link","title":"TVA Live"}]}},
                 {"type":"ListEntry","title":"Fortsæt","list":{"id":"559086"}}
               ]}"#,
        )
        .expect("page");
        let shelves = shelves(&page, &BTreeMap::new());
        let hero = shelves.first().expect("the hero entry survives");
        assert!(hero.hero, "a titleless entry whose segment says hero is the hero");
        assert_eq!(hero.items.len(), 2, "and it keeps the titles it will rotate through");
        assert_eq!(
            shelves.iter().filter(|s| s.hero).count(),
            1,
            "the strip of category links is untitled by the same segment field and is not a hero"
        );
        assert!(!shelves.iter().any(|s| s.id == "628181"), "a row of links is a button strip");
        assert_eq!(shelves[1].title, "Fortsæt", "Nye programmer is now the first shelf");
        assert!(!shelves[1].hero);
    }

    /// The site states the same hero under a UUID list id and titles the entry after its CMS
    /// template (`header : DRH6 : entry-0`). Neither the id's shape nor the title decides anything:
    /// the slot's `PathIdSegment` does, and it reads the same on both editions of the page.
    #[test]
    fn the_sites_hero_is_a_hero_under_its_template_title() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"ListEntry","title":"header : DRH6 : entry-0",
                  "list":{"id":"4b82d861-a541-87be-b1db-7e7635b09ae6","size":12,
                          "customFields":{"PathIdSegment":"drtv-hero-monday-0600_148046"},
                          "items":[{"id":"633648","type":"program","title":"8 stadier"}]}},
                 {"type":"ListEntry","title":"Fortsæt",
                  "list":{"id":"cda0b411-469a-874e-ab43-940dbca01597","size":41}}
               ]}"#,
        )
        .expect("page");
        let shelves = shelves(&page, &BTreeMap::new());
        assert!(shelves[0].hero, "the CMS template name for the slot is not a heading");
        // A UUID list id is a list like any other, and it has to be asked for by that id — the
        // band included, because the site's own page names its twelve slides and inlines none.
        assert_eq!(
            pending_list_ids(&shelves),
            vec![
                "4b82d861-a541-87be-b1db-7e7635b09ae6".to_string(),
                "cda0b411-469a-874e-ab43-940dbca01597".to_string()
            ]
        );
    }

    /// **A row that cannot be opened is not left as a heading.** The web edition's algorithmic rows
    /// answer `/lists` with an empty list and want a web sign-in this app does not have, so the row
    /// is taken from the television edition's row of the same name — and a row with no namesake is
    /// reported as having none, never filled with a row that happens to be nearby.
    #[test]
    fn an_empty_row_is_paired_with_the_same_named_row_of_the_other_edition() {
        let web: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"ListEntry","title":"Nye programmer",
                  "list":{"id":"c8da509b-e35a-8a6d-a39a-ec55824b9c03","size":0,
                          "customFields":{"UsecaseId":"DRTV/production/FL_7/Forside/NP-A"}}},
                 {"type":"ListEntry","title":"Fordi du så:",
                  "list":{"id":"5bb11e58-4837-8e65-8c8d-a7a6d04eaa7e","size":0,
                          "customFields":{"UsecaseId":"DRTV/production/FL_7/Forside/UC_35"}}}
               ]}"#,
        )
        .expect("web page");
        let television: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"ListEntry","title":"Nye programmer","list":{"id":"559086"}},
                 {"type":"ListEntry","title":"Nyheder","list":{"id":"247542"}}
               ]}"#,
        )
        .expect("television page");
        let mut shelves = shelves(&web, &BTreeMap::new());
        let namesakes = empty_namesakes(&shelves, &television);
        assert_eq!(namesakes.len(), 1, "only the row the other edition also has");
        assert_eq!(namesakes[0].shelf, "c8da509b-e35a-8a6d-a39a-ec55824b9c03");
        assert_eq!(namesakes[0].id, "559086");
        assert!(!namesakes[0].recommendation, "the television row is an editorial list");

        let list: api::List = serde_json::from_str(
            r#"{"id":"559086","items":[{"id":"7","type":"program","title":"Z"}]}"#,
        )
        .expect("list");
        fill_namesake(&mut shelves, &namesakes[0].shelf, &list, &BTreeMap::new());
        let filled = shelves.iter().find(|s| s.id == namesakes[0].shelf).expect("shelf");
        assert_eq!(filled.items.len(), 1);
        assert_eq!(filled.title, "Nye programmer", "the row keeps the page's own heading");
        assert!(!filled.pending);
    }

    /// **The hero's marker moves.** On 2026-12-01 the site stopped setting `PathIdSegment` on the
    /// band's list and shipped only `customFields.autoCycle` and a `/liste/hero-tirsdag-xns2t` path,
    /// so the band was read as a shelf and the page opened on a heading called
    /// `header : DRH6 : entry-0`. Every place DR has ever stated the role counts; a `hero` inside a
    /// longer word does not.
    #[test]
    fn the_band_is_found_by_any_of_the_marks_dr_has_used_for_it() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"ListEntry","title":"header : DRH6 : entry-0","template":"DRH6",
                  "customFields":{"autoCycle":8},
                  "list":{"id":"717a43de-c95f-4034-9068-349af28f2142","title":"Hero Tirsdag",
                          "path":"/liste/hero-tirsdag-xns2t","size":12,"customFields":{}}},
                 {"type":"ListEntry","title":"Heroiske kvinder",
                  "list":{"id":"111","path":"/liste/heroiske-kvinder","size":4,
                          "customFields":{"PathIdSegment":"heroiske-kvinder_111"}}},
                 {"type":"ListEntry","title":"",
                  "list":{"id":"628181","path":"/liste/top-text-links-jul-2","size":3,
                          "customFields":{"PathIdSegment":"top-text-links--jul-_2__628181"}}}
               ]}"#,
        )
        .expect("page");
        let shelves = shelves(&page, &BTreeMap::new());
        assert!(shelves[0].hero, "the site's band: a cycling entry with a hero path");
        assert!(!shelves[1].hero, "a row about heroic women is not the band");
        assert!(!shelves[2].hero, "the link strip is a strip");
    }

    /// **A row the edition left out is not a row the viewer lost.** The web composition named
    /// `ContinueWatching` in the morning and did not name it four hours later, and eight unfinished
    /// programmes silently vanished from the front page. The row goes under the band when the page
    /// forgets it — once — and a viewer with nothing half-watched is given no empty heading.
    #[test]
    fn the_viewers_own_row_goes_under_the_band_when_the_edition_forgot_it() {
        let page: api::Page = serde_json::from_str(
            r#"{"entries":[
                 {"type":"ListEntry","title":"header : DRH6 : entry-0",
                  "list":{"id":"hero-1",
                          "customFields":{"PathIdSegment":"drtv-hero-monday-0600_hero-1"},
                          "items":[{"id":"633648","type":"program","title":"8 stadier"}]}},
                 {"type":"ListEntry","title":"Nye programmer",
                  "list":{"id":"np","items":[{"id":"1","type":"program","title":"A"}]}}
               ]}"#,
        )
        .expect("page");
        let rows: Vec<api::Item> = serde_json::from_str(
            r#"[{"id":"7","type":"episode","title":"Z"},
                {"id":"8","type":"genre","title":"not a tile"}]"#,
        )
        .expect("rows");
        let mut page_shelves = shelves(&page, &BTreeMap::new());
        assert!(!names_continue_watching(&page_shelves));
        assert!(insert_continue_watching(&mut page_shelves, &rows, &BTreeMap::new()));
        assert_eq!(page_shelves[1].title, "Se videre", "under the band, not at the bottom");
        assert_eq!(page_shelves[1].items.len(), 1, "only what can be a tile");
        assert!(!page_shelves[1].pending);
        assert!(
            !insert_continue_watching(&mut page_shelves, &rows, &BTreeMap::new()),
            "the row is inserted once, not once per load"
        );

        let mut empty = shelves(&page, &BTreeMap::new());
        assert!(!insert_continue_watching(&mut empty, &[], &BTreeMap::new()));
        assert_eq!(empty.len(), 2, "nothing half-watched, no heading");
    }

    #[test]
    fn sized_leaves_a_url_without_size_parameters_alone() {
        assert_eq!(sized("https://x/a.jpg", 100, 200), "https://x/a.jpg");
        assert_eq!(sized("", 100, 200), "");
        assert_eq!(
            sized("https://x/a.jpg?Width=10&Height=20&crop=1", 100, 200),
            "https://x/a.jpg?Width=100&Height=200&crop=1"
        );
    }
}
