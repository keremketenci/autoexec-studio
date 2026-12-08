//! Turns the KV3 syntax tree of a compiled Panorama layout (`LaCo` block, key `m_AST`) into a
//! simple panel tree, the same shape as the source XML.
//!
//! AST nodes have an `eType`: `ROOT`, `PANEL` (with `name` = panel type),
//! `PANEL_ATTRIBUTE` (`name` = attribute, `child` = `PANEL_ATTRIBUTE_VALUE` with the value in
//! `name`), `STYLES` / `SCRIPTS` / `INCLUDE` / `REFERENCE_COMPILED`, `SNIPPETS` / `SNIPPET`.
//! Children are in `vecChildren` or a single `child`.

use super::ExtractError;
use super::kv3::Kv3;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Panel {
    /// Panel type, for example `CSGOSettingsSlider` or `Label`.
    pub kind: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Panel>,
}

impl Panel {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.attr("class")
            .is_some_and(|c| c.split_whitespace().any(|x| x == class))
    }

    /// Depth-first search through all descendants (not including `self`).
    pub fn find(&self, pred: &dyn Fn(&Panel) -> bool) -> Option<&Panel> {
        for child in &self.children {
            if pred(child) {
                return Some(child);
            }
            if let Some(found) = child.find(pred) {
                return Some(found);
            }
        }
        None
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// The root panel of the layout.
    pub root: Panel,
    /// Referenced scripts, for example `panorama/scripts/settingsmenu_shared.vts`.
    pub scripts: Vec<String>,
}

pub fn from_kv3(doc: &Kv3) -> Result<Layout, ExtractError> {
    let err = |m: &str| ExtractError::format("layout", m);
    let root = doc
        .get("m_AST")
        .and_then(|a| a.get("m_pRoot"))
        .ok_or_else(|| err("missing m_AST.m_pRoot"))?;
    if etype(root) != Some("ROOT") {
        return Err(err("AST root is not a ROOT node"));
    }
    let mut layout = Layout::default();
    let mut panels = Vec::new();
    for node in children(root) {
        match etype(node) {
            Some("PANEL") => panels.push(panel(node)),
            Some("SCRIPTS") => {
                for include in children(node) {
                    for reference in children(include) {
                        if let Some(name) = reference.get("name").and_then(Kv3::as_str) {
                            layout.scripts.push(name.to_owned());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if panels.len() != 1 {
        return Err(err("layout must have exactly one root panel"));
    }
    layout.root = panels.remove(0);
    Ok(layout)
}

fn etype(node: &Kv3) -> Option<&str> {
    node.get("eType").and_then(Kv3::as_str)
}

fn children(node: &Kv3) -> impl Iterator<Item = &Kv3> {
    node.get("vecChildren")
        .map(Kv3::as_array)
        .unwrap_or_default()
        .iter()
        .chain(node.get("child"))
}

fn panel(node: &Kv3) -> Panel {
    let mut p = Panel {
        kind: node
            .get("name")
            .and_then(Kv3::as_str)
            .unwrap_or_default()
            .to_owned(),
        ..Default::default()
    };
    for child in children(node) {
        match etype(child) {
            Some("PANEL_ATTRIBUTE") => {
                let name = child.get("name").and_then(Kv3::as_str).unwrap_or_default();
                let value = child
                    .get("child")
                    .and_then(|v| v.get("name"))
                    .and_then(Kv3::as_str)
                    .unwrap_or_default();
                p.attrs.push((name.to_owned(), value.to_owned()));
            }
            Some("PANEL") => p.children.push(panel(child)),
            _ => {}
        }
    }
    p
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::extract::kv3::tests::{obj, s};

    pub fn attr(name: &str, value: &str) -> Kv3 {
        obj(vec![
            ("eType", s("PANEL_ATTRIBUTE")),
            ("name", s(name)),
            (
                "child",
                obj(vec![
                    ("eType", s("PANEL_ATTRIBUTE_VALUE")),
                    ("name", s(value)),
                ]),
            ),
        ])
    }

    pub fn panel_node(kind: &str, attrs: &[(&str, &str)], kids: Vec<Kv3>) -> Kv3 {
        let mut children: Vec<Kv3> = attrs.iter().map(|(k, v)| attr(k, v)).collect();
        children.extend(kids);
        obj(vec![
            ("eType", s("PANEL")),
            ("name", s(kind)),
            ("vecChildren", Kv3::Array(children)),
        ])
    }

    pub fn document(root_panel: Kv3, scripts: &[&str]) -> Kv3 {
        let script_nodes = Kv3::Array(
            scripts
                .iter()
                .map(|n| {
                    obj(vec![
                        ("eType", s("INCLUDE")),
                        (
                            "child",
                            obj(vec![("eType", s("REFERENCE_COMPILED")), ("name", s(n))]),
                        ),
                    ])
                })
                .collect(),
        );
        obj(vec![(
            "m_AST",
            obj(vec![(
                "m_pRoot",
                obj(vec![
                    ("eType", s("ROOT")),
                    (
                        "vecChildren",
                        Kv3::Array(vec![
                            obj(vec![("eType", s("SCRIPTS")), ("vecChildren", script_nodes)]),
                            root_panel,
                        ]),
                    ),
                ]),
            )]),
        )])
    }

    #[test]
    fn builds_panel_tree() {
        let doc = document(
            panel_node(
                "Panel",
                &[("class", "SettingsMenuTab main")],
                vec![panel_node(
                    "CSGOSettingsSlider",
                    &[("convar", "sensitivity"), ("min", "0.1")],
                    vec![],
                )],
            ),
            &["panorama/scripts/x.vts"],
        );
        let layout = from_kv3(&doc).unwrap();
        assert_eq!(layout.scripts, vec!["panorama/scripts/x.vts"]);
        assert!(layout.root.has_class("SettingsMenuTab"));
        let slider = layout
            .root
            .find(&|p| p.kind == "CSGOSettingsSlider")
            .unwrap();
        assert_eq!(slider.attr("convar"), Some("sensitivity"));
        assert_eq!(slider.attr("MIN"), Some("0.1"));
    }

    #[test]
    fn rejects_unexpected_shape() {
        assert!(from_kv3(&obj(vec![])).is_err());
    }
}
