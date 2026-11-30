//! **The hero, six ways.** `Stage` is what the front page draws: the band at its own 16:9, its slides
//! laid along the bottom as cards, one slide replacing another with an eased crossfade and a small
//! push forward.
//!
//! The other five are the comparison the picker was built for, kept until the choice has settled:
//! `DRTV_HERO_LAB=1` draws a bar at the bottom that flips between them, by click, by `1`–`6`, or by
//! `←`/`→`. Without the variable the bar is absent and `Stage` is drawn.

use drtv_api::card::Card;
use egui::{Align2, Id, IdSalt, Key, Rect, RichText, Sense, Ui, Vec2};

use crate::theme;
use crate::widgets::{self, HeroAction, Look, Lookup};

/// The five ways to open the front page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Variant {
    /// The band at 16:9 with its slides laid along the bottom, switching with a crossfade.
    Stage,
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

pub const ALL: [Variant; 6] =
    [Variant::Stage, Variant::Band, Variant::Thin, Variant::Row, Variant::Card, Variant::Off];

impl Variant {
    pub fn label(self) -> &'static str {
        match self {
            Variant::Stage => "Bånd i 16:9 med kort",
            Variant::Band => "Bånd",
            Variant::Thin => "Smal strimmel",
            Variant::Row => "Bred række",
            Variant::Card => "Kort ved siden af teksten",
            Variant::Off => "Intet bånd",
        }
    }

    /// `DRTV_HERO_LAB=1`–`6`, or anything else for the first.
    pub fn from_number(value: &str) -> Variant {
        match value.trim().parse::<usize>() {
            Ok(n) if (1..=ALL.len()).contains(&n) => Variant::at(n - 1),
            _ => Variant::Stage,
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
            widgets::rounded_image(
                &painter,
                art_rect,
                texture.id(),
                uv,
                theme::RADIUS,
                egui::Color32::WHITE,
            );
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
    let keys: [(Key, Option<Variant>); 8] = [
        (Key::Num1, Some(Variant::Stage)),
        (Key::Num2, Some(Variant::Band)),
        (Key::Num3, Some(Variant::Thin)),
        (Key::Num4, Some(Variant::Row)),
        (Key::Num5, Some(Variant::Card)),
        (Key::Num6, Some(Variant::Off)),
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
                            RichText::new("1–6 eller ← →")
                                .font(theme::regular(11.5))
                                .color(theme::TEXT_FAINT),
                        );
                    });
                });
        });
}

/// A hero at its own aspect ratio, with the band's slides laid along the bottom as cards: the one on
/// the band is lit, the rest are dimmed, and a white hairline runs under whichever is showing.
///
/// `transition` is raw 0–1 from the app's clock and is eased here, so switching slides is a crossfade
/// with a small push forward rather than a cut.
#[allow(clippy::too_many_arguments)]
pub fn stage(
    ui: &mut Ui,
    items: &[Card],
    slide: usize,
    outgoing: Option<usize>,
    art: &dyn Fn(&Card) -> String,
    images: &Lookup<'_>,
    thumbs: &Lookup<'_>,
    can_play: bool,
    dwell: f32,
    transition: f32,
) -> HeroAction {
    let width = ui.available_width();
    // **A band, not a billboard.** DR ships 1920×1080 and composes the stills for 16:9, but a
    // full-bleed band at 16:9 is taller than the window it opens: at 1440×900 it pushed *Se videre*
    // below the fold and read as the page rather than as its opening. At 2.5:1 the band is a strip
    // the photograph survives — a third of its height goes to the centre crop, the copy still has
    // room to stack above the cards, and the page's first row is in view under it.
    //
    // The room under the header stays as the second guard, so a short window crops the art further
    // rather than hiding the page's body.
    const SHAPE: f32 = 1.0 / 2.5;
    let room = (ui.clip_rect().height() - 128.0).max(240.0);
    let height = (width * SHAPE).min(room);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let painter = ui.painter().clone();
    let card = &items[slide];
    let eased = ease_out_cubic(transition.clamp(0.0, 1.0));

    // The incoming slide is laid down whole, then the outgoing one is drawn over it and faded out —
    // rather than crossfading two half-transparent frames, which would grey the art in between.
    let incoming = art(card);
    match images(&incoming) {
        Some(texture) => {
            // A two-percent push that settles: enough to read as movement, not enough to notice.
            let full = widgets::cover_uv(texture.size_vec2(), rect.size());
            let zoom = 0.02 * (1.0 - eased);
            let uv = Rect::from_min_max(
                full.min + full.size() * (zoom * 0.5),
                full.max - full.size() * (zoom * 0.5),
            );
            painter.image(texture.id(), rect, uv, egui::Color32::WHITE);
        }
        None => {
            painter.rect_filled(rect, 0.0, theme::SURFACE);
        }
    }
    if let Some(index) = outgoing.filter(|index| eased < 1.0 && *index < items.len()) {
        let previous = art(&items[index]);
        if let Some(texture) = images(&previous) {
            let uv = widgets::cover_uv(texture.size_vec2(), rect.size());
            let tint =
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * (1.0 - eased)) as u8);
            painter.image(texture.id(), rect, uv, tint);
        }
    }

    // **The art is a photograph, not a design.** One slide is a dark room and the next is a face
    // lit from one side, so the copy cannot rely on the picture being dark where it sits — and two
    // stacked bottom gradients, which is what this was, put a grey veil over the whole lower half
    // of every slide. Ink goes where the words are instead: a shade across the copy's third, a
    // single pass of the page's black rising from the bottom, and a breath of black over the whole
    // band so the photograph keeps its contrast without being greyed.
    let ink = |alpha: u8| {
        egui::Color32::from_rgba_unmultiplied(theme::BG.r(), theme::BG.g(), theme::BG.b(), alpha)
    };
    painter.rect_filled(rect, 0.0, ink(24));
    let fade = Rect::from_min_max(egui::pos2(rect.left(), rect.top() + height * 0.42), rect.max);
    widgets::gradient(ui, fade, egui::Color32::TRANSPARENT, theme::BG);
    let copy_side =
        Rect::from_min_max(rect.min, egui::pos2(rect.left() + width * 0.68, rect.bottom()));
    widgets::gradient_across(ui, copy_side, ink(195), ink(0));

    const PAD: f32 = 34.0;
    let gap = 8.0;
    let thumb_width = ((width - PAD * 2.0 - gap * (items.len() as f32 - 1.0)) / items.len() as f32)
        .clamp(56.0, 132.0);
    let thumb_height = thumb_width * 9.0 / 16.0;
    let strip_bottom = rect.bottom() - 24.0;
    let strip_top = strip_bottom - thumb_height;

    // Copy sits above the cards, measured up from them, so a one-line title and a two-line one end on
    // the same line and the band does not jump as it turns.
    let text_left = rect.left() + PAD;
    let text_width = (width * 0.58).clamp(320.0, 860.0);
    let alpha = |color: egui::Color32| {
        egui::Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (color.a() as f32 * eased) as u8,
        )
    };
    let lift = (1.0 - eased) * 12.0;

    let buttons_top = strip_top - 26.0 - 40.0;
    let kicker = card.kicker();
    let title_font = theme::semibold(38.0);
    let title = painter.layout(card.title.clone(), title_font, theme::TEXT, text_width);
    let description = (!card.description.is_empty()).then(|| {
        painter.layout(card.description.clone(), theme::regular(14.0), theme::TEXT_DIM, text_width)
    });

    let mut y = buttons_top - 18.0;
    if let Some(galley) = &description {
        let line = galley.rows.first().map(|row| row.rect().height()).unwrap_or(19.0);
        let show = (line * 2.0).min(galley.size().y);
        painter
            .with_clip_rect(Rect::from_min_size(
                egui::pos2(rect.left(), y - show),
                Vec2::new(text_width + PAD, show + 2.0),
            ))
            .galley(egui::pos2(text_left, y - show + lift), galley.clone(), alpha(theme::TEXT_DIM));
        y -= show + 12.0;
    }
    let title_height = title.size().y;
    painter.galley(egui::pos2(text_left, y - title_height + lift), title, alpha(theme::TEXT));
    y -= title_height;
    if !kicker.is_empty() {
        let galley = painter.layout_no_wrap(kicker, theme::regular(12.5), theme::TEXT_DIM);
        painter.galley(
            egui::pos2(text_left, y - galley.size().y - 10.0 + lift),
            galley,
            alpha(theme::TEXT_DIM),
        );
    }

    let mut action = HeroAction::None;
    let buttons = Rect::from_min_size(
        egui::pos2(rect.left() + PAD, buttons_top),
        Vec2::new(width - PAD * 2.0, 40.0),
    );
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
        },
    );

    // The cards. Left-aligned with the copy, so the band has one vertical edge.
    let mut hovered: Option<usize> = None;
    for (index, item) in items.iter().enumerate() {
        let left = text_left + index as f32 * (thumb_width + gap);
        let rect =
            Rect::from_min_size(egui::pos2(left, strip_top), Vec2::new(thumb_width, thumb_height));
        let url = art(item);
        let active = index == slide;
        // The card being replaced fades out with the band; the rest are simply dim.
        let weight = if active {
            eased
        } else if Some(index) == outgoing {
            1.0 - eased
        } else {
            0.45
        };
        match thumbs(&url) {
            Some(texture) => {
                let uv = widgets::cover_uv(texture.size_vec2(), rect.size());
                let tint =
                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * weight) as u8);
                widgets::rounded_image(&painter, rect, texture.id(), uv, theme::RADIUS_SM, tint);
            }
            None => {
                painter.rect_filled(rect, theme::RADIUS_SM, theme::SURFACE);
            }
        }
        if active {
            painter.rect_stroke(
                rect,
                theme::RADIUS_SM,
                egui::Stroke::new(1.5, egui::Color32::WHITE),
                egui::StrokeKind::Inside,
            );
            if dwell > 0.0 {
                let under = Rect::from_min_size(
                    egui::pos2(rect.left(), rect.bottom() + 4.0),
                    Vec2::new(thumb_width * dwell.clamp(0.0, 1.0), 2.0),
                );
                painter.rect_filled(under, 0.0, egui::Color32::WHITE);
            }
        }
        let hit = ui.interact(
            rect.expand2(Vec2::new(gap * 0.5, 6.0)),
            ui.scope_id().with(("hero-lab-thumb", index)),
            Sense::click(),
        );
        if hit.hovered() {
            hovered = Some(index);
            painter.rect_stroke(
                rect,
                theme::RADIUS_SM,
                egui::Stroke::new(1.0, theme::TEXT_FAINT),
                egui::StrokeKind::Inside,
            );
        }
        if hit.clicked() {
            action = HeroAction::Slide(index);
        }
    }
    if hovered.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if matches!(action, HeroAction::None) && response.clicked() {
        action = HeroAction::Open;
    }
    ui.advance_cursor_after_rect(rect);
    action
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}
