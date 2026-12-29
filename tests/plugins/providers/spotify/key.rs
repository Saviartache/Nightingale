use super::*;
use std::collections::HashMap;

#[test]
fn only_an_unavailable_key_is_a_refusal() {
    assert_eq!(failure(&Error::unavailable("key")), Answer::Refused);
    for error in [
        Error::aborted("timeout"),
        Error::unimplemented("packet"),
        Error::deadline_exceeded("late"),
    ] {
        assert_eq!(failure(&error), Answer::Unclear);
    }
}

#[test]
fn chooses_the_file_that_librespot_would_play() {
    let file = |n| FileId([n; 20]);
    let mut files = AudioFiles(HashMap::from([
        (AudioFileFormat::FLAC_FLAC, file(1)),
        (AudioFileFormat::AAC_24, file(2)),
    ]));
    assert!(choose(&files).is_none());
    files.0.insert(AudioFileFormat::OGG_VORBIS_96, file(3));
    files.0.insert(AudioFileFormat::MP3_256, file(4));
    assert!(choose(&files) == Some(file(4)));
    files.0.insert(AudioFileFormat::OGG_VORBIS_320, file(5));
    assert!(choose(&files) == Some(file(5)));
}
