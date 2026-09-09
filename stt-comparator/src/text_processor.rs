//! Постобработка распознанного текста — порт из Verba (SpeechToText).
//!
//! Пайплайн: голосовые команды → «плюс»/«минус» → числа → даты → нормализация.
//! Всё rule-based, без нейросетей — стоимость ≈ 0 даже на Anbernic.
//! Конфигурация через переменные окружения (PILINK_TEXTPROC=0 — выключить).

use crate::abbreviations::default_abbrev_specs;


// ---------------------------------------------------------------------------
// Конфигурация постобработки (в Verba живёт в settings.rs; в PI Link — env)
// ---------------------------------------------------------------------------

/// Голосовая команда: фразы-вариации → действие.
/// Действие: "punct" (value = литерал), "newline", "new_paragraph",
/// "smart_quote", "capitalize_next", "lowercase_next", "delete_last_word".
#[derive(Debug, Clone)]
pub struct VoiceCommandSpec {
    pub phrases: Vec<String>,
    pub action: String,
    pub value: String,
}

/// Аббревиатура: произношения → каноническая запись.
#[derive(Debug, Clone)]
pub struct AbbrevSpec {
    pub phrases: Vec<String>,
    pub replacement: String,
}

/// Настройки постобработки. В PI Link конфигурируются переменными окружения:
/// PILINK_TEXTPROC=0 — выключить всё; PILINK_NUMBERS=0 — без чисел;
/// PILINK_DATES=0, PILINK_HESITATIONS=0, PILINK_CAPITALIZE=0,
/// PILINK_ABBREVS=0 — точечные отключения.
#[derive(Debug, Clone)]
pub struct TextProcessing {
    pub enabled: bool,
    pub convert_numbers: bool,
    pub convert_dates: bool,
    pub remove_hesitations: bool,
    pub capitalize_sentences: bool,
    pub replace_abbreviations: bool,
    pub commands: Vec<VoiceCommandSpec>,
    pub abbreviations: Vec<AbbrevSpec>,
}

impl Default for TextProcessing {
    fn default() -> Self {
        Self {
            enabled: true,
            convert_numbers: true,
            convert_dates: true,
            remove_hesitations: true,
            capitalize_sentences: true,
            replace_abbreviations: true,
            commands: Vec::new(),
            abbreviations: Vec::new(),
        }
    }
}

impl TextProcessing {
    /// Конфигурация из переменных окружения (все включены по умолчанию).
    pub fn from_env() -> Self {
        fn env_bool(name: &str, default: bool) -> bool {
            std::env::var(name).ok().map(|v| v != "0").unwrap_or(default)
        }
        Self {
            enabled: env_bool("PILINK_TEXTPROC", true),
            convert_numbers: env_bool("PILINK_NUMBERS", true),
            convert_dates: env_bool("PILINK_DATES", true),
            remove_hesitations: env_bool("PILINK_HESITATIONS", true),
            capitalize_sentences: env_bool("PILINK_CAPITALIZE", true),
            replace_abbreviations: env_bool("PILINK_ABBREVS", true),
            commands: Vec::new(),
            abbreviations: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Команды
// ---------------------------------------------------------------------------

/// Действие голосовой команды.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Вставить литерал. `space_before`/`space_after` — приклейка к словам.
    Punct {
        text: String,
        space_before: bool,
        space_after: bool,
    },
    NewLine,
    NewParagraph,
    /// Контекстная кавычка: чередует « и » внутри одной диктовки.
    SmartQuote,
    /// Следующее слово — с заглавной буквы.
    CapitalizeNext,
    /// Следующее слово — со строчной буквы.
    LowercaseNext,
    /// Удалить последнее вставленное слово.
    DeleteLastWord,
}

#[derive(Debug, Clone)]
struct Command {
    /// Нормализованные слова фразы (lowercase, ё→е).
    words: Vec<String>,
    action: Action,
}

// ---------------------------------------------------------------------------
// Процессор
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct TextProcessor {
    /// Постобработка включена (PILINK_TEXTPROC=0 — выключена).
    pub enabled: bool,
    /// Команды, отсортированные по длине фразы (длинные — первыми).
    commands: Vec<Command>,
    /// Аббревиатуры: «вай фай» → WiFi. Длинные фразы первыми.
    abbreviations: Vec<Abbrev>,
    pub convert_numbers: bool,
    pub convert_dates: bool,
    pub remove_hesitations: bool,
    pub capitalize_sentences: bool,
    pub replace_abbreviations: bool,
}

// ---------------------------------------------------------------------------
// Аббревиатуры: сказанные по-русски → латиница
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Abbrev {
    /// Фонетическая цепочка фразы без разделителей (lowercase, ё→е,
    /// без дефисов и мягких знаков): «эйч ти эм эл» → "эйчтиэмэл".
    joined: String,
    /// Сколько слов в исходной фразе (≥2 — разрешён падежный хвост).
    word_count: usize,
    replacement: String,
}

impl TextProcessor {
    pub fn from_settings(tp: &TextProcessing) -> Self {
        let abbrev_specs: Vec<AbbrevSpec> = if tp.abbreviations.is_empty() {
            default_abbrev_specs()
        } else {
            tp.abbreviations.clone()
        };
        let mut abbreviations: Vec<Abbrev> = Vec::new();
        for spec in &abbrev_specs {
            let replacement = spec.replacement.trim().to_string();
            if replacement.is_empty() {
                eprintln!("[STT] warn: аббревиатура {spec:?}: пустой replacement — пропущена");
                continue;
            }
            for phrase in &spec.phrases {
                let words: Vec<String> = phrase
                    .split_whitespace()
                    .map(normalize_vocab)
                    .filter(|w| !w.is_empty())
                    .collect();
                if words.is_empty() {
                    continue;
                }
                let word_count = words.len();
                let joined = words.concat();
                abbreviations.push(Abbrev { joined, word_count, replacement: replacement.clone() });
            }
        }
        // Самые длинные фонетические цепочки первыми, чтобы «хттпс»
        // матчилось раньше «хттп», а «ви пи эс» — раньше «пи».
        abbreviations.sort_by_key(|a| std::cmp::Reverse(a.joined.chars().count()));

        let mut specs: Vec<VoiceCommandSpec> = tp.commands.clone();
        if specs.is_empty() {
            specs = default_command_specs();
        }

        let mut commands: Vec<Command> = Vec::new();
        for spec in &specs {
            let action = match spec.action.as_str() {
                "punct" => {
                    if spec.value.is_empty() {
                        eprintln!("[STT] warn: команда {spec:?}: пустое значение punct — пропущена");
                        continue;
                    }
                    let (space_before, space_after) = punct_spacing(&spec.value);
                    Action::Punct {
                        text: spec.value.clone(),
                        space_before,
                        space_after,
                    }
                }
                "newline" => Action::NewLine,
                "new_paragraph" => Action::NewParagraph,
                "smart_quote" => Action::SmartQuote,
                "capitalize_next" => Action::CapitalizeNext,
                "lowercase_next" => Action::LowercaseNext,
                "delete_last_word" => Action::DeleteLastWord,
                other => {
                    eprintln!("[STT] warn: команда {spec:?}: неизвестное действие \"{other}\" — пропущена");
                    continue;
                }
            };
            for phrase in &spec.phrases {
                let words: Vec<String> =
                    phrase.split_whitespace().map(normalize).collect();
                if words.is_empty() {
                    continue;
                }
                commands.push(Command { words, action: action.clone() });
            }
        }
        // Длинные фразы первыми: «точка с запятой» раньше «точка».
        commands.sort_by_key(|c| std::cmp::Reverse(c.words.len()));

        Self {
            enabled: tp.enabled,
            commands,
            abbreviations,
            convert_numbers: tp.convert_numbers,
            convert_dates: tp.convert_dates,
            remove_hesitations: tp.remove_hesitations,
            capitalize_sentences: tp.capitalize_sentences,
            replace_abbreviations: tp.replace_abbreviations,
        }
    }

    /// Глобальный процессор, сконфигурированный из env (создаётся один раз).
    pub fn shared() -> &'static TextProcessor {
        static P: std::sync::OnceLock<TextProcessor> = std::sync::OnceLock::new();
        P.get_or_init(|| TextProcessor::from_settings(&TextProcessing::from_env()))
    }

    /// Обработать финальный текст диктовки.
    pub fn process(&self, text: &str) -> String {
        // Дефисные токены, все части которых — числительные/порядковые
        // (ASR склеивает соседние числа: «два-три», «четыре-пять»),
        // разрезаются на отдельные слова — иначе они ломают числовые
        // прогоны. Составные с не-числовыми частями («какой-то», «вай-фай»)
        // не трогаются.
        let mut tokens: Vec<&str> = Vec::new();
        let mut orig_index: Vec<usize> = Vec::new();
        let mut was_split: Vec<bool> = Vec::new();
        let mut orig = 0usize;
        for t in text.split_whitespace() {
            if t.contains('-') {
                let parts: Vec<&str> = t.split('-').collect();
                let all_num = parts.len() > 1
                    && parts.iter().all(|p| {
                        let n = normalize(p);
                        number_token(&n).is_some() || ordinal_day(&n).is_some()
                    });
                if all_num {
                    for p in parts {
                        tokens.push(p);
                        orig_index.push(orig);
                        was_split.push(true);
                    }
                    orig += 1;
                    continue;
                }
            }
            tokens.push(t);
            orig_index.push(orig);
            was_split.push(false);
            orig += 1;
        }
        let mut out = Output::default();
        // Кавычки чередуются внутри одной диктовки.
        let mut quote_is_open = true;
        let mut capitalize_next = false;
        let mut lowercase_next = false;

        let mut i = 0;
        while i < tokens.len() {
            let norm = normalize(tokens[i]);

            // 0) «плюс» / «минус» / «дефис» / «тире» — ПЕРЕД match_command,
            //    иначе «тире» матчится как команда punct("—") и разрывает
            //    числовой прогон («пять тире три» → "5 — 3" вместо "5-3").
            if norm == "плюс" && next_is_number(&tokens, i + 1) {
                out.push_punct("+", true, false);
                i += 1;
                continue;
            }
            if (norm == "минус" || norm == "дефис" || strip_punct(&norm) == "тире")
                && i > 0
                && is_numberish(tokens[i - 1])
                && next_is_number(&tokens, i + 1)
            {
                out.push_punct("-", false, false);
                i += 1;
                continue;
            }

            // 1) Голосовые команды (жадный longest-match).
            if let Some((len, action)) = self.match_command(&tokens, i) {
                // «удалить» срабатывает как команда ТОЛЬКО если после неё
                // нет обычных слов (иначе «я хочу удалить файл» удалит
                // «хочу» вместо того чтобы остаться обычным словом).
                // Разрешаем «удалить» перед другими командами (точка, новая строка)
                // или в конце текста.
                if action == Action::DeleteLastWord && !self.is_tail_commands_only(&tokens, i + len) {
                    // Не команда — пропускаем и обрабатываем как обычное слово ниже.
                } else {
                    match action {
                        Action::Punct { text, space_before, space_after } => {
                            out.push_punct(&text, space_before, space_after);
                        }
                        Action::NewLine => out.push_newline(1),
                        Action::NewParagraph => out.push_newline(2),
                        Action::SmartQuote => {
                            let ch = if quote_is_open { '«' } else { '»' };
                            let was_open = quote_is_open;
                            quote_is_open = !quote_is_open;
                            out.push_punct(&ch.to_string(), was_open, !was_open);
                        }
                        Action::CapitalizeNext => capitalize_next = true,
                        Action::LowercaseNext => lowercase_next = true,
                        Action::DeleteLastWord => out.pop_last_word(),
                    }
                    i += len;
                    continue;
                }
            }

            // 2) Слова-паразиты.
            if self.remove_hesitations && HESITATIONS.contains(&norm.as_str()) {
                i += 1;
                continue;
            }

            // 3) Аббревиатуры: «вай фай» → WiFi, «випиэс» → VPS.
            if self.replace_abbreviations {
                if let Some((len, replacement)) = self.match_abbrev(&tokens, i) {
                    let mut word = replacement;
                    if capitalize_next {
                        word = capitalize_first(&word);
                    }
                    if lowercase_next {
                        word = lowercase_first(&word);
                    }
                    capitalize_next = false;
                    lowercase_next = false;
                    out.push_word(&word);
                    i += len;
                    continue;
                }
            }

            // 4) Дата: порядковое числительное + месяц («пятое марта»).
            if self.convert_dates {
                if let Some((len, day)) = parse_ordinal_day(&tokens, i) {
                    if let Some(month) =
                        tokens.get(i + len).map(|t| normalize(t)).and_then(|m| month_name(&m))
                    {
                        out.push_word(&day.to_string());
                        out.push_word(month);
                        i += len + 1;
                        continue;
                    }
                }
            }

            // 4) Числительные в именительном падеже («восемьсот двадцать шесть»).
            if self.convert_numbers {
                if let Some((len, values)) = parse_number_run(&tokens, i) {
                    // Количественное + месяц тоже дата: «пять марта».
                    if self.convert_dates {
                        if let Some(month) = tokens
                            .get(i + len)
                            .map(|t| normalize(t))
                            .and_then(|m| month_name(&m))
                        {
                            for v in &values {
                                out.push_word(&v.to_string());
                            }
                            out.push_word(month);
                            i += len + 1;
                            continue;
                        }
                    }
                    // Диапазон из одного дефисного токена («два-три дня»)
                    // → «2-3»; часть длинного прогона цифр — склейка без
                    // пробелов («три шесть семь» → 367).
                    let single_hyphen = was_split[i]
                        && (i + len <= tokens.len())
                        && orig_index[i..i + len].iter().all(|&o| o == orig_index[i]);
                    if single_hyphen && values.iter().all(|v| *v < 10) {
                        let hyphenated = values
                            .iter()
                            .map(|v| v.to_string())
                            .collect::<Vec<_>>()
                            .join("-");
                        out.push_word(&hyphenated);
                    } else if values.len() > 1 && values.iter().all(|v| *v < 10) {
                        let joined: String =
                            values.iter().map(|v| v.to_string()).collect();
                        out.push_word(&joined);
                    } else {
                        for v in &values {
                            out.push_word(&format_number(*v));
                        }
                    }
                    i += len;
                    continue;
                }
            }

            // 5) Обычное слово.
            let mut word = tokens[i].to_string();
            if capitalize_next {
                word = capitalize_first(&word);
            }
            if lowercase_next {
                word = lowercase_first(&word);
            }
            capitalize_next = false;
            lowercase_next = false;
            out.push_word(&word);
            i += 1;
        }

        let mut result = out.s;
        if self.capitalize_sentences {
            result = capitalize_sentences(&result);
        }
        collapse_spaces(&result)
    }

    /// Жадный поиск команды: самая длинная фраза, совпадающая с tokens[i..].
    /// Токены сравниваются без пунктуации (ASR может добавить «,» или «.»
    /// к слову — «точка,» не должно мешать матчить «точка с запятой»).
    fn match_command(&self, tokens: &[&str], i: usize) -> Option<(usize, Action)> {
        for cmd in &self.commands {
            let len = cmd.words.len();
            if i + len > tokens.len() {
                continue;
            }
            if tokens[i..i + len]
                .iter()
                .map(|t| strip_punct(&normalize(t)))
                .eq(cmd.words.iter().cloned())
            {
                return Some((len, cmd.action.clone()));
            }
        }
        None
    }

    /// Проверить что все токены начиная с `from` — это команды (пунктуация,
    /// новая строка и т.п.), а не обычные слова. Используется для «удалить»:
    /// команда срабатывает только если после неё нет обычных слов.
    fn is_tail_commands_only(&self, tokens: &[&str], from: usize) -> bool {
        let mut j = from;
        while j < tokens.len() {
            if self.match_command(tokens, j).is_some() {
                let (len, _) = self.match_command(tokens, j).unwrap();
                j += len;
            } else {
                // Не команда — проверим слова-паразиты (они тоже пропускаются)
                let norm = normalize(tokens[j]);
                if self.remove_hesitations && HESITATIONS.contains(&norm.as_str()) {
                    j += 1;
                } else {
                    return false;
                }
            }
        }
        true
    }

    /// Поиск аббревиатуры, начиная с tokens[i]. Сравнивается фонетическая
    /// цепочка целиком: 1–4 соседних токена склеиваются и сравниваются с
    /// фразой без разделителей. Это безразлично к тому, как ASR порезал
    /// произношение: «эйчтиэмэл», «эйч ти эмэль» и «эйч ти эм эл» — одно
    /// и то же. Правила:
    /// - однословные фразы — только точное совпадение (защита от «иисус»);
    /// - фразы из ≥2 слов допускают падежный хвост ≤4 букв на конце
    ///   («вай файа» → WiFi, «гитхабе» → GitHub).
    fn match_abbrev(&self, tokens: &[&str], i: usize) -> Option<(usize, String)> {
        for ab in &self.abbreviations {
            let mut concat = String::new();
            for take in 1..=7usize {
                if i + take > tokens.len() {
                    break;
                }
                concat.push_str(&normalize_vocab(tokens[i + take - 1]));
                let ok = if ab.word_count == 1 {
                    concat == ab.joined
                } else {
                    concat == ab.joined
                        || (concat.starts_with(ab.joined.as_str())
                            && concat.chars().count() - ab.joined.chars().count() <= 4)
                };
                if ok {
                    return Some((take, ab.replacement.clone()));
                }
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Накопитель вывода: управляет пробелами и приклейкой пунктуации
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Output {
    s: String,
    /// После предыдущего элемента не нужен пробел (например, после « или -).
    glue_next: bool,
}

impl Output {
    fn push_word(&mut self, w: &str) {
        if !self.s.is_empty() && !self.glue_next && !self.s.ends_with('\n') && !self.s.ends_with(' ')
        {
            self.s.push(' ');
        }
        self.glue_next = false;
        self.s.push_str(w);
    }

    fn push_punct(&mut self, p: &str, space_before: bool, space_after: bool) {
        if space_before {
            if !self.s.is_empty() && !self.s.ends_with('\n') && !self.s.ends_with(' ') {
                self.s.push(' ');
            }
        } else {
            while self.s.ends_with(' ') {
                self.s.pop();
            }
        }
        self.s.push_str(p);
        self.glue_next = !space_after;
    }

    fn push_newline(&mut self, count: usize) {
        while self.s.ends_with(' ') {
            self.s.pop();
        }
        for _ in 0..count {
            self.s.push('\n');
        }
        self.glue_next = false;
    }

    fn pop_last_word(&mut self) {
        let trimmed = self
            .s
            .trim_end_matches(|c: char| c.is_whitespace() || ",.!?;:»«()—-".contains(c));
        // Find the last whitespace (space, newline, tab) — not just space.
        // Previously used rfind(' ') which missed '\n', causing the entire
        // text to be cleared when the last "word" was after a newline
        // (e.g. after "новый абзац" command).
        match trimmed.rfind(|c: char| c.is_whitespace()) {
            Some(pos) => {
                let ch = trimmed.as_bytes()[pos] as char;
                if ch == '\n' {
                    // After a newline: keep the newline, remove only the word
                    // "Привет\n\nМир" → "Привет\n\n" (not "Привет\n")
                    self.s.truncate(pos + 1);
                } else {
                    // After a space: remove the space and the word
                    // "Привет мир" → "Привет"
                    self.s.truncate(pos);
                }
            }
            None => self.s.clear(),
        }
        self.glue_next = false;
    }
}

// ---------------------------------------------------------------------------
// Нормализация
// ---------------------------------------------------------------------------

/// Нижний регистр + ё→е — для сравнения слов.
fn normalize(word: &str) -> String {
    word.to_lowercase().replace('ё', "е")
}

/// Нормализация для словаря аббревиатур: как normalize, но без дефисов
/// («вай-фай» → "вайфай") и без мягкого знака на конце («эмэль» → "эмэл",
/// «эль» → "эл") — ASR непредсказуемо пишет ь в транслитерациях букв.
fn normalize_vocab(word: &str) -> String {
    word.to_lowercase()
        .replace('ё', "е")
        .replace('-', "")
        .trim_end_matches('ь')
        .to_string()
}

/// Токен — число: словом-числительное или цифрами (ASR иногда выдаёт «79»).

fn capitalize_first(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn lowercase_first(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(c) => c.to_lowercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Капитализация начала предложения: после . ! ? \n « и в самом начале.
/// Капитализация начала предложения: после . ! ? \n « и в самом начале.
/// Цифры/знаки в начале предложения НЕ делают следующее слово заглавным
/// ("5 марта", а не "5 Марта").
fn capitalize_sentences(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut cap = true;
    for ch in s.chars() {
        if cap {
            if ch.is_alphabetic() {
                result.extend(ch.to_uppercase());
                cap = false;
            } else {
                result.push(ch);
                if !ch.is_whitespace() && ch != '«' && ch != '(' {
                    cap = false; // цифра/знак — начало предложения уже прошло;
                                 // открывающие « и ( — прозрачны
                }
            }
            continue;
        }
        result.push(ch);
        if matches!(ch, '.' | '!' | '?' | '\n' | '«') {
            cap = true;
        }
    }
    result
}

/// Схлопывание повторных пробелов, трим по краям строк.
fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if ch == ' ' {
            if out.is_empty() || out.ends_with('\n') || prev_space {
                continue;
            }
            prev_space = true;
            out.push(' ');
        } else {
            prev_space = false;
            out.push(ch);
        }
    }
    // Trim only spaces/tabs from edges — preserve trailing newlines
    // (they may be significant, e.g. after "новый абзац" command).
    let s = out.as_str();
    let start = s.len() - s.trim_start_matches(|c: char| c == ' ' || c == '\t').len();
    let end = s.trim_end_matches(|c: char| c == ' ' || c == '\t').len();
    s[start..end].to_string()
}

/// Правила приклейки знака препинания к словам.
fn punct_spacing(p: &str) -> (bool, bool) {
    match p {
        "«" | "(" => (true, false),   // пробел до, приклейка после
        "»" | ")" | "," | "." | "!" | "?" | ";" | ":" => (false, true),
        "—" | "–" => (true, true),    // тире с пробелами
        "-" => (false, false),        // дефис приклеен с двух сторон
        _ => (true, true),            // прочие символы (→, + и т.п.) — с пробелами
    }
}

// ---------------------------------------------------------------------------
// Числительные (им. падеж ед. числа)
// ---------------------------------------------------------------------------

/// Ранг разряда внутри числа: внутри одного числа слова идут строго
/// по убыванию ранга (сотни → десятки → единицы).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Unit = 1,    // один..девять, ноль
    Teen = 2,    // десять..девятнадцать
    Tens = 3,    // двадцать..девяносто
    Hundred = 4, // сто..девятьсот
}

#[derive(Debug, Clone, Copy)]
enum NumTok {
    Small(u64, Rank),
    /// Множитель разряда: тысяча/миллион/миллиард.
    Mult(u64),
}

fn number_token(norm: &str) -> Option<NumTok> {
    let v = match norm {
        "ноль" => 0,
        "один" | "одна" | "одно" => 1,
        "два" | "две" => 2,
        "три" => 3,
        "четыре" => 4,
        "пять" => 5,
        "шесть" => 6,
        "семь" => 7,
        "восемь" => 8,
        "девять" => 9,
        "десять" => 10,
        "одиннадцать" => 11,
        "двенадцать" => 12,
        "тринадцать" => 13,
        "четырнадцать" => 14,
        "пятнадцать" => 15,
        "шестнадцать" => 16,
        "семнадцать" => 17,
        "восемнадцать" => 18,
        "девятнадцать" => 19,
        "двадцать" => 20,
        "тридцать" => 30,
        "сорок" => 40,
        "пятьдесят" => 50,
        "шестьдесят" => 60,
        "семьдесят" => 70,
        "восемьдесят" => 80,
        "девяносто" => 90,
        "сто" => 100,
        "двести" => 200,
        "триста" => 300,
        "четыреста" => 400,
        "пятьсот" => 500,
        "шестьсот" => 600,
        "семьсот" => 700,
        "восемьсот" => 800,
        "девятьсот" => 900,
        "тысяча" => return Some(NumTok::Mult(1_000)),
        "миллион" => return Some(NumTok::Mult(1_000_000)),
        "миллиард" => return Some(NumTok::Mult(1_000_000_000)),
        _ => return None,
    };
    let rank = if v == 0 {
        Rank::Unit
    } else if v < 10 {
        Rank::Unit
    } else if v < 20 {
        Rank::Teen
    } else if v < 100 {
        Rank::Tens
    } else {
        Rank::Hundred
    };
    Some(NumTok::Small(v, rank))
}

/// Токен — число: словом-числительное или цифрами (ASR иногда выдаёт «79»).
fn is_numberish(token: &str) -> bool {
    number_token(&normalize(token)).is_some() || is_digit_token(token)
}

/// Убрать пунктуацию из токена для сравнения с командами.
/// «точка,» → «точка», «мир.» → «мир», «запятая!» → «запятая».
fn strip_punct(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == 'ё')
        .collect()
}

/// Токен — только цифры («79»). Отдельная проверка: цифры в таблицу
/// числительных не входят.
fn is_digit_token(token: &str) -> bool {
    !token.is_empty() && token.chars().all(|c| c.is_ascii_digit())
}

/// Есть ли число в tokens[pos] (без выхода за границы).
fn next_is_number(tokens: &[&str], pos: usize) -> bool {
    tokens.get(pos).map(|t| is_numberish(t)).unwrap_or(false)
}

/// Разбор последовательности числительных, начиная с tokens[i].
/// Внутри одного числа разряды идут строго по убыванию (сотни→десятки→единицы),
/// поэтому «восемьсот двадцать шесть» = 826, а «три пять семь» = 3 5 7.
/// Возвращает (сколько слов съедено, значения групп).
fn parse_number_run(tokens: &[&str], i: usize) -> Option<(usize, Vec<u64>)> {
    let mut groups: Vec<u64> = Vec::new();
    let mut total: u64 = 0;
    let mut current: u64 = 0;
    let mut last_rank: Option<Rank> = None;
    let mut len = 0usize;

    while let Some(tok) = tokens.get(i + len) {
        match number_token(&normalize(tok)) {
            Some(NumTok::Small(v, rank)) => {
                if last_rank.is_some_and(|lr| rank >= lr) {
                    // Ранг не убывает — новая группа (новое число).
                    groups.push(total + current);
                    total = 0;
                    current = 0;
                }
                current += v;
                last_rank = Some(rank);
                len += 1;
            }
            Some(NumTok::Mult(m)) => {
                // «тысяча» = 1000; «одна тысяча» = 1000.
                total = (total + current.max(1)) * m;
                current = 0;
                last_rank = None;
                len += 1;
            }
            None => break,
        }
    }
    if len == 0 {
        return None;
    }
    groups.push(total + current);
    Some((len, groups))
}

/// Форматирование числа: разряды через пробел начиная с 10 000.
fn format_number(v: u64) -> String {
    let s = v.to_string();
    if s.len() <= 4 {
        return s;
    }
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && (bytes.len() - idx) % 3 == 0 {
            out.push(' ');
        }
        out.push(b as char);
    }
    out
}

// ---------------------------------------------------------------------------
// Даты: порядковые числительные + месяцы
// ---------------------------------------------------------------------------

fn ordinal_day(norm: &str) -> Option<u32> {
    let v = match norm {
        "первое" => 1,
        "второе" => 2,
        "третье" => 3,
        "четвертое" => 4,
        "пятое" => 5,
        "шестое" => 6,
        "седьмое" => 7,
        "восьмое" => 8,
        "девятое" => 9,
        "десятое" => 10,
        "одиннадцатое" => 11,
        "двенадцатое" => 12,
        "тринадцатое" => 13,
        "четырнадцатое" => 14,
        "пятнадцатое" => 15,
        "шестнадцатое" => 16,
        "семнадцатое" => 17,
        "восемнадцатое" => 18,
        "девятнадцатое" => 19,
        "двадцатое" => 20,
        "тридцатое" => 30,
        _ => return None,
    };
    Some(v)
}

/// «двадцать третье» / «тридцать первое» — составные порядковые.
fn parse_ordinal_day(tokens: &[&str], i: usize) -> Option<(usize, u32)> {
    let first = normalize(tokens.get(i)?);
    if let Some(day) = ordinal_day(&first) {
        return Some((1, day));
    }
    // Десятки + единица-порядковое.
    let tens = match first.as_str() {
        "двадцать" => 20,
        "тридцать" => 30,
        _ => return None,
    };
    let unit = ordinal_day(&normalize(tokens.get(i + 1)?))?;
    if unit >= 10 {
        return None; // «двадцать десятое» — не дата
    }
    Some((2, tens + unit))
}

fn month_name(norm: &str) -> Option<&'static str> {
    let name = match norm {
        "января" => "января",
        "февраля" => "февраля",
        "марта" => "марта",
        "апреля" => "апреля",
        "мая" => "мая",
        "июня" => "июня",
        "июля" => "июля",
        "августа" => "августа",
        "сентября" => "сентября",
        "октября" => "октября",
        "ноября" => "ноября",
        "декабря" => "декабря",
        _ => return None,
    };
    Some(name)
}

// ---------------------------------------------------------------------------
// Слова-паразиты и дефолтные команды
// ---------------------------------------------------------------------------

const HESITATIONS: &[&str] = &["э", "ээ", "эээ", "мм", "ммм", "мммм"];

/// Дефолтный словарь аббревиатур — в отдельном модуле
/// [`crate::abbreviations`] (там же логика построения «от противного»).

/// Дефолтный набор команд. Пользователь может переопределить в settings.json
/// (поле `text_processing.commands`; пустой список = дефолт).
pub fn default_command_specs() -> Vec<VoiceCommandSpec> {
    fn p(phrases: &[&str], value: &str) -> VoiceCommandSpec {
        VoiceCommandSpec {
            phrases: phrases.iter().map(|s| s.to_string()).collect(),
            action: "punct".into(),
            value: value.to_string(),
        }
    }
    fn a(phrases: &[&str], action: &str) -> VoiceCommandSpec {
        VoiceCommandSpec {
            phrases: phrases.iter().map(|s| s.to_string()).collect(),
            action: action.into(),
            value: String::new(),
        }
    }

    vec![
        p(&["запятая"], ","),
        p(&["точка"], "."),
        p(&["вопросительный знак"], "?"),
        p(&["восклицательный знак"], "!"),
        p(&["двоеточие"], ":"),
        p(&["точка с запятой"], ";"),
        p(&["тире", "длинное тире"], "—"),
        p(&["дефис"], "-"),
        p(&["открывающая кавычка"], "«"),
        p(&["закрывающая кавычка"], "»"),
        a(&["кавычка"], "smart_quote"),
        a(&["новая строка", "перенос строки"], "newline"),
        a(&["новый абзац"], "new_paragraph"),
        a(&["с большой буквы", "большая буква", "заглавная"], "capitalize_next"),
        a(&["с маленькой буквы", "маленькая буква", "строчная"], "lowercase_next"),
        a(&["удалить", "удалить слово", "стереть"], "delete_last_word"),
    ]
}

// ---------------------------------------------------------------------------
// Тесты
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn processor() -> TextProcessor {
        TextProcessor::from_settings(&TextProcessing::default())
    }

    fn p(text: &str) -> String {
        processor().process(text)
    }

    #[test]
    fn basic_punctuation() {
        assert_eq!(p("привет запятая мир точка"), "Привет, мир.");
    }

    #[test]
    fn question_exclamation() {
        assert_eq!(p("как дела вопросительный знак"), "Как дела?");
        assert_eq!(p("супер восклицательный знак"), "Супер!");
    }

    #[test]
    fn smart_quote_alternates() {
        assert_eq!(p("кавычка привет мир кавычка точка"), "«Привет мир».");
        assert_eq!(
            p("кавычка слово кавычка запятая сказал он"),
            "«Слово», сказал он"
        );
    }

    #[test]
    fn explicit_quotes() {
        assert_eq!(
            p("открывающая кавычка привет закрывающая кавычка точка"),
            "«Привет»."
        );
    }

    #[test]
    fn capitalize_next_word() {
        assert_eq!(p("пишем с большой буквы москва и всё"), "Пишем Москва и всё");
    }

    #[test]
    fn lowercase_next_word() {
        assert_eq!(p("с большой буквы москва с маленькой буквы город"), "Москва город");
    }

    #[test]
    fn delete_last_word() {
        assert_eq!(p("привет мир удалить точка"), "Привет.");
    }

    #[test]
    fn delete_last_word_after_newline() {
        // Regression: pop_last_word used rfind(' ') which missed '\n',
        // clearing the entire text when the last word was after a newline.
        // Also: collapse_spaces used trim() which stripped trailing newlines.
        assert_eq!(
            p("привет новый абзац мир удалить"),
            "Привет\n\n"
        );
        assert_eq!(
            p("первый новый абзац второй удалить"),
            "Первый\n\n"
        );
    }

    #[test]
    fn new_line_and_paragraph() {
        assert_eq!(
            p("первый пункт новая строка второй пункт новый абзац третий"),
            "Первый пункт\nВторой пункт\n\nТретий"
        );
    }

    #[test]
    fn dash_and_hyphen() {
        assert_eq!(p("привет тире мир"), "Привет — мир");
        // Капитализация в начале предложения всё равно применяется
        assert_eq!(p("по дефис моему точка"), "По-моему.");
    }

    #[test]
    fn numbers_nominative() {
        assert_eq!(p("восемьсот двадцать шесть"), "826");
        // Цифры по одной склеиваются в одно число
        assert_eq!(p("три пять семь"), "357");
        assert_eq!(p("ноль восемь девять один два пять"), "089125");
        assert_eq!(p("тысяча"), "1000");
        assert_eq!(p("двести пятьдесят"), "250");
        // Составные группы остаются раздельными: «двадцать три» + «пять»
        assert_eq!(p("двадцать три пять"), "23 5");
        // Одиночная цифра — просто цифра
        assert_eq!(p("повтори три"), "Повтори 3");
    }

    #[test]
    fn plus_minus_symbols() {
        // «плюс» перед цифрами — символ + (телефон)
        assert_eq!(
            p("плюс семь девять два три четыре четыре пять пять семь семь три"),
            "+79234455773"
        );
        assert_eq!(p("набери плюс семь девять ноль один два"), "Набери +79012");
        // «минус» между числами — символ -
        assert_eq!(p("пять минус три равно два"), "5-3 равно 2");
        assert_eq!(p("десять минус четыре"), "10-4");
        // цифры от ASR тоже работают
        assert_eq!(p("7 минус 3"), "7-3");
        // «плюс» не перед числом — обычное слово
        assert_eq!(p("это не плюс к тому"), "Это не плюс к тому");
    }

    #[test]
    fn numbers_hyphenated_by_asr() {
        // ASR склеивает соседние числа дефисами — длинный номер должен
        // собраться целиком (реальный кейс пользователя)
        assert_eq!(
            p("в номере семь девять два-три четыре четыре-пять пять пять семь семь три"),
            "В номере 792344555773"
        );
        // Точная последовательность из кейса пользователя: 79234455773
        assert_eq!(
            p("семь девять два-три четыре четыре-пять пять семь семь три"),
            "79234455773"
        );
        // Одиночный дефисный токен вне прогона — диапазон
        assert_eq!(p("займёт два-три дня"), "Займёт 2-3 дня");
        assert_eq!(p("повторить три-четыре раза"), "Повторить 3-4 раза");
        // Дефисный токен с порядковым + месяц — дата
        assert_eq!(p("двадцать-третье мая"), "23 мая");
        // Дефисные не-числовые токены не трогаются
        assert_eq!(p("какой-то день и из-за дождя"), "Какой-то день и из-за дождя");
    }

    #[test]
    fn numbers_oblique_cases_untouched() {
        // Косвенные падежи не конвертируются
        assert_eq!(p("трёх дней"), "Трёх дней");
        assert_eq!(p("тремя способами"), "Тремя способами");
        assert_eq!(p("пяти минут"), "Пяти минут");
    }

    #[test]
    fn dates_ordinal_month() {
        assert_eq!(p("пятое марта"), "5 марта");
        assert_eq!(p("двадцать третье мая"), "23 мая");
        assert_eq!(p("тридцать первое декабря"), "31 декабря");
    }

    #[test]
    fn dates_cardinal_month() {
        assert_eq!(p("пять марта"), "5 марта");
        assert_eq!(p("три июня"), "3 июня");
    }

    #[test]
    fn ordinal_without_month_untouched() {
        // Порядковое без месяца — не дата
        assert_eq!(p("первое что я скажу"), "Первое что я скажу");
    }

    #[test]
    fn hesitations_removed() {
        assert_eq!(p("ээ привет мм мир"), "Привет мир");
    }

    #[test]
    fn full_mixed_example() {
        assert_eq!(
            p("встреча пятое марта в триста запятая не забудь новый абзац повестка двоеточие отчёт"),
            "Встреча 5 марта в 300, не забудь\n\nПовестка: отчёт"
        );
    }

    #[test]
    fn custom_commands_from_settings() {
        let tp = TextProcessing {
            enabled: true,
            convert_numbers: false,
            convert_dates: false,
            remove_hesitations: false,
            capitalize_sentences: false,
            commands: vec![VoiceCommandSpec {
                phrases: vec!["стрелка".into()],
                action: "punct".into(),
                value: "→".into(),
            }],
            ..TextProcessing::default()
        };
        let proc = TextProcessor::from_settings(&tp);
        assert_eq!(proc.process("вверх стрелка вниз"), "вверх → вниз");
    }

    #[test]
    fn large_number_grouping() {
        assert_eq!(p("миллион"), "1 000 000");
    }

    #[test]
    fn abbreviations_basic() {
        assert_eq!(p("подключись к вай фай"), "Подключись к WiFi");
        assert_eq!(p("сервер на випиэс"), "Сервер на VPS");
        assert_eq!(p("настрой впн"), "Настрой VPN");
        assert_eq!(p("запусти докер точка"), "Запусти Docker.");
    }

    #[test]
    fn abbreviations_declensions() {
        // Падежи многословных фраз — префиксный матч последнего слова
        assert_eq!(p("нет вай файа"), "Нет WiFi");
        // Однословные — формы из словаря
        assert_eq!(p("нет вайфая"), "Нет WiFi");
        // «вай-фай» через дефис внутри токена
        assert_eq!(p("настройка вай-фай ок"), "Настройка WiFi ок");
    }

    #[test]
    fn abbreviations_multi_word_letters() {
        assert_eq!(p("инфраструктура как код и ви пи эс"), "Инфраструктура как код и VPS");
        assert_eq!(p("смотри документ в пдф"), "Смотри документ в PDF");
    }

    #[test]
    fn abbreviations_no_false_positives() {
        // Однословные матчатся только целиком: «иисус» не должен стать «AI»
        // (и словарь это не содержит), префиксный матч для ≥2 слов не ест чужие слова
        assert_eq!(p("иисус"), "Иисус");
        assert_eq!(p("капитан"), "Капитан");
    }

    #[test]
    fn abbreviations_extended_dict() {
        // Новые записи расширенного словаря
        assert_eq!(p("подключись по ю эс би"), "Подключись по USB");
        assert_eq!(p("открой эйч ти эм эл страницу"), "Открой HTML страницу");
        assert_eq!(p("напиши мне на имейл"), "Напиши мне на email");
        assert_eq!(p("отправь смс"), "Отправь SMS");
        assert_eq!(p("координаты через джипиэс"), "Координаты через GPS");
        assert_eq!(p("обсудим с кью эй"), "Обсудим с QA");
        assert_eq!(p("взять айфон и айпад"), "Взять iPhone и iPad");
        assert_eq!(p("эл эл эм модель"), "LLM модель");
        assert_eq!(p("спроси у гпт"), "Спроси у GPT");
    }

    #[test]
    fn abbreviations_merged_tokens_and_soft_sign() {
        // ASR непредсказуемо режет фонетическую цепочку и пишет ь:
        // «эйч ти эмэль» (3 токена, слитно «эмэль») — всё равно HTML
        assert_eq!(p("открой эйч ти эмэль страницу"), "Открой HTML страницу");
        assert_eq!(p("открой эйчтиэмэль страницу"), "Открой HTML страницу");
        assert_eq!(p("открой аштиэмэл страницу"), "Открой HTML страницу");
        // Слитные формы других аббревиатур
        assert_eq!(p("сервер на випиэс"), "Сервер на VPS");
        assert_eq!(p("сервер на ви пиэс"), "Сервер на VPS");
    }

    #[test]
    fn abbreviations_https_mispronunciations() {
        // Неудачные попытки произнести HTTPS — должны дать HTTPS
        assert_eq!(p("сайт на эйч ти ти пи эс"), "Сайт на HTTPS");
        assert_eq!(p("сайт на эйчтитипиэс"), "Сайт на HTTPS");
        assert_eq!(p("сайт на эйч дис ти пи эс"), "Сайт на HTTPS");
        assert_eq!(p("сайт на эйч дис эйч ди ти пи эс"), "Сайт на HTTPS");
        assert_eq!(p("сайт на титипис"), "Сайт на HTTPS");
        assert_eq!(p("сайт на эйч титипис"), "Сайт на HTTPS");
        assert_eq!(p("открой эйч тэ тэ пэ"), "Открой HTTP");
    }

    #[test]
    fn abbreviations_custom_replaces_default() {
        let tp = TextProcessing {
            abbreviations: vec![AbbrevSpec {
                phrases: vec!["локал хост".into()],
                replacement: "localhost".into(),
            }],
            ..TextProcessing::default()
        };
        let proc = TextProcessor::from_settings(&tp);
        assert_eq!(proc.process("открой локал хост"), "Открой localhost");
        // Дефолт отключён — «вай фай» больше не заменяется
        assert_eq!(proc.process("проверь вай фай"), "Проверь вай фай");
    }

    // ── Фиксы 2026-09-09 ────────────────────────────────────────────────

    #[test]
    fn delete_only_at_end_not_mid_sentence() {
        // «удалить» в середине предложения — НЕ команда, а обычное слово
        assert_eq!(p("я хочу удалить файл"), "Я хочу удалить файл");
        assert_eq!(
            p("нужно удалить старые логи"),
            "Нужно удалить старые логи"
        );
        // «удалить» в конце — команда
        assert_eq!(p("привет мир удалить"), "Привет");
        // «удалить» перед другой командой — тоже срабатывает
        assert_eq!(p("привет мир удалить точка"), "Привет.");
    }

    #[test]
    fn semicolon_with_punct_on_token() {
        // ASR может добавить пунктуацию к токену: «точка,» вместо «точка»
        // Команда «точка с запятой» должна матчиться несмотря на это
        assert_eq!(p("первый точка с запятой второй"), "Первый; второй");
        // Также проверяем что обычная «точка» работает с пунктуацией
        assert_eq!(p("привет мир точка"), "Привет мир.");
    }

    #[test]
    fn dash_between_numbers_not_break_run() {
        // «дефис» или «тире» между числами → «-», не разрывает прогон
        assert_eq!(
            p("плюс семь девять два три четыре четыре дефис пять пять пять"),
            "+792344-555"
        );
        // «тире» между числами тоже
        assert_eq!(p("пять тире три равно два"), "5-3 равно 2");
        // «минус» между числами (уже работало)
        assert_eq!(p("пять минус три"), "5-3");
    }
}
