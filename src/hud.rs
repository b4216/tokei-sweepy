//! Unslopped declarative HUD builder for Tokei Plugin API v1.
//!
//! Outputs clean, strictly ASCII/Latin-safe JSON matching Tokei's `HudSpec` schema:
//! - Calm hierarchy: recommendation headline -> concise detail -> turn telemetry ->
//!   5-facility chips (only the recommended facility highlighted) -> event choices ->
//!   compact action row.
//! - Zero non-Latin glyphs (no `★` that renders as `?` in Inter Medium).

use serde_json::{json, Value as J};

use crate::engine::{SweepyConfig, UiSnapshot};

/// Sanitize a string to basic printable ASCII (replacing common typography) so Tokei's
/// Latin font never renders `?`.
pub fn clean_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\u{2014}' | '\u{2013}' => out.push('-'),
            '\u{00b7}' | '\u{2022}' => out.push_str(" | "),
            '\u{2192}' => out.push_str("->"),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201c}' | '\u{201d}' => out.push('"'),
            '\u{2026}' => out.push_str("..."),
            '\u{2605}' | '\u{2606}' => out.push('>'),
            c if c.is_ascii() => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

fn mood_label(mood: i64) -> (&'static str, &'static str) {
    match mood {
        5 => ("Great", "good"),
        4 => ("Good", "accent"),
        3 => ("Normal", "text"),
        2 => ("Bad", "warn"),
        1 => ("Awful", "bad"),
        _ => ("--", "dim"),
    }
}

/// Build the declarative HUD JSON payload pushed to `trackside_hud_set_json`.
pub fn build_hud_json(snap: &UiSnapshot, cfg: &SweepyConfig) -> String {
    let visible = cfg.enabled && cfg.show_hud;
    let mut blocks: Vec<J> = Vec::new();

    // 1. Primary recommendation / status headline
    let (headline, head_tone) = if !cfg.enabled {
        ("Disabled".to_string(), "dim")
    } else if snap.brain_status == "no_key" || cfg.api_key.trim().is_empty() {
        ("API key required".to_string(), "warn")
    } else if snap.brain_status == "error" {
        let msg = if snap.advice.headline.is_empty() {
            &snap.brain_detail
        } else {
            &snap.advice.headline
        };
        (clean_ascii(msg), "bad")
    } else if snap.brain_status == "working" {
        ("Thinking...".to_string(), "accent")
    } else if !snap.advice.headline.is_empty() {
        (clean_ascii(&snap.advice.headline), "good")
    } else {
        ("Waiting for turn data".to_string(), "dim")
    };

    blocks.push(json!({
        "type": "header",
        "text": headline,
        "tone": head_tone,
    }));

    // 2. Concise reason / subline (omitted when empty)
    if !snap.advice.subline.trim().is_empty() {
        blocks.push(json!({
            "type": "text",
            "text": clean_ascii(&snap.advice.subline),
            "tone": "dim",
        }));
    }
    for extra in snap.advice.extra_lines.iter().take(2) {
        let line = clean_ascii(extra);
        if !line.is_empty() {
            blocks.push(json!({
                "type": "text",
                "text": line,
                "tone": "text",
            }));
        }
    }

    // 3. Turn telemetry (only when inside an active career)
    let t = &snap.telemetry;
    if t.active {
        blocks.push(json!({ "type": "separator" }));
        let (mood_txt, mood_tone) = mood_label(t.mood);
        let scen = if t.scenario_label.is_empty() {
            String::new()
        } else {
            format!(" | {}", clean_ascii(&t.scenario_label))
        };
        blocks.push(json!({
            "type": "kv",
            "label": "Turn",
            "value": format!("{} | Energy {}/{}{}", t.turn, t.vital, t.max_vital, scen),
            "tone": "text",
        }));
        blocks.push(json!({
            "type": "kv",
            "label": "Mood",
            "value": format!("{mood_txt} | SP {} | Fans {}", t.sp, t.fans),
            "tone": mood_tone,
        }));

        if t.scenario_id == 5 {
            let active_g = if t.gm_active_goddess.is_empty() {
                String::new()
            } else {
                format!(" | {}", clean_ascii(&t.gm_active_goddess))
            };
            blocks.push(json!({
                "type": "kv",
                "label": "Goddesses",
                "value": format!(
                    "R:{} B:{} Y:{} | Frags {}/15{}",
                    t.gm_levels[0], t.gm_levels[1], t.gm_levels[2], t.gm_fragments, active_g
                ),
                "tone": "gold",
            }));
        } else if t.scenario_id == 3 {
            blocks.push(json!({
                "type": "kv",
                "label": "Live",
                "value": format!(
                    "Da:{} Pa:{} Vo:{} Vi:{} Me:{} | Songs {}",
                    t.live_perf[0], t.live_perf[1], t.live_perf[2], t.live_perf[3], t.live_perf[4],
                    t.live_mastered
                ),
                "tone": "pink",
            }));
        }

        // Compact 5-facility strip — only the recommended facility is highlighted.
        let labels = ["SPD", "STA", "POW", "GUT", "WIT"];
        let mut chips = Vec::with_capacity(5);
        for idx in 0..5 {
            let f = &t.facilities[idx];
            let (cur, _cap) = t.stats[idx];
            let fail_s = if f.fail > 0 {
                format!(" {}%", f.fail)
            } else {
                String::new()
            };
            let is_pick = snap.advice.highlight_facility == Some(idx);
            chips.push(json!({
                "text": format!("{} {} ({:+}{})", labels[idx], cur, f.stat, fail_s),
                "tone": if is_pick { "good" } else { "dim" },
                "highlight": is_pick,
            }));
        }
        blocks.push(json!({
            "type": "chips",
            "items": chips,
        }));
    }

    // 4. Active multi-choice event panel
    if let Some(ev) = &snap.event_view {
        blocks.push(json!({ "type": "separator" }));
        blocks.push(json!({
            "type": "header",
            "text": format!("Event: {}", clean_ascii(&ev.title)),
            "tone": "accent",
        }));
        for ch in &ev.choices {
            let is_pick = snap.advice.highlight_choice_slot == Some(ch.slot);
            let prefix = if is_pick { "> " } else { "  " };
            blocks.push(json!({
                "type": "text",
                "text": format!("{prefix}Choice {}: {}", ch.slot, clean_ascii(&ch.summary)),
                "tone": if is_pick { "good" } else { "dim" },
            }));
        }
    }

    // 5. Compact action row
    blocks.push(json!({ "type": "separator" }));
    let ap_on = crate::autoplay::is_enabled();
    let ap_lbl = if ap_on {
        if cfg.autoplay_dry_run {
            "Auto: Dry [F8]"
        } else {
            "Auto: On [F8]"
        }
    } else {
        "Auto: Off [F8]"
    };
    let mode_lbl = if cfg.mode == "parent_farmer" {
        "Mode: Parent"
    } else {
        "Mode: Score"
    };
    let sk_lbl = if cfg.advise_skills {
        "Skills: On"
    } else {
        "Skills: Off"
    };
    blocks.push(json!({
        "type": "buttons",
        "items": [
            { "label": ap_lbl, "action": "toggle_autoplay", "primary": ap_on },
            { "label": "Re-ask", "action": "reask", "primary": !ap_on },
            { "label": "Reset", "action": "reset" },
            { "label": mode_lbl, "action": "toggle_mode" },
            { "label": sk_lbl, "action": "toggle_skills" }
        ]
    }));

    let ap_status = crate::autoplay::status();
    if ap_on || ap_status.starts_with("Paused:") {
        blocks.push(json!({
            "type": "text",
            "text": format!("Auto: {}", clean_ascii(&ap_status)),
            "tone": if ap_on && !cfg.autoplay_dry_run { "good" } else { "warn" },
        }));
    }

    json!({
        "title": "Sweepy Advisor",
        "visible": visible,
        "width": 380,
        "blocks": blocks,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{AdviceSnap, EventChoiceSnap, EventViewSnap, FacilityGain, TelemetrySnap};
    use std::collections::VecDeque;

    fn sample_snap() -> UiSnapshot {
        UiSnapshot {
            brain_status: "ready".into(),
            brain_detail: String::new(),
            advice: AdviceSnap {
                category: "train".into(),
                headline: "Train Speed (rainbow)".into(),
                subline: "Strongest stat gain · low failure risk".into(),
                extra_lines: vec![],
                highlight_facility: Some(0),
                highlight_choice_slot: Some(1),
                action: crate::engine::AdviceAction::None,
            },
            telemetry: TelemetrySnap {
                active: true,
                card_id: 100101,
                support_card_ids: vec![],
                chara_name: "Special Week".into(),
                scenario_id: 5,
                scenario_label: "Grand Masters".into(),
                turn: 24,
                vital: 64,
                max_vital: 100,
                mood: 5,
                sp: 180,
                fans: 25000,
                stats: [(812, 1200), (420, 1200), (500, 1200), (310, 1200), (390, 1200)],
                facilities: [
                    FacilityGain { stat: 28, sp: 10, energy: -21, fail: 0 },
                    FacilityGain { stat: 12, sp: 5, energy: -19, fail: 0 },
                    FacilityGain { stat: 15, sp: 6, energy: -20, fail: 0 },
                    FacilityGain { stat: 10, sp: 5, energy: -22, fail: 0 },
                    FacilityGain { stat: 9, sp: 8, energy: 5, fail: 0 },
                ],
                gm_levels: [2, 1, 1],
                gm_active_goddess: "Blue".into(),
                gm_fragments: 9,
                live_perf: [0; 5],
                live_mastered: 0,
                running_style: 0,
            },
            event_view: Some(EventViewSnap {
                story_id: 100,
                title: "Extra Training ★".into(),
                choices: vec![
                    EventChoiceSnap { slot: 1, summary: "Energy +20".into() },
                    EventChoiceSnap { slot: 2, summary: "SPD +10".into() },
                ],
            }),
            logs: VecDeque::new(),
        }
    }

    #[test]
    fn hud_json_is_valid_ascii_and_highlights_single_facility() {
        let mut cfg = SweepyConfig::default();
        cfg.enabled = true;
        cfg.show_hud = true;
        cfg.api_key = "sk-test".into();

        let raw = build_hud_json(&sample_snap(), &cfg);
        assert!(raw.is_ascii(), "HUD JSON must be ASCII-safe for Inter Medium: {raw}");
        assert!(!raw.contains('\u{2605}'));
        let v: J = serde_json::from_str(&raw).expect("valid JSON");
        assert_eq!(v["visible"], true);
        let blocks = v["blocks"].as_array().expect("blocks array");
        let chips_block = blocks
            .iter()
            .find(|b| b["type"] == "chips")
            .expect("chips block");
        let highlights = chips_block["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["highlight"] == true)
            .count();
        assert_eq!(highlights, 1);
    }

    #[test]
    fn hud_json_respects_opt_in_disabled_default() {
        let cfg = SweepyConfig::default();
        assert!(!cfg.enabled);
        assert!(!cfg.show_hud);
        let raw = build_hud_json(&sample_snap(), &cfg);
        let v: J = serde_json::from_str(&raw).expect("valid JSON");
        assert_eq!(v["visible"], false);
    }
}
