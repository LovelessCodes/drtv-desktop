//! DR's dates, in the shape a viewer reads them.
//!
//! The same fact arrives in two shapes, and both are strings. `customFields.AvailableFrom` is an ISO
//! timestamp — `"2015-10-12T18:45:42.9600000Z"`. `customFields.ContextualTitleExtraDetails` is DR's
//! own display copy — `"12. OKT 2015 | 43M"`, the date and the runtime, in that order.
//!
//! **The copy wins where it exists**, because it is what DR prints: it is already in Copenhagen's
//! calendar, while the ISO stamp is UTC. An episode that goes out at 00:05 local is 23:05 of the
//! *previous* day in UTC, and the ISO date would name a day the viewer never saw. The ISO stamp is
//! the fallback for the items whose copy has no date in it.

/// Danish month abbreviations. `maj` is the one month DR does not abbreviate with a full stop.
const MONTHS: [&str; 12] =
    ["jan.", "feb.", "mar.", "apr.", "maj", "jun.", "jul.", "aug.", "sep.", "okt.", "nov.", "dec."];

/// DR's display copy → `"12. okt. 2015"`.
///
/// `None` unless the segment before the `|` is a bare date: the field also carries runtime-only copy
/// (`"1T 32M"`) and month-less strings, and a kicker that guesses is worse than one that stays
/// quiet.
pub fn from_copy(copy: &str) -> Option<String> {
    let head = copy.split('|').next()?.trim();
    let mut parts = head.split_whitespace();
    let day = parts.next()?.strip_suffix('.')?.parse::<u32>().ok()?;
    let month = month(parts.next()?)?;
    let year = parts.next()?.parse::<i64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    format(year, month, day)
}

/// An ISO timestamp's date part → `"12. okt. 2015"`. See the module note on UTC.
pub fn from_iso(iso: &str) -> Option<String> {
    let mut parts = iso.split(['T', ' ']).next()?.split('-');
    let year = parts.next()?.parse::<i64>().ok()?;
    let month = parts.next()?.parse::<u32>().ok()?;
    let day = parts.next()?.parse::<u32>().ok()?;
    format(year, month, day)
}

/// The year a date names, whichever shape it arrived in. A bare `"2015"` is already an answer.
pub fn year(text: &str) -> Option<i64> {
    if let Ok(year) = text.trim().parse::<i64>() {
        return (1000..=9999).contains(&year).then_some(year);
    }
    let year = from_iso(text)?;
    year.rsplit(' ').next()?.parse().ok()
}

/// A three-letter month abbreviation, in either case, as a month number.
fn month(abbr: &str) -> Option<u32> {
    let abbr = abbr.to_lowercase();
    let index = MONTHS.iter().position(|m| m.trim_end_matches('.') == abbr)?;
    Some(index as u32 + 1)
}

/// The years a run of dates covers — `"2015"`, or `"2015-2016"` when it crosses New Year. Empty
/// when there is nothing to cover, which is what makes a caller fall back rather than print `"-"`.
pub fn span(years: impl IntoIterator<Item = i64>) -> String {
    let (mut first, mut last) = (i64::MAX, i64::MIN);
    for year in years {
        first = first.min(year);
        last = last.max(year);
    }
    match (first, last) {
        (first, last) if first > last => String::new(),
        (first, last) if first == last => first.to_string(),
        (first, last) => format!("{first}-{last}"),
    }
}

fn format(year: i64, month: u32, day: u32) -> Option<String> {
    let name = MONTHS.get(usize::try_from(month).ok()?.checked_sub(1)?)?;
    (1..=31).contains(&day).then(|| format!("{day}. {name} {year}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dr_prints_a_date_the_way_a_dane_reads_it() {
        assert_eq!(from_copy("12. OKT 2015 | 43M").as_deref(), Some("12. okt. 2015"));
        assert_eq!(from_copy("1. JAN 2026 | 51M").as_deref(), Some("1. jan. 2026"));
        assert_eq!(from_copy("2. NOV 2015").as_deref(), Some("2. nov. 2015"));
    }

    /// DR's copy is not always a date. `ContextualTitleExtraDetails` carries runtime-only copy for
    /// films, and a kicker that turns `"1T 32M"` into a date would be inventing one.
    #[test]
    fn copy_that_is_not_a_date_is_not_one() {
        assert_eq!(from_copy("1T 32M"), None);
        assert_eq!(from_copy("12. OKT | 43M"), None);
        assert_eq!(from_copy("SÆSON 3 EPISODE 1"), None);
        assert_eq!(from_copy(""), None);
    }

    #[test]
    fn an_iso_timestamp_gives_the_same_shape() {
        assert_eq!(from_iso("2015-10-12T18:45:42.9600000Z").as_deref(), Some("12. okt. 2015"));
        assert_eq!(from_iso("2026-01-01T00:00:00Z").as_deref(), Some("1. jan. 2026"));
        assert_eq!(from_iso("nonsense"), None);
        assert_eq!(from_iso("2015-13-12T00:00:00Z"), None, "no thirteenth month");
    }

    #[test]
    fn every_month_has_its_danish_name() {
        let names: Vec<String> = (1..=12)
            .map(|m| from_iso(&format!("2026-{m:02}-15T12:00:00Z")).expect("date"))
            .collect();
        assert_eq!(
            names,
            [
                "15. jan. 2026",
                "15. feb. 2026",
                "15. mar. 2026",
                "15. apr. 2026",
                "15. maj 2026",
                "15. jun. 2026",
                "15. jul. 2026",
                "15. aug. 2026",
                "15. sep. 2026",
                "15. okt. 2026",
                "15. nov. 2026",
                "15. dec. 2026",
            ]
        );
    }

    #[test]
    fn a_year_is_a_year_however_it_is_written() {
        assert_eq!(year("2015"), Some(2015));
        assert_eq!(year("2015-10-12T18:45:42.9600000Z"), Some(2015));
        assert_eq!(year("SÆSON 3"), None);
        assert_eq!(year("12"), None, "a two-digit number is not a year");
    }

    /// A season of *Klassen* runs from December into January, and one year cannot say that.
    #[test]
    fn a_run_of_dates_collapses_to_the_years_it_touches() {
        assert_eq!(span([2015, 2015, 2015]), "2015");
        assert_eq!(span([2018, 2017, 2018]), "2017-2018");
        assert_eq!(span([2020]), "2020");
        assert_eq!(span([]), "", "nothing to cover is not '0-0'");
    }
}
