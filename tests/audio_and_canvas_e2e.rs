use play_any_lib::audio::dsp::AudioDsp;
use play_any_lib::canvas::{
    VideoIndex, export_canvases, extract_youtube_id, is_still_image_clip, probe_video,
    remove_exported_copy, trim_canvas_clip,
};
use play_any_lib::config::{
    AppConfig, find_ffmpeg_binary, is_valid_ui_layout, is_valid_ui_palette, migrate_legacy_theme,
};
use play_any_lib::downloader::{
    CanvasSong, DownloadCancel, VideoCandidate, inspect_playlist, is_rate_limited, parse_playlist,
    parse_search, pick_music_video, run_quick_download,
};
use play_any_lib::library::metadata::{is_audio_only_upload, read_track_metadata};
use play_any_lib::models::{CanvasTrimRequest, QuickDownloadRequest};
use play_any_lib::updater::{is_newer_version, parse_semver};
use std::fs::{self, File};
use std::path::Path;
use std::process::Command;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia_opus::OpusDecoder;

fn decode_entire_file_frames(path: &Path) -> usize {
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);

    let file = File::open(path).expect("open audio");
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .expect("probe audio");

    let track = format
        .default_track(TrackType::Audio)
        .or_else(|| format.first_track(TrackType::Audio))
        .expect("audio track");
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .expect("audio codec params")
        .clone();

    let mut decoder = codecs
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .expect("create audio decoder");

    let mut total_frames = 0usize;
    let mut scratch = Vec::new();
    while let Some(packet) = format.next_packet().expect("next packet") {
        if packet.track_id != track_id {
            continue;
        }
        let decoded = decoder.decode(&packet).expect("decode packet");
        scratch.clear();
        decoded.copy_to_vec_interleaved::<f32>(&mut scratch);
        total_frames += decoded.frames();
    }
    total_frames
}

#[test]
fn verifies_10_band_eq_loudness_and_soft_limiter() {
    let mut dsp = AudioDsp::new(48_000);
    // Flat bypass stays exact within soft limiter range
    let (l, r) = dsp.process_frame(0.5, -0.5);
    assert!((l - 0.5).abs() < 1e-5);
    assert!((r + 0.5).abs() < 1e-5);

    // Bass boost + loud input stays finite and strictly protected under 1.0 by soft limiter
    dsp.update_eq(true, [12.0, 10.0, 6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 6.0]);
    dsp.set_normalize(true);
    let mut max_abs = 0.0f32;
    for i in 0..4800 {
        let phase = 2.0 * std::f32::consts::PI * 60.0 * (i as f32) / 48_000.0;
        let sample = phase.sin() * 0.9;
        let (ol, or) = dsp.process_frame(sample, sample);
        assert!(ol.is_finite() && or.is_finite());
        max_abs = max_abs.max(ol.abs()).max(or.abs());
    }
    assert!(max_abs > 0.1 && max_abs <= 1.0, "unexpected peak: {max_abs}");
}

#[test]
fn verifies_updater_semver_comparison() {
    assert_eq!(parse_semver("v0.2.0"), Some((0, 2, 0)));
    assert_eq!(parse_semver("1.4.2-beta.1"), Some((1, 4, 2)));
    assert!(is_newer_version("0.2.0", "0.2.1"));
    assert!(is_newer_version("0.2.0", "v0.3.0"));
    assert!(is_newer_version("0.9.9", "1.0.0"));
    assert!(!is_newer_version("0.2.0", "0.2.0"));
    assert!(!is_newer_version("0.3.0", "0.2.9"));
}

#[test]
fn verifies_v05_layout_and_palette_migration() {
    assert_eq!(migrate_legacy_theme("spotify"), ("spotify", "emerald"));
    assert_eq!(migrate_legacy_theme("apple-glass"), ("apple-top", "crimson"));
    assert_eq!(migrate_legacy_theme("tidal-hifi"), ("studio-deck", "oled-cyan"));
    assert_eq!(migrate_legacy_theme("canvas-focus"), ("canvas-cinema", "emerald"));
    assert_eq!(migrate_legacy_theme("vinyl-retro"), ("vinyl-retro", "amber-vinyl"));

    for l in [
        "spotify",
        "apple-top",
        "dock-floating",
        "studio-deck",
        "canvas-cinema",
        "vinyl-retro",
    ] {
        assert!(is_valid_ui_layout(l));
    }
    assert!(!is_valid_ui_layout("nonexistent"));

    for p in [
        "emerald",
        "crimson",
        "oled-cyan",
        "amber-vinyl",
        "violet-neon",
        "rose-gold",
        "ocean-blue",
        "adaptive",
    ] {
        assert!(is_valid_ui_palette(p));
    }
    assert!(!is_valid_ui_palette("nonexistent"));
}

#[test]
fn verifies_youtube_id_and_canvas_auto_matching() {
    assert_eq!(
        extract_youtube_id("Daft Punk - Instant Crush [a5uQMwRMHcs]"),
        Some("a5uQMwRMHcs".to_string())
    );

    let mut idx = VideoIndex::default();
    let video_path = Path::new("C:\\Downloads\\Instant Crush [a5uQMwRMHcs].mp4").to_path_buf();
    idx.insert(video_path.clone());

    let matched = idx.match_for_track(Some("a5uQMwRMHcs"), "Other Name [a5uQMwRMHcs]");
    assert_eq!(matched, Some(video_path));
}

#[test]
fn exports_canvases_with_the_song_file_name() {
    let base = std::env::temp_dir().join(format!("play_any_export_{}", std::process::id()));
    let dest = base.join("celu");
    fs::create_dir_all(&base).unwrap();
    let video = base.join("a1b2c3.MP4");
    fs::write(&video, b"video").unwrap();
    let song = Path::new("Musica").join("Artista - Tema [dQw4w9WgXcQ].opus");
    let items = vec![
        (video.clone(), song.clone()),
        (base.join("no-existe.mp4"), Path::new("Otro.flac").to_path_buf()),
    ];

    let first = export_canvases(&items, &dest).unwrap();
    assert_eq!((first.copied, first.already_there, first.failed), (1, 0, 1));
    assert_eq!(first.total_bytes, 5);
    assert_eq!(
        fs::read(dest.join("Artista - Tema [dQw4w9WgXcQ].mp4")).unwrap(),
        b"video"
    );

    let again = export_canvases(&items[..1], &dest).unwrap();
    assert_eq!((again.copied, again.already_there), (0, 1));
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn removes_only_its_own_copy_from_the_music_folder() {
    let base = std::env::temp_dir().join(format!("play_any_copy_{}", std::process::id()));
    fs::create_dir_all(&base).unwrap();
    let canvas = base.join("abc.mp4");
    fs::write(&canvas, b"video").unwrap();
    let own = base.join("Tema.mp4");
    let foreign = base.join("Otro.mp4");
    fs::write(&own, b"video").unwrap();
    fs::write(&foreign, b"un video puesto a mano").unwrap();

    remove_exported_copy(&canvas, Path::new("Tema.opus"), &base);
    remove_exported_copy(&canvas, Path::new("Otro.opus"), &base);
    assert!(!own.exists());
    assert!(foreign.exists());
    assert!(canvas.exists());
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn reads_playlists_skipping_what_cannot_be_downloaded() {
    let json = serde_json::json!({
        "_type": "playlist",
        "title": "Album - Mi disco",
        "extractor_key": "YoutubeTab",
        "entries": [
            { "id": "dQw4w9WgXcQ", "title": "Uno", "ie_key": "Youtube", "url": "https://music.youtube.com/watch?v=dQw4w9WgXcQ" },
            { "id": "oKxuiw3iMBE", "title": "[Private video]", "ie_key": "Youtube" },
            null,
            { "id": "dQw4w9WgXcQ", "title": "Repetida", "ie_key": "Youtube" },
            { "id": "UCxxxxxxxxxxxxxxxxxxxxxx", "title": "Un canal", "ie_key": "YoutubeTab" },
            { "id": "77", "title": "De otro sitio", "ie_key": "Soundcloud", "url": "https://soundcloud.com/a/b" },
            { "id": "88", "title": "Enlace raro", "ie_key": "Generic", "url": "--exec=calc" }
        ]
    });
    let info = parse_playlist(&json);
    assert_eq!(info.title, "Mi disco");
    assert_eq!(info.unavailable, 2);
    let urls: Vec<_> = info.entries.iter().map(|e| e.url.as_str()).collect();
    assert_eq!(
        urls,
        ["https://www.youtube.com/watch?v=dQw4w9WgXcQ", "https://soundcloud.com/a/b"]
    );
    assert!(parse_playlist(&serde_json::json!({ "title": "Un video" })).entries.is_empty());
}

#[test]
fn recognizes_audio_only_uploads_from_the_file() {
    let Some(ffmpeg) = find_ffmpeg_binary() else {
        return;
    };
    let base = std::env::temp_dir().join(format!("play_any_desc_{}", std::process::id()));
    fs::create_dir_all(&base).unwrap();
    for (name, codec) in [("a.opus", "libopus"), ("a.m4a", "aac"), ("a.flac", "flac"), ("a.mp3", "libmp3lame")] {
        for (text, expected) in [("Provided to YouTube by Jive\n\nWomanizer", true), ("Video oficial", false)] {
            let path = base.join(name);
            let made = std::process::Command::new(&ffmpeg)
                .args(["-y", "-v", "error", "-f", "lavfi", "-i", "sine=d=2", "-c:a", codec])
                .args(["-metadata", &format!("description={text}")])
                .arg(&path)
                .status()
                .is_ok_and(|s| s.success());
            if made {
                assert_eq!(is_audio_only_upload(&path), expected, "{name}");
            }
        }
    }
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn finds_the_official_video_of_audio_only_songs() {
    let v = |id: &str, title: &str, channel: &str, duration_secs: f64| VideoCandidate {
        id: id.into(),
        title: title.into(),
        channel: channel.into(),
        duration_secs,
    };
    let song = |artist: &str, title: &str, duration_secs: f64| CanvasSong {
        artist: artist.into(),
        title: title.into(),
        duration_secs,
        audio_only: true,
    };
    // Resultados reales de YouTube para "Britney Spears Womanizer official video"
    let britney = [
        v("JDlizzpkuxY", "Britney Spears - Womanizer (Lyrics)", "7clouds", 225.0),
        v("C-u5WLJ9Yk4", "Britney Spears - ...Baby One More Time (Official Video)", "Britney Spears", 237.0),
        v("4lYa-PpkcuA", "Womanizer", "Britney Spears - Topic", 224.0),
        v("rMqayQ-U74s", "Britney Spears - Womanizer (Director's Cut) (Official HD Video)", "Britney Spears", 227.0),
        v("LOZuxwVk7TU", "Britney Spears - Toxic (Official HD Video)", "Britney Spears", 212.0),
    ];
    let pick = |list: &[VideoCandidate], s: CanvasSong| pick_music_video(list, &s).map(|c| c.id.clone());
    assert_eq!(pick(&britney, song("Britney Spears", "Womanizer (Deluxe Version)", 224.0)).as_deref(), Some("rMqayQ-U74s"));
    assert_eq!(pick(&britney, song("Britney Spears", "Circus", 192.0)), None);

    let others = [
        v("aaaaaaaaaa1", "Beyoncé - Crazy In Love ft. JAY Z (Live)", "BeyoncéVEVO", 240.0),
        v("aaaaaaaaaa2", "Beyoncé - Crazy In Love (Official Audio)", "Beyoncé", 236.0),
        v("aaaaaaaaaa3", "Beyoncé - Crazy In Love ft. JAY Z", "beyonceVEVO", 236.0),
        v("aaaaaaaaaa4", "Crazy In Love - fan video", "Un fan", 236.0),
        v("aaaaaaaaaa5", "Oasis - Live Forever (Official Video)", "Oasis", 280.0),
        v("aaaaaaaaaa6", "Un Artista - Tema (Official Lyric Video)", "Un Artista", 200.0),
        v("aaaaaaaaaa7", "Un Artista - Tema 10 horas", "Un Artista", 36000.0),
    ];
    assert_eq!(pick(&others, song("Beyoncé, JAŸ-Z", "Crazy In Love (feat. Jay-Z)", 236.0)).as_deref(), Some("aaaaaaaaaa3"));
    assert_eq!(pick(&others, song("Oasis", "Live Forever - Remastered", 276.0)).as_deref(), Some("aaaaaaaaaa5"));
    assert_eq!(pick(&others, song("Un Artista", "Tema", 200.0)).as_deref(), Some("aaaaaaaaaa6"));
    assert_eq!(pick(&others, song("", "", 0.0)), None);

    let live = [
        v("bbbbbbbbbb1", "La K'onga - Yo Que Te Amé (En Vivo)", "Un fan", 200.0),
        v("bbbbbbbbbb2", "Yo Que Te Amé - La Konga (En Vivo)", "La K'onga Oficial", 230.0),
        v("bbbbbbbbbb3", "La K'onga - Amantes (En Vivo)", "La K'onga Oficial", 210.0),
        v("bbbbbbbbbb4", "La K'onga - Amantes (Video Oficial)", "La K'onga Oficial", 215.0),
        v("bbbbbbbbbb5", "La K'onga - Díganle (En Vivo) Video Oficial", "Otro canal", 200.0),
    ];
    let konga = |title: &str| pick(&live, song("La K'onga", title, 205.0));
    assert_eq!(konga("Yo Que Te Amé").as_deref(), Some("bbbbbbbbbb2"));
    assert_eq!(konga("Amantes").as_deref(), Some("bbbbbbbbbb4"));
    assert_eq!(konga("Díganle"), None);

    let json = serde_json::json!({ "entries": [
        { "id": "rMqayQ-U74s", "title": "T", "uploader": "U", "channel": null, "duration": 227.0 },
        { "id": "UCxxxxxxxxxxxxxxxxxxxxxx", "title": "Un canal" }
    ]});
    assert_eq!(parse_search(&json), [v("rMqayQ-U74s", "T", "U", 227.0)]);
}

#[test]
fn recognizes_when_youtube_is_limiting_downloads() {
    for error in [
        "ERROR: [youtube] x: Video unavailable. This content isn’t available, try again later.",
        "yt-dlp falló: ERROR: unable to download: HTTP Error 429: Too Many Requests",
        "ERROR: [youtube] x: Sign in to confirm you’re not a bot.",
    ] {
        assert!(is_rate_limited(error), "{error}");
    }
    // Fallas de una sola canción: el resto de la playlist sigue
    for error in [
        "ERROR: [youtube] x: Video unavailable",
        "ERROR: [youtube] x: Sign in to confirm your age.",
        "ERROR: [youtube] x: Private video",
        "ERROR: unable to download: HTTP Error 403: Forbidden",
    ] {
        assert!(!is_rate_limited(error), "{error}");
    }
}

/// Descarga real contra un servidor local. Uso:
/// PLAY_ANY_TEST_FEED=http://127.0.0.1:8000/lista.xml cargo test -- --ignored playlist_from_a_local_server
#[test]
#[ignore]
fn downloads_a_playlist_from_a_local_server() {
    let feed = std::env::var("PLAY_ANY_TEST_FEED").expect("falta PLAY_ANY_TEST_FEED");
    let base = std::env::temp_dir().join(format!("play_any_feed_{}", std::process::id()));
    fs::create_dir_all(&base).unwrap();
    let config = AppConfig {
        folders: vec![base.to_string_lossy().into_owned()],
        ..AppConfig::default()
    };
    let cancel = DownloadCancel::default();
    let info = inspect_playlist(&feed, &cancel).unwrap();
    assert_eq!(info.entries.len(), 4);

    let run = |i: usize| {
        let request = QuickDownloadRequest {
            url: info.entries[i].url.clone(),
            format: "opus".into(),
            auto_canvas: true,
        };
        run_quick_download(&request, &config, &cancel, |_| {})
    };
    let clip = run(0).unwrap();
    assert!(clip.saved_audio_path.is_file());
    let canvas = clip.canvas.unwrap().expect("el videoclip tiene que dar un Canvas");
    assert!((probe_video(&canvas).unwrap().duration_secs - 10.0).abs() < 0.5);
    assert!(!is_still_image_clip(&canvas));

    let still = run(1).unwrap();
    assert!(still.saved_audio_path.is_file());
    assert!(still.canvas.unwrap().is_none(), "la tapa quieta no es un Canvas");

    assert!(run(2).is_err());
    let files = fs::read_dir(&base).unwrap().count();
    assert_eq!(files, 2, "no tienen que quedar archivos a medio bajar");

    // Con tildes y eñes también se encuentra el archivo guardado
    let accented = run(3).unwrap();
    assert!(accented.saved_audio_path.is_file());
    assert!(read_track_metadata(&accented.saved_audio_path).is_some());
    fs::remove_file(accented.saved_audio_path).unwrap();

    // Dos a la vez no se pisan los archivos temporales
    let both = std::thread::scope(|s| {
        let (a, b) = (s.spawn(|| run(0).is_ok()), s.spawn(|| run(1).is_ok()));
        a.join().unwrap() && b.join().unwrap()
    });
    assert!(both);
    assert_eq!(fs::read_dir(&base).unwrap().count(), 2);

    cancel.cancel();
    assert!(run(0).is_err());
    let _ = fs::remove_file(canvas);
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn verifies_real_opus_flac_decoding_metadata_and_10s_canvas_trim() {
    let Some(ffmpeg) = find_ffmpeg_binary() else {
        eprintln!("Skipping ffmpeg-generated media test: ffmpeg not found");
        return;
    };

    let tmp_dir = std::env::temp_dir().join("play_any_e2e_test");
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).unwrap();

    // 1. Generate a real 2-second 48kHz stereo OPUS file with metadata
    let opus_path = tmp_dir.join("Daft Punk - Veridis Quo [dQw4w9WgXcQ].opus");
    let status = Command::new(&ffmpeg)
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=2",
            "-ac",
            "2",
            "-c:a",
            "libopus",
            "-b:a",
            "160k",
            "-metadata",
            "title=Veridis Quo",
            "-metadata",
            "artist=Daft Punk - Topic",
            "-metadata",
            "album=Discovery",
            "-metadata",
            "date=2001",
        ])
        .arg(&opus_path)
        .status()
        .expect("run ffmpeg opus");
    assert!(status.success(), "ffmpeg failed generating opus");

    let opus_track = read_track_metadata(&opus_path).expect("read opus metadata");
    assert_eq!(opus_track.title, "Veridis Quo");
    assert_eq!(opus_track.artist, "Daft Punk"); // verifies `- Topic` cleanup!
    assert_eq!(opus_track.album, "Discovery");
    assert_eq!(opus_track.codec, "OPUS");
    assert_eq!(opus_track.youtube_id.as_deref(), Some("dQw4w9WgXcQ"));

    let opus_frames = decode_entire_file_frames(&opus_path);
    assert!(
        opus_frames >= 80_000,
        "Expected ~96000 decoded Opus frames, got {opus_frames}"
    );

    // 2. Generate a real 2-second 24-bit 96kHz Hi-Res FLAC file with metadata
    let flac_path = tmp_dir.join("HiRes Track.flac");
    let status = Command::new(&ffmpeg)
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=523:sample_rate=96000:duration=2",
            "-ac",
            "2",
            "-c:a",
            "flac",
            "-sample_fmt",
            "s32",
            "-bits_per_raw_sample",
            "24",
            "-metadata",
            "title=HiRes Test",
            "-metadata",
            "artist=Audiophile Artist",
            "-metadata",
            "album=Master Edition",
        ])
        .arg(&flac_path)
        .status()
        .expect("run ffmpeg flac");
    assert!(status.success(), "ffmpeg failed generating flac");

    let flac_track = read_track_metadata(&flac_path).expect("read flac metadata");
    assert_eq!(flac_track.title, "HiRes Test");
    assert_eq!(flac_track.codec, "FLAC");
    assert!(flac_track.is_lossless);
    assert_eq!(flac_track.sample_rate, Some(96_000));
    assert!(flac_track.quality_badge.contains("FLAC"));

    let flac_frames = decode_entire_file_frames(&flac_path);
    assert!(
        flac_frames >= 180_000,
        "Expected ~192000 decoded 96kHz FLAC frames, got {flac_frames}"
    );

    // 3. Generate a 14-second synthetic MP4 video and trim a 10-second muted Canvas loop
    let src_vid = tmp_dir.join("music_video.mp4");
    let status = Command::new(&ffmpeg)
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=14:size=640x360:rate=24",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&src_vid)
        .status()
        .expect("run ffmpeg video");
    assert!(status.success(), "ffmpeg failed generating video");

    let probed_vid = probe_video(&src_vid).expect("probe video");
    assert!(probed_vid.duration_secs >= 13.5);

    let trimmed = trim_canvas_clip(&CanvasTrimRequest {
        track_id: "test_track_canvas".to_string(),
        source_video_path: src_vid.to_string_lossy().to_string(),
        start_secs: 2.0,
        duration_secs: 10.0,
    })
    .expect("trim 10s canvas");

    let trimmed_probe = probe_video(&trimmed).expect("probe trimmed canvas");
    assert!(
        trimmed_probe.duration_secs >= 9.5 && trimmed_probe.duration_secs <= 10.5,
        "Expected ~10s Canvas loop, got {:.2}s",
        trimmed_probe.duration_secs
    );

    let _ = fs::remove_file(&trimmed);
    let _ = fs::remove_dir_all(&tmp_dir);
}
