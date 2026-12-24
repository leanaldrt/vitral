// The languages of the translation models.
// SPDX-License-Identifier: GPL-3.0-or-later

use super::text::Line;
use whatlang::{Detector, Lang};

/// The languages told apart, with their codes in the models.
const LANGUAGES: [(Lang, &str); 47] = [
    (Lang::Eng, "en"),
    (Lang::Spa, "es"),
    (Lang::Por, "pt"),
    (Lang::Fra, "fr"),
    (Lang::Deu, "de"),
    (Lang::Ita, "it"),
    (Lang::Rus, "ru"),
    (Lang::Jpn, "ja"),
    (Lang::Kor, "ko"),
    (Lang::Cmn, "zh-Hans"),
    (Lang::Ara, "ar"),
    (Lang::Nld, "nl"),
    (Lang::Pol, "pl"),
    (Lang::Tur, "tr"),
    (Lang::Ukr, "uk"),
    (Lang::Bel, "be"),
    (Lang::Bul, "bg"),
    (Lang::Srp, "sr"),
    (Lang::Hrv, "hr"),
    (Lang::Slv, "sl"),
    (Lang::Slk, "sk"),
    (Lang::Ces, "cs"),
    (Lang::Hun, "hu"),
    (Lang::Ron, "ro"),
    (Lang::Ell, "el"),
    (Lang::Heb, "he"),
    (Lang::Pes, "fa"),
    (Lang::Urd, "ur"),
    (Lang::Hin, "hi"),
    (Lang::Ben, "bn"),
    (Lang::Guj, "gu"),
    (Lang::Kan, "kn"),
    (Lang::Mal, "ml"),
    (Lang::Mar, "mr"),
    (Lang::Tam, "ta"),
    (Lang::Tel, "te"),
    (Lang::Tha, "th"),
    (Lang::Vie, "vi"),
    (Lang::Ind, "id"),
    (Lang::Nob, "nb"),
    (Lang::Dan, "da"),
    (Lang::Swe, "sv"),
    (Lang::Fin, "fi"),
    (Lang::Est, "et"),
    (Lang::Lav, "lv"),
    (Lang::Lit, "lt"),
    (Lang::Cat, "ca"),
];

/// Enough text to tell a language; more only takes longer.
const SAMPLE: usize = 8_000;

/// The language the lines are written in. The tag of a track is often missing or
/// wrong, so the text decides.
pub fn detect(lines: &[Line]) -> Option<&'static str> {
    let mut sample = String::new();
    // Spread over the whole file: the first lines can be a song or credits.
    let total: usize = lines.iter().map(|line| line.text.len()).sum();
    let step = (total / SAMPLE).max(1);
    for line in lines.iter().step_by(step) {
        sample.push_str(&line.text);
        sample.push('\n');
    }
    let known = LANGUAGES.iter().map(|(lang, _)| *lang).collect();
    let found = Detector::with_allowlist(known).detect_lang(&sample)?;
    if found == Lang::Cmn && is_traditional(&sample) {
        return Some("zh-Hant");
    }
    LANGUAGES.iter().find(|(lang, _)| *lang == found).map(|(_, code)| *code)
}

fn is_traditional(text: &str) -> bool {
    let count = |set: &str| text.chars().filter(|c| set.contains(*c)).count();
    count("這們個說時會來對學國過還沒什麼") > count("这们个说时会来对学国过还没什么")
}

/// The code in the models of a language of the preferences.
pub fn model_code(preference: &str) -> &str {
    match preference {
        "zh-CN" => "zh-Hans",
        "pt-BR" | "pt-PT" => "pt",
        code => code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Option<&'static str> {
        detect(&[Line { text: text.into(), start: 0.0, end: None }])
    }

    #[test]
    fn the_text_tells_its_language() {
        assert_eq!(found("I don't know what you're talking about, but we should go."), Some("en"));
        // These two are alike: one short line is not always enough, ten were in every
        // sample of film dialogue.
        assert_eq!(
            found("No sé de qué estás hablando, pero deberíamos irnos.\n¿Quién te lo dijo?\nNadie, lo escuché en la calle.\nEntonces hay que avisarles a los demás."),
            Some("es")
        );
        assert_eq!(
            found("Não sei do que você está falando, mas nós devemos ir.\nQuem te disse isso?\nNinguém, ouvi na rua.\nEntão temos que avisar os outros."),
            Some("pt")
        );
        assert_eq!(found("何を言っているのか分からないけど、行こう。"), Some("ja"));
        assert_eq!(found("무슨 말인지 모르겠지만 우리는 가야 해."), Some("ko"));
        assert_eq!(found("我不知道你在说什么，但是我们应该走了。"), Some("zh-Hans"));
        assert_eq!(found("我不知道你在說什麼，但是我們應該走了。"), Some("zh-Hant"));
        assert_eq!(found("... 123"), None);
    }

    #[test]
    fn every_language_has_a_model() {
        for (_, code) in LANGUAGES {
            assert!(super::super::models::route(code, "es").is_ok() || code == "es", "{code}");
        }
        for (code, _) in crate::opensubtitles::LANGUAGES {
            let from = if *code == "es" { "en" } else { "es" };
            assert!(super::super::models::route(from, model_code(code)).is_ok(), "{code}");
        }
    }
}
