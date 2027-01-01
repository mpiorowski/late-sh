use crate::app::common::text_layout;

use late_core::models::marketplace::{
    AQUARIUM_MAX_OWNED_PER_SPECIES, BONSAI_CONSUMABLE_ITEM_KIND, CHAT_CONSUMABLE_ITEM_KIND,
    TankStockKind,
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

use late_core::models::rental::{TITLE_MAX_LEN, duration_label, duration_tag};
use late_core::models::username_effect::UsernameEffect;

use chrono::{NaiveDate, Utc};

use crate::app::{
    common::markdown::wrap_plain_line,
    common::theme,
    common::username_effect::{resolve, styled_name_spans},
    hub::aquarium::creature::{CreatureDef, load_default_creatures},
    hub::aquarium::state::{AquariumCare, SproutStatus},
};

use super::{
    catalog::{CompanionSection, ShopCategory},
    state::{
        CustomGradientField, PendingCustomTitle, PendingRoomEffect, PendingUsernameEffect,
        ShopState,
    },
    svc::ShopCatalogItem,
};

use std::sync::OnceLock;

pub(crate) fn draw(frame: &mut Frame, area: Rect, state: &ShopState, care: &AquariumCare) {
    let sections = Layout::vertical([
        Constraint::Length(1), // heading
        Constraint::Length(1), // breathing
        Constraint::Length(1), // categories
        Constraint::Length(1), // breathing
        Constraint::Min(8),    // body
        Constraint::Length(1), // footer
    ])
    .split(area);

    frame.render_widget(Paragraph::new(section_heading("Shop")), sections[0]);
    draw_categories(frame, sections[2], state);
    draw_body(frame, sections[4], state, care);
    draw_footer(frame, sections[5], state);
    if let Some(pending) = state.pending_room_effect() {
        draw_room_effect_confirm(frame, area, pending);
    }
    if let Some(pending) = state.pending_username_effect() {
        draw_username_effect_confirm(frame, area, pending);
    }
    if let Some(pending) = state.pending_custom_title() {
        draw_custom_title_prompt(frame, area, pending);
    }
}

fn draw_categories(frame: &mut Frame, area: Rect, state: &ShopState) {
    let mut spans = vec![Span::raw("  ")];
    let mut rects = [Rect::new(0, 0, 0, 0); ShopCategory::ALL.len()];
    let mut cursor_x = area.x.saturating_add(2);
    for (index, category) in ShopCategory::ALL.iter().copied().enumerate() {
        let selected = index == state.selected_category_index();
        let style = if selected {
            Style::default()
                .fg(theme::AMBER_GLOW())
                .bg(theme::BG_HIGHLIGHT())
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::TEXT_DIM())
        };
        let label = format!(" {} ", category.label());
        let width = text_layout::width(&label) as u16;
        rects[index] = Rect::new(cursor_x, area.y, width, area.height.min(1));
        spans.push(Span::styled(label, style));
        spans.push(Span::raw(" "));
        cursor_x = cursor_x.saturating_add(width).saturating_add(1);
    }
    state.set_category_rects(rects);
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_body(frame: &mut Frame, area: Rect, state: &ShopState, care: &AquariumCare) {
    let columns = Layout::horizontal([
        Constraint::Percentage(45),
        Constraint::Length(1), // Keep list actions separate from detail labels.
        Constraint::Fill(1),
    ])
    .split(area);
    let today = Utc::now().date_naive();
    draw_item_list(frame, columns[0], state, care.sprout_status_on(today));
    draw_item_detail(frame, columns[2], state, state.selected_item(), care, today);
}

fn draw_item_list(frame: &mut Frame, area: Rect, state: &ShopState, sprout: SproutStatus) {
    let items = state.visible_items();
    if items.is_empty() {
        state.set_item_rects(Vec::new());
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    "no items here yet",
                    Style::default().fg(theme::TEXT_FAINT()),
                ),
            ])),
            area,
        );
        return;
    }

    let category = state.selected_category();
    let rows = item_list_rows(category, &items);
    let selected_row = rows
        .iter()
        .position(
            |row| matches!(row, ItemListRow::Item { index, .. } if *index == state.selected_index()),
        )
        .unwrap_or(state.selected_index());
    let height = area.height.max(1) as usize;
    let start = visible_window_start(selected_row, rows.len(), height);
    let lines = rows
        .iter()
        .skip(start)
        .take(height)
        .map(|row| match row {
            ItemListRow::Section(label) => section_row(label),
            ItemListRow::Item { index, item } => item_row(
                category,
                *index == state.selected_index(),
                item,
                state,
                sprout,
            ),
        })
        .collect::<Vec<_>>();
    let mut item_rects = Vec::new();
    for (i, row) in rows.iter().skip(start).take(height).enumerate() {
        if let ItemListRow::Item { index, .. } = row {
            let rect = Rect::new(area.x, area.y + i as u16, area.width, 1);
            item_rects.push((rect, *index));
        }
    }
    state.set_item_rects(item_rects);
    frame.render_widget(Paragraph::new(lines), area);
}

enum ItemListRow<'a> {
    Section(&'static str),
    Item {
        index: usize,
        item: &'a ShopCatalogItem,
    },
}

/// The list rows for one tab: every item, with a section label wherever the
/// tab groups its items. `items` arrive in `ShopState::visible_items` order,
/// which already clusters each group, so a label opens each run of items
/// whose section differs from the row above.
fn item_list_rows<'a>(
    category: ShopCategory,
    items: &[&'a ShopCatalogItem],
) -> Vec<ItemListRow<'a>> {
    let section_label: fn(&ShopCatalogItem) -> &'static str = match category {
        ShopCategory::Chat => chat_section_label,
        ShopCategory::Badges => badge_section_label,
        ShopCategory::Ultimates => ultimates_section_label,
        ShopCategory::Companions => companion_section_label,
        ShopCategory::Flags => {
            return items
                .iter()
                .enumerate()
                .map(|(index, item)| ItemListRow::Item { index, item })
                .collect();
        }
    };

    let mut rows = Vec::with_capacity(items.len() + 3);
    let mut current_section = None;
    for (index, item) in items.iter().enumerate() {
        let section = section_label(item);
        if current_section != Some(section) {
            rows.push(ItemListRow::Section(section));
            current_section = Some(section);
        }
        rows.push(ItemListRow::Item { index, item });
    }
    rows
}

/// The Chat tab's three groups, in the order `visible_items` sorts them: the
/// name colors, the title, then the room consumable (Room Bump).
fn chat_section_label(item: &ShopCatalogItem) -> &'static str {
    if item.is_username_effect() {
        "Name effects"
    } else if item.is_title_rental() {
        "Title"
    } else {
        "Room"
    }
}

/// The top tab sells two unrelated things at the top two price bands: a
/// permanent glyph that does nothing, and a spell that repaints the server.
/// Nobody should have to read the price to tell them apart.
fn ultimates_section_label(item: &ShopCatalogItem) -> &'static str {
    if item.is_milestone_badge() {
        "Burn milestones"
    } else {
        "Ultimate spells"
    }
}

/// The Companions tab in `CompanionSection` order: the bonsai
/// shield, the tank and its shield, what the tank grows on its own, the
/// plants, then the fish.
fn companion_section_label(item: &ShopCatalogItem) -> &'static str {
    CompanionSection::of(item).label()
}

fn badge_section_label(item: &ShopCatalogItem) -> &'static str {
    match item.badge_tier.as_deref() {
        Some("premium") => "Premium",
        Some("basic") => "Basic",
        _ => "Other",
    }
}

fn visible_window_start(selected_index: usize, item_count: usize, height: usize) -> usize {
    if item_count <= height {
        return 0;
    }

    let half_height = height / 2;
    selected_index
        .saturating_sub(half_height)
        .min(item_count.saturating_sub(height))
}

fn draw_item_detail(
    frame: &mut Frame,
    area: Rect,
    state: &ShopState,
    item: Option<&ShopCatalogItem>,
    care: &AquariumCare,
    today: NaiveDate,
) {
    let Some(item) = item else {
        return;
    };
    let sprout = care.sprout_status_on(today);

    let chat_effect_active =
        item.item_kind == CHAT_CONSUMABLE_ITEM_KIND && chat_consumable_active(item, state);
    let effect_active = username_effect_active(item, state);
    let action = if item.is_username_effect() {
        if effect_active {
            "active"
        } else {
            "pick a style"
        }
    } else if item.is_custom_title() {
        if !state.custom_titles_available() {
            "unavailable"
        } else if rental_active(item, state) {
            "active"
        } else {
            "write your own"
        }
    } else if item.is_badge_rental() || item.is_title_rental() {
        if rental_active(item, state) {
            "active"
        } else {
            "rent"
        }
    } else if item.is_consumable() {
        consumable_action_label(item, Some(chat_consumable_active(item, state)))
    } else if item.is_sprout() {
        match sprout {
            SproutStatus::Standing { .. } => "on the floor",
            SproutStatus::Rooting => "rooting",
            SproutStatus::Bare { .. } => "bare floor",
        }
    } else if item.is_welcome_fish() {
        "with the tank"
    } else if item.is_aquarium_plant() {
        "buy plant"
    } else if item.is_aquarium_fish() {
        "buy fish"
    } else if item.owned {
        "unlocked"
    } else if item.is_ultimate_spell() {
        "buy spell"
    } else if item.is_milestone_badge() {
        "burn chips"
    } else {
        "buy"
    };
    let status = if chat_effect_active
        || rental_active(item, state)
        || (item.owned && !item.is_consumable() && !item.is_rental())
        || (item.is_sprout() && matches!(sprout, SproutStatus::Standing { .. }))
    {
        Style::default()
            .fg(theme::SUCCESS())
            .add_modifier(Modifier::BOLD)
    } else if item.is_welcome_fish()
        || item.is_sprout()
        || (item.is_custom_title() && !state.custom_titles_available())
    {
        Style::default()
            .fg(theme::TEXT_DIM())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme::AMBER())
    };

    // The description wraps to the pane: the fish detail is drawn without
    // paragraph wrapping (its art sits under a fixed-height info block),
    // so the rows are wrapped here and counted.
    let description_width = area.width.saturating_sub(2).max(1) as usize;
    let mut lines = vec![section_heading(&item_detail_title(item)), Line::from("")];
    lines.extend(
        wrap_plain_line(
            &if item.is_badge_rental() {
                crate::app::common::emoji::badge_presentation(&item.description)
            } else {
                std::borrow::Cow::Borrowed(item.description.as_str())
            },
            description_width,
        )
        .into_iter()
        .map(|row| {
            Line::from(vec![
                Span::raw("  "),
                Span::styled(row, Style::default().fg(theme::TEXT_DIM())),
            ])
        }),
    );
    lines.extend([
        Line::from(""),
        Line::from(vec![
            Span::raw("  price  "),
            if item.is_sprout() {
                Span::styled("grows on its own", Style::default().fg(theme::TEXT_DIM()))
            } else if item.is_welcome_fish() {
                Span::styled("free with the tank", Style::default().fg(theme::TEXT_DIM()))
            } else {
                Span::styled(
                    format!("{} chips", item.price_chips),
                    Style::default()
                        .fg(theme::AMBER())
                        .add_modifier(Modifier::BOLD),
                )
            },
        ]),
        Line::from(vec![Span::raw("  state  "), Span::styled(action, status)]),
    ]);
    if item.owned
        && item.quantity > 0
        && item.item_kind != CHAT_CONSUMABLE_ITEM_KIND
        && !item.is_rental()
    {
        lines.push(Line::from(vec![
            Span::raw("  owned  "),
            Span::styled(
                item.quantity.to_string(),
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]));
    }
    if item.is_username_effect() {
        if let Some(active) = state
            .active_username_effect()
            .filter(|_| username_effect_active(item, state))
        {
            let mut style_line = vec![Span::raw("  style  ")];
            style_line.extend(styled_name_spans(
                username_effect_option_label(active.effect),
                resolve(active.effect, 0),
                Style::default().add_modifier(Modifier::BOLD),
            ));
            style_line.push(Span::styled(
                format!("   {}", remaining_label(active.ends_at, chrono::Utc::now())),
                Style::default().fg(theme::TEXT_DIM()),
            ));
            lines.push(Line::from(style_line));
        }
        lines.push(Line::from(vec![
            Span::raw("  lasts  "),
            Span::styled(
                format!(
                    "{}; the same style again adds its time, another replaces it",
                    duration_label(item.rental_duration())
                ),
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]));
    }
    if item.is_badge_rental() || item.is_title_rental() {
        let slot_word = if item.is_title_rental() {
            "title"
        } else if item.is_flag_badge() {
            "flag"
        } else {
            "badge"
        };
        if let Some(active) = active_rental_for_item(item, state) {
            lines.push(Line::from(vec![
                Span::raw("  worn   "),
                Span::styled(
                    if item.is_badge_rental() {
                        crate::app::common::emoji::badge_presentation(&active.label).into_owned()
                    } else {
                        active.label.clone()
                    },
                    Style::default()
                        .fg(theme::SUCCESS())
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("   {}", remaining_label(active.ends_at, chrono::Utc::now())),
                    Style::default().fg(theme::TEXT_DIM()),
                ),
            ]));
        }
        lines.push(Line::from(vec![
            Span::raw("  lasts  "),
            Span::styled(
                format!(
                    "{}; the same {slot_word} again adds its time, another replaces it",
                    duration_label(item.rental_duration())
                ),
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]));
        if item.is_custom_title() {
            lines.push(Line::from(vec![
                Span::raw("  write  "),
                Span::styled(
                    match state.custom_titles_available() {
                        true => format!(
                            "up to {TITLE_MAX_LEN} characters, screened before you are charged"
                        ),
                        false => "the house screen is offline, nothing to sell".to_string(),
                    },
                    Style::default().fg(theme::TEXT_DIM()),
                ),
            ]));
        }
    }
    if item.is_consumable() {
        lines.push(Line::from(vec![
            Span::raw("  use    "),
            Span::styled(
                consumable_use_hint(item),
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]));
        if let Some(effect) = &item.effect_kind {
            lines.push(Line::from(vec![
                Span::raw("  effect "),
                Span::styled(effect.clone(), Style::default().fg(theme::TEXT_DIM())),
            ]));
        }
        if item.requires_room {
            lines.push(Line::from(vec![
                Span::raw("  target "),
                Span::styled("current room", Style::default().fg(theme::TEXT_DIM())),
            ]));
        }
        if item.is_bonsai_decay_shield() || item.is_aquarium_shield() {
            let live_until = if item.is_aquarium_shield() {
                state.active_aquarium_shield().map(|shield| shield.ends_at)
            } else {
                state
                    .active_bonsai_decay_protection()
                    .map(|protection| protection.ends_at)
            };
            if let Some(ends_at) = live_until {
                lines.push(Line::from(vec![
                    Span::raw("  shield "),
                    Span::styled(
                        format!(
                            "protected, {}",
                            remaining_label(ends_at, chrono::Utc::now())
                        ),
                        Style::default()
                            .fg(theme::SUCCESS())
                            .add_modifier(Modifier::BOLD),
                    ),
                ]));
            }
            lines.push(Line::from(vec![
                Span::raw("  lasts  "),
                Span::styled(
                    "14 days, stacks with any remaining shield time",
                    Style::default().fg(theme::TEXT_DIM()),
                ),
            ]));
        }
    }
    if item.is_sprout() {
        let dim = Style::default().fg(theme::TEXT_DIM());
        let plants_full =
            state.tank_stock_in_water(TankStockKind::Plant) >= TankStockKind::Plant.water_cap();
        let floor = match sprout {
            SproutStatus::Standing { .. } | SproutStatus::Rooting if plants_full => {
                format!(
                    "it will wither: {} plants in the tank, park one to let it root",
                    TankStockKind::Plant.water_cap()
                )
            }
            SproutStatus::Standing { days_to_root: 1 } => {
                "last day to cut it; tomorrow it roots as one of the plants".to_string()
            }
            SproutStatus::Standing { days_to_root } => {
                format!("{days_to_root} days to cut it, then it roots as one of the plants")
            }
            SproutStatus::Rooting => "rooting as one of the plants, one moment".to_string(),
            SproutStatus::Bare {
                days_to_next: Some(0),
            } => "the next sprout comes up today".to_string(),
            SproutStatus::Bare {
                days_to_next: Some(1),
            } => "the next sprout comes up tomorrow".to_string(),
            SproutStatus::Bare {
                days_to_next: Some(days),
            } => format!("the next sprout comes up in {days} days"),
            SproutStatus::Bare { days_to_next: None } => "one comes up every 14 days".to_string(),
        };
        lines.push(Line::from(vec![
            Span::raw("  floor  "),
            Span::styled(floor, dim),
        ]));
        lines.push(Line::from(vec![
            Span::raw("  keys   "),
            Span::styled(
                "- cuts the sprout; nothing to buy or add, it comes up on its own",
                dim,
            ),
        ]));
    } else if let Some(kind) = item.tank_stock_kind() {
        if let Some(size) = &item.aquarium_size {
            lines.push(Line::from(vec![
                Span::raw("  size   "),
                Span::styled(size.clone(), Style::default().fg(theme::TEXT_DIM())),
            ]));
        }
        lines.push(Line::from(vec![
            Span::raw("  active "),
            Span::styled(
                format!("{}", item.active_quantity),
                Style::default().fg(theme::SUCCESS()),
            ),
            Span::styled(
                format!(" / {} owned", item.quantity),
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]));
        lines.push(Line::from(vec![
            Span::raw("  tank   "),
            Span::styled(
                match kind {
                    TankStockKind::Fish => {
                        format!(
                            "max {} fish in the tank, {AQUARIUM_MAX_OWNED_PER_SPECIES} owned of each",
                            kind.water_cap()
                        )
                    }
                    TankStockKind::Plant => format!(
                        "max {} plants in the tank, {AQUARIUM_MAX_OWNED_PER_SPECIES} owned of each; plants never die",
                        kind.water_cap()
                    ),
                },
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]));
        if item.is_welcome_fish() {
            let dim = Style::default().fg(theme::TEXT_DIM());
            let fed_days = care.fed_days_to_next_fry_on(today);
            let water_full =
                state.tank_stock_in_water(TankStockKind::Fish) >= TankStockKind::Fish.water_cap();
            lines.push(Line::from(vec![
                Span::raw("  next   "),
                Span::styled(
                    match fed_days {
                        _ if water_full => format!(
                            "no room for a fry: {} fish in the tank, park one to make room",
                            TankStockKind::Fish.water_cap()
                        ),
                        1 => "a fry hatches at the next meal".to_string(),
                        days => format!("a fry hatches after {days} more straight fed days"),
                    },
                    dim,
                ),
            ]));
            if let Some((creature, days)) = care.fry_growing_on(today) {
                lines.push(Line::from(vec![
                    Span::raw("  small  "),
                    Span::styled(
                        match days {
                            1 => format!("the {creature} fry grows up tomorrow"),
                            days => format!("the {creature} fry grows up in {days} days"),
                        },
                        dim,
                    ),
                ]));
            }
        }
        let keys = if item.is_welcome_fish() {
            "+/- adds/removes your fry from the tank; fry only breed, one per streak"
        } else {
            match kind {
                TankStockKind::Fish => {
                    "Enter buys another; +/- adds/removes owned fish from the tank"
                }
                TankStockKind::Plant => {
                    "Enter buys another; +/- adds/removes owned plants from the tank"
                }
            }
        };
        lines.push(Line::from(vec![
            Span::raw("  keys   "),
            Span::styled(keys, Style::default().fg(theme::TEXT_DIM())),
        ]));
    }
    if let Some(uses) = item.remaining_uses {
        lines.push(Line::from(vec![
            Span::raw("  uses   "),
            Span::styled(uses.to_string(), Style::default().fg(theme::TEXT_DIM())),
        ]));
    }
    if let Some(slot) = &item.slot {
        lines.push(Line::from(vec![
            Span::raw("  slot   "),
            Span::styled(slot.clone(), Style::default().fg(theme::TEXT_DIM())),
        ]));
    }
    let preview = aquarium_preview_lines(item, area.width);
    if preview.is_empty() {
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), area);
        return;
    }

    let info_height = lines.len().min(area.height as usize) as u16;
    let sections =
        Layout::vertical([Constraint::Length(info_height), Constraint::Min(0)]).split(area);
    frame.render_widget(Paragraph::new(lines), sections[0]);

    if sections[1].height > 0 {
        frame.render_widget(Paragraph::new(preview), sections[1]);
    }
}

fn aquarium_preview_lines(item: &ShopCatalogItem, width: u16) -> Vec<Line<'static>> {
    let Some(creature_name) = item.aquarium_creature.as_deref() else {
        return Vec::new();
    };
    let Some(def) = aquarium_creature_def(creature_name) else {
        return Vec::new();
    };
    let variant = def.best_variant(1, 0, 0);
    let preview_width = width.saturating_sub(2) as usize;
    if preview_width == 0 {
        return Vec::new();
    }

    let mut lines = vec![Line::from("")];
    lines.extend(variant.art.iter().map(|line| {
        Line::from(vec![
            Span::raw("  "),
            Span::styled(
                text_layout::clip(line, preview_width),
                Style::default().fg(theme::BORDER_ACTIVE()),
            ),
        ])
    }));
    lines
}

fn aquarium_creature_def(name: &str) -> Option<&'static CreatureDef> {
    static CREATURES: OnceLock<Vec<CreatureDef>> = OnceLock::new();
    CREATURES
        .get_or_init(|| {
            load_default_creatures().unwrap_or_else(|error| {
                tracing::warn!(?error, "aquarium creature defs failed to load");
                Vec::new()
            })
        })
        .iter()
        .find(|def| def.name == name)
}

fn draw_footer(frame: &mut Frame, area: Rect, state: &ShopState) {
    let selected = state.selected_item();
    let enter_label = if selected.is_some_and(|item| item.is_sprout()) {
        "grows on its own"
    } else if selected.is_some_and(|item| item.is_welcome_fish()) {
        "with the tank"
    } else if selected.is_some_and(|item| item.is_tank_stock()) {
        "buy one"
    } else if selected.is_some_and(|item| item.is_username_effect()) {
        "pick style"
    } else if selected.is_some_and(|item| item.is_custom_title()) {
        "write title"
    } else if selected.is_some_and(|item| item.is_badge_rental() || item.is_title_rental()) {
        "rent"
    } else if let Some(item) = selected.filter(|item| item.is_consumable()) {
        consumable_footer_label(item)
    } else if selected.is_some_and(|item| item.owned) {
        "unlocked"
    } else {
        "buy"
    };
    let key = Style::default().fg(theme::AMBER_DIM());
    let text = Style::default().fg(theme::TEXT_DIM());
    let mut spans = vec![
        Span::raw("  "),
        Span::styled("j/k", key),
        Span::styled(" select  ", text),
        Span::styled("PgUp/Dn", key),
        Span::styled(" page  ", text),
        Span::styled("h/l", key),
        Span::styled(" subtab  ", text),
        Span::styled("Enter", key),
        Span::styled(format!(" {enter_label}"), text),
    ];
    if selected.is_some_and(|item| item.is_sprout()) {
        spans.extend([Span::styled("  -", key), Span::styled(" cut", text)]);
    } else if selected.is_some_and(|item| item.is_tank_stock()) {
        spans.extend([Span::styled("  +/-", key), Span::styled(" active", text)]);
    }
    if selected.is_some_and(|item| item.is_tank_stock()) {
        spans.extend([
            Span::styled("  by ", text),
            Span::styled("github.com/mevanlc/reefs", key),
        ]);
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_room_effect_confirm(frame: &mut Frame, area: Rect, pending: &PendingRoomEffect) {
    let popup = centered_rect(58, 10, area);
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .title(" Confirm Room Effect ")
        .title_style(
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()))
        .style(Style::default().bg(theme::BG_CANVAS()));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let mut lines = vec![
        Line::from(vec![
            Span::raw("  activate "),
            Span::styled(
                pending.item_name.clone(),
                Style::default()
                    .fg(theme::AMBER_GLOW())
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::raw("  room     "),
            Span::styled(
                pending.room_label.clone(),
                Style::default()
                    .fg(theme::SUCCESS())
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::raw("  price    "),
            Span::styled(
                format!("{} chips", pending.price_chips),
                Style::default().fg(theme::AMBER()),
            ),
        ]),
    ];
    if let Some(effect_kind) = &pending.effect_kind {
        lines.push(Line::from(vec![
            Span::raw("  effect   "),
            Span::styled(effect_kind.clone(), Style::default().fg(theme::TEXT_DIM())),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled("Enter/y", Style::default().fg(theme::AMBER_DIM())),
        Span::styled(" confirm    ", Style::default().fg(theme::TEXT_DIM())),
        Span::styled("Esc/n", Style::default().fg(theme::AMBER_DIM())),
        Span::styled(" cancel", Style::default().fg(theme::TEXT_DIM())),
    ]));

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme::BG_CANVAS())),
        inner,
    );
}

/// The short label for one pickable style: the color name for glow and
/// gradient swatches, "shimmer" for the animated tier.
fn username_effect_option_label(effect: UsernameEffect) -> &'static str {
    match effect {
        UsernameEffect::Glow(color) => color.slug(),
        UsernameEffect::Gradient(pair) => pair.slug(),
        UsernameEffect::Shimmer => "shimmer",
    }
}

/// Compact remaining-time label for an active effect: "30d left", "17h left",
/// "45m left", "1m left" (floors at one minute so it never reads as already
/// over).
fn remaining_label(
    ends_at: chrono::DateTime<chrono::Utc>,
    now: chrono::DateTime<chrono::Utc>,
) -> String {
    let minutes = (ends_at - now).num_minutes().max(1);
    // Strictly greater than a day, not >=: a 24h-exact remaining duration
    // (the day tier's max) must still read "24h left" rather than flip to
    // "1d left" for the single minute before it drops into the hour tier,
    // otherwise "24h left" is never shown at all post-purchase.
    if minutes > 60 * 24 {
        format!("{}d left", minutes / (60 * 24))
    } else if minutes >= 60 {
        format!("{}h left", minutes / 60)
    } else {
        format!("{minutes}m left")
    }
}

/// True when the user's live username effect is the one this item sells.
fn username_effect_active(item: &ShopCatalogItem, state: &ShopState) -> bool {
    item.is_username_effect()
        && state.active_username_effect().is_some_and(|active| {
            item.username_effect_variant.as_deref() == Some(active.effect.variant_key())
        })
}

/// The live rental filling this item's slot, whichever SKU bought it. Used by
/// the detail pane, which shows what is running rather than what is selected.
fn active_rental_for_item<'a>(
    item: &ShopCatalogItem,
    state: &'a ShopState,
) -> Option<&'a super::svc::ActiveRental> {
    match item {
        item if item.is_title_rental() => state.active_title(),
        item if item.is_flag_badge() => state.active_flag_rental(),
        item if item.is_badge_rental() => state.active_badge_rental(),
        _ => None,
    }
}

/// Whether this exact item is the rental currently running. Badges and titles
/// match on the SKU that bought the live row; a username effect matches on the
/// style family instead, since the buyer picks the color at purchase and any
/// color of that family counts as the tier being active.
fn rental_active(item: &ShopCatalogItem, state: &ShopState) -> bool {
    match item {
        item if item.is_username_effect() => username_effect_active(item, state),
        item if item.is_badge_rental() || item.is_title_rental() => {
            active_rental_for_item(item, state).is_some_and(|active| active.source_sku == item.sku)
        }
        _ => false,
    }
}

fn draw_username_effect_confirm(frame: &mut Frame, area: Rect, pending: &PendingUsernameEffect) {
    let popup = centered_rect(66, 10, area);
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .title(" Pick a Style ")
        .title_style(
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()))
        .style(Style::default().bg(theme::BG_CANVAS()));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    // Each swatch previews in its real colors; the selected one is bracketed.
    let mut style_spans = vec![Span::raw("  style    ")];
    let swatch = |selected: bool| {
        if selected {
            Style::default().add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        }
    };
    for (index, option) in pending.options.iter().copied().enumerate() {
        let selected = index == pending.selected;
        style_spans.push(Span::styled(
            if selected { "[" } else { " " }.to_string(),
            Style::default().fg(theme::AMBER_DIM()),
        ));
        style_spans.extend(styled_name_spans(
            username_effect_option_label(option),
            resolve(option, 0),
            swatch(selected),
        ));
        style_spans.push(Span::styled(
            if selected { "]" } else { " " }.to_string(),
            Style::default().fg(theme::AMBER_DIM()),
        ));
    }
    if let Some(draft) = &pending.custom {
        let selected = pending.custom_selected();
        style_spans.push(Span::styled(
            if selected { "[" } else { " " }.to_string(),
            Style::default().fg(theme::AMBER_DIM()),
        ));
        match draft.effect() {
            Some(effect) => style_spans.extend(styled_name_spans(
                "custom",
                resolve(effect, 0),
                swatch(selected),
            )),
            None => style_spans.push(Span::styled(
                "custom",
                swatch(selected).fg(theme::TEXT_DIM()),
            )),
        }
        style_spans.push(Span::styled(
            if selected { "]" } else { " " }.to_string(),
            Style::default().fg(theme::AMBER_DIM()),
        ));
    }

    let mut lines = vec![
        Line::from(vec![
            Span::raw("  activate "),
            Span::styled(
                pending.item_name.clone(),
                Style::default()
                    .fg(theme::AMBER_GLOW())
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(style_spans),
    ];
    if pending.custom_selected()
        && let Some(draft) = &pending.custom
    {
        let field = |label: &'static str, text: &str, focused: bool| {
            let mut spans = vec![
                Span::styled(label, Style::default().fg(theme::TEXT_DIM())),
                Span::styled(
                    text.to_string(),
                    Style::default()
                        .fg(if focused {
                            theme::TEXT_BRIGHT()
                        } else {
                            theme::TEXT_DIM()
                        })
                        .add_modifier(if focused {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                ),
            ];
            if focused {
                spans.push(Span::styled("█", Style::default().fg(theme::AMBER_GLOW())));
            }
            spans
        };
        let mut colors = vec![Span::raw("  colors   ")];
        colors.extend(field(
            "start ",
            &draft.start,
            draft.focused == CustomGradientField::Start,
        ));
        colors.push(Span::raw("   "));
        colors.extend(field(
            "end ",
            &draft.end,
            draft.focused == CustomGradientField::End,
        ));
        lines.push(Line::from(colors));
    }
    lines.extend([
        Line::from(vec![
            Span::raw("  price    "),
            Span::styled(
                format!("{} chips", pending.price_chips),
                Style::default().fg(theme::AMBER()),
            ),
        ]),
        Line::from(vec![
            Span::raw("  lasts    "),
            Span::styled(
                duration_label(pending.duration_secs),
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]),
        Line::from(""),
    ]);
    if pending.custom_selected() {
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled("Tab", Style::default().fg(theme::AMBER_DIM())),
            Span::styled(" field    ", Style::default().fg(theme::TEXT_DIM())),
            Span::styled("←/→", Style::default().fg(theme::AMBER_DIM())),
            Span::styled(" style    ", Style::default().fg(theme::TEXT_DIM())),
            Span::styled("Enter", Style::default().fg(theme::AMBER_DIM())),
            Span::styled(" buy    ", Style::default().fg(theme::TEXT_DIM())),
            Span::styled("Esc", Style::default().fg(theme::AMBER_DIM())),
            Span::styled(" cancel", Style::default().fg(theme::TEXT_DIM())),
        ]));
    } else {
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled("←/→", Style::default().fg(theme::AMBER_DIM())),
            Span::styled(" style    ", Style::default().fg(theme::TEXT_DIM())),
            Span::styled("Enter/y", Style::default().fg(theme::AMBER_DIM())),
            Span::styled(" buy    ", Style::default().fg(theme::TEXT_DIM())),
            Span::styled("Esc/n", Style::default().fg(theme::AMBER_DIM())),
            Span::styled(" cancel", Style::default().fg(theme::TEXT_DIM())),
        ]));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme::BG_CANVAS())),
        inner,
    );
}

/// The text prompt for a buyer-written title: what they have typed so far, a
/// block cursor, the character budget, and what it costs. The typed text is
/// shown as it will read in chat, `name, <title>`, so the buyer sees the row
/// before they pay for it.
fn draw_custom_title_prompt(frame: &mut Frame, area: Rect, pending: &PendingCustomTitle) {
    let popup = centered_rect(58, 11, area);
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .title(" Write Your Title ")
        .title_style(
            Style::default()
                .fg(theme::AMBER_GLOW())
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme::BORDER_ACTIVE()))
        .style(Style::default().bg(theme::BG_CANVAS()));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let lines = vec![
        Line::from(vec![
            Span::raw("  title    "),
            Span::styled(
                pending.input.clone(),
                Style::default()
                    .fg(theme::TEXT_BRIGHT())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("█", Style::default().fg(theme::AMBER_GLOW())),
        ]),
        Line::from(vec![
            Span::raw("  reads    "),
            Span::styled(
                match pending.trimmed() {
                    "" => "you".to_string(),
                    title => format!("you, {title}"),
                },
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]),
        Line::from(vec![
            Span::raw("  length   "),
            Span::styled(
                format!("{}/{TITLE_MAX_LEN}", pending.len()),
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]),
        Line::from(vec![
            Span::raw("  price    "),
            Span::styled(
                format!("{} chips", pending.price_chips),
                Style::default().fg(theme::AMBER()),
            ),
        ]),
        Line::from(vec![
            Span::raw("  lasts    "),
            Span::styled(
                duration_label(pending.duration_secs),
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]),
        Line::from(vec![
            Span::raw("  screened "),
            Span::styled(
                "refused titles cost nothing",
                Style::default().fg(theme::TEXT_DIM()),
            ),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::raw("  "),
            Span::styled("Enter", Style::default().fg(theme::AMBER_DIM())),
            Span::styled(
                " screen and buy    ",
                Style::default().fg(theme::TEXT_DIM()),
            ),
            Span::styled("Esc", Style::default().fg(theme::AMBER_DIM())),
            Span::styled(" cancel", Style::default().fg(theme::TEXT_DIM())),
        ]),
    ];

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(theme::BG_CANVAS())),
        inner,
    );
}

fn item_row(
    category: ShopCategory,
    selected: bool,
    item: &ShopCatalogItem,
    state: &ShopState,
    sprout: SproutStatus,
) -> Line<'static> {
    let marker = if selected { ">" } else { " " };
    let name_style = if selected {
        Style::default()
            .fg(theme::AMBER_GLOW())
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme::TEXT_BRIGHT())
    };
    let status = if item.is_rental() {
        if rental_active(item, state) {
            "active"
        } else if item.is_custom_title() {
            match state.custom_titles_available() {
                true => "write",
                false => "closed",
            }
        } else if item.is_username_effect() {
            "buy"
        } else {
            "rent"
        }
    } else if item.is_consumable() {
        consumable_row_status(item, state)
    } else if item.is_sprout() {
        match sprout {
            SproutStatus::Standing { .. } => "up",
            SproutStatus::Rooting => "rooting",
            SproutStatus::Bare { .. } => "bare",
        }
    } else if item.is_tank_stock() && item.quantity > 0 {
        "owned"
    } else if item.is_tank_stock() {
        "buy"
    } else if item.owned {
        "owned"
    } else {
        "locked"
    };
    let active_chat_consumable = item.item_kind == CHAT_CONSUMABLE_ITEM_KIND
        && !chat_room_bump_item(item)
        && chat_consumable_active(item, state);
    let status_style = if active_chat_consumable
        || item.equipped
        || rental_active(item, state)
        || bonsai_decay_shield_active(item, state)
        || aquarium_shield_active(item, state)
    {
        Style::default()
            .fg(theme::SUCCESS())
            .add_modifier(Modifier::BOLD)
    } else if item.is_sprout() {
        match sprout {
            SproutStatus::Standing { .. } => Style::default().fg(theme::SUCCESS()),
            SproutStatus::Rooting | SproutStatus::Bare { .. } => {
                Style::default().fg(theme::TEXT_FAINT())
            }
        }
    } else if item.is_consumable() || item.is_rental() {
        Style::default().fg(theme::AMBER())
    } else if item.owned || (item.is_tank_stock() && item.quantity > 0) {
        Style::default().fg(theme::SUCCESS())
    } else if item.is_tank_stock() {
        Style::default().fg(theme::AMBER())
    } else {
        Style::default().fg(theme::TEXT_FAINT())
    };
    let display_name = if category == ShopCategory::Flags && item.is_flag_badge() {
        flag_display_name(item)
    } else if category == ShopCategory::Badges && item.is_chat_badge() {
        let glyph = item.badge_emoji.as_deref().unwrap_or(&item.name);
        let glyph = crate::app::common::emoji::badge_presentation(glyph);
        format!(
            "{}  {}",
            text_layout::fit(&glyph, 2),
            text_layout::fit(&duration_tag(item.rental_duration()), 3),
        )
    } else if item.is_chat_badge() {
        badge_display_name(item)
    } else if item.is_title_rental() {
        format!("{}{}", item.name, rental_tier_suffix(item))
    } else {
        item.name.clone()
    };
    Line::from(vec![
        Span::styled(
            format!("  {marker} "),
            Style::default().fg(theme::AMBER_DIM()),
        ),
        Span::styled(text_layout::pad_right(&display_name, 22), name_style),
        Span::styled(status, status_style),
        Span::styled(
            if item.is_sprout() {
                String::new()
            } else if item.is_tank_stock() {
                format!(" {}/{}", item.active_quantity, item.quantity)
            } else if item.is_consumable()
                && item.item_kind != CHAT_CONSUMABLE_ITEM_KIND
                && item.item_kind != BONSAI_CONSUMABLE_ITEM_KIND
                && item.quantity > 0
            {
                format!(" x{}", item.quantity)
            } else {
                String::new()
            },
            Style::default().fg(theme::TEXT_DIM()),
        ),
    ])
}

fn badge_display_name(item: &ShopCatalogItem) -> String {
    let emoji = item.badge_emoji.as_deref().unwrap_or(&item.name);
    let emoji = crate::app::common::emoji::badge_presentation(emoji);
    format!("{emoji}{}", rental_tier_suffix(item))
}

/// The `  24h` / `  30d` tag that tells a rental's two tiers apart in a list
/// where they otherwise render identically (a badge row is just its emoji, and
/// a title's two tiers share their text).
fn rental_tier_suffix(item: &ShopCatalogItem) -> String {
    if item.is_badge_rental() || item.is_title_rental() {
        format!("  {}", duration_tag(item.rental_duration()))
    } else {
        String::new()
    }
}

fn consumable_action_label(item: &ShopCatalogItem, active: Option<bool>) -> &'static str {
    if chat_room_bump_item(item) {
        "activate"
    } else if item.item_kind == CHAT_CONSUMABLE_ITEM_KIND && active == Some(true) {
        "active"
    } else if item.item_kind == CHAT_CONSUMABLE_ITEM_KIND && item.requires_room {
        "confirm room"
    } else if item.item_kind == CHAT_CONSUMABLE_ITEM_KIND {
        "activate now"
    } else {
        "buy"
    }
}

fn consumable_footer_label(item: &ShopCatalogItem) -> &'static str {
    if item.item_kind == CHAT_CONSUMABLE_ITEM_KIND {
        "activate"
    } else {
        "buy"
    }
}

fn consumable_row_status(item: &ShopCatalogItem, state: &ShopState) -> &'static str {
    if chat_room_bump_item(item) {
        "activate"
    } else if item.item_kind == CHAT_CONSUMABLE_ITEM_KIND && chat_consumable_active(item, state) {
        "active"
    } else if item.item_kind == CHAT_CONSUMABLE_ITEM_KIND && item.requires_room {
        "confirm"
    } else if item.item_kind == CHAT_CONSUMABLE_ITEM_KIND {
        "activate"
    } else if bonsai_decay_shield_active(item, state) || aquarium_shield_active(item, state) {
        "active"
    } else {
        "buy"
    }
}

/// True while the Aquarium Shield's auto feeder is minding the user's tank;
/// same shape as the bonsai's, one running window per user.
fn aquarium_shield_active(item: &ShopCatalogItem, state: &ShopState) -> bool {
    item.is_aquarium_shield() && state.active_aquarium_shield().is_some()
}

/// True when the Bonsai Decay Shield is currently protecting the user's
/// bonsai. Purchases of the shield never decrement a per-purchase stock:
/// every purchase collapses into one running protection window, so this is the only way the shop list row can show
/// whether the shield is actually doing anything right now.
fn bonsai_decay_shield_active(item: &ShopCatalogItem, state: &ShopState) -> bool {
    item.is_bonsai_decay_shield() && state.active_bonsai_decay_protection().is_some()
}

fn chat_room_bump_item(item: &ShopCatalogItem) -> bool {
    item.item_kind == CHAT_CONSUMABLE_ITEM_KIND && item.effect_kind.as_deref() == Some("room_bump")
}

fn chat_consumable_active(item: &ShopCatalogItem, state: &ShopState) -> bool {
    if chat_room_bump_item(item) {
        return false;
    }
    let Some(effect_kind) = item.effect_kind.as_deref() else {
        return false;
    };
    // Every chat consumable is room-targeted. A user-scoped one would need its
    // own active-effect projection into the snapshot before it could show here.
    if !item.requires_room {
        return false;
    }
    state.active_room_effects().values().any(|effects| {
        effects
            .iter()
            .any(|effect| effect.source_sku == item.sku || effect.effect_kind == effect_kind)
    })
}

fn consumable_use_hint(item: &ShopCatalogItem) -> &'static str {
    if item.item_kind == CHAT_CONSUMABLE_ITEM_KIND && item.requires_room {
        "Enter activates it on the selected chat room"
    } else if item.item_kind == CHAT_CONSUMABLE_ITEM_KIND {
        "Enter activates it immediately"
    } else {
        "Enter buys one"
    }
}

fn item_detail_title(item: &ShopCatalogItem) -> String {
    match item {
        item if item.is_flag_badge() => flag_display_name(item),
        item if item.is_badge_rental() => badge_display_name(item),
        item if item.is_title_rental() => {
            format!("{}{}", item.name, rental_tier_suffix(item))
        }
        _ => item.name.clone(),
    }
}

fn flag_display_name(item: &ShopCatalogItem) -> String {
    // A rental's sku is the legacy one plus its tier suffix
    // (`badge_flag_pl_month`), so the tier comes off before the country label
    // and back on as the trailing tag.
    let label = item
        .sku
        .strip_prefix("badge_flag_")
        .map(|suffix| {
            suffix
                .strip_suffix("_month")
                .or_else(|| suffix.strip_suffix("_day"))
                .unwrap_or(suffix)
        })
        .map(flag_label)
        .unwrap_or_else(|| item.name.clone());
    let emoji = item.badge_emoji.as_deref().unwrap_or(&item.name);
    let emoji = crate::app::common::emoji::badge_presentation(emoji);
    format!("{label} {emoji}{}", rental_tier_suffix(item))
}

fn flag_label(sku_suffix: &str) -> String {
    if sku_suffix.len() == 2 && sku_suffix.chars().all(|ch| ch.is_ascii_alphabetic()) {
        sku_suffix.to_ascii_uppercase()
    } else {
        sku_suffix.replace('_', " ")
    }
}

fn section_row(label: &'static str) -> Line<'static> {
    Line::from(vec![
        Span::raw("  "),
        Span::styled(
            label,
            Style::default()
                .fg(theme::TEXT_DIM())
                .add_modifier(Modifier::BOLD),
        ),
    ])
}

fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width.min(area.width),
        height.min(area.height),
    )
}

fn section_heading(title: &str) -> Line<'static> {
    let dim = Style::default().fg(theme::BORDER());
    let accent = Style::default()
        .fg(theme::AMBER())
        .add_modifier(Modifier::BOLD);
    Line::from(vec![
        Span::styled("  -- ", dim),
        Span::styled(title.to_string(), accent),
        Span::styled(" --", dim),
    ])
}

#[cfg(test)]
#[path = "ui_test.rs"]
mod ui_test;
