//! The frame of the window, which Windows does not draw for us: the title bar
//! on its landscape, the tabs in it, and the edges that resize the window.

use eframe::egui::{
    self, Color32, CursorIcon, Frame, Id, Panel, PointerButton, Pos2, Rect, ResizeDirection, Role,
    Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, ViewportCommand, WidgetInfo, pos2, vec2,
};

use super::{App, Page};
use crate::{
    carve::{self, Icon, plate},
    scene,
    theme::*,
    widgets::{clip, focus_ring},
};

/// Height of the title bar.
pub(super) const BAR: f32 = 44.0;
const BUTTON: f32 = 46.0;

impl App {
    /// The landscape with the title bar on it. `add` fills in what stands on the
    /// ground below, given its space.
    pub(super) fn head(
        &mut self,
        ui: &mut Ui,
        look: u8,
        height: f32,
        add: impl FnOnce(&mut Self, &mut Ui, Rect),
    ) {
        Panel::top("head")
            .exact_size(height)
            .frame(Frame::NONE)
            .show_separator_line(false)
            .show(ui, |ui| {
                let all = ui.max_rect();
                scene::paint(ui.painter(), all, look, FLOOR);
                move_window(ui, all);
                self.bar(ui, Rect::from_min_size(all.min, vec2(all.width(), BAR)));
                add(self, ui, all.with_min_y(all.top() + BAR));
            });
    }

    fn bar(&mut self, ui: &mut Ui, bar: Rect) {
        let t = self.text();
        let y = bar.center().y;
        carve::logo(ui.painter(), pos2(bar.left() + 27.0, y), 21.0);
        let name = clip(ui, "GameRune", bold(16.0), CHALK, 200.0);
        let mut left = bar.left() + 46.0;
        let end = left + name.size().x;
        ui.painter()
            .galley(pos2(left, y - name.size().y / 2.0), name, CHALK);
        left = end + 22.0;

        let mut right = bar.right();
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let grow = if maximized {
            (Icon::Restore, t.restore)
        } else {
            (Icon::Maximize, t.maximize)
        };
        for (icon, label) in [
            (Icon::Close, t.close_window),
            grow,
            (Icon::Minimize, t.minimize),
        ] {
            right -= BUTTON;
            let rect = Rect::from_min_size(pos2(right, bar.top()), vec2(BUTTON, BAR));
            if window_button(ui, rect, icon, label) {
                ui.ctx().send_viewport_cmd(match icon {
                    Icon::Close => ViewportCommand::Close,
                    Icon::Minimize => ViewportCommand::Minimized(true),
                    _ => ViewportCommand::Maximized(!maximized),
                });
            }
        }
        if self.core.settings.name.is_empty() {
            return;
        }

        let mut go = None;
        right -= 42.0;
        let rect = Rect::from_min_size(pos2(right, y - 17.0), vec2(34.0, 34.0));
        let open = self.page == Page::Settings;
        if settings_tab(ui, rect, t.settings, open) {
            go = Some(Page::Settings);
        }
        right -= 14.0;

        // The page that is always there gets its space first.
        let start_width = tab_width(ui, t.join_or_host);
        right -= start_width;
        let mut offer = |ui: &mut Ui, page, title: &str| {
            let width = tab_width(ui, title).min(210.0).min(right - left);
            if width >= 80.0 {
                let rect = Rect::from_min_size(pos2(left, y - 16.0), vec2(width, 32.0));
                if tab(ui, rect, title, self.page == page) {
                    go = Some(page);
                }
                left += width + 4.0;
            }
        };
        let mut here = None;
        if let Some(call) = &self.core.call {
            here = call.state.as_ref().map(|s| s.host);
            offer(ui, Page::Call, call.title());
        }
        for s in self.core.servers.iter().filter(|s| Some(s.host) != here) {
            offer(ui, Page::Saved(s.host), &s.name);
        }
        let rect = Rect::from_min_size(pos2(left, y - 16.0), vec2(start_width, 32.0));
        if tab(ui, rect, t.join_or_host, self.page == Page::Start) {
            go = Some(Page::Start);
        }
        if let Some(page) = go {
            self.open(page);
        }
    }
}

/// Every free spot of the landscape moves the window, like a title bar does.
fn move_window(ui: &Ui, rect: Rect) {
    let ctx = ui.ctx();
    let response = ui.interact(rect, Id::unique("move window"), Sense::DRAG);
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    if response.hovered() && ui.input(|i| i.pointer.button_double_clicked(PointerButton::Primary)) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        return;
    }
    // Only once the pointer moves, or Windows would swallow the double click.
    let moving = response.dragged_by(PointerButton::Primary)
        && ui.input(|i| i.pointer.is_decidedly_dragging());
    let asked = response.id.with("asked");
    if moving && !ctx.data(|d| d.get_temp(asked).unwrap_or(false)) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    ctx.data_mut(|d| d.insert_temp(asked, moving));
}

/// Thin strips along the edges. They come last, so they lie on top.
pub(super) fn edges(ui: &Ui) {
    if ui.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let all = ui.ctx().content_rect();
    let (a, b) = (all.min, all.max);
    const THIN: f32 = 5.0;
    const CORNER: f32 = 12.0;
    use ResizeDirection::*;
    let sides = [
        (
            North,
            a,
            pos2(b.x, a.y + THIN - 1.0),
            CursorIcon::ResizeVertical,
        ),
        (South, pos2(a.x, b.y - THIN), b, CursorIcon::ResizeVertical),
        (West, a, pos2(a.x + THIN, b.y), CursorIcon::ResizeHorizontal),
        (East, pos2(b.x - THIN, a.y), b, CursorIcon::ResizeHorizontal),
    ];
    for (direction, from, to, cursor) in sides {
        edge(ui, direction, Rect::from_min_max(from, to), cursor);
    }
    let corner = |at: Pos2| Rect::from_center_size(at, vec2(CORNER, CORNER));
    for (direction, at, cursor) in [
        (NorthWest, a, CursorIcon::ResizeNwSe),
        (SouthEast, b, CursorIcon::ResizeNwSe),
        (NorthEast, pos2(b.x, a.y), CursorIcon::ResizeNeSw),
        (SouthWest, pos2(a.x, b.y), CursorIcon::ResizeNeSw),
    ] {
        edge(ui, direction, corner(at), cursor);
    }
}

fn edge(ui: &Ui, direction: ResizeDirection, rect: Rect, cursor: CursorIcon) {
    let id = Id::unique(("window edge", format!("{direction:?}")));
    let response = ui.interact(rect, id, Sense::DRAG).on_hover_cursor(cursor);
    if response.drag_started_by(PointerButton::Primary) {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

fn window_button(ui: &Ui, rect: Rect, icon: Icon, label: &str) -> bool {
    let response = ui.interact(rect, Id::unique(("window button", label)), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let painter = ui.painter();
    let danger = icon == Icon::Close;
    if response.hovered() {
        let fill = if danger {
            CINNABAR
        } else {
            Color32::from_black_alpha(80)
        };
        painter.rect_filled(rect, 0.0, fill);
    }
    if response.has_focus() {
        let stroke = Stroke::new(2.0, AMBER);
        painter.rect_stroke(rect.shrink(1.0), 0.0, stroke, StrokeKind::Inside);
    }
    let color = if danger && response.hovered() {
        ON_CINNABAR
    } else {
        CHALK
    };
    carve::icon(painter, icon, rect.center(), 20.0, color);
    response.clicked()
}

const TAB_PAD: f32 = 14.0;

fn tab_width(ui: &Ui, text: &str) -> f32 {
    clip(ui, text, bold(14.5), CHALK, 1000.0).size().x + 2.0 * TAB_PAD + 1.0
}

/// Dark enough to read on any landscape.
fn tab_plate(ui: &Ui, rect: Rect, open: bool, response: &egui::Response) -> Color32 {
    let lit = response.hovered() || response.has_focus();
    let fill = match (open, lit) {
        (true, _) => FLOOR,
        (false, true) => FLOOR.gamma_multiply(0.75),
        (false, false) => FLOOR.gamma_multiply(0.45),
    };
    ui.painter().add(plate(rect, CUT, fill, Stroke::NONE));
    if response.has_focus() {
        focus_ring(ui.painter(), rect.shrink(2.0), CUT, AMBER);
    }
    if open || lit { CHALK } else { PAPER }
}

fn tab(ui: &Ui, rect: Rect, text: &str, open: bool) -> bool {
    // By place, because two servers may have the same name.
    let id = Id::unique(("tab", rect.left().round() as i32));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, open, text));
    let color = tab_plate(ui, rect, open, &response);
    let font = if open { bold(14.5) } else { body(14.5) };
    let galley = clip(ui, text, font, color, rect.width() - 2.0 * TAB_PAD);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn settings_tab(ui: &Ui, rect: Rect, label: &str, open: bool) -> bool {
    let response = ui.interact(rect, Id::unique("settings tab"), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, open, label));
    let color = tab_plate(ui, rect, open, &response);
    carve::icon(ui.painter(), Icon::Sliders, rect.center(), 20.0, color);
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Raises the ground under something that stands on it.
pub(super) fn mesa(ui: &Ui, land: Rect, from: f32, to: f32, height: f32) {
    let (top, foot) = (land.bottom() - height, land.bottom() + 1.0);
    let points = vec![
        pos2(from - 16.0, foot),
        pos2(from - 3.0, top + 9.0),
        pos2(from + 8.0, top),
        pos2(to - 8.0, top),
        pos2(to + 3.0, top + 9.0),
        pos2(to + 16.0, foot),
    ];
    ui.painter()
        .add(Shape::convex_polygon(points, FLOOR, Stroke::NONE));
}

/// The heading of a page, standing in the landscape above it.
pub(super) fn heading(ui: &mut Ui, land: Rect, left: f32, text: &str, side: Option<&str>) {
    let most = land.width() * 0.6;
    let galley = clip(ui, text, bold(27.0), CHALK, most);
    let side = side.map(|s| clip(ui, s, body(TEXT), LICHEN, 200.0));
    let size = galley.size();
    let more = side.as_ref().map_or(0.0, |s| s.size().x + 14.0);
    let from = land.left() + left;
    mesa(ui, land, from - 16.0, from + size.x + more + 16.0, 54.0);
    let top = land.bottom() - 45.0;
    let rect = Rect::from_min_size(pos2(from, top), size + vec2(1.0, 1.0));
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| ui.label(galley));
    if let Some(side) = side {
        let at = pos2(from + size.x + 14.0, top + size.y - side.size().y - 3.0);
        let rect = Rect::from_min_size(at, side.size() + vec2(1.0, 1.0));
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| ui.label(side));
    }
}
