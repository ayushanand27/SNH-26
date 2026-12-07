use pretty_assertions::assert_eq;

use super::*;

fn clip(bytes: &[u8]) -> AudioClip {
    AudioClip::new(bytes.to_vec(), AudioFormat::Wav).unwrap()
}

#[test]
fn mime_types_map_to_formats_and_unknown_is_none() {
    assert_eq!(
        AudioFormat::from_mime("audio/webm;codecs=opus"),
        Some(AudioFormat::Webm)
    );
    assert_eq!(
        AudioFormat::from_mime(" AUDIO/WAV "),
        Some(AudioFormat::Wav)
    );
    assert_eq!(AudioFormat::from_mime("audio/mpeg"), Some(AudioFormat::Mp3));
    assert_eq!(
        AudioFormat::from_mime("audio/x-m4a"),
        Some(AudioFormat::M4a)
    );
    assert_eq!(AudioFormat::from_mime("audio/ogg"), Some(AudioFormat::Ogg));
    assert_eq!(
        AudioFormat::from_mime("audio/flac"),
        Some(AudioFormat::Flac)
    );
    assert_eq!(AudioFormat::from_mime("image/png"), None);
    assert_eq!(AudioFormat::from_mime(""), None);
    assert_eq!(AudioFormat::from_extension(".WAV"), Some(AudioFormat::Wav));
    assert_eq!(AudioFormat::from_extension("exe"), None);
}

#[test]
fn empty_and_oversized_clips_are_refused() {
    assert_eq!(
        AudioClip::new(Vec::new(), AudioFormat::Wav),
        Err(ClipError::Empty)
    );
    let big = vec![0u8; MAX_AUDIO_BYTES + 1];
    assert_eq!(
        AudioClip::new(big, AudioFormat::Wav),
        Err(ClipError::TooLarge(MAX_AUDIO_BYTES + 1))
    );
    assert!(AudioClip::new(vec![0u8; MAX_AUDIO_BYTES], AudioFormat::Wav).is_ok());
}

#[test]
fn cost_bills_at_least_ten_seconds() {
    // 10 s: 10 / 3600 × 0.04 = 0.000111...
    let ten = 10.0 / 3600.0 * 0.04;
    assert!((whisper_cost_usd(0.0) - ten).abs() < 1e-12);
    assert!((whisper_cost_usd(3.0) - ten).abs() < 1e-12);
    assert!((whisper_cost_usd(f64::NAN) - ten).abs() < 1e-12);
    assert!((whisper_cost_usd(-5.0) - ten).abs() < 1e-12);
    // One hour is exactly the list price.
    assert!((whisper_cost_usd(3600.0) - 0.04).abs() < 1e-12);
}

#[test]
fn multipart_body_has_every_field_and_the_audio() {
    let c = clip(b"RIFFaudio");
    let body = multipart_body("BND", WHISPER_MODEL, None, &c);
    let s = String::from_utf8_lossy(&body);
    assert!(s.contains("name=\"model\"\r\n\r\nwhisper-large-v3-turbo\r\n"));
    assert!(s.contains("name=\"response_format\"\r\n\r\nverbose_json\r\n"));
    assert!(s.contains("filename=\"note.wav\"\r\nContent-Type: audio/wav\r\n\r\nRIFFaudio\r\n"));
    assert!(s.ends_with("--BND--\r\n"));
}

#[test]
fn boundary_never_occurs_in_the_audio() {
    let first = boundary_for(b"plain");
    let tricky = format!("xx{first}yy");
    let second = boundary_for(tricky.as_bytes());
    assert_ne!(first, second);
    assert!(!tricky.contains(&second));
}

#[test]
fn mock_echoes_text_clips_and_cans_real_audio() {
    let m = MockTranscriber::new();
    let t = m.transcribe(&clip(b"  when to sow wheat  ")).unwrap();
    assert_eq!(t.text, "when to sow wheat");
    assert!((t.duration_secs - 1.6).abs() < 1e-9);
    let t = m.transcribe(&clip(&[0xff, 0xfe, 0x00, 0x81])).unwrap();
    assert_eq!(t.text, MOCK_DEMO_TRANSCRIPT);
}

#[test]
fn failing_mock_fails() {
    let err = MockTranscriber::failing()
        .transcribe(&clip(b"x"))
        .unwrap_err();
    assert!(matches!(err, LlmError::Timeout));
}

#[test]
fn whisper_base_url_must_be_http() {
    let err = WhisperClient::with_base_url(SecretString::from("k"), "ftp://x".into()).unwrap_err();
    assert!(matches!(err, LlmError::InvalidConfig(_)));
}

#[test]
fn multipart_body_carries_the_prompt_only_when_set() {
    let c = clip(b"RIFFaudio");
    let with = String::from_utf8_lossy(&multipart_body("BND", WHISPER_MODEL, Some("फसल, मटर"), &c))
        .into_owned();
    assert!(with.contains("name=\"prompt\"\r\n\r\nफसल, मटर\r\n"));
    let without =
        String::from_utf8_lossy(&multipart_body("BND", WHISPER_MODEL, None, &c)).into_owned();
    assert!(!without.contains("name=\"prompt\""));
}
