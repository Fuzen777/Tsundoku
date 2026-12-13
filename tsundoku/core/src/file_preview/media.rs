//! On-demand `ffprobe` inspection and `ffmpeg` remux / transcode / image conversion for files WebView2 can't play natively.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::cancel::CancelToken;
use crate::process::{self, ProgramCommand};
use crate::tools::{ToolId, ToolManager};

use super::cache::PreviewCache;
use super::classify::PreviewKind;

const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const TRANSCODE_TIMEOUT: Duration = Duration::from_secs(180);

/// Why `ffmpeg` prepared a cached media asset, surfaced gently in UI tooltips/subtitles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TranscodeReason {
    Native,
    Remuxed,
    Transcoded,
    ConvertedImage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeStreams {
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionPlan {
    pub output_ext: &'static str,
    pub mime: &'static str,
    pub reason: TranscodeReason,
    pub ffmpeg_args: Vec<String>,
}

#[derive(Deserialize)]
struct FfprobeOutput {
    #[serde(default)]
    streams: Vec<FfprobeStream>,
}

#[derive(Deserialize)]
struct FfprobeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
}

/// Parses `ffprobe -v quiet -print_format json -show_streams` JSON output.
pub fn parse_ffprobe_json(raw: &str) -> Option<ProbeStreams> {
    let parsed: FfprobeOutput = serde_json::from_str(raw).ok()?;
    let mut video_codec = None;
    let mut audio_codec = None;
    for stream in parsed.streams {
        let kind = stream.codec_type.as_deref().unwrap_or_default();
        let codec = stream
            .codec_name
            .map(|c| c.trim().to_ascii_lowercase())
            .filter(|c| !c.is_empty());
        if kind == "video" && video_codec.is_none() {
            video_codec = codec;
        } else if kind == "audio" && audio_codec.is_none() {
            audio_codec = codec;
        }
    }
    Some(ProbeStreams {
        video_codec,
        audio_codec,
    })
}

fn is_webm_video(codec: &str) -> bool {
    matches!(codec, "vp8" | "vp9" | "av1")
}

fn is_webm_audio(codec: Option<&str>) -> bool {
    matches!(codec, None | Some("opus" | "vorbis"))
}

fn is_mp4_audio(codec: Option<&str>) -> bool {
    matches!(codec, None | Some("aac" | "mp3"))
}

/// Chooses the fastest `ffmpeg` pipeline that WebView2's Chromium engine can decode natively.
pub fn plan_media_conversion(
    kind: PreviewKind,
    source_ext: &str,
    streams: Option<&ProbeStreams>,
) -> Option<ConversionPlan> {
    match kind {
        PreviewKind::Image => Some(ConversionPlan {
            output_ext: "png",
            mime: "image/png",
            reason: TranscodeReason::ConvertedImage,
            ffmpeg_args: vec![
                "-frames:v".to_owned(),
                "1".to_owned(),
                "-f".to_owned(),
                "image2".to_owned(),
            ],
        }),
        PreviewKind::Audio => Some(ConversionPlan {
            output_ext: "m4a",
            mime: "audio/mp4",
            reason: TranscodeReason::Transcoded,
            ffmpeg_args: vec![
                "-vn".to_owned(),
                "-c:a".to_owned(),
                "aac".to_owned(),
                "-b:a".to_owned(),
                "192k".to_owned(),
                "-movflags".to_owned(),
                "+faststart".to_owned(),
            ],
        }),
        PreviewKind::Video => {
            let vcodec = streams.and_then(|s| s.video_codec.as_deref());
            let acodec = streams.and_then(|s| s.audio_codec.as_deref());
            if let Some(video) = vcodec {
                if is_webm_video(video) && is_webm_audio(acodec) {
                    return Some(ConversionPlan {
                        output_ext: "webm",
                        mime: "video/webm",
                        reason: TranscodeReason::Remuxed,
                        ffmpeg_args: vec!["-c".to_owned(), "copy".to_owned()],
                    });
                }
                if video == "h264" && is_mp4_audio(acodec) {
                    return Some(ConversionPlan {
                        output_ext: "mp4",
                        mime: "video/mp4",
                        reason: TranscodeReason::Remuxed,
                        ffmpeg_args: vec![
                            "-c".to_owned(),
                            "copy".to_owned(),
                            "-movflags".to_owned(),
                            "+faststart".to_owned(),
                        ],
                    });
                }
                if video == "h264" {
                    return Some(ConversionPlan {
                        output_ext: "mp4",
                        mime: "video/mp4",
                        reason: TranscodeReason::Transcoded,
                        ffmpeg_args: vec![
                            "-c:v".to_owned(),
                            "copy".to_owned(),
                            "-c:a".to_owned(),
                            "aac".to_owned(),
                            "-b:a".to_owned(),
                            "192k".to_owned(),
                            "-movflags".to_owned(),
                            "+faststart".to_owned(),
                        ],
                    });
                }
            }
            let _ = source_ext;
            Some(ConversionPlan {
                output_ext: "mp4",
                mime: "video/mp4",
                reason: TranscodeReason::Transcoded,
                ffmpeg_args: vec![
                    "-c:v".to_owned(),
                    "libx264".to_owned(),
                    "-preset".to_owned(),
                    "veryfast".to_owned(),
                    "-crf".to_owned(),
                    "23".to_owned(),
                    "-pix_fmt".to_owned(),
                    "yuv420p".to_owned(),
                    "-c:a".to_owned(),
                    "aac".to_owned(),
                    "-b:a".to_owned(),
                    "192k".to_owned(),
                    "-movflags".to_owned(),
                    "+faststart".to_owned(),
                ],
            })
        }
        _ => None,
    }
}

fn ffprobe_beside(ffmpeg: &Path) -> PathBuf {
    let name = if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    ffmpeg.with_file_name(name)
}

fn probe_streams(ffprobe: &Path, input: &Path, cancel: &CancelToken) -> Option<ProbeStreams> {
    if !ffprobe.is_file() {
        return None;
    }
    let command = ProgramCommand::new(ffprobe).args([
        "-v",
        "quiet",
        "-print_format",
        "json",
        "-show_streams",
        &input.display().to_string(),
    ]);
    let out = process::run_collecting_with_cancel(&command, cancel, PROBE_TIMEOUT).ok()?;
    if !out.status.success() {
        return None;
    }
    let json: String = out.stdout().collect::<Vec<_>>().join("\n");
    parse_ffprobe_json(&json)
}

pub fn prepare_cached_media(
    tools: &ToolManager,
    cache: &PreviewCache,
    source_path: &Path,
    kind: PreviewKind,
    cancel: &CancelToken,
) -> Result<(String, &'static str, TranscodeReason), super::FilePreviewError> {
    let ffmpeg = tools
        .executable(ToolId::Ffmpeg)
        .ok_or(super::FilePreviewError::FfmpegUnavailable)?;
    let source_ext = source_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let streams = (kind == PreviewKind::Video)
        .then(|| probe_streams(&ffprobe_beside(&ffmpeg), source_path, cancel))
        .flatten();
    if cancel.is_cancelled() {
        return Err(super::FilePreviewError::Cancelled);
    }
    let plan = plan_media_conversion(kind, &source_ext, streams.as_ref()).ok_or_else(|| {
        super::FilePreviewError::TranscodeFailed {
            detail: "unsupported conversion kind".to_owned(),
        }
    })?;
    let variant = format!(
        "preview-{}",
        match plan.reason {
            TranscodeReason::Native => "native",
            TranscodeReason::Remuxed => "remux",
            TranscodeReason::Transcoded => "x264",
            TranscodeReason::ConvertedImage => "img",
        }
    );
    let cache_key = PreviewCache::key_for_file(source_path, &variant, plan.output_ext);
    if cache.existing(&cache_key).is_some() {
        return Ok((cache_key, plan.mime, plan.reason));
    }

    let final_path =
        cache
            .path_for(&cache_key)
            .ok_or_else(|| super::FilePreviewError::TranscodeFailed {
                detail: "invalid preview cache key".to_owned(),
            })?;
    let part_path = final_path.with_extension(format!("part.{}", plan.output_ext));
    let mut command = ProgramCommand::new(&ffmpeg).args([
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-nostdin".to_owned(),
        "-y".to_owned(),
        "-i".to_owned(),
        source_path.display().to_string(),
    ]);
    command = command.args(plan.ffmpeg_args.clone());
    command = command.arg(part_path.display().to_string());

    let collected = process::run_collecting_with_cancel(&command, cancel, TRANSCODE_TIMEOUT);
    match collected {
        Ok(out) if out.status.success() => {
            cache.commit_part(&part_path, &cache_key).map_err(|error| {
                super::FilePreviewError::TranscodeFailed {
                    detail: error.to_string(),
                }
            })?;
            Ok((cache_key, plan.mime, plan.reason))
        }
        Ok(out) => {
            let _ = std::fs::remove_file(&part_path);
            let detail = out
                .last_line()
                .unwrap_or("ffmpeg exited with an error")
                .to_owned();
            Err(super::FilePreviewError::TranscodeFailed { detail })
        }
        Err(process::RunError::Cancelled) => {
            let _ = std::fs::remove_file(&part_path);
            Err(super::FilePreviewError::Cancelled)
        }
        Err(error) => {
            let _ = std::fs::remove_file(&part_path);
            Err(super::FilePreviewError::TranscodeFailed {
                detail: error.to_string(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffprobe_and_prefers_fast_copy_remux_when_codecs_are_webview_native() {
        let vp9_opus = r#"{"streams":[{"codec_type":"video","codec_name":"vp9"},{"codec_type":"audio","codec_name":"opus"}]}"#;
        let streams = parse_ffprobe_json(vp9_opus).unwrap();
        let plan = plan_media_conversion(PreviewKind::Video, "mkv", Some(&streams)).unwrap();
        assert_eq!(plan.reason, TranscodeReason::Remuxed);
        assert_eq!(plan.output_ext, "webm");
        assert_eq!(plan.mime, "video/webm");
        assert_eq!(plan.ffmpeg_args, ["-c", "copy"]);

        let h264_aac = r#"{"streams":[{"codec_type":"video","codec_name":"h264"},{"codec_type":"audio","codec_name":"aac"}]}"#;
        let streams = parse_ffprobe_json(h264_aac).unwrap();
        let plan = plan_media_conversion(PreviewKind::Video, "mkv", Some(&streams)).unwrap();
        assert_eq!(plan.reason, TranscodeReason::Remuxed);
        assert_eq!(plan.output_ext, "mp4");
        assert_eq!(plan.mime, "video/mp4");

        let hevc_flac = r#"{"streams":[{"codec_type":"video","codec_name":"hevc"},{"codec_type":"audio","codec_name":"flac"}]}"#;
        let streams = parse_ffprobe_json(hevc_flac).unwrap();
        let plan = plan_media_conversion(PreviewKind::Video, "mkv", Some(&streams)).unwrap();
        assert_eq!(plan.reason, TranscodeReason::Transcoded);
        assert!(plan.ffmpeg_args.contains(&"libx264".to_owned()));

        let heic = plan_media_conversion(PreviewKind::Image, "heic", None).unwrap();
        assert_eq!(heic.reason, TranscodeReason::ConvertedImage);
        assert_eq!(heic.output_ext, "png");
    }
}
