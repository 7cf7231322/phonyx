//! The file a whole conversation is exported to, after Nightcord `src/nightcordplugins/exportDM`
//! (GPL-3.0-or-later).

/// A file name for the conversation with `title`: no path or reserved characters, never empty, not too long.
pub(crate) fn file_name(title: &str) -> String {
    let cleaned: String = title
        .trim()
        .chars()
        .take(60)
        .map(|c| {
            if c.is_control() || r#"\\/:*?\"<>|."#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = if cleaned.is_empty() {
        "conversation"
    } else {
        &cleaned
    };
    format!("dm-{stem}.txt")
}

/// The name a downloaded file is saved under: what the service sent, without any path or reserved character.
pub(crate) fn download_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(|c: char| c == '.' || c == ' ');
    if cleaned.is_empty() {
        "fichier".to_owned()
    } else {
        cleaned.to_owned()
    }
}

/// Whether a file is a picture, a video or a sound, by its extension. Programs, scripts, documents and vector
/// pictures (which can carry script) are not.
pub(crate) fn is_media(name: &str) -> bool {
    const MEDIA: &[&str] = &[
        "png", "jpg", "jpeg", "gif", "webp", "bmp", "avif", "mp4", "webm", "mov", "mkv", "m4v", "mp3", "ogg", "opus",
        "wav", "flac", "m4a",
    ];
    name.rsplit_once('.')
        .is_some_and(|(_, extension)| MEDIA.iter().any(|known| extension.eq_ignore_ascii_case(known)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_an_ordinary_name() {
        assert_eq!(file_name("Alex"), "dm-Alex.txt");
    }

    #[test]
    fn replaces_path_and_reserved_characters() {
        assert_eq!(file_name(r#"a\b/c:d*e?f"g<h>i|j"#), "dm-a_b_c_d_e_f_g_h_i_j.txt");
        assert_eq!(file_name("..\\..\\x"), "dm-______x.txt");
    }

    #[test]
    fn never_ends_empty_and_is_bounded() {
        assert_eq!(file_name("   "), "dm-conversation.txt");
        assert_eq!(file_name(&"é".repeat(200)).chars().count(), "dm-.txt".len() + 60);
    }

    #[test]
    fn a_download_keeps_its_extension_and_cannot_leave_the_folder() {
        assert_eq!(download_name("chat 1.png"), "chat 1.png");
        assert_eq!(download_name("..\\..\\a/b:c.exe"), "_.._a_b_c.exe");
        assert_eq!(download_name(" . "), "fichier");
    }

    #[test]
    fn only_pictures_videos_and_sounds_are_media() {
        for name in ["a.PNG", "b.jpeg", "c.mp4", "d.ogg", "e.x.webm"] {
            assert!(is_media(name), "{name}");
        }
        for name in ["setup.exe", "run.bat", "a.png.exe", "page.html", "i.svg", "png", "notes.pdf", ""] {
            assert!(!is_media(name), "{name}");
        }
    }
}
