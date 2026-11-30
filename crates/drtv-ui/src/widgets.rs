//! Tiles, shelves and the small parts every screen reuses.
//!
//! A tile is the unit of the app: art, a title and — when the viewer has started it — a progress
//! bar. The two orientations are the two DR itself uses: a 2:3 poster for shelves and search, a 16:9
//! still for episode lists and the detail page.

use drtv_api::card::Card;
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Layout, Pos2, Rect, Response, RichText,
    Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2,
};

use crate::icons::{self, Icon};
use crate::theme::{
    self, ACCENT, BG, BORDER, RADIUS, SURFACE, SURFACE_HI, TEXT, TEXT_DIM, TEXT_FAINT,
};

/// How a screen finds the decoded art for a URL. Returning a cloned handle keeps the signature free
/// of the cache's lifetime; a handle is an `Arc` clone.
pub type Lookup<'a> = dyn Fn(&str) -> Option<egui::TextureHandle> + 'a;

const POSTER_ASPECT: f32 = 1.5;
/// Art, then two lines of title and one of kicker. Measured rather than guessed: a two-line Danish
/// title plus its kicker is 36 + 18 points, and a tile that allows less overlaps the shelf below.
const POSTER_TEXT: f32 = 62.0;

/// A portrait tile. Returns the response for the whole tile, art and caption.
pub fn poster(ui: &mut Ui, card: &Card, images: &Lookup<'_>, width: f32) -> Response {
    let art_height = width * POSTER_ASPECT;
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, art_height + POSTER_TEXT), Sense::click());
    let art = Rect::from_min_size(rect.min, vec2(width, art_height));

    let url = if !card.poster.is_empty() { &card.poster } else { &card.still };
    art_box(ui, art, url, images, &card.title, card);
    caption(ui, rect, art, card);

    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_ui(|ui| tooltip(ui, card))
}

/// A landscape tile, sized by width. `width / 1.78` is the art; the caption sits under it.
pub fn wide(ui: &mut Ui, card: &Card, images: &Lookup<'_>, width: f32) -> Response {
    let art_height = width / 16.0 * 9.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, art_height + POSTER_TEXT - 14.0), Sense::click());
    let art = Rect::from_min_size(rect.min, vec2(width, art_height));

    let url = if !card.still.is_empty() { &card.still } else { &card.poster };
    art_box(ui, art, url, images, &card.tile_title(), card);
    caption(ui, rect, art, card);

    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_ui(|ui| tooltip(ui, card))
}

/// The art itself: the image (cover-cropped) or, when there is none yet, a placeholder carrying the
/// first letter of the title. Both are drawn inside the same rounded rectangle so a shelf does not
/// reflow as pictures arrive.
///
/// **The picture is asked for here, and only when it is on screen.** Every tile in a row is laid out
/// whether or not the row is scrolled to it, so asking at the door would download a whole shelf to
/// draw the five posters the window can hold — and DR's longest row is 134 titles.
fn art_box(ui: &Ui, art: Rect, url: &str, images: &Lookup<'_>, title: &str, card: &Card) {
    let painter = ui.painter();
    let radius = RADIUS;
    let texture = if ui.is_rect_visible(art) { images(url) } else { None };

    match texture {
        Some(texture) => {
            // A raw texture draw, not `egui::Image`: the widget preserves the texture's aspect ratio
            // and would letterbox inside the tile. The uv rectangle is the crop, so the art fills.
            let uv = cover_uv(texture.size_vec2(), art.size());
            rounded_image(painter, art, texture.id(), uv, radius, Color32::WHITE);
        }
        None => {
            painter.rect_filled(art, radius, SURFACE_HI);
            let initial = title.chars().next().unwrap_or('·').to_uppercase().to_string();
            painter.text(
                art.center(),
                Align2::CENTER_CENTER,
                initial,
                theme::semibold(art.width() * 0.26),
                TEXT_FAINT,
            );
        }
    }

    // A hairline keeps a dark poster from bleeding into the page background.
    painter.rect_stroke(art, radius, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);

    if card.progress() > 0.0 {
        progress(ui, art, card.progress());
    }

    if ui.rect_contains_pointer(art) {
        painter.rect_filled(art, radius, Color32::from_black_alpha(60));
        painter.circle_filled(art.center(), 22.0, Color32::from_black_alpha(140));
        icons::paint(
            painter,
            Rect::from_center_size(art.center(), Vec2::splat(26.0)),
            Icon::Play,
            Color32::WHITE,
        );
    }
}

/// The two or three text lines under a tile. Painted rather than laid out as widgets so a long
/// Danish title cannot make one tile taller than its neighbours.
fn caption(ui: &Ui, rect: Rect, art: Rect, card: &Card) {
    let painter = ui.painter();
    let x = rect.left();
    let title_top = art.bottom() + 8.0;
    let title_width = rect.width();

    // **A card with a subtitle fits three lines where the others fit two**, so its heading gives up
    // the second line. That is not a loss for the card that has one: a season's heading is
    // "Sæson 3", which has never needed two.
    let subtitle = card.subtitle();
    let title_height = if subtitle.is_empty() { 35.0 } else { 19.0 };

    let galley = if subtitle.is_empty() {
        painter.layout(card.tile_title(), theme::semibold(13.5), TEXT, title_width)
    } else {
        // A season is headed by its show's name, and a show can be called anything. One line, cut
        // with an ellipsis where it runs out: the clip below would otherwise end a word mid-glyph,
        // which reads as a bug rather than an abbreviation.
        let font = theme::semibold(13.5);
        let fitted = if painter.layout_no_wrap(card.tile_title(), font.clone(), TEXT).size().x
            <= title_width
        {
            card.tile_title()
        } else {
            truncate(painter, &card.tile_title(), &font, title_width)
        };
        painter.layout_no_wrap(fitted, font, TEXT)
    };
    // Two lines at most: the caption has a fixed height, and a third line would overlap the kicker.
    let clip = Rect::from_min_size(
        pos2(x, title_top),
        vec2(title_width, (galley.size().y).min(title_height)),
    );
    painter.with_clip_rect(clip).galley(pos2(x, title_top), galley, TEXT);

    if !subtitle.is_empty() {
        painter
            .with_clip_rect(Rect::from_min_size(pos2(x, title_top + 19.0), vec2(title_width, 15.0)))
            .text(
                pos2(x, title_top + 18.0),
                Align2::LEFT_TOP,
                subtitle,
                theme::regular(11.5),
                TEXT_DIM,
            );
    }

    let kicker = kicker_text(card);
    if !kicker.is_empty() {
        painter
            .with_clip_rect(Rect::from_min_size(pos2(x, title_top + 37.0), vec2(title_width, 14.0)))
            .text(
                pos2(x, title_top + 36.0),
                Align2::LEFT_TOP,
                kicker,
                theme::regular(11.5),
                TEXT_DIM,
            );
    }
}

/// `text`, or a copy cut back until it fits `width` with an ellipsis in place of what was dropped.
///
/// Measured by laying the candidate out, because a font's advance widths are the only honest answer to
/// "does this fit" and the corpus is Danish, not ASCII. Text that already fits comes back untouched —
/// the first caller checked that itself, and a helper that shortens a title which fits is a trap.
fn truncate(painter: &egui::Painter, text: &str, font: &egui::FontId, width: f32) -> String {
    if painter.layout_no_wrap(text.to_owned(), font.clone(), TEXT).size().x <= width {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate = format!("{}…", chars.iter().collect::<String>().trim_end());
        if painter.layout_no_wrap(candidate.clone(), font.clone(), TEXT).size().x <= width {
            return candidate;
        }
    }
    "…".to_owned()
}

fn kicker_text(card: &Card) -> String {
    let mut parts: Vec<String> = Vec::new();
    let kicker = card.kicker();
    if !kicker.is_empty() {
        parts.push(kicker);
    }
    if card.progress() > 0.0 {
        let left = (card.duration_s - card.resume_seconds()).max(0);
        let left = theme::length(left);
        if !left.is_empty() {
            parts.push(format!("{left} tilbage"));
        }
    } else if card.kind == "program" || card.kind == "episode" {
        let length = theme::length(card.duration_s);
        if !length.is_empty() {
            parts.push(length);
        }
    }
    parts.join(" · ")
}

/// A thin progress bar across the bottom of a tile, inset so it reads as "watched so far" rather
/// than as a border.
fn progress(ui: &Ui, art: Rect, fraction: f32) {
    let painter = ui.painter();
    let track = Rect::from_min_max(
        pos2(art.left() + 8.0, art.bottom() - 9.0),
        pos2(art.right() - 8.0, art.bottom() - 5.0),
    );
    painter.rect_filled(track, CornerRadius::same(2), Color32::from_black_alpha(150));
    let filled = Rect::from_min_max(
        track.min,
        pos2(track.left() + track.width() * fraction.clamp(0.0, 1.0), track.max.y),
    );
    painter.rect_filled(filled, CornerRadius::same(2), ACCENT);
}

/// Cover-crop: the image fills the rectangle and the overflow is cut from the middle, rather than
/// letterboxed. DR's art is already 2:3 or 16:9, so this mostly protects against a stray square.
pub fn cover_uv(texture: Vec2, target: Vec2) -> Rect {
    if texture.x <= 0.0 || texture.y <= 0.0 || target.x <= 0.0 || target.y <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let texture_aspect = texture.x / texture.y;
    let target_aspect = target.x / target.y;
    if texture_aspect > target_aspect {
        let keep = target_aspect / texture_aspect;
        let inset = (1.0 - keep) * 0.5;
        Rect::from_min_max(pos2(inset, 0.0), pos2(1.0 - inset, 1.0))
    } else {
        let keep = texture_aspect / target_aspect;
        let inset = (1.0 - keep) * 0.5;
        Rect::from_min_max(pos2(0.0, inset), pos2(1.0, 1.0 - inset))
    }
}

fn tooltip(ui: &mut Ui, card: &Card) {
    ui.set_max_width(320.0);
    ui.label(
        RichText::new(&card.title)
            .family(egui::FontFamily::Name(theme::SEMIBOLD.into()))
            .size(15.0),
    );
    let mut meta: Vec<String> = Vec::new();
    if let Some(year) = card.year {
        meta.push(year.to_string());
    }
    let length = theme::length(card.duration_s);
    if !length.is_empty() {
        meta.push(length);
    }
    // DR files everything it has no genre for under "ukendt"; a tooltip that says so is noise.
    meta.extend(card.genres.iter().filter(|g| !g.eq_ignore_ascii_case("ukendt")).take(2).cloned());
    if !meta.is_empty() {
        ui.label(RichText::new(meta.join(" · ")).color(TEXT_DIM).size(12.0));
    }
    if !card.description.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(&card.description).color(TEXT_DIM).size(12.5));
    }
}

/// One shelf: a heading and a horizontal run of tiles.
///
/// The run takes the wheel only with a modifier, and never instead of the page: a shelf that eats
/// the wheel is a page that stops scrolling whenever the pointer happens to be over a tile. What
/// moves it is a drag, or the arrow that appears at the edge when there is more to the right — and
/// that arrow only appears on a row the pointer is already on, so 24 items behind six visible ones
/// are reachable without knowing a gesture.
pub fn shelf(
    ui: &mut Ui,
    shelf: &drtv_api::card::Shelf,
    images: &Lookup<'_>,
    width: f32,
    on_open: &mut dyn FnMut(&Card),
) {
    if shelf.items.is_empty() {
        return;
    }
    ui.add_space(10.0);
    // A hand-picked row on DR's front page has no heading; the art carries it.
    if !shelf.title.is_empty() {
        ui.label(RichText::new(&shelf.title).font(theme::semibold(20.0)).color(TEXT));
        ui.add_space(6.0);
    }

    let id = egui::Id::unique(egui::IdSalt::new(&shelf.id));
    let clicked = row_of(ui, id, shelf.items.len(), width * 1.5, &mut |ui, index| {
        poster(ui, &shelf.items[index], images, width).clicked()
    });
    if let Some(index) = clicked {
        on_open(&shelf.items[index]);
    }
    ui.add_space(14.0);
}

/// One sideways row: the scroll area, the wheel that belongs to it rather than to the page, the soft
/// edges, and the chevrons. `art_height` is only where the chevrons sit — a poster row and a row of
/// 16:9 cards put them at different heights. Returns the index the viewer clicked, if any.
pub(crate) fn row_of(
    ui: &mut Ui,
    id: egui::Id,
    len: usize,
    art_height: f32,
    draw: &mut dyn FnMut(&mut Ui, usize) -> bool,
) -> Option<usize> {
    // The offset we asked for is the offset a drag left behind: pass it back in, so the wheel and
    // the arrows do not fight over who owns the row.
    let offset = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    let mut clicked = None;
    let out = egui::ScrollArea::horizontal()
        .id_salt(id)
        .horizontal_scroll_offset(offset)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .scroll_source(egui::scroll_area::ScrollSource {
            scroll_bar: false,
            drag: egui::scroll_area::DragScroll::Always,
            mouse_wheel: false,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for index in 0..len {
                    if draw(ui, index) {
                        clicked = Some(index);
                    }
                }
            });
        });

    let view = out.inner_rect;
    // A horizontal `ScrollArea` reports an `inner_rect` of no height: its height is the content's,
    // and the content's height is not what `inner_rect` was built from. Taking the row's height
    // from `content_size` is what makes it a rectangle the pointer can be inside at all.
    let row = Rect::from_min_size(view.min, vec2(view.width(), out.content_size.y));
    let over = out.content_size.x > row.width() + 1.0;
    let max_offset = (out.content_size.x - row.width()).max(0.0);
    let mut offset = out.state.clamped_offset().x;
    // Not `ui.interact(...).hovered()`: a poster under the pointer senses clicks and so wins the
    // hover, and the row would never see it. The row is hovered when the pointer is on it, whoever
    // else lives there.
    let hovered = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| row.contains(p));
    if over {
        // A trackpad's sideways gesture, or the wheel with shift held: the row's, not the page's.
        // Taking the delta here is what keeps the page still under a gesture aimed at this row, and
        // doing it first is what lets the edges and chevrons below describe where the row now is.
        if hovered {
            offset = (offset + sideways_wheel(ui)).clamp(0.0, max_offset);
        }
        // A soft edge on whichever side the row continues, so a poster cut off by the window reads
        // as "more this way" rather than as a mistake.
        let soft =
            |x: (f32, f32)| Rect::from_min_max(pos2(x.0, row.top()), pos2(x.1, row.bottom()));
        gradient(ui, soft((row.right() - 56.0, row.right())), Color32::TRANSPARENT, BG);
        if offset > 1.0 {
            gradient(ui, soft((row.left(), row.left() + 56.0)), BG, Color32::TRANSPARENT);
        }
        // Chevrons last, over the fade, only while the pointer is on the row and only on a side
        // that still has posters past it. Centred on the art, not on art plus caption: a chevron
        // floating under the posters reads as belonging to the row below.
        if hovered {
            let centre_y = row.top() + art_height * 0.5;
            let step = (row.width() * 0.8).max(art_height * 1.34);
            if offset > 1.0
                && chevron(
                    ui,
                    id.with("prev"),
                    pos2(row.left() + 20.0, centre_y),
                    Icon::ChevronLeft,
                )
            {
                offset = (offset - step).max(0.0);
            }
            if offset + row.width() < out.content_size.x - 1.0
                && chevron(
                    ui,
                    id.with("next"),
                    pos2(row.right() - 20.0, centre_y),
                    Icon::ChevronRight,
                )
            {
                offset = (offset + step).min(max_offset);
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(id, offset));
    clicked
}

/// The row's share of this frame's wheel input, in the offset's own direction. A trackpad's
/// sideways gesture arrives on `x`; shift turns a plain wheel into one, which winit leaves on `y`.
fn sideways_wheel(ui: &Ui) -> f32 {
    let (delta, shift) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers.shift));
    let horizontal = delta.x.abs() > 0.01;
    let (taken, vertical) = match (horizontal, shift) {
        (true, _) => (delta.x, false),
        (false, true) => (delta.y, true),
        (false, false) => return 0.0,
    };
    ui.input_mut(|i| {
        if vertical {
            i.smooth_scroll_delta.y = 0.0;
        } else {
            i.smooth_scroll_delta.x = 0.0;
        }
    });
    // Offsets run opposite to deltas, exactly as they do inside `ScrollArea`.
    -taken
}

/// A bare chevron over the edge of a shelf, on a side that still has posters past it. Returns
/// whether it was clicked this frame.
///
/// No disc under it: the row already moves under the wheel and under a drag, so this is a hint
/// about which way there is more rather than a button that has to be pressed to see the row.
fn chevron(ui: &mut Ui, id: egui::Id, centre: Pos2, icon: Icon) -> bool {
    let rect = Rect::from_center_size(centre, Vec2::splat(44.0));
    let response = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let mark = Rect::from_center_size(centre, Vec2::splat(20.0));
    // A dark pass one pixel out under the stroke, because the art behind it is whatever DR sent:
    // a white chevron over a white poster is a chevron nobody finds.
    let shade = Color32::from_black_alpha(150);
    for offset in [vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)] {
        icons::paint(ui.painter(), mark.translate(offset), icon, shade);
    }
    let alpha = if response.hovered() { 1.0 } else { 0.82 };
    icons::paint(ui.painter(), mark, icon, TEXT.gamma_multiply(alpha));
    response.clicked()
}

/// What a click on the hero band asked for.
pub enum HeroAction {
    None,
    /// Open the slide's page.
    Open,
    /// Start the slide where it stands.
    Play,
    /// A dot was clicked: show this slide.
    Slide(usize),
}

/// How much of itself the band shows. A prototype compares two: the band DR draws, and a strip that
/// keeps the art and the buttons and drops the copy.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Look {
    Band,
    Thin,
}

impl Look {
    fn height(self, width: f32) -> f32 {
        match self {
            // A band, not a billboard. DR's own hero is the tallest thing on the page and it is easy
            // to make it the *only* thing on the page; at this height the first two shelves are still
            // in view, which is the point of a front page that lists what DR has.
            Look::Band => (width * 0.20).clamp(150.0, 280.0),
            Look::Thin => (width * 0.13).clamp(104.0, 168.0),
        }
    }

    fn pad(self) -> f32 {
        match self {
            Look::Band => 28.0,
            Look::Thin => 24.0,
        }
    }

    fn title(self) -> f32 {
        match self {
            Look::Band => 25.0,
            Look::Thin => 21.0,
        }
    }

    fn buttons(self) -> f32 {
        match self {
            Look::Band => 36.0,
            Look::Thin => 32.0,
        }
    }

    fn copy(self) -> bool {
        matches!(self, Look::Band)
    }

    fn fade(self) -> f32 {
        match self {
            Look::Band => 0.20,
            Look::Thin => 0.34,
        }
    }
}

/// **DR's hero band**, which is the page's first entry and not a shelf at all.
///
/// `progress` is how far this slide has got through its turn, 0–1, and draws the hairline along the
/// bottom. The app owns that clock: a band that advanced itself could not be paused by scrolling the
/// page or by the window losing focus.
#[allow(clippy::too_many_arguments)]
pub fn hero(
    ui: &mut Ui,
    card: &Card,
    art: &str,
    images: &Lookup<'_>,
    slide: usize,
    slides: usize,
    can_play: bool,
    progress: f32,
) -> HeroAction {
    hero_look(ui, card, art, images, slide, slides, can_play, progress, Look::Band)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn hero_look(
    ui: &mut Ui,
    card: &Card,
    art: &str,
    images: &Lookup<'_>,
    slide: usize,
    slides: usize,
    can_play: bool,
    progress: f32,
    look: Look,
) -> HeroAction {
    let width = ui.available_width();
    let height = look.height(width);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let painter = ui.painter().clone();

    match images(art) {
        Some(texture) => {
            let uv = cover_uv(texture.size_vec2(), rect.size());
            painter.image(texture.id(), rect, uv, Color32::WHITE);
        }
        None => {
            painter.rect_filled(rect, 0.0, SURFACE);
        }
    }
    // The double pass the detail page's hero uses: one linear gradient leaves the copy on a bright
    // scene at about 40% black, and white text needs more than that.
    let fade = Rect::from_min_max(pos2(rect.left(), rect.top() + height * look.fade()), rect.max);
    gradient(ui, fade, Color32::TRANSPARENT, BG);
    gradient(ui, fade, Color32::TRANSPARENT, BG);

    // Copy is measured upwards from a fixed button row, so a one-line title and a two-line one both
    // sit on the same baseline and the band does not jump as it rotates.
    let pad = look.pad();
    let text_width = (width * 0.52).clamp(320.0, 660.0);
    // The title is set larger than the copy, so the width that fits two lines of description clips a
    // name that would otherwise fit. They are measured apart: the band has room, and a hero whose own
    // title is cut in half is the first thing a viewer sees.
    let title_width = (width * 0.70).clamp(320.0, 880.0);
    let buttons_top = rect.bottom() - pad - look.buttons();

    let kicker = card.kicker();
    let kicker = (!kicker.is_empty())
        .then(|| painter.layout_no_wrap(kicker, theme::regular(12.0), TEXT_DIM));
    let title_font = theme::semibold(look.title());
    let title = painter.layout_no_wrap(
        truncate(&painter, &card.title, &title_font, title_width),
        title_font,
        TEXT,
    );
    let description = (look.copy() && !card.description.is_empty()).then(|| {
        painter.layout(card.description.clone(), theme::regular(13.0), TEXT_DIM, text_width)
    });

    let mut y = buttons_top - 16.0;
    if let Some(galley) = &description {
        let line = galley.rows.first().map(|row| row.rect().height()).unwrap_or(18.0);
        let show = (line * 2.0).min(galley.size().y);
        painter
            .with_clip_rect(Rect::from_min_size(
                pos2(rect.left(), y - show),
                vec2(width, show + 2.0),
            ))
            .galley(pos2(rect.left() + pad, y - show), galley.clone(), TEXT_DIM);
        y -= show + 10.0;
    }
    let title_height = title.size().y;
    painter.galley(pos2(rect.left() + pad, y - title_height), title, TEXT);
    y -= title_height;
    if let Some(galley) = kicker {
        painter.galley(pos2(rect.left() + pad, y - galley.size().y - 8.0), galley, TEXT_DIM);
    }

    let mut action = HeroAction::None;
    let buttons = Rect::from_min_size(
        pos2(rect.left() + pad, buttons_top),
        vec2(width - pad * 2.0, look.buttons()),
    );
    ui.scope_builder(
        UiBuilder::new().max_rect(buttons).layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if can_play && primary_button(ui, "Afspil", Some(Icon::Play)).clicked() {
                action = HeroAction::Play;
            }
            if ghost_button(ui, "Se mere", None).clicked() {
                action = HeroAction::Open;
            }
        },
    );

    // Dots on the right of the same row, one per slide, big enough to hit.
    if slides > 1 {
        let step = 16.0;
        let start = rect.right() - pad - slides as f32 * step + step * 0.5;
        for i in 0..slides {
            let centre = pos2(start + i as f32 * step, buttons_top + look.buttons() * 0.5);
            let dot = if i == slide { TEXT } else { TEXT_FAINT };
            painter.circle_filled(centre, 3.2, dot);
            let hit = Rect::from_center_size(centre, vec2(step, 24.0));
            if ui.interact(hit, ui.scope_id().with(("hero-dot", i)), Sense::click()).clicked() {
                action = HeroAction::Slide(i);
            }
        }
    }

    // How long this slide has left. Faint, because the red in this app belongs to the play action.
    let progress = progress.clamp(0.0, 1.0);
    if progress > 0.0 {
        painter.rect_filled(
            Rect::from_min_size(
                pos2(rect.left(), rect.bottom() - 2.0),
                vec2(width * progress, 2.0),
            ),
            0.0,
            TEXT_FAINT,
        );
    }

    // The band itself is clickable, so a click anywhere that is not a button opens the slide.
    if matches!(action, HeroAction::None) && response.clicked() {
        action = HeroAction::Open;
    }
    response.on_hover_cursor(CursorIcon::PointingHand);
    action
}

/// A selectable chip: the season bar, the search filters.
pub fn chip(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let font = theme::medium(13.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, TEXT);
    let size = vec2(galley.size().x + 26.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    let (fill, text) = if selected {
        (TEXT, theme::BG)
    } else if response.hovered() {
        (SURFACE_HI, TEXT)
    } else {
        (SURFACE, TEXT_DIM)
    };
    painter.rect_filled(rect, CornerRadius::same(16), fill);
    painter.galley(
        pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        text,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A non-interactive badge: "Sæson 2", "MRAM-11", "8 afsnit".
pub fn badge(ui: &mut Ui, text: &str) {
    let font = theme::medium(11.5);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, TEXT_DIM);
    let size = vec2(galley.size().x + 16.0, 24.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(6), SURFACE);
    ui.painter().galley(
        pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        TEXT_DIM,
    );
}

/// A filled primary button, for the one action a page wants ("Afspil").
pub fn primary_button(ui: &mut Ui, label: &str, icon: Option<Icon>) -> Response {
    let font = theme::semibold(14.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, Color32::WHITE);
    let icon_width = if icon.is_some() { 26.0 } else { 0.0 };
    let size = vec2(galley.size().x + 40.0 + icon_width, 42.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() { ACCENT.gamma_multiply(0.86) } else { ACCENT };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    let mut x = rect.center().x - (galley.size().x + icon_width) * 0.5;
    if let Some(icon) = icon {
        icons::paint(
            painter,
            Rect::from_center_size(pos2(x + 8.0, rect.center().y), Vec2::splat(18.0)),
            icon,
            Color32::WHITE,
        );
        x += icon_width;
    }
    painter.galley(pos2(x, rect.center().y - galley.size().y * 0.5), galley, Color32::WHITE);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A quiet secondary button: outlined, for "Se senere" and the like.
pub fn ghost_button(ui: &mut Ui, label: &str, icon: Option<Icon>) -> Response {
    let font = theme::medium(14.0);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, TEXT);
    let icon_width = if icon.is_some() { 24.0 } else { 0.0 };
    let size = vec2(galley.size().x + 36.0 + icon_width, 42.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), SURFACE);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, BORDER),
        egui::StrokeKind::Inside,
    );
    let mut x = rect.center().x - (galley.size().x + icon_width) * 0.5;
    if let Some(icon) = icon {
        icons::paint(
            painter,
            Rect::from_center_size(pos2(x + 8.0, rect.center().y), Vec2::splat(16.0)),
            icon,
            TEXT,
        );
        x += icon_width;
    }
    painter.galley(pos2(x, rect.center().y - galley.size().y * 0.5), galley, TEXT);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A centered "nothing here" state, with an optional action label.
pub fn empty(ui: &mut Ui, title: &str, body: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.28);
        ui.label(RichText::new(title).font(theme::semibold(20.0)));
        ui.add_space(6.0);
        ui.label(RichText::new(body).color(TEXT_DIM).size(13.5));
    });
}

/// A one-line loading state; the art arrives on its own and must not move the layout.
pub fn loading(ui: &mut Ui, what: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.35);
        ui.spinner();
        ui.add_space(8.0);
        ui.label(RichText::new(what).color(TEXT_DIM).size(13.5));
    });
}

/// A vertical gradient, for the two places art meets text (the hero and the player's HUD). egui has
/// no gradient shape, but a mesh with per-vertex colours is one.
pub fn gradient(ui: &Ui, rect: Rect, top: Color32, bottom: Color32) {
    shaded(ui, rect, [top, top, bottom, bottom]);
}

/// The same shade, left to right. This is the one that darkens the side of a photograph the words
/// sit on, which is how a hero keeps its copy legible without flattening the picture under a scrim.
pub fn gradient_across(ui: &Ui, rect: Rect, left: Color32, right: Color32) {
    shaded(ui, rect, [left, right, left, right]);
}

/// **A rounded corner is a cut, not a hairline drawn over a square.** `Painter::image` fills the whole
/// rectangle, so art drawn that way inside a rounded tile leaks four square corners of photograph
/// under its own border. The texture goes through the rounded path instead — one `RectShape` with a
/// brush, tessellated as the same rounded rectangle the border and the hover wash use, so the
/// picture is cut by the corner rather than painted beneath it.
pub fn rounded_image(
    painter: &egui::Painter,
    rect: Rect,
    texture: egui::TextureId,
    uv: Rect,
    radius: CornerRadius,
    tint: Color32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    painter.add(egui::epaint::RectShape::filled(rect, radius, tint).with_texture(texture, uv));
}

/// Four corners, one mesh: both gradients above are this with two of the corners repeated.
fn shaded(ui: &Ui, rect: Rect, colors: [Color32; 4]) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let [top_left, top_right, bottom_left, bottom_right] = colors;
    let mut mesh = egui::Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_top(),
        uv: egui::Pos2::ZERO,
        color: top_left,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_top(),
        uv: egui::Pos2::ZERO,
        color: top_right,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_bottom(),
        uv: egui::Pos2::ZERO,
        color: bottom_right,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_bottom(),
        uv: egui::Pos2::ZERO,
        color: bottom_left,
    });
    mesh.indices.extend_from_slice(&[idx, idx + 1, idx + 2, idx, idx + 2, idx + 3]);
    ui.painter().add(egui::Shape::mesh(mesh));
}
