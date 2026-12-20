//! Available formats, human-readable quality options, subtitle tracks, and on-the-fly quality picks (`TSUN-113`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::presets::{
    AudioFormat, Preset, PresetError, PresetOutput, VideoContainer, built_in_presets,
};
use crate::sync::lock;

/// Maximum videos whose parsed formats remain cached in memory.
const KEPT_VIDEOS: usize = 256;

/// One raw format entry extracted from yt-dlp for Advanced stream picking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VideoFormatEntry {
    pub format_id: String,
    pub ext: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub has_video: bool,
    pub has_audio: bool,
    pub tbr_kbps: Option<f64>,
    pub vbr_kbps: Option<f64>,
    pub abr_kbps: Option<f64>,
    #[ts(type = "number | null")]
    pub filesize: Option<u64>,
    pub format_note: Option<String>,
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub language_preference: Option<i32>,
    #[serde(default)]
    pub is_original_audio: bool,
}

/// One subtitle or automatic-caption language listed for a video.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SubtitleLanguage {
    pub code: String,
    pub name: Option<String>,
    pub automatic: bool,
}

/// One human-readable Video + Audio option shown in the default quality picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VideoOption {
    pub id: String,
    pub video_format_id: String,
    pub audio_format_id: Option<String>,
    pub format_selector: String,
    pub height: Option<u32>,
    pub width: Option<u32>,
    pub fps: Option<u32>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub container: String,
    #[ts(type = "number | null")]
    pub estimated_bytes: Option<u64>,
    pub recommended: bool,
}

/// One human-readable Audio Only option shown in the Audio Only tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AudioOption {
    pub id: String,
    pub format_id: String,
    pub format_selector: String,
    pub codec: Option<String>,
    pub ext: String,
    pub abr_kbps: Option<u32>,
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub language_preference: Option<i32>,
    #[serde(default)]
    pub is_original: bool,
    #[ts(type = "number | null")]
    pub estimated_bytes: Option<u64>,
    pub recommended: bool,
}

/// Browser-playable stream metadata for live `ClipTrimmer` scrubbing (`TSUN-153`), served via `clippreview://`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClipPreviewStream {
    pub token: String,
    pub mime: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub has_audio: bool,
}

/// One storyboard sprite-sheet fragment served via `clippreview://` (`TSUN-153`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StoryboardFragment {
    pub token: String,
    pub duration_seconds: f64,
}

/// Storyboard sprite grid extracted from yt-dlp `mhtml`/`images` formats (`TSUN-153`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClipStoryboard {
    pub width: u32,
    pub height: u32,
    pub rows: u32,
    pub columns: u32,
    pub total_duration_seconds: f64,
    pub fragments: Vec<StoryboardFragment>,
}

/// Hybrid clip-trimmer preview payload: playable stream (primary) plus storyboard sprite sheet (fallback).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClipPreviewMedia {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub stream: Option<ClipPreviewStream>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub storyboard: Option<ClipStoryboard>,
}

/// Summarized and raw stream information for a video.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VideoFormats {
    pub video_options: Vec<VideoOption>,
    pub audio_options: Vec<AudioOption>,
    pub video_streams: Vec<VideoFormatEntry>,
    pub audio_streams: Vec<VideoFormatEntry>,
    pub subtitles: Vec<SubtitleLanguage>,
    pub cached: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub clip_preview: Option<ClipPreviewMedia>,
}

/// Which mode produced a user's on-the-fly quality choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum QualityMode {
    Video,
    Audio,
    Advanced,
}

/// Exact quality choice returned by the Quality Picker Modal when starting a download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QualitySelection {
    pub mode: QualityMode,
    pub format_selector: String,
    pub container: Option<VideoContainer>,
    pub audio_format: Option<AudioFormat>,
    pub height: Option<u32>,
    pub summary: String,
    pub embed_subtitles: bool,
    pub subtitle_languages: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub clip_range: Option<crate::clip::ClipRange>,
    #[serde(default)]
    pub exact_cut: bool,
}

/// Per-item quality choice used when starting multiple picked or followed videos that resolved to `Ask Every Time`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ItemQuality {
    pub site: String,
    pub video_id: String,
    pub quality: QualitySelection,
}

/// Parameters for `video_formats` IPC lookup (`TSUN-113`).
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VideoFormatsParams {
    pub video: crate::metadata::VideoInfo,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub cookie_source: Option<crate::browsers::CookieSource>,
    #[serde(default)]
    pub rule_id: Option<String>,
    #[serde(default)]
    pub refresh: Option<bool>,
}

impl QualitySelection {
    /// Builds an executable one-off `Preset` snapshot from this selection and an optional base preset (to inherit folder,
    /// file name, embeds, and SponsorBlock).
    pub fn to_one_off_preset(&self, base: Option<&Preset>) -> Result<Preset, PresetError> {
        let selector = self.format_selector.trim();
        if selector.is_empty() {
            return Err(PresetError::NeedsQualityChoice);
        }
        let fallback = built_in_presets().into_iter().next().unwrap();
        let inherited = base.unwrap_or(&fallback);
        let is_audio = matches!(self.mode, QualityMode::Audio)
            || (self.container.is_none() && self.audio_format.is_some());
        let output = if is_audio {
            PresetOutput::Audio {
                format: self.audio_format.unwrap_or(AudioFormat::Original),
            }
        } else {
            PresetOutput::Video {
                max_height: self.height,
                container: self.container.unwrap_or(VideoContainer::Mkv),
            }
        };
        let label = self.summary.trim();
        let subtitle_languages = if self.subtitle_languages.trim().is_empty() {
            inherited.subtitle_languages.clone()
        } else {
            self.subtitle_languages.trim().to_owned()
        };
        let preset = Preset {
            id: format!("custom-pick:{selector}"),
            name: if label.is_empty() {
                "Custom Quality".to_owned()
            } else {
                label.to_owned()
            },
            output,
            file_name: inherited.file_name.clone(),
            folder: inherited.folder.clone(),
            embed_metadata: inherited.embed_metadata,
            embed_thumbnail: inherited.embed_thumbnail,
            embed_chapters: !is_audio && inherited.embed_chapters,
            embed_subtitles: !is_audio && self.embed_subtitles,
            subtitle_languages,
            sponsor_block: inherited.sponsor_block,
            extra_arguments: inherited.extra_arguments.clone(),
            format_selector: Some(selector.to_owned()),
        };
        preset.validate()?;
        Ok(preset)
    }
}

/// Raw storyboard fragment entry extracted from yt-dlp JSON.
#[derive(Debug, Clone, Default)]
pub(crate) struct RawFragment {
    pub url: Option<String>,
    pub path: Option<String>,
    pub duration: Option<f64>,
}

/// Video-level HTTP headers, cookies, and language forwarded when building options and registering clip-preview tokens.
pub(crate) struct PreviewSourceContext<'a> {
    pub http_headers: &'a HashMap<String, String>,
    pub cookies: Option<&'a str>,
    pub video_language: Option<&'a str>,
}

/// Raw format fields extracted from yt-dlp JSON.
#[derive(Debug, Clone, Default)]
pub(crate) struct RawFormat {
    pub format_id: Option<String>,
    pub ext: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub tbr: Option<f64>,
    pub vbr: Option<f64>,
    pub abr: Option<f64>,
    pub filesize: Option<f64>,
    pub filesize_approx: Option<f64>,
    pub format_note: Option<String>,
    pub language: Option<String>,
    pub language_preference: Option<i64>,
    pub url: Option<String>,
    pub protocol: Option<String>,
    pub http_headers: HashMap<String, String>,
    pub cookies: Option<String>,
    pub rows: Option<u32>,
    pub columns: Option<u32>,
    pub fragment_base_url: Option<String>,
    pub fragments: Vec<RawFragment>,
}

/// Raw subtitle entry name extracted from yt-dlp `subtitles` / `automatic_captions` maps.
#[derive(Debug, Clone)]
pub(crate) struct RawSubtitleTrack {
    pub code: String,
    pub name: Option<String>,
}

/// Builds deduplicated human-readable options, raw stream lists, and optional clip-preview media from parsed yt-dlp
/// format entries.
pub(crate) fn build_video_formats(
    raw_formats: &[RawFormat],
    duration_seconds: Option<f64>,
    manual_subs: &[RawSubtitleTrack],
    auto_subs: &[RawSubtitleTrack],
    preview_context: Option<&PreviewSourceContext<'_>>,
) -> VideoFormats {
    let entries: Vec<VideoFormatEntry> = raw_formats
        .iter()
        .filter_map(|raw| to_entry(raw, duration_seconds))
        .collect();

    let mut video_streams: Vec<VideoFormatEntry> = entries
        .iter()
        .filter(|entry| entry.has_video)
        .cloned()
        .collect();
    let mut audio_streams: Vec<VideoFormatEntry> = entries
        .iter()
        .filter(|entry| !entry.has_video && entry.has_audio)
        .cloned()
        .collect();

    mark_original_audio(
        &mut audio_streams,
        preview_context.and_then(|ctx| ctx.video_language),
    );

    video_streams.sort_by(|a, b| compare_video_entries(b, a));
    audio_streams.sort_by(|a, b| compare_audio_entries(b, a));

    let audio_options = summarize_audio(&audio_streams);
    let video_options = summarize_video(&video_streams, &audio_streams);
    let subtitles = merge_subtitles(manual_subs, auto_subs);
    let clip_preview = build_clip_preview(raw_formats, duration_seconds, preview_context);

    VideoFormats {
        video_options,
        audio_options,
        video_streams,
        audio_streams,
        subtitles,
        cached: false,
        clip_preview,
    }
}

const MAX_STORYBOARD_FRAGMENTS: usize = 64;

fn is_storyboard_format(raw: &RawFormat) -> bool {
    let ext = raw
        .ext
        .as_deref()
        .map(str::trim)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let vcodec = clean_codec(raw.vcodec.as_deref())
        .map(|codec| codec.to_ascii_lowercase())
        .unwrap_or_default();
    let note = raw
        .format_note
        .as_deref()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    ext == "mhtml" || vcodec == "images" || note.contains("storyboard")
}

fn is_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://") || trimmed.starts_with("http://")
}

fn resolve_fragment_url(base: Option<&str>, fragment: &RawFragment) -> Option<String> {
    if let Some(url) = fragment
        .url
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
    {
        return is_http_url(url).then(|| url.to_owned());
    }
    let path = fragment
        .path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())?;
    if is_http_url(path) {
        return Some(path.to_owned());
    }
    let base_url = base.map(str::trim).filter(|b| is_http_url(b))?;
    let joined = format!(
        "{}/{}",
        base_url.trim_end_matches('/'),
        path.trim_start_matches('/')
    );
    is_http_url(&joined).then_some(joined)
}

fn build_clip_preview(
    raw_formats: &[RawFormat],
    duration_seconds: Option<f64>,
    preview_context: Option<&PreviewSourceContext<'_>>,
) -> Option<ClipPreviewMedia> {
    let empty_headers = HashMap::new();
    let info_headers = preview_context.map_or(&empty_headers, |ctx| ctx.http_headers);
    let info_cookies = preview_context.and_then(|ctx| ctx.cookies);
    let stream = select_preview_stream(raw_formats, info_headers, info_cookies);
    let storyboard = select_storyboard(raw_formats, duration_seconds, info_headers, info_cookies);
    if stream.is_none() && storyboard.is_none() {
        return None;
    }
    Some(ClipPreviewMedia { stream, storyboard })
}

fn select_storyboard(
    raw_formats: &[RawFormat],
    duration_seconds: Option<f64>,
    info_headers: &HashMap<String, String>,
    info_cookies: Option<&str>,
) -> Option<ClipStoryboard> {
    struct StoryboardCandidate<'a> {
        area: u64,
        raw: &'a RawFormat,
        fragments: Vec<(String, Option<f64>)>,
    }
    let mut best: Option<StoryboardCandidate<'_>> = None;
    for raw in raw_formats {
        if !is_storyboard_format(raw) || raw.fragments.is_empty() {
            continue;
        }
        let resolved: Vec<(String, Option<f64>)> = raw
            .fragments
            .iter()
            .filter_map(|fragment| {
                let url = resolve_fragment_url(raw.fragment_base_url.as_deref(), fragment)?;
                let dur = fragment.duration.filter(|d| d.is_finite() && *d > 0.0);
                Some((url, dur))
            })
            .take(MAX_STORYBOARD_FRAGMENTS)
            .collect();
        if resolved.is_empty() {
            continue;
        }
        let width = raw.width.unwrap_or(160).max(1) as u64;
        let height = raw.height.unwrap_or(90).max(1) as u64;
        let area = width.saturating_mul(height);
        if best.as_ref().is_none_or(|current| area > current.area) {
            best = Some(StoryboardCandidate {
                area,
                raw,
                fragments: resolved,
            });
        }
    }

    let StoryboardCandidate {
        raw,
        fragments: resolved,
        ..
    } = best?;
    let count = resolved.len() as f64;
    let fallback_duration = duration_seconds
        .filter(|d| d.is_finite() && *d > 0.0)
        .map_or(10.0, |d| (d / count).max(0.1));
    let headers = crate::clip_preview::merge_headers(
        info_headers,
        &raw.http_headers,
        info_cookies,
        raw.cookies.as_deref(),
    );

    let mut fragments = Vec::with_capacity(resolved.len());
    let mut total_duration = 0.0;
    for (url, duration) in resolved {
        let Some(token) = crate::clip_preview::register_storyboard(&url, headers.clone()) else {
            continue;
        };
        let duration_seconds = duration.unwrap_or(fallback_duration);
        total_duration += duration_seconds;
        fragments.push(StoryboardFragment {
            token,
            duration_seconds,
        });
    }
    if fragments.is_empty() {
        return None;
    }

    Some(ClipStoryboard {
        width: raw.width.unwrap_or(160).max(1),
        height: raw.height.unwrap_or(90).max(1),
        rows: raw.rows.unwrap_or(1).max(1),
        columns: raw.columns.unwrap_or(1).max(1),
        total_duration_seconds: total_duration,
        fragments,
    })
}

fn is_browser_playable_protocol(protocol: Option<&str>) -> bool {
    match protocol.map(str::trim).filter(|p| !p.is_empty()) {
        None => true,
        Some(value) => matches!(value.to_ascii_lowercase().as_str(), "http" | "https"),
    }
}

fn preview_resolution_score(height: Option<u32>) -> (u8, i32) {
    let h = height.unwrap_or(0);
    if (360..=480).contains(&h) {
        (3, -(480 - h as i32))
    } else if (240..=720).contains(&h) {
        (2, -(h as i32 - 480).abs())
    } else if h > 720 {
        (1, -(h as i32))
    } else {
        (0, h as i32)
    }
}

fn preview_codec_score(ext: &str, vcodec: Option<&str>) -> u8 {
    let label = vcodec.map(format_codec_label);
    match (ext, label.as_deref()) {
        ("mp4", Some("H.264")) => 6,
        ("mp4", Some("VP9")) => 5,
        ("mp4", Some("AV1")) => 4,
        ("mp4", _) => 3,
        ("webm", Some("VP9")) => 3,
        ("webm", Some("AV1")) => 2,
        ("webm", Some("VP8")) => 2,
        _ => 1,
    }
}

fn select_preview_stream(
    raw_formats: &[RawFormat],
    info_headers: &HashMap<String, String>,
    info_cookies: Option<&str>,
) -> Option<ClipPreviewStream> {
    struct StreamCandidate<'a> {
        rank: (bool, u8, i32, u8),
        raw: &'a RawFormat,
        mime: &'static str,
        has_audio: bool,
    }
    let mut best: Option<StreamCandidate<'_>> = None;
    for raw in raw_formats {
        if is_storyboard_format(raw) {
            continue;
        }
        let Some(url) = raw.url.as_deref().map(str::trim).filter(|u| is_http_url(u)) else {
            continue;
        };
        if !is_browser_playable_protocol(raw.protocol.as_deref()) {
            continue;
        }
        let ext = raw
            .ext
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mime = match ext.as_str() {
            "mp4" => "video/mp4",
            "webm" => "video/webm",
            _ => continue,
        };
        let vcodec = clean_codec(raw.vcodec.as_deref());
        let acodec = clean_codec(raw.acodec.as_deref());
        let has_video =
            raw.vcodec.as_deref() != Some("none") && (raw.height.is_some() || vcodec.is_some());
        if !has_video {
            continue;
        }
        if let Some(codec) = vcodec.as_deref()
            && format_codec_label(codec) == "HEVC"
        {
            continue;
        }
        let has_audio = raw.acodec.as_deref() != Some("none") && acodec.is_some();
        let (res_band, res_tie) = preview_resolution_score(raw.height);
        let codec_score = preview_codec_score(&ext, vcodec.as_deref());
        let rank = (has_audio, res_band, res_tie, codec_score);
        if best.as_ref().is_none_or(|current| rank > current.rank) {
            let _ = url;
            best = Some(StreamCandidate {
                rank,
                raw,
                mime,
                has_audio,
            });
        }
    }

    let StreamCandidate {
        raw: winner,
        mime,
        has_audio,
        ..
    } = best?;
    let url = winner.url.as_deref()?;
    let headers = crate::clip_preview::merge_headers(
        info_headers,
        &winner.http_headers,
        info_cookies,
        winner.cookies.as_deref(),
    );
    let token = crate::clip_preview::register_stream(url, headers, mime)?;
    Some(ClipPreviewStream {
        token,
        mime: mime.to_owned(),
        width: winner.width,
        height: winner.height,
        has_audio,
    })
}

fn to_entry(raw: &RawFormat, duration_seconds: Option<f64>) -> Option<VideoFormatEntry> {
    let format_id = raw
        .format_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())?;
    let ext = raw
        .ext
        .as_deref()
        .map(str::trim)
        .filter(|ext| !ext.is_empty())
        .unwrap_or("mp4")
        .to_lowercase();
    let note_lower = raw
        .format_note
        .as_deref()
        .map(str::to_lowercase)
        .unwrap_or_default();
    let vcodec_raw = clean_codec(raw.vcodec.as_deref());
    let acodec_raw = clean_codec(raw.acodec.as_deref());

    if ext == "mhtml"
        || vcodec_raw.as_deref() == Some("images")
        || note_lower.contains("storyboard")
    {
        return None;
    }

    let has_video =
        raw.vcodec.as_deref() != Some("none") && (raw.height.is_some() || vcodec_raw.is_some());
    let has_audio = raw.acodec.as_deref() != Some("none")
        && (acodec_raw.is_some() || (!has_video && (raw.abr.is_some() || raw.tbr.is_some())));

    if !has_video && !has_audio {
        return None;
    }

    let filesize = raw
        .filesize
        .or(raw.filesize_approx)
        .filter(|bytes| *bytes >= 1.0)
        .map(|bytes| bytes as u64)
        .or_else(|| {
            let bitrate = raw.tbr.or(raw.vbr).or(raw.abr)?;
            let duration = duration_seconds?;
            (bitrate > 0.0 && duration > 0.0).then(|| (bitrate * duration * 125.0).round() as u64)
        });

    Some(VideoFormatEntry {
        format_id: format_id.to_owned(),
        ext,
        width: raw.width,
        height: raw.height,
        fps: raw.fps.filter(|fps| *fps > 0.0),
        vcodec: vcodec_raw.map(|codec| format_codec_label(&codec)),
        acodec: acodec_raw.map(|codec| format_codec_label(&codec)),
        has_video,
        has_audio,
        tbr_kbps: raw.tbr.filter(|v| *v > 0.0),
        vbr_kbps: raw.vbr.filter(|v| *v > 0.0),
        abr_kbps: raw.abr.filter(|v| *v > 0.0),
        filesize,
        format_note: raw
            .format_note
            .as_deref()
            .map(str::trim)
            .filter(|note| !note.is_empty())
            .map(str::to_owned),
        language: raw
            .language
            .as_deref()
            .map(str::trim)
            .filter(|lang| !lang.is_empty())
            .map(str::to_owned),
        language_preference: raw
            .language_preference
            .map(|pref| pref.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32),
        is_original_audio: false,
    })
}

fn clean_codec(codec: Option<&str>) -> Option<String> {
    let trimmed = codec?.trim();
    (!trimmed.is_empty() && trimmed != "none").then(|| trimmed.to_owned())
}

/// Maps raw codec identifiers (`avc1.640028`, `vp09.00...`, `av01...`, `mp4a.40.2`, `opus`) to concise human labels.
pub fn format_codec_label(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.starts_with("av01") || lower == "av1" {
        "AV1".to_owned()
    } else if lower.starts_with("vp09") || lower.starts_with("vp9") {
        "VP9".to_owned()
    } else if lower.starts_with("vp08") || lower.starts_with("vp8") {
        "VP8".to_owned()
    } else if lower.starts_with("avc1") || lower == "h264" || lower == "h.264" {
        "H.264".to_owned()
    } else if lower.starts_with("hev1")
        || lower.starts_with("hvc1")
        || lower == "hevc"
        || lower == "h265"
        || lower == "h.265"
    {
        "HEVC".to_owned()
    } else if lower.starts_with("mp4a") || lower == "aac" {
        "AAC".to_owned()
    } else if lower.starts_with("opus") {
        "Opus".to_owned()
    } else if lower.starts_with("mp3") || lower == "mp4a.40.34" {
        "MP3".to_owned()
    } else if lower.starts_with("flac") {
        "FLAC".to_owned()
    } else if lower.starts_with("vorbis") {
        "Vorbis".to_owned()
    } else {
        raw.split('.').next().unwrap_or(raw).to_owned()
    }
}

fn codec_rank(label: Option<&str>) -> u8 {
    match label {
        Some("AV1") => 5,
        Some("HEVC") => 4,
        Some("VP9") => 3,
        Some("H.264") => 2,
        Some("VP8") => 1,
        Some("FLAC") => 4,
        Some("Opus") => 3,
        Some("AAC") => 2,
        Some("MP3" | "Vorbis") => 1,
        _ => 0,
    }
}

fn bitrate_of(entry: &VideoFormatEntry) -> f64 {
    entry
        .tbr_kbps
        .or(entry.vbr_kbps)
        .or(entry.abr_kbps)
        .unwrap_or(0.0)
}

fn is_drc(entry: &VideoFormatEntry) -> bool {
    entry.format_id.ends_with("-drc")
        || entry
            .format_note
            .as_deref()
            .is_some_and(|note| note.to_ascii_lowercase().contains("drc"))
}

fn compare_video_entries(a: &VideoFormatEntry, b: &VideoFormatEntry) -> std::cmp::Ordering {
    a.height
        .unwrap_or(0)
        .cmp(&b.height.unwrap_or(0))
        .then_with(|| {
            rounded_fps(a.fps)
                .unwrap_or(0)
                .cmp(&rounded_fps(b.fps).unwrap_or(0))
        })
        .then_with(|| a.has_audio.cmp(&b.has_audio))
        .then_with(|| codec_rank(a.vcodec.as_deref()).cmp(&codec_rank(b.vcodec.as_deref())))
        .then_with(|| bitrate_of(a).total_cmp(&bitrate_of(b)))
        .then_with(|| a.filesize.unwrap_or(0).cmp(&b.filesize.unwrap_or(0)))
}

fn audio_lang_tier(is_original: bool, language_preference: Option<i32>) -> u8 {
    if is_original {
        2
    } else if language_preference.unwrap_or(0) >= 0 {
        1
    } else {
        0
    }
}

fn primary_subtag(lang: &str) -> &str {
    lang.split(['-', '_']).next().unwrap_or(lang)
}

fn mark_original_audio(audio_streams: &mut [VideoFormatEntry], video_language: Option<&str>) {
    for entry in audio_streams.iter_mut() {
        let note_marks_original = entry.format_note.as_deref().is_some_and(|note| {
            let lower = note.to_ascii_lowercase();
            lower.contains("original") || lower.contains("default")
        });
        let pref_marks_original = entry.language_preference.is_some_and(|pref| pref > 0);
        entry.is_original_audio = note_marks_original || pref_marks_original;
    }
    if audio_streams.iter().any(|entry| entry.is_original_audio) {
        return;
    }
    let Some(vlang) = video_language
        .map(str::trim)
        .filter(|lang| !lang.is_empty())
    else {
        return;
    };
    let distinct_languages: HashSet<String> = audio_streams
        .iter()
        .filter_map(|entry| entry.language.as_deref())
        .map(|lang| lang.trim().to_ascii_lowercase())
        .filter(|lang| !lang.is_empty())
        .collect();
    if distinct_languages.len() < 2 {
        return;
    }
    let wanted = vlang.to_ascii_lowercase();
    let wanted_primary = primary_subtag(&wanted);
    for entry in audio_streams.iter_mut() {
        let matches = entry.language.as_deref().is_some_and(|lang| {
            let candidate = lang.trim().to_ascii_lowercase();
            candidate == wanted || primary_subtag(&candidate) == wanted_primary
        });
        if matches {
            entry.is_original_audio = true;
        }
    }
}

fn compare_audio_entries(a: &VideoFormatEntry, b: &VideoFormatEntry) -> std::cmp::Ordering {
    let a_rate = a.abr_kbps.or(a.tbr_kbps).unwrap_or(0.0);
    let b_rate = b.abr_kbps.or(b.tbr_kbps).unwrap_or(0.0);
    (!is_drc(a))
        .cmp(&!is_drc(b))
        .then_with(|| {
            audio_lang_tier(a.is_original_audio, a.language_preference)
                .cmp(&audio_lang_tier(b.is_original_audio, b.language_preference))
        })
        .then_with(|| {
            a.language_preference
                .unwrap_or(0)
                .cmp(&b.language_preference.unwrap_or(0))
        })
        .then_with(|| codec_rank(a.acodec.as_deref()).cmp(&codec_rank(b.acodec.as_deref())))
        .then_with(|| a_rate.total_cmp(&b_rate))
        .then_with(|| a.filesize.unwrap_or(0).cmp(&b.filesize.unwrap_or(0)))
}

fn rounded_fps(fps: Option<f64>) -> Option<u32> {
    fps.map(|value| value.round() as u32)
        .filter(|value| *value > 0)
}

fn summarize_audio(audio_streams: &[VideoFormatEntry]) -> Vec<AudioOption> {
    type AudioOptionKey = (Option<String>, String, Option<u32>, Option<String>);
    let non_drc: Vec<&VideoFormatEntry> = audio_streams.iter().filter(|a| !is_drc(a)).collect();
    let pool = if non_drc.is_empty() {
        audio_streams.iter().collect::<Vec<_>>()
    } else {
        non_drc
    };
    let mut best_by_key: HashMap<AudioOptionKey, AudioOption> = HashMap::new();
    for entry in pool {
        let abr = entry
            .abr_kbps
            .or(entry.tbr_kbps)
            .map(|value| value.round() as u32)
            .filter(|value| *value > 0);
        let key = (
            entry.acodec.clone(),
            entry.ext.clone(),
            abr,
            entry.language.clone(),
        );
        let candidate = AudioOption {
            id: entry.format_id.clone(),
            format_id: entry.format_id.clone(),
            format_selector: entry.format_id.clone(),
            codec: entry.acodec.clone(),
            ext: entry.ext.clone(),
            abr_kbps: abr,
            language: entry.language.clone(),
            language_preference: entry.language_preference,
            is_original: entry.is_original_audio,
            estimated_bytes: entry.filesize,
            recommended: false,
        };
        best_by_key
            .entry(key)
            .and_modify(|existing| {
                let merged_original = existing.is_original || candidate.is_original;
                let merged_pref =
                    match (existing.language_preference, candidate.language_preference) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (Some(a), None) | (None, Some(a)) => Some(a),
                        (None, None) => None,
                    };
                if candidate.estimated_bytes.unwrap_or(0) > existing.estimated_bytes.unwrap_or(0) {
                    *existing = candidate.clone();
                }
                existing.is_original = merged_original;
                existing.language_preference = merged_pref;
            })
            .or_insert(candidate);
    }
    let mut options: Vec<AudioOption> = best_by_key.into_values().collect();
    options.sort_by(|a, b| {
        audio_lang_tier(b.is_original, b.language_preference)
            .cmp(&audio_lang_tier(a.is_original, a.language_preference))
            .then_with(|| {
                b.language_preference
                    .unwrap_or(0)
                    .cmp(&a.language_preference.unwrap_or(0))
            })
            .then_with(|| codec_rank(b.codec.as_deref()).cmp(&codec_rank(a.codec.as_deref())))
            .then_with(|| b.abr_kbps.unwrap_or(0).cmp(&a.abr_kbps.unwrap_or(0)))
            .then_with(|| {
                b.estimated_bytes
                    .unwrap_or(0)
                    .cmp(&a.estimated_bytes.unwrap_or(0))
            })
    });
    if let Some(first) = options.first_mut() {
        first.recommended = true;
    }
    options
}

fn summarize_video(
    video_streams: &[VideoFormatEntry],
    audio_streams: &[VideoFormatEntry],
) -> Vec<VideoOption> {
    let preferred_audio =
        |compatible_ext: &str, preferred_codec: &str| -> Option<&VideoFormatEntry> {
            audio_streams
                .iter()
                .filter(|audio| !is_drc(audio))
                .find(|audio| {
                    audio.ext == compatible_ext || audio.acodec.as_deref() == Some(preferred_codec)
                })
                .or_else(|| audio_streams.iter().find(|audio| !is_drc(audio)))
                .or_else(|| audio_streams.first())
        };
    let best_aac = preferred_audio("m4a", "AAC");
    let best_opus = preferred_audio("webm", "Opus");
    let best_any_audio = audio_streams
        .iter()
        .find(|audio| !is_drc(audio))
        .or_else(|| audio_streams.first());

    type DedupKey = (Option<u32>, Option<u32>, Option<String>, String);
    let mut best_by_key: HashMap<DedupKey, (VideoOption, f64)> = HashMap::new();

    for video in video_streams {
        let fps = rounded_fps(video.fps);
        let (audio_id, audio_codec, container, audio_bytes) = if video.has_audio {
            (None, video.acodec.clone(), video.ext.clone(), Some(0))
        } else {
            let compatible_audio = match (video.vcodec.as_deref(), video.ext.as_str()) {
                (Some("H.264"), "mp4") => best_aac,
                (Some("VP9"), _) => best_opus.or(best_any_audio),
                (Some("AV1"), "mp4") => best_aac.or(best_any_audio),
                _ => best_any_audio,
            };
            match compatible_audio {
                Some(audio) => {
                    let container = if video.ext == "mp4" && audio.ext == "m4a" {
                        "mp4".to_owned()
                    } else {
                        "mkv".to_owned()
                    };
                    (
                        Some(audio.format_id.clone()),
                        audio.acodec.clone(),
                        container,
                        audio.filesize,
                    )
                }
                None => (None, None, video.ext.clone(), Some(0)),
            }
        };

        let selector = match &audio_id {
            Some(audio) => format!("{}+{audio}", video.format_id),
            None => video.format_id.clone(),
        };
        let estimated_bytes = match (video.filesize, audio_bytes) {
            (Some(v), Some(a)) => Some(v.saturating_add(a)),
            (Some(v), None) => Some(v),
            (None, _) => None,
        };
        let key = (video.height, fps, video.vcodec.clone(), container.clone());
        let score = bitrate_of(video);
        let option = VideoOption {
            id: selector.clone(),
            video_format_id: video.format_id.clone(),
            audio_format_id: audio_id,
            format_selector: selector,
            height: video.height,
            width: video.width,
            fps,
            video_codec: video.vcodec.clone(),
            audio_codec,
            container,
            estimated_bytes,
            recommended: false,
        };
        best_by_key
            .entry(key)
            .and_modify(|(existing, best_score)| {
                let candidate_better = (option.estimated_bytes.is_some()
                    && existing.estimated_bytes.is_none())
                    || score > *best_score
                    || (score == *best_score
                        && option.estimated_bytes.unwrap_or(0)
                            > existing.estimated_bytes.unwrap_or(0));
                if candidate_better {
                    *existing = option.clone();
                    *best_score = score;
                }
            })
            .or_insert((option, score));
    }

    let mut options: Vec<VideoOption> = best_by_key.into_values().map(|(opt, _)| opt).collect();
    options.sort_by(|a, b| {
        b.height
            .unwrap_or(0)
            .cmp(&a.height.unwrap_or(0))
            .then_with(|| b.fps.unwrap_or(0).cmp(&a.fps.unwrap_or(0)))
            .then_with(|| {
                codec_rank(b.video_codec.as_deref()).cmp(&codec_rank(a.video_codec.as_deref()))
            })
            .then_with(|| {
                b.estimated_bytes
                    .unwrap_or(0)
                    .cmp(&a.estimated_bytes.unwrap_or(0))
            })
            .then_with(|| a.container.cmp(&b.container))
    });
    if let Some(first) = options.first_mut() {
        first.recommended = true;
    }
    options
}

fn merge_subtitles(
    manual: &[RawSubtitleTrack],
    automatic: &[RawSubtitleTrack],
) -> Vec<SubtitleLanguage> {
    let mut seen = HashSet::new();
    let mut merged = Vec::new();
    for track in manual {
        let code = track.code.trim();
        if !code.is_empty() && seen.insert(code.to_owned()) {
            merged.push(SubtitleLanguage {
                code: code.to_owned(),
                name: track
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
                automatic: false,
            });
        }
    }
    for track in automatic {
        let code = track.code.trim();
        if !code.is_empty() && seen.insert(code.to_owned()) {
            merged.push(SubtitleLanguage {
                code: code.to_owned(),
                name: track
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
                automatic: true,
            });
        }
    }
    merged.sort_by(|a, b| {
        a.automatic
            .cmp(&b.automatic)
            .then_with(|| a.code.cmp(&b.code))
    });
    merged
}

#[derive(Default)]
struct FormatCache {
    order: VecDeque<(String, String)>,
    items: HashMap<(String, String), VideoFormats>,
}

fn cache() -> &'static Mutex<FormatCache> {
    static CACHE: OnceLock<Mutex<FormatCache>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

/// Saves parsed `VideoFormats` for `(site, video_id)` in memory so opening the quality modal is instant.
pub fn remember(site: &str, video_id: &str, formats: VideoFormats) {
    let key = (site.to_owned(), video_id.to_owned());
    let mut guard = lock(cache());
    if !guard.items.contains_key(&key) {
        if guard.order.len() >= KEPT_VIDEOS
            && let Some(evicted) = guard.order.pop_front()
        {
            guard.items.remove(&evicted);
        }
        guard.order.push_back(key.clone());
    }
    guard.items.insert(key, formats);
}

/// Returns cached `VideoFormats` for `(site, video_id)` when present, marked `cached: true`.
pub fn get(site: &str, video_id: &str) -> Option<VideoFormats> {
    let key = (site.to_owned(), video_id.to_owned());
    let guard = lock(cache());
    let mut found = guard.items.get(&key)?.clone();
    found.cached = true;
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(
        id: &str,
        ext: &str,
        height: Option<u32>,
        fps: Option<f64>,
        vcodec: &str,
        acodec: &str,
    ) -> RawFormat {
        RawFormat {
            format_id: Some(id.to_owned()),
            ext: Some(ext.to_owned()),
            width: height.map(|h| (h * 16) / 9),
            height,
            fps,
            vcodec: Some(vcodec.to_owned()),
            acodec: Some(acodec.to_owned()),
            tbr: None,
            vbr: None,
            abr: None,
            filesize: None,
            filesize_approx: None,
            format_note: None,
            language: None,
            ..RawFormat::default()
        }
    }

    #[test]
    fn builds_human_readable_video_and_audio_options_and_filters_storyboards() {
        let formats = vec![
            RawFormat {
                format_id: Some("sb0".to_owned()),
                ext: Some("mhtml".to_owned()),
                format_note: Some("storyboard".to_owned()),
                ..raw("sb0", "mhtml", Some(45), None, "images", "none")
            },
            RawFormat {
                tbr: Some(128.0),
                abr: Some(128.0),
                ..raw("140", "m4a", None, None, "none", "mp4a.40.2")
            },
            RawFormat {
                tbr: Some(129.0),
                abr: Some(129.0),
                format_note: Some("medium, DRC".to_owned()),
                ..raw("140-drc", "m4a", None, None, "none", "mp4a.40.2")
            },
            RawFormat {
                tbr: Some(160.0),
                abr: Some(160.0),
                filesize: Some(400_000.0),
                ..raw("251", "webm", None, None, "none", "opus")
            },
            RawFormat {
                tbr: Some(2500.0),
                filesize: Some(5_000_000.0),
                ..raw("137", "mp4", Some(1080), Some(30.0), "avc1.640028", "none")
            },
            RawFormat {
                tbr: Some(2200.0),
                ..raw(
                    "248",
                    "webm",
                    Some(1080),
                    Some(30.0),
                    "vp09.00.40.08",
                    "none",
                )
            },
            RawFormat {
                tbr: Some(6000.0),
                ..raw("313", "webm", Some(2160), Some(60.0), "vp9", "none")
            },
            RawFormat {
                tbr: Some(1500.0),
                filesize: Some(3_000_000.0),
                ..raw(
                    "22",
                    "mp4",
                    Some(720),
                    Some(30.0),
                    "avc1.64001F",
                    "mp4a.40.2",
                )
            },
        ];
        let manual_subs = vec![RawSubtitleTrack {
            code: "en".to_owned(),
            name: Some("English".to_owned()),
        }];
        let auto_subs = vec![
            RawSubtitleTrack {
                code: "en".to_owned(),
                name: Some("English (auto)".to_owned()),
            },
            RawSubtitleTrack {
                code: "ja".to_owned(),
                name: Some("Japanese".to_owned()),
            },
        ];

        let parsed = build_video_formats(&formats, Some(20.0), &manual_subs, &auto_subs, None);
        assert!(
            !parsed.video_streams.iter().any(|s| s.format_id == "sb0"),
            "storyboard should be filtered out"
        );
        assert_eq!(parsed.video_options.len(), 4);
        assert_eq!(parsed.video_options[0].height, Some(2160));
        assert_eq!(parsed.video_options[0].fps, Some(60));
        assert_eq!(parsed.video_options[0].format_selector, "313+251");
        assert_eq!(parsed.video_options[0].container, "mkv");
        assert!(parsed.video_options[0].recommended);

        let mp4_1080 = parsed
            .video_options
            .iter()
            .find(|o| o.height == Some(1080) && o.video_codec.as_deref() == Some("H.264"))
            .unwrap();
        assert_eq!(mp4_1080.format_selector, "137+140");
        assert_eq!(mp4_1080.container, "mp4");
        // Estimate combines video 5_000_000 + audio (128 * 20 * 125 = 320_000)
        assert_eq!(mp4_1080.estimated_bytes, Some(5_320_000));

        let muxed = parsed
            .video_options
            .iter()
            .find(|o| o.video_format_id == "22")
            .unwrap();
        assert_eq!(muxed.format_selector, "22");
        assert_eq!(muxed.audio_format_id, None);
        assert_eq!(muxed.estimated_bytes, Some(3_000_000));

        // `-drc` should not clutter default Audio Only options, while staying available in raw audio_streams.
        assert_eq!(parsed.audio_options.len(), 2);
        assert!(
            !parsed
                .audio_options
                .iter()
                .any(|o| o.format_id == "140-drc")
        );
        assert!(
            parsed
                .audio_streams
                .iter()
                .any(|s| s.format_id == "140-drc")
        );

        assert_eq!(parsed.subtitles.len(), 2);
        assert_eq!(parsed.subtitles[0].code, "en");
        assert!(!parsed.subtitles[0].automatic);
        assert_eq!(parsed.subtitles[1].code, "ja");
        assert!(parsed.subtitles[1].automatic);
    }

    #[test]
    fn caches_and_converts_quality_selection_to_one_off_preset() {
        let formats = VideoFormats {
            video_options: vec![],
            audio_options: vec![],
            video_streams: vec![],
            audio_streams: vec![],
            subtitles: vec![],
            cached: false,
            clip_preview: None,
        };
        remember("test-site", "vid-cache-1", formats.clone());
        let cached = get("test-site", "vid-cache-1").unwrap();
        assert!(cached.cached);

        let selection = QualitySelection {
            mode: QualityMode::Video,
            format_selector: "137+140".to_owned(),
            container: Some(VideoContainer::Mp4),
            audio_format: None,
            height: Some(1080),
            summary: "1080p MP4".to_owned(),
            embed_subtitles: true,
            subtitle_languages: "en.*,ja".to_owned(),
            clip_range: None,
            exact_cut: false,
        };
        let base = built_in_presets().remove(0);
        let one_off = selection.to_one_off_preset(Some(&base)).unwrap();
        let args = one_off.to_args().unwrap();
        assert_eq!(&args[..2], ["-f", "137+140"]);
        assert!(args.contains(&"--embed-subs".to_owned()));
        assert!(args.contains(&"en.*,ja".to_owned()));
    }

    #[test]
    fn extracts_highest_res_storyboard_and_prefers_progressive_low_res_preview_stream() {
        let formats = vec![
            RawFormat {
                format_id: Some("sb1".to_owned()),
                ext: Some("mhtml".to_owned()),
                width: Some(80),
                height: Some(45),
                vcodec: Some("images".to_owned()),
                acodec: Some("none".to_owned()),
                rows: Some(10),
                columns: Some(10),
                fragments: vec![RawFragment {
                    url: Some("https://i.ytimg.com/sb/low/M0.jpg".to_owned()),
                    path: None,
                    duration: Some(10.0),
                }],
                ..RawFormat::default()
            },
            RawFormat {
                format_id: Some("sb0".to_owned()),
                ext: Some("mhtml".to_owned()),
                width: Some(160),
                height: Some(90),
                vcodec: Some("images".to_owned()),
                acodec: Some("none".to_owned()),
                format_note: Some("storyboard".to_owned()),
                rows: Some(5),
                columns: Some(5),
                fragment_base_url: Some("https://i.ytimg.com/sb/high".to_owned()),
                fragments: vec![
                    RawFragment {
                        url: None,
                        path: Some("M0.jpg".to_owned()),
                        duration: Some(25.0),
                    },
                    RawFragment {
                        url: None,
                        path: Some("M1.jpg".to_owned()),
                        duration: None,
                    },
                ],
                ..RawFormat::default()
            },
            RawFormat {
                url: Some("https://cdn.example/4k.m3u8".to_owned()),
                protocol: Some("m3u8_native".to_owned()),
                ..raw(
                    "hls-4k",
                    "mp4",
                    Some(2160),
                    Some(60.0),
                    "avc1.640028",
                    "mp4a.40.2",
                )
            },
            RawFormat {
                url: Some("https://cdn.example/hevc.mp4".to_owned()),
                protocol: Some("https".to_owned()),
                ..raw(
                    "hevc-360",
                    "mp4",
                    Some(360),
                    Some(30.0),
                    "hev1.1.6.L93.B0",
                    "mp4a.40.2",
                )
            },
            RawFormat {
                url: Some("https://cdn.example/prog-360.mp4".to_owned()),
                protocol: Some("https".to_owned()),
                ..raw(
                    "18",
                    "mp4",
                    Some(360),
                    Some(30.0),
                    "avc1.42001E",
                    "mp4a.40.2",
                )
            },
            RawFormat {
                url: Some("https://cdn.example/video-only-480.mp4".to_owned()),
                protocol: Some("https".to_owned()),
                ..raw("135", "mp4", Some(480), Some(30.0), "avc1.4d401e", "none")
            },
        ];
        let parsed = build_video_formats(&formats, Some(60.0), &[], &[], None);
        assert!(
            parsed
                .video_streams
                .iter()
                .all(|s| !s.format_id.starts_with("sb"))
        );
        let preview = parsed.clip_preview.expect("clip preview");
        let stream = preview.stream.expect("preview stream");
        assert!(stream.token.starts_with("s-"));
        assert_eq!(stream.mime, "video/mp4");
        assert_eq!(stream.height, Some(360));
        assert!(stream.has_audio);

        let sb = preview.storyboard.expect("storyboard");
        assert_eq!(sb.width, 160);
        assert_eq!(sb.height, 90);
        assert_eq!(sb.rows, 5);
        assert_eq!(sb.columns, 5);
        assert_eq!(sb.fragments.len(), 2);
        assert!(sb.fragments[0].token.starts_with("sb-"));
        assert_eq!(sb.fragments[0].duration_seconds, 25.0);
        assert_eq!(sb.fragments[1].duration_seconds, 30.0);
        assert_eq!(sb.total_duration_seconds, 55.0);
    }

    #[test]
    fn falls_back_to_video_only_http_stream_when_no_progressive_stream_exists() {
        let formats = vec![
            RawFormat {
                url: Some("https://cdn.example/hls.m3u8".to_owned()),
                protocol: Some("m3u8".to_owned()),
                ..raw(
                    "hls",
                    "mp4",
                    Some(480),
                    Some(30.0),
                    "avc1.4d401e",
                    "mp4a.40.2",
                )
            },
            RawFormat {
                url: Some("https://cdn.example/dash.mp4".to_owned()),
                protocol: Some("http_dash_segments".to_owned()),
                ..raw(
                    "dash",
                    "mp4",
                    Some(360),
                    Some(30.0),
                    "avc1.42001E",
                    "mp4a.40.2",
                )
            },
            RawFormat {
                url: Some("https://cdn.example/v-480.mp4".to_owned()),
                protocol: Some("https".to_owned()),
                ..raw("135", "mp4", Some(480), Some(30.0), "avc1.4d401e", "none")
            },
        ];
        let parsed = build_video_formats(&formats, Some(120.0), &[], &[], None);
        let stream = parsed
            .clip_preview
            .expect("preview")
            .stream
            .expect("stream");
        assert_eq!(stream.height, Some(480));
        assert!(!stream.has_audio);
    }

    #[test]
    fn prioritizes_original_audio_over_higher_bitrate_dubbed_tracks() {
        let formats = vec![
            RawFormat {
                tbr: Some(119.0),
                abr: Some(119.0),
                language: Some("ta".to_owned()),
                language_preference: Some(-10),
                format_note: Some("medium, Tamil".to_owned()),
                filesize: Some(2_400_000.0),
                ..raw("251-ta", "webm", None, None, "none", "opus")
            },
            RawFormat {
                tbr: Some(118.0),
                abr: Some(118.0),
                language: Some("en-US".to_owned()),
                language_preference: Some(10),
                format_note: Some("medium, original (default)".to_owned()),
                filesize: Some(2_350_000.0),
                ..raw("251-en", "webm", None, None, "none", "opus")
            },
            RawFormat {
                tbr: Some(128.0),
                abr: Some(128.0),
                language: Some("ta".to_owned()),
                language_preference: Some(-10),
                format_note: Some("medium, Tamil".to_owned()),
                filesize: Some(2_600_000.0),
                ..raw("140-ta", "m4a", None, None, "none", "mp4a.40.2")
            },
            RawFormat {
                tbr: Some(127.0),
                abr: Some(127.0),
                language: Some("en-US".to_owned()),
                language_preference: Some(10),
                format_note: Some("medium, original (default)".to_owned()),
                filesize: Some(2_550_000.0),
                ..raw("140-en", "m4a", None, None, "none", "mp4a.40.2")
            },
            RawFormat {
                tbr: Some(4000.0),
                filesize: Some(50_000_000.0),
                ..raw("137", "mp4", Some(1080), Some(30.0), "avc1.640028", "none")
            },
            RawFormat {
                tbr: Some(3800.0),
                filesize: Some(48_000_000.0),
                ..raw(
                    "248",
                    "webm",
                    Some(1080),
                    Some(30.0),
                    "vp09.00.40.08",
                    "none",
                )
            },
        ];
        let parsed = build_video_formats(&formats, Some(160.0), &[], &[], None);
        assert_eq!(parsed.audio_options[0].format_id, "251-en");
        assert!(parsed.audio_options[0].recommended);
        assert!(parsed.audio_options[0].is_original);
        assert_eq!(parsed.audio_options[0].language_preference, Some(10));
        let ta_opus = parsed
            .audio_options
            .iter()
            .find(|opt| opt.format_id == "251-ta")
            .unwrap();
        assert!(!ta_opus.is_original);
        assert_eq!(ta_opus.language_preference, Some(-10));

        let mp4_1080 = parsed
            .video_options
            .iter()
            .find(|opt| opt.video_format_id == "137")
            .unwrap();
        assert_eq!(mp4_1080.audio_format_id.as_deref(), Some("140-en"));
        let vp9_1080 = parsed
            .video_options
            .iter()
            .find(|opt| opt.video_format_id == "248")
            .unwrap();
        assert_eq!(vp9_1080.audio_format_id.as_deref(), Some("251-en"));
    }

    #[test]
    fn falls_back_to_video_language_when_audio_tracks_lack_original_markers() {
        let formats = vec![
            RawFormat {
                tbr: Some(130.0),
                abr: Some(130.0),
                language: Some("en".to_owned()),
                ..raw("251-en", "webm", None, None, "none", "opus")
            },
            RawFormat {
                tbr: Some(115.0),
                abr: Some(115.0),
                language: Some("ja-JP".to_owned()),
                ..raw("251-ja", "webm", None, None, "none", "opus")
            },
        ];
        let headers = HashMap::new();
        let ctx = PreviewSourceContext {
            http_headers: &headers,
            cookies: None,
            video_language: Some("ja"),
        };
        let parsed = build_video_formats(&formats, Some(120.0), &[], &[], Some(&ctx));
        assert_eq!(parsed.audio_options[0].format_id, "251-ja");
        assert!(parsed.audio_options[0].is_original);
        assert!(parsed.audio_options[0].recommended);
        assert!(!parsed.audio_options[1].is_original);
    }
}
