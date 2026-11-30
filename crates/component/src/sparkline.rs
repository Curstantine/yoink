use iced::widget::canvas::{self, Canvas, Fill, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Theme, Widget, mouse};

pub struct SpeedSparkline {
    samples: Vec<u64>,
    width: f32,
    height: f32,
    line_color: Color,
    track_color: Color,
}

impl SpeedSparkline {
    pub fn new(samples: Vec<u64>, line_color: Color, track_color: Color) -> Self {
        Self {
            samples,
            width: 84.0,
            height: 16.0,
            line_color,
            track_color,
        }
    }
}

impl<Message> canvas::Program<Message> for SpeedSparkline {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());

        let bg = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 2.0.into());
        frame.fill(&bg, Fill::from(self.track_color));

        if self.samples.is_empty() {
            return vec![frame.into_geometry()];
        }

        let max_val = (*self.samples.iter().max().unwrap_or(&1)).max(1) as f32;
        let pad_y = 2.0;
        let usable_h = (bounds.height - pad_y * 2.0).max(1.0);
        let count = self.samples.len();

        let points: Vec<Point> = if count == 1 {
            let ratio = (self.samples[0] as f32 / max_val).clamp(0.0, 1.0);
            let y = pad_y + usable_h * (1.0 - ratio);
            vec![Point::new(0.0, y), Point::new(bounds.width, y)]
        } else {
            let step_x = bounds.width / (count - 1) as f32;
            self.samples
                .iter()
                .enumerate()
                .map(|(i, &val)| {
                    let ratio = (val as f32 / max_val).clamp(0.0, 1.0);
                    let x = i as f32 * step_x;
                    let y = pad_y + usable_h * (1.0 - ratio);
                    Point::new(x, y)
                })
                .collect()
        };

        let area = Path::new(|b| {
            b.move_to(Point::new(points[0].x, bounds.height));
            for &pt in &points {
                b.line_to(pt);
            }
            if let Some(last) = points.last() {
                b.line_to(Point::new(last.x, bounds.height));
            }
            b.close();
        });
        frame.fill(
            &area,
            Fill::from(Color {
                a: 0.16,
                ..self.line_color
            }),
        );

        let line = Path::new(|b| {
            b.move_to(points[0]);
            for &pt in &points[1..] {
                b.line_to(pt);
            }
        });
        frame.stroke(
            &line,
            Stroke::default()
                .with_width(1.5)
                .with_color(self.line_color)
                .with_line_join(LineJoin::Round)
                .with_line_cap(LineCap::Round),
        );

        vec![frame.into_geometry()]
    }
}

impl<'a, Message: 'a> From<SpeedSparkline> for Element<'a, Message> {
    fn from(s: SpeedSparkline) -> Self {
        let w = s.width;
        let h = s.height;
        Canvas::new(s)
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .boxed()
    }
}
