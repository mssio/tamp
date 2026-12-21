#[test]
fn recipe_contract() {
    let p = Path::new("/tmp/A '$.v1.mov");
    let m=crate::probe::parse_probe(br#"{"streams":[{"index":0,"codec_type":"video","codec_name":"hevc","pix_fmt":"yuv420p10le","color_transfer":"smpte2084"},{"index":1,"codec_type":"audio","codec_name":"aac"},{"index":2,"codec_type":"subtitle","codec_name":"hdmv_pgs_subtitle"}]}"#).unwrap();
    for mode in MODES {
        let r = recipe(
            p,
            Path::new("/tmp/test.mov"),
            &m,
            mode,
            Settings::default().quality[mode as usize],
            false,
        )
        .unwrap();
        assert_eq!(
            r.args
                .iter()
                .filter(|v| v.as_os_str() == p.as_os_str())
                .count(),
            1
        );
        assert!(r.args.contains(&"-xerror".into()));
        if mode == Mode::Vt {
            assert!(r.args.contains(&"p010le".into()));
            assert!(!r.args.contains(&"0:2".into()));
            assert_eq!(r.warnings.len(), 2);
        }
    }
    assert_eq!(
        target(p, Mode::X265),
        PathBuf::from("/tmp/A '$.v1-x265.mov")
    );
}
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};
use tamp_shared::*;
pub struct Recipe {
    pub args: Vec<OsString>,
    pub warnings: Vec<String>,
}
pub fn target(input: &Path, m: Mode) -> PathBuf {
    let mut n = input.file_stem().unwrap_or_default().to_owned();
    n.push(["-av1.mkv", "-x265.mov", "-vt.mov"][m as usize]);
    input.with_file_name(n)
}
pub fn recipe(
    input: &Path,
    temp: &Path,
    media: &Media,
    m: Mode,
    q: Quality,
    best_effort: bool,
) -> Result<Recipe, String> {
    let mut args: Vec<OsString> = vec![];
    macro_rules! add{($($a:expr),*)=>{$(args.push(OsString::from($a));)*}}
    add!(
        "-hide_banner",
        "-n",
        "-nostdin",
        "-loglevel",
        "level+warning",
        "-progress",
        "pipe:1"
    );
    if !best_effort {
        add!("-xerror");
    }
    let mkv = m == Mode::Av1;
    if !mkv {
        add!("-hwaccel", "videotoolbox");
    }
    add!("-i", input);
    let mut warnings = vec![];
    if media.hdr {
        warnings.push(
            if media.dolby {
                "Dolby Vision metadata may be lost"
            } else {
                "HDR preservation uncertain"
            }
            .to_owned(),
        );
    }
    for (i, s) in media.streams.iter().enumerate() {
        let keep = i == 0
            || match s.kind.as_str() {
                "audio" => {
                    matches!(
                        s.codec.as_str(),
                        "aac" | "ac3" | "eac3" | "mp3" | "alac" | "pcm_s16le" | "pcm_s24le"
                    ) || mkv
                        && matches!(
                            s.codec.as_str(),
                            "opus" | "flac" | "vorbis" | "dts" | "truehd"
                        )
                }
                "subtitle" => {
                    if mkv {
                        matches!(
                            s.codec.as_str(),
                            "ass" | "subrip" | "hdmv_pgs_subtitle" | "dvd_subtitle" | "webvtt"
                        )
                    } else {
                        s.codec == "mov_text"
                    }
                }
                "attachment" => mkv,
                _ => false,
            };
        if keep {
            add!("-map", format!("0:{}", s.index));
        } else {
            warnings.push(format!(
                "Omit {} #{} {} {}",
                s.kind, s.index, s.codec, s.language
            ));
        }
    }
    add!("-map_metadata", "0", "-map_chapters", "0");
    let (lo, hi) = m.bounds();
    if !(lo..=hi).contains(&q.0) {
        return Err("Invalid quality".into());
    }
    if mkv {
        add!(
            "-c",
            "copy",
            "-c:v:0",
            "libsvtav1",
            "-crf",
            q.0.to_string(),
            "-preset",
            "6",
            "-pix_fmt",
            "yuv420p10le"
        );
    } else {
        if m == Mode::X265 {
            add!(
                "-c:v",
                "libx265",
                "-crf",
                q.0.to_string(),
                "-preset",
                "medium"
            );
        } else {
            add!("-c:v", "hevc_videotoolbox", "-q:v", q.0.to_string());
        }
        let fmt = match (m, media.depth) {
            (Mode::X265, 8) => "yuv420p",
            (Mode::X265, 10) => "yuv420p10le",
            (_, 8) => "nv12",
            (_, 10) => "p010le",
            _ => return Err("Unsupported or unknown HEVC bit depth".into()),
        };
        add!(
            "-pix_fmt", fmt, "-tag:v", "hvc1", "-c:a", "copy", "-c:s", "copy"
        );
    }
    add!(temp);
    Ok(Recipe { args, warnings })
}
