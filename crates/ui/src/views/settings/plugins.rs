use iced::widget::{Widget, column, container, pick_list, row, text_input, toggler};
use iced::{Alignment, Element, Length};

use cadence_component::{self as component, button, styles, text};
use cadence_font::Font;
use cadence_theme::ThemeConfig;

use yoink_plugin_sdk::{SettingKind, SettingValue};

use crate::message::Message;

use super::*;

pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: Font,
    ctx: &SettingsContext<'a>,
) -> Element<'a, Message> {
    let header = component::settings_header(
        theme_cfg,
        font,
        "Site plugins",
        Some("Built-in hoster plugins and custom TOML rules from the plugins directory"),
    );

    let mut probe_col = column![
        row![
            text_input(
                "Test any URL against enabled plugins...",
                ctx.plugin_test_url
            )
            .on_input(Message::PluginTestUrlChanged)
            .on_submit(Message::PluginTestProbe)
            .padding(INPUT_PADDING)
            .size(font.px(12.0))
            .width(Length::Fill)
            .style(styles::search_input_style(theme_cfg)),
            button(
                text(font, "Test URL")
                    .size(font.px(11.5))
                    .color(theme_cfg.background),
            )
            .padding(BUTTON_PADDING_SM)
            .style(styles::primary_button(theme_cfg))
            .on_press(Message::PluginTestProbe),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    ]
    .spacing(SECTION_SPACING);

    if let Some(res) = ctx.plugin_test_result {
        probe_col = probe_col.push(
            text(font, res)
                .size(font.px(11.5))
                .color(theme_cfg.primary)
                .boxed(),
        );
    }

    let mut page = column![header, probe_col]
        .spacing(PAGE_SPACING)
        .width(Length::Fill);

    for snap in ctx.plugin_snapshots {
        let plugin_id = snap.meta.id.clone();
        let entry_cfg = ctx.cfg.plugins.get(&plugin_id);

        let header_row = row![
            container(
                text(font, snap.meta.description.clone())
                    .size(font.px(12.0))
                    .color(theme_cfg.text_muted),
            )
            .width(Length::Fill),
            toggler(snap.enabled)
                .on_toggle({
                    let pid = plugin_id.clone();
                    move |v| Message::TogglePlugin(pid.clone(), v)
                })
                .size(TOGGLER_SIZE)
                .style(styles::toggler_style(theme_cfg)),
        ]
        .spacing(SPACE_LG)
        .align_y(Alignment::Center)
        .boxed();

        let mut card_col = column![header_row].spacing(SECTION_SPACING);

        for opt in &snap.settings_schema {
            let current_val = entry_cfg
                .and_then(|c| c.settings.get(&opt.key))
                .cloned()
                .unwrap_or_else(|| opt.kind.default_value());

            let control: Element<'a, Message> = match &opt.kind {
                SettingKind::Toggle { .. } => {
                    let b = current_val.as_bool().unwrap_or(false);
                    let pid = plugin_id.clone();
                    let k = opt.key.clone();
                    toggler(b)
                        .on_toggle(move |v| Message::PluginSettingChanged {
                            plugin_id: pid.clone(),
                            key: k.clone(),
                            value: SettingValue::Bool(v),
                        })
                        .size(TOGGLER_SIZE)
                        .style(styles::toggler_style(theme_cfg))
                        .boxed()
                }
                SettingKind::Text {
                    placeholder,
                    secret,
                    ..
                } => {
                    let s = current_val.as_str().unwrap_or("").to_string();
                    let pid = plugin_id.clone();
                    let k = opt.key.clone();
                    text_input(placeholder.as_deref().unwrap_or(""), s)
                        .secure(*secret)
                        .on_input(move |v| Message::PluginSettingChanged {
                            plugin_id: pid.clone(),
                            key: k.clone(),
                            value: SettingValue::String(v),
                        })
                        .padding(INPUT_PADDING)
                        .size(font.px(12.0))
                        .width(Length::Fixed(SETTING_DROPDOWN_WIDTH))
                        .style(styles::search_input_style(theme_cfg))
                        .boxed()
                }
                SettingKind::Number { .. } => {
                    let s = current_val
                        .as_i64()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "0".to_string());
                    let pid = plugin_id.clone();
                    let k = opt.key.clone();
                    text_input("", s)
                        .on_input(move |v| {
                            let parsed = v.trim().parse::<i64>().unwrap_or(0);
                            Message::PluginSettingChanged {
                                plugin_id: pid.clone(),
                                key: k.clone(),
                                value: SettingValue::Integer(parsed),
                            }
                        })
                        .padding(INPUT_PADDING)
                        .size(font.px(12.0))
                        .width(Length::Fixed(100.0))
                        .style(styles::search_input_style(theme_cfg))
                        .boxed()
                }
                SettingKind::Select { options, .. } => {
                    let labels: Vec<String> = options.iter().map(|o| o.label.clone()).collect();
                    let cur_str = current_val.as_str().unwrap_or("");
                    let selected = options
                        .iter()
                        .find(|o| o.value == cur_str)
                        .map(|o| o.label.clone());
                    let opts_owned = options.clone();
                    let pid = plugin_id.clone();
                    let k = opt.key.clone();
                    pick_list(selected, labels, String::to_string)
                        .on_select(move |chosen| {
                            let val = opts_owned
                                .iter()
                                .find(|o| o.label == chosen)
                                .map(|o| o.value.clone())
                                .unwrap_or(chosen);
                            Message::PluginSettingChanged {
                                plugin_id: pid.clone(),
                                key: k.clone(),
                                value: SettingValue::String(val),
                            }
                        })
                        .padding(INPUT_PADDING)
                        .text_size(font.px(12.0))
                        .style(styles::pick_list_style(theme_cfg))
                        .menu_style(styles::menu_style(theme_cfg))
                        .boxed()
                }
            };

            card_col = card_col.push(component::settings_row(
                theme_cfg,
                font,
                opt.label.clone(),
                opt.description.clone().unwrap_or_default(),
                control,
            ));
        }

        page = page.push(component::settings_card(
            theme_cfg,
            font,
            snap.meta.name.clone(),
            card_col.boxed(),
        ));
    }

    page.boxed()
}
