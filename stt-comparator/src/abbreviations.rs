//! Словарь аббревиатур: сказанное по-русски → каноническая запись.
//! Порт из Verba (SpeechToText).
//!
//! Список аббревиатур хранится в `abbreviations.txt` (по одной на строку).
//! Варианты произношения «по буквам» (русские и английские названия букв,
//! слитно/раздельно, падежи) генерируются автоматически из написания
//! («от противного»); в файле указываются только особые произношения.
//!
//! Источник файла: встроенный `abbreviations.txt` (include_str!), если рядом
//! с ним существует внешний `~/Library/Application Support/verba/abbreviations.txt`
//! — используется он (правка без пересборки). Пустой внешний файл = встроенный.

use std::collections::BTreeSet;

use crate::text_processor::AbbrevSpec;

const DEFAULT_ABBREV: &str = include_str!("../abbreviations.txt");

/// Количество загруженных аббревиатур (для лога).
pub fn count() -> usize {
    default_abbrev_specs().len()
}

/// Дефолтный словарь: встроенный список, перекрытый внешним файлом,
/// с автогенерацией фонетических вариантов.
pub fn default_abbrev_specs() -> Vec<AbbrevSpec> {
    let text = external_override().unwrap_or_else(|| DEFAULT_ABBREV.to_string());
    parse_specs(&text)
}

/// Внешний файл имеет приоритет над встроенным (правка без пересборки).
/// На Anbernic/Linux: $HOME/.config/pilink/abbreviations.txt.
fn external_override() -> Option<String> {
    let home = std::env::var("HOME").ok()?;
    let path = std::path::PathBuf::from(home)
        .join(".config")
        .join("pilink")
        .join("abbreviations.txt");
    std::fs::read_to_string(path).ok().filter(|s| !s.trim().is_empty())
}

/// Разбор списка: строка = `Написание [| особые произношения]`.
fn parse_specs(text: &str) -> Vec<AbbrevSpec> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (word, extra) = match line.split_once('|') {
            Some((w, rest)) => (w.trim(), rest),
            None => (line, ""),
        };
        if word.is_empty() {
            continue;
        }
        let canonical = word.to_string();
        let lower = canonical.to_lowercase();

        // Фонетика «по буквам» — только для чисто латинских имён
        // (k8s, ci/cd — только особые произношения).
        let mut phrases: Vec<String> = Vec::new();
        if !lower.is_empty() && lower.chars().all(|c| c.is_ascii_alphabetic()) {
            phrases.extend(generate_phonetics(&lower));
        }
        for e in extra.split(',') {
            let e = e.trim();
            if !e.is_empty() {
                phrases.push(e.to_string());
            }
        }

        let set: BTreeSet<String> =
            phrases.into_iter().filter(|p| !p.trim().is_empty()).collect();
        if set.is_empty() {
            eprintln!("[STT] warn: аббревиатура {canonical:?}: нет ни одной фразы — пропущена");
            continue;
        }
        out.push(AbbrevSpec {
            phrases: set.into_iter().collect(),
            replacement: canonical,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Генерация произношений «от противного»
// ---------------------------------------------------------------------------

/// Варианты произношения латинской буквы в русской речи
/// ([английское название, русское название, ...]).
fn letter_variants(c: char) -> Vec<&'static str> {
    match c {
        'a' => vec!["эй", "а"],
        'b' => vec!["би", "бэ"],
        'c' => vec!["си", "цэ"],
        'd' => vec!["ди", "дэ"],
        'e' => vec!["и", "е"],
        'f' => vec!["эф"],
        'g' => vec!["джи", "гэ"],
        'h' => vec!["эйч", "аш", "эш", "х"],
        'i' => vec!["ай", "и"],
        'j' => vec!["джей"],
        'k' => vec!["кей", "ка"],
        'l' => vec!["эл"],
        'm' => vec!["эм"],
        'n' => vec!["эн"],
        'o' => vec!["оу", "о"],
        'p' => vec!["пи", "пэ"],
        'q' => vec!["кью"],
        'r' => vec!["эр"],
        's' => vec!["эс", "с"],
        't' => vec!["ти", "тэ"],
        'u' => vec!["ю", "у"],
        'v' => vec!["ви", "вэ"],
        'w' => vec!["дабл ю"],
        'x' => vec!["экс", "икс"],
        'y' => vec!["вай"],
        'z' => vec!["зэт", "зэ"],
        _ => vec![],
    }
}

/// Согласный из русского названия буквы — для «консонантной» схемы
/// («dns» → д-н-с = «днс»). Гласные (u, i, o, e, a) дают русскую букву целиком
/// или ничего — тогда схема может пропуститься.
fn letter_consonant(c: char) -> Option<&'static str> {
    match c {
        'b' => Some("б"),
        'c' => Some("ц"),
        'd' => Some("д"),
        'f' => Some("ф"),
        'g' => Some("г"),
        'h' => Some("х"),
        'k' => Some("к"),
        'l' => Some("л"),
        'm' => Some("м"),
        'n' => Some("н"),
        'p' => Some("п"),
        'r' => Some("р"),
        's' => Some("с"),
        't' => Some("т"),
        'v' => Some("в"),
        'z' => Some("з"),
        'u' => Some("у"),
        'i' => Some("и"),
        'o' => Some("о"),
        'e' => Some("е"),
        'a' => Some("а"),
        _ => None,
    }
}

/// Падежные суффиксы для слитных однословных форм.
const CASE_SUFFIXES: [&str; 4] = ["а", "у", "ом", "е"];

/// Сгенерировать фразы-произношения для аббревиатуры в нижнем регистре:
/// - кросс-произведение названий букв (рус./англ.), раздельно;
/// - те же цепочки слитно;
/// - «консонантная» форма (dns → днс, usb → усб) с падежами;
/// - падежи для слитной формы основного (английского) профиля.
fn generate_phonetics(lower: &str) -> Vec<String> {
    let letters: Vec<Vec<&str>> = lower.chars().map(letter_variants).collect();
    if letters.is_empty() || letters.iter().any(|v| v.is_empty()) {
        return Vec::new();
    }

    // Кросс-произведение с усечением (полный профайл сохраняется: первые
    // элементы — английские названия).
    let mut combos: Vec<Vec<&str>> = vec![Vec::new()];
    for var in &letters {
        let mut next = Vec::new();
        for c in &combos {
            for v in var {
                let mut n = c.clone();
                n.push(*v);
                next.push(n);
            }
        }
        combos = next;
        if combos.len() > 64 {
            combos.truncate(64);
        }
    }

    let mut out = BTreeSet::new();
    for c in &combos {
        let sep = c.join(" ");
        out.insert(sep.clone());
        out.insert(sep.replace(' ', "")); // слитно
    }

    // Падежи слитной формы основного профиля («випиэса», «випиэсу»…).
    let main = combos[0].concat();
    for suf in CASE_SUFFIXES {
        out.insert(format!("{main}{suf}"));
    }

    // Консонантная схема («днс», «усб», «цпу», «смс») с падежами.
    let cons: String = lower.chars().filter_map(letter_consonant).collect();
    if cons.chars().count() >= 2 {
        out.insert(cons.clone());
        for suf in CASE_SUFFIXES {
            out.insert(format!("{cons}{suf}"));
        }
    }

    out.into_iter().collect()
}

// ---------------------------------------------------------------------------
// Тесты генератора
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_both_letter_profiles() {
        let vps = generate_phonetics("vps");
        // английский профиль: раздельно и слитно
        assert!(vps.contains(&"ви пи эс".to_string()), "{vps:?}");
        assert!(vps.contains(&"випиэс".to_string()), "{vps:?}");
        // русский профиль
        assert!(vps.contains(&"вэ пэ эс".to_string()), "{vps:?}");
        // падежи слитного основного профиля
        assert!(vps.contains(&"випиэса".to_string()), "{vps:?}");
        // консонантная схема
        assert!(vps.contains(&"впс".to_string()), "{vps:?}");
    }

    #[test]
    fn generates_slur_and_consonant_forms() {
        let dns = generate_phonetics("dns");
        assert!(dns.contains(&"дэ эн эс".to_string()), "{dns:?}");
        assert!(dns.contains(&"днс".to_string()), "{dns:?}");
        assert!(dns.contains(&"днса".to_string()), "{dns:?}");

        let usb = generate_phonetics("usb");
        assert!(usb.contains(&"ю эс би".to_string()), "{usb:?}");
        assert!(usb.contains(&"усб".to_string()), "{usb:?}");

        let html = generate_phonetics("html");
        // эйч/аш/эш/х × ти/тэ — все покрываются кросс-произведением
        assert!(html.contains(&"эйч ти эм эл".to_string()), "{html:?}");
        assert!(html.contains(&"аш тэ эм эл".to_string()), "{html:?}");
        assert!(html.contains(&"аштиэмэл".to_string()), "{html:?}");
    }

    #[test]
    fn parse_overrides_and_case() {
        let specs = parse_specs(
            "# комментарий\n\nhttps | хттпс, титипис\nGitHub | гит хаб\nK8s | кейтс\n",
        );
        assert_eq!(specs.len(), 3);
        // Регистр канонического написания сохранён
        assert_eq!(specs[1].replacement, "GitHub");
        // Особые произношения на месте
        assert!(specs[0].phrases.contains(&"хттпс".to_string()));
        assert!(specs[0].phrases.contains(&"титипис".to_string()));
        // Генерация по буквам тоже добавлена (h→эйч, t→ти, t→ти, p→пи, s→эс)
        assert!(specs[0].phrases.contains(&"эйч ти ти пи эс".to_string()));
        assert!(specs[2].phrases.contains(&"кейтс".to_string()));
        // k8s — не латиница, по буквам не генерируется
        assert!(!specs[2].phrases.contains(&"к 8 с".to_string()));
    }

    #[test]
    fn default_list_parses() {
        let specs = default_abbrev_specs();
        assert!(specs.len() >= 70, "в списке должно быть ~80 записей: {}", specs.len());
        // Все записи имеют replacement и хотя бы одну фразу
        for s in &specs {
            assert!(!s.replacement.is_empty());
            assert!(!s.phrases.is_empty(), "{:?}", s.replacement);
        }
    }
}

/// Сгенерировать файл hotwords для sherpa-onnx-online-websocket-server:
/// по строке на каждое произношение («вай фай :2.0»).
/// Используется stt.rs при PILINK_HOTWORDS=1.
pub fn write_hotwords_file(path: &str) -> Result<(), String> {
    let specs = default_abbrev_specs();
    let mut lines = BTreeSet::new();
    for spec in &specs {
        for phrase in &spec.phrases {
            let words: Vec<&str> = phrase.split_whitespace().collect();
            if !words.is_empty() {
                lines.insert(format!("{} :2.0", words.join(" ")));
            }
        }
    }
    if lines.is_empty() {
        return Err("словарь аббревиатур пуст".into());
    }
    let body = lines.into_iter().collect::<Vec<_>>().join("\n");
    std::fs::write(path, body).map_err(|e| e.to_string())
}
