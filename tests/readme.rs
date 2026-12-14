//! Checks the README, the only written help that a user of Sundog gets. It
//! keeps its parts in the order a reader needs them, tells of every feature
//! in the part where a reader looks for it, gives place examples that the
//! applet accepts, teaches the settings through the settings page, shows
//! its two pictures, and keeps the commands and the credits that the data
//! licences ask for. Its prose stays within a few limits that a test can
//! measure: short sentences and paragraphs, no em dash, and none of the
//! filler words that make a text read as padding. The README and the change
//! log also write the applet's name as a person reads it, Sundog, outside
//! code and paths.

use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(path: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(path))
        .unwrap_or_else(|_| panic!("cannot read {path}"))
}

fn readme() -> String {
    read("README.md")
}

/// The text of the part whose heading line is `## <title>`, up to the next
/// heading of the same level.
fn part(readme: &str, title: &str) -> String {
    let heading = format!("## {title}");
    let start = readme
        .lines()
        .position(|line| line.trim_end() == heading)
        .unwrap_or_else(|| panic!("the README has no part \"{title}\""));
    readme
        .lines()
        .skip(start + 1)
        .take_while(|line| !line.starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text with every run of spaces and line breaks made one space, so
/// that a phrase matches however its paragraph is wrapped.
fn flowed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The second-level headings, outside fenced code blocks.
fn headings(text: &str) -> Vec<String> {
    let mut fenced = false;
    let mut found = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced && let Some(title) = line.strip_prefix("## ") {
            found.push(title.trim_end().to_string());
        }
    }
    found
}

/// The first link `[text](address)` of `text`, as the byte range of the
/// whole link, its text and its address. A bracket that opens no link is
/// skipped.
fn next_link(text: &str) -> Option<(usize, usize, &str, &str)> {
    let mut from = 0;
    while let Some(offset) = text[from..].find('[') {
        let open = from + offset;
        let after = &text[open + 1..];
        if let Some(close) = after.find(']') {
            let label = &after[..close];
            let tail = &after[close + 1..];
            if !label.contains('[')
                && tail.starts_with('(')
                && let Some(end) = tail.find(')')
            {
                let stop = open + 1 + close + 1 + end + 1;
                return Some((open, stop, label, &tail[1..end]));
            }
        }
        from = open + 1;
    }
    None
}

/// Every link of `text`, with whether it is an image (`![alt](file)`), its
/// text and its address.
fn links(text: &str) -> Vec<(bool, String, String)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some((start, stop, label, target)) = next_link(rest) {
        let image = rest[..start].ends_with('!');
        found.push((image, label.to_string(), target.to_string()));
        rest = &rest[stop..];
    }
    found
}

/// The text with every link replaced by its own text, as a reader sees it.
fn without_links(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((start, stop, label, _)) = next_link(rest) {
        out.push_str(&rest[..start]);
        out.push_str(label);
        rest = &rest[stop..];
    }
    out.push_str(rest);
    out
}

/// The text with every image `![alt](file)` taken out. The alt text
/// describes a picture, so a feature named only there is not told in the
/// prose that a reader follows.
fn without_images(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((start, stop, label, target)) = next_link(rest) {
        if rest[..start].ends_with('!') {
            out.push_str(&rest[..start - 1]);
        } else {
            out.push_str(&rest[..start]);
            out.push_str(&format!("[{label}]({target})"));
        }
        rest = &rest[stop..];
    }
    out.push_str(rest);
    out
}

/// The texts between backticks.
fn code_spans(text: &str) -> Vec<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

fn is_list_item(line: &str) -> bool {
    let numbered = line.split_once(". ").is_some_and(|(number, _)| {
        !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
    });
    line.starts_with("- ") || line.starts_with("* ") || numbered
}

/// The paragraphs of the prose of `text`, each with its lines joined by one
/// space. Prose is every line outside fenced and indented code blocks,
/// tables, headings, image lines and HTML comments. An empty line or a line
/// left out ends a paragraph, and every list item starts one of its own.
fn paragraphs(text: &str) -> Vec<String> {
    fn end(current: &mut Vec<String>, found: &mut Vec<String>) {
        if !current.is_empty() {
            found.push(current.join(" "));
            current.clear();
        }
    }
    let mut found = Vec::new();
    let mut current = Vec::new();
    let mut fenced = false;
    let mut comment = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if comment {
            comment = !line.contains("-->");
            continue;
        }
        if trimmed.starts_with("```") {
            fenced = !fenced;
            end(&mut current, &mut found);
            continue;
        }
        if trimmed.starts_with("<!--") {
            comment = !line.contains("-->");
            end(&mut current, &mut found);
            continue;
        }
        let left_out = fenced
            || line.starts_with("    ")
            || line.starts_with('\t')
            || trimmed.starts_with('|')
            || trimmed.starts_with('#')
            || trimmed.starts_with("![");
        if left_out || trimmed.is_empty() {
            end(&mut current, &mut found);
            continue;
        }
        if is_list_item(trimmed) {
            end(&mut current, &mut found);
        }
        current.push(trimmed.to_string());
    }
    end(&mut current, &mut found);
    found
}

/// One word of a paragraph: the word as written, and its characters outside
/// code spans. A code span is one word, and its characters neither end a
/// sentence nor count as a listed word.
struct Word {
    written: String,
    prose: String,
}

/// The words of a paragraph, with every link counted as its text.
fn words(paragraph: &str) -> Vec<Word> {
    let mut found = Vec::new();
    let mut written = String::new();
    let mut prose = String::new();
    let mut in_code = false;
    for c in without_links(paragraph).chars() {
        if c == '`' {
            in_code = !in_code;
        } else if c.is_whitespace() && !in_code {
            if !written.is_empty() {
                found.push(Word {
                    written: std::mem::take(&mut written),
                    prose: std::mem::take(&mut prose),
                });
            }
            continue;
        } else if !in_code {
            prose.push(c);
        }
        written.push(c);
    }
    if !written.is_empty() {
        found.push(Word { written, prose });
    }
    found
}

/// The marks that may follow the end of a sentence before the space.
const CLOSERS: &[char] = &[')', ']', '"', '\'', '”', '’'];

/// Whether a sentence ends after this word: its prose ends with a full
/// stop, an exclamation mark or a question mark, perhaps followed by
/// closing brackets or quotes. Initials such as `U.S.` end no sentence.
fn ends_sentence(word: &Word) -> bool {
    let core = word.prose.trim_end_matches(CLOSERS);
    if !core.ends_with(['.', '!', '?']) {
        return false;
    }
    let initials = core.trim_start_matches(['(', '[', '"', '“', '‘']);
    let only_initials = initials
        .split_inclusive('.')
        .all(|piece| piece.chars().count() == 2 && piece.starts_with(char::is_alphabetic));
    !only_initials
}

/// The sentences of a paragraph, each as its words. The text after the last
/// end of a sentence is a sentence too, such as the line before a list.
fn sentences(paragraph: &str) -> Vec<Vec<Word>> {
    let mut found = Vec::new();
    let mut current = Vec::new();
    for word in words(paragraph) {
        let ends = ends_sentence(&word);
        current.push(word);
        if ends {
            found.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        found.push(current);
    }
    found
}

/// Words and phrases that pad a text, promise or hedge, refused as whole
/// words in any letter case.
const LISTED: &[&str] = &[
    "simply",
    "just",
    "easily",
    "seamless",
    "seamlessly",
    "powerful",
    "robust",
    "intuitive",
    "effortless",
    "effortlessly",
    "beautiful",
    "stunning",
    "leverage",
    "utilize",
    "various",
    "very",
    "really",
    "basically",
    "actually",
    "comprehensive",
    "cutting-edge",
    "state-of-the-art",
    "world-class",
    "delightful",
    "etc.",
    "e.g.",
    "i.e.",
    "please note",
    "note that",
    "in order to",
    "either way",
    "as well as",
];

fn has_whole_word(text: &str, term: &str) -> bool {
    text.match_indices(term).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + term.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// The listed words that a paragraph holds outside its code spans.
fn listed_words(paragraph: &str) -> Vec<&'static str> {
    let prose = without_links(paragraph)
        .split('`')
        .step_by(2)
        .collect::<Vec<_>>()
        .join(" | ");
    let prose = flowed(&prose.to_lowercase());
    LISTED
        .iter()
        .copied()
        .filter(|term| has_whole_word(&prose, term))
        .collect()
}

fn plain(word: &Word) -> String {
    word.prose
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

// The README reads as plain prose: no sentence over 30 words, no paragraph
// over 5 sentences, no em dash, none of the listed filler words outside
// code, and no sentence that says "each" twice. A long sentence or a
// padded one is what made the README hard to read before, and each of
// these limits is one that a reader would notice.
#[test]
fn readme_prose_keeps_to_the_style_limits() {
    let readme = readme();
    assert!(!readme.contains('\u{2014}'), "the README holds an em dash");
    let mut problems = Vec::new();
    for paragraph in paragraphs(&readme) {
        let sentences = sentences(&paragraph);
        if sentences.len() > 5 {
            problems.push(format!("{} sentences: {paragraph}", sentences.len()));
        }
        for sentence in &sentences {
            let text: Vec<&str> = sentence.iter().map(|w| w.written.as_str()).collect();
            if sentence.len() > 30 {
                problems.push(format!("{} words: {}", sentence.len(), text.join(" ")));
            }
            if sentence.iter().filter(|w| plain(w) == "each").count() > 1 {
                problems.push(format!("\"each\" twice: {}", text.join(" ")));
            }
        }
        for term in listed_words(&paragraph) {
            problems.push(format!("\"{term}\" in: {paragraph}"));
        }
    }
    assert!(
        problems.is_empty(),
        "the README's prose breaks the style limits:\n{}",
        problems.join("\n")
    );
}

// The splitter that the style limits rely on, on a text of its own: a line
// end counts as a space, a full stop followed by a bracket ends a
// sentence, initials end none, a link counts as its text, a code span is
// one word, and the text after the last full stop is one more sentence. A
// listed word inside a code span is a text of the applet, not filler; the
// same word outside one is found.
#[test]
fn the_sentence_splitter_counts_as_the_style_limits_mean() {
    let text = "Sundog is\nfree.) It runs in the U.S. on \
                [the COSMIC panel](https://example.org/a.b).\n\
                Type `Updated just now` here";
    let found = paragraphs(text);
    assert_eq!(found.len(), 1);
    let counts: Vec<usize> = sentences(&found[0]).iter().map(Vec::len).collect();
    assert_eq!(counts, [3, 9, 3]);
    assert!(listed_words(&found[0]).is_empty());
    assert_eq!(listed_words("It just works."), ["just"]);
    assert_eq!(
        paragraphs("- One.\n- Two.\n\n| a |\nThree.\n```\nFour.\n```").len(),
        3
    );
}

/// The parts of the README in their order: first for a person who uses the
/// applet, then for a person who builds it.
const PARTS: [&str; 15] = [
    "Install",
    "Add Sundog to the panel",
    "The panel icon",
    "The popup",
    "Alerts",
    "Weather sources",
    "Settings",
    "Offline and old data",
    "About Sundog",
    "Theme and font",
    "Languages",
    "Build",
    "Testing",
    "Credits",
    "Licence",
];

// The README starts with the heading Sundog, and its second-level headings
// are the parts in their order, with no other: a reader who scans for
// Install or Settings finds them where they expect, and the build comes
// after everything a user needs.
#[test]
fn readme_has_its_parts_in_order_for_a_user_and_then_a_builder() {
    let readme = readme();
    assert!(
        readme.starts_with("# Sundog\n"),
        "the README does not start with its name"
    );
    assert_eq!(headings(&readme), PARTS);
}

/// The feature groups that the opening sums up, each by a word that the
/// summary of the group uses.
const FEATURE_GROUPS: &[(&str, &str)] = &[
    ("the panel icon", "tooltip"),
    ("the popup", "24 hours"),
    ("the alerts", "alert"),
    ("the sources", "Open-Meteo"),
    ("the sources", "National Weather Service"),
    ("the settings", "settings"),
    ("the use offline", "offline"),
    ("the About page", "About"),
    ("the theme and font", "font"),
    ("the languages", "languages"),
];

// The opening, before the first part, shows the app icon from its file in
// the tree with alt text, sums up every feature group, and says that
// neither weather service made or endorses Sundog.
#[test]
fn readme_opening_shows_the_icon_every_feature_group_and_the_notice() {
    let readme = readme();
    let opening = readme
        .lines()
        .take_while(|line| !line.starts_with("## "))
        .collect::<Vec<_>>()
        .join("\n");
    let icon = "data/icons/hicolor/scalable/apps/io.github.elalonde.sundog.svg";
    assert!(
        links(&opening)
            .iter()
            .any(|(image, alt, target)| *image && target == icon && !alt.trim().is_empty()),
        "the opening does not show the app icon with alt text"
    );
    assert!(
        Path::new(ROOT).join(icon).is_file(),
        "the app icon that the README shows is not in the tree"
    );
    let lower = flowed(&opening).to_lowercase();
    for (group, word) in FEATURE_GROUPS {
        assert!(
            lower.contains(&word.to_lowercase()),
            "the opening does not sum up {group} (\"{word}\")"
        );
    }
    let notice = paragraphs(&opening)
        .into_iter()
        .find(|paragraph| paragraph.to_lowercase().contains("endorse"))
        .expect("the opening has no notice that the services do not endorse Sundog");
    for name in ["National Weather Service", "Open-Meteo"] {
        assert!(notice.contains(name), "the notice does not name {name}");
    }
}

/// Every feature a user meets: the part of the README that tells of it, the
/// feature, and the texts that the part names for it. A text is one that
/// the applet shows, a command or file name, a key on the keyboard, or one
/// plain noun for a feature that shows no text of its own.
const FEATURES: &[(&str, &str, &[&str])] = &[
    (
        "The panel icon",
        "the icon by the time of day, with the moon",
        &["sunrise", "moon"],
    ),
    (
        "The panel icon",
        "the tooltip with the age of the data",
        &["Updated"],
    ),
    (
        "The panel icon",
        "the panel with no place",
        &["No place set"],
    ),
    ("The panel icon", "a click that opens the popup", &["click"]),
    (
        "The popup",
        "the buttons of the settings and About pages",
        &["About Sundog"],
    ),
    (
        "The popup",
        "the tiles of the current conditions",
        &["Feels like", "Humidity"],
    ),
    (
        "The popup",
        "the card of the next hours",
        &["Next 24 hours"],
    ),
    (
        "The popup",
        "the text of an hour and how it closes",
        &["dew point", "Escape"],
    ),
    ("The popup", "the tooltip of an hour", &["tooltip"]),
    ("The popup", "the days ahead", &["5 days"]),
    ("The popup", "a click on a day", &["day"]),
    (
        "The popup",
        "the way back to the next hours",
        &["Back to now"],
    ),
    (
        "Alerts",
        "the alert cards and the line of the others",
        &["Severity", "more alerts"],
    ),
    ("Alerts", "the mark on the panel icon", &["!"]),
    (
        "Alerts",
        "the setting of the mark and its default",
        &["Alert mark on the panel", "Blink every 2 s"],
    ),
    (
        "Alerts",
        "a place whose source has no alerts",
        &["not supported"],
    ),
    (
        "Alerts",
        "US alerts for a place on another source",
        &["Show US NWS alerts with other weather sources"],
    ),
    (
        "Weather sources",
        "the two sources",
        &["US National Weather Service", "Open-Meteo"],
    ),
    ("Weather sources", "the source of a place", &["Default"]),
    (
        "Weather sources",
        "the source of a new place",
        &["New places use"],
    ),
    ("Settings", "the page and the way back", &["Back"]),
    ("Settings", "the saved places", &["My places"]),
    (
        "Settings",
        "the search for a place",
        &["Add a place", "Search"],
    ),
    (
        "Settings",
        "a place added by coordinates",
        &["Latitude, longitude", "Typed coordinates"],
    ),
    (
        "Settings",
        "the units and formats of the desktop",
        &["Units and formats", "System settings"],
    ),
    ("Settings", "the refresh interval", &["Refresh every"]),
    (
        "Settings",
        "the way back to the defaults",
        &["Restore Defaults"],
    ),
    (
        "Settings",
        "the folder of the settings",
        &["~/.config/cosmic/io.github.elalonde.sundog/v1/"],
    ),
    (
        "Offline and old data",
        "the saved data at start",
        &["saved"],
    ),
    (
        "Offline and old data",
        "an update that fails",
        &["Unable to reach the weather service"],
    ),
    (
        "Offline and old data",
        "data that is too old",
        &["Out of date"],
    ),
    (
        "Offline and old data",
        "the refresh after a suspend",
        &["suspend"],
    ),
    (
        "About Sundog",
        "the page and its data sources",
        &["Data sources"],
    ),
    (
        "About Sundog",
        "the details for a bug report",
        &["Copy details"],
    ),
    ("Theme and font", "the light and dark theme", &["dark"]),
    ("Theme and font", "the font of the desktop", &["font"]),
    ("Languages", "the seven languages", &["pt-BR"]),
    (
        "Languages",
        "the translations and how to add one",
        &["machine-assisted", "sundog.ftl"],
    ),
];

// Every feature is told in the prose of its own part, by the texts that a
// user sees or types, in any letter case and however the lines are
// wrapped. The alt text of a screenshot does not count. A feature that an
// edit moves to another part, or drops, fails with its name.
#[test]
fn readme_tells_of_every_feature_in_its_part() {
    let readme = readme();
    for (title, feature, texts) in FEATURES {
        let text = flowed(&without_images(&part(&readme, title))).to_lowercase();
        for words in *texts {
            assert!(
                text.contains(&words.to_lowercase()),
                "the part \"{title}\" does not tell of {feature} (\"{words}\")"
            );
        }
    }
}

/// The rows of the tables of `text`, each as its cells, without the line
/// under the header.
fn table_rows(text: &str) -> Vec<Vec<String>> {
    text.lines()
        .filter(|line| line.trim_start().starts_with('|'))
        .map(|line| {
            let cells: Vec<String> = line
                .trim()
                .split('|')
                .map(|c| c.trim().to_string())
                .collect();
            cells[1..cells.len() - 1].to_vec()
        })
        .filter(|cells| {
            !cells
                .iter()
                .all(|c| c.chars().all(|ch| ch == '-' || ch == ':'))
        })
        .collect()
}

fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' && at + 2 < bytes.len() {
            let byte = u8::from_str_radix(&text[at + 1..at + 3], 16).expect("a bad escape");
            out.push(byte);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).expect("an escape that is not UTF-8")
}

/// The searches of the recorded answers of the place search that found at
/// least one place: the text that was typed and the first result.
fn recorded_searches() -> Vec<(String, String)> {
    let live = Path::new(ROOT).join("tests/data/geo/live");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&live).expect("cannot list the recorded searches") {
        let path = entry.expect("cannot read the recorded searches").path();
        if path.extension().is_none_or(|e| e != "meta") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        let outcome = format!("tests/data/expected/geo/outcomes/{stem}.json");
        if !Path::new(ROOT).join(&outcome).is_file() {
            continue;
        }
        let meta = std::fs::read_to_string(&path).unwrap();
        let typed = meta
            .lines()
            .find_map(|line| line.strip_prefix("url: "))
            .and_then(|url| url.split_once('?'))
            .and_then(|(_, query)| query.split('&').find_map(|p| p.strip_prefix("name=")))
            .map(percent_decoded);
        let outcome: serde_json::Value = serde_json::from_str(&read(&outcome)).unwrap();
        if let (Some(typed), Some(first)) = (typed, outcome["results"][0]["label"].as_str()) {
            found.push((typed, first.to_string()));
        }
    }
    found
}

/// The coordinates that the settings page accepts in its table of cases:
/// the text typed and the title that My places then shows, the latitude and
/// the longitude with a comma and a space between them.
fn accepted_coordinates() -> Vec<(String, String)> {
    read("tests/data/expected/settings/coordinates.tsv")
        .lines()
        .skip(1)
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            (cells.get(1) == Some(&"ok")).then(|| {
                (
                    cells[0].trim_matches('"').to_string(),
                    cells[4].replacen(',', ", ", 1),
                )
            })
        })
        .collect()
}

// Every place example in the table of the settings part works as the README
// says: a search example is a search that a recorded answer holds, and its
// result is that answer's first place; a coordinates example is a text that
// the settings page accepts, and its result is the title that My places
// shows. The table has a search row, a row with signed numbers and a row
// with hemisphere letters, so that a reader sees every kind of input.
#[test]
fn readme_place_examples_are_ones_the_applet_accepts() {
    let settings = part(&readme(), "Settings");
    let searches = recorded_searches();
    let coordinates = accepted_coordinates();
    let (mut searched, mut signed, mut lettered) = (0, 0, 0);
    for row in table_rows(&settings) {
        let field = row[0].to_lowercase();
        if field != "search" && field != "coordinates" {
            continue;
        }
        let spans = code_spans(&row.join(" | "));
        let (typed, result) = (spans[0].clone(), spans[spans.len() - 1].clone());
        if field == "search" {
            assert!(
                searches.contains(&(typed.clone(), result.clone())),
                "no recorded search for \"{typed}\" gives \"{result}\" first"
            );
            searched += 1;
        } else {
            assert!(
                coordinates.contains(&(typed.clone(), result.clone())),
                "the settings page does not take \"{typed}\" as \"{result}\""
            );
            if typed.contains(['N', 'S', 'E', 'W']) {
                lettered += 1;
            } else {
                signed += 1;
            }
        }
    }
    assert!(searched > 0, "the settings part has no search example");
    assert!(
        signed > 0,
        "the settings part has no example with signed numbers"
    );
    assert!(
        lettered > 0,
        "the settings part has no example with hemisphere letters"
    );
}

// The settings part shows every choice of the three items of Units and
// formats as the page writes it, so that a reader knows what to pick.
#[test]
fn readme_settings_show_every_unit_and_format_choice() {
    let spans = code_spans(&part(&readme(), "Settings"));
    for choice in [
        "Units",
        "Clock",
        "Decimal mark",
        "System settings",
        "°F, mph, in",
        "°C, km/h, cm",
        "12-hour (6:10 PM)",
        "24-hour (18:10)",
        "0.6",
        "0,6",
    ] {
        assert!(
            spans.iter().any(|span| span == choice),
            "the settings part does not show the choice \"{choice}\""
        );
    }
}

/// The keys and fields of the settings files, which the README leaves to
/// the settings page.
const SETTING_KEYS: &[&str] = &[
    "latitude",
    "longitude",
    "place_name",
    "places",
    "unit",
    "clock",
    "decimal_mark",
    "refresh_minutes",
    "alert_mark",
    "new_place_source",
    "alerts_with_other_sources",
    "source",
    "area",
];

// The README sets every setting through the settings page: the settings
// part has no code block and names no key of the settings files, the README
// holds no shell example that writes them, and the folder of the files is
// named in one paragraph only.
#[test]
fn readme_teaches_the_settings_through_the_page_only() {
    let readme = readme();
    let settings = part(&readme, "Settings");
    assert!(
        !settings.contains("```"),
        "the settings part has a code block"
    );
    assert!(
        !settings
            .lines()
            .any(|line| line.starts_with("    ") || line.starts_with('\t')),
        "the settings part has an indented code block"
    );
    let keys: Vec<String> = code_spans(&settings)
        .into_iter()
        .filter(|span| SETTING_KEYS.contains(&span.as_str()))
        .collect();
    assert!(keys.is_empty(), "the settings part names the keys {keys:?}");
    for shell in ["Some(", "mkdir", "printf"] {
        assert!(!readme.contains(shell), "the README holds \"{shell}\"");
    }
    let folder = "~/.config/cosmic/io.github.elalonde.sundog/v1/";
    let naming = readme
        .split("\n\n")
        .filter(|block| flowed(block).contains(folder))
        .count();
    assert!(naming <= 1, "{naming} paragraphs name the settings folder");
}

// The settings part shows the picture of the settings page and the alerts
// part the picture of an alert, each with alt text that says what it shows
// to a reader who cannot see it, and each file is in the tree.
#[test]
fn readme_shows_its_two_pictures_with_alt_text() {
    let readme = readme();
    for (title, picture) in [
        ("Settings", "docs/screenshots/settings.png"),
        ("Alerts", "docs/screenshots/alerts.png"),
    ] {
        let shown = links(&part(&readme, title))
            .iter()
            .any(|(image, alt, target)| *image && target == picture && !alt.trim().is_empty());
        assert!(
            shown,
            "the part \"{title}\" does not show {picture} with alt text"
        );
        assert!(
            Path::new(ROOT).join(picture).is_file(),
            "{picture} is missing"
        );
    }
}

const COUNTS: &[&str] = &[
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
];

/// The places where `text` gives a number of runs: a number from two to
/// twenty, in digits or in words, with "time", "times", "run" or "runs"
/// within the next two words.
fn counted_runs(text: &str) -> Vec<String> {
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .collect();
    let mut found = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let number = COUNTS.contains(&word.as_str())
            || word.parse::<u32>().is_ok_and(|n| (2..=20).contains(&n));
        let runs = words[at + 1..]
            .iter()
            .take(2)
            .any(|next| matches!(next.as_str(), "time" | "times" | "run" | "runs"));
        if number && runs {
            found.push(words[at..(at + 3).min(words.len())].join(" "));
        }
    }
    found
}

// The testing part names every run of the headless check: the runs that
// open a page, one run for each translation with its locale, the runs with
// saved answers and those through Flatpak, and the targets that check the
// translations and make the pictures. It gives no count of runs, since
// every new translation adds one.
#[test]
fn readme_testing_names_every_run_and_no_count_of_them() {
    let testing = flowed(&part(&readme(), "Testing"));
    // The runs are named `lang-` and the language tag. The README names
    // them by the pattern `lang-<tag>`, which `make lang-fit` cannot stand
    // in for.
    for words in [
        "lang-<tag>",
        "LC_ALL",
        "SUNDOG_OPEN",
        "--from-disk",
        "flatpak run",
        "make lang-fit",
        "make check-de",
        "make screenshots",
    ] {
        assert!(
            testing.contains(words),
            "the testing part does not name \"{words}\""
        );
    }
    let counts = counted_runs(&testing);
    assert!(
        counts.is_empty(),
        "the testing part counts its runs: {counts:?}"
    );
    assert_eq!(
        counted_runs("It runs five times, then 3 more runs."),
        ["five times then", "3 more runs"]
    );
}

// The install, build and licence parts keep the commands and file names
// that a reader copies: a changed command would fail when pasted.
#[test]
fn readme_keeps_the_commands_and_names_to_install_build_and_license() {
    let readme = readme();
    let install = flowed(&part(&readme, "Install"));
    for words in [
        "flatpak install --user sundog-<version>.flatpak",
        "https://github.com/elalonde/sundog/releases",
        "flatpak install --user target/flatpak/sundog.flatpak",
        "flatpak uninstall --user io.github.elalonde.sundog",
    ] {
        assert!(
            install.contains(words),
            "the install part does not hold \"{words}\""
        );
    }
    let build = flowed(&part(&readme, "Build"));
    for words in [
        "make check",
        "CI=true make check",
        "make flatpak",
        "target/flatpak/sundog.flatpak",
        "make version-bump VERSION=X.Y.Z",
        "make package",
        "make package-check",
        "make source-archive",
        "sundog-<version>-source.tar.gz",
    ] {
        assert!(
            build.contains(words),
            "the build part does not hold \"{words}\""
        );
    }
    let licence = part(&readme, "Licence");
    for name in [
        "LICENSE",
        "THIRD-PARTY.md",
        "THIRD-PARTY-NOTICES",
        "SOURCE-OFFER",
    ] {
        assert!(
            licence.contains(name),
            "the licence part does not name {name}"
        );
    }
}

fn starts_a_word(text: &str, start: &str) -> bool {
    text.match_indices(start).any(|(at, _)| {
        !text[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
    })
}

// The credits give what the licence CC BY 4.0 and the terms of the data ask
// for: the Open-Meteo credit linked to its site, the licence linked to its
// text, the note that Sundog converts and rounds the values, where the
// models are listed, the non-commercial terms of the free API, and the
// sources of the US forecast and of the place search, each with its link.
#[test]
fn readme_credits_the_data_with_the_terms_and_links_of_its_licences() {
    let credits = flowed(&part(&readme(), "Credits"));
    let found = links(&credits);
    let linked = |text: Option<&str>, target: &str| {
        found.iter().any(|(image, label, to)| {
            !image && to == target && text.is_none_or(|t| label.eq_ignore_ascii_case(t))
        })
    };
    assert!(
        linked(
            Some("weather data by Open-Meteo.com"),
            "https://open-meteo.com/"
        ),
        "the credits do not link the Open-Meteo credit to its site"
    );
    assert!(
        linked(
            Some("CC BY 4.0"),
            "https://creativecommons.org/licenses/by/4.0/"
        ),
        "the credits do not link the licence CC BY 4.0"
    );
    // The forecast of Open-Meteo and the place names of GeoNames are both
    // under CC BY 4.0, so the paragraph that credits each one links the
    // licence. A check of the whole part would pass with one link left.
    let licence = "(https://creativecommons.org/licenses/by/4.0/)";
    for credit in [
        "[weather data by Open-Meteo.com]",
        "(https://www.geonames.org/)",
    ] {
        let paragraph = part(&readme(), "Credits")
            .split("\n\n")
            .map(flowed)
            .find(|paragraph| paragraph.contains(credit))
            .unwrap_or_else(|| panic!("the credits have no paragraph with {credit}"));
        assert!(
            paragraph.contains(&format!("[CC BY 4.0]{licence}")),
            "the credit {credit} does not link the licence CC BY 4.0"
        );
    }
    for target in [
        "https://open-meteo.com/en/licence",
        "https://www.weather.gov/",
        "https://www.geonames.org/",
    ] {
        assert!(linked(None, target), "the credits do not link {target}");
    }
    let lower = credits.to_lowercase();
    for word in [
        "geonames",
        "non-commercial",
        "national weather service",
        "convert",
        "round",
    ] {
        assert!(
            starts_a_word(&lower, word),
            "the credits do not say \"{word}\""
        );
    }
}

/// The places in `text` where the word sundog is written in lower case as
/// a name that a person reads, each as `file:line: line`. The lower case
/// is the identifier of the binary, the app ID and the files, so it is
/// left alone in a fenced or indented code block, in a code span, and in
/// a word that is an address or a file path, which holds a slash, a dot,
/// a colon, a tilde or an at sign once its outer punctuation is trimmed.
fn lower_case_names(file: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut fenced = false;
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || line.starts_with("    ") || line.starts_with('\t') {
            continue;
        }
        // The text between backticks is code; a link's text and its
        // address are split so that the address cannot hide the text.
        let prose = line
            .split('`')
            .step_by(2)
            .collect::<Vec<_>>()
            .join(" ")
            .replace("](", "] (");
        let named = prose.split_whitespace().any(|token| {
            let word = token.trim_matches(|c: char| !c.is_alphanumeric());
            !word.contains(['/', '.', ':', '~', '@'])
                && word
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|part| part == "sundog")
        });
        if named {
            found.push(format!("{file}:{}: {line}", index + 1));
        }
    }
    found
}

// The search for the lower-case name finds it in a heading, a sentence, a
// possessive and a link's text, and leaves it in code, an address and file
// paths, so the check of the README and the change log can fail at all and
// does not flag identifiers.
#[test]
fn the_name_check_finds_lower_case_names_and_leaves_identifiers() {
    let text = "# sundog\n\
                Settings and About sundog.\n\
                The icons are sundog's own.\n\
                See [sundog](https://github.com/elalonde/sundog).\n\
                Run `cosmic-applet-sundog` or open ~/.config/cosmic/io.github.elalonde.sundog/v1/.\n\
                The bundle sundog-0.2.0.flatpak and https://github.com/elalonde/sundog.\n\
                \n\
                \x20   flatpak uninstall --user io.github.elalonde.sundog\n\
                ```\n\
                sundog\n\
                ```\n\
                The name Sundog, as COSMIC Settings lists it.\n";
    let found: Vec<usize> = lower_case_names("t", text)
        .iter()
        .map(|place| place.split(':').nth(1).unwrap().parse().unwrap())
        .collect();
    assert_eq!(found, [1, 2, 3, 4]);
}

// The README and the change log write the applet's name as Sundog wherever
// it is a word of a sentence or a heading, as COSMIC Settings lists it; the
// lower case stays only where it is an identifier: in code, an address or
// a file path. The README's first line is the heading of that name.
#[test]
fn readme_and_change_log_write_the_name_with_a_capital_s() {
    let readme = readme();
    assert_eq!(readme.lines().next(), Some("# Sundog"));
    let changes = read("CHANGELOG.md");
    let mut found = lower_case_names("README.md", &readme);
    found.extend(lower_case_names("CHANGELOG.md", &changes));
    assert!(
        found.is_empty(),
        "the name is written in lower case:\n{}",
        found.join("\n")
    );
}
