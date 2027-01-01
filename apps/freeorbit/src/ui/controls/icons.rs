use eframe::egui::{self, Color32, Stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Document,
    New,
    Open,
    Save,
    Undo,
    Redo,
    Search,
    Previous,
    Next,
    Compare,
    GoTo,
    History,
    Hex,
    Structure,
    Inspector,
    Hash,
    Palette,
    Analysis,
    Numeric,
    Orf,
    Disassembly,
    Refresh,
    Copy,
    Close,
    Edit,
    Locate,
    More,
}

pub(crate) fn paint_icon(painter: &egui::Painter, rect: egui::Rect, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    let c = rect.center();
    let at = |x: f32, y: f32| c + egui::vec2(x, y);
    let segment = |x, y, u, v| {
        painter.line_segment([at(x, y), at(u, v)], stroke);
    };
    let path = |points: &[(f32, f32)]| {
        painter.add(egui::Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    let outline = |x, y, w, h| {
        painter.rect_stroke(
            egui::Rect::from_min_size(at(x, y), egui::vec2(w, h)),
            1.2,
            stroke,
            egui::StrokeKind::Middle,
        );
    };
    match icon {
        Icon::Document => {
            path(&[
                (-5., -6.5),
                (1.5, -6.5),
                (5., -3.),
                (5., 6.5),
                (-5., 6.5),
                (-5., -6.5),
            ]);
            path(&[(1., -6.), (1., -2.5), (4.5, -2.5)]);
            segment(-2., 0.5, 2., 0.5);
            segment(-2., 3.5, 1., 3.5);
        }
        Icon::Close => {
            segment(-4.5, -4.5, 4.5, 4.5);
            segment(-4.5, 4.5, 4.5, -4.5);
        }
        Icon::Copy => {
            outline(-2.5, -2.5, 8.5, 9.0);
            path(&[(2., -5.), (2., -6.5), (-6., -6.5), (-6., 2.), (-4.5, 2.)]);
        }
        Icon::GoTo => {
            segment(-6., 0., 6., 0.);
            path(&[(1., -5.), (6., 0.), (1., 5.)]);
        }
        Icon::History | Icon::Refresh => {
            let arc = (0..=25)
                .map(|i| {
                    let t = 3.9 + i as f32 * 0.208;
                    at(t.cos() * 5.8, t.sin() * 5.8)
                })
                .collect();
            painter.add(egui::Shape::line(arc, stroke));
            path(&[(-6.8, -6.), (-4., -3.8), (-1.2, -6.3)]);
            if icon == Icon::History {
                path(&[(0., -3.5), (0., 0.), (2.5, 1.6)]);
            }
        }
        Icon::Hex => {
            for x in [-6., 1.5] {
                for y in [-6., 1.5] {
                    outline(x, y, 4.5, 4.5);
                }
            }
        }
        Icon::Structure => {
            outline(-6.5, -6.5, 4., 4.);
            outline(2., -2., 4.5, 3.);
            outline(2., 4., 4.5, 3.);
            path(&[(-4.5, -2.5), (-4.5, 5.5), (1., 5.5)]);
            segment(-4.5, -0.5, 1., -0.5);
        }
        Icon::Inspector => {
            painter.circle_stroke(c, 6.4, stroke);
            painter.circle_filled(at(0., -3.), 1., color);
            path(&[(-1.6, -0.4), (0., -0.4), (0., 3.1)]);
            segment(-1.8, 3.1, 1.8, 3.1);
        }
        Icon::Hash => {
            for x in [-3., 2.] {
                segment(x + 2., -6.5, x - 1., 6.5);
            }
            for y in [-2.5, 2.5] {
                segment(-6.5, y, 6.5, y);
            }
        }
        Icon::Palette => {
            outline(-7., -5.5, 14., 11.);
            path(&[(-4., -2.5), (-1.4, 0.), (-4., 2.5)]);
            segment(0., 2.5, 4., 2.5);
        }
        Icon::Analysis => {
            path(&[
                (-2., 6.),
                (-6., 6.),
                (-6., -6.5),
                (2., -6.5),
                (5., -3.5),
                (5., -1.),
            ]);
            segment(-3.5, -3.2, 1., -3.2);
            painter.circle_stroke(at(1.5, 2.), 3.2, stroke);
            segment(4., 4.5, 7., 7.);
        }
        Icon::Numeric => {
            painter.circle_stroke(at(-1., -1.), 5.6, stroke);
            segment(3., 3., 6.8, 6.8);
            path(&[(-3., -2.5), (-1., -4.), (-1., 2.)]);
            segment(-3., 2., 1., 2.);
        }
        Icon::Orf => {
            for (x, h) in [(-6., 2.), (-3., 5.), (0., 7.), (3., 3.), (6., 1.)] {
                segment(x, -h, x, h);
            }
        }
        Icon::Disassembly => {
            path(&[(-3.5, -4.), (-7., 0.), (-3.5, 4.)]);
            path(&[(3.5, -4.), (7., 0.), (3.5, 4.)]);
            segment(1.5, -6., -1.5, 6.);
        }
        Icon::Compare => {
            segment(-6.5, -3., 6.5, -3.);
            path(&[(3., -6.5), (6.5, -3.), (3., 0.)]);
            segment(-6.5, 3., 6.5, 3.);
            path(&[(-3., 0.), (-6.5, 3.), (-3., 6.5)]);
        }
        Icon::Edit => {
            painter.line_segment(
                [
                    egui::pos2(c.x - 5.0, c.y + 4.0),
                    egui::pos2(c.x + 3.5, c.y - 4.5),
                ],
                Stroke::new(3.0, color),
            );
            painter.line_segment(
                [
                    egui::pos2(c.x + 3.5, c.y - 4.5),
                    egui::pos2(c.x + 5.0, c.y - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - 5.0, c.y + 4.0),
                    egui::pos2(c.x - 6.0, c.y + 6.0),
                ],
                stroke,
            );
        }
        Icon::Locate => {
            painter.circle_stroke(c, 4.5, stroke);
            for direction in [
                egui::vec2(1.0, 0.0),
                egui::vec2(-1.0, 0.0),
                egui::vec2(0.0, 1.0),
                egui::vec2(0.0, -1.0),
            ] {
                painter.line_segment([c + direction * 3.0, c + direction * 7.0], stroke);
            }
        }
        Icon::More => {
            for x in [-5.0, 0.0, 5.0] {
                painter.circle_filled(c + egui::vec2(x, 0.0), 1.2, color);
            }
        }
        Icon::New => {
            painter.rect_stroke(rect.shrink(2.0), 1.5, stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [egui::pos2(c.x, c.y - 3.5), egui::pos2(c.x, c.y + 3.5)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(c.x - 3.5, c.y), egui::pos2(c.x + 3.5, c.y)],
                stroke,
            );
        }
        Icon::Open => {
            let points = vec![
                egui::pos2(rect.left() + 1.5, rect.top() + 5.5),
                egui::pos2(rect.left() + 6.0, rect.top() + 5.5),
                egui::pos2(rect.left() + 7.8, rect.top() + 3.0),
                egui::pos2(rect.right() - 1.5, rect.top() + 3.0),
                egui::pos2(rect.right() - 2.0, rect.bottom() - 2.5),
                egui::pos2(rect.left() + 2.0, rect.bottom() - 2.5),
            ];
            painter.add(egui::Shape::closed_line(points, stroke));
        }
        Icon::Save => {
            painter.rect_stroke(rect.shrink(2.0), 1.5, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(
                egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 4.5, rect.top() + 2.0),
                    egui::pos2(rect.right() - 4.5, rect.center().y - 0.5),
                ),
                0.0,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.circle_stroke(egui::pos2(c.x, rect.bottom() - 4.5), 1.8, stroke);
        }
        Icon::Undo | Icon::Redo => {
            let dir = if matches!(icon, Icon::Undo) {
                -1.0_f32
            } else {
                1.0_f32
            };
            // Top horizontal shaft + curved U-turn back along bottom.
            let tip = egui::pos2(c.x + dir * 4.5, c.y - 2.2);
            let turn_x = c.x - dir * 2.2;
            let arc_points = vec![
                tip,
                egui::pos2(turn_x, c.y - 2.2),
                egui::pos2(turn_x - dir * 2.2, c.y - 1.4),
                egui::pos2(turn_x - dir * 2.8, c.y + 0.6),
                egui::pos2(turn_x - dir * 2.2, c.y + 2.6),
                egui::pos2(turn_x, c.y + 3.4),
                egui::pos2(c.x + dir * 3.5, c.y + 3.4),
            ];
            painter.add(egui::Shape::line(arc_points, stroke));
            painter.line_segment([tip, egui::pos2(tip.x - dir * 3.0, tip.y - 2.6)], stroke);
            painter.line_segment([tip, egui::pos2(tip.x - dir * 3.0, tip.y + 2.6)], stroke);
        }
        Icon::Search => {
            painter.circle_stroke(egui::pos2(c.x - 1.5, c.y - 1.5), 4.2, stroke);
            painter.line_segment(
                [
                    egui::pos2(c.x + 1.6, c.y + 1.6),
                    egui::pos2(rect.right() - 2.0, rect.bottom() - 2.0),
                ],
                stroke,
            );
        }
        Icon::Previous | Icon::Next => {
            let direction = if matches!(icon, Icon::Next) {
                -1.0
            } else {
                1.0
            };
            painter.line_segment(
                [
                    egui::pos2(c.x, c.y + direction * 4.5),
                    egui::pos2(c.x, c.y - direction * 4.5),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x, c.y - direction * 4.5),
                    egui::pos2(c.x - 3.6, c.y - direction * 0.8),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x, c.y - direction * 4.5),
                    egui::pos2(c.x + 3.6, c.y - direction * 0.8),
                ],
                stroke,
            );
        }
    }
}
