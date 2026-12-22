use serde_json::Value;
use tamp_shared::*;
pub fn parse_probe(json: &[u8]) -> Result<Media, String> {
    let v: Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let mut m = Media::default();
    for s in v["streams"].as_array().ok_or("No streams")? {
        let get = |k: &str| s[k].as_str().unwrap_or_default().to_owned();
        let kind = get("codec_type");
        let codec = get("codec_name");
        if kind == "video" && m.codec.is_empty() && s["disposition"]["attached_pic"] != 1 {
            m.codec = codec.clone();
            m.resolution = format!("{} × {}", s["width"], s["height"]);
            m.fps = get("avg_frame_rate");
            let fmt = get("pix_fmt");
            m.depth = get("bits_per_raw_sample")
                .parse()
                .ok()
                .filter(|x: &u8| *x > 0)
                .unwrap_or(match fmt.as_str() {
                    "yuv420p" | "yuvj420p" | "nv12" | "yuv422p" | "yuv444p" => 8,
                    "p010le" | "yuv420p10le" | "yuv422p10le" | "yuv444p10le" => 10,
                    _ => 0,
                });
            m.dolby = s["side_data_list"].to_string().contains("DOVI");
            m.hdr = matches!(get("color_transfer").as_str(), "smpte2084" | "arib-std-b67")
                || m.dolby
                || m.depth > 8 && get("color_transfer").is_empty();
            m.duration = v["format"]["duration"]
                .as_str()
                .or(s["duration"].as_str())
                .and_then(|x| x.parse().ok())
                .unwrap_or_default();
            m.streams.insert(
                0,
                Stream {
                    index: s["index"].as_u64().unwrap_or_default() as u32,
                    kind,
                    codec,
                    language: String::new(),
                },
            );
            continue;
        }
        m.streams.push(Stream {
            index: s["index"].as_u64().unwrap_or_default() as u32,
            kind,
            codec,
            language: s["tags"]["language"].as_str().unwrap_or_default().into(),
        });
    }
    if m.codec.is_empty() {
        return Err("No video stream".into());
    }
    Ok(m)
}
