use iced::widget::{Space, Widget, container, row};
use iced::{Alignment, Element, Length};

use crate::message::Message;
use component::{SpeedSparkline, Spinner, chip_with_icon, icons, styles, text};
use model::{DownloadPackage, DownloadStatus, format_speed};
use theme::ThemeConfig;

pub const STATUS_BAR_HEIGHT: f32 = 28.0;

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    packages: &[DownloadPackage],
    speed_history: &[u64],
    speed_limit_enabled: bool,
    speed_limit_kbps: u64,
    clipboard_monitor: bool,
    is_checking_links: bool,
) -> Element<'a, Message> {
    let font = font.into();

    let mut active = 0usize;
    let mut queued = 0usize;
    let mut completed = 0usize;
    let mut extracting = false;
    let mut total_speed = 0u64;

    for pkg in packages {
        for item in &pkg.items {
            match item.status {
                DownloadStatus::Downloading | DownloadStatus::Resolving => {
                    active += 1;
                    total_speed = total_speed.saturating_add(item.speed_bps);
                }
                DownloadStatus::Extracting => {
                    active += 1;
                    extracting = true;
                }
                DownloadStatus::Queued => queued += 1,
                DownloadStatus::Completed | DownloadStatus::Extracted => completed += 1,
                _ => {}
            }
        }
    }

    let left = row![
        text(
            font,
            format!("Active: {active}  •  Queued: {queued}  •  Done: {completed}")
        )
        .size(font.px(11.0))
        .color(theme_cfg.text_muted)
        .boxed(),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let speed_label = if speed_limit_enabled && speed_limit_kbps > 0 {
        format!("Limit: {speed_limit_kbps} KB/s")
    } else {
        "Unlimited".to_string()
    };

    let mut right = row![].spacing(8).align_y(Alignment::Center);

    if is_checking_links || extracting {
        let label = if extracting {
            "Extracting archive..."
        } else {
            "Checking links..."
        };
        right = right.push(
            row![
                Spinner::new(icons::svg_handle(icons::REFRESH_SVG))
                    .size(11.0)
                    .color(theme_cfg.text_muted),
                text(font, label)
                    .size(font.px(11.0))
                    .color(theme_cfg.text_muted),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .boxed(),
        );
    }

    right = right
        .push(chip_with_icon(
            theme_cfg,
            font,
            icons::CLIPBOARD_SVG,
            if clipboard_monitor {
                "Clipboard: On"
            } else {
                "Clipboard: Off"
            },
            clipboard_monitor,
            Message::ToggleClipboardMonitor(!clipboard_monitor),
        ))
        .push(chip_with_icon(
            theme_cfg,
            font,
            icons::SHIELD_SVG,
            speed_label,
            speed_limit_enabled,
            Message::ToggleSpeedLimit(!speed_limit_enabled),
        ))
        .push(
            SpeedSparkline::new(
                speed_history.to_vec(),
                theme_cfg.progress_fill_color(),
                theme_cfg.progress_track_color(),
            )
            .into(),
        )
        .push(
            text(font, format_speed(total_speed))
                .size(font.px(11.5))
                .color(if total_speed > 0 {
                    theme_cfg.primary
                } else {
                    theme_cfg.text_muted
                })
                .width(Length::Fixed(64.0))
                .align_x(iced::alignment::Horizontal::Right)
                .boxed(),
        );

    container(
        row![left, Space::new().width(Length::Fill), right]
            .align_y(Alignment::Center)
            .padding([0, 12])
            .width(Length::Fill)
            .height(Length::Fixed(STATUS_BAR_HEIGHT)),
    )
    .style(styles::status_bar_container(theme_cfg))
    .width(Length::Fill)
    .height(Length::Fixed(STATUS_BAR_HEIGHT))
    .boxed()
}
