//! Fills a plugin's template with its data.

use std::sync::{Arc, Mutex, OnceLock};

use inkberry_core::Map;
use inkberry_core::data::{CalendarEvent, Calendars, Weather};
use inkberry_core::i18n::{Formats, Locale, Texts, first_weekday, lower, moon, sky_icon, upper};
use inkberry_core::job::{JobRequest, PluginText, page_lang};
use jiff::civil::{Date, Weekday};
use jiff::{Span, Timestamp};
use minijinja::value::{Kwargs, Serde};
use minijinja::{Environment, Error, ErrorKind, Value, context};

use crate::job::{is_small, panel, summary};
use crate::languages::own_layers;
use crate::themes::add_parts;

const FUEL: u64 = 500_000;
/// What Home and the notices have in common: small pieces, and their page on a small panel.
const OWN_PARTS: [(&str, &str); 2] = [
    ("own.html", include_str!("../../own/own.html")),
    ("small.html", include_str!("../../own/small.html")),
];
const MOST_DIGITS: usize = 9;

pub struct Filled {
    /// Or the plain text of a `summary.txt`.
    pub html: String,
    pub problems: Vec<String>,
    /// The page that was filled, from 0.
    pub page: usize,
    /// How many there are, at least 1.
    pub pages: usize,
}

/// Fills the template of `request`; it sees `result` under that name.
pub fn fill(request: &JobRequest, result: &serde_json::Value) -> Result<Filled, String> {
    let (tiles, mut problems) = summary::tiles(request);
    let values = context! {
        title => &request.title,
        data => Serde(&request.data),
        settings => Serde(&request.settings),
        state => Serde(&request.state),
        result => Serde(result),
        now => request.now.to_string(),
        theme => &request.theme,
        view => request.view.as_ref().map_or(Value::UNDEFINED, Value::from), // none would be `None`
        panel => Serde(panel(request)),
        tiles => Serde(tiles),
        is_small => is_small(request),
    };
    let PluginText {
        file,
        template,
        texts,
        ..
    } = &request.plugin;
    let filled = render(
        request,
        &request.locale,
        (file, template),
        texts,
        values,
        Some(request.page),
        FUEL,
    )?;
    problems.extend(filled.problems);
    Ok(Filled { problems, ..filled })
}

/// Fills one file, given by its name and content, with everything that templates can use, in this
/// locale but in the language of these texts. Without `page` it cannot divide a list into pages.
pub(super) fn render(
    request: &JobRequest,
    locale: &Locale,
    (file, template): (&str, &str),
    texts: &[(String, String)],
    values: Value,
    page: Option<usize>,
    fuel: u64,
) -> Result<Filled, String> {
    let page_lang = page_lang(texts, &locale.lang);
    let problems = Arc::default();
    let mut env = Environment::new();
    env.set_fuel(Some(fuel));
    let formats = Formats::new(&own_layers(page_lang), locale)?;
    add_parts(&mut env, &request.theme);
    add_letters(&mut env, page_lang);
    for (name, source) in OWN_PARTS {
        env.add_template(name, source)
            .expect("the parts of Home are tested");
    }
    let today = formats.local_date(request.now);
    add_filters(&mut env, Arc::new(formats), request.now);
    add_days(&mut env, today, first_weekday(locale.region.as_deref()));
    let divided = Arc::default();
    if let Some(page) = page {
        add_pages(&mut env, page, Arc::clone(&divided));
    }
    add_texts(
        &mut env,
        Texts::new(texts)?,
        Arc::clone(&problems),
        request.check,
    );
    let html = env // the ending of the name switches HTML escaping on
        .render_named_str(file, template, values)
        .map_err(|error| explain(&error, file, request.check))?;
    let problems = std::mem::take(&mut *problems.lock().unwrap());
    let &(page, pages) = divided.get().unwrap_or(&(0, 1));
    Ok(Filled {
        html,
        problems,
        page,
        pages,
    })
}

/// A mistake can lie in a part, too: `error` names it. `file` is for one that names nothing. The
/// detail may quote a setting, and only `check` may show one.
fn explain(error: &Error, file: &str, check: bool) -> String {
    if error.kind() == ErrorKind::OutOfFuel {
        return "the template does too much work".to_owned();
    }
    let (name, line) = (error.name().unwrap_or(file), error.line().unwrap_or(1));
    match error.detail().filter(|_| check) {
        Some(detail) => format!("{name}, line {line}: {}: {detail}", error.kind()),
        None => format!("{name}, line {line}: {}", error.kind()),
    }
}

/// Capital and small letters by the rules of the language, in place of the filters of MiniJinja.
fn add_letters(env: &mut Environment, lang: &str) {
    fn capitalize(text: &str, lang: &str) -> String {
        let end = text.chars().next().map_or(0, char::len_utf8);
        let (first, rest) = text.split_at(end);
        upper(first, lang) + &lower(rest, lang)
    }
    let own = lang.to_owned();
    env.add_filter("upper", move |text: &str| upper(text, &own));
    let own = lang.to_owned();
    env.add_filter("lower", move |text: &str| lower(text, &own));
    let own = lang.to_owned();
    env.add_filter("capitalize", move |text: &str| capitalize(text, &own));
}

fn add_filters(env: &mut Environment, formats: Arc<Formats>, now: Timestamp) {
    let f = Arc::clone(&formats);
    env.add_filter("time", move |value: Option<&str>| {
        or_dash(value, |text| Ok(f.time(parse_time(text)?)))
    });
    let f = Arc::clone(&formats);
    env.add_filter("date", move |value: Option<&str>, style: &str| {
        or_dash(value, |text| {
            let date = parse_date(text, &f)?;
            match style {
                "full" => Ok(f.full_date(date)),
                "short" => Ok(f.short_date(date)),
                "long" => Ok(f.long_date(date)),
                "weekday" => Ok(f.weekday(date)),
                "weekday_long" => Ok(f.weekday_long(date)),
                "day" => Ok(date.day().to_string()),
                "month" => Ok(f.month(date)),
                "day_month" => Ok(f.day_month(date)),
                "month_year" => Ok(f.month_year(date)),
                "long_year" => Ok(f.date_with_year(date)),
                "iso" => Ok(date.to_string()),
                _ => Err(wrong(format!("no date style is called `{style}`"))),
            }
        })
    });
    let f = Arc::clone(&formats);
    env.add_filter("number", move |value: Option<f64>, digits: usize| {
        if digits > MOST_DIGITS {
            return Err(wrong(format!("at most {MOST_DIGITS} digits, not {digits}")));
        }
        or_dash(value, |value| Ok(f.number(value, digits)))
    });
    let f = Arc::clone(&formats);
    env.add_filter("degrees", move |value: Option<f64>| {
        or_dash(value, |celsius| Ok(f.degrees(celsius)))
    });
    let f = Arc::clone(&formats);
    env.add_filter("speed", move |value: Option<f64>, unit: Option<&str>| {
        or_dash(value, |kmh| {
            let unit = unit.unwrap_or("units");
            let speed = f.speed(kmh, unit);
            speed.ok_or_else(|| wrong(format!("no unit of speed is called `{unit}`")))
        })
    });
    type Write = fn(&Formats, f64) -> String;
    let measures: [(&str, Write); 5] = [
        ("rain", Formats::rain),
        ("distance", Formats::distance),
        ("pressure", Formats::pressure),
        ("wind_word", Formats::wind_word),
        ("uv_word", Formats::uv_word),
    ];
    for (name, write) in measures {
        let f = Arc::clone(&formats);
        env.add_filter(name, move |value: Option<f64>| {
            or_dash(value, |value| Ok(write(&f, value)))
        });
    }
    env.add_filter("moon", |time: &str| {
        let (lit, grows) = moon(parse_time(time)?);
        Ok::<_, Error>(context! { lit, grows })
    });
    let f = Arc::clone(&formats);
    env.add_filter("compass", move |value: Option<f64>| {
        or_dash(value, |degrees| Ok(f.compass(degrees)))
    });
    env.add_filter("sky_icon", sky_icon);
    let f = Arc::clone(&formats);
    env.add_filter("listed", move |items: Option<Vec<String>>| {
        f.list(&items.unwrap_or_default())
    });
    let f = Arc::clone(&formats);
    env.add_filter("sky", move |code: u8| f.sky(code));
    let f = Arc::clone(&formats);
    env.add_filter("headline", move |weather: Value| {
        Ok::<_, Error>(f.headline(&read_weather(weather)?, now))
    });
    let f = Arc::clone(&formats);
    env.add_filter("low_tonight", move |weather: Value| {
        Ok::<_, Error>(f.low_tonight(&read_weather(weather)?, now))
    });
    let f = Arc::clone(&formats);
    env.add_filter("icon_today", move |weather: Value| {
        Ok::<_, Error>(f.icon_today(&read_weather(weather)?, now))
    });
    env.add_filter("only", only);
    let today = formats.local_date(now);
    let f = Arc::clone(&formats);
    env.add_filter("days_until", move |value: Option<&str>| {
        let date = value.filter(|text| !text.is_empty());
        let date = date.map(|text| parse_date(text, &f)).transpose()?;
        Ok::<_, Error>(date.map(|date| (date - today).get_days()))
    });
    let f = Arc::clone(&formats);
    env.add_filter("event_day", move |event: Value| {
        Ok::<_, Error>(f.event_day(&read_event(event)?, today))
    });
    env.add_filter("event_time", move |event: Value, day: Option<&str>| {
        let day = day.map_or(Ok(today), |day| parse_date(day, &formats))?;
        Ok::<_, Error>(formats.event_time(&read_event(event)?, day))
    });
}

/// The calendars that a setting chooses. Without data there are none.
fn only(calendars: Option<Value>, names: Option<Vec<String>>) -> Result<Value, Error> {
    let calendars = calendars.map(|its| {
        let its = serde_json::to_value(its).and_then(serde_json::from_value::<Calendars>);
        its.map_err(|error| wrong(format!("these are no calendars: {error}")))
    });
    let calendars = calendars.transpose()?.unwrap_or_default();
    let calendars = calendars.only(&names.unwrap_or_default());
    Ok(Serde(calendars).into())
}

/// Adds `day(n)` and `month(n)`, which count from today and from this month.
fn add_days(env: &mut Environment, today: Date, begin: Weekday) {
    env.add_function("day", move |days: i64| {
        Ok::<_, Error>(later(today, Span::new().try_days(days))?.to_string())
    });
    env.add_function("month", move |months: i64| {
        let first = later(today.first_of_month(), Span::new().try_months(months))?;
        let before = i64::from(first.weekday().since(begin));
        let weeks = (before + i64::from(first.days_in_month()) + 6) / 7;
        let day = |n| Ok(later(first, Span::new().try_days(n - before))?.to_string());
        let week = |week| (0..7).map(|n| day(7 * week + n)).collect();
        let weeks = (0..weeks).map(week);
        let weeks = weeks.collect::<Result<Vec<Vec<String>>, Error>>()?;
        Ok::<_, Error>(context! { first => first.to_string(), weeks })
    });
}

fn later(date: Date, by: Result<Span, jiff::Error>) -> Result<Date, Error> {
    by.and_then(|by| date.checked_add(by))
        .map_err(|error| wrong(error.to_string()))
}

/// Adds `paged(list, size)`, which gives the rows of `page`, or of the last page if there are not so
/// many, and notes in `divided` which one it is and how many there are.
fn add_pages(env: &mut Environment, page: usize, divided: Arc<OnceLock<(usize, usize)>>) {
    env.add_function("paged", move |list: Value, size: usize| {
        if size == 0 {
            return Err(wrong("a page has at least one row".to_owned()));
        }
        let list: Vec<Value> = list.try_iter()?.collect();
        let pages = list.len().div_ceil(size).max(1);
        let page = page.min(pages - 1);
        divided
            .set((page, pages))
            .map_err(|_| wrong("a template calls `paged` only once".to_owned()))?;
        let rows = list.chunks(size).nth(page).unwrap_or_default();
        Ok(context! { rows, page => page + 1, pages })
    });
}

/// Null and undefined arrive as `None`.
fn or_dash<T>(
    value: Option<T>,
    format: impl FnOnce(T) -> Result<String, Error>,
) -> Result<String, Error> {
    value.map_or_else(|| Ok("–".to_owned()), format)
}

fn parse_time(text: &str) -> Result<Timestamp, Error> {
    text.parse()
        .map_err(|_| wrong(format!("`{text}` is not a time")))
}

fn parse_date(text: &str, formats: &Formats) -> Result<Date, Error> {
    if let Ok(time) = text.parse() {
        return Ok(formats.local_date(time));
    }
    text.parse()
        .map_err(|_| wrong(format!("`{text}` is not a date or a time")))
}

fn read_weather(weather: Value) -> Result<Weather, Error> {
    let weather = serde_json::to_value(weather).and_then(serde_json::from_value);
    weather.map_err(|error| wrong(format!("this is no weather: {error}")))
}

fn read_event(event: Value) -> Result<CalendarEvent, Error> {
    let event = serde_json::to_value(event).and_then(serde_json::from_value);
    event.map_err(|error| wrong(format!("this is no event: {error}")))
}

fn wrong(detail: String) -> Error {
    Error::new(ErrorKind::InvalidOperation, detail)
}

/// Adds `t(key, …)`, which gives an unknown key back and notes it in `problems`, with `check` by
/// its name.
fn add_texts(env: &mut Environment, texts: Texts, problems: Arc<Mutex<Vec<String>>>, check: bool) {
    env.add_function("t", move |key: &str, vars: Kwargs| {
        let text = texts.get(key, &json(&vars)?);
        Ok::<_, Error>(text.unwrap_or_else(|| {
            let problem = if check {
                format!("missing text: {key}")
            } else {
                "missing text".to_owned()
            };
            let mut problems = problems.lock().unwrap();
            if !problems.contains(&problem) {
                problems.push(problem);
            }
            key.to_owned()
        }))
    });
}

pub(crate) fn json(vars: &Kwargs) -> Result<Map, Error> {
    vars.args()
        .map(|name| {
            let value: Value = vars.get(name)?;
            let value = serde_json::to_value(value).map_err(|error| wrong(error.to_string()))?;
            Ok((name.to_owned(), value))
        })
        .collect()
}
