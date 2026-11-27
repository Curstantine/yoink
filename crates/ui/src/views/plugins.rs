use std::collections::BTreeMap;

use iced::widget::{column, container, pick_list, row, scrollable, text_input, toggler, Space, Widget};
use iced::{Alignment, Element, Length};

use crate::message::Message;
use component::{badge, button, icons, styles, text};
use plugin::PluginSnapshot;
use theme::ThemeConfig;
use yoink_plugin_sdk::{PluginConfigEntry, SettingKind, SettingValue};

pub fn view<'a>(
    theme_cfg: &'a ThemeConfig,
    font: impl Into<font::Font>,
    plugins: &'a [PluginSnapshot],
    configs: &'a BTreeMap<String, PluginConfigEntry>,
    test_url: &'a str,
    test_result: Option<&'a str>,
) -> Element<'a, Message> {
    let font = font.into();

    let header = row![
        column![
            text(font, "Site Plugins")
                .size(font.px(18.0))
                .color(theme_cfg.text),
            text(
                font,
                "Built-in hoster plugins and custom TOML rules from the plugins directory."
            )
            .size(font.px(11.5))
            .color(theme_cfg.text_muted),
        ]
        .spacing(3),
        Space::new().width(Length::Fill),
    ]
    .align_y(Alignment::Center);

    let probe_bar = container(
        column![
            row![
                text_input("Test any URL against enabled plugins...", test_url)
                    .on_input(Message::PluginTestUrlChanged)
                    .on_submit(Message::PluginTestProbe)
                    .padding([6, 10])
                    .size(font.px(12.0))
                    .width(Length::Fill)
                    .style(styles::search_input_style(theme_cfg)),
                button(
                    text(font, "Test URL")
                        .size(font.px(11.5))
                        .color(theme_cfg.background),
                )
                .padding([6, 14])
                .style(styles::primary_button(theme_cfg))
                .on_press(Message::PluginTestProbe),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            if let Some(res) = test_result {
                text(font, res).size(font.px(11.5)).color(theme_cfg.primary).boxed()
            } else {
                Space::new().height(0).boxed()
            }
        ]
        .spacing(8),
    )
    .padding(12)
    .width(Length::Fill)
    .style(styles::card_container(theme_cfg));

    let mut cards = column![].spacing(10);
    for snap in plugins {
        let plugin_id = snap.meta.id.clone();
        let entry_cfg = configs.get(&plugin_id);

        let mut domain_row = row![].spacing(4);
        for d in &snap.meta.domains {
            domain_row = domain_row.push(badge(theme_cfg, font, d.clone(), theme_cfg.accent));
        }

        let mut card_col = column![
            row![
                icons::icon(icons::PLUG_SVG, 15.0, theme_cfg.primary),
                column![
                    row![
                        text(font, snap.meta.name.clone())
                            .size(font.px(13.0))
                            .color(theme_cfg.text),
                        Space::new().width(6),
                        badge(theme_cfg, font, format!("v{}", snap.meta.version), theme_cfg.text_muted),
                        if snap.meta.supports_folders {
                            badge(theme_cfg, font, "Folders", theme_cfg.success)
                        } else {
                            Space::new().width(0).boxed()
                        },
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    text(font, snap.meta.description.clone())
                        .size(font.px(11.0))
                        .color(theme_cfg.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                domain_row,
                Space::new().width(8),
                toggler(snap.enabled)
                    .on_toggle({
                        let pid = plugin_id.clone();
                        move |v| Message::TogglePlugin(pid.clone(), v)
                    })
                    .size(16)
                    .style(styles::toggler_style(theme_cfg)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .boxed(),
        ]
        .spacing(10);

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
                        .size(15)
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
                        .padding([5, 8])
                        .size(font.px(11.5))
                        .width(Length::Fixed(260.0))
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
                        .padding([5, 8])
                        .size(font.px(11.5))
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
                        .text_size(font.px(11.5))
                    .style(styles::pick_list_style(theme_cfg))
                    .menu_style(styles::menu_style(theme_cfg))
                    .boxed()
                }
            };

            card_col = card_col.push(
                row![
                    column![
                        text(font, opt.label.clone())
                            .size(font.px(11.5))
                            .color(theme_cfg.text),
                        if let Some(ref desc) = opt.description {
                            text(font, desc.clone())
                                .size(font.px(10.5))
                                .color(theme_cfg.text_muted)
                                .boxed()
                        } else {
                            Space::new().height(0).boxed()
                        }
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    control,
                ]
                .align_y(Alignment::Center)
                .boxed(),
            );
        }

        cards = cards.push(
            container(card_col)
                .padding(14)
                .width(Length::Fill)
                .style(styles::card_container(theme_cfg)),
        );
    }

    column![
        header,
        probe_bar,
        scrollable(cards)
            .style(styles::scrollable_style(theme_cfg))
            .height(Length::Fill),
    ]
    .spacing(12)
    .padding(16)
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}
