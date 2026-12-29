//! "call mum 6pm" into what and when (pure). Times are minutes of local time
//! since 1970, as the clock on the wall shows them.

use super::dates::{Day, Month};
use super::glued::{self, GLUE};
use super::turkish;
use crate::i18n::Lang;

pub const DAY_MIN: i64 = 24 * 60;
/// A day without a time means this one (9:00), "tonight" this one (20:00).
const MORNING: i64 = 9 * 60;
const EVENING: i64 = 20 * 60;
/// From this hour on a bare "7" or "at 7" on another day is in the morning.
const DAY_STARTS: u32 = 7;
/// The furthest "in 3 hours", "in 2 weeks" can be.
const MOST_IN: i64 = 100_000;

/// Words that belong to the time after them.
const LINKS: [&str; 8] = ["at", "@", "on", "by", "next", "this", "around", "from"];
const LEADS: [&str; 3] = ["remind me to ", "remind me ", "reminder "];

const WEEKDAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// Why there is no reminder in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    NoTime,
    Past,
}

/// A time as it was written.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Clock {
    minute: i64,
    /// Could be in the morning or in the evening.
    either: bool,
}

/// The words, and which of them are about the time.
struct Words<'a> {
    all: Vec<&'a str>,
    low: Vec<String>,
    used: Vec<bool>,
}

impl<'a> Words<'a> {
    fn new(text: &'a str) -> Self {
        let all: Vec<&str> = text.split_whitespace().collect();
        let low: Vec<String> = all.iter().map(|w| w.trim_end_matches([',', ';', '!', '?', '.']).to_lowercase()).collect();
        Words { used: vec![false; all.len()], all, low }
    }

    fn at(&self, i: usize) -> &str {
        self.low.get(i).map_or("", String::as_str)
    }

    fn before(&self, i: usize) -> &str {
        i.checked_sub(1).map_or("", |b| self.at(b))
    }

    /// Takes `n` words from `i` on, and what leads up to them.
    fn take(&mut self, i: usize, n: usize) {
        self.used[i..i + n].fill(true);
        let mut b = i;
        while b > 0 && !self.used[b - 1] && LINKS.contains(&self.before(b)) {
            b -= 1;
            self.used[b] = true;
        }
    }

    fn rest(&self) -> String {
        let left: Vec<&str> = self.all.iter().zip(&self.used).filter(|(_, u)| !**u).map(|(w, _)| *w).collect();
        left.join(" ")
    }
}

/// "6", "6:30", "6.30" as hour and minute.
fn hour_minute(s: &str) -> Option<(u32, u32)> {
    let digits = |s: &str, most: usize| (!s.is_empty() && s.len() <= most && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten();
    match s.split_once([':', '.']) {
        Some((h, m)) if m.len() == 2 => Some((digits(h, 2)?, digits(m, 2).filter(|m| *m < 60)?)),
        Some(_) => None,
        None => Some((digits(s, 2)?, 0)),
    }
}

/// With "am" or "pm" after it.
fn with_half(s: &str, half: &str) -> Option<Clock> {
    let late = match half {
        "am" | "a.m" => 0,
        "pm" | "p.m" => 12,
        _ => return None,
    };
    let (h, m) = hour_minute(s).filter(|(h, _)| (1..=12).contains(h))?;
    Some(Clock { minute: i64::from((h % 12 + late) * 60 + m), either: false })
}

/// `s` is a time by itself; `led`: after "at", where less will do.
fn clock(s: &str, led: bool) -> Option<Clock> {
    match s {
        "noon" => return Some(Clock { minute: 12 * 60, either: false }),
        "midnight" => return Some(Clock { minute: DAY_MIN, either: false }),
        _ => {}
    }
    if let Some(c) = ["am", "pm", "a.m", "p.m"].iter().find_map(|half| with_half(s.strip_suffix(half)?, half)) {
        return Some(c);
    }
    if !led && !s.contains(':') {
        return None;
    }
    let (h, m) = hour_minute(s).filter(|(h, _)| *h < 24)?;
    Some(Clock { minute: i64::from(h * 60 + m), either: (1..12).contains(&h) && !s.starts_with('0') })
}

/// The time in the words; the last one counts.
fn find_clock(w: &mut Words) -> Option<(usize, Clock)> {
    for i in (0..w.low.len()).rev().filter(|i| !w.used[*i]).collect::<Vec<_>>() {
        if let Some(c) = with_half(w.at(i).trim_start_matches('@'), w.at(i + 1)) {
            w.take(i, 2);
            return Some((i, c));
        }
        if let Some(c) = clock(w.at(i).trim_start_matches('@'), w.at(i).starts_with('@')) {
            w.take(i, 1);
            return Some((i, c));
        }
    }
    // "at 6", unless more follows it ("at 5 Park Street").
    for i in (1..w.low.len()).rev() {
        let ends = i + 1 == w.low.len() || w.used[i + 1];
        if ends && !w.used[i] && matches!(w.before(i), "at" | "@") {
            if let Some(c) = clock(w.at(i), true) {
                w.take(i, 1);
                return Some((i, c));
            }
        }
    }
    None
}

/// "in 10 minutes", "in 2h", "in half an hour", "in 3 days": minutes from now.
fn find_in(w: &mut Words) -> Option<i64> {
    for i in 0..w.low.len().saturating_sub(1) {
        if w.at(i) != "in" {
            continue;
        }
        if w.at(i + 1) == "half" && w.at(i + 2) == "an" && w.at(i + 3) == "hour" {
            w.take(i, 4);
            return Some(30);
        }
        let (number, unit) = w.at(i + 1).split_at(w.at(i + 1).find(|c: char| !c.is_ascii_digit()).unwrap_or(w.at(i + 1).len()));
        let (n, unit, words) = match (number, unit) {
            ("", "a" | "an" | "one") => (1, w.at(i + 2), 3),
            ("", _) => continue,
            (n, "") => (n.parse().unwrap_or(0), w.at(i + 2), 3),
            (n, unit) => (n.parse().unwrap_or(0), unit, 2),
        };
        let each = match unit {
            "m" | "min" | "mins" | "minute" | "minutes" => 1,
            "h" | "hr" | "hrs" | "hour" | "hours" => 60,
            "d" | "day" | "days" => DAY_MIN,
            "week" | "weeks" => 7 * DAY_MIN,
            _ => continue,
        };
        if (1..=MOST_IN).contains(&n) {
            w.take(i, words);
            return Some(n * each);
        }
    }
    None
}

/// The place in `names` of `s`, written out or as its first letters.
fn named(names: &[&str], s: &str) -> Option<usize> {
    names.iter().position(|n| *n == s || (s.len() >= 3 && s.len() <= 4 && n.starts_with(s)))
}

/// 1..=31 out of "12", "12th", "3rd".
fn day_number(s: &str) -> Option<u8> {
    let digits = ["st", "nd", "rd", "th"].iter().find_map(|e| s.strip_suffix(e)).unwrap_or(s);
    digits.parse().ok().filter(|d| digits.len() <= 2 && (1..=31).contains(d))
}

/// The next `day`.`month` that isn't over.
pub(super) fn next_date(month: u8, day: u8, today: Day) -> Option<Day> {
    let there = |d: &Day| Month::of(Day::from_number(d.number())) == Month::of(*d);
    (0..=8).map(|y| Day { year: today.year + y, month, day }).find(|d| there(d) && *d >= today)
}

/// A day in the words. `time`: where the time was found; short names of
/// weekdays count only next to it ("fri 3pm", not "sun cream").
fn find_day(w: &mut Words, time: Option<usize>, today: Day) -> Option<(Day, bool)> {
    for i in 0..w.low.len() {
        if w.used[i] {
            continue;
        }
        let ahead = match w.at(i) {
            "today" => Some((0, false)),
            "tonight" => Some((0, true)),
            "tomorrow" | "tmrw" | "tmr" => Some((1, false)),
            _ => None,
        };
        if let Some((n, tonight)) = ahead {
            w.take(i, 1);
            return Some((Day::from_number(today.number() + n), tonight));
        }
        let by_time = time.is_some_and(|_| (i > 0 && w.used[i - 1]) || w.used.get(i + 1) == Some(&true));
        let led = matches!(w.before(i), "on" | "next" | "this" | "by");
        if let Some(n) = named(&WEEKDAYS, w.at(i)).filter(|n| WEEKDAYS[*n] == w.at(i) || by_time || led) {
            let on = (n as i64 - i64::from(today.weekday())).rem_euclid(7);
            w.take(i, 1);
            // "Next" and a day is never today.
            return Some((Day::from_number(today.number() + if on == 0 { 7 } else { on }), false));
        }
        for (m, d) in [(i, i + 1), (i + 1, i)] {
            let free = !w.used.get(m).is_none_or(|u| *u) && !w.used.get(d).is_none_or(|u| *u);
            if let (true, Some(month), Some(day)) = (free, named(&MONTHS, w.at(m)), day_number(w.at(d))) {
                let date = next_date(month as u8 + 1, day, today)?;
                w.take(i, 2);
                return Some((date, false));
            }
        }
    }
    None
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    // "iPhone" is written so.
    if c.clone().nth(1).is_some_and(char::is_uppercase) {
        return s.into();
    }
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// What to say, and when. `picked` is the day on show, for text that names none.
pub fn read(text: &str, picked: Day, now: i64) -> Result<(String, i64), Why> {
    read_in(text, picked, now, crate::i18n::current())
}

fn read_in(text: &str, picked: Day, now: i64, lang: Lang) -> Result<(String, i64), Why> {
    let today = Day::from_number(now.div_euclid(DAY_MIN));
    let turkish = lang == Lang::Tr;
    let text = glued::in_english(text, today);
    let text = if turkish { turkish::in_english(&text, today) } else { text };
    let text = text.as_str();
    let low = text.trim_start().to_lowercase();
    let text = LEADS.iter().find(|l| low.starts_with(**l)).and_then(|l| text.trim_start().get(l.len()..)).unwrap_or(text);
    let mut w = Words::new(text);
    let ahead = find_in(&mut w);
    let at = match ahead {
        Some(m) if m % DAY_MIN != 0 => now + m,
        _ => {
            let time = find_clock(&mut w);
            let named = match ahead {
                Some(m) => Some((Day::from_number(today.number() + m / DAY_MIN), false)),
                None => find_day(&mut w, time.map(|t| t.0), today),
            };
            when(time.map(|t| t.1), named, picked.max(today), today, now)?
        }
    };
    let what = unglued(&w.rest());
    let what = what.trim_end_matches([',', ';', '-', ' ', '，', '、', '；']).trim_start_matches(['，', '、', ' ']);
    let what = turkish.then(|| turkish::capital(what)).flatten().unwrap_or_else(|| capital(what));
    Ok((if what.is_empty() { crate::i18n::tr("Reminder").into() } else { what }, at))
}

/// Without the marks `glued` left where a time was, and the space between.
fn unglued(s: &str) -> String {
    s.replace(&format!("{GLUE} {GLUE}"), "").replace(GLUE, "")
}

fn when(time: Option<Clock>, named: Option<(Day, bool)>, picked: Day, today: Day, now: i64) -> Result<i64, Why> {
    let (day, tonight) = named.unwrap_or((picked, false));
    let start = day.number() * DAY_MIN;
    let Some(t) = time else {
        let at = start + if tonight { EVENING } else { MORNING };
        return if (named.is_some() || day > today) && at > now { Ok(at) } else { Err(Why::NoTime) };
    };
    let half = DAY_MIN / 2;
    let later = |d: i64| d + if t.either && t.minute < i64::from(DAY_STARTS) * 60 { t.minute + half } else { t.minute };
    if t.either && (tonight || day == today) {
        let both = [start + t.minute, start + t.minute + half];
        if let Some(at) = both.into_iter().skip(usize::from(tonight)).find(|at| *at > now) {
            return Ok(at);
        }
    } else if later(start) > now {
        return Ok(later(start));
    }
    // Over for today, and nobody said today: tomorrow.
    if named.is_none() { Ok(later(start + DAY_MIN)) } else { Err(Why::Past) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Monday, 14:05.
    const TODAY: Day = Day { year: 2026, month: 12, day: 7 };

    fn now() -> i64 {
        TODAY.number() * DAY_MIN + 14 * 60 + 5
    }

    /// What, days from today, and the time.
    fn got(text: &str) -> (String, i64, String) {
        on(text, TODAY)
    }

    fn on(text: &str, picked: Day) -> (String, i64, String) {
        let (what, at) = read(text, picked, now()).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let m = at.rem_euclid(DAY_MIN);
        (what, at.div_euclid(DAY_MIN) - TODAY.number(), format!("{}:{:02}", m / 60, m % 60))
    }

    fn is(what: &str, days: i64, time: &str) -> (String, i64, String) {
        (what.into(), days, time.into())
    }

    #[test]
    fn a_time_anywhere_in_the_words() {
        assert_eq!(got("call mum 6pm"), is("Call mum", 0, "18:00"));
        assert_eq!(got("6:30 pm call mum"), is("Call mum", 0, "18:30"));
        assert_eq!(got("remind me to call Mum at 18:30"), is("Call Mum", 0, "18:30"));
        assert_eq!(got("Take the cake out @5"), is("Take the cake out", 0, "17:00"));
        assert_eq!(got("lunch 12pm"), is("Lunch", 1, "12:00"));
        assert_eq!(got("new year midnight"), is("New year", 1, "0:00"));
        assert_eq!(got("pills, 8.15 p.m."), is("Pills", 0, "20:15"));
        assert_eq!(got("6pm"), is("Reminder", 0, "18:00"));
    }

    #[test]
    fn a_time_that_is_over_means_tomorrow_unless_today_was_said() {
        assert_eq!(got("stretch 9am"), is("Stretch", 1, "9:00"));
        assert_eq!(read("stretch today 9am", TODAY, now()), Err(Why::Past));
    }

    #[test]
    fn without_am_or_pm_the_next_one_is_meant() {
        assert_eq!(got("tea at 3"), is("Tea", 0, "15:00"));
        assert_eq!(got("tea at 1"), is("Tea", 1, "13:00"));
        assert_eq!(got("tea at 2:30"), is("Tea", 0, "14:30"));
        assert_eq!(got("run tomorrow at 8"), is("Run", 1, "8:00"));
        assert_eq!(got("dinner tomorrow at 6"), is("Dinner", 1, "18:00"));
        assert_eq!(got("run tomorrow 06:30"), is("Run", 1, "6:30"));
        assert_eq!(got("film tonight at 9"), is("Film", 0, "21:00"));
    }

    #[test]
    fn days_by_name_and_by_date() {
        assert_eq!(got("dentist tomorrow 10am"), is("Dentist", 1, "10:00"));
        assert_eq!(got("dentist on friday at 10"), is("Dentist", 4, "10:00"));
        assert_eq!(got("meeting fri 3pm"), is("Meeting", 4, "15:00"));
        assert_eq!(got("3pm wed meeting"), is("Meeting", 2, "15:00"));
        assert_eq!(got("bins next monday"), is("Bins", 7, "9:00"));
        assert_eq!(got("Mira's birthday 12 dec"), is("Mira's birthday", 5, "9:00"));
        assert_eq!(got("Mira's birthday Jan 3rd 8pm"), is("Mira's birthday", 27, "20:00"));
        assert_eq!(got("feed the cat tonight"), is("Feed the cat", 0, "20:00"));
        assert_eq!(read("taxes feb 31 9am", TODAY, now()).map(|r| r.1.div_euclid(DAY_MIN) - TODAY.number()), Ok(1));
    }

    #[test]
    fn so_long_from_now() {
        assert_eq!(got("tea in 10 minutes"), is("Tea", 0, "14:15"));
        assert_eq!(got("in 2h call back"), is("Call back", 0, "16:05"));
        assert_eq!(got("walk in half an hour"), is("Walk", 0, "14:35"));
        assert_eq!(got("walk in an hour"), is("Walk", 0, "15:05"));
        assert_eq!(got("renew in 3 days at 5pm"), is("Renew", 3, "17:00"));
        assert_eq!(got("look in the attic 5pm"), is("Look in the attic", 0, "17:00"));
    }

    #[test]
    fn the_picked_day_counts_when_none_is_named() {
        let friday = Day { day: 11, ..TODAY };
        assert_eq!(on("call mum 6pm", friday), is("Call mum", 4, "18:00"));
        assert_eq!(on("call mum", friday), is("Call mum", 4, "9:00"));
        assert_eq!(on("call mum tomorrow 6pm", friday), is("Call mum", 1, "18:00"));
        // A day that is over is no day for a reminder.
        assert_eq!(on("call mum 6pm", Day { day: 1, ..TODAY }), is("Call mum", 0, "18:00"));
    }

    #[test]
    fn ordinary_words_and_numbers_stay_words() {
        assert_eq!(got("buy sun cream 6pm"), is("Buy sun cream", 0, "18:00"));
        assert_eq!(got("pay 6.30 for 2 tickets at 5pm"), is("Pay 6.30 for 2 tickets", 0, "17:00"));
        assert_eq!(got("meet at 5 Park Street 6pm"), is("Meet at 5 Park Street", 0, "18:00"));
        assert_eq!(got("মাকে ফোন 6pm"), is("মাকে ফোন", 0, "18:00"));
    }

    #[test]
    fn times_in_chinese_without_spaces() {
        // 7 December 2026 is a Monday, 14:05.
        for (text, what, days, time) in [
            ("明天下午3点开会", "开会", 1, "15:00"),
            ("明天下午三点开会", "开会", 1, "15:00"),
            ("开会 明天 15：00", "开会", 1, "15:00"),
            ("明天15:30开会", "开会", 1, "15:30"),
            ("明天开会", "开会", 1, "9:00"),
            ("明天下午开会", "开会", 1, "15:00"),
            ("今晚8点看电影", "看电影", 0, "20:00"),
            ("今晚看电影", "看电影", 0, "20:00"),
            ("今天晚上八点半吃饭", "吃饭", 0, "20:30"),
            ("今晚12点抢票", "抢票", 1, "0:00"),
            ("今晚1点看球", "看球", 1, "1:00"),
            ("明早7点跑步", "跑步", 1, "7:00"),
            ("明晚聚餐", "聚餐", 1, "20:00"),
            ("后天上午10点一刻看牙", "看牙", 2, "10:15"),
            ("大后天交报告", "交报告", 3, "9:00"),
            ("周五下午2点20交作业", "交作业", 4, "14:20"),
            ("下周一上午九点例会", "例会", 7, "9:00"),
            ("这周日去爬山", "去爬山", 6, "9:00"),
            ("星期三交房租", "交房租", 2, "9:00"),
            ("12月25日晚上7点聚会", "聚会", 18, "19:00"),
            ("十二月二十五号聚会", "聚会", 18, "9:00"),
            ("2027年1月5日续签", "续签", 29, "9:00"),
            ("3点叫妈妈起床", "叫妈妈起床", 0, "15:00"),
            ("提醒我18:00买牛奶", "买牛奶", 0, "18:00"),
            ("和小明明天3点见面", "和小明见面", 1, "15:00"),
            ("明天和小明下午3点见面", "和小明见面", 1, "15:00"),
            ("半小时后关火", "关火", 0, "14:35"),
            ("10分钟后喝水", "喝水", 0, "14:15"),
            ("两个小时后开会", "开会", 0, "16:05"),
            ("一个半小时后出门", "出门", 0, "15:35"),
            ("3天后下午2点取包裹", "取包裹", 3, "14:00"),
            ("明天3pm开会", "开会", 1, "15:00"),
            ("明天的会议", "会议", 1, "9:00"),
            ("明天下午3點開會", "開會", 1, "15:00"),
            ("週五晚上8點聚餐", "聚餐", 4, "20:00"),
            ("在明天10点前交作业", "交作业", 1, "10:00"),
            ("明天10点前台见", "前台见", 1, "10:00"),
            ("明天下午3点", "Reminder", 1, "15:00"),
        ] {
            assert_eq!(got(text), is(what, days, time), "{text}");
        }
        assert_eq!(read("今天上午9点开会", TODAY, now()), Err(Why::Past));
        assert_eq!(read("今天09:00开会", TODAY, now()), Err(Why::Past));
    }

    #[test]
    fn times_in_japanese_and_korean() {
        for (text, what, days, time) in [
            ("明日の午後3時に会議", "会議", 1, "15:00"),
            ("明日15時30分から会議", "会議", 1, "15:30"),
            ("明日は歯医者", "歯医者", 1, "9:00"),
            ("朝の7時に起きる", "起きる", 1, "7:00"),
            ("金曜日の夜8時半に飲み会", "飲み会", 4, "20:30"),
            ("来週の月曜日に提出", "提出", 7, "9:00"),
            ("今夜9時に電話", "電話", 0, "21:00"),
            ("30分後に薬", "薬", 0, "14:35"),
            ("2時間後に電話", "電話", 0, "16:05"),
            ("12月25日にケーキ", "ケーキ", 18, "9:00"),
            ("내일 오후 3시에 회의", "회의", 1, "15:00"),
            ("내일 세 시 반에 회의", "회의", 1, "15:30"),
            ("회의 금요일 15:30", "회의", 4, "15:30"),
            ("다음 주 월요일 오전 10시 병원", "병원", 7, "10:00"),
            ("오늘 저녁 7시 약속", "약속", 0, "19:00"),
            ("30분 뒤에 전화", "전화", 0, "14:35"),
            ("한 시간 후 출발", "출발", 0, "15:05"),
            ("12월 25일 파티", "파티", 18, "9:00"),
            ("모레 치과", "치과", 2, "9:00"),
        ] {
            assert_eq!(got(text), is(what, days, time), "{text}");
        }
    }

    /// The examples PixelPerch+ itself shows in these languages.
    #[test]
    fn our_own_examples_are_understood() {
        for (text, what) in [("周五交房租", "交房租"), ("週五交房租", "交房租"), ("金曜日に家賃を払う", "家賃を払う"), ("금요일 월세 내기", "월세 내기")] {
            assert_eq!(got(text), is(what, 4, "9:00"), "{text}");
        }
        for text in ["明天下午3点", "明天下午3點", "明日15時", "내일 오후 3시"] {
            assert_eq!(got(text), is("Reminder", 1, "15:00"), "{text}");
        }
    }

    #[test]
    fn asian_words_that_are_no_time_stay_words() {
        for (text, what, days, time) in [
            ("今晚8点明日方舟更新", "明日方舟更新", 0, "20:00"),
            ("明天3点下午茶", "下午茶", 1, "15:00"),
            ("3点20人开会", "20人开会", 0, "15:00"),
            ("今晚8点看明天的比赛", "看明天的比赛", 0, "20:00"),
            ("每周三下午3点打球", "每周三下午3点打球", 2, "15:00"),
            ("明天一周三次的药", "一周三次的药", 1, "9:00"),
            ("明日の3時間コース", "3時間コース", 1, "9:00"),
        ] {
            assert_eq!(got(text), is(what, days, time), "{text}");
        }
        for t in ["买牛奶", "早一点回家", "记住三点", "快一点", "上周三的会议", "一周三次", "看时间", "明日方舟", "3時間勉強", "3시간 공부", "牛乳を買う", "우유 사기"] {
            assert_eq!(read(t, TODAY, now()), Err(Why::NoTime), "{t}");
        }
    }

    #[test]
    fn asian_words_with_a_time_inside_them_are_no_time() {
        for t in [
            "중요한 시험", "필요한 시 연락", "동네 시장 가기", "모두 시청", "다양한 시도", "제한 시간 후 확인", "오징어게임 3시즌 보기",
            "然后天气不好就取消", "以后天天跑步", "아모레퍼시픽 면접", "국내일주 계획", "基本日程整理", "版本3.5点评", "午後の紅茶を買う", "楼下午饭",
            "每周三次锻炼", "上个星期三的报告", "上個禮拜三的報告", "先週の金曜日の議事録", "昨天下午3点的邮件回复", "昨日の15時の件", "어제 3시 메일",
            "下周三个会要开", "修改3点意见", "第1点内容确认", "说明天气情况", "坐3号线", "3日間の旅", "两个人见面", "一点小事",
        ] {
            assert_eq!(read(t, TODAY, now()), Err(Why::NoTime), "{t}");
        }
    }

    #[test]
    fn everyday_chinese() {
        for (text, what, days, time) in [
            ("明天期末考试", "期末考试", 1, "9:00"),
            ("明天空腹抽血", "空腹抽血", 1, "9:00"),
            ("明天气温下降收衣服", "气温下降收衣服", 1, "9:00"),
            ("明天下班后买菜", "下班后买菜", 1, "9:00"),
            ("明天中午和老板吃饭", "和老板吃饭", 1, "12:00"),
            ("三点开会", "开会", 0, "15:00"),
            ("两点半接孩子", "接孩子", 0, "14:30"),
            ("记得在四点开会", "记得在开会", 0, "16:00"),
            ("25号交房租", "交房租", 18, "9:00"),
            ("3号下午2点体检", "体检", 27, "14:00"),
            ("25日の15時に歯医者", "歯医者", 18, "15:00"),
            ("过10分钟提醒我喝水", "喝水", 0, "14:15"),
            ("10分钟后提醒我喝水", "喝水", 0, "14:15"),
            ("周三家长会", "家长会", 2, "9:00"),
            ("周三个人汇报", "个人汇报", 2, "9:00"),
            ("把昨天的报告明天交", "把昨天的报告交", 1, "9:00"),
            ("每天早上8点吃药", "每天吃药", 1, "8:00"),
        ] {
            assert_eq!(got(text), is(what, days, time), "{text}");
        }
    }

    #[test]
    fn the_title_keeps_its_first_letters() {
        for (text, what, days, time) in [
            ("明日にんじんを買う", "にんじんを買う", 1, "9:00"),
            ("明日はがきを出す", "はがきを出す", 1, "9:00"),
            ("明日からあげを作る", "からあげを作る", 1, "9:00"),
            ("明日はさみを買う", "はさみを買う", 1, "9:00"),
            ("明天的士预约", "的士预约", 1, "9:00"),
            ("明天前门见", "前门见", 1, "9:00"),
            ("2.5小时后出门", "出门", 0, "16:35"),
            ("1.5時間後に電話", "電話", 0, "15:35"),
            ("下周一起吃饭 明天", "下周一起吃饭", 1, "9:00"),
            ("每个星期三打球", "每个星期三打球", 2, "9:00"),
            ("毎週水曜日に掃除", "毎週水曜日掃除", 2, "9:00"),
            ("매주 수요일 청소", "매주 수요일 청소", 2, "9:00"),
            ("明天3点", "Reminder", 1, "15:00"),
            ("今天一点都不想动 18:00", "一点都不想动", 0, "18:00"),
        ] {
            assert_eq!(got(text), is(what, days, time), "{text}");
        }
    }

    #[test]
    fn nothing_typed_in_asian_words_breaks_it() {
        let pieces: Vec<char> = "明天后今晚早上下午前点點半刻分钟时時間间小个周週星期一二三十两月火日曜来の年号3125:： amp시반분요일오늘내후뒤 세열在每提醒我，开a".chars().collect();
        let mut seed = 417u32;
        for _ in 0..30_000 {
            let mut next = |most: usize| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as usize % most
            };
            let text: String = (0..next(14)).map(|_| pieces[next(pieces.len())]).collect();
            if let Ok((what, at)) = read(&text, TODAY, now()) {
                assert!(at > now() && !what.contains(GLUE), "{text}: {what}");
            }
        }
    }

    fn turkish(text: &str) -> Result<(String, i64, String), Why> {
        read_in(text, TODAY, now(), Lang::Tr).map(|(what, at)| {
            let m = at.rem_euclid(DAY_MIN);
            (what, at.div_euclid(DAY_MIN) - TODAY.number(), format!("{}:{:02}", m / 60, m % 60))
        })
    }

    #[test]
    fn times_in_turkish() {
        // 7 December 2026 is a Monday, 14:05.
        for (text, what, days, time) in [
            ("yarın toplantı", "Toplantı", 1, "9:00"),
            ("Toplantı yarın 15:30", "Toplantı", 1, "15:30"),
            ("yarın saat 3'te toplantı", "Toplantı", 1, "15:00"),
            ("yarin saat 3te toplanti", "Toplanti", 1, "15:00"),
            ("YARIN SAAT 15.30 TOPLANTI", "TOPLANTI", 1, "15:30"),
            ("Toplantı 15.30", "Toplantı", 0, "15:30"),
            ("Toplantı 15.30'da", "Toplantı", 0, "15:30"),
            ("yarın sabah 9'da diş hekimi", "Diş hekimi", 1, "9:00"),
            ("yarın öğleden sonra 3'te diş hekimi", "Diş hekimi", 1, "15:00"),
            ("yarın akşam sinema", "Sinema", 1, "20:00"),
            ("yarın akşam yemeği", "Akşam yemeği", 1, "20:00"),
            ("bu akşam 8 buçukta maç", "Maç", 0, "20:30"),
            ("bu akşam maç", "Maç", 0, "20:00"),
            ("akşam 8'de ilaç al", "İlaç al", 0, "20:00"),
            ("akşam ekmek al", "Ekmek al", 0, "20:00"),
            ("gece yarısı bilet al", "Bilet al", 1, "0:00"),
            ("cuma günü kirayı öde", "Kirayı öde", 4, "9:00"),
            ("Kirayı öde cuma", "Kirayı öde", 4, "9:00"),
            ("cumaya kadar rapor", "Rapor", 4, "9:00"),
            ("salı 10:00 ders", "Ders", 1, "10:00"),
            ("cuma akşamı saat yedide yemek", "Yemek", 4, "19:00"),
            ("haftaya salı saat on birde ders", "Ders", 8, "11:00"),
            ("gelecek hafta cuma sınav", "Sınav", 11, "9:00"),
            ("pazar günü kahvaltı", "Kahvaltı", 6, "9:00"),
            ("pazar 11:00 kahvaltı", "Kahvaltı", 6, "11:00"),
            ("öbür gün muayene", "Muayene", 2, "9:00"),
            ("25 Aralık'ta parti", "Parti", 18, "9:00"),
            ("5 Ocak saat 14:00 randevu", "Randevu", 29, "14:00"),
            ("ayın 15'inde fatura", "Fatura", 8, "9:00"),
            ("10 dakika sonra çayı kapat", "Çayı kapat", 0, "14:15"),
            ("yarım saat sonra ara", "Ara", 0, "14:35"),
            ("1,5 saat sonra çık", "Çık", 0, "15:35"),
            ("bir buçuk saat sonra çık", "Çık", 0, "15:35"),
            ("3 gün sonra saat 17:00 yenile", "Yenile", 3, "17:00"),
            ("çöpü at yarın 8'de", "Çöpü at", 1, "8:00"),
            ("beşte çay", "Çay", 0, "17:00"),
            ("3 gibi ara", "Ara", 0, "15:00"),
            ("yarın saat 3 te toplantı", "Toplantı", 1, "15:00"),
            ("bugünkü toplantı 16:00", "Toplantı", 0, "16:00"),
            ("22 Aralık Salı 10:00 sınav", "Sınav", 15, "10:00"),
            ("on beş dakika sonra ara", "Ara", 0, "14:20"),
            ("saat on beşte ara", "Ara", 0, "15:00"),
            ("yarın on ikide toplantı", "Toplantı", 1, "12:00"),
            ("yarın on beşte ders", "Ders", 1, "15:00"),
            ("yirmi üçte uçak", "Uçak", 0, "23:00"),
            ("yarın on buçukta ders", "Ders", 1, "10:30"),
            ("2 saat 30 dakika sonra ara", "Ara", 0, "16:35"),
            ("1 saat 15 dakika sonra ara", "Ara", 0, "15:20"),
            ("saat 5'e çeyrek kala ara", "Ara", 0, "16:45"),
            ("saat 3'e 10 kala çık", "Çık", 0, "14:50"),
            ("saat 5'i çeyrek geçe çık", "Çık", 0, "17:15"),
            ("saat beşi on geçe çık", "Çık", 0, "17:10"),
            ("yarın 1'e çeyrek kala ara", "Ara", 1, "12:45"),
            ("yarın 8.30 ders", "Ders", 1, "8:30"),
            ("yarın 15,30 ders", "Ders", 1, "15:30"),
            ("yarın 9.00 da ders", "Ders", 1, "9:00"),
            ("ayın 3'ünde kira", "Kira", 27, "9:00"),
            ("ayın 16'sında kira", "Kira", 9, "9:00"),
            ("sabahın 5'inde kalk", "Kalk", 1, "5:00"),
            ("akşamın 8'inde ara", "Ara", 0, "20:00"),
            ("gecenin 3'ünde maç", "Maç", 1, "3:00"),
            ("saat sabahın 7'si", "Reminder", 1, "7:00"),
            ("her akşam ilaç iç", "Her akşam ilaç iç", 0, "20:00"),
            ("cuma namazı", "Cuma namazı", 4, "9:00"),
            ("cuma mesajı gönder", "Cuma mesajı gönder", 4, "9:00"),
            ("yarın sabaha karşı uçak", "Uçak", 1, "5:00"),
            ("yarın akşam üstü ara", "Ara", 1, "18:00"),
            ("akşamüstü ara", "Ara", 0, "18:00"),
            ("25 aralık günü parti", "Parti", 18, "9:00"),
            ("3 Mayıs 2027 tarihinde ara", "Ara", 147, "9:00"),
            ("salı günleri spor", "Salı günleri spor", 1, "9:00"),
            ("cumadan önce rapor", "Rapor", 4, "9:00"),
            ("saat 4'ten sonra ara", "Ara", 0, "16:00"),
            ("10dk sonra ara", "Ara", 0, "14:15"),
            ("yarım saate çık", "Çık", 0, "14:35"),
            ("10 dakikaya çık", "Çık", 0, "14:15"),
            ("5 dakika içinde ara", "Ara", 0, "14:10"),
            ("çeyrek saat sonra ara", "Ara", 0, "14:20"),
            ("1 ay sonra kontrol", "Kontrol", 31, "9:00"),
            ("haftaya rapor", "Rapor", 7, "9:00"),
            ("bu hafta sonu temizlik", "Temizlik", 5, "9:00"),
            ("25.12.2026 parti", "Parti", 18, "9:00"),
            ("25/12 parti", "Parti", 18, "9:00"),
            ("25.12 parti", "Parti", 18, "9:00"),
            ("12.12 tarihinde parti", "Parti", 5, "9:00"),
            ("toplantı 15:00-16:00", "Toplantı", 0, "15:00"),
            ("iPhone şarj 18:00", "iPhone şarj", 0, "18:00"),
            ("ilaç 18:00", "İlaç", 0, "18:00"),
            ("yarın", "Reminder", 1, "9:00"),
            ("call mum tomorrow 6pm", "Call mum", 1, "18:00"),
        ] {
            assert_eq!(turkish(text), Ok(is(what, days, time)), "{text}");
        }
        assert_eq!(turkish("bugün 09:00 ders"), Err(Why::Past));
    }

    #[test]
    fn turkish_words_that_are_no_time_stay_words() {
        for (text, what, days, time) in [
            ("yarın 3 ekmek al", "3 ekmek al", 1, "9:00"),
            ("yarın pazar alışverişi", "Pazar alışverişi", 1, "9:00"),
            ("dünkü 15:00 toplantısının notları yarın", "Dünkü 15:00 toplantısının notları", 1, "9:00"),
            ("her cuma 21:00 halı saha", "Her cuma 21:00 halı saha", 4, "21:00"),
            ("yarın 10.50 TL öde", "10.50 TL öde", 1, "9:00"),
        ] {
            assert_eq!(turkish(text), Ok(is(what, days, time)), "{text}");
        }
        for t in ["ekmek al", "pazara git", "pazar alışverişi", "saat al", "2 saat çalış", "3 kişi", "10.50 TL öde", "geçen cuma toplantısı", "sabah namazı vakti", "akşam yemeği hazırla", "Ubuntu 14.04 kur", "on yumurta", "çöpü at", "iki buçuk kilo elma", "cumhuriyet bayramı", "Cuma'yı ara", "onda kalsın", "üçte biri", "bir de süt al", "Cuma Bey'i ara", "gece kremi al", "sabah akşam ilaç al", "yirmi beşte kaldı", "999999999999999999.5 saat sonra", "3-4 ekmek al"] {
            assert_eq!(turkish(t), Err(Why::NoTime), "{t}");
        }
        // In other languages these mean something else.
        assert_eq!(read_in("yarın 15.30", TODAY, now(), Lang::En), Err(Why::NoTime));
    }

    #[test]
    fn nothing_typed_in_turkish_breaks_it() {
        let pieces = ["yarın", "saat", "3'te", "15.30", "'", "on", "bir", "buçuk", "sonra", "gün", "cuma", "pazar", "akşam", "bu", "her", "geçen", "25", "Aralık", "ayın", "15'inde", "haftaya", "gece", "yarısı", "1,5", "kadar", "at", "İ", "é9", "99999999999999999999", "9:5", "tl", "çeyrek", "kala", "geçe", "5'e", "ay", "10dk", "25/12", "15-16", "sabahın", "5'inde", "günleri", "hafta", "sonu"];
        let mut seed = 1218u32;
        for _ in 0..30_000 {
            let mut next = |most: usize| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as usize % most
            };
            let text = (0..next(8)).map(|_| pieces[next(pieces.len())]).collect::<Vec<_>>().join(" ");
            if let Ok((what, at)) = read_in(&text, TODAY, now(), Lang::Tr) {
                assert!(at > now() && !what.contains(GLUE), "{text}: {what}");
            }
        }
    }

    #[test]
    fn full_width_digits_are_digits() {
        assert_eq!(got("开会 １５：３０"), is("开会", 0, "15:30"));
        assert_eq!(got("开会 tomorrow 15：30"), is("开会", 1, "15:30"));
        // What isn't a time stays as it was typed.
        assert_eq!(got("买ＡＢＣ！明天"), is("买ＡＢＣ！", 1, "9:00"));
    }

    #[test]
    fn without_a_time_there_is_none() {
        for t in ["", "call mum", "call mum today", "call 12 people", "at", "in", "25:00", "13pm", "in 0 minutes", "ß 6", "@"] {
            assert_eq!(read(t, TODAY, now()), Err(Why::NoTime), "{t}");
        }
    }
}
