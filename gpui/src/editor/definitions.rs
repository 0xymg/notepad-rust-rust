//! Imported language data is scoped to the mode selected when the file dialog opens.
use super::*;
use roxmltree::{Document, Node};
use rspad::recovery::Store;
use std::{
    cell::RefCell, collections::BTreeMap, io::Read, os::unix::fs::OpenOptionsExt, path::Path,
    sync::Arc,
};
const MAX: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Variant {
    pub params: Vec<String>,
    pub result: String,
}
#[derive(Default)]
pub(super) struct Api {
    pub names: String,
    insensitive: bool,
    calls: BTreeMap<String, Vec<Variant>>,
}
impl Api {
    fn key(&self, name: &str) -> String {
        if self.insensitive {
            name.to_lowercase()
        } else {
            name.into()
        }
    }
    pub fn signatures(&self, name: &str) -> Option<&[Variant]> {
        self.calls.get(&self.key(name)).map(Vec::as_slice)
    }
}
pub(super) fn document(xml: &str) -> Result<Document<'_>, String> {
    if xml.len() > MAX {
        return Err("Language XML exceeds 4 MiB".into());
    }
    let doc = Document::parse_with_options(
        xml.trim_start_matches('\u{feff}'),
        roxmltree::ParsingOptions {
            nodes_limit: 120000,
            ..Default::default()
        },
    )
    .map_err(|e| format!("Invalid language XML · {e}"))?;
    if !doc.root_element().has_tag_name("NotepadPlus") {
        return Err("Expected NotepadPlus XML".into());
    }
    Ok(doc)
}
fn label(n: Node<'_, '_>) -> Result<String, String> {
    let s = n.attribute("name").unwrap_or("").trim();
    if s.is_empty() || s.len() > 512 || s.chars().any(char::is_control) {
        return Err("Missing or invalid name".into());
    }
    Ok(s.into())
}
pub(super) fn parse_api(xml: &str) -> Result<Api, String> {
    let doc = document(xml)?;
    let mut roots = doc
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("AutoComplete"));
    let root = roots.next().ok_or("Missing AutoComplete")?;
    if roots.next().is_some() {
        return Err("Choose one API per file".into());
    }
    let mut api = Api::default();
    if let Some(env) = root.children().find(|n| n.has_tag_name("Environment")) {
        api.insensitive = env
            .attribute("ignoreCase")
            .is_some_and(|s| s.eq_ignore_ascii_case("yes"));
        for (attr, default) in [
            ("startFunc", "("),
            ("stopFunc", ")"),
            ("paramSeparator", ","),
        ] {
            if env.attribute(attr).is_some_and(|s| s != default) {
                return Err("Only parenthesized calls with comma separators are supported".into());
            }
        }
    }
    for keyword in root.children().filter(|n| n.has_tag_name("KeyWord")) {
        let name = label(keyword)?;
        api.names.push(' ');
        api.names.push_str(&name);
        let key = api.key(&name);
        for over in keyword.children().filter(|n| n.has_tag_name("Overload")) {
            let params = over
                .children()
                .filter(|n| n.has_tag_name("Param"))
                .map(label)
                .collect::<Result<Vec<_>, _>>()?;
            let result = over.attribute("retVal").unwrap_or("").trim();
            let variants = api.calls.entry(key.clone()).or_default();
            if result.len() > 256
                || result.chars().any(char::is_control)
                || params.len() > 128
                || variants.len() >= 128
            {
                return Err("Oversized API signature".into());
            }
            let variant = Variant {
                params,
                result: result.into(),
            };
            if !variants.contains(&variant) {
                variants.push(variant)
            }
        }
    }
    if api.names.is_empty() {
        return Err("No API keywords".into());
    }
    Ok(api)
}
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace=rspad,no_json)]
pub(super) enum Import {
    Api,
    Functions,
    Reset,
}
#[derive(Default)]
pub(super) struct Catalog {
    xml: BTreeMap<String, String>,
    apis: BTreeMap<String, Arc<Api>>,
}
thread_local! {static ACTIVE:RefCell<Catalog>=RefCell::default();}
pub(super) fn api(id: &str) -> Option<Arc<Api>> {
    ACTIVE.with_borrow(|db| db.apis.get(id).cloned())
}
pub(super) fn functions(id: &str) -> Option<String> {
    ACTIVE.with_borrow(|db| db.xml.get(&format!("list/{id}")).cloned())
}
pub(super) fn load(store: &Store) -> Result<Catalog, String> {
    let xml = store.language_xml().map_err(|e| e.to_string())?;
    let apis = xml
        .iter()
        .filter_map(|(key, s)| {
            Some((
                key.strip_prefix("api/")?.to_owned(),
                Arc::new(parse_api(s).ok()?),
            ))
        })
        .collect();
    Ok(Catalog { xml, apis })
}
pub(super) fn install(db: Catalog) {
    ACTIVE.with(|c| c.replace(db));
}

fn read(path: &Path) -> Result<String, String> {
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
        .map_err(|e| e.to_string())?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= MAX as u64)
    {
        return Err("Choose an XML file up to 4 MiB".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX {
        return Err("Language XML exceeds 4 MiB".into());
    }
    if bytes.starts_with(&[255, 254]) || bytes.starts_with(&[254, 255]) {
        if !bytes.len().is_multiple_of(2) {
            return Err("Truncated UTF-16".into());
        }
        let little = bytes[0] == 255;
        let words = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                if little {
                    u16::from_le_bytes([p[0], p[1]])
                } else {
                    u16::from_be_bytes([p[0], p[1]])
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&words).map_err(|e| e.to_string())
    } else {
        String::from_utf8(bytes).map_err(|e| e.to_string())
    }
}
impl Catalog {
    fn apply(
        &mut self,
        store: &Store,
        id: &str,
        kind: Import,
        xml: String,
        api: Option<Arc<Api>>,
    ) -> Result<(), String> {
        if store.language_xml().map_err(|e| e.to_string())? != self.xml {
            return Err("Language imports changed on disk. Reopen the app before saving.".into());
        }
        let mut next = self.xml.clone();
        let a = format!("api/{id}");
        let f = format!("list/{id}");
        match kind {
            Import::Api => {
                next.insert(a, xml);
            }
            Import::Functions => {
                next.insert(f, xml);
            }
            Import::Reset => {
                next.remove(&a);
                next.remove(&f);
            }
        }
        store.save_language_xml(&next).map_err(|e| e.to_string())?;
        self.xml = next;
        if let Some(api) = api {
            self.apis.insert(id.into(), api);
        } else if kind == Import::Reset {
            self.apis.remove(id);
        }
        Ok(())
    }
}
impl Pad {
    fn refresh_imports(&mut self, cx: &mut Context<Self>) {
        for t in &self.tabs {
            t.refresh_language(&self.definitions, self.settings.prefs, true, cx)
        }
        if let Some(panel) = self.outline.as_mut() {
            panel.invalidate()
        }
        cx.notify()
    }
    pub(super) fn import_definition(
        &mut self,
        kind: Import,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let Some(store) = self.recovery.store.clone() else {
            self.status = "Wait for settings to load".into();
            cx.notify();
            return;
        };
        let id = t.editor.read(cx).language_name().to_string();
        if t.file.as_ref().and_then(Source::page).is_some() {
            self.status = "Choose an editable document".into();
            cx.notify();
            return;
        }
        let prompt = match kind {
            Import::Api => "Import completion API XML",
            Import::Functions => "Import Function List XML",
            Import::Reset => "Remove imported API and Function List?",
        };
        let confirm = (kind == Import::Reset).then(|| {
            w.prompt(
                PromptLevel::Warning,
                prompt,
                Some(&id),
                &["Remove", "Cancel"],
                cx,
            )
        });
        let dialog = (kind != Import::Reset).then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some(format!("{prompt} · {id}").into()),
            })
        });
        cx.spawn(async move |view, cx| {
            let prepared = if let Some(dialog) = dialog {
                let Ok(Ok(Some(files))) = dialog.await else {
                    return;
                };
                let Some(path) = files.into_iter().next() else {
                    return;
                };
                cx.background_spawn(async move {
                    let xml = read(&path)?;
                    let api = if kind == Import::Api {
                        Some(Arc::new(parse_api(&xml)?))
                    } else {
                        outline::custom::parse(&xml)?;
                        None
                    };
                    Ok::<_, String>((xml, api))
                })
                .await
            } else {
                if !matches!(confirm.unwrap().await, Ok(0)) {
                    return;
                }
                Ok((String::new(), None))
            };
            let _ = view.update(cx, |p, cx| {
                let result = prepared.and_then(|(xml, api)| {
                    ACTIVE.with_borrow_mut(|db| db.apply(&store, &id, kind, xml, api))
                });
                match result {
                    Ok(()) => {
                        p.refresh_imports(cx);
                        for peer in p.peers(cx) {
                            peer.update(cx, |other, cx| other.refresh_imports(cx));
                        }
                        p.status = format!("Language definitions updated · {id}");
                    }
                    Err(e) => p.status = format!("Language definitions unchanged · {e}"),
                }
                cx.notify()
            });
        })
        .detach()
    }
}
#[cfg(test)]
mod tests {
    use super::parse_api;
    #[test]
    fn rejects_empty_or_broken_api() {
        for xml in [
            "<bad>",
            "<NotepadPlus><AutoComplete/></NotepadPlus>",
            r#"<NotepadPlus><AutoComplete><KeyWord name="ok"><Overload><Param/></Overload></KeyWord></AutoComplete></NotepadPlus>"#,
        ] {
            assert!(parse_api(xml).is_err())
        }
    }
}
