//! The pages for plugins by other people, and the page of the whole list.
//!
//! What a stranger has written goes through `short` or the functions of `Plugin`, so nothing of it
//! breaks a page. Only the addresses of sources stand there whole: the manifest takes no long ones and
//! none with a letter that nobody sees.

mod told;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use inkberry_core::data::Shared;
use inkberry_core::i18n::{by_letters, lower};
use inkberry_core::manifest::Category;
use inkberry_core::rights::{Asks, Key, Rights};
use jiff::civil::Date;
use minijinja::value::Value;
use minijinja::{HtmlEscape, context};
use serde_json::json;

use super::form::Form;
use super::plugins::sample;
use super::{Visit, text};
use crate::fetch::escape_all;
use crate::job::confine::CONFINES;
use crate::languages::base;
use crate::others::{
    Entry, Fault, Follow, From, Host, List, MINUTES, Offer, Place, Seen, Source, Staged, Why,
};
use crate::plugins::{LONGEST_ABOUT, LONGEST_NAME, Plugin, cut, tidy};
use crate::release::own_version;
use crate::web::site::State;

pub(super) const TEMPLATES: &[(&str, &str)] = &[
    ("give.html", include_str!("../../../pages/give.html")),
    ("rights.html", include_str!("../../../pages/rights.html")),
    ("entries.html", include_str!("../../../pages/entries.html")),
];

/// Pages that are seldom opened. All of `TEMPLATES` stays in memory, these are read when needed.
pub(super) const SELDOM: &[(&str, &str)] = &[
    ("install.html", include_str!("../../../pages/install.html")),
    ("reading.html", include_str!("../../../pages/reading.html")),
    ("several.html", include_str!("../../../pages/several.html")),
    ("stopped.html", include_str!("../../../pages/stopped.html")),
    ("before.html", include_str!("../../../pages/before.html")),
    ("origin.html", include_str!("../../../pages/origin.html")),
    ("catalog.html", include_str!("../../../pages/catalog.html")),
];

/// The entries of the list on the page "Plugins", and on a page of the whole list.
const FEW: usize = 6;
const MANY: usize = 30;
/// The most letters that a search reads.
const LONGEST_SEARCH: usize = 100;
/// The most letters of a mistake in a plugin.
const LONGEST_MISTAKE: usize = 500;

/// A check that is running or has found something, for the pages that lead to it.
#[derive(Clone)]
pub struct Check {
    pub token: String,
    /// Like `github.com/mila-example/inkberry-rates`; empty for a file.
    pub from: String,
    /// The page from which it was started.
    pub up: String,
    /// None: the panel is still reading.
    pub staged: Option<Arc<Staged>>,
}

/// What can be checked without a link or a file from somebody.
#[derive(Clone)]
pub(crate) enum Own {
    /// An entry of the list. `back`: the page on which it stood.
    Listed {
        id: String,
        back: String,
        /// The files that the card was about.
        sha256: String,
    },
    /// What the place of this installed plugin has now.
    Newer(String),
}

impl Own {
    pub fn up(&self) -> &str {
        match self {
            Own::Listed { back, .. } => back,
            Own::Newer(_) => "/plugins",
        }
    }
}

/// What stands in the forms for a link or a file, and why the last one was not taken.
#[derive(Default)]
pub(crate) struct Given<'a> {
    pub fault: Option<&'a Fault>,
    pub pasted: &'a str,
    /// The fault is one of the file.
    pub is_file: bool,
}

/// The page on which one agrees to a plugin.
pub struct Before<'a> {
    pub check: &'a Check,
    pub offer: usize,
    /// Whether it has a picture, or why it cannot be drawn.
    pub drawn: Result<bool, Fault>,
    /// Why the last press did not install it.
    pub refused: Option<&'a Fault>,
    /// Whether this computer shuts plugins in.
    pub confines: bool,
}

pub(crate) fn address(id: &str) -> String {
    format!("/origin/{}", escape_all(id))
}

/// The host, the repository and the folder.
pub(crate) fn place_name(place: &Place) -> String {
    short(&place.to_string(), LONGEST_ABOUT)
}

pub(crate) fn source_name(source: &Source) -> String {
    match &source.from {
        From::Link { place, .. } => place_name(place),
        From::File { name } => short(name, LONGEST_ABOUT),
    }
}

/// Whether both have the same files from the same place. One file is like another.
pub(crate) fn is_same(one: &Source, other: &Source) -> bool {
    one.sha256 == other.sha256 && is_same_place(one, other)
}

fn is_same_place(one: &Source, other: &Source) -> bool {
    match (&one.from, &other.from) {
        (From::Link { place, .. }, From::Link { place: other, .. }) => place.is_same(other),
        (From::File { .. }, From::File { .. }) => true,
        _ => false,
    }
}

/// Whether there can be a new version without anybody bringing it.
pub(crate) fn follows(source: &Source) -> bool {
    source.listed
        || match &source.from {
            From::Link { place, .. } => !matches!(place.follow, Follow::Tag(_)),
            From::File { .. } => false,
        }
}

/// Whether the box of every new device is ticked.
pub(crate) fn is_allowed(state: &State, offer: &Offer, form: &Form) -> bool {
    let Ok(plugin) = &offer.plugin else {
        return false;
    };
    let count = Asked::of(state, plugin).new.home.len();
    (0..count).all(|number| form.all("home").any(|its| its == number.to_string()))
}

/// What a stranger has written, on one line. Nothing to see stays nothing.
fn short(text: &str, most: usize) -> String {
    cut(&tidy(text).unwrap_or_default(), most)
}

/// Around what is bold in a sentence for `rich`. `short` lets none of these signs through.
fn bold(text: &str) -> String {
    format!("\u{2}{text}\u{3}")
}

/// The html of a sentence with something in bold.
fn rich(sentence: &str) -> Value {
    let html = HtmlEscape(sentence).to_string();
    Value::from_safe_string(html.replace('\u{2}', "<b>").replace('\u{3}', "</b>"))
}

/// A fault in words, in which `bold` has marked something.
struct Words<'a> {
    /// The key of its texts.
    key: &'static str,
    title: String,
    text: Option<String>,
    /// For the author of the plugin.
    lines: Option<String>,
    /// A page on which the author can be reached.
    author: Option<&'a str>,
    /// Where it goes on, and the key of the words for it.
    more: Option<(String, &'static str)>,
}

/// What the installed plugin of this name may do, and what is new in another version of it.
struct Asked {
    new: Rights,
    /// None: there is none, or it cannot be read.
    before: Option<Rights>,
}

impl Asked {
    fn of(state: &State, plugin: &Plugin) -> Asked {
        let rights = Rights::of(&plugin.manifest);
        let old = installed(state, &plugin.manifest.id);
        let old = old.map(|old| Rights::of(&old.manifest));
        Asked {
            new: old
                .as_ref()
                .map_or(rights.clone(), |old| rights.beyond(old)),
            before: old,
        }
    }
}

/// A plugin by somebody else that is on the board and can be used.
fn installed<'a>(state: &'a State, id: &str) -> Option<&'a Arc<Plugin>> {
    state.plugins.get(id).filter(|plugin| !plugin.is_ours)
}

/// The name of one that is on the board, also of a refused one.
pub(crate) fn name(visit: &Visit, id: &str) -> String {
    let refused = visit.state.refused.iter().find(|refused| refused.id == id);
    let plugin = installed(&visit.state, id);
    match (refused, plugin) {
        (Some(refused), _) => refused.title(&visit.lang),
        (None, Some(plugin)) => plugin.name(&visit.lang),
        (None, None) => short(id, LONGEST_NAME),
    }
}

/// The two forms alone.
pub(crate) fn give(visit: &Visit, given: &Given) -> String {
    visit.render("install.html", context! { give => visit.forms(given) })
}

/// While the panel loads a plugin. Of one from the list or an installed one it shows what is known
/// already. `from`: where it comes from, if it is no file. `is_last`: no page follows before it is
/// installed.
pub(crate) fn reading(
    visit: &Visit,
    own: Option<&Own>,
    from: &str,
    address: &str,
    is_last: bool,
) -> String {
    let news = &visit.state.news;
    let known = match own {
        Some(Own::Listed { id, .. }) => {
            let entry = news.list.entries.iter().find(|entry| entry.id == *id);
            entry.map(|entry| {
                let (name, lang) = visit.entry_name(entry);
                context! { name, lang, ..visit.entry(entry) }
            })
        }
        Some(Own::Newer(id)) => Some(context! {
            name => name(visit, id),
            src => installed(&visit.state, id).and_then(|plugin| sample(plugin)),
        }),
        None => None,
    };
    let up = own.map_or("/install", Own::up);
    let host = json!({ "host": bold(&short(from, LONGEST_ABOUT)) });
    let page = context! {
        up,
        up_name => visit.up_name(up),
        from => (!from.is_empty()).then(|| rich(&visit.text_with("others.reading.from", host))),
        is_last,
        reload => format!("3;url={address}"),
        its => known,
    };
    visit.render("reading.html", page)
}

pub(crate) fn several(visit: &Visit, check: &Check, staged: &Staged) -> String {
    let state = &visit.state;
    let offers = staged.offers.iter().enumerate().map(|(number, offer)| {
        let address = format!("/install/{}/{number}", check.token);
        let source = &offer.source;
        let plugin = match &offer.plugin {
            Ok(plugin) => plugin,
            Err(fault) => {
                let folder = match &source.from {
                    From::Link { place, .. } => place.folder.rsplit('/').next(),
                    From::File { .. } => None,
                };
                let folder = folder.map(|name| short(name, LONGEST_NAME));
                return context! {
                    title => folder.filter(|name| !name.is_empty()),
                    fault => visit.fault(fault),
                };
            }
        };
        let id = &plugin.manifest.id;
        let there = state.sources.get(id);
        let is_there =
            there.is_some_and(|its| its.as_ref().is_some_and(|its| is_same(its, source)));
        let word = match there {
            Some(_) => "others.update.do",
            None => "others.see.install",
        };
        context! {
            src => (!plugin.samples.is_empty()).then(|| format!("{address}/picture")),
            word => (!is_there).then(|| visit.text(word)),
            address,
            ..visit.named(plugin)
        }
    });
    let page = context! {
        up => &check.up,
        up_name => visit.up_name(&check.up),
        offers => offers.collect::<Vec<_>>(),
    };
    visit.render("several.html", page)
}

/// Why the check of an entry in the list or of a new version led nowhere. `from`: where it comes from.
pub(crate) fn stopped(visit: &Visit, own: &Own, from: &str, fault: &Fault) -> String {
    let news = &visit.state.news;
    let (name, address, fields) = match own {
        Own::Listed { id, back, sha256 } => {
            let entry = news.list.entries.iter().find(|entry| entry.id == *id);
            let name = entry.map(|entry| visit.entry_name(entry).0);
            // Not those of the entry now: this page does not say what they may do.
            let fields = [("id", id), ("back", back), ("sha256", sha256)];
            let fields = fields.map(|(name, value)| (name, value.clone()));
            (name, "/install/listed".to_owned(), fields.to_vec())
        }
        Own::Newer(id) => (
            Some(name(visit, id)),
            format!("{}/update", address(id)),
            Vec::new(),
        ),
    };
    let page = context! {
        up => own.up(),
        up_name => visit.up_name(own.up()),
        name => name.unwrap_or_else(|| short(from, LONGEST_ABOUT)),
        fault => visit.fault(fault),
        address,
        fields,
    };
    visit.render("stopped.html", page)
}

/// "Install …?", "Update …?" or "… wants to do more". Its offer has a plugin.
pub fn before(visit: &Visit, its: &Before) -> String {
    let staged = its.check.staged.as_ref();
    let staged = staged.expect("only what was read has a page");
    let offer = &staged.offers[its.offer];
    let plugin = offer.plugin.as_ref().expect("only a plugin has a page");
    let (state, id) = (&visit.state, &plugin.manifest.id);
    let name = visit.quoted(&plugin.name(&visit.lang));
    let there = state.sources.get(id);
    let old = installed(state, id);
    let Asked { new, before } = Asked::of(state, plugin);
    let rights = Rights::of(&plugin.manifest);
    let is_update = there.is_some();
    let is_more = before.is_some() && !new.is_none();
    let key = match (is_update, is_more) {
        (false, _) => "others.see.title",
        (true, false) => "others.update.title",
        (true, true) => "others.update.more",
    };
    let about = plugin.about(&visit.lang);
    let same_as_before = rights.beyond(&new);
    let (fault, refused) = match (&its.drawn, its.refused) {
        (Err(fault), _) => (Some(visit.fault(fault)), None),
        (_, refused) => (
            None,
            refused.filter(|fault| !matches!(fault, Fault::NotTicked)),
        ),
    };
    let token = &its.check.token;
    let page = context! {
        up => match staged.offers.len() {
            2.. => format!("/install/{token}"),
            _ => its.check.up.clone(),
        },
        up_name => match staged.offers.len() {
            2.. => visit.text("others.several.title"),
            _ => visit.up_name(&its.check.up),
        },
        title => visit.text_with(key, json!({ "name": name })),
        name => plugin.name(&visit.lang),
        lead => match there {
            Some(source) => Some(rich(&visit.changed(plugin, offer, old, source.as_ref()))),
            None => about.map(Value::from),
        },
        lead_lang => (!is_update)
            .then(|| visit.foreign(&plugin.texts, plugin.manifest.about.as_ref())),
        address => format!("/install/{token}/{}", its.offer),
        picture => visit.picture(plugin, its),
        now => old.filter(|_| is_update).map(|old| sample(old)),
        is_update,
        is_more,
        rights => visit.rights(plugin, &rights, its.confines),
        new => visit.may(Some(plugin), &new, its.confines),
        same => visit.may(Some(plugin), &same_as_before, its.confines),
        is_known => before.is_some(),
        origin => visit.origin_lines(plugin, Some(&offer.source)),
        follow => visit.follow(Some(&offer.source)),
        looked_through => visit.looked_through(&offer.source, its.confines),
        ticks => visit.ticks(plugin, &new),
        is_missing => matches!(its.refused, Some(Fault::NotTicked)),
        seen => Seen::now(&state.sources, id).word(),
        fault,
        refusal => refused.map(|fault| visit.fault(fault)),
    };
    visit.render("before.html", page)
}

/// About one that is on the board, also if it is refused. `refused`: why it could not be deleted.
/// None: there is no such plugin by somebody else.
pub fn origin(visit: &Visit, id: &str, refused: Option<&Fault>, confines: bool) -> Option<String> {
    let state = &visit.state;
    let source = state.sources.get(id)?.as_ref();
    let broken = state.refused.iter().find(|refused| refused.id == id);
    let plugin = installed(state, id).filter(|_| broken.is_none());
    let name = name(visit, id);
    let (about, lang) = match (broken, plugin) {
        (Some(its), _) => (
            its.sentence(&visit.lang),
            visit.foreign(&its.texts, its.about.as_ref()),
        ),
        (None, Some(plugin)) => (
            plugin.about(&visit.lang),
            visit.foreign(&plugin.texts, plugin.manifest.about.as_ref()),
        ),
        (None, None) => (None, None),
    };
    let news = &state.news;
    let has = |word| visit.query.get(word).is_some();
    let newer = news.newer.get(id);
    let is_gone = news.gone.contains(id);
    let said = if has("have") {
        Some(rich(&visit.text("others.update.have")))
    } else if !has("looked") || newer.is_some() || is_gone {
        None
    } else if news.silent.contains(id) {
        let place = source.map(source_name).unwrap_or_default();
        let host = match source.is_some_and(|source| source.listed) {
            true => Host::GitHub.name(), // it follows the list
            false => place.split('/').next().unwrap_or_default(),
        };
        let vars = json!({ "host": bold(host) });
        Some(rich(&visit.text_with("others.update.silent", vars)))
    } else {
        Some(rich(&visit.text("others.update.newest")))
    };
    let older = news.older.get(id).map(|version| {
        let version = json!({ "version": version.to_string() });
        visit.text_with("others.update.older", version)
    });
    let page = context! {
        id,
        address => address(id),
        name => &name,
        about,
        about_lang => lang,
        src => plugin.and_then(|plugin| sample(plugin)),
        rights => plugin.map(|plugin| {
            visit.rights(plugin, &Rights::of(&plugin.manifest), confines)
        }),
        origin => plugin.map(|plugin| visit.origin_lines(plugin, source)),
        is_by_hand => source.is_none(),
        is_listed => source.is_some_and(|its| its.listed) && !news.withdrawn.contains_key(id),
        follow => visit.follow(source),
        withdrawn => news.withdrawn.get(id).map(|why| visit.fault(&Fault::Withdrawn(*why))),
        update => visit.update(id),
        older => older.filter(|_| newer.is_none()),
        is_gone,
        said,
        gone => visit.deletion(id, &name),
        is_not_deleted => refused.is_some(),
        is_full => matches!(refused, Some(Fault::CardFull)),
    };
    Some(visit.render("origin.html", page))
}

pub(crate) fn catalog(visit: &Visit) -> String {
    let list = &visit.state.news.list;
    let words = visit.query.get("q").unwrap_or_default();
    let words = words.chars().take(LONGEST_SEARCH).collect::<String>();
    let words = words.trim();
    let entries = &list.entries;
    let count_all = |category| {
        entries
            .iter()
            .filter(|its| its.category == category)
            .count()
    };
    let chosen = visit.query.get("category").and_then(Category::of);
    let everywhere = find(entries, words, None, &visit.lang);
    // One without any of what is found would hide the others.
    let fits = |category: &Category| everywhere.iter().any(|its| its.category == *category);
    let chosen =
        chosen.filter(|chosen| fits(chosen) || everywhere.is_empty() && count_all(*chosen) > 0);
    let link = |category: Option<Category>, page: usize| {
        let mut query = form_urlencoded::Serializer::new(String::new());
        if !words.is_empty() {
            query.append_pair("q", words);
        }
        if let Some(category) = category {
            query.append_pair("category", category.word());
        }
        if page > 1 {
            query.append_pair("page", &page.to_string());
        }
        match query.finish() {
            query if query.is_empty() => "/catalog".to_owned(),
            query => format!("/catalog?{query}"),
        }
    };
    let count = |category| {
        everywhere
            .iter()
            .filter(|its| its.category == category)
            .count()
    };
    let kinds = Category::ALL.into_iter().filter(|its| count_all(*its) > 0);
    let kinds = kinds.map(|kind| {
        context! {
            name => visit.category(kind),
            address => link(Some(kind), 1),
            count => count(kind),
            is_chosen => chosen == Some(kind),
        }
    });
    let all = context! {
        name => visit.text("others.whole.every"),
        address => link(None, 1),
        count => everywhere.len(),
        is_chosen => chosen.is_none(),
    };

    let found = find(entries, words, chosen, &visit.lang);
    let pages = found.len().div_ceil(MANY).max(1);
    let page = visit.query.get("page").and_then(|page| page.parse().ok());
    let page = page.unwrap_or(1).clamp(1, pages);
    let shown = found.iter().skip((page - 1) * MANY).take(MANY);
    let page = context! {
        list => visit.list_state(),
        kinds => (!entries.is_empty()).then(|| [all].into_iter().chain(kinds).collect::<Vec<_>>()),
        search => words,
        category => chosen.map(Category::word),
        entries => shown.map(|entry| visit.entry(entry)).collect::<Vec<_>>(),
        here => link(chosen, page),
        page,
        pages,
        back => (page > 1).then(|| link(chosen, page - 1)),
        next => (page < pages).then(|| link(chosen, page + 1)),
    };
    visit.render("catalog.html", page)
}

/// Those that have every word in their name, sentence, author, category or id or in the address of
/// whom they ask, in this language or in English, whether in capitals or not. In the order of the names
/// that people see, but first those that have the words there.
pub fn find<'a>(
    entries: &'a [Entry],
    words: &str,
    category: Option<Category>,
    lang: &str,
) -> Vec<&'a Entry> {
    let words: Vec<_> = words.split_whitespace().collect();
    let has_words = |texts: [String; 2]| {
        let texts = [lang, "en"].into_iter().zip(texts);
        let texts: Vec<_> = texts
            .map(|(lang, text)| (lang, lower(&text, lang)))
            .collect();
        let has = |word: &&str| {
            let mut texts = texts.iter();
            texts.any(|(lang, text)| text.contains(&lower(word, lang)))
        };
        words.iter().all(has)
    };
    fn text<'a>(texts: &'a BTreeMap<String, String>, lang: &str) -> &'a str {
        written_in(texts, lang).map_or("", |(_, text)| text)
    }
    let fits = |entry: &&Entry| {
        let asks = entry.may.sites.iter().chain(&entry.may.home);
        let whom: Vec<_> = asks.map(|asks| &*asks.whom).collect();
        let whom = whom.join("\n");
        let texts = [lang, "en"].map(|lang| {
            let kind = category_name(entry.category, lang);
            let (name, about) = (text(&entry.name, lang), text(&entry.about, lang));
            [name, about, &entry.author, &kind, &entry.id, &whom].join("\n")
        });
        category.is_none_or(|category| entry.category == category) && has_words(texts)
    };
    let mut found = by_name(entries.iter().filter(fits), lang);
    found.sort_by_key(|entry| {
        !has_words([lang, "en"].map(|lang| text(&entry.name, lang).to_owned()))
    });
    found
}

fn by_name<'a>(entries: impl Iterator<Item = &'a Entry>, lang: &str) -> Vec<&'a Entry> {
    let mut entries: Vec<_> = entries.collect();
    entries.sort_by_cached_key(|entry| {
        let name = written_in(&entry.name, lang).and_then(|(_, name)| tidy(name));
        let name = name.unwrap_or_else(|| entry.id.clone());
        (by_letters(&name, lang), &entry.id)
    });
    entries
}

/// The first of every category, then the second ones, as long as there is room for `most`. In the same
/// order as before.
fn some_of_each<'a>(entries: &[&'a Entry], most: usize) -> Vec<&'a Entry> {
    let place = |number: usize| {
        let kind = entries[number].category;
        let before = entries[..number].iter();
        before.filter(|its| its.category == kind).count()
    };
    let mut numbers: Vec<_> = (0..entries.len()).collect();
    numbers.sort_by_key(|&number| place(number));
    numbers.truncate(most);
    numbers.sort_unstable();
    numbers.into_iter().map(|number| entries[number]).collect()
}

/// A text of an entry and its language: this one, else English, else any.
fn written_in<'a>(texts: &'a BTreeMap<String, String>, lang: &str) -> Option<(&'a str, &'a str)> {
    let mut langs = [lang, base(lang), "en"].into_iter();
    let found = langs.find_map(|lang| texts.get_key_value(lang));
    let (lang, text) = found.or_else(|| texts.iter().next())?;
    Some((lang, text))
}

fn category_name(category: Category, lang: &str) -> String {
    let key = format!("others.category.{}", category.word());
    text(&key, &Default::default(), lang).unwrap_or_default()
}

fn https(address: &str) -> Option<&str> {
    address
        .strip_prefix("https://")
        .filter(|rest| !rest.is_empty())
}

/// Of an address that a person types whole, or with `https`: it can be anywhere.
fn is_anywhere(asks: &Asks) -> bool {
    asks.host_from.is_some() && (asks.by_script || https(&asks.whom).is_some())
}

impl Visit {
    /// What the page above is called.
    fn up_name(&self, up: &str) -> String {
        self.text(match up {
            "/install" => "others.give.title",
            "/plugins" => "pages.plugins",
            _ => "others.list.title",
        })
    }

    /// For the macro `forms`: what stands in them, and the way back to a check.
    pub(super) fn forms(&self, given: &Given) -> Value {
        // These say that the link itself is not right.
        let is_link_wrong = matches!(
            given.fault,
            Some(
                Fault::NoAddress
                    | Fault::NoPage { .. }
                    | Fault::Incomplete { .. }
                    | Fault::OtherHost
                    | Fault::OneState
                    | Fault::NoPlugin { .. }
                    | Fault::TooMany { .. }
                    | Fault::Mistake { .. }
                    | Fault::NotShut
                    | Fault::BuiltIn { .. }
                    | Fault::Elsewhere { .. }
                    | Fault::Withdrawn(_)
                    | Fault::Differs
            )
        );
        let fault = given.fault.map(|fault| self.fault(fault));
        let (link, file) = match given.is_file {
            true => (None, fault),
            false => (fault, None),
        };
        context! { link, file, is_link_wrong, pasted => given.pasted, way => self.way() }
    }

    /// The way back to a check. None: nobody needs it.
    fn way(&self) -> Option<Value> {
        let check = self.check.as_ref()?;
        let address = format!("/install/{}", check.token);
        let Some(staged) = &check.staged else {
            return Some(context! { address, name => self.text("others.reading.title") });
        };
        let is_open = |offer: &&Offer| {
            let Ok(plugin) = &offer.plugin else {
                return false;
            };
            let there = self.state.sources.get(&plugin.manifest.id);
            let there = there.and_then(Option::as_ref);
            !there.is_some_and(|there| is_same(there, &offer.source))
        };
        let open = staged.offers.iter().find(is_open)?;
        let name = match (&open.plugin, staged.offers.len()) {
            (Ok(plugin), 1) => self.quoted(&plugin.name(&self.lang)),
            _ => match short(&check.from, LONGEST_ABOUT) {
                from if from.is_empty() => source_name(&open.source),
                from => from,
            },
        };
        Some(context! {
            address,
            text => self.text_with("others.give.ready", json!({ "name": name })),
            name => self.text("others.give.go_on"),
        })
    }

    fn fault(&self, fault: &Fault) -> Value {
        let words = self.words_of(fault);
        let more = words.more;
        context! {
            title => rich(&words.title),
            text => words.text.map(|text| rich(&text)),
            lines => words.lines,
            author => words.author.map(web_page),
            more => more.map(|(address, key)| context! { address, name => self.text(key) }),
        }
    }

    fn words_of<'a>(&self, fault: &'a Fault) -> Words<'a> {
        let site = |host: &String| json!({ "host": bold(&short(host, LONGEST_ABOUT)) });
        let file = |name: &String| json!({ "name": bold(&short(name, LONGEST_NAME)) });
        let none = json!({});
        let mut more = None;
        // The keys of the title and of the text, and what stands in both.
        let (title, text, vars) = match fault {
            Fault::NoAddress => ("empty", "text", none),
            Fault::NoFile => ("no_file", "text", none),
            Fault::NoPage { host } => ("address", "text", site(host)),
            Fault::Incomplete { host } => ("part", "text", site(host)),
            Fault::OtherHost => ("host", "text", none),
            Fault::OneState => ("state", "text", none),
            Fault::NoPlugin { host } => ("none", "text", site(host)),
            Fault::NoPluginInFile { name } => ("none_file", "text", file(name)),
            Fault::NotAnArchive { name } => ("file", "text", file(name)),
            Fault::NotWhole => ("whole", "text", none),
            Fault::TooLarge { name, most } => {
                let most = match most % (1 << 20) {
                    0 => most >> 20,
                    _ => most / 1_000_000,
                };
                let name = bold(&short(name, LONGEST_ABOUT));
                ("large", "text", json!({ "name": name, "most": most }))
            }
            Fault::TooMany { most } => ("many", "text", json!({ "most": most })),
            Fault::Mistake { .. } => ("mistake", "text", none),
            Fault::NotDrawn(_) => ("drawn", "text", none),
            Fault::NotShut => ("shut", "text", none),
            Fault::Newer { name, needs } => {
                more = Some(("/settings/about".to_owned(), "others.no.newer.more"));
                let name = self.quoted(&short(name, LONGEST_NAME));
                let vars = json!({ "name": name, "has": own_version().to_string(), "needs": needs.map(|its| its.to_string()) });
                let text = if needs.is_some() { "text" } else { "text_any" };
                ("newer", text, vars)
            }
            Fault::BuiltIn { id } => ("built_in", "text", json!({ "id": short(id, LONGEST_NAME) })),
            Fault::Elsewhere { id, name, whence } => {
                more = Some((address(id), "others.no.elsewhere.more"));
                let name = self.quoted(&short(name, LONGEST_NAME));
                let host = bold(&short(whence, LONGEST_ABOUT));
                ("elsewhere", "text", json!({ "name": name, "host": host }))
            }
            Fault::Full => ("full", "text", none),
            Fault::NeedsScripts => ("scripts", "text", none),
            Fault::Withdrawn(why) => {
                let why = match why {
                    Why::Harmful => "harmful",
                    Why::Broken => "broken",
                    Why::Rights => "rights",
                    Why::Other => "",
                };
                ("withdrawn", why, none)
            }
            Fault::Differs => ("differs", "text", none),
            Fault::NoNetwork => ("network", "text", none),
            Fault::Pause { host, until } => {
                let zone = self.state.setup.zone();
                let time = until.map(|until| zone.to_datetime(until));
                let time = time.map(|time| self.time_of_day(time.time()));
                let text = if time.is_some() { "text" } else { "text_any" };
                (
                    "pause",
                    text,
                    json!({ "host": short(host, LONGEST_ABOUT), "time": time }),
                )
            }
            Fault::NoAnswer { host } => (
                "answer",
                "text",
                json!({ "host": short(host, LONGEST_ABOUT) }),
            ),
            Fault::TooSlow => ("slow", "text", json!({ "minutes": MINUTES })),
            Fault::Busy => ("busy", "text", none),
            Fault::CardFull => ("card", "text", none),
            Fault::Expired => ("old", "text", none),
            Fault::Changed => ("changed", "text", none),
            Fault::NotTicked => {
                return Words {
                    key: "allow",
                    title: self.text("others.allow.missing"),
                    text: None,
                    lines: None,
                    author: None,
                    more,
                };
            }
            Fault::Failed(_) => ("failed", "text", none),
        };
        let say = |key: &str| self.text_with(&format!("others.no.{title}.{key}"), vars.clone());
        let (lines, author) = match fault {
            Fault::Mistake { text, author } => {
                let lines = cut(text, LONGEST_MISTAKE);
                let lines: Vec<_> = lines.lines().filter_map(tidy).collect();
                let page = author.as_deref().filter(|page| https(page).is_some());
                (Some(lines.join("\n")), page)
            }
            _ => (None, None),
        };
        Words {
            key: title,
            title: say("title"),
            text: (!text.is_empty()).then(|| say(text)),
            lines,
            author,
            more,
        }
    }

    /// The name and the sentence of a plugin, with their languages.
    fn named(&self, plugin: &Plugin) -> Value {
        context! {
            title => plugin.name(&self.lang),
            lang => self.foreign(&plugin.texts, Some(&plugin.manifest.name)),
            about => plugin.about(&self.lang),
            about_lang => self.foreign(&plugin.texts, plugin.manifest.about.as_ref()),
        }
    }

    /// Who has made it. None: it comes with the program, or nobody says so.
    pub(super) fn author(&self, plugin: &Plugin) -> Option<String> {
        let author = plugin.manifest.author.as_ref();
        self.by(author.filter(|_| !plugin.is_ours)?)
    }

    fn by(&self, author: &str) -> Option<String> {
        let author = cut(&tidy(author)?, LONGEST_NAME);
        Some(self.text_with("others.by", json!({ "name": author })))
    }

    /// The words of the button at a plugin that has a new version.
    pub(super) fn update(&self, id: &str) -> Option<String> {
        Some(match self.state.news.newer.get(id)?.version {
            Some(version) => {
                let version = json!({ "version": version.to_string() });
                self.text_with("others.update_to", version)
            }
            None => self.text("others.update_any"),
        })
    }

    /// Why there is a page for another version, and where it comes from if that has changed.
    fn changed(
        &self,
        plugin: &Plugin,
        offer: &Offer,
        old: Option<&Arc<Plugin>>,
        there: Option<&Source>,
    ) -> String {
        let source = &offer.source;
        let from = bold(&source_name(source));
        let moved = match there {
            None => Some(self.text_with("others.update.moved_hand", json!({ "new": from }))),
            Some(there) if is_same_place(there, source) => None,
            Some(there) => {
                let vars = json!({ "old": bold(&source_name(there)), "new": from });
                Some(self.text_with("others.update.moved", vars))
            }
        };
        let new = plugin.manifest.version;
        let old = old.and_then(|old| old.manifest.version);
        let is_same_version = new.is_some() && new == old;
        let vars = json!({
            "new": new.map(|new| new.to_string()),
            "old": old.map(|old| old.to_string()),
            "date": source.date.map(|date| self.date(date)),
        });
        let has_same_files = match there {
            Some(there) => there.sha256 == source.sha256,
            None => is_same_version, // nobody has counted the files of a hand copy
        };
        let key = match (new, old) {
            _ if has_same_files => return moved.unwrap_or_default(),
            _ if is_same_version => "lead_same",
            (Some(new), Some(old)) if new < old => "lead_older",
            (Some(_), Some(_)) if source.date.is_some() => "lead",
            _ => "lead_any",
        };
        let lead = self.text_with(&format!("others.update.{key}"), vars);
        moved.map_or(lead.clone(), |moved| self.sentences(&lead, &moved))
    }

    fn date(&self, date: Date) -> String {
        self.formats().date_with_year(date)
    }

    /// Its address, or why there is none.
    fn picture(&self, plugin: &Plugin, its: &Before) -> Value {
        let reason = if plugin.manifest.has_code() && !its.confines {
            "others.see.no_picture"
        } else if plugin.samples.is_empty() {
            "others.see.no_sample"
        } else {
            let has_one = its.drawn == Ok(true);
            let address = format!("/install/{}/{}/picture", its.check.token, its.offer);
            return context! { src => has_one.then_some(address) };
        };
        context! { reason => self.text(reason) }
    }

    /// What it may do, and what is closed to it.
    fn rights(&self, plugin: &Plugin, rights: &Rights, confines: bool) -> Value {
        let uses = |shared| rights.uses.contains(&shared);
        let asks_sites = !rights.sites.is_empty() || rights.home.iter().any(is_anywhere);
        let mut home = rights.home.iter();
        let has_device = home.any(|its| its.by_script || !is_anywhere(its));
        let has_place = uses(Shared::Place) || uses(Shared::Weather);
        let closed = [
            (!uses(Shared::Calendars), "calendars"),
            (!uses(Shared::Photos), "photos"),
            (!has_place, "place"),
            (!has_device, "home"),
            (asks_sites, "sites"),
            (!asks_sites, "internet"),
        ];
        let closed = closed.into_iter().filter(|(is_closed, _)| *is_closed);
        let closed = closed.map(|(_, key)| self.text(&format!("others.closed.{key}")));
        let list = self.formats().list_with_and(&closed.collect::<Vec<_>>());
        context! {
            may => self.may(Some(plugin), rights, confines),
            closed => match confines {
                true => self.text_with("others.see.closed", json!({ "list": list })),
                false => self.text("others.see.open"),
            },
            is_closed => confines,
        }
    }

    /// A line and perhaps a note for each thing that it may do. Without the plugin, of which the list
    /// has only the rights, there are no notes, no line twice, one line for all sites, and nothing
    /// about its program: that says little to somebody who only chooses.
    fn may(&self, plugin: Option<&Plugin>, rights: &Rights, confines: bool) -> Vec<Value> {
        let mut titles = BTreeSet::new();
        let mut may = Vec::new();
        let mut add = |title: String, note: Option<String>| {
            if titles.insert(title.clone()) || plugin.is_some() {
                may.push(context! { title, note });
            }
        };
        let say = |key: &str| self.text(&format!("others.may.{key}"));
        let is_site = |asks: &&Asks| !asks.whom.starts_with("*.");
        let hosts = rights.sites.iter().filter(is_site);
        let hosts: Vec<_> = hosts.map(|asks| asks.whom.clone()).collect();
        let is_one_line = plugin.is_none() && hosts.len() > 1;
        if is_one_line {
            let hosts = self.formats().list_with_and(&hosts);
            let title = self.text_with("others.may.asks_all", json!({ "hosts": hosts }));
            add(title, None);
        }
        let sites = rights.sites.iter();
        for asks in sites.filter(|asks| !is_one_line || !is_site(asks)) {
            let (key, host) = match asks.whom.strip_prefix("*.") {
                Some(host) => ("asks_below", host),
                None => ("asks", &*asks.whom),
            };
            let title = self.text_with(&format!("others.may.{key}"), json!({ "host": host }));
            add(title, plugin.map(|plugin| self.learns(plugin, asks)));
        }
        for asks in &rights.home {
            let key = if is_anywhere(asks) {
                "asks_any"
            } else {
                "home"
            };
            add(say(key), plugin.map(|plugin| self.reaches(plugin, asks)));
        }
        let mut by_script = rights.sites.iter().chain(&rights.home);
        if plugin.is_some()
            && let Some(asks) = by_script.find(|its| its.by_script)
        {
            let key = if asks.settings.is_empty() {
                "tells"
            } else {
                "sends"
            };
            add(say(key), plugin.map(|plugin| self.sends(plugin, asks)));
        }
        let note = |key: &str| plugin.map(|_| say(key));
        let uses = |shared| rights.uses.contains(&shared);
        if uses(Shared::Calendars) {
            add(say("calendars"), note("calendars_note"));
        }
        if uses(Shared::Weather) {
            add(say("weather"), None);
        } else if uses(Shared::Place) {
            add(say("place"), None);
        }
        if uses(Shared::Photos) {
            add(say("photos"), None);
        }
        if rights.writes {
            add(say("writes"), None);
        }
        if rights.script && plugin.is_some() {
            let key = if confines {
                "script_note"
            } else {
                "script_open"
            };
            add(say("script"), note(key));
        }
        if rights.is_none() || plugin.is_none() && may.is_empty() {
            may.push(context! { title => say("nothing"), note => note("nothing_note") });
        }
        may
    }

    /// How often it asks a site, and what the site sees.
    fn learns(&self, plugin: &Plugin, asks: &Asks) -> String {
        let every = self.every(asks.every_minutes);
        if asks.by_script {
            let learns = self.text_with("others.may.learns", json!({ "every": every }));
            return self.sentences(&learns, &self.text("others.may.by_script"));
        }
        let mut things = Vec::new();
        if !asks.settings.is_empty() {
            let labels = json!({ "labels": self.labels(plugin, &asks.settings) });
            things.push(self.text_with("others.may.entered", labels));
        }
        if asks.language {
            things.push(self.text("others.may.language"));
        }
        if asks.units {
            things.push(self.text("others.may.units"));
        }
        if things.is_empty() {
            return self.text_with("others.may.learns", json!({ "every": every }));
        }
        let things = self.formats().list_with_and(&things);
        let vars = json!({ "every": every, "things": things });
        self.text_with("others.may.learns_more", vars)
    }

    /// Which device it asks, how often, and what the device gets.
    fn reaches(&self, plugin: &Plugin, asks: &Asks) -> String {
        let every = self.every(asks.every_minutes);
        let which = match &asks.host_from {
            Some(key) => {
                let label = self.labels(plugin, std::slice::from_ref(key));
                self.text_with(
                    "others.may.home_own",
                    json!({ "label": label, "every": every }),
                )
            }
            None => {
                let vars = json!({ "address": &asks.whom, "every": every });
                self.text_with("others.may.home_which", vars)
            }
        };
        if asks.by_script {
            return self.sentences(&which, &self.text("others.may.by_script"));
        }
        let rest = asks.settings.iter();
        let rest: Vec<_> = rest
            .filter(|key| asks.host_from.as_ref() != Some(key))
            .collect();
        if rest.is_empty() {
            return which;
        }
        let labels = json!({ "labels": self.labels(plugin, rest) });
        self.sentences(&which, &self.text_with("others.may.home_learns", labels))
    }

    /// What a script can send to all whom it asks.
    fn sends(&self, plugin: &Plugin, asks: &Asks) -> String {
        if asks.settings.is_empty() {
            return self.text("others.may.tells_note");
        }
        let labels = json!({ "labels": self.labels(plugin, &asks.settings) });
        self.text_with("others.may.sends_note", labels)
    }

    fn every(&self, minutes: u32) -> String {
        let (key, count) = match minutes.is_multiple_of(60) {
            true => ("others.may.every_hours", minutes / 60),
            false => ("others.may.every_minutes", minutes),
        };
        self.text_with(key, json!({ "count": count }))
    }

    /// The names of these settings, as they stand on the page of the plugin. Settings of which only one
    /// is shown at a time can share a name, which is said once.
    fn labels<'a>(&self, plugin: &Plugin, keys: impl IntoIterator<Item = &'a String>) -> String {
        let settings = &plugin.manifest.settings;
        let label = |key: &String| {
            let setting = settings.iter().find(|its| its.key == *key);
            let label = setting.map(|setting| self.label(plugin, setting));
            self.quoted(label.as_ref().unwrap_or(key))
        };
        let mut labels: Vec<_> = keys.into_iter().map(label).collect();
        let mut seen = BTreeSet::new();
        labels.retain(|label| seen.insert(label.clone()));
        self.formats().list_with_and(&labels)
    }

    /// What has to be ticked: one sentence for each device.
    fn ticks(&self, plugin: &Plugin, rights: &Rights) -> Vec<String> {
        let ticks = rights.home.iter().map(|asks| match &asks.host_from {
            Some(key) => {
                let label = self.labels(plugin, [key]);
                self.text_with("others.allow.entered", json!({ "label": label }))
            }
            None => self.text_with("others.allow.device", json!({ "address": &asks.whom })),
        });
        ticks.collect()
    }

    /// Who has made it, its page or its file, and its version.
    fn origin_lines(&self, plugin: &Plugin, source: Option<&Source>) -> Value {
        let manifest = &plugin.manifest;
        let author = manifest.author.as_deref().and_then(tidy);
        let from = source.map(|source| &source.from);
        let page = match from {
            Some(From::Link { place, .. }) => {
                let repo = &place.repo;
                let address = format!("https://{}/{}", repo.host.name(), repo.path);
                Some(context! { address, name => place_name(place) })
            }
            _ => manifest.homepage.as_deref().map(web_page),
        };
        let file = match from {
            Some(From::File { name }) => Some(short(name, LONGEST_ABOUT)),
            _ => None,
        };
        let version = manifest.version.map(|version| version.to_string());
        let date = source.and_then(|source| source.date);
        let date = date.map(|date| self.date(date));
        let version = match (version, date) {
            (Some(version), Some(date)) => {
                let vars = json!({ "version": version, "date": date });
                Some(self.text_with("others.see.dated", vars))
            }
            (version, date) => version.or(date),
        };
        context! {
            author => author.map(|author| cut(&author, LONGEST_NAME)),
            page,
            file,
            version,
        }
    }

    /// How a new version comes. None: it was copied by hand.
    fn follow(&self, source: Option<&Source>) -> Option<Value> {
        let source = source?;
        if follows(source) {
            return Some(context! { kind => "looks" });
        }
        Some(match &source.from {
            From::File { .. } => context! { kind => "file" },
            From::Link { place, .. } => {
                let repo = &place.repo;
                let link = format!("https://{}/{}", repo.host.name(), repo.path);
                let page = json!({ "page": format!("{}/{}", repo.host.name(), repo.path) });
                let word = self.text_with("others.see.fixed_do", page);
                context! { kind => "tag", link, word }
            }
        })
    }

    /// Whether the makers of Inkberry have seen it.
    fn looked_through(&self, source: &Source, confines: bool) -> String {
        if source.listed {
            return self.text("others.see.listed");
        }
        let unknown = self.text("others.see.unknown");
        match confines {
            true => self.sentences(&unknown, &self.text("others.see.unknown_shut")),
            false => unknown,
        }
    }

    /// The question before a plugin goes with all its copies.
    fn deletion(&self, id: &str, name: &str) -> Value {
        // The screens of a refused folder with the name of a built-in plugin are not its own.
        let is_ours = self.state.plugins.get(id).is_some_and(|its| its.is_ours);
        let screens = self.state.setup.settings.screens.iter();
        let copies = screens.filter(|screen| screen.plugin == id && !is_ours);
        let copies: Vec<_> = copies.map(|screen| &*screen.id).collect();
        let name = json!({ "name": self.quoted(name) });
        let title = self.text_with("others.delete.title", name);
        let back = self.text("others.delete.back");
        match copies[..] {
            [] => context! { title, back },
            [one] => context! { title, back, ..self.removal(one) },
            _ => {
                let names = copies.iter().map(|id| self.quoted(&self.title(id)));
                let names = self.formats().list_with_and(&names.collect::<Vec<_>>());
                let lines = [
                    Some(self.text_with("others.delete.several", json!({ "names": names }))),
                    (copies.iter().any(|id| self.lost_photos(id).is_some()))
                        .then(|| self.text("others.delete.photos")),
                    (copies.iter().any(|id| self.erased(id).is_some()))
                        .then(|| self.text("others.delete.written")),
                ];
                let lines: Vec<_> = lines.into_iter().flatten().collect();
                context! { title, back, lines }
            }
        }
    }

    pub(super) fn category(&self, category: Category) -> String {
        category_name(category, &self.lang)
    }

    /// Why there is no list to show. None: there is one, or nobody keeps one.
    fn list_state(&self) -> Option<&'static str> {
        let news = &self.state.news;
        if !news.list.entries.is_empty() {
            None
        } else if news.list.is_newer {
            Some("newer")
        } else if news.is_asking {
            Some("loading")
        } else if news.is_silent {
            Some("silent")
        } else {
            None
        }
    }

    /// The part "More plugins" of the page "Plugins". None: there is no list.
    pub(super) fn more(&self) -> Option<Value> {
        let state = self.list_state();
        let List { entries, first, .. } = &self.state.news.list;
        if state.is_none() && entries.is_empty() {
            return None;
        }
        let open = entries.iter().filter(|entry| !self.has(entry));
        let (mut open, rest): (Vec<_>, Vec<_>) = by_name(open, &self.lang)
            .into_iter()
            .partition(|entry| first.contains(&entry.id));
        open.sort_by_key(|entry| first.iter().position(|id| *id == entry.id));
        open.truncate(FEW);
        open.extend(some_of_each(&rest, FEW - open.len()));
        let open: Vec<_> = open.into_iter().map(|entry| self.entry(entry)).collect();
        let count = entries.len();
        let has_more = count > FEW || open.is_empty() && count > 0;
        let all = || self.text_with("others.list.all", json!({ "count": count }));
        let kinds = || {
            let kinds = Category::ALL.into_iter().map(|kind| {
                let count = entries.iter().filter(|its| its.category == kind).count();
                let address = format!("/catalog?category={}", kind.word());
                (count > 0).then(|| context! { name => self.category(kind), address, count })
            });
            kinds.flatten().collect::<Vec<_>>()
        };
        Some(context! {
            state,
            entries => open,
            all => has_more.then(all),
            kinds => has_more.then(kinds),
        })
    }

    fn has(&self, entry: &Entry) -> bool {
        self.state.sources.contains_key(&entry.id)
    }

    /// A text of an entry, and its language if it is another than that of the page.
    fn entry_text(
        &self,
        texts: &BTreeMap<String, String>,
        most: usize,
    ) -> Option<(String, Option<String>)> {
        let (lang, text) = written_in(texts, &self.lang)?;
        let lang = (lang != self.lang).then(|| lang.to_owned());
        Some((cut(&tidy(text)?, most), lang))
    }

    fn entry_name(&self, entry: &Entry) -> (String, Option<String>) {
        let name = self.entry_text(&entry.name, LONGEST_NAME);
        name.unwrap_or_else(|| (short(&entry.id, LONGEST_NAME), None))
    }

    fn entry(&self, entry: &Entry) -> Value {
        let (title, lang) = self.entry_name(entry);
        let (about, about_lang) = self.entry_text(&entry.about, LONGEST_ABOUT).unzip();
        context! {
            id => &entry.id,
            title,
            lang,
            by => self.by(&entry.author),
            about,
            about_lang => about_lang.flatten(),
            src => format!("/catalog/{}", escape_all(&entry.picture)),
            sha256 => &entry.sha256,
            key => entry.key.map(|key| match key {
                Key::Needed => self.text("others.may.key"),
                Key::Optional => self.text("others.may.key_optional"),
            }),
            may => self.may(None, &entry.may, CONFINES),
            is_installed => self.has(entry),
        }
    }
}

/// A page on the web, by its address without the scheme.
fn web_page(address: &str) -> Value {
    let name = https(address).unwrap_or(address).trim_end_matches('/');
    context! { address, name => short(name, LONGEST_ABOUT) }
}
