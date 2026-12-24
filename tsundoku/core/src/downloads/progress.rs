//! yt-dlp's progress, as lines Tsundoku asks it to print with `--progress-template`: a marker, then JSON.

use std::time::{Duration, Instant};

use serde::Deserialize;

use super::{DownloadProgress, DownloadStage};
use crate::process::JobIo;
use crate::rolling_rate::RollingRate;

const MARKER: &str = "@@tsundoku ";

/// The `--progress-template` values: one for downloads, with the format's codecs to tell video from audio, one for
/// postprocessors (merging, converting, embedding). Only the fields Tsundoku reads are printed.
pub(crate) fn templates() -> [String; 2] {
    [
        format!(
            "download:{MARKER}{{\"stage\":\"download\",\
             \"progress\":%(progress.{{status,downloaded_bytes,total_bytes,total_bytes_estimate,speed,eta}})j,\
             \"vcodec\":%(info.vcodec)j,\"acodec\":%(info.acodec)j}}"
        ),
        format!(
            "postprocess:{MARKER}{{\"stage\":\"postprocess\",\"progress\":%(progress.{{status,postprocessor}})j}}"
        ),
    ]
}

#[derive(Deserialize)]
struct ProgressLine {
    stage: String,
    progress: ProgressFields,
    vcodec: Option<String>,
    acodec: Option<String>,
}

#[derive(Deserialize)]
struct ProgressFields {
    status: Option<String>,
    downloaded_bytes: Option<f64>,
    total_bytes: Option<f64>,
    total_bytes_estimate: Option<f64>,
    speed: Option<f64>,
    eta: Option<f64>,
    postprocessor: Option<String>,
}

/// Reads one of Tsundoku's progress lines; `None` for any other line yt-dlp prints.
pub(crate) fn parse_line(line: &str) -> Option<DownloadProgress> {
    let parsed: ProgressLine = serde_json::from_str(line.strip_prefix(MARKER)?).ok()?;
    let fields = parsed.progress;
    match parsed.stage.as_str() {
        "download" => {
            let total = fields
                .total_bytes
                .or(fields.total_bytes_estimate)
                .filter(|total| *total > 0.0);
            let finished = fields.status.as_deref() == Some("finished");
            Some(DownloadProgress {
                stage: download_stage(parsed.vcodec.as_deref(), parsed.acodec.as_deref()),
                fraction: if finished {
                    Some(1.0)
                } else {
                    fields
                        .downloaded_bytes
                        .zip(total)
                        .map(|(downloaded, total)| (downloaded / total).clamp(0.0, 1.0))
                },
                downloaded_bytes: fields.downloaded_bytes.map(to_whole),
                total_bytes: total.map(to_whole),
                // A finished format's average speed would linger while the next starts or the files are merged.
                speed: fields.speed.filter(|_| !finished),
                eta: fields.eta.map(to_whole),
                ..DownloadProgress::at(DownloadStage::Downloading)
            })
        }
        "postprocess" => Some(DownloadProgress::at(postprocessor_stage(
            fields.postprocessor.as_deref().unwrap_or_default(),
        ))),
        _ => None,
    }
}

/// yt-dlp downloads a video's best video and audio formats one after the other, each with its own codecs; a format
/// with both is a single file. An unknown codec ("NA" or missing, as some sites give) can't tell which.
fn download_stage(vcodec: Option<&str>, acodec: Option<&str>) -> DownloadStage {
    match (known_codec(vcodec), known_codec(acodec)) {
        (Some("none"), _) => DownloadStage::DownloadingAudio,
        (Some(_), Some("none")) => DownloadStage::DownloadingVideo,
        _ => DownloadStage::Downloading,
    }
}

/// yt-dlp's postprocessor names, as its progress reports them.
fn postprocessor_stage(name: &str) -> DownloadStage {
    match name {
        "Merger" => DownloadStage::Merging,
        "ExtractAudio" | "VideoConvertor" | "VideoRemuxer" => DownloadStage::Converting,
        "Metadata" | "EmbedThumbnail" | "EmbedSubtitle" => DownloadStage::Embedding,
        "MoveFiles" => DownloadStage::Finishing,
        _ => DownloadStage::Processing,
    }
}

/// What a yt-dlp run's speed is when yt-dlp doesn't say: while it downloads fragments (HLS, DASH) it often gives
/// none, and while it hands the download to ffmpeg it prints no progress at all. Then the speed comes from what the
/// run's processes received over the network (`JobIo::other`), over the last moment and a half.
pub(crate) struct YtDlpMeter {
    rate: RollingRate,
    /// The last progress yt-dlp gave, and when.
    last: Option<(Instant, DownloadProgress)>,
    /// The speed last given in its stead, so a silent run reports only when it changes.
    filled: Option<f64>,
}

/// How long yt-dlp stays silent mid-download before its progress is given again with the measured speed.
const SILENT_AFTER: Duration = Duration::from_millis(1_500);

impl YtDlpMeter {
    pub(crate) fn new() -> Self {
        Self {
            rate: RollingRate::new(),
            last: None,
            filled: None,
        }
    }

    /// A progress line yt-dlp printed, with the measured speed where it gave none mid-download.
    pub(crate) fn line(
        &mut self,
        mut progress: DownloadProgress,
        now: Instant,
    ) -> DownloadProgress {
        if progress.speed.is_none() && downloading(&progress) {
            progress.speed = self.rate.speed().map(f64::round);
        }
        self.filled = None;
        self.last = Some((now, progress.clone()));
        progress
    }

    /// A poll while the run goes on, with what it received so far: its last progress again with the measured speed,
    /// once yt-dlp has been silent mid-download for a while and that speed changed.
    pub(crate) fn tick(&mut self, now: Instant, io: Option<JobIo>) -> Option<DownloadProgress> {
        self.rate.sample(now, io?.other);
        let (at, last) = self.last.as_ref()?;
        if now.saturating_duration_since(*at) < SILENT_AFTER || !downloading(last) {
            return None;
        }
        let speed = self.rate.speed().map(f64::round);
        if speed.is_none() || speed == self.filled {
            return None;
        }
        self.filled = speed;
        Some(DownloadProgress {
            speed,
            eta: None,
            ..last.clone()
        })
    }
}

/// Whether yt-dlp is downloading a format and hasn't finished it.
fn downloading(progress: &DownloadProgress) -> bool {
    matches!(
        progress.stage,
        DownloadStage::Downloading
            | DownloadStage::DownloadingVideo
            | DownloadStage::DownloadingAudio
    ) && progress.fraction.is_none_or(|fraction| fraction < 1.0)
}

fn known_codec(codec: Option<&str>) -> Option<&str> {
    codec.filter(|codec| *codec != "NA")
}

fn to_whole(value: f64) -> u64 {
    value.max(0.0).round() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines yt-dlp 2026.10.26 printed downloading jNQXAC9IVRw with Best Video, then converting it to MP3.
    const VIDEO_STARTED: &str = r#"@@tsundoku {"stage":"download","progress":{"status": "downloading", "downloaded_bytes": 1024, "total_bytes": 223779, "speed": null, "eta": null},"vcodec":"av01.0.00M.08.0.110.05.01.06.0","acodec":"none"}"#;
    const VIDEO_FINISHED: &str = r#"@@tsundoku {"stage":"download","progress":{"status": "finished", "downloaded_bytes": 223779, "total_bytes": 223779, "speed": 2758519.0910790176},"vcodec":"av01.0.00M.08.0.110.05.01.06.0","acodec":"none"}"#;
    const AUDIO: &str = r#"@@tsundoku {"stage":"download","progress":{"status": "downloading", "downloaded_bytes": 126091, "total_bytes": 252182, "speed": 655220.0299008391, "eta": 0.4},"vcodec":"none","acodec":"opus"}"#;
    const MERGER: &str = r#"@@tsundoku {"stage":"postprocess","progress":{"status": "started", "postprocessor": "Merger"}}"#;

    #[test]
    fn fills_in_the_speed_yt_dlp_leaves_out() {
        let start = Instant::now();
        let ms = Duration::from_millis;
        let io = |other| {
            Some(JobIo {
                other,
                ..JobIo::default()
            })
        };
        let mut meter = YtDlpMeter::new();
        assert_eq!(meter.tick(start, io(0)), None, "nothing to give again yet");
        let first = meter.line(parse_line(VIDEO_STARTED).unwrap(), start);
        assert_eq!(first.speed, None, "no speed measured yet");
        assert_eq!(
            meter.tick(start + ms(500), io(500_000)),
            None,
            "yt-dlp spoke just now"
        );
        let next = meter.line(parse_line(VIDEO_STARTED).unwrap(), start + ms(600));
        assert_eq!(next.speed, Some(1_000_000.0));

        // Handed to ffmpeg: no progress lines, so its last one comes again with the measured speed.
        assert_eq!(meter.tick(start + ms(1_000), io(1_000_000)), None);
        let silent = meter.tick(start + ms(2_500), io(2_500_000)).unwrap();
        assert_eq!(silent.speed, Some(1_000_000.0));
        assert_eq!(silent.stage, DownloadStage::DownloadingVideo);
        assert_eq!(
            meter.tick(start + ms(3_000), io(3_000_000)),
            None,
            "unchanged"
        );
        let stalled = (6..=9)
            .filter_map(|step| meter.tick(start + ms(step * 500), io(3_000_000)))
            .last();
        assert_eq!(stalled.unwrap().speed, Some(0.0));

        // Merging writes files but receives nothing, and is never given a speed.
        meter.line(parse_line(MERGER).unwrap(), start + ms(5_000));
        assert_eq!(meter.tick(start + ms(7_000), io(3_000_000)), None);
        // Nor is a format yt-dlp finished, nor anything where Windows can't tell.
        let finished = meter.line(parse_line(VIDEO_FINISHED).unwrap(), start + ms(7_500));
        assert_eq!(finished.speed, None);
        assert_eq!(meter.tick(start + ms(9_500), None), None);
    }

    #[test]
    fn reads_download_progress() {
        let progress = parse_line(VIDEO_STARTED).unwrap();
        assert_eq!(progress.stage, DownloadStage::DownloadingVideo);
        assert_eq!(progress.downloaded_bytes, Some(1024));
        assert_eq!(progress.total_bytes, Some(223_779));
        assert!((progress.fraction.unwrap() - 1024.0 / 223_779.0).abs() < 1e-9);
        assert_eq!((progress.speed, progress.eta), (None, None));

        let finished = parse_line(VIDEO_FINISHED).unwrap();
        assert_eq!(finished.fraction, Some(1.0));
        assert_eq!(finished.speed, None, "its average speed doesn't linger");

        let audio = parse_line(AUDIO).unwrap();
        assert_eq!(audio.stage, DownloadStage::DownloadingAudio);
        assert_eq!(audio.fraction, Some(0.5));
        assert_eq!(audio.eta, Some(0));
    }

    #[test]
    fn falls_back_on_the_estimated_size() {
        let line = r#"@@tsundoku {"stage":"download","progress":{"status":"downloading","downloaded_bytes":50,"total_bytes_estimate":200},"vcodec":"avc1","acodec":"mp4a"}"#;
        let progress = parse_line(line).unwrap();
        assert_eq!(
            progress.stage,
            DownloadStage::Downloading,
            "a format with both is one file"
        );
        assert_eq!(
            (progress.total_bytes, progress.fraction),
            (Some(200), Some(0.25))
        );
    }

    #[test]
    fn treats_unknown_codecs_as_a_plain_download() {
        let line = r#"@@tsundoku {"stage":"download","progress":{"status":"downloading","downloaded_bytes":5},"vcodec":"NA","acodec":"NA"}"#;
        let progress = parse_line(line).unwrap();
        assert_eq!(progress.stage, DownloadStage::Downloading);
        assert_eq!(progress.fraction, None, "no size, no fraction");
    }

    #[test]
    fn names_postprocessing_stages() {
        assert_eq!(parse_line(MERGER).unwrap().stage, DownloadStage::Merging);
        let stage = |name: &str| postprocessor_stage(name);
        assert_eq!(stage("ExtractAudio"), DownloadStage::Converting);
        assert_eq!(stage("EmbedThumbnail"), DownloadStage::Embedding);
        assert_eq!(stage("Metadata"), DownloadStage::Embedding);
        assert_eq!(stage("MoveFiles"), DownloadStage::Finishing);
        assert_eq!(stage("SponsorBlock"), DownloadStage::Processing);
    }

    #[test]
    fn ignores_other_lines() {
        assert!(parse_line("[download] Destination: video.mp4").is_none());
        assert!(parse_line("@@tsundoku not json").is_none());
    }

    #[test]
    fn templates_print_the_marker() {
        let [download, postprocess] = templates();
        assert!(download.starts_with("download:@@tsundoku {\"stage\":\"download\""));
        assert!(download.ends_with("\"acodec\":%(info.acodec)j}"));
        assert!(postprocess.starts_with("postprocess:@@tsundoku "));
    }
}
