//! **PROTOTYPE — the hero, five ways, so a person can pick one and it can be deleted.**
//!
//! The question: DR's hero is a band that shows one title of ten, and the band is the first thing the
//! page says. Is that the right first thing? Enabled with `DRTV_HERO_LAB=1`; the switch bar at the
//! bottom flips between the five, by click, by `1`–`5`, or by `←`/`→`. When a variant wins, the other
//! four and this file go.

use drtv_api::card::Card;
use egui::{Align2, Id, IdSalt, Key, Rect, RichText, Sense, Ui, Vec2};

use crate::theme;
use crate::widgets::{self, HeroAction, Look, Lookup};

/// The five ways to open the front page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Variant {
    /// DR's band, as the app draws it.
    Band,
    /// The same band with the copy dropped: art, title, buttons.
    Thin,
    /// The hero's titles as 16:9 cards, three and a bit across.
    Row,
    /// One 16:9 card beside its own copy, on the page's background instead of inside the art.
    Card,
    /// No hero at all: the page opens on its first shelf.
    Off,
}

pub const ALL: [Variant; 5] =
    [Variant::Band, Variant::Thin, Variant::Row, Variant::Card, Variant::Off];

impl Variant {
    pub fn label(self) -> &'static str {
        match self {
            Variant::Band => "Bånd",
            Variant::Thin => "Smal strimmel",
            Variant::Row => "Bred række",
            Variant::Card => "Kort ved siden af teksten",
            Variant::Off => "Intet bånd",
        }
    }

    /// `DRTV_HERO_LAB=1`–`5`, or anything else for the first.
    pub fn from_number(value: &str) -> Variant {
        match value.trim().parse::<usize>() {
            Ok(n) if (1..=ALL.len()).contains(&n) => Variant::at(n - 1),
            _ => Variant::Band,
        }
    }

    fn index(self) -> usize {
        ALL.iter().position(|v| *v == self).unwrap_or(0)
    }

    fn at(index: usize) -> Variant {
        ALL[index % ALL.len()]
    }

    fn next(self) -> Variant {
        Variant::at(self.index() + 1)
    }

    fn prev(self) -> Variant {
        Variant::at(self.index() + ALL.len() - 1)
    }
}

/// The band with the copy dropped — same widget, a smaller look.
#[allow(clippy::too_many_arguments)]
pub fn thin(
    ui: &mut Ui,
    card: &Card,
    art: &str,
    images: &Lookup<'_>,
    slide: usize,
    slides: usize,
    can_play: bool,
    progress: f32,
) -> HeroAction {
    widgets::hero_look(ui, card, art, images, slide, slides, can_play, progress, Look::Thin)
}

/// The hero's titles as a row of 16:9 cards, which is the variant that shows the list rather than one
/// of it.
pub fn row(ui: &mut Ui, items: &[Card], images: &Lookup<'_>, on_open: &mut dyn FnMut(&Card)) {
    let width = ui.available_width();
    let card = ((width - 40.0) / 3.25).clamp(220.0, 420.0);
    let id = Id::unique(IdSalt::new("hero-lab-row"));
    ui.add_space(8.0);
    let clicked = widgets::row_of(ui, id, items.len(), card * 9.0 / 16.0, &mut |ui, index| {
        widgets::wide(ui, &items[index], images, card).clicked()
    });
    if let Some(index) = clicked {
        on_open(&items[index]);
    }
    ui.add_space(14.0);
}

/// One 16:9 card on the left, its copy beside it on the page's own background — no gradient, no
/// overlay, so the art is seen whole.
pub fn card(
    ui: &mut Ui,
    card: &Card,
    art: &str,
    images: &Lookup<'_>,
    slide: usize,
    slides: usize,
    can_play: bool,
) -> HeroAction {
    let width = ui.available_width();
    let art_width = (width * 0.44).clamp(280.0, 620.0);
    let art_height = art_width * 9.0 / 16.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, art_height), Sense::click());
    let painter = ui.painter().clone();

    let art_rect = Rect::from_min_size(rect.min, Vec2::new(art_width, art_height));
    match images(art) {
        Some(texture) => {
            let uv = widgets::cover_uv(texture.size_vec2(), art_rect.size());
            painter.image(texture.id(), art_rect, uv, egui::Color32::WHITE);
        }
        None => {
            painter.rect_filled(art_rect, theme::RADIUS, theme::SURFACE);
        }
    }

    let text_left = art_rect.right() + 28.0;
    let text_width = (rect.right() - text_left).max(200.0);
    let buttons_top = rect.bottom() - 36.0;

    let kicker = card.kicker();
    let kicker = (!kicker.is_empty())
        .then(|| painter.layout_no_wrap(kicker, theme::regular(12.0), theme::TEXT_DIM));
    let title = painter.layout(card.title.clone(), theme::semibold(26.0), theme::TEXT, text_width);
    let title_height = title.size().y;
    // Measured up from the buttons so a two-line title does not push them off the card.
    let description = (!card.description.is_empty()).then(|| {
        painter.layout(card.description.clone(), theme::regular(13.0), theme::TEXT_DIM, text_width)
    });
    let mut bottom = buttons_top - 14.0;
    if let Some(galley) = &description {
        let line = galley.rows.first().map(|row| row.rect().height()).unwrap_or(18.0);
        let show = (line * 3.0).min(galley.size().y);
        painter
            .with_clip_rect(Rect::from_min_size(
                egui::pos2(text_left, bottom - show),
                Vec2::new(text_width, show + 2.0),
            ))
            .galley(egui::pos2(text_left, bottom - show), galley.clone(), theme::TEXT_DIM);
        bottom -= show + 12.0;
    }
    painter.galley(egui::pos2(text_left, bottom - title_height), title, theme::TEXT);
    if let Some(galley) = kicker {
        painter.galley(
            egui::pos2(text_left, bottom - title_height - galley.size().y - 8.0),
            galley,
            theme::TEXT_DIM,
        );
    }

    let mut action = HeroAction::None;
    let buttons =
        Rect::from_min_size(egui::pos2(text_left, buttons_top), Vec2::new(text_width, 36.0));
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(buttons)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if can_play && widgets::primary_button(ui, "Afspil", Some(crate::Icon::Play)).clicked()
            {
                action = HeroAction::Play;
            }
            if widgets::ghost_button(ui, "Se mere", None).clicked() {
                action = HeroAction::Open;
            }
            if slides > 1 {
                ui.add_space(10.0);
                let label = format!("{} / {}", slide + 1, slides);
                ui.label(RichText::new(label).font(theme::regular(12.0)).color(theme::TEXT_FAINT));
            }
        },
    );

    if matches!(action, HeroAction::None) && response.clicked() {
        action = HeroAction::Open;
    }
    action
}

/// The switch bar. Bottom centre, over everything, only while the prototype is on.
pub fn switcher(ctx: &egui::Context, variant: &mut Variant) {
    let keys: [(Key, Option<Variant>); 7] = [
        (Key::Num1, Some(Variant::Band)),
        (Key::Num2, Some(Variant::Thin)),
        (Key::Num3, Some(Variant::Row)),
        (Key::Num4, Some(Variant::Card)),
        (Key::Num5, Some(Variant::Off)),
        (Key::ArrowRight, None),
        (Key::ArrowLeft, None),
    ];
    for (key, target) in keys {
        if !ctx.input(|i| i.key_pressed(key)) {
            continue;
        }
        *variant = match target {
            Some(variant) => variant,
            None if key == Key::ArrowRight => variant.next(),
            None => variant.prev(),
        };
    }

    egui::Area::new(Id::unique(IdSalt::new("hero-lab-bar")))
        .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -14.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme::SURFACE_HI)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(theme::RADIUS)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if widgets::ghost_button(ui, "‹", None).clicked() {
                            *variant = variant.prev();
                        }
                        ui.label(
                            RichText::new(format!(
                                "{} / {}   {}",
                                variant.index() + 1,
                                ALL.len(),
                                variant.label()
                            ))
                            .font(theme::semibold(13.0))
                            .color(theme::TEXT),
                        );
                        if widgets::ghost_button(ui, "›", None).clicked() {
                            *variant = variant.next();
                        }
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("1–5 eller ← →")
                                .font(theme::regular(11.5))
                                .color(theme::TEXT_FAINT),
                        );
                    });
                });
        });
}
