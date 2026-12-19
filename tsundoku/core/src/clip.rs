//! Video clip / time-range trimming (`TSUN-131`): normalizes start/end bounds, formats yt-dlp `--download-sections`
//! arguments, and builds Windows-safe filename suffixes so trimmed clips never collide with full downloads.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Inclusive start and end timestamp (in whole seconds) for downloading part of a video with `yt-dlp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClipRange {
    #[ts(type = "number")]
    pub start_seconds: u64,
    #[ts(type = "number")]
    pub end_seconds: u64,
}

impl ClipRange {
    /// Clamps `self` to `duration_seconds` when known, returning `None` when the range is empty (`start >= end`)
    /// or covers the entire video (`0..duration`) so full-video downloads omit `--download-sections`.
    pub fn normalized(self, duration_seconds: Option<f64>) -> Option<Self> {
        let max_end = duration_seconds
            .filter(|duration| duration.is_finite() && *duration > 0.0)
            .map(|duration| duration.round() as u64);
        let end = match max_end {
            Some(max) => self.end_seconds.min(max),
            None => self.end_seconds,
        };
        if self.start_seconds >= end {
            return None;
        }
        if self.start_seconds == 0 && max_end.is_some_and(|max| end >= max) {
            return None;
        }
        Some(Self {
            start_seconds: self.start_seconds,
            end_seconds: end,
        })
    }

    /// Formats `self` for `yt-dlp --download-sections` (e.g. `*00:01:05-00:02:30`).
    pub fn yt_dlp_section(&self) -> String {
        format!(
            "*{}-{}",
            format_yt_dlp_time(self.start_seconds),
            format_yt_dlp_time(self.end_seconds)
        )
    }

    /// Windows-safe filename suffix with zero forbidden characters (e.g. ` [01m05s-02m30s]` or
    /// ` [00h01m05s-01h02m30s]` for clips reaching an hour).
    pub fn filename_suffix(&self) -> String {
        let include_hours = self.end_seconds >= 3600;
        let format_stamp = |seconds: u64| {
            let hours = seconds / 3600;
            let minutes = (seconds % 3600) / 60;
            let secs = seconds % 60;
            if include_hours {
                format!("{hours:02}h{minutes:02}m{secs:02}s")
            } else {
                format!("{minutes:02}m{secs:02}s")
            }
        };
        format!(
            " [{}-{}]",
            format_stamp(self.start_seconds),
            format_stamp(self.end_seconds)
        )
    }
}

/// Formats whole seconds as `HH:MM:SS` for `yt-dlp --download-sections`.
pub fn format_yt_dlp_time(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    format!("{hours:02}:{minutes:02}:{secs:02}")
}

/// Inserts `clip.filename_suffix()` before `.%(ext)s` (or the final extension dot after the last path separator).
pub fn append_clip_suffix_to_template(template: &str, clip: ClipRange) -> String {
    let suffix = clip.filename_suffix();
    if let Some(stem) = template.strip_suffix(".%(ext)s") {
        return format!("{stem}{suffix}.%(ext)s");
    }
    let after_sep = template.rfind(['/', '\\']).map_or(0, |index| index + 1);
    if let Some(relative_dot) = template[after_sep..].rfind('.') {
        let dot = after_sep + relative_dot;
        return format!("{}{suffix}{}", &template[..dot], &template[dot..]);
    }
    format!("{template}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_clamps_clip_ranges() {
        assert_eq!(
            ClipRange {
                start_seconds: 0,
                end_seconds: 19,
            }
            .normalized(Some(19.0)),
            None,
            "full video omits clip range"
        );
        assert_eq!(
            ClipRange {
                start_seconds: 0,
                end_seconds: 30,
            }
            .normalized(Some(19.2)),
            None,
            "clamped full video omits clip range"
        );
        assert_eq!(
            ClipRange {
                start_seconds: 10,
                end_seconds: 10,
            }
            .normalized(Some(60.0)),
            None
        );
        assert_eq!(
            ClipRange {
                start_seconds: 25,
                end_seconds: 10,
            }
            .normalized(Some(60.0)),
            None
        );
        assert_eq!(
            ClipRange {
                start_seconds: 5,
                end_seconds: 90,
            }
            .normalized(Some(60.4)),
            Some(ClipRange {
                start_seconds: 5,
                end_seconds: 60,
            })
        );
        assert_eq!(
            ClipRange {
                start_seconds: 5,
                end_seconds: 20,
            }
            .normalized(None),
            Some(ClipRange {
                start_seconds: 5,
                end_seconds: 20,
            })
        );
    }

    #[test]
    fn formats_yt_dlp_sections_and_windows_safe_suffixes() {
        let short = ClipRange {
            start_seconds: 65,
            end_seconds: 150,
        };
        assert_eq!(short.yt_dlp_section(), "*00:01:05-00:02:30");
        assert_eq!(short.filename_suffix(), " [01m05s-02m30s]");

        let long = ClipRange {
            start_seconds: 65,
            end_seconds: 3750,
        };
        assert_eq!(long.yt_dlp_section(), "*00:01:05-01:02:30");
        assert_eq!(long.filename_suffix(), " [00h01m05s-01h02m30s]");

        for forbidden in ['<', '>', ':', '"', '/', '\\', '|', '?', '*'] {
            assert!(!short.filename_suffix().contains(forbidden));
            assert!(!long.filename_suffix().contains(forbidden));
        }
    }

    #[test]
    fn appends_suffix_to_output_templates() {
        let clip = ClipRange {
            start_seconds: 3,
            end_seconds: 12,
        };
        assert_eq!(
            append_clip_suffix_to_template("%(title).150B [%(id)s].%(ext)s", clip),
            "%(title).150B [%(id)s] [00m03s-00m12s].%(ext)s"
        );
        assert_eq!(
            append_clip_suffix_to_template("My Clip.%(ext)s", clip),
            "My Clip [00m03s-00m12s].%(ext)s"
        );
        assert_eq!(
            append_clip_suffix_to_template("folder.v1/video.mp4", clip),
            "folder.v1/video [00m03s-00m12s].mp4"
        );
        assert_eq!(
            append_clip_suffix_to_template("folder.v1/video", clip),
            "folder.v1/video [00m03s-00m12s]"
        );
    }
}
