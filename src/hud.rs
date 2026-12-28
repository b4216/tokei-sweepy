//! Compact Sweepy Advisor HUD builder for Tokei Plugin API v2.
//!
//! Outputs clean, strictly ASCII/Latin-safe JSON matching Tokei's `HudSpec` schema:
//! - Solid silk title bar ("Sweepy Advisor")
//! - `hero_grid`: bold vertically centered recommendation headline (+ actionable detail only
//!   when needed) on the left, strictly aligned 2-column button grid on the right.
//! - `panel`: recessed dark box rendered ONLY during multi-choice career events.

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

/// Convert verbose ALL-CAPS engine headlines into short, calm title-case labels.
fn format_headline(raw: &str, subline: &str, highlight_choice: Option<i32>) -> String {
    let up = raw.trim().to_ascii_uppercase();
    if let Some(slot) = highlight_choice {
        if up.starts_with("PICK CHOICE") {
            let lock = if up.contains("[LOCKED]") { " [Locked]" } else { "" };
            return format!("Event: Choice {slot}{lock}");
        }
    }
    match up.as_str() {
        "TRAIN SPEED" => return "Train Speed".into(),
        "TRAIN STAMINA" => return "Train Stamina".into(),
        "TRAIN POWER" => return "Train Power".into(),
        "TRAIN GUTS" => return "Train Guts".into(),
        "TRAIN WIT" => return "Train Wit".into(),
        "SUMMER SPEED" => return "Summer Speed".into(),
        "SUMMER STAMINA" => return "Summer Stamina".into(),
        "SUMMER POWER" => return "Summer Power".into(),
        "SUMMER GUTS" => return "Summer Guts".into(),
        "SUMMER WIT" => return "Summer Wit".into(),
        "REST" => return "Rest".into(),
        "INFIRMARY" => return "Infirmary".into(),
        "RACE" => return "Race".into(),
        "SUMMER REST / OUTING" => return "Summer Rest".into(),
        "RECREATION (SOLO OUTING)" => return "Recreation".into(),
        "PAL / GROUP OUTING" => {
            if let Some(rest) = subline.strip_prefix("Choose Recreation -> ") {
                let target = clean_ascii(rest);
                if !target.is_empty() && !target.to_ascii_lowercase().starts_with("pal /") {
                    return format!("Recreation: {target}");
                }
            }
            return "Pal Outing".into();
        }
        "CONTINUE EVENT" | "CONTINUE EVENT (TAP THROUGH)" => return "Continue Event".into(),
        "START GRAND LIVE CONCERT" => return "Start Concert".into(),
        "ASKING SWEEPY..." => return "Thinking...".into(),
        "FINISH CAREER" => return "Finish Career".into(),
        "PROCEED (SKILL BUY SKIPPED)" => return "Skip Skills".into(),
        "NO SKILLS TO BUY" => return "No Skills to Buy".into(),
        "CONFIRM SKILL EVOLUTION" => return "Confirm Evolution".into(),
        _ => {}
    }

    if let Some(rest) = up.strip_prefix("ENTER RACE: ") {
        let orig = raw.trim().get(12..).unwrap_or(rest);
        return format!("Enter Race: {}", clean_ascii(orig));
    }
    if let Some(rest) = up.strip_prefix("START RACE: ") {
        let orig = raw.trim().get(12..).unwrap_or(rest);
        return format!("Start Race: {}", clean_ascii(orig));
    }
    if let Some(rest) = up.strip_prefix("FINISH RACE: ") {
        let orig = raw.trim().get(13..).unwrap_or(rest);
        return format!("Finish Race: {}", clean_ascii(orig));
    }
    if let Some(rest) = up.strip_prefix("ACTIVATE ") {
        let name = rest
            .split_whitespace()
            .map(|w| {
                let mut chs = w.chars();
                match chs.next() {
                    Some(c) => format!("{}{}", c, chs.as_str().to_ascii_lowercase()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        return format!("Activate {}", clean_ascii(&name));
    }
    clean_ascii(raw)
}

/// Build the compact declarative HUD JSON payload pushed to `trackside_hud_set_json`.
pub fn build_hud_json(snap: &UiSnapshot, cfg: &SweepyConfig) -> String {
    let ap_on = crate::autoplay::is_enabled();
    let ap_status = crate::autoplay::status();
    build_hud_json_inner(snap, cfg, ap_on, &ap_status)
}

fn build_hud_json_inner(
    snap: &UiSnapshot,
    cfg: &SweepyConfig,
    ap_on: bool,
    ap_status: &str,
) -> String {
    let visible = cfg.enabled && cfg.show_hud;
    let mut blocks: Vec<J> = Vec::new();

    // 1. Headline + actionable detail only (empty for normal non-event recommendations)
    let (headline, head_tone, detail) = if !cfg.enabled {
        ("Disabled".to_string(), "dim", String::new())
    } else if snap.brain_status == "no_key" || cfg.api_key.trim().is_empty() {
        (
            "API key required".to_string(),
            "warn",
            "Add key under Plugins -> Sweepy Advisor".to_string(),
        )
    } else if snap.brain_status == "error" {
        let msg = if snap.advice.headline.is_empty() {
            &snap.brain_detail
        } else {
            &snap.advice.headline
        };
        let det = if !snap.brain_detail.is_empty() && snap.brain_detail != *msg {
            clean_ascii(&snap.brain_detail)
        } else {
            String::new()
        };
        (clean_ascii(msg), "bad", det)
    } else if snap.brain_status == "working" {
        ("Thinking...".to_string(), "accent", String::new())
    } else if !snap.advice.headline.is_empty() {
        let hl = format_headline(
            &snap.advice.headline,
            &snap.advice.subline,
            snap.advice.highlight_choice_slot,
        );
        let det = if ap_on || ap_status.starts_with("Paused:") {
            format!("Auto: {}", clean_ascii(&ap_status))
        } else {
            String::new()
        };
        (hl, "good", det)
    } else {
        ("Waiting for turn".to_string(), "dim", String::new())
    };

    let ap_lbl = if ap_on {
        if cfg.autoplay_dry_run {
            "Auto: Dry [F8]"
        } else {
            "Auto: On [F8]"
        }
    } else {
        "Auto [F8]"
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
        "type": "hero_grid",
        "headline": headline,
        "detail": detail,
        "tone": head_tone,
        "buttons": [
            { "label": ap_lbl, "action": "toggle_autoplay", "primary": ap_on },
            { "label": "Re-ask", "action": "reask", "primary": !ap_on },
            { "label": mode_lbl, "action": "toggle_mode" },
            { "label": sk_lbl, "action": "toggle_skills" },
            { "label": "Reset", "action": "reset" }
        ]
    }));

    // 2. Event-only recessed dark box
    if let Some(ev) = &snap.event_view {
        let mut lines = Vec::with_capacity(ev.choices.len());
        for ch in &ev.choices {
            let is_pick = snap.advice.highlight_choice_slot == Some(ch.slot);
            let prefix = if is_pick { "> " } else { "  " };
            lines.push(json!({
                "text": format!("{prefix}Choice {}: {}", ch.slot, clean_ascii(&ch.summary)),
                "tone": if is_pick { "good" } else { "dim" },
            }));
        }
        blocks.push(json!({
            "type": "panel",
            "title": format!("Event: {}", clean_ascii(&ev.title)),
            "title_tone": "accent",
            "lines": lines,
        }));
    }

    json!({
        "title": "Sweepy Advisor",
        "visible": visible,
        "width": 360,
        "blocks": blocks,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{AdviceSnap, EventChoiceSnap, EventViewSnap, FacilityGain, TelemetrySnap};
    use std::collections::VecDeque;

    fn sample_snap(with_event: bool) -> UiSnapshot {
        UiSnapshot {
            brain_status: "ready".into(),
            brain_detail: String::new(),
            advice: AdviceSnap {
                category: if with_event { "event" } else { "train" }.into(),
                headline: if with_event { "PICK CHOICE #2" } else { "TRAIN SPEED" }.into(),
                subline: "Strongest stat gain".into(),
                extra_lines: vec![],
                highlight_facility: if with_event { None } else { Some(0) },
                highlight_choice_slot: if with_event { Some(2) } else { None },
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
                pace_checkpoint: None,
            },
            event_view: if with_event {
                Some(EventViewSnap {
                    story_id: 100,
                    title: "Extra Training \u{2605}".into(),
                    choices: vec![
                        EventChoiceSnap { slot: 1, summary: "Energy +20".into() },
                        EventChoiceSnap { slot: 2, summary: "SPD +10".into() },
                    ],
                })
            } else {
                None
            },
            logs: VecDeque::new(),
        }
    }

    #[test]
    fn hud_json_uses_hero_grid_and_event_panel_only_for_events() {
        let mut cfg = SweepyConfig::default();
        cfg.enabled = true;
        cfg.show_hud = true;
        cfg.api_key = "sk-test".into();

        // Training: hero_grid only, no subtitle, no panel
        let raw_train = build_hud_json_inner(&sample_snap(false), &cfg, false, "");
        assert!(raw_train.is_ascii());
        let vt: J = serde_json::from_str(&raw_train).unwrap();
        let blocks = vt["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["type"], "hero_grid");
        assert_eq!(blocks[0]["headline"], "Train Speed");
        assert_eq!(blocks[0]["detail"], "");
        assert_eq!(blocks[0]["buttons"].as_array().unwrap().len(), 5);

        // Event: hero_grid + recessed panel, ASCII-safe
        let raw_ev = build_hud_json_inner(&sample_snap(true), &cfg, false, "");
        assert!(raw_ev.is_ascii());
        assert!(!raw_ev.contains('\u{2605}'));
        let ve: J = serde_json::from_str(&raw_ev).unwrap();
        let eblocks = ve["blocks"].as_array().unwrap();
        assert_eq!(eblocks.len(), 2);
        assert_eq!(eblocks[0]["headline"], "Event: Choice 2");
        assert_eq!(eblocks[1]["type"], "panel");
    }

    #[test]
    fn hud_json_respects_opt_in_disabled_default() {
        let cfg = SweepyConfig::default();
        assert!(!cfg.enabled);
        assert!(!cfg.show_hud);
        let raw = build_hud_json(&sample_snap(false), &cfg);
        let v: J = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["visible"], false);
    }
}
