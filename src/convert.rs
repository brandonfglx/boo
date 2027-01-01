use anyhow::{Context, Result, bail};
use serde::Deserialize;

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetKind {
    Ffmpeg(&'static [&'static str]),
    TextToPdf,
}

#[derive(Debug, Clone, Copy)]
pub struct Preset {
    pub name: &'static str,
    pub exts: &'static [&'static str],
    pub desc: &'static str,
    pub kind: PresetKind,
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "mp4",
        exts: &["mp4"],
        desc: "mp4 video (H.264 + AAC)",
        kind: PresetKind::Ffmpeg(&[
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "23",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
        ]),
    },
    Preset {
        name: "mov",
        exts: &["mov"],
        desc: "mov video (H.264 + AAC)",
        kind: PresetKind::Ffmpeg(&[
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "23",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "+faststart",
        ]),
    },
    Preset {
        name: "webm",
        exts: &["webm"],
        desc: "webm video (VP9 + Opus)",
        kind: PresetKind::Ffmpeg(&[
            "-c:v",
            "libvpx-vp9",
            "-b:v",
            "0",
            "-crf",
            "32",
            "-c:a",
            "libopus",
            "-b:a",
            "160k",
        ]),
    },
    Preset {
        name: "gif",
        exts: &["gif"],
        desc: "animated gif (15 fps, 720p)",
        kind: PresetKind::Ffmpeg(&["-v:f", "fps=15,scale=720:-1:flags=lanczos", "-loop", "0"]),
    },
    Preset {
        name: "mp3-320",
        exts: &["mp3"],
        desc: "mp3 audio at 320 kbps",
        kind: PresetKind::Ffmpeg(&["-vn", "-c:a", "libmp3lame", "-b:a", "320k"]),
    },
    Preset {
        name: "mp3-192",
        exts: &["mp3"],
        desc: "mp3 audio at 192 kbps",
        kind: PresetKind::Ffmpeg(&["-vn", "-c:a", "libmp3lame", "-b:a", "192k"]),
    },
    Preset {
        name: "wav",
        exts: &["wav"],
        desc: "wav audio (16-bit PCM)",
        kind: PresetKind::Ffmpeg(&["-vn", "-c:a", "pcm_s16le"]),
    },
    Preset {
        name: "flac",
        exts: &["flac"],
        desc: "flac lossless audio",
        kind: PresetKind::Ffmpeg(&["-vn", "-c:a", "flac"]),
    },
    Preset {
        name: "aac",
        exts: &["aac", "m4a"],
        desc: "aac audio at 256 kbps",
        kind: PresetKind::Ffmpeg(&["-vn", "-c:a", "aac", "-b:a", "256k"]),
    },
    Preset {
        name: "ogg",
        exts: &["ogg", "opus"],
        desc: "ogg audio (opus, 160 kbps)",
        kind: PresetKind::Ffmpeg(&["-vn", "-c:a", "libopus", "-b:a", "160k"]),
    },
    Preset {
        name: "pdf",
        exts: &["pdf"],
        desc: "plain text to pdf",
        kind: PresetKind::TextToPdf,
    },
];

pub fn preset_names() -> String {
    PRESETS
        .iter()
        .map(|preset| preset.name)
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn resolve_preset(preset: Option<&str>, to: Option<&str>) -> Result<&'static Preset> {
    if let Some(name) = preset {
        let val = name.trim().to_lowercase();

        if let Some(found) = PRESETS.iter().find(|preset| preset.name == val) {
            return Ok(found);
        }

        bail!("unknown preset: {}", name);
    }

    if let Some(to) = to {
        let ext = to.trim().trim_start_matches('.').to_lowercase();

        if ext.is_empty() {
            bail!("--to needs a target extension");
        }

        if let Some(found) = PRESETS
            .iter()
            .find(|preset| preset.exts.contains(&ext.as_str()))
        {
            return Ok(found);
        }

        bail!("no preset: {}", to);
    }

    bail!("no preset or target selected.");
}

pub fn derive_output(input: &Path, ext: &str) -> PathBuf {
    input.with_extension(ext)
}

#[derive(Debug, Clone)]
pub struct PreparedConvert {
    pub input: PathBuf,
    pub output: PathBuf,
    pub preset: &'static Preset,
    pub overwrite: bool,
    pub extra_args: Vec<String>,
}

pub fn prepare(
    input: PathBuf,
    to: Option<String>,
    preset: Option<String>,
    output: Option<PathBuf>,
    overwrite: bool,
    extra_args: Vec<String>,
) -> Result<PreparedConvert> {
    let resolved = resolve_preset(preset.as_deref(), to.as_deref())?;
    let ext = match &to {
        Some(to) => to.trim().trim_start_matches('.').to_lowercase(),
        None => resolved.exts[0].to_string(),
    };

    let output = output.unwrap_or_else(|| derive_output(&input, &ext));

    Ok(PreparedConvert {
        input,
        output,
        preset: resolved,
        overwrite,
        extra_args,
    })
}

#[derive(Debug, Clone, Default)]
pub struct ProbeInfo {
    pub duration_sec: Option<f64>,
    pub format_name: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub width: Option<u64>,
    pub height: Option<u64>,
}

#[derive(Deserialize)]
struct FfprobeOutput {
    streams: Option<Vec<FfStream>>,
    format: Option<FfFormat>,
}

#[derive(Deserialize)]
struct FfStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u64>,
    height: Option<u64>,
}

#[derive(Deserialize)]
struct FfFormat {
    duration: Option<String>,
    format_name: Option<String>,
}

pub fn probe(input: &Path) -> Result<ProbeInfo> {
    let ffprobe = match crate::ffmpeg::locate("ffprobe") {
        Some(probe) => probe,
        None => bail!("ffprobe not found"),
    };

    let out = Command::new(&ffprobe)
        .args([
            "-v",
            "error",
            "-show_format",
            "-show_streams",
            "-of",
            "json",
        ])
        .arg(input)
        .output()
        .with_context(|| format!("failed to run ffprobe: {}", input.display()))?;

    if !out.status.success() {
        bail!(
            "ffprobe failed for {}: {}",
            input.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }

    let parsed: FfprobeOutput = serde_json::from_slice(&out.stdout)
        .with_context(|| format!("failed to parse ffprobe output: {}", input.display()))?;
    let mut info = ProbeInfo::default();
    if let Some(fmt) = parsed.format {
        info.duration_sec = fmt.duration.as_deref().and_then(|s| s.parse().ok());
        info.format_name = fmt.format_name;
    }

    if let Some(streams) = parsed.streams {
        for stream in streams {
            match stream.codec_type.as_deref() {
                Some("video") if info.video_codec.is_none() => {
                    info.video_codec = stream.codec_name;
                    info.width = stream.width;
                    info.height = stream.height;
                }
                Some("audio") if info.audio_codec.is_none() => {
                    info.audio_codec = stream.codec_name;
                }
                _ => {}
            }
        }
    }

    Ok(info)
}

pub fn run(prepared: &PreparedConvert, progress: &mut dyn FnMut(u8)) -> Result<PathBuf> {
    if !prepared.input.is_file() {
        bail!("input not found: {}", prepared.input.display());
    }

    if prepared.output.exists() && !prepared.overwrite {
        bail!(
            "{} already exists (replace with --overwrite)",
            prepared.output.display()
        );
    }

    match prepared.preset.kind {
        PresetKind::TextToPdf => {
            text_to_pdf(&prepared.input, &prepared.output)?;
            progress(100);
            Ok(prepared.output.clone())
        }
        PresetKind::Ffmpeg(args) => {
            let ffmpeg = match crate::ffmpeg::locate("ffmpeg") {
                Some(prog) => prog,
                None => bail!("ffmpeg not found in PATH"),
            };

            if let Some(parent) = prepared.output.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)
                    .with_context(|| format!("could not create: {}", parent.display()))?;
            }

            let duration_ms = probe(&prepared.input)
                .ok()
                .and_then(|p| p.duration_sec)
                .map(|s| (s * 1000.0) as u64);

            let mut cmd = Command::new(&ffmpeg);
            cmd.arg("-hide_banner")
                .arg("-loglevel")
                .arg("error")
                .arg("-nostdin")
                .arg("-progress")
                .arg("pipe:2")
                .arg("-i")
                .arg(&prepared.input)
                .args(args)
                .args(&prepared.extra_args)
                .arg(if prepared.overwrite { "-y" } else { "-n " })
                .arg(&prepared.output)
                .stdout(Stdio::null())
                .stderr(Stdio::piped());

            let mut child = cmd
                .spawn()
                .with_context(|| format!("failed to start ffmpeg: {}", prepared.input.display()))?;
            let stderr = child.stderr.take().context("ffmpeg stderr was not piped")?;
            let reader = BufReader::new(stderr);

            let mut tail: Vec<String> = Vec::new();
            for line in reader.lines() {
                let line = line?;

                if let Some(ms) = line.strip_prefix("out_time_ms=") {
                    if let (Some(dur), Ok(elapsed)) = (duration_ms, ms.trim().parse::<u64>())
                        && dur > 0
                    {
                        progress(((elapsed * 100) / dur).min(100) as u8);
                    }
                } else if line == "progress=end" {
                    progress(100);
                } else if !line.trim().is_empty() {
                    tail.push(line);

                    if tail.len() > 20 {
                        tail.remove(0);
                    }
                }
            }

            let status = child.wait().context("failed to wait for ffmpeg")?;
            if !status.success() {
                let _ = fs::remove_file(&prepared.output);
                let detail = if tail.is_empty() {
                    "no ffmpeg output".to_string()
                } else {
                    tail.join("\n")
                };

                bail!("ffmpeg failed ({}):\n{}", status, detail);
            }

            progress(100);
            Ok(prepared.output.clone())
        }
    }
}

// Text to pdf

const PDF_MAX_CHARS: usize = 84;

pub fn wrap_text(text: &str) -> Vec<String> {
    let mut lines = Vec::new();

    for raw in text.lines() {
        if raw.is_empty() {
            lines.push(String::new());
            continue;
        }

        let expanded = raw.replace('\t', "    ");
        let mut chunk = String::new();
        let mut count = 0usize;

        for ch in expanded.chars() {
            if count >= PDF_MAX_CHARS {
                lines.push(std::mem::take(&mut chunk));
                count = 0;
            }

            chunk.push(ch);
            count += 1;
        }

        if !chunk.is_empty() {
            lines.push(chunk);
        }
    }

    lines
}

pub fn pdf_escape(text: &str) -> String {
    let mut out = String::new();

    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\t' => out.push_str("    "),
            ' '..='~' => out.push(ch),
            '\u{a0}'..='\u{ff}' => {
                out.push_str(&format!("\\{:03o}", ch as u32));
            }
            _ => out.push('?'),
        }
    }

    out
}

pub fn text_to_pdf(input: &Path, output: &Path) -> Result<()> {
    let raw = fs::read(input).with_context(|| format!("could not read: {}", input.display()))?;
    if raw.contains(&0) {
        bail!("{} is not a text file", input.display());
    }

    let text = String::from_utf8_lossy(&raw);

    const LINES_PER_PAGE: usize = 49;
    let wrapped = wrap_text(&text);
    let pages: Vec<Vec<String>> = if wrapped.is_empty() {
        vec![Vec::new()]
    } else {
        wrapped
            .chunks(LINES_PER_PAGE)
            .map(|chunk| chunk.to_vec())
            .collect()
    };

    let mut objs: Vec<String> = Vec::new();
    let kids: Vec<String> = pages
        .iter()
        .enumerate()
        .map(|(i, _)| format!("{} 0 R", 4 + i * 2))
        .collect();

    objs.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    objs.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {}",
        kids.join(" "),
        pages.len()
    ));
    objs.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>"
            .to_string(),
    );

    for (i, page_lines) in pages.iter().enumerate() {
        let page_obj = 4 + i * 2;
        let content_obj = page_obj + 1;

        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {content_obj} 0 R >>"));

        let mut content = String::from("BT /F1 10 Tf 14 TL 48 744 Td\n");
        for line in page_lines {
            content.push_str(&format!("({}) Tj T*\n", pdf_escape(line)));
        }
        content.push_str("ET\n");
        objs.push(format!(
            "<< /Length {} >>\nstream\n{}endstream",
            content.len(),
            content
        ));
    }

    let mut pdf = Vec::<u8>::new();
    pdf.extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");

    let mut offsets: Vec<usize> = Vec::new();
    for (index, obj) in objs.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, obj).as_bytes());
    }

    let xref_start = pdf.len();
    let mut trailer = format!("xref\n0 {} \n0000000000 65535 f \n", objs.len() + 1);
    for off in offsets {
        trailer.push_str(&format!("{off:010} 00000 n \n"));
    }

    trailer.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        objs.len() + 1,
        xref_start
    ));
    pdf.extend_from_slice(trailer.as_bytes());

    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("could not create: {}", parent.display()))?;
    }

    fs::write(output, &pdf).with_context(|| format!("could not write: {}", output.display()))?;

    Ok(())
}
