//! Times in Turkish ("yarın saat 3'te toplantı"), put into the English words
//! `words.rs` reads. Only while PixelPerch+ speaks Turkish: "on", "at" and
//! "15.30" mean other things in other languages.

use super::dates::Day;
use super::glued::{Clock, Found, GLUE, MOST_DAYS, Part, on_the_day, say};
use super::words::{DAY_MIN, next_date};

const WEEKDAYS: [&str; 7] = ["pazartesi", "sali", "carsamba", "persembe", "cuma", "cumartesi", "pazar"];
const MONTHS: [&str; 12] = ["ocak", "subat", "mart", "nisan", "mayis", "haziran", "temmuz", "agustos", "eylul", "ekim", "kasim", "aralik"];
const ONES: [&str; 10] = ["bir", "iki", "uc", "dort", "bes", "alti", "yedi", "sekiz", "dokuz", "dord"];
const TENS: [&str; 5] = ["on", "yirmi", "otuz", "kirk", "elli"];
/// Endings: "at", "to" and "from" a time. The first four say it is one.
const ENDINGS: [&str; 21] = ["te", "ta", "de", "da", "e", "a", "ye", "ya", "i", "u", "yi", "yu", "ten", "tan", "den", "dan", "teki", "daki", "deki", "ki", "ku"];
const AT: [&str; 4] = ["te", "ta", "de", "da"];
/// "sabahın 5'inde": at that hour of the morning.
const OF_PART: [&str; 10] = ["inde", "unde", "inda", "unda", "sinde", "sinda", "si", "ine", "une", "sine"];
/// Parts of the day, and the hour meant by the word alone.
const PARTS: [(&[&str], (Part, i64)); 17] = [
    (&["gece", "yarisi"], (Part::Evening, 24)),
    (&["gece", "yarisinda"], (Part::Evening, 24)),
    (&["ogleden", "sonra"], (Part::Afternoon, 15)),
    (&["ogleden", "once"], (Part::Morning, 9)),
    (&["sabaha", "karsi"], (Part::Morning, 5)),
    (&["aksam", "ustu"], (Part::Evening, 18)),
    (&["aksam", "uzeri"], (Part::Evening, 18)),
    (&["aksamustu"], (Part::Evening, 18)),
    (&["aksamuzeri"], (Part::Evening, 18)),
    (&["sabah"], (Part::Morning, 9)),
    (&["sabahleyin"], (Part::Morning, 9)),
    (&["oglen"], (Part::Noon, 12)),
    (&["ogle"], (Part::Noon, 12)),
    (&["ogleyin"], (Part::Noon, 12)),
    (&["aksam"], (Part::Evening, 20)),
    (&["aksamleyin"], (Part::Evening, 20)),
    (&["gece"], (Part::Evening, 22)),
];
/// "akşam yemeği", "sabah namazı": the part of the day belongs to the thing.
const THINGS: [&str; 8] = ["yeme", "kahvalti", "namaz", "ezan", "haber", "sporu", "uyku", "vardiya"];
/// The same for days: "cuma namazı", "salı pazarı".
const DAY_THINGS: [&str; 4] = ["namaz", "mesaj", "pazari", "hutbe"];
/// Cuma is a name too.
const PEOPLE: [&str; 6] = ["bey", "hanim", "abi", "usta", "hoca", "amca"];
/// What a number can count: no time stands before these.
const COUNTED: [&str; 34] = [
    "kisi", "tane", "adet", "kilo", "kg", "gram", "gr", "litre", "lt", "l", "tl", "lira", "₺", "$", "€", "euro", "dolar", "usd", "eur", "gun", "hafta", "ay",
    "yil", "yas", "saat", "dakika", "dk", "sayfa", "bardak", "paket", "km", "metre", "m", "%",
];
/// "3 gibi" is "around 3".
const AROUND: [&str; 3] = ["gibi", "civari", "civarinda"];
/// Words after a time that belong to it.
const AFTER: [&str; 6] = ["gibi", "civari", "civarinda", "kadar", "itibaren", "once"];

/// A letter as Turkish keyboards and others without its signs write it.
fn plain(c: char) -> char {
    match c {
        'ı' | 'I' | 'İ' => 'i',
        'ş' | 'Ş' => 's',
        'ç' | 'Ç' => 'c',
        'ğ' | 'Ğ' => 'g',
        'ö' | 'Ö' => 'o',
        'ü' | 'Ü' => 'u',
        '’' | 'ʼ' | '‘' | '`' => '\'',
        '–' => '-',
        c => c.to_lowercase().next().unwrap_or(c),
    }
}

struct Text(Vec<String>);

impl Text {
    fn at(&self, i: usize) -> &str {
        self.0.get(i).map_or("", String::as_str)
    }

    fn before(&self, i: usize) -> &str {
        i.checked_sub(1).map_or("", |b| self.at(b))
    }

    /// These words one after another from `i`; where it goes on.
    fn has(&self, i: usize, words: &[&str]) -> Option<usize> {
        words.iter().enumerate().all(|(n, w)| self.at(i + n) == *w).then_some(i + words.len())
    }

    fn counted(&self, i: usize) -> bool {
        COUNTED.contains(&self.at(i))
    }

    /// Whether the word at `i` starts with one of these.
    fn starts(&self, i: usize, with: &[&str]) -> bool {
        with.iter().any(|w| self.at(i).starts_with(w))
    }
}

/// The ending of `word` after `stem`: "" , "ya" of "cumaya" or "cuma'ya".
fn ending<'a>(word: &'a str, stem: &str) -> Option<&'a str> {
    let rest = word.strip_prefix(stem)?;
    let rest = rest.strip_prefix('\'').unwrap_or(rest);
    (rest.is_empty() || ENDINGS.contains(&rest)).then_some(rest)
}

/// The digits a word starts with, and the rest of it.
fn digits(word: &str) -> (&str, &str) {
    word.split_at(word.bytes().take_while(u8::is_ascii_digit).count())
}

/// A number in words, with its ending: "üçte", "on bir", "yirmi beş".
fn in_words(t: &Text, i: usize) -> Found<(i64, String)> {
    let of = |names: &[&str], word: &str| names.iter().enumerate().find_map(|(n, w)| Some((n as i64 + 1, ending(word, w)?.to_string())));
    // "dördü" and "dörde" are of "dört".
    let one = |word: &str| of(&ONES, word).map(|(n, end)| (if n == 10 { 4 } else { n }, end));
    // The "beş" of "yirmi beş" is no number of its own.
    if TENS.contains(&t.before(i)) {
        return None;
    }
    let Some((ten, end)) = of(&TENS, t.at(i)) else { return one(t.at(i)).map(|found| (found, i + 1)) };
    Some(match one(t.at(i + 1)).filter(|_| end.is_empty()) {
        Some((n, end)) => ((ten * 10 + n, end), i + 2),
        None => ((ten * 10, end), i + 1),
    })
}

/// A number without an ending, in digits or words.
fn amount(t: &Text, i: usize) -> Found<i64> {
    let word = t.at(i);
    let all = !word.is_empty() && digits(word).1.is_empty();
    if all { word.parse().ok().map(|n| (n, i + 1)) } else { in_words(t, i).filter(|((_, end), _)| end.is_empty()).map(|((n, _), on)| (n, on)) }
}

/// "çeyrek kala", "10 geçe" after "5'e", "beşi": minutes before or after.
fn off_the_hour(t: &Text, i: usize) -> Found<i64> {
    let (n, at) = if t.at(i) == "ceyrek" { (15, i + 1) } else { amount(t, i).filter(|(n, _)| (1..60).contains(n))? };
    match t.at(at) {
        "kala" | "var" => Some((-n, at + 1)),
        "gece" | "gecerken" | "geciyor" => Some((n, at + 1)),
        _ => None,
    }
}

/// Whether a day stands right before `i`: "yarın 8.30".
fn after_day(t: &Text, i: usize) -> bool {
    let word = t.before(i);
    word == "gunu" || weekday(word).is_some() || ["bugun", "yarin"].iter().any(|d| ending(word, d).is_some())
}

/// "15:30", "15.30'da", "3'te", "9 buçukta", "5'e çeyrek kala". `led`: after
/// "saat" or a part of the day, where less will do.
fn clock(t: &Text, i: usize, part: Option<Part>, led: bool) -> Found<Clock> {
    // "15:00-16:00": it starts then.
    let word = t.at(i).split_once('-').filter(|(_, to)| to.starts_with(|c: char| c.is_ascii_digit())).map_or(t.at(i), |(from, _)| from);
    let (number, rest) = digits(word);
    let tail = |rest: &str| {
        let bare = rest.strip_prefix('\'').unwrap_or(rest);
        ending(rest, "").or_else(|| Some(bare).filter(|b| part.is_some() && OF_PART.contains(b))).map(str::to_string)
    };
    let (h, m, end, next, mut sure) = if (1..=2).contains(&number.len()) {
        let pair = |s: &str| s.get(..2).filter(|p| p.bytes().all(|b| b.is_ascii_digit())).and_then(|p| p.parse::<i64>().ok()).filter(|m| *m < 60);
        let (m, rest, sure) = match (rest.chars().next(), rest.get(1..).and_then(pair)) {
            (Some(':'), Some(m)) => (m, &rest[3..], true),
            // As Turkish writes it; "3.50 TL" and "sürüm 14.04" are none.
            (Some('.' | ','), Some(m)) => {
                let free = !t.counted(i + 1) && !t.starts(i + 1, &["tarih"]);
                (m, &rest[3..], m % 5 == 0 && free && (number.len() == 2 || led || after_day(t, i)))
            }
            _ => (0, rest, false),
        };
        if m > 0 && !sure {
            return None;
        }
        (number.parse().ok()?, m, tail(rest)?, i + 1, sure)
    } else {
        let ((h, end), next) = in_words(t, i)?;
        // "beşte" by itself, but not "birde" (also), "onda" (on it) and "üçte biri".
        let alone = !matches!(h, 1 | 10) && AT.contains(&end.as_str()) && !t.at(next).starts_with("bir");
        (h, 0, end, next, alone)
    };
    if h > 24 {
        return None;
    }
    let at = |e: &str| AT.contains(&e);
    if m == 0 && !end.is_empty() && let Some((off, next)) = off_the_hour(t, next) {
        let c = on_the_day(h, 0, part)?;
        // A quarter to one is after noon.
        let noon = c.either && c.minute + off < 60;
        return Some((Clock { minute: c.minute + off + if noon { DAY_MIN / 2 } else { 0 }, either: c.either && !noon }, next));
    }
    if m == 0 && !sure && end.is_empty() && let Some(tail) = ending(t.at(next), "bucuk") {
        let known = led || at(tail) || (!number.is_empty() && !t.counted(next + 1));
        return known.then(|| on_the_day(h, 30, part)).flatten().map(|c| (c, next + 1));
    }
    let in_digits = !number.is_empty();
    let until = in_digits && !end.is_empty() && t.at(next) == "kadar";
    let around = in_digits && AROUND.contains(&t.at(next));
    // "saat 3 te": the ending may stand by itself.
    let next = if end.is_empty() && (led || sure) && at(t.at(next)) { next + 1 } else { next };
    sure |= (in_digits && at(&end)) || until || around || (led && !t.counted(next));
    // "4'ten sonra".
    let next = next + usize::from(["ten", "tan", "den", "dan"].contains(&end.as_str()) && t.at(next) == "sonra");
    sure.then(|| on_the_day(h, m, part)).flatten().map(|c| (c.written(word.starts_with('0')), next))
}

/// A part of the day at `i`: the hour by itself, and the end of the word.
fn part(t: &Text, i: usize) -> Found<(Part, i64)> {
    PARTS.iter().find_map(|(words, v)| {
        let last = words.len() - 1;
        let end = t.has(i, &words[..last])?;
        // "cuma akşamı", "salı gecesi", "akşama", "sabahın".
        let tail = t.at(end).strip_prefix(words[last])?;
        ["", "i", "a", "si", "ye", "u", "in", "un", "nin"].contains(&tail).then_some((*v, end + 1))
    })
}

/// Minutes in one of `unit`, and whether its ending says "in": "10 dakikaya".
fn unit(word: &str) -> Option<(i64, bool)> {
    let named = [("dakika", 1), ("dk", 1), ("saat", 60), ("gun", DAY_MIN), ("hafta", 7 * DAY_MIN)];
    named.iter().find_map(|(n, each)| match word.strip_prefix(n)? {
        "" => Some((*each, false)),
        "ya" | "e" => Some((*each, true)),
        _ => None,
    })
}

/// "10 dakika sonra", "2 saat 30 dakika sonra", "bir buçuk saat sonra",
/// "yarım saate": minutes from now.
fn soon(t: &Text, i: usize) -> Found<i64> {
    let (mut sum, mut at) = (0i64, i);
    // Hours and minutes at most.
    for _ in 0..2 {
        let word = t.at(at).replace(',', ".");
        let (number, rest) = digits(&word);
        let glued = Some(rest).filter(|_| !number.is_empty()).and_then(unit);
        let (tenths, each, next) = if let Some(each) = glued {
            // "10dk".
            (number.parse::<i64>().ok()?.checked_mul(10)?, each, at + 1)
        } else {
            let (tenths, next) = match (word.as_str(), word.split_once('.')) {
                ("yarim", _) => (5, at + 1),
                ("ceyrek", _) => (0, at + 1),
                (_, Some((a, b))) if b.len() == 1 => (a.parse::<i64>().ok()?.checked_mul(10)?.checked_add(b.parse().ok()?)?, at + 1),
                _ => amount(t, at).and_then(|(n, on)| Some((n.checked_mul(10)?, on)))?,
            };
            let half = t.at(next) == "bucuk";
            let next = next + usize::from(half);
            (tenths + if half { 5 } else { 0 }, unit(t.at(next))?, next + 1)
        };
        let part = if word == "ceyrek" { each.0 / 4 } else { tenths.checked_mul(each.0)? / 10 };
        sum = sum.checked_add(part)?;
        let said = ["sonra", "icinde"].contains(&t.at(next));
        if said || each.1 {
            return (1..=MOST_DAYS * DAY_MIN).contains(&sum).then_some((sum, next + usize::from(said)));
        }
        at = next;
    }
    None
}

/// The weekday `word` names.
fn weekday(word: &str) -> Option<i64> {
    // "Cuma'yı ara" is about somebody of that name.
    WEEKDAYS.iter().position(|d| ending(word, d).is_some_and(|e| !["yi", "i", "u", "yu"].contains(&e))).map(|n| n as i64)
}

/// Past "günü", "tarihinde" after a day or a date.
fn its_day(t: &Text, i: usize) -> usize {
    i + usize::from(["gunu", "gunune", "tarihinde", "tarihine", "tarihi"].contains(&t.at(i)))
}

/// A day at `i`: how far ahead, and whether its words stay in the text.
fn day(t: &Text, i: usize, today: Day) -> Found<(i64, bool)> {
    let word = t.at(i);
    if ending(word, "bugun").is_some() {
        return Some(((0, false), i + 1));
    }
    if let Some(end) = ending(word, "yarin") {
        return Some(if end == "dan" && t.at(i + 1) == "sonra" { ((2, false), i + 2) } else { ((1, false), i + 1) });
    }
    if let Some(end) = t.has(i, &["obur", "gun"]) {
        return Some(((2, false), end));
    }
    let now = i64::from(today.weekday());
    let bare = i + usize::from(word == "bu");
    if let Some(end) = t.has(bare, &["hafta", "sonu"]) {
        return Some((((5 - now).rem_euclid(7), false), end));
    }
    let (next_week, at) = match word {
        "haftaya" => (true, i + 1),
        "gelecek" | "onumuzdeki" if t.at(i + 1) == "hafta" => (true, i + 2),
        "bu" if t.at(i + 1) == "hafta" => (false, i + 2),
        "gelecek" | "onumuzdeki" | "bu" => (false, i + 1),
        _ => (false, i),
    };
    let Some(d) = weekday(t.at(at)) else {
        return if next_week { Some(((7, false), at)) } else { date(t, i, today).map(|(n, end)| ((n, false), end)) };
    };
    if t.starts(at + 1, &PEOPLE) {
        return None;
    }
    // "salı günleri": every one of them; "cuma namazı" is a thing.
    let stays = t.at(at + 1) == "gunleri" || t.starts(at + 1, &DAY_THINGS);
    let end = its_day(t, at + 1) + usize::from(t.at(at + 1) == "gunleri");
    // "pazar" is a market as well: something has to say that it's the day.
    let sure = d != 6 || end > at + 1 || at > i || part(t, end).is_some() || lead(t, end, None).is_some() || lead_before(t, i);
    let ahead = match word {
        _ if next_week => 7 - now + d,
        "bu" => (d - now).rem_euclid(7),
        // As in English: named on the day itself, it is the next one.
        _ => (d - now - 1).rem_euclid(7) + 1,
    };
    let later = (t.at(at).ends_with("dan") || t.at(at).ends_with("den")) && t.at(end) == "sonra";
    sure.then_some(((ahead + i64::from(later), stays), end + usize::from(later)))
}

/// "25 Aralık", "5 Ocak'ta", "25 Aralık 2026", "25.12.2026", "ayın 15'inde",
/// "1 ay sonra", as days from today.
fn date(t: &Text, i: usize, today: Day) -> Found<i64> {
    let small = |w: &str, most: u8| w.parse::<u8>().ok().filter(|d| (1..=most).contains(d));
    let ahead = |month: u8, day: u8, year: Option<i32>| {
        let found = next_date(month, day, year.map_or(today, |year| Day { year, month, day: 1 }))?;
        let n = found.number() - today.number();
        ((0..=MOST_DAYS).contains(&n) && year.is_none_or(|y| y == found.year)).then_some(n)
    };
    let year = |w: &str| w.parse::<i32>().ok().filter(|y| (2020..=2120).contains(y));
    if t.at(i) == "ayin" {
        let (number, rest) = digits(t.at(i + 1));
        let d = small(number, 31)?;
        let rest = rest.strip_prefix('\'').unwrap_or(rest);
        let known = rest.is_empty() || (rest.len() <= 6 && rest.starts_with(['i', 'u', 's']) && rest.bytes().all(|b| b.is_ascii_lowercase()));
        let n = (0..=62).find(|n| Day::from_number(today.number() + n).day == d)?;
        return known.then_some((n, i + 2));
    }
    if t.at(i + 1) == "ay" || amount(t, i).is_some_and(|(_, on)| t.at(on) == "ay") {
        let (n, on) = amount(t, i).filter(|(n, on)| (1..=120).contains(n) && t.at(on + 1) == "sonra")?;
        let months = i64::from(today.month) - 1 + n;
        let (y, m) = (today.year + (months / 12) as i32, (months % 12) as u8 + 1);
        // The 31st of a month with 30 days is its last one.
        return (1..=today.day).rev().find_map(|d| ahead(m, d, Some(y))).map(|n| (n, on + 2));
    }
    let word = t.at(i);
    let split: Vec<&str> = word.split(['.', '/']).collect();
    if split.len() == 2 || split.len() == 3 {
        let (d, m) = (small(split[0], 31)?, small(split[1], 12)?);
        let y = split.get(2).map(|y| year(y));
        // "12.10" alone is a time.
        let sure = y.is_some() || word.contains('/') || d > 24 || its_day(t, i + 1) > i + 1;
        return if sure && y != Some(None) { ahead(m, d, y.flatten()).map(|n| (n, its_day(t, i + 1))) } else { None };
    }
    let d = small(word, 31)?;
    let month = MONTHS.iter().position(|m| ending(t.at(i + 1), m).is_some())? as u8 + 1;
    let y = year(t.at(i + 2));
    let end = its_day(t, i + 2 + usize::from(y.is_some()));
    // "22 Aralık Salı": the same day again.
    let end = if weekday(t.at(end)).is_some() { its_day(t, end + 1) } else { end };
    ahead(month, d, y).map(|n| (n, end))
}

/// "saat" and the time after it, or the time alone.
fn lead(t: &Text, i: usize, part: Option<Part>) -> Found<Clock> {
    if t.at(i) == "saat" { clock(t, i + 1, part, true) } else { clock(t, i, part, part.is_some()) }
}

/// Whether a time ends right before `i`: "15:30 pazar".
fn lead_before(t: &Text, i: usize) -> bool {
    (1..=2).any(|back| i.checked_sub(back).and_then(|from| lead(t, from, None)).is_some_and(|(_, end)| end == i))
}

/// A part of the day with the time in it, or the time alone. `alone`: the
/// part will do. The second value: whether its words belong to a thing.
fn time(t: &Text, i: usize, alone: bool) -> Found<(Clock, bool)> {
    // "saat sabahın 7'si".
    let from = i + usize::from(t.at(i) == "saat" && part(t, i + 1).is_some());
    let Some(((p, hour), end)) = part(t, from) else { return lead(t, i, None).map(|(c, end)| ((c, false), end)) };
    if let Some((c, end)) = lead(t, end, Some(p)) {
        return Some(((c, false), end));
    }
    // "gece kremi", and "sabah akşam" is twice a day.
    let night = t.at(from) == "gece" && end == from + 1 && t.at(end).ends_with(['i', 'u']);
    let thing = t.starts(end, &THINGS) || night || part(t, end).is_some();
    alone.then_some(((Clock { minute: hour * 60, either: false }, thing), end))
}

/// What was found at a place: in English, whether it has a day and a time,
/// and whether its words stay.
type Said = (String, bool, bool, bool);

/// What the text has had so far, and where this place is in it.
#[derive(Clone, Copy)]
struct Seen {
    day: bool,
    time: bool,
    /// The first word, or after "her": there "akşam" alone is a time.
    first: bool,
    /// No other time is in the text.
    alone: bool,
}

fn here(t: &Text, i: usize, today: Day, seen: Seen) -> Found<Said> {
    if !seen.day && !seen.time && let Some((m, end)) = soon(t, i) {
        if m % DAY_MIN != 0 {
            return Some(((format!("in {m} minutes"), true, true, false), end));
        }
        return Some(with_time(t, (m / DAY_MIN, false), end, seen.alone));
    }
    if !seen.day && let Some((found, end)) = day(t, i, today) {
        return Some(if seen.time { ((say(Some(found.0), None), true, false, found.1), end) } else { with_time(t, found, end, seen.alone) });
    }
    if seen.time {
        return None;
    }
    // "bu akşam"; "akşam" alone only at the start or the end.
    let named = !seen.day && t.at(i) == "bu" && part(t, i + 1).is_some();
    let at = i + usize::from(named);
    let ((c, thing), end) = time(t, at, seen.alone)?;
    let bare = part(t, at).is_some_and(|(_, on)| on == end);
    if bare && !named && !seen.day && (thing || !(seen.first || end >= t.0.len())) {
        return None;
    }
    Some(((say(named.then_some(0), Some(c)), named, true, thing), end))
}

/// The day, and the time if it stands right after it.
fn with_time(t: &Text, (ahead, stays): (i64, bool), end: usize, alone: bool) -> (Said, usize) {
    match time(t, end, alone) {
        // "yarın akşam yemeği": in the evening, and still a dinner.
        Some(((c, true), _)) => ((say(Some(ahead), Some(c)), true, true, stays), end),
        Some(((c, false), end)) => ((say(Some(ahead), Some(c)), true, true, stays), end),
        None => ((say(Some(ahead), None), true, false, stays), end),
    }
}

/// "dün", "geçen cuma": over, with the time after it.
fn over(t: &Text, i: usize) -> Option<usize> {
    let end = match t.at(i) {
        "dun" | "dunku" => i + 1,
        "gecen" if t.at(i + 1) == "hafta" || weekday(t.at(i + 1)).is_some() => i + 2,
        _ => return None,
    };
    Some(time(t, end, true).map_or(end, |(_, on)| on))
}

/// `text` with the first day and the first time in it said in English.
pub fn in_english(text: &str, today: Day) -> String {
    let typed: Vec<&str> = text.split_whitespace().collect();
    let t = Text(typed.iter().map(|w| w.trim_end_matches([',', ';', '!', '?', '.', ':']).chars().map(plain).collect()).collect());
    let alone = !(0..typed.len()).any(|i| lead(&t, i, None).is_some() || part(&t, i).is_some_and(|((p, _), end)| lead(&t, end, Some(p)).is_some()));
    let (mut out, mut has_day, mut has_time) = (Vec::new(), false, false);
    let mut i = 0;
    while i < typed.len() {
        let past = over(&t, i);
        // "her cuma": one reminder is set, and the words say what was meant.
        let every = usize::from(t.at(i) == "her");
        let seen = Seen { day: has_day, time: has_time, first: i == 0 || every == 1, alone };
        let found = past.is_none().then(|| here(&t, i + every, today, seen)).flatten();
        let Some(((said, d, c, stays), end)) = found else {
            let end = past.unwrap_or(i + 1);
            // Marked, so that "at" (throw) and "on" (ten) aren't read in English.
            out.extend(typed[i..end].iter().map(|w| if w.bytes().any(|b| b.is_ascii_digit()) && past.is_none() { w.to_string() } else { format!("{w}{GLUE}") }));
            i = end;
            continue;
        };
        (has_day, has_time) = (has_day || d, has_time || c);
        if every == 1 || stays {
            out.extend(typed[i..end].iter().map(|w| format!("{w}{GLUE}")));
        }
        out.push(said);
        i = end + usize::from(AFTER.contains(&t.at(end)));
    }
    if has_day || has_time { out.join(" ") } else { text.into() }
}

/// The first letter as Turkish has it: "ilaç" is "İlaç", not "Ilaç".
pub fn capital(s: &str) -> Option<String> {
    s.strip_prefix('i').filter(|rest| !rest.starts_with(char::is_uppercase)).map(|rest| format!("İ{rest}"))
}
