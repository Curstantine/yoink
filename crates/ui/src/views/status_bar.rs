use iced::widget::{Widget, row};
use iced::{Alignment, Element, Length};

use cadence_component::{
    Sparkline, StatusBar as CadenceStatusBar, activity_indicator, chip_with_icon, icons, text,
};
use cadence_font::Font;
use cadence_theme::ThemeConfig;

use model::{DownloadPackage, DownloadStatus, format_speed};

use crate::message::Message;

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<Font>,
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
        right = right.push(activity_indicator(theme_cfg, font, label));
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
            Sparkline::new(
                speed_history.to_vec(),
                theme_cfg.slider_active_color(),
                theme_cfg.slider_rail_color(),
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

    CadenceStatusBar::view(theme_cfg, left.boxed(), Some(right.boxed()))
}
