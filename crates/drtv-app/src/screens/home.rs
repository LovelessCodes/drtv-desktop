//! The front page: DR's own shelves, in DR's own order, six posters across.

use drtv_api::card::{Card, Kind, Shelf};
use egui::{RichText, Ui};

use crate::app::{DrtvApp, Load, Route};
use crate::screens::{hero_pixels, poster_pixels, tile_width, wide_pixels};
use drtv_ui::{hero_lab, theme, widgets};

impl DrtvApp {
    pub(crate) fn home_ui(&mut self, ui: &mut Ui) {
        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(28, 18)).show(ui, |ui| match &self
            .home
        {
            Load::Loading => widgets::loading(ui, "Henter forsiden …"),
            Load::Failed(why) => {
                let why = why.clone();
                widgets::empty(ui, "Forsiden kunne ikke hentes", &why);
                if widgets::ghost_button(ui, "Prøv igen", None).clicked() {
                    self.load(Route::Home);
                }
            }
            Load::Ready(shelves) => {
                let tile = tile_width(ui.available_width());
                let mut opened: Option<Card> = None;
                let mut play: Option<Card> = None;

                // **The hero's clock lives here**, not in the widget: the band cannot know that the
                // viewer left the page, and a rotation that kept going behind another screen would
                // greet them on return with a different slide than the one they left.
                let now = ui.input(|i| i.time);
                let slides = hero_slides(shelves);
                let since = match self.hero_since {
                    Some(since) => since,
                    None => {
                        self.hero_since = Some(now);
                        now
                    }
                };
                // PROTOTYPE: with the picker on, a short dwell and a long fade make the easing easy
                // to photograph. Without it these are the constants.
                let lab = |name: &str, fallback: f64| {
                    self.hero_lab
                        .and_then(|_| std::env::var(name).ok())
                        .and_then(|value| value.parse::<f64>().ok())
                        .unwrap_or(fallback)
                };
                let dwell = lab("DRTV_HERO_LAB_DWELL", HERO_DWELL);
                if slides > 1 && now - since >= dwell {
                    self.hero_prev = Some(self.hero_index % slides);
                    self.hero_index = (self.hero_index + 1) % slides;
                    self.hero_since = Some(now);
                    self.hero_switch = Some(now);
                }
                // How far through the crossfade the page is, 0–1. `None` means no fade has happened
                // since the page opened, so the first slide is simply there.
                let fade = lab("DRTV_HERO_LAB_FADE", HERO_FADE);
                let transition = match self.hero_switch {
                    Some(at) => ((now - at) / fade).clamp(0.0, 1.0) as f32,
                    None => 1.0,
                };
                if transition >= 1.0 {
                    self.hero_switch = None;
                    self.hero_prev = None;
                }
                let since = self.hero_since.unwrap_or(now);
                let progress = ((now - since) / HERO_DWELL).clamp(0.0, 1.0) as f32;

                let mut page =
                    egui::ScrollArea::vertical().id_salt("home").auto_shrink([false, false]);
                // `DRTV_SCROLL` positions the page once, for a capture that has no way to scroll.
                if let Some(offset) = self.home_scroll.take() {
                    page = page.vertical_scroll_offset(offset);
                }
                page.show(ui, |ui| {
                    ui.add_space(4.0);
                    // DR's first entry is its hero band, not a shelf; the rows below it are the
                    // page's real order, so *Nye programmer* comes first as DR intends.
                    // PROTOTYPE: `DRTV_HERO_LAB` swaps the band for the picker described in
                    // `drtv_ui::hero_lab`; with the variable unset this is the band, as shipped.
                    let look = self.hero_lab.unwrap_or(hero_lab::Variant::Stage);
                    if let Some(shelf) = shelves.iter().find(|s| s.hero && !s.items.is_empty()) {
                        match look {
                            hero_lab::Variant::Row => {
                                let (w, h) = wide_pixels(360.0);
                                let lookup = self.images.lookup(&self.workers, w, h);
                                hero_lab::row(ui, &shelf.items, &lookup, &mut |card| {
                                    opened = Some(card.clone());
                                });
                            }
                            hero_lab::Variant::Off => {}
                            _ => {
                                let slide = self.hero_index % shelf.items.len();
                                let card = &shelf.items[slide];
                                let (w, h) = hero_pixels();
                                let lookup = self.images.lookup(&self.workers, w, h);
                                let (tw, th) = wide_pixels(132.0);
                                let thumb_lookup = self.images.lookup(&self.workers, tw, th);
                                // The slide after this one is asked for now, at the band's own size:
                                // nine seconds is plenty of time to arrive, and a band that came
                                // up as a placeholder would undo the point of the fade.
                                let next = (slide + 1) % shelf.items.len();
                                let _ = lookup(&hero_art(&shelf.items[next]));
                                let art = hero_art(card);
                                let slides = shelf.items.len();
                                let action = match look {
                                    hero_lab::Variant::Stage => hero_lab::stage(
                                        ui,
                                        &shelf.items,
                                        slide,
                                        self.hero_prev,
                                        &|c: &Card| hero_art(c),
                                        &lookup,
                                        &thumb_lookup,
                                        can_play(card),
                                        progress,
                                        transition,
                                    ),
                                    hero_lab::Variant::Thin => hero_lab::thin(
                                        ui,
                                        card,
                                        &art,
                                        &lookup,
                                        slide,
                                        slides,
                                        can_play(card),
                                        progress,
                                    ),
                                    hero_lab::Variant::Card => hero_lab::card(
                                        ui,
                                        card,
                                        &art,
                                        &lookup,
                                        slide,
                                        slides,
                                        can_play(card),
                                    ),
                                    _ => widgets::hero(
                                        ui,
                                        card,
                                        &art,
                                        &lookup,
                                        slide,
                                        slides,
                                        can_play(card),
                                        progress,
                                    ),
                                };
                                match action {
                                    widgets::HeroAction::None => {}
                                    widgets::HeroAction::Open => opened = Some(card.clone()),
                                    widgets::HeroAction::Play => play = Some(card.clone()),
                                    widgets::HeroAction::Slide(index) => {
                                        self.hero_prev = Some(slide);
                                        self.hero_index = index;
                                        self.hero_since = Some(now);
                                        self.hero_switch = Some(now);
                                    }
                                }
                                ui.add_space(22.0);
                            }
                        }
                    }
                    // Built inside the scroll area so the borrow of the cache ends with the
                    // frame's painting, before the click below is allowed to change the route.
                    let (w, h) = poster_pixels(tile);
                    let lookup = self.images.lookup(&self.workers, w, h);
                    for shelf in shelves.iter().filter(|shelf| !shelf.hero) {
                        // A heading with nothing under it is a promise the page cannot keep. The
                        // worker drops those before the page is drawn, so this is only here so a
                        // row that slips through is never painted as an empty shelf.
                        if shelf.items.is_empty() {
                            continue;
                        }
                        widgets::shelf(ui, shelf, &lookup, tile, &mut |card| {
                            opened = Some(card.clone());
                        });
                    }
                    ui.add_space(24.0);
                    ui.label(
                        RichText::new("Uofficiel klient. Data og video leveres af DR.")
                            .font(theme::regular(11.5))
                            .color(theme::TEXT_FAINT),
                    );
                    ui.add_space(12.0);
                });
                if let Some(card) = play {
                    self.play(card);
                }
                if let Some(card) = opened {
                    self.open_card(card);
                }
                // The hairline under the band is a clock, so the frame has to come round without an
                // event. Two hundred milliseconds is enough for a two-point line to move smoothly.
                if slides > 1 {
                    if transition < 1.0 {
                        ui.ctx().request_repaint();
                    } else {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                    }
                }
            }
        });
        if let Some(mut variant) = self.hero_lab {
            hero_lab::switcher(ui.ctx(), &mut variant);
            self.hero_lab = Some(variant);
        }
    }

    /// A click on any tile: the detail page, always — even for an episode. The player opens from the
    /// page, where the resume point and the description are visible together.
    pub(crate) fn open_card(&mut self, card: Card) {
        self.navigate(Route::Detail(card.id));
    }
}

/// How long one slide of DR's hero band holds before the page moves on. Long enough to read a
/// two-line description and a title. DR rotates its own band on the television and gives no interval.
const HERO_DWELL: f64 = 9.0;

/// How long one slide takes to replace another: a crossfade with a small push, eased out. Short
/// enough that the two photographs are never on screen together for long — a slow dissolve between
/// two stills reads as a washed-out picture rather than as movement.
const HERO_FADE: f64 = 0.45;

fn hero_slides(shelves: &[Shelf]) -> usize {
    shelves.iter().find(|s| s.hero).map(|s| s.items.len()).unwrap_or(0)
}

/// The band is drawn wider than 16:9 and its art is 16:9, so this asks for one image at the size the
/// widest window needs and lets `cover_uv` crop it; a title with only a poster is cropped from that.
///
/// **Asked for at DR's own size, not at the band's.** The tile DR ships is 1920×1080; the band is
/// 1380 points across, so on a retina screen it draws 2768 pixels wide — and a 1600-pixel request
/// stretched over that was the whole of "the hero looks washed out". Letting the display scale *down*
/// from the native file keeps the grain of a film still instead of smearing it.
fn hero_art(card: &Card) -> String {
    let source = if card.still.is_empty() { &card.poster } else { &card.still };
    let (w, h) = drtv_api::card::cover_pixels(source, 1920);
    drtv_api::card::sized(source, w, h)
}

/// Whether a slide can start from the band. A season has no file of its own — its episodes do — so the
/// band offers those the page, which is the same rule the detail page follows for a show.
fn can_play(card: &Card) -> bool {
    matches!(card.kind(), Kind::Episode | Kind::Movie)
}
