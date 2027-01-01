//! Public and school holidays as a calendar.
//!
//! OpenHolidays has them with names in several languages, but only for some countries of Europe and
//! not always for the next year. Nager.Date has the public holidays of all others.

use std::sync::Mutex;

use inkberry_core::data::{CalendarEvent, Calendars};
use inkberry_core::manifest::Format;
use inkberry_core::settings::Holidays;
use jiff::ToSpan;
use jiff::civil::Date;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::calendars::Around;
use super::ical::{Broken, DAYS, Fault, unanswered};
use super::{Fetch, FetchRequest, LARGEST, Site, escape_all};
use crate::languages::base;
use crate::web::live::lock;

pub const OPEN: &str = "https://openholidaysapi.org";
const NAGER: &str = "https://nagerholidays.com/api/v3";

/// All whose public holidays are known, by their two letters.
pub const COUNTRIES: &str = "AD AG AI AL AM AO AR AT AU AW AX BA BB BD BE BF BG BH BI BJ BL BM BO BQ BR BS BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG ER ES ET FI FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GT GW GY HK HN HR HT HU ID IE IM IQ IS IT JE JM JP KE KH KI KM KN KR KY KZ LC LI LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MN MP MQ MR MS MT MW MX MZ NA NC NE NF NG NI NL NO NR NU NZ PA PE PF PG PH PL PM PN PR PT PW PY RO RS RU RW SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TG TK TN TO TR TT TV TZ UA UG US UY UZ VA VC VE VG VI VN VU WF WS YE ZA ZM ZW";

/// Those of OpenHolidays. `r`: their regions have days of their own. `p`: so do parts of these. `s`:
/// it knows the school holidays too.
const OPEN_COUNTRIES: [(&str, &str); 36] = [
    ("AD", "s"),
    ("AL", ""),
    ("AT", "rs"),
    ("BE", "rs"),
    ("BG", ""),
    ("BR", ""),
    ("BY", ""),
    ("CH", "rs"),
    ("CZ", "rps"),
    ("DE", "rps"),
    ("EE", "s"),
    ("ES", "r"),
    ("FR", "rps"),
    ("HR", ""),
    ("HU", ""),
    ("IE", ""),
    ("IT", "rp"),
    ("LI", "s"),
    ("LT", "s"),
    ("LU", "s"),
    ("LV", ""),
    ("MC", ""),
    ("MD", ""),
    ("MT", ""),
    ("MX", ""),
    ("NL", "rs"),
    ("PL", "rs"),
    ("PT", "s"),
    ("RO", ""),
    ("RS", ""),
    ("SE", ""),
    ("SI", ""),
    ("SK", "rs"),
    ("SM", ""),
    ("VA", ""),
    ("ZA", "s"),
];

/// Regions of other countries, where Nager.Date gives only their letters.
const REGIONS: [(&str, &[(&str, &str)]); 5] = [
    (
        "AU",
        &[
            ("ACT", "Australian Capital Territory"),
            ("NSW", "New South Wales"),
            ("NT", "Northern Territory"),
            ("QLD", "Queensland"),
            ("SA", "South Australia"),
            ("TAS", "Tasmania"),
            ("VIC", "Victoria"),
            ("WA", "Western Australia"),
        ],
    ),
    (
        "CA",
        &[
            ("AB", "Alberta"),
            ("BC", "British Columbia"),
            ("MB", "Manitoba"),
            ("NB", "New Brunswick"),
            ("NL", "Newfoundland and Labrador"),
            ("NT", "Northwest Territories"),
            ("NS", "Nova Scotia"),
            ("NU", "Nunavut"),
            ("ON", "Ontario"),
            ("PE", "Prince Edward Island"),
            ("QC", "Quebec"),
            ("SK", "Saskatchewan"),
            ("YT", "Yukon"),
        ],
    ),
    (
        "GB",
        &[
            ("ENG", "England"),
            ("NIR", "Northern Ireland"),
            ("SCT", "Scotland"),
            ("WLS", "Wales"),
        ],
    ),
    (
        "NZ",
        &[
            ("AUK", "Auckland"),
            ("BOP", "Bay of Plenty"),
            ("CAN", "Canterbury"),
            ("CIT", "Chatham Islands"),
            ("GIS", "Gisborne"),
            ("HKB", "Hawke’s Bay"),
            ("MWT", "Manawatū-Whanganui"),
            ("MBH", "Marlborough"),
            ("NSN", "Nelson"),
            ("NTL", "Northland"),
            ("OTA", "Otago"),
            ("STL", "Southland"),
            ("TKI", "Taranaki"),
            ("WKO", "Waikato"),
            ("WGN", "Wellington"),
            ("WTC", "West Coast"),
        ],
    ),
    (
        "US",
        &[
            ("AL", "Alabama"),
            ("AK", "Alaska"),
            ("AZ", "Arizona"),
            ("AR", "Arkansas"),
            ("CA", "California"),
            ("CO", "Colorado"),
            ("CT", "Connecticut"),
            ("DE", "Delaware"),
            ("FL", "Florida"),
            ("GA", "Georgia"),
            ("HI", "Hawaii"),
            ("ID", "Idaho"),
            ("IL", "Illinois"),
            ("IN", "Indiana"),
            ("IA", "Iowa"),
            ("KS", "Kansas"),
            ("KY", "Kentucky"),
            ("LA", "Louisiana"),
            ("ME", "Maine"),
            ("MD", "Maryland"),
            ("MA", "Massachusetts"),
            ("MI", "Michigan"),
            ("MN", "Minnesota"),
            ("MS", "Mississippi"),
            ("MO", "Missouri"),
            ("MT", "Montana"),
            ("NE", "Nebraska"),
            ("NV", "Nevada"),
            ("NH", "New Hampshire"),
            ("NJ", "New Jersey"),
            ("NM", "New Mexico"),
            ("NY", "New York"),
            ("NC", "North Carolina"),
            ("ND", "North Dakota"),
            ("OH", "Ohio"),
            ("OK", "Oklahoma"),
            ("OR", "Oregon"),
            ("PA", "Pennsylvania"),
            ("RI", "Rhode Island"),
            ("SC", "South Carolina"),
            ("SD", "South Dakota"),
            ("TN", "Tennessee"),
            ("TX", "Texas"),
            ("UT", "Utah"),
            ("VT", "Vermont"),
            ("VA", "Virginia"),
            ("WA", "Washington"),
            ("WV", "West Virginia"),
            ("WI", "Wisconsin"),
            ("WY", "Wyoming"),
        ],
    ),
];

/// Nager.Date writes each name in English and in a language of the country. These are the countries
/// where that is the one of the panel.
const OWN_NAMES: [(&str, &str); 10] = [
    ("de", "AT CH DE LI"),
    (
        "es",
        "AR BO CL CO CR CU DO EC ES GT HN MX NI PA PE PY SV UY VE",
    ),
    ("fr", "FR MC"),
    ("it", "IT SM"),
    ("nl", "NL"),
    ("pl", "PL"),
    ("pt", "BR PT"),
    ("ru", "RU"),
    ("tr", "TR"),
    ("zh", "CN"),
];
/// With fewer public holidays in the coming year OpenHolidays does not know that year yet.
const ENOUGH: usize = 3;

/// What somebody can choose in a country.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// For `Holidays::region`.
    pub code: Option<String>,
    /// For `Holidays::group`.
    pub group: Option<String>,
    pub name: String,
}

/// The holidays that were loaded today. They hardly ever change, and both services are free.
#[derive(Default)]
pub struct Known(Mutex<Vec<Loaded>>);

/// On which day and in which language.
type Loaded = (Date, String, Holidays, Vec<CalendarEvent>);

fn knows(country: &str, what: char) -> bool {
    let mut countries = OPEN_COUNTRIES.iter();
    countries.any(|(code, knows)| *code == country && knows.contains(what))
}

/// Whether the school holidays of a country are known.
pub fn has_schools(country: &str) -> bool {
    knows(country, 's')
}

/// The regions of a country that have days of their own.
pub fn regions(fetch: &dyn Fetch, country: &str, lang: &str) -> Result<Vec<Region>, Fault> {
    if let Some((_, regions)) = REGIONS.iter().find(|(code, _)| *code == country) {
        let regions = regions.iter().map(|(code, name)| Region {
            code: Some(format!("{country}-{code}")),
            group: None,
            name: (*name).to_owned(),
        });
        return Ok(regions.collect());
    }
    if !knows(country, 'r') {
        return Ok(Vec::new());
    }
    let ask = |what: &str| {
        let url = format!("{OPEN}/{what}?countryIsoCode={country}");
        load::<Vec<Named>>(fetch, url).map_err(|(fault, _)| fault)
    };
    let (all, groups) = (ask("Subdivisions")?, ask("Groups")?);
    let is_within = |code: &str, of: &Named| code.starts_with(&format!("{}-", of.code));
    let alone = groups
        .iter()
        .filter(|group| !all.iter().any(|its| is_within(&group.code, its)));
    // Whole countries divide their schools like this, and have no other days of regions.
    let alone: Vec<_> = alone
        .map(|group| Region {
            code: None,
            group: Some(group.code.clone()),
            name: group.name(lang),
        })
        .collect();
    if !alone.is_empty() {
        return Ok(alone);
    }
    let mut regions = Vec::new();
    for its in &all {
        let name = its.name(lang);
        let region = |group: Option<&Named>| Region {
            code: Some(its.code.clone()),
            group: group.map(|group| group.code.clone()),
            name: match group {
                Some(group) => format!("{name}: {}", group.name(lang)),
                None => name.clone(),
            },
        };
        let groups = groups.iter().filter(|group| is_within(&group.code, its));
        let of_groups: Vec<_> = groups.map(|group| region(Some(group))).collect();
        match of_groups.is_empty() {
            true => regions.push(region(None)),
            false => regions.extend(of_groups),
        }
        let parts = its.children.iter().filter(|_| knows(country, 'p'));
        regions.extend(parts.map(|part| Region {
            code: Some(part.code.clone()),
            group: None,
            name: format!("{name}: {}", part.name(lang)),
        }));
    }
    regions.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(regions)
}

/// The holidays of the next days, as events for the whole day.
pub(super) fn coming(
    around: &Around,
    wanted: &Holidays,
    calendar: &str,
) -> Result<Vec<CalendarEvent>, Broken> {
    let today = around.place.to_datetime(around.now).date();
    let key = (today, around.lang.to_owned());
    let known = {
        let kept = &mut *lock(&around.kept.0);
        kept.retain(|(day, lang, ..)| (day, lang) == (&key.0, &key.1));
        let mut kept = kept.iter();
        kept.find(|its| its.2 == *wanted).map(|its| its.3.clone())
    };
    let mut events = match known {
        Some(events) => events,
        None => {
            let events = load_all(around, wanted, today)?;
            let its = (key.0, key.1, wanted.clone(), events.clone());
            lock(&around.kept.0).push(its);
            events
        }
    };
    for event in &mut events {
        calendar.clone_into(&mut event.calendar);
    }
    Ok(Calendars::new(vec![(calendar.to_owned(), Some(events))]).events)
}

fn load_all(around: &Around, wanted: &Holidays, today: Date) -> Result<Vec<CalendarEvent>, Broken> {
    let Holidays {
        country,
        region,
        group,
        school,
    } = wanted;
    let end = today.saturating_add(DAYS.days());
    let ask = |what: &str, place: Option<(&str, &String)>| {
        let place = place.map(|(key, code)| format!("&{key}={}", escape_all(code)));
        // A whole year shows whether it is known at all.
        let url = format!(
            "{OPEN}/{what}?countryIsoCode={}&validFrom={today}&validTo={}{}",
            escape_all(country),
            today.saturating_add(1.year()),
            place.unwrap_or_default()
        );
        load::<Vec<Day>>(around.fetch, url)
    };
    let in_region = region.as_ref().map(|code| ("subdivisionCode", code));
    let in_group = group.as_ref().map(|code| ("groupCode", code));

    let mut days = Vec::new();
    let mut is_known = false;
    if OPEN_COUNTRIES.iter().any(|(code, _)| code == country) {
        let mut public = ask("PublicHolidays", in_region)?;
        public.retain(|day| day.kind == "Public" && day.is_in(region.as_deref()));
        is_known = public.len() >= ENOUGH;
        if is_known {
            days.extend(public); // or the other service has all of them, under its own names
        }
        if *school && has_schools(country) {
            let place = in_group.or(in_region);
            let mut schools = ask("SchoolHolidays", place)?;
            schools.retain(|day| day.kind == "School" && (day.nationwide || place.is_some()));
            days.extend(schools);
        }
    }
    let days = days.into_iter().map(|day| {
        let name = one_of(&day.name, around.lang);
        (day.start_date, day.end_date, name)
    });
    let mut days: Vec<_> = days.collect();
    if !is_known {
        for year in today.year()..=end.year() {
            let url = format!("{NAGER}/PublicHolidays/{year}/{}", escape_all(country));
            let its: Vec<OtherDay> = load(around.fetch, url)?;
            days.extend(others(its, region.as_deref(), country, around.lang));
        }
    }
    days.retain(|(first, last, _)| *first < end && *last >= today);
    days.sort();
    days.dedup();
    let days = days.into_iter().map(|(first, last, title)| CalendarEvent {
        calendar: String::new(),
        title,
        location: None,
        first,
        last,
        start: None,
        end: None,
    });
    Ok(days.collect())
}

/// The public holidays among those of Nager.Date.
fn others(
    mut days: Vec<OtherDay>,
    region: Option<&str>,
    country: &str,
    lang: &str,
) -> Vec<(Date, Date, String)> {
    days.retain(|day| day.types.iter().any(|kind| kind == "Public"));
    // In Great Britain a day of the whole country names all of its parts.
    let mut parts: Vec<_> = days
        .iter()
        .flat_map(|day| day.counties.clone())
        .flatten()
        .collect();
    parts.sort();
    parts.dedup();
    let is_here = |day: &OtherDay| match &day.counties {
        Some(counties) => {
            day.global
                || counties.len() == parts.len()
                || region.is_some_and(|region| counties.iter().any(|its| is_part(region, its)))
        }
        None => true,
    };
    let mut own = OWN_NAMES.iter();
    let is_own = own.any(|(its, countries)| *its == base(lang) && countries.contains(country));
    let days = days.into_iter().filter(is_here).map(|day| {
        let name = if is_own { day.local_name } else { day.name };
        (day.date, day.date, name.replace(" (Tentative Date)", ""))
    });
    days.collect()
}

/// Whether `code` is this region or a part of it, like "DE-BY-AU" of "DE-BY".
fn is_part(code: &str, region: &str) -> bool {
    let rest = code.strip_prefix(region);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

fn load<T: DeserializeOwned>(fetch: &dyn Fetch, url: String) -> Result<T, Broken> {
    let site = Site::of(&url).map_err(|text| (Fault::NoAnswer, text))?;
    let whence = site.host.clone();
    let request = FetchRequest {
        url,
        sites: vec![site],
        at_home: Vec::new(),
        format: Format::Json,
        largest: LARGEST,
    };
    let answer = fetch.fetch(&request).map_err(unanswered)?;
    serde_json::from_slice(&answer)
        .map_err(|error| (Fault::NotACalendar, format!("{whence}: {error}")))
}

#[derive(Deserialize)]
struct Text {
    language: String,
    text: String,
}

/// In the language of the panel, else in English, else in whatever there is.
fn one_of(names: &[Text], lang: &str) -> String {
    let of = |lang: &str| {
        let mut names = names.iter();
        names.find(|its| its.language.eq_ignore_ascii_case(lang))
    };
    let name = of(base(lang)).or_else(|| of("en")).or(names.first());
    name.map(|its| its.text.clone()).unwrap_or_default()
}

/// A region or a group of schools.
#[derive(Deserialize)]
struct Named {
    code: String,
    name: Vec<Text>,
    #[serde(default)]
    children: Vec<Named>,
}

impl Named {
    fn name(&self, lang: &str) -> String {
        one_of(&self.name, lang)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Day {
    start_date: Date,
    end_date: Date,
    #[serde(rename = "type")]
    kind: String,
    name: Vec<Text>,
    nationwide: bool,
    #[serde(default)]
    subdivisions: Vec<Code>,
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

impl Day {
    /// Whether all of a region has it. The service also names what only a town in it has.
    fn is_in(&self, region: Option<&str>) -> bool {
        let mut codes = self.subdivisions.iter();
        let is_its = region.is_some_and(|region| codes.any(|its| is_part(region, &its.code)));
        self.nationwide || is_its
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OtherDay {
    date: Date,
    local_name: String,
    name: String,
    global: bool,
    counties: Option<Vec<String>>,
    types: Vec<String>,
}
