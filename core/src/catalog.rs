//! The model files samo can use: where they come from, their checksums, and installing them.
//!
//! Downloads are the only time samo needs a network. The host downloads [`Pack::url`] and hands the file to
//! [`install`], which checks it before anything is unpacked into the models folder.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

/// The tinyasr commit the files are taken from. Must match `vendor/tinyasr`.
pub const REVISION: &str = "39021c5372df3d311c9968583c60331e03ab097b";

#[derive(Debug)]
pub struct Pack {
    pub id: &'static str,
    /// Name of the unpacked file in the models folder.
    pub file: &'static str,
    /// Download size.
    pub bytes: u64,
    /// Checksum of the download (gzip).
    pub sha256: &'static str,
    /// (code the model uses, name to show). Empty for the shared files every language needs.
    pub languages: &'static [(&'static str, &'static str)],
}

/// Needed whatever the language: speech detection, language detection, paragraph breaks.
#[rustfmt::skip]
pub const SHARED: &[Pack] = &[
    Pack { id: "vad", file: "silero_vad.onnx", bytes: 1936861, sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13", languages: &[] },
    Pack { id: "language-id", file: "tinylid.bin", bytes: 3878012, sha256: "3c5a84e8ef21c8245f07a9fe1f3ea2c0bf1366b2a2db7ecc26668d491ecf8e79", languages: &[] },
    Pack { id: "paragraphs", file: "tinypar.tpar", bytes: 714848, sha256: "e8b35212b43fd673de7fd86ced813fe44a2b126132a52b1c394d227e04917f4c", languages: &[] },
];

/// Speech recognition, one file per group of languages. When a language is in several, the first one listed is used
/// unless another is needed anyway.
#[rustfmt::skip]
pub const PACKS: &[Pack] = &[
    Pack { id: "en-ru-uk", file: "en-ru-uk.tzf", bytes: 33400935, sha256: "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53", languages: &[("en", "English"), ("ru", "Russian"), ("uk", "Ukrainian")] },
    Pack { id: "en-es-it-pt", file: "en-es-it-pt.tzf", bytes: 32201841, sha256: "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20", languages: &[("en", "English"), ("es", "Spanish"), ("it", "Italian"), ("pt", "Portuguese")] },
    Pack { id: "uz", file: "uz.tzf", bytes: 34192850, sha256: "525696fb30a35ca5adb5615faec55553f451b9c2aa5401b33fa15bec2ae833b6", languages: &[("en", "English"), ("uz-Latn", "Uzbek (Latin)"), ("uz-Latin-Russian", "Uzbek (Latin, mixed with Russian)"), ("uz-Cyrl", "Uzbek (Cyrillic)")] },
    Pack { id: "fr-de", file: "fr-de.tzf", bytes: 32274593, sha256: "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226", languages: &[("fr", "French"), ("de", "German")] },
    Pack { id: "en-fa", file: "en-fa.tzf", bytes: 30111631, sha256: "026ec5da9f9eede7619f2c18e1fe2766a389dd6368f998572d2edc7cb9e36411", languages: &[("en", "English"), ("fa", "Persian")] },
    Pack { id: "en-km", file: "en-km.tzf", bytes: 30127841, sha256: "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590", languages: &[("en", "English"), ("km", "Khmer")] },
    Pack { id: "am", file: "am.tzf", bytes: 36730123, sha256: "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827", languages: &[("am", "Amharic")] },
    Pack { id: "ar", file: "ar.tzf", bytes: 31288207, sha256: "5fe1ead077de58c3ad899b9ca8f25bf64797872ca8f8a380d41a8ed927e8cbb4", languages: &[("ar", "Arabic"), ("ar-EG", "Arabic (Egypt)"), ("ar-Levantine", "Arabic (Levantine)"), ("ar-Gulf", "Arabic (Gulf)"), ("ar-IQ", "Arabic (Iraq)"), ("ar-MA", "Arabic (Morocco)"), ("ar-DZ", "Arabic (Algeria)"), ("ar-TN", "Arabic (Tunisia)"), ("ar-LY", "Arabic (Libya)"), ("ar-SD", "Arabic (Sudan)"), ("ar-YE", "Arabic (Yemen)"), ("ar-MR", "Arabic (Mauritania)")] },
    Pack { id: "be", file: "be.tzf", bytes: 36771925, sha256: "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744", languages: &[("be", "Belarusian")] },
    Pack { id: "bg-sr-hr-bs-sl-mk", file: "bg-sr-hr-bs-sl-mk.tzf", bytes: 36792926, sha256: "633afa5ce0d5f8395bf340c40d74135e8c688e9039d7a29b2f3793ceb1fe55a9", languages: &[("bg", "Bulgarian"), ("sr", "Serbian (Cyrillic)"), ("sr_latn", "Serbian (Latin)"), ("hr", "Croatian"), ("bs", "Bosnian"), ("sl", "Slovenian"), ("mk", "Macedonian")] },
    Pack { id: "bn", file: "bn.tzf", bytes: 35834382, sha256: "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791", languages: &[("bn", "Bengali")] },
    Pack { id: "el", file: "el.tzf", bytes: 35845004, sha256: "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361", languages: &[("el", "Greek")] },
    Pack { id: "fa", file: "fa.tzf", bytes: 35815700, sha256: "aaec798b1752cac92070a21f76ade1eb5773d118990345006f92891978a81514", languages: &[("fa", "Persian")] },
    Pack { id: "gu-bn-pa-si-or-as", file: "gu-bn-pa-si-or-as.tzf", bytes: 38290793, sha256: "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d", languages: &[("gu", "Gujarati"), ("bn", "Bengali"), ("pa", "Punjabi"), ("si", "Sinhala"), ("or", "Odia"), ("as", "Assamese")] },
    Pack { id: "he", file: "he.tzf", bytes: 37799563, sha256: "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365", languages: &[("he", "Hebrew")] },
    Pack { id: "hi-mr-ur", file: "hi-mr-ur.tzf", bytes: 31845599, sha256: "5f537351717b1770462a9d5b5c073e02a8f861b7610afcf517f7b7127cff3840", languages: &[("hi", "Hindi"), ("hi-Deva", "Hindi (Devanagari only)"), ("mr", "Marathi"), ("mr-Deva", "Marathi (Devanagari only)"), ("ur", "Urdu")] },
    Pack { id: "hu-fi-et", file: "hu-fi-et.tzf", bytes: 37774766, sha256: "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353", languages: &[("hu", "Hungarian"), ("fi", "Finnish"), ("et", "Estonian")] },
    Pack { id: "id-ms", file: "id-ms.tzf", bytes: 31307751, sha256: "6182c427226c7ac59e92690fb86cde8414eba8ecb41af1d048bfb19d0e552756", languages: &[("id", "Indonesian"), ("ms", "Malay")] },
    Pack { id: "ja", file: "ja.tzf", bytes: 38764152, sha256: "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7", languages: &[("ja", "Japanese"), ("ja-Hira", "Japanese (Hiragana)"), ("ja-Kana", "Japanese (Katakana)")] },
    Pack { id: "ka-hy", file: "ka-hy.tzf", bytes: 36813389, sha256: "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b", languages: &[("ka", "Georgian"), ("hy", "Armenian")] },
    Pack { id: "kk-ky", file: "kk-ky.tzf", bytes: 37766871, sha256: "8cebf29c2f128fbbeed46a93681f47303dc80d0418a723671ba56fe2c2da1f06", languages: &[("kk", "Kazakh"), ("ky", "Kyrgyz")] },
    Pack { id: "ko", file: "ko.tzf", bytes: 37771646, sha256: "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0", languages: &[("ko", "Korean")] },
    Pack { id: "ku", file: "ku.tzf", bytes: 36787172, sha256: "9036cad19914bbdef6e57e75632c397bfea8a38fa2c247ac07098deb73e4b04a", languages: &[("ku-Kurmanji", "Kurdish (Kurmanji)"), ("ku-Sorani", "Kurdish (Sorani)")] },
    Pack { id: "lt-lv", file: "lt-lv.tzf", bytes: 36807639, sha256: "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991", languages: &[("lt", "Lithuanian"), ("lv", "Latvian")] },
    Pack { id: "mn", file: "mn.tzf", bytes: 36715471, sha256: "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295", languages: &[("mn", "Mongolian")] },
    Pack { id: "my", file: "my.tzf", bytes: 35838550, sha256: "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce", languages: &[("my", "Burmese")] },
    Pack { id: "nl-sv-no-da-is-af", file: "nl-sv-no-da-is-af.tzf", bytes: 38278216, sha256: "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234", languages: &[("nl", "Dutch"), ("sv", "Swedish"), ("no-Bokmål", "Norwegian (Bokmål)"), ("no-Nynorsk", "Norwegian (Nynorsk)"), ("da", "Danish"), ("is", "Icelandic"), ("af", "Afrikaans")] },
    Pack { id: "pl-cs-sk", file: "pl-cs-sk.tzf", bytes: 31813790, sha256: "571550b959e5214de3d8426db75cf108eda63bb532795200c32f0838fbb91849", languages: &[("pl", "Polish"), ("cs", "Czech"), ("sk", "Slovak")] },
    Pack { id: "ro-sq", file: "ro-sq.tzf", bytes: 36809390, sha256: "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91", languages: &[("ro", "Romanian"), ("sq", "Albanian")] },
    Pack { id: "ta-te-kn-ml", file: "ta-te-kn-ml.tzf", bytes: 38749394, sha256: "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853", languages: &[("ta", "Tamil"), ("te", "Telugu"), ("kn", "Kannada"), ("ml", "Malayalam")] },
    Pack { id: "tg", file: "tg.tzf", bytes: 36742404, sha256: "33eaf337b15c98673606e8865be06aa5847c329aed16fd623ac80cdf46592785", languages: &[("tg", "Tajik")] },
    Pack { id: "th-lo", file: "th-lo.tzf", bytes: 36804890, sha256: "eb8454822468b5d6b84846cd51ad92b1714278d435cefb818f8b43de68916e5c", languages: &[("th", "Thai"), ("lo", "Lao")] },
    Pack { id: "tk", file: "tk.tzf", bytes: 36778359, sha256: "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967", languages: &[("tk", "Turkmen")] },
    Pack { id: "tr-az", file: "tr-az.tzf", bytes: 31313514, sha256: "84120b4649fa4d0d44888ef149d03cac9e4cdfd895d3dd17739f07cc63c85f67", languages: &[("tr", "Turkish"), ("az", "Azerbaijani")] },
    Pack { id: "tt-ba", file: "tt-ba.tzf", bytes: 37754690, sha256: "ef115fb5378a2dfed47504c39383fb64a57561fdc417044e1732a2959b7feb7c", languages: &[("tt", "Tatar"), ("ba", "Bashkir")] },
    Pack { id: "vi", file: "vi.tzf", bytes: 36794081, sha256: "3181dd5e2382c447fb09e204b90dd43f5cf93d44dab32ee20bb2b162cee139bb", languages: &[("vi", "Vietnamese")] },
    Pack { id: "yue", file: "yue.tzf", bytes: 39728127, sha256: "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e", languages: &[("yue", "Cantonese")] },
    Pack { id: "zh", file: "zh.tzf", bytes: 37248441, sha256: "5c381dab6ed388ac485c957835e3fe0d67edaebf00c98163b0666dabab478eea", languages: &[("zh-Hans", "Chinese (Simplified)"), ("zh-Hant", "Chinese (Traditional)")] },
];

impl Pack {
    pub fn url(&self) -> String {
        format!("https://raw.githubusercontent.com/dkaraush/tinyasr/{REVISION}/models/{}.gz", self.file)
    }

    pub fn has(&self, code: &str) -> bool {
        self.languages.iter().any(|(c, _)| *c == code)
    }

    pub fn path(&self, models_dir: &Path) -> PathBuf {
        models_dir.join(self.file)
    }

    pub fn installed(&self, models_dir: &Path) -> bool {
        self.path(models_dir).is_file()
    }
}

pub fn pack(id: &str) -> Option<&'static Pack> {
    SHARED.iter().chain(PACKS).find(|p| p.id == id)
}

/// The fewest packs that cover `languages`, so that English with Uzbek loads one model and not two.
pub fn packs_for(languages: &[String]) -> Result<Vec<&'static Pack>, String> {
    let mut left: Vec<&str> = languages.iter().map(String::as_str).collect();
    let mut chosen = Vec::new();
    while !left.is_empty() {
        let covers = |p: &Pack| left.iter().filter(|l| p.has(l)).count();
        // max_by_key keeps the last of equals, and the first listed is the preferred one
        let best = PACKS.iter().rev().max_by_key(|p| covers(p)).filter(|p| covers(p) > 0);
        let best = best.ok_or_else(|| format!("no model for language {:?}", left[0]))?;
        left.retain(|l| !best.has(l));
        chosen.push(best);
    }
    Ok(chosen)
}

/// Checks a downloaded file against the catalog and unpacks it into `models_dir`. The final name only ever holds a
/// complete, verified file.
pub fn install(download: &Path, pack: &Pack, models_dir: &Path) -> Result<(), String> {
    let fail = |what: &str, e: io::Error| format!("{what}: {e}");
    let mut hash = Sha256::new();
    let mut f = File::open(download).map_err(|e| fail("cannot open the download", e))?;
    io::copy(&mut f, &mut hash).map_err(|e| fail("cannot read the download", e))?;
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != pack.sha256 {
        return Err(format!("{} is damaged or not the expected file. Download it again.", pack.file));
    }
    fs::create_dir_all(models_dir).map_err(|e| fail("cannot create the models folder", e))?;
    let part = models_dir.join(format!("{}.part", pack.file));
    let f = File::open(download).map_err(|e| fail("cannot open the download", e))?;
    let unpack = || -> io::Result<()> {
        let mut out = File::create(&part)?;
        io::copy(&mut flate2::read::GzDecoder::new(f), &mut out)?;
        out.sync_all()?;
        fs::rename(&part, pack.path(models_dir))
    };
    unpack().map_err(|e| {
        let _ = fs::remove_file(&part);
        fail("cannot unpack the model", e)
    })
}

#[derive(Serialize)]
struct PackInfo {
    id: &'static str,
    file: &'static str,
    url: String,
    bytes: u64,
    languages: Vec<LanguageInfo>,
}

#[derive(Serialize)]
struct LanguageInfo {
    code: &'static str,
    name: &'static str,
}

/// The whole catalog, for the host's settings screen: `{"shared": [...], "packs": [...]}`.
pub fn json() -> String {
    let list = |packs: &'static [Pack]| -> Vec<PackInfo> {
        let info = |p: &'static Pack| PackInfo {
            id: p.id,
            file: p.file,
            url: p.url(),
            bytes: p.bytes,
            languages: p.languages.iter().map(|&(code, name)| LanguageInfo { code, name }).collect(),
        };
        packs.iter().map(info).collect()
    };
    serde_json::json!({ "shared": list(SHARED), "packs": list(PACKS) }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(langs: &[&str]) -> Vec<&'static str> {
        let langs: Vec<String> = langs.iter().map(|s| s.to_string()).collect();
        packs_for(&langs).unwrap().iter().map(|p| p.id).collect()
    }

    #[test]
    fn picks_the_fewest_packs() {
        assert_eq!(ids(&["en"]), ["en-ru-uk"]);
        assert_eq!(ids(&["en", "uz-Latn"]), ["uz"]);
        assert_eq!(ids(&["en", "ru", "uz-Latn"]), ["en-ru-uk", "uz"]);
        assert!(packs_for(&["xx".into()]).is_err());
    }

    #[test]
    fn refuses_a_file_with_the_wrong_checksum() {
        let dir = std::env::temp_dir().join(format!("samo-install-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.gz");
        fs::write(&bad, b"not a model").unwrap();
        let p = pack("vad").unwrap();
        assert!(install(&bad, p, &dir).unwrap_err().contains("damaged"));
        assert!(!p.installed(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }
}
