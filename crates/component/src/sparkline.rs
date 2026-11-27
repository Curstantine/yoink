use iced::advanced::{
    layout, mouse, renderer,
    widget::{Meta, Tree},
    Layout, Widget,
};
use iced::{Background, Border, Color, Element, Length, Rectangle, Shadow, Size};

pub struct SpeedSparkline {
    samples: Vec<u64>,
    width: f32,
    height: f32,
    bar_color: Color,
    track_color: Color,
}

impl SpeedSparkline {
    pub fn new(samples: Vec<u64>, bar_color: Color, track_color: Color) -> Self {
        Self {
            samples,
            width: 84.0,
            height: 16.0,
            bar_color,
            track_color,
        }
    }
}

impl Meta for SpeedSparkline {}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for SpeedSparkline
where
    Renderer: renderer::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.width), Length::Fixed(self.height))
    }

    fn layout(&mut self, tree: &mut Tree, _r: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, self.width, self.height);
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border {
                    radius: 2.0.into(),
                    ..Border::default()
                },
                shadow: Shadow::default(),
                snap: true,
            },
            Background::Color(self.track_color),
        );

        if self.samples.is_empty() {
            return;
        }
        let max_val = (*self.samples.iter().max().unwrap_or(&1)).max(1) as f32;
        let count = self.samples.len().max(1);
        let gap = 1.0;
        let bar_w = ((bounds.width - gap * (count - 1) as f32) / count as f32).max(1.5);

        for (i, &val) in self.samples.iter().enumerate() {
            let ratio = (val as f32 / max_val).clamp(0.0, 1.0);
            let h = (bounds.height * ratio).max(if val > 0 { 2.0 } else { 0.0 });
            if h <= 0.0 {
                continue;
            }
            let x = bounds.x + i as f32 * (bar_w + gap);
            let y = bounds.y + bounds.height - h;
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x,
                        y,
                        width: bar_w,
                        height: h,
                    },
                    border: Border::default(),
                    shadow: Shadow::default(),
                    snap: true,
                },
                Background::Color(self.bar_color),
            );
        }
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer: renderer::Renderer + 'a> From<SpeedSparkline>
    for Element<'a, Message, Theme, Renderer>
{
    fn from(s: SpeedSparkline) -> Self {
        iced::widget::Widget::boxed(s)
    }
}
