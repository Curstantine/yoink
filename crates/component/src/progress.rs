use iced::advanced::{
    layout, mouse, renderer,
    widget::{Meta, Tree},
    Layout, Widget,
};
use iced::{Background, Border, Color, Element, Length, Rectangle, Shadow, Size};
use model::ChunkState;

pub struct ProgressBar {
    progress: f32,
    height: f32,
    track_color: Color,
    fill_color: Color,
    radius: f32,
}

impl ProgressBar {
    pub fn new(progress: f32, track_color: Color, fill_color: Color) -> Self {
        Self {
            progress: progress.clamp(0.0, 1.0),
            height: 6.0,
            track_color,
            fill_color,
            radius: 3.0,
        }
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }
}

impl Meta for ProgressBar {}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for ProgressBar
where
    Renderer: renderer::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(&mut self, tree: &mut Tree, _r: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Length::Fill, self.height);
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
                    radius: self.radius.into(),
                    ..Border::default()
                },
                shadow: Shadow::default(),
                snap: true,
            },
            Background::Color(self.track_color),
        );

        let fill_w = (bounds.width * self.progress).round();
        if fill_w > 0.5 {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        width: fill_w,
                        ..bounds
                    },
                    border: Border {
                        radius: self.radius.into(),
                        ..Border::default()
                    },
                    shadow: Shadow::default(),
                    snap: true,
                },
                Background::Color(self.fill_color),
            );
        }
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer: renderer::Renderer + 'a> From<ProgressBar>
    for Element<'a, Message, Theme, Renderer>
{
    fn from(p: ProgressBar) -> Self {
        iced::widget::Widget::boxed(p)
    }
}

pub struct ChunkProgressBar {
    chunks: Vec<ChunkState>,
    height: f32,
    track_color: Color,
    active_color: Color,
    done_color: Color,
}

impl ChunkProgressBar {
    pub fn new(
        chunks: Vec<ChunkState>,
        track_color: Color,
        active_color: Color,
        done_color: Color,
    ) -> Self {
        Self {
            chunks,
            height: 10.0,
            track_color,
            active_color,
            done_color,
        }
    }
}

impl Meta for ChunkProgressBar {}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for ChunkProgressBar
where
    Renderer: renderer::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(&mut self, tree: &mut Tree, _r: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Length::Fill, self.height);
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
        let count = self.chunks.len().max(1);
        let gap = if count > 1 { 3.0 } else { 0.0 };
        let seg_w = ((bounds.width - gap * (count - 1) as f32) / count as f32).max(2.0);

        for (idx, chunk) in self.chunks.iter().enumerate() {
            let x = bounds.x + idx as f32 * (seg_w + gap);
            let seg_bounds = Rectangle {
                x,
                y: bounds.y,
                width: seg_w,
                height: bounds.height,
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: seg_bounds,
                    border: Border {
                        radius: 2.0.into(),
                        ..Border::default()
                    },
                    shadow: Shadow::default(),
                    snap: true,
                },
                Background::Color(self.track_color),
            );

            let prog = chunk.progress();
            let fill_w = (seg_w * prog).round();
            if fill_w > 0.5 {
                let color = if chunk.completed {
                    self.done_color
                } else {
                    self.active_color
                };
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            width: fill_w,
                            ..seg_bounds
                        },
                        border: Border {
                            radius: 2.0.into(),
                            ..Border::default()
                        },
                        shadow: Shadow::default(),
                        snap: true,
                    },
                    Background::Color(color),
                );
            }
        }
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer: renderer::Renderer + 'a> From<ChunkProgressBar>
    for Element<'a, Message, Theme, Renderer>
{
    fn from(p: ChunkProgressBar) -> Self {
        iced::widget::Widget::boxed(p)
    }
}
