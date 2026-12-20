//! Read-only rule-match explanation engine for **Explain Rule Match** (`TSUN-148`).
//!
//! Evaluates stored item metadata (`Pending`, `Downloads`, `History`, `Torrents`, or `Seen in the Browser`) directly
//! against the user's current rules and settings without re-fetching URLs, tracing every condition, exact matched or
//! blocking candidate value (including `via Page` and `via Extra Link`), conditional folder overrides, built-in
//! `Leave to Browser` / `Skip from Clipboard` rules, and every resulting decision.

use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::browsers::CookieSource;
use crate::metadata::VideoInfo;
use crate::presets::Preset;
use crate::settings::{Settings, UnpackPlace};

use super::trial::{self, TrialValues};
use super::{
    ConditionJoin, DestinationSource, FolderRule, RuleCondition, RuleField, RuleOperator,
    RuleSubject, RuleUnpacking, TakeBrowserAction, cookies_from_rule, destination,
    inspect_remote_zip_rule, leaves_to_browser, picked_rule, right_away_rule, rule_number,
    seeding_rule, should_skip_clipboard, size_limit, start_preset, take_browser_rule_with_links,
    torrent_folder_rule, unpacking_rule,
};

/// Which stored item the Explain Rule Match modal should inspect.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum ExplainTarget {
    Pending {
        #[ts(type = "number")]
        id: i64,
    },
    Queue {
        #[ts(type = "number")]
        id: i64,
    },
    History {
        #[serde(rename = "videoId")]
        #[ts(type = "number")]
        video_id: i64,
    },
    Torrent {
        #[ts(type = "number")]
        id: i64,
    },
    BrowserSeen {
        id: String,
    },
}

/// Which candidate source supplied the value that matched (or blocked) a condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CandidateSource {
    Primary,
    ExtraLink,
    Page,
    Size,
}

/// Evaluation trace for a single rule condition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConditionTrace {
    pub field: RuleField,
    pub operator: RuleOperator,
    pub value: String,
    pub case_sensitive: bool,
    pub join: ConditionJoin,
    pub matched: bool,
    /// For positive operators: the exact candidate value that matched.
    /// For negative operators when `matched == false`: the candidate value that blocked the match.
    pub matched_value: Option<String>,
    pub matched_via: Option<CandidateSource>,
    pub missing_data: bool,
}

/// Evaluation trace for one conditional `Save In` override branch on a rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FolderOverrideTrace {
    pub number: u32,
    pub folder: String,
    pub matched: bool,
    pub won: bool,
    pub conditions: Vec<ConditionTrace>,
}

/// What kind of rule entry a trace represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RuleTraceKind {
    Automatic,
    CatchAll,
    Picked,
    LeaveBrowser,
    SkipClipboard,
}

/// Which decision aspect an outcome or winning rule controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ExplainAspect {
    Folder,
    FileName,
    Preset,
    RightAway,
    TakeBrowser,
    Cookies,
    Unpack,
    InspectRemoteZip,
    Seed,
    TorrentFolder,
    SkipClipboard,
}

/// Where a decision outcome came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum DecisionSource {
    Rule {
        number: u32,
        name: Option<String>,
        picked: bool,
        folder_override: Option<u32>,
    },
    LeaveBrowser,
    SkipClipboard,
    Chosen,
    Package {
        name: String,
    },
    Preset {
        name: String,
    },
    Setting,
    OwnName,
    NotApplicable,
}

/// One resolved rule decision shown in the modal's Outcome Summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DecisionOutcome {
    pub aspect: ExplainAspect,
    pub value: String,
    pub source: DecisionSource,
}

/// Evaluation trace for one rule that matched (or was manually picked / built-in).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RuleMatchTrace {
    pub kind: RuleTraceKind,
    pub rule_number: Option<u32>,
    pub rule_id: Option<String>,
    pub name: Option<String>,
    pub manual: bool,
    pub matched: bool,
    pub decided_aspects: Vec<ExplainAspect>,
    pub conditions: Vec<ConditionTrace>,
    pub folder_overrides: Vec<FolderOverrideTrace>,
}

/// Full read-only explanation payload rendered by `ExplainRuleModal`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RuleExplanation {
    pub title: String,
    pub subtitle: String,
    pub link: Option<String>,
    pub outcomes: Vec<DecisionOutcome>,
    pub matched_rules: Vec<RuleMatchTrace>,
    pub values: Vec<TrialValues>,
    pub extra_links: Vec<String>,
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    pub missing_fields: Vec<RuleField>,
}

/// Stored metadata supplied by each view/command when building a `RuleExplanation`.
pub struct ExplainInput<'a> {
    pub title: String,
    pub subtitle: String,
    pub link: Option<String>,
    pub video: &'a VideoInfo,
    pub preset: Option<&'a Preset>,
    pub known_size: Option<Option<u64>>,
    pub picked_rule_id: Option<&'a str>,
    pub chosen_folder: Option<&'a str>,
    pub package_name: Option<&'a str>,
    pub extra_links: &'a [&'a str],
    pub missing_fields: Vec<RuleField>,
    pub is_browser_item: bool,
    pub is_torrent: bool,
}

const TRIAL_FIELDS: [RuleField; 10] = [
    RuleField::Site,
    RuleField::Uploader,
    RuleField::Title,
    RuleField::Link,
    RuleField::Page,
    RuleField::Kind,
    RuleField::Source,
    RuleField::Preset,
    RuleField::Tags,
    RuleField::Tracker,
];

/// Explains why the current rules and settings produce each outcome for `input`.
pub fn explain(settings: &Settings, input: &ExplainInput<'_>) -> RuleExplanation {
    let rules = &settings.rules.list;
    let subject = RuleSubject {
        video: input.video,
        preset: input.preset,
        file_types: &settings.file_types.0,
        known_size: input.known_size,
    };
    let download_folder = settings.downloads.resolved_folder();
    let long_paths = crate::system::long_paths_enabled();
    let rule_name_of = |number: u32| -> Option<String> {
        let index = usize::try_from(number.checked_sub(1)?).ok()?;
        let trimmed = rules.get(index)?.name.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };
    let is_picked_num = |number: u32| -> bool {
        picked_rule(rules, input.picked_rule_id)
            .is_some_and(|(index, _)| rule_number(index) == number)
    };
    let rule_source = |number: u32, folder_override: Option<u32>| DecisionSource::Rule {
        number,
        name: rule_name_of(number),
        picked: is_picked_num(number),
        folder_override,
    };

    let mut outcomes: Vec<DecisionOutcome> = Vec::new();
    let mut winning_folder: Option<(u32, Option<u32>)> = None;
    let mut aspect_winners: Vec<(u32, ExplainAspect)> = Vec::new();
    let mut skip_winner = false;
    let mut leave_browser_winner = false;

    // 1. Folder
    if let Some(chosen) = input
        .chosen_folder
        .map(str::trim)
        .filter(|path| !path.is_empty())
    {
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::Folder,
            value: chosen.to_owned(),
            source: DecisionSource::Chosen,
        });
    } else if let Some(pkg) = input
        .package_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        let dest = destination(rules, &subject, input.picked_rule_id, &download_folder);
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::Folder,
            value: dest.folder,
            source: DecisionSource::Package {
                name: pkg.to_owned(),
            },
        });
    } else {
        let dest = destination(rules, &subject, input.picked_rule_id, &download_folder);
        let source = match dest.source {
            DestinationSource::Rule { number } => {
                winning_folder = Some((number, dest.folder_override));
                aspect_winners.push((number, ExplainAspect::Folder));
                rule_source(number, dest.folder_override)
            }
            DestinationSource::Preset => DecisionSource::Preset {
                name: input
                    .preset
                    .map(|preset| preset.name.clone())
                    .unwrap_or_default(),
            },
            DestinationSource::DownloadFolder => DecisionSource::Setting,
            DestinationSource::Chosen => DecisionSource::Chosen,
            DestinationSource::Package { name, .. } => DecisionSource::Package { name },
        };
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::Folder,
            value: dest.folder.clone(),
            source,
        });
    }

    // 2. File Name
    let folder_path = outcomes
        .first()
        .map(|o| Path::new(o.value.as_str()))
        .unwrap_or(download_folder.as_path());
    let trial_result = trial::trial(
        rules,
        &subject,
        input.picked_rule_id,
        folder_path,
        &settings.downloads.post_file_name,
        long_paths,
    );
    if let Some(named) = trial_result.name {
        let source = match named.from {
            trial::NameFrom::Rule { number } => {
                aspect_winners.push((number, ExplainAspect::FileName));
                rule_source(number, None)
            }
            trial::NameFrom::PostsSetting => DecisionSource::Setting,
            trial::NameFrom::Preset => DecisionSource::Preset {
                name: input
                    .preset
                    .map(|preset| preset.name.clone())
                    .unwrap_or_default(),
            },
            trial::NameFrom::OwnName => DecisionSource::OwnName,
        };
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::FileName,
            value: named.file_name,
            source,
        });
    } else if input.is_torrent || input.video.files.is_some() {
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::FileName,
            value: "Original Names".to_owned(),
            source: DecisionSource::OwnName,
        });
    }

    // 3. Preset (for videos)
    if !input.is_torrent && input.video.post.is_none() && input.video.files.is_none() {
        let preset_exists = |id: &str| settings.presets.list.iter().any(|p| p.id == id);
        let preset_name_of = |id: &str| {
            settings
                .presets
                .list
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| id.to_owned())
        };
        if let Some(decided) = start_preset(rules, input.video, input.picked_rule_id, preset_exists)
        {
            aspect_winners.push((decided.rule, ExplainAspect::Preset));
            outcomes.push(DecisionOutcome {
                aspect: ExplainAspect::Preset,
                value: preset_name_of(&decided.preset_id),
                source: rule_source(decided.rule, None),
            });
        } else if let Some(preset) = input.preset {
            outcomes.push(DecisionOutcome {
                aspect: ExplainAspect::Preset,
                value: preset.name.clone(),
                source: DecisionSource::Setting,
            });
        } else {
            outcomes.push(DecisionOutcome {
                aspect: ExplainAspect::Preset,
                value: preset_name_of(&settings.presets.default_id),
                source: DecisionSource::Setting,
            });
        }
    }

    // 4. Download Right Away
    if let Some(decided) = right_away_rule(rules, &subject) {
        aspect_winners.push((decided.rule, ExplainAspect::RightAway));
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::RightAway,
            value: if decided.download_right_away {
                "Yes"
            } else {
                "No"
            }
            .to_owned(),
            source: rule_source(decided.rule, None),
        });
    } else {
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::RightAway,
            value: if settings.adding.download_right_away {
                "Yes"
            } else {
                "No"
            }
            .to_owned(),
            source: DecisionSource::Setting,
        });
    }

    // 5. Browser Downloads (Take / Adopt / Leave)
    let leave_browser_matched = !input.is_torrent
        && leaves_to_browser(&settings.rules.leave_browser, &subject, input.extra_links);
    let take_rule = take_browser_rule_with_links(rules, &subject, input.extra_links);
    if leave_browser_matched && (input.is_browser_item || take_rule.is_some()) {
        leave_browser_winner = true;
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::TakeBrowser,
            value: "Leave to Browser".to_owned(),
            source: DecisionSource::LeaveBrowser,
        });
    } else if let Some(decided) = take_rule {
        aspect_winners.push((decided.rule, ExplainAspect::TakeBrowser));
        let value = match decided.take_browser {
            TakeBrowserAction::Take => "Take",
            TakeBrowserAction::Adopt => "Adopt",
            TakeBrowserAction::Leave => "Leave",
        };
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::TakeBrowser,
            value: value.to_owned(),
            source: rule_source(decided.rule, None),
        });
    } else if input.is_browser_item {
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::TakeBrowser,
            value: if settings.browser.take {
                "Take"
            } else {
                "Look"
            }
            .to_owned(),
            source: DecisionSource::Setting,
        });
    }

    // 6. Skip from Clipboard (when triggered)
    let skip_target_link = input
        .link
        .as_deref()
        .or_else(|| input.extra_links.first().copied())
        .or_else(|| (!input.video.url.is_empty()).then_some(input.video.url.as_str()));
    let skip_clipboard_matched = skip_target_link
        .is_some_and(|link| should_skip_clipboard(&settings.rules.skip_clipboard, link));
    if skip_clipboard_matched {
        skip_winner = true;
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::SkipClipboard,
            value: "Skipped".to_owned(),
            source: DecisionSource::SkipClipboard,
        });
    }

    // 7. Cookies
    if !input.is_torrent
        && let Some(decided) = cookies_from_rule(rules, &subject, input.picked_rule_id)
    {
        aspect_winners.push((decided.rule, ExplainAspect::Cookies));
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::Cookies,
            value: format_cookie_source(&decided.cookies_from),
            source: rule_source(decided.rule, None),
        });
    }

    // 8. Archives / Unpacking
    if let Some(decided) = unpacking_rule(rules, &subject, input.picked_rule_id) {
        aspect_winners.push((decided.rule, ExplainAspect::Unpack));
        let value = match decided.unpacking {
            RuleUnpacking::Off => "Leave Packed",
            RuleUnpacking::Smart => "Smart",
            RuleUnpacking::ArchiveFolder => "Archive Folder",
            RuleUnpacking::InPlace => "In Place",
        };
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::Unpack,
            value: value.to_owned(),
            source: rule_source(decided.rule, None),
        });
    } else {
        let value = if !settings.downloads.unpack.enabled {
            "Leave Packed"
        } else {
            match settings.downloads.unpack.place {
                UnpackPlace::Smart => "Smart",
                UnpackPlace::ArchiveFolder => "Archive Folder",
                UnpackPlace::InPlace => "In Place",
            }
        };
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::Unpack,
            value: value.to_owned(),
            source: DecisionSource::Setting,
        });
    }

    // 9. Remote archive inspection
    let inspect_rule = inspect_remote_zip_rule(rules, &subject, input.picked_rule_id);
    if let Some(decided) = inspect_rule {
        aspect_winners.push((decided.rule, ExplainAspect::InspectRemoteZip));
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::InspectRemoteZip,
            value: if decided.inspect {
                "Inspect"
            } else {
                "Download Whole"
            }
            .to_owned(),
            source: rule_source(decided.rule, None),
        });
    } else if input
        .video
        .direct
        .as_ref()
        .is_some_and(|direct| direct.remote_zip_inspectable || direct.remote_zip_inspected)
        || crate::remote_zip::detect_format(&input.video.title, "").is_some()
        || crate::remote_zip::detect_format_from_url(&input.video.url).is_some()
    {
        outcomes.push(DecisionOutcome {
            aspect: ExplainAspect::InspectRemoteZip,
            value: if settings.downloads.unpack.inspect_remote_zip {
                "Inspect"
            } else {
                "Download Whole"
            }
            .to_owned(),
            source: DecisionSource::Setting,
        });
    }

    // 10. Torrent-specific rules
    if input.is_torrent {
        if let Some(decided) = seeding_rule(rules, &subject, input.picked_rule_id) {
            aspect_winners.push((decided.rule, ExplainAspect::Seed));
            outcomes.push(DecisionOutcome {
                aspect: ExplainAspect::Seed,
                value: if decided.seed { "Seed" } else { "Don't Seed" }.to_owned(),
                source: rule_source(decided.rule, None),
            });
        } else {
            outcomes.push(DecisionOutcome {
                aspect: ExplainAspect::Seed,
                value: match settings.torrents.seeding.until {
                    crate::settings::SeedUntil::NotAtAll => "Don't Seed",
                    crate::settings::SeedUntil::Stopped => "Until Stopped",
                    crate::settings::SeedUntil::RatioOrTime => "Ratio or Time",
                }
                .to_owned(),
                source: DecisionSource::Setting,
            });
        }
        if let Some(decided) = torrent_folder_rule(rules, &subject, input.picked_rule_id) {
            aspect_winners.push((decided.rule, ExplainAspect::TorrentFolder));
            outcomes.push(DecisionOutcome {
                aspect: ExplainAspect::TorrentFolder,
                value: decided.folder,
                source: rule_source(decided.rule, None),
            });
        }
    }

    // Build matched_rules traces.
    let mut matched_rules: Vec<RuleMatchTrace> = Vec::new();
    let aspects_for_rule = |number: u32| -> Vec<ExplainAspect> {
        let mut aspects = Vec::new();
        for &(winner, aspect) in &aspect_winners {
            if winner == number && !aspects.contains(&aspect) {
                aspects.push(aspect);
            }
        }
        aspects
    };

    // Built-in Leave to Browser
    if leave_browser_matched {
        matched_rules.push(RuleMatchTrace {
            kind: RuleTraceKind::LeaveBrowser,
            rule_number: None,
            rule_id: None,
            name: Some("Leave to Browser".to_owned()),
            manual: false,
            matched: true,
            decided_aspects: if leave_browser_winner {
                vec![ExplainAspect::TakeBrowser]
            } else {
                Vec::new()
            },
            conditions: trace_conditions(
                &settings.rules.leave_browser.conditions,
                &subject,
                input.extra_links,
                &input.missing_fields,
            ),
            folder_overrides: Vec::new(),
        });
    }

    // Built-in Skip from Clipboard
    if skip_clipboard_matched {
        let link = skip_target_link.unwrap_or_default();
        let skip_video = super::video_for_link(link);
        let skip_subject = RuleSubject {
            video: &skip_video,
            preset: None,
            file_types: crate::file_types::defaults(),
            known_size: None,
        };
        matched_rules.push(RuleMatchTrace {
            kind: RuleTraceKind::SkipClipboard,
            rule_number: None,
            rule_id: None,
            name: Some("Skip from Clipboard".to_owned()),
            manual: false,
            matched: true,
            decided_aspects: if skip_winner {
                vec![ExplainAspect::SkipClipboard]
            } else {
                Vec::new()
            },
            conditions: trace_conditions(
                &settings.rules.skip_clipboard.conditions,
                &skip_subject,
                &[link],
                &[],
            ),
            folder_overrides: Vec::new(),
        });
    }

    // Manually picked rule (included even if its conditions failed!)
    if let Some((index, rule)) = picked_rule(rules, input.picked_rule_id) {
        let number = rule_number(index);
        let matched = super::conditions_match(&rule.conditions, &subject, input.extra_links);
        let won_branch = winning_folder
            .filter(|(win_num, _)| *win_num == number)
            .and_then(|(_, branch)| branch);
        matched_rules.push(RuleMatchTrace {
            kind: RuleTraceKind::Picked,
            rule_number: Some(number),
            rule_id: Some(rule.id.clone()),
            name: (!rule.name.trim().is_empty()).then(|| rule.name.trim().to_owned()),
            manual: rule.manual,
            matched,
            decided_aspects: aspects_for_rule(number),
            conditions: trace_conditions(
                &rule.conditions,
                &subject,
                input.extra_links,
                &input.missing_fields,
            ),
            folder_overrides: trace_folder_overrides(
                rule,
                &subject,
                won_branch,
                &input.missing_fields,
            ),
        });
    }

    // Automatic rules matching in priority order (catch-all included if it won Folder).
    let picked_number = picked_rule(rules, input.picked_rule_id).map(|(idx, _)| rule_number(idx));
    for (index, rule) in rules.iter().enumerate() {
        let number = rule_number(index);
        if picked_number == Some(number) || !rule.applies_by_itself() {
            continue;
        }
        let decided_aspects = aspects_for_rule(number);
        if rule.is_catch_all() {
            if !decided_aspects.is_empty() {
                let won_branch = winning_folder
                    .filter(|(win_num, _)| *win_num == number)
                    .and_then(|(_, branch)| branch);
                matched_rules.push(RuleMatchTrace {
                    kind: RuleTraceKind::CatchAll,
                    rule_number: Some(number),
                    rule_id: Some(rule.id.clone()),
                    name: (!rule.name.trim().is_empty()).then(|| rule.name.trim().to_owned()),
                    manual: false,
                    matched: true,
                    decided_aspects,
                    conditions: Vec::new(),
                    folder_overrides: trace_folder_overrides(
                        rule,
                        &subject,
                        won_branch,
                        &input.missing_fields,
                    ),
                });
            }
            continue;
        }
        if !super::conditions_match(&rule.conditions, &subject, input.extra_links) {
            continue;
        }
        let won_branch = winning_folder
            .filter(|(win_num, _)| *win_num == number)
            .and_then(|(_, branch)| branch);
        matched_rules.push(RuleMatchTrace {
            kind: RuleTraceKind::Automatic,
            rule_number: Some(number),
            rule_id: Some(rule.id.clone()),
            name: (!rule.name.trim().is_empty()).then(|| rule.name.trim().to_owned()),
            manual: false,
            matched: true,
            decided_aspects,
            conditions: trace_conditions(
                &rule.conditions,
                &subject,
                input.extra_links,
                &input.missing_fields,
            ),
            folder_overrides: trace_folder_overrides(
                rule,
                &subject,
                won_branch,
                &input.missing_fields,
            ),
        });
    }

    // Collect distinct candidate values shown in "What Rules Saw".
    let values = TRIAL_FIELDS
        .into_iter()
        .filter_map(|field| {
            let found: Vec<String> = match field {
                RuleField::Preset => subject
                    .preset
                    .map(|preset| vec![preset.name.clone()])
                    .unwrap_or_default(),
                RuleField::Link => {
                    let mut links = Vec::new();
                    if !subject.video.url.is_empty() {
                        links.push(subject.video.url.clone());
                    }
                    links
                }
                _ => subject
                    .values_with(field, &[])
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            };
            let deduped = dedupe_values(found);
            (!deduped.is_empty()).then_some(TrialValues {
                field,
                values: deduped,
            })
        })
        .collect();

    let extra_links = dedupe_values(
        input
            .extra_links
            .iter()
            .filter(|link| {
                let trimmed = link.trim();
                !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(&input.video.url)
            })
            .map(|link| (*link).to_owned())
            .collect(),
    );

    RuleExplanation {
        title: input.title.clone(),
        subtitle: input.subtitle.clone(),
        link: input.link.clone(),
        outcomes,
        matched_rules,
        values,
        extra_links,
        size: subject.size(),
        missing_fields: input.missing_fields.clone(),
    }
}

fn format_cookie_source(source: &CookieSource) -> String {
    let mut parts = Vec::new();
    if let Some(browser) = source.browser {
        parts.push(format!("{browser:?}"));
    }
    if let Some(profile) = source.profile.as_deref().filter(|p| !p.is_empty()) {
        parts.push(profile.to_owned());
    }
    if let Some(container) = source.container.as_deref().filter(|c| !c.is_empty()) {
        parts.push(container.to_owned());
    }
    parts.join(" · ")
}

fn dedupe_values(values: Vec<String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for raw in values {
        let trimmed = raw.trim();
        if !trimmed.is_empty()
            && !kept
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(trimmed))
        {
            kept.push(trimmed.to_owned());
        }
    }
    kept
}

fn trace_folder_overrides(
    rule: &FolderRule,
    subject: &RuleSubject<'_>,
    won_branch: Option<u32>,
    missing_fields: &[RuleField],
) -> Vec<FolderOverrideTrace> {
    rule.folder_overrides
        .iter()
        .enumerate()
        .map(|(index, branch)| {
            let number = rule_number(index);
            let matched = !branch.folder.trim().is_empty() && branch.matches(subject);
            FolderOverrideTrace {
                number,
                folder: branch.folder.trim().to_owned(),
                matched,
                won: won_branch == Some(number),
                conditions: trace_conditions(&branch.conditions, subject, &[], missing_fields),
            }
        })
        .collect()
}

fn trace_conditions(
    conditions: &[RuleCondition],
    subject: &RuleSubject<'_>,
    extra_links: &[&str],
    missing_fields: &[RuleField],
) -> Vec<ConditionTrace> {
    conditions
        .iter()
        .map(|condition| trace_condition(condition, subject, extra_links, missing_fields))
        .collect()
}

fn trace_condition(
    condition: &RuleCondition,
    subject: &RuleSubject<'_>,
    extra_links: &[&str],
    missing_fields: &[RuleField],
) -> ConditionTrace {
    let missing_data = missing_fields.contains(&condition.field);
    if condition.field == RuleField::Size || condition.compares_size() {
        let size = subject.size();
        let limit = size_limit(&condition.value);
        let matched = match (condition.field, condition.operator, limit, size) {
            (RuleField::Size, RuleOperator::Over, Some(limit), Some(actual)) => actual > limit,
            (RuleField::Size, RuleOperator::Under, Some(limit), Some(actual)) => actual < limit,
            _ => false,
        };
        return ConditionTrace {
            field: condition.field,
            operator: condition.operator,
            value: condition.value.clone(),
            case_sensitive: false,
            join: condition.join,
            matched,
            matched_value: size.map(|bytes| bytes.to_string()),
            matched_via: size.map(|_| CandidateSource::Size),
            missing_data,
        };
    }

    let primary_values: Vec<&str> = subject.values_with(condition.field, &[]);
    let mut candidates: Vec<(&str, CandidateSource)> = primary_values
        .iter()
        .map(|&value| {
            let source = if condition.field == RuleField::Page {
                CandidateSource::Page
            } else {
                CandidateSource::Primary
            };
            (value, source)
        })
        .collect();
    if condition.field == RuleField::Link {
        for &link in extra_links {
            if !link.is_empty() && !primary_values.contains(&link) {
                candidates.push((link, CandidateSource::ExtraLink));
            }
        }
    }

    let case_sensitive = condition.minds_case();
    let fold = |text: &str| {
        if case_sensitive {
            text.to_owned()
        } else {
            text.to_lowercase()
        }
    };
    let listed: Vec<String> = condition.listed_values().map(fold).collect();
    let is_hit = |val: &str| listed.contains(&fold(val));
    let contains_hit = |val: &str| {
        let folded = fold(val);
        listed.iter().any(|wanted| folded.contains(wanted.as_str()))
    };

    let (matched, hit) = match condition.operator {
        RuleOperator::Is => {
            let found = candidates.iter().find(|(val, _)| is_hit(val)).copied();
            (found.is_some(), found)
        }
        RuleOperator::IsNot => {
            let blocker = candidates.iter().find(|(val, _)| is_hit(val)).copied();
            (blocker.is_none(), blocker)
        }
        RuleOperator::Contains => {
            let found = candidates
                .iter()
                .find(|(val, _)| contains_hit(val))
                .copied();
            (found.is_some(), found)
        }
        RuleOperator::DoesNotContain => {
            let blocker = candidates
                .iter()
                .find(|(val, _)| contains_hit(val))
                .copied();
            (blocker.is_none(), blocker)
        }
        RuleOperator::Matches => match condition.pattern() {
            Ok(pattern) => {
                let found = candidates
                    .iter()
                    .find(|(val, _)| pattern.is_match(val))
                    .copied();
                (found.is_some(), found)
            }
            Err(_) => (false, None),
        },
        RuleOperator::DoesNotMatch => match condition.pattern() {
            Ok(pattern) => {
                let blocker = candidates
                    .iter()
                    .find(|(val, _)| pattern.is_match(val))
                    .copied();
                (blocker.is_none(), blocker)
            }
            Err(_) => (false, None),
        },
        RuleOperator::Over | RuleOperator::Under => (false, None),
    };

    ConditionTrace {
        field: condition.field,
        operator: condition.operator,
        value: condition.value.clone(),
        case_sensitive,
        join: condition.join,
        matched,
        matched_value: hit.map(|(val, _)| val.to_owned()),
        matched_via: hit.map(|(_, via)| via),
        missing_data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::DirectDetails;
    use crate::rules::{FolderOverride, SkipRule, catch_all_rule};

    fn direct_video(url: &str, page: Option<&str>, size: Option<u64>) -> VideoInfo {
        let mut video = crate::rules::stand_in(url, None, None);
        video.site = "mediafire".to_owned();
        video.site_name = "mediafire.com".to_owned();
        video.title = "Hotbars 0.9.5.zip".to_owned();
        video.direct = Some(DirectDetails {
            from_browser: true,
            page: page.map(str::to_owned),
            size_unknown: size.is_none(),
            store_id: None,
            ..DirectDetails::default()
        });
        video
    }

    fn base_input<'a>(video: &'a VideoInfo) -> ExplainInput<'a> {
        ExplainInput {
            title: video.title.clone(),
            subtitle: "mediafire.com".to_owned(),
            link: Some(video.url.clone()),
            video,
            preset: None,
            known_size: None,
            picked_rule_id: None,
            chosen_folder: None,
            package_name: None,
            extra_links: &[],
            missing_fields: Vec::new(),
            is_browser_item: true,
            is_torrent: false,
        }
    }

    #[test]
    fn traces_extra_link_and_page_attribution_for_browser_rule() {
        let mut settings = Settings::default();
        settings.rules.list = vec![
            catch_all_rule(),
            FolderRule {
                id: "rule-misskon".to_owned(),
                name: "MissKon".to_owned(),
                enabled: true,
                conditions: vec![
                    RuleCondition {
                        field: RuleField::Link,
                        operator: RuleOperator::Contains,
                        value: "misskon.com".to_owned(),
                        case_sensitive: false,
                        join: ConditionJoin::All,
                    },
                    RuleCondition {
                        field: RuleField::Page,
                        operator: RuleOperator::Contains,
                        value: "gallery".to_owned(),
                        case_sensitive: false,
                        join: ConditionJoin::Any,
                    },
                ],
                folder: r"D:\MissKon".to_owned(),
                take_browser: Some(TakeBrowserAction::Take),
                ..catch_all_rule()
            },
        ];
        let video = direct_video(
            "https://download1350.mediafire.com/xyz/Hotbars.zip",
            Some("https://example.org/gallery/123"),
            Some(12 * 1024 * 1024),
        );
        let mut input = base_input(&video);
        input.extra_links = &["https://misskon.com/redirect/abc"];
        let explained = explain(&settings, &input);

        let rule_trace = explained
            .matched_rules
            .iter()
            .find(|trace| trace.rule_id.as_deref() == Some("rule-misskon"))
            .expect("misskon trace");
        assert!(rule_trace.conditions[0].matched);
        assert_eq!(
            rule_trace.conditions[0].matched_value.as_deref(),
            Some("https://misskon.com/redirect/abc")
        );
        assert_eq!(
            rule_trace.conditions[0].matched_via,
            Some(CandidateSource::ExtraLink)
        );
        assert_eq!(
            rule_trace.conditions[1].matched_via,
            Some(CandidateSource::Page)
        );
        assert_eq!(
            explained.extra_links,
            vec!["https://misskon.com/redirect/abc".to_owned()]
        );
        assert!(
            rule_trace
                .decided_aspects
                .contains(&ExplainAspect::TakeBrowser)
        );
    }

    #[test]
    fn traces_leave_browser_skip_clipboard_and_folder_override_branches() {
        let mut settings = Settings::default();
        settings.rules.leave_browser = SkipRule {
            enabled: true,
            conditions: vec![RuleCondition {
                field: RuleField::Size,
                operator: RuleOperator::Under,
                value: "20 MB".to_owned(),
                case_sensitive: false,
                join: ConditionJoin::All,
            }],
        };
        settings.rules.skip_clipboard = SkipRule {
            enabled: true,
            conditions: vec![RuleCondition {
                field: RuleField::Link,
                operator: RuleOperator::Contains,
                value: "mediafire.com".to_owned(),
                case_sensitive: false,
                join: ConditionJoin::All,
            }],
        };
        settings.rules.list = vec![
            catch_all_rule(),
            FolderRule {
                id: "rule-files".to_owned(),
                name: "Files".to_owned(),
                enabled: true,
                conditions: vec![RuleCondition {
                    field: RuleField::Source,
                    operator: RuleOperator::Is,
                    value: "browser".to_owned(),
                    case_sensitive: false,
                    join: ConditionJoin::All,
                }],
                folder: r"D:\Base".to_owned(),
                folder_overrides: vec![
                    FolderOverride {
                        conditions: vec![RuleCondition {
                            field: RuleField::Title,
                            operator: RuleOperator::Contains,
                            value: "Hotbars".to_owned(),
                            case_sensitive: false,
                            join: ConditionJoin::All,
                        }],
                        folder: "Mods".to_owned(),
                    },
                    FolderOverride {
                        conditions: vec![RuleCondition {
                            field: RuleField::Title,
                            operator: RuleOperator::Contains,
                            value: "Unrelated".to_owned(),
                            case_sensitive: false,
                            join: ConditionJoin::All,
                        }],
                        folder: "Other".to_owned(),
                    },
                ],
                ..catch_all_rule()
            },
        ];
        let video = direct_video(
            "https://download1350.mediafire.com/xyz/Hotbars.zip",
            None,
            Some(4 * 1024 * 1024),
        );
        let mut input = base_input(&video);
        input.known_size = Some(Some(4 * 1024 * 1024));
        let explained = explain(&settings, &input);

        assert!(
            explained
                .matched_rules
                .iter()
                .any(|trace| trace.kind == RuleTraceKind::LeaveBrowser)
        );
        assert!(
            explained
                .matched_rules
                .iter()
                .any(|trace| trace.kind == RuleTraceKind::SkipClipboard)
        );
        let folder = explained
            .outcomes
            .iter()
            .find(|outcome| outcome.aspect == ExplainAspect::Folder)
            .expect("folder outcome");
        assert_eq!(folder.value, r"D:\Base\Mods");
        assert_eq!(
            folder.source,
            DecisionSource::Rule {
                number: 2,
                name: Some("Files".to_owned()),
                picked: false,
                folder_override: Some(1),
            }
        );
        let trace = explained
            .matched_rules
            .iter()
            .find(|trace| trace.rule_id.as_deref() == Some("rule-files"))
            .expect("rule-files");
        assert!(trace.folder_overrides[0].matched && trace.folder_overrides[0].won);
        assert!(!trace.folder_overrides[1].matched && !trace.folder_overrides[1].won);
    }

    #[test]
    fn traces_negated_blockers_and_picked_mismatch_and_missing_fields() {
        let mut settings = Settings::default();
        let manual = FolderRule {
            id: "rule-manual".to_owned(),
            name: "Manual Only".to_owned(),
            enabled: true,
            manual: true,
            conditions: vec![
                RuleCondition {
                    field: RuleField::Title,
                    operator: RuleOperator::DoesNotContain,
                    value: "Hotbars".to_owned(),
                    case_sensitive: false,
                    join: ConditionJoin::All,
                },
                RuleCondition {
                    field: RuleField::Tags,
                    operator: RuleOperator::DoesNotMatch,
                    value: "^secret".to_owned(),
                    case_sensitive: false,
                    join: ConditionJoin::All,
                },
            ],
            folder: r"D:\Manual".to_owned(),
            ..catch_all_rule()
        };
        settings.rules.list = vec![catch_all_rule(), manual];
        let video = direct_video(
            "https://download1350.mediafire.com/xyz/Hotbars.zip",
            None,
            None,
        );
        let mut input = base_input(&video);
        input.picked_rule_id = Some("rule-manual");
        input.missing_fields = vec![RuleField::Tags];
        let explained = explain(&settings, &input);

        let picked = explained
            .matched_rules
            .iter()
            .find(|trace| trace.kind == RuleTraceKind::Picked)
            .expect("picked rule");
        assert!(!picked.matched);
        assert!(!picked.conditions[0].matched);
        assert_eq!(
            picked.conditions[0].matched_value.as_deref(),
            Some("Hotbars 0.9.5.zip")
        );
        assert!(picked.conditions[1].matched);
        assert!(picked.conditions[1].missing_data);
        assert_eq!(explained.missing_fields, vec![RuleField::Tags]);
    }
}
