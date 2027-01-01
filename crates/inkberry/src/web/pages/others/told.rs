//! What programs hear about plugins: the words of the pages, as JSON and without html.

use std::collections::BTreeMap;

use inkberry_core::rights::{Key, Rights};
use serde_json::{Value, json};

use super::{Asked, is_same, short, source_name};
use crate::job::confine::CONFINES;
use crate::others::{Fault, Offer};
use crate::plugins::{LONGEST_ABOUT, LONGEST_NAME, Plugin, cut, tidy};
use crate::problems::Topic;
use crate::web::pages::Visit;
use crate::web::pages::words::problem;

/// Without the signs of `bold`.
fn plain(text: &str) -> String {
    text.replace(['\u{2}', '\u{3}'], "")
}

impl Visit {
    /// The word for programs, and all that a page would say about it.
    pub(in crate::web) fn fault_told(&self, fault: &Fault) -> Value {
        let words = self.words_of(fault);
        let text = words.text.map(|text| format!(" {}", plain(&text)));
        let text = format!("{}.{}", plain(&words.title), text.unwrap_or_default());
        let mut told = json!({ "reason": words.key, "text": text });
        if let Some(lines) = words.lines {
            told["details"] = lines.into();
        }
        if let Some(page) = words.author {
            told["author_page"] = page.into();
        }
        told
    }

    /// Everything on the board, and what the list has besides.
    pub(in crate::web) fn catalog_told(&self) -> Value {
        let state = &self.state;
        let news = &state.news;
        let mut all = BTreeMap::new();
        for entry in &news.list.entries {
            let about = self.entry_text(&entry.about, LONGEST_ABOUT);
            let its = json!({
                "id": entry.id,
                "title": self.entry_name(entry).0,
                "about": about.map(|(about, _)| about),
                "category": entry.category.word(),
                "author": short(&entry.author, LONGEST_NAME),
                "version": entry.version.to_string(),
                "built_in": false,
                "installed": false,
                "key": entry.key,
                "may": self.may(None, &entry.may, CONFINES),
            });
            all.insert(&entry.id, its);
        }
        for (id, plugin) in &*state.plugins {
            let rights = Rights::of(&plugin.manifest);
            let mut its = self.plugin_told(plugin);
            its["built_in"] = plugin.is_ours.into();
            its["installed"] = true.into();
            its["may"] = json!(self.may(None, &rights, CONFINES));
            if let Some(newer) = news.newer.get(id) {
                let version = newer.version.map(|version| version.to_string());
                its["update"] = json!({ "version": version });
            }
            if let Some(why) = news.withdrawn.get(id).filter(|_| !plugin.is_ours) {
                its["withdrawn"] = self.fault_told(&Fault::Withdrawn(*why))["text"].take();
            }
            all.insert(id, its);
        }
        for refused in &state.refused {
            // One with the name of a built-in plugin does not take its place.
            if state.plugins.contains_key(&refused.id) {
                continue;
            }
            let topic = Topic::Plugin(refused.id.clone());
            let its = state.problems.iter().find(|its| its.topic == topic);
            let words = its.map(|its| problem(its, state, &self.lang));
            let (why, details) = words.map(|its| (its.what, its.author)).unzip();
            let its = json!({
                "id": refused.id,
                "title": refused.title(&self.lang),
                "about": refused.sentence(&self.lang),
                "built_in": false,
                "installed": true,
                "problem": why,
                "details": details,
            });
            all.insert(&refused.id, its);
        }
        let store = match self.list_state() {
            Some(state) => state,
            None if news.list.entries.is_empty() => "none",
            None => "here",
        };
        json!({ "store": store, "plugins": all.into_values().collect::<Vec<_>>() })
    }

    /// A plugin that was read, as its page shows it before it is installed.
    pub(in crate::web) fn offer_told(&self, offer: &Offer) -> Value {
        let source = &offer.source;
        let from = source_name(source);
        let plugin = match &offer.plugin {
            Ok(plugin) => plugin,
            Err(fault) => {
                let mut told = self.fault_told(fault);
                told["from"] = from.into();
                return told;
            }
        };
        let state = &self.state;
        let rights = Rights::of(&plugin.manifest);
        let Asked { new, before } = Asked::of(state, plugin);
        let there = state.sources.get(&plugin.manifest.id);
        let is_there =
            there.is_some_and(|its| its.as_ref().is_some_and(|its| is_same(its, source)));
        let words = self.rights(plugin, &rights, CONFINES);
        let mut told = self.plugin_told(plugin);
        told["from"] = from.into();
        told["sha256"] = source.sha256.clone().into();
        told["looked_through"] = source.listed.into();
        told["may"] = json!(self.may(Some(plugin), &rights, CONFINES));
        told["closed"] = json!(words.get_attr("closed").ok());
        told["allow"] = self.ticks(plugin, &new).into();
        told["installed"] = there.is_some().into();
        told["same"] = is_there.into();
        if let Some(there) = there.filter(|_| !is_there) {
            let old = super::installed(state, &plugin.manifest.id);
            told["change"] = plain(&self.changed(plugin, offer, old, there.as_ref())).into();
            if before.is_some() && !new.is_none() {
                told["new"] = json!(self.may(Some(plugin), &new, CONFINES));
            }
        }
        told
    }

    /// What both say of a plugin that is here as a whole.
    fn plugin_told(&self, plugin: &Plugin) -> Value {
        let manifest = &plugin.manifest;
        let author = manifest.author.as_deref().and_then(tidy);
        json!({
            "id": manifest.id,
            "title": plugin.name(&self.lang),
            "about": plugin.about(&self.lang),
            "category": manifest.category().word(),
            "author": author.map(|author| cut(&author, LONGEST_NAME)),
            "version": manifest.version.map(|version| version.to_string()),
            "key": Key::of(manifest),
        })
    }
}
